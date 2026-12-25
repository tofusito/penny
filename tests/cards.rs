//! Only the person's own cards: another one leaves nothing to see, wherever the notice comes from.
mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

const AT: &str = "2026-12-20T10:00:00";
const SHOP: &str = "Tienda Ajena";

fn foreign(id: &str) -> Value {
    let mut v = mail(id, SHOP, "15,00 €", AT);
    v["card_last4"] = json!("9999");
    v
}
fn ignored() -> Value {
    json!({"id": null, "result": "ignored", "counts": false, "issues": []})
}
async fn no_cards() -> T {
    server(app::auth::WebAuth::Open, keys())
}
/// What an earlier version left behind: another person's card, stored and shown.
async fn stored_before() -> T {
    let t = no_cards().await;
    t.register(FINO, foreign("m1")).await;
    t.app
        .db()
        .execute("UPDATE payments SET untracked=1", [])
        .unwrap();
    t
}
/// Every place where a payment could show up.
async fn seen(t: &T) -> usize {
    let len = |v: &Value| v.as_array().unwrap().len();
    let month = t.month("2026-12").await;
    let year = t.get("/api/year/2026").await;
    let search = t.get("/api/payments?q=ajena").await;
    let range = json!({"desde": "2026-12-01", "hasta": "2026-12-31"});
    let agents = t.tool(FINO, "listar_pagos", range).await.unwrap();
    let waiting = t.tool(DOT, "listar_pendientes", json!({})).await.unwrap();
    len(&month["payments"])
        + month["review_count"].as_u64().unwrap() as usize
        + month["uncounted_cents"].as_u64().unwrap() as usize
        + year["count"].as_u64().unwrap() as usize
        + len(&search["items"])
        + len(&t.get("/api/review").await)
        + len(&agents)
        + len(&waiting)
}

#[tokio::test]
async fn another_card_leaves_nothing_from_any_source() {
    let t = ready().await;
    for key in [FINO, DOT, FINO] {
        assert_eq!(t.register(key, foreign("m1")).await, ignored());
        assert_eq!(t.register(key, foreign("")).await, ignored());
        let mut subs = foreign("s1");
        subs["source"] = json!("subs");
        assert_eq!(t.register(key, subs).await, ignored());
    }
    let push = "Compra de 15,00 € en TIENDA AJENA con tarjeta *9999";
    for body in [
        wallet(SHOP, "15,00 €", "•••• 9999", AT),
        wallet(SHOP, "sin importe", "9999", AT),
        notice(push, AT),
    ] {
        let sent = t.iphone_raw(body.to_string().as_bytes()).await;
        assert_eq!(
            sent,
            (StatusCode::OK, json!({"saved": false, "ignored": true}))
        );
    }
    assert_eq!((t.count("payments"), t.count("receipts")), (0, 0));
    assert_eq!(seen(&t).await, 0);

    // Once the card is theirs, the same notice comes in, and only once.
    t.cards(&["1111", "9999"]).await;
    assert_eq!(t.register(FINO, foreign("m1")).await["result"], "review");
    assert_eq!(t.register(FINO, foreign("m1")).await["result"], "already");
    assert_eq!(t.count("payments"), 1);
}

#[tokio::test]
async fn another_card_never_touches_a_payment_of_yours() {
    let t = ready().await;
    // The same shop, amount and moment: one paid with an own card, one with the card unread.
    t.iphone(wallet(SHOP, "15,00 €", "1111", AT)).await;
    let mut unread = wallet(SHOP, "15,00 €", "", "2026-12-21T10:00:00");
    unread.as_object_mut().unwrap().remove("card");
    t.iphone(unread).await;
    let before = t.all().await;
    let mut second = foreign("m2");
    second["occurred_at"] = json!("2026-12-21T10:00:00");
    assert_eq!(t.register(FINO, foreign("m1")).await, ignored());
    assert_eq!(t.register(FINO, second).await, ignored());
    assert_eq!(t.all().await, before);

    // An id already used with other data is not an error to retry either.
    let mut subs = mail("s1", "Gimnasio", "9,00 €", AT);
    subs["source"] = json!("subs");
    t.register(DOT, subs).await;
    let mut other = foreign("s1");
    other["source"] = json!("subs");
    assert_eq!(t.register(DOT, other).await, ignored());
    assert_eq!(t.count("payments"), 3);
}

#[tokio::test]
async fn the_same_email_can_reveal_that_the_card_was_another() {
    let t = ready().await;
    let mut unread = foreign("m1");
    unread.as_object_mut().unwrap().remove("card_last4");
    assert_eq!(t.register(DOT, unread.clone()).await["result"], "review");
    assert_eq!(t.register(FINO, foreign("m1")).await, ignored());
    assert_eq!(seen(&t).await, 0);
    // Neither reading brings it back.
    assert_eq!(t.register(DOT, unread).await, ignored());
    assert_eq!(t.register(FINO, foreign("m1")).await, ignored());
    assert_eq!((t.count("payments"), seen(&t).await), (1, 0));
}

#[tokio::test]
async fn without_cards_everything_waits_and_adding_them_settles_it() {
    let t = no_cards().await;
    let own = t.register(FINO, mail("m1", "Mercado", "20,00 €", AT)).await;
    assert_eq!(
        (own["result"].clone(), own["issues"].clone()),
        (json!("review"), json!(["card", "category"]))
    );
    assert_eq!(t.register(DOT, foreign("m2")).await["result"], "review");
    t.iphone(wallet("Kiosco", "3,00 €", "2222", AT)).await;
    let waiting = t.get("/api/review").await;
    assert_eq!(waiting.as_array().unwrap().len(), 3);
    assert_eq!(waiting[0]["card_last4"], "2222", "the ending is shown");
    let m = t.month("2026-12").await;
    assert_eq!(
        (m["spent_cents"].clone(), m["uncounted_cents"].clone()),
        (json!(0), json!(3800))
    );
    // Saving the form without touching the card does not decide whose it is.
    let mut form = edit("Mercado", 2000, AT);
    form["category"] = json!("super");
    t.ok("PUT", &format!("/api/payments/{}", own["id"]), form)
        .await;
    assert_eq!(t.month("2026-12").await["spent_cents"], 0);

    // One card at a time, as the settings screen does.
    t.cards(&["1111"]).await;
    let names = |v: Vec<Value>| -> Vec<String> {
        v.iter()
            .map(|p| p["merchant"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(t.all().await), ["Mercado"]);
    assert_eq!(t.month("2026-12").await["spent_cents"], 2000);
    t.cards(&["1111", "2222"]).await;
    assert_eq!(names(t.all().await), ["Mercado", "Kiosco"]);
    assert_eq!(t.month("2026-12").await["spent_cents"], 2300);
    assert_eq!(t.count("payments"), 3, "nothing is deleted");
    assert_eq!(t.register(DOT, foreign("m2")).await, ignored());
}

#[tokio::test]
async fn what_was_stored_before_is_hidden_and_never_deleted() {
    let t = stored_before().await;
    assert_eq!(seen(&t).await, 0);
    assert_eq!(t.register(FINO, foreign("m1")).await, ignored());
    assert_eq!((t.count("payments"), t.count("receipts")), (1, 1));
    t.cards(&["1111"]).await;
    assert_eq!(seen(&t).await, 0);
    for (method, path) in [("GET", "/api/payments/1"), ("POST", "/api/payments/1/mine")] {
        let (status, _) = t.call(method, path, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    t.cards(&["1111", "9999"]).await;
    assert_eq!(t.all().await[0]["counts"], true);
    assert_eq!(t.get("/api/payments/1").await, t.all().await[0]);
}

#[tokio::test]
async fn a_hidden_payment_never_swallows_nor_questions_a_new_one() {
    let t = stored_before().await;
    t.cards(&["1111"]).await;
    // Same shop, amount and moment, but nobody says which card it was.
    t.iphone(json!({"merchant": SHOP, "amount": "15,00 €", "occurred_at": AT}))
        .await;
    let all = t.all().await;
    assert_eq!(all.len(), 1);
    assert_eq!(issues(&all[0]), ["card", "category"]);
    assert_eq!(all[0]["duplicate_of"], Value::Null);
    // If that card turns out to be theirs, the question comes back before counting it twice.
    t.cards(&["1111", "9999"]).await;
    let all = t.all().await;
    assert_eq!(all.len(), 2);
    assert_eq!(issues(&all[1]), ["duplicate", "card", "category"]);
}

#[tokio::test]
async fn what_the_person_writes_by_hand_stays() {
    for t in [ready().await, no_cards().await] {
        let mut form = edit(SHOP, 1500, AT);
        form["card_last4"] = json!("9999");
        t.ok("POST", "/api/payments", form).await;
        let p = t.all().await[0].clone();
        assert_eq!(
            (p["excluded"].clone(), p["counts"].clone()),
            (json!("untracked_card"), json!(false))
        );
    }
}

#[tokio::test]
async fn the_default_card_is_the_first_until_one_or_none_is_chosen() {
    let t = no_cards().await;
    let card =
        |last4: &str| json!({"last4": last4, "name": format!("Tarjeta {last4}"), "type": "debit"});
    let with = |last4: &str, on: bool| {
        let mut c = card(last4);
        c["default"] = json!(on);
        c
    };
    async fn usual(t: &T) -> Vec<bool> {
        let s = t.get("/api/settings").await;
        let cards = s["cards"].as_array().unwrap();
        cards
            .iter()
            .map(|c| c["default"].as_bool().unwrap())
            .collect()
    }
    let put = |list: Value| t.ok("PUT", "/api/settings/cards", list);
    put(json!([card("1111"), card("2222")])).await;
    assert_eq!(usual(&t).await, [true, false], "nothing chosen");
    put(json!([with("1111", false), with("2222", true)])).await;
    assert_eq!(usual(&t).await, [false, true]);
    put(json!([card("1111"), card("2222")])).await;
    assert_eq!(usual(&t).await, [false, true], "not sent: keeps it");

    let two = json!([with("1111", true), with("2222", true)]);
    let (code, _) = t.call("PUT", "/api/settings/cards", two).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert_eq!(usual(&t).await, [false, true]);

    put(json!([with("1111", false), with("2222", false)])).await;
    assert_eq!(usual(&t).await, [false, false], "none is cash");
    // The default never answers for the person: a notice without a card still asks.
    put(json!([with("1111", true)])).await;
    let mut unknown = mail("m9", SHOP, "15,00 €", AT);
    unknown["card_last4"] = Value::Null;
    t.register(FINO, unknown).await;
    let waiting = t.get("/api/review").await;
    assert_eq!(waiting[0]["card_last4"], Value::Null);
    assert!(issues(&waiting[0]).contains(&"card"));

    put(json!([])).await;
    put(json!([card("3333")])).await;
    assert_eq!(usual(&t).await, [true], "starting again");
}
