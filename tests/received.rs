//! Money that comes in: somebody pays their part, a sale or a present.
mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

const BAD: StatusCode = StatusCode::BAD_REQUEST;

/// The form of the web app for received money.
fn received(kind: &str, who: &str, cents: i64, at: &str) -> Value {
    json!({"occurred_at": at, "merchant": who, "kind": kind, "amount_cents": cents, "currency": "EUR", "eur_cents": null,
        "mine_cents": null, "card_last4": null, "category": null, "note": "", "remember": false})
}
fn payback(of: &Value, cents: i64) -> Value {
    let mut v = received("payback", "Persona Inventada", cents, "2026-12-20T10:00:00");
    v["purchase_id"] = of.clone();
    v
}
async fn add(t: &T, body: Value) -> Value {
    t.ok("POST", "/api/payments", body).await["id"].clone()
}
async fn one(t: &T, id: &Value) -> Value {
    t.get(&format!("/api/payments/{id}")).await
}
async fn spent(t: &T, month: &str) -> i64 {
    t.month(month).await["spent_cents"].as_i64().unwrap()
}
async fn status(t: &T, method: &str, path: &str, body: Value) -> StatusCode {
    t.call(method, path, body).await.0
}

#[tokio::test]
async fn a_payback_lowers_its_purchase_in_the_month_of_the_purchase() {
    let t = ready().await;
    let dinner = add(&t, edit("Restaurante Ficticio", 6000, "2026-11-28")).await;
    let back = add(&t, payback(&dinner, 2000)).await;
    assert_eq!(
        (spent(&t, "2026-11").await, spent(&t, "2026-12").await),
        (4000, 0)
    );
    let p = one(&t, &dinner).await;
    assert_eq!(
        (&p["back_cents"], &p["own_cents"]),
        (&json!(2000), &json!(4000))
    );
    let b = one(&t, &back).await;
    assert_eq!(
        (b["counts"].clone(), issues(&b), b["purchase"]["id"].clone()),
        (json!(false), vec![], dinner.clone())
    );
    assert_eq!(
        t.month("2026-12").await["income_cents"],
        0,
        "it is not new money"
    );

    // Never more than what is left of it, not even in two goes.
    assert_eq!(
        status(&t, "POST", "/api/payments", payback(&dinner, 4001)).await,
        BAD
    );
    add(&t, payback(&dinner, 4000)).await;
    assert_eq!(spent(&t, "2026-11").await, 0);
    // Its own amount does not get in the way when it is edited.
    t.ok(
        "PUT",
        &format!("/api/payments/{back}"),
        payback(&dinner, 1500),
    )
    .await;
    assert_eq!(spent(&t, "2026-11").await, 500);
    assert_eq!(
        status(
            &t,
            "PUT",
            &format!("/api/payments/{back}"),
            payback(&dinner, 2001)
        )
        .await,
        BAD
    );
    t.ok("DELETE", &format!("/api/payments/{back}"), Value::Null)
        .await;
    assert_eq!(spent(&t, "2026-11").await, 2000);
}

#[tokio::test]
async fn a_part_already_set_is_not_taken_off_twice() {
    let t = ready().await;
    let mut dinner = edit("Restaurante Ficticio", 6000, "2026-12-01");
    dinner["mine_cents"] = json!(3000);
    let id = add(&t, dinner).await;
    add(&t, payback(&id, 3000)).await;
    assert_eq!(spent(&t, "2026-12").await, 3000);
    add(&t, payback(&id, 1000)).await;
    assert_eq!(spent(&t, "2026-12").await, 2000);
}

#[tokio::test]
async fn a_payback_needs_a_purchase_that_is_there() {
    let t = ready().await;
    let a = add(&t, edit("Tienda Ficticia", 5000, "2026-12-01")).await;
    let back = add(&t, payback(&a, 1000)).await;
    for of in [json!(null), json!(99), back.clone()] {
        assert_eq!(
            status(&t, "POST", "/api/payments", payback(&of, 100)).await,
            BAD
        );
    }
    assert_eq!(
        status(&t, "PUT", &format!("/api/payments/{a}"), payback(&a, 100)).await,
        BAD,
        "a purchase cannot pay itself back"
    );

    // Without its purchase it asks again, and it is all right when the purchase returns.
    t.ok("DELETE", &format!("/api/payments/{a}"), Value::Null)
        .await;
    assert_eq!(issues(&one(&t, &back).await), ["purchase"]);
    assert_eq!(t.get("/api/review").await.as_array().map(Vec::len), Some(1));
    t.ok("POST", &format!("/api/payments/{a}/restore"), Value::Null)
        .await;
    assert!(issues(&one(&t, &back).await).is_empty());
    assert_eq!(spent(&t, "2026-12").await, 4000);
}

#[tokio::test]
async fn a_purchase_can_go_with_its_paybacks_and_come_back() {
    let t = ready().await;
    let a = add(&t, edit("Tienda Ficticia", 5000, "2026-12-01")).await;
    let other = add(&t, edit("Otra Tienda", 3000, "2026-12-01")).await;
    let old = add(&t, payback(&a, 500)).await;
    t.ok("DELETE", &format!("/api/payments/{old}"), Value::Null)
        .await;
    let back = add(&t, payback(&a, 1000)).await;
    let apart = add(&t, payback(&other, 1000)).await;
    assert_eq!(spent(&t, "2026-12").await, 6000);

    let gone = t
        .ok(
            "DELETE",
            &format!("/api/payments/{a}?paybacks=all"),
            Value::Null,
        )
        .await;
    assert_eq!(gone["paybacks"], json!([back]), "only its own, still there");
    assert_eq!(spent(&t, "2026-12").await, 2000);
    assert_eq!(
        t.get("/api/review").await,
        json!([]),
        "nothing is left loose"
    );

    // Somebody else's payback cannot come along, and then nothing changes.
    let undo = |ids: String| format!("/api/payments/{a}/restore?paybacks={ids}");
    for ids in [format!("{back},{apart}"), "x".into()] {
        assert_eq!(status(&t, "POST", &undo(ids), Value::Null).await, BAD);
    }
    assert_eq!(spent(&t, "2026-12").await, 2000);
    t.ok("POST", &undo(back.to_string()), Value::Null).await;
    assert_eq!(spent(&t, "2026-12").await, 6000);
    assert_eq!(one(&t, &a).await["back_cents"], 1000);
}

#[tokio::test]
async fn income_is_apart_and_adds_to_what_is_left() {
    let t = ready().await;
    add(&t, edit("Tienda Ficticia", 5000, "2026-12-01")).await;
    let sale = add(&t, received("income", "Bici inventada", 8000, "2026-12-05")).await;
    let m = t.month("2026-12").await;
    assert_eq!(
        (&m["spent_cents"], &m["income_cents"], &m["left_cents"]),
        (&json!(5000), &json!(8000), &Value::Null)
    );
    t.ok(
        "PUT",
        "/api/plan/2026-12",
        json!({"salary_cents": 100000, "allocations": [], "caps": {}}),
    )
    .await;
    assert_eq!(t.month("2026-12").await["left_cents"], 103000);
    let p = one(&t, &sale).await;
    assert_eq!((issues(&p), p["counts"].clone()), (vec![], json!(false)));

    // A card or a category left in the form does not stay.
    let mut odd = received("income", "Regalo", 100, "2026-12-06");
    (odd["card_last4"], odd["category"], odd["purchase_id"]) =
        (json!("1111"), json!("ocio"), json!(1));
    let p = one(&t, &add(&t, odd).await).await;
    assert_eq!(
        (&p["card_last4"], &p["category"], &p["purchase"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    // Nor does a rule of the same name give it a category.
    let mut rule = edit("Regalo", 100, "2026-12-07");
    rule["remember"] = json!(true);
    add(&t, rule).await;
    assert_eq!(one(&t, &p["id"]).await["category"], Value::Null);
}

#[tokio::test]
async fn the_list_shows_only_what_came_in_or_what_can_be_paid_back() {
    let t = ready().await;
    let a = add(&t, edit("Tienda Ficticia", 5000, "2026-12-01")).await;
    add(&t, payback(&a, 1000)).await;
    add(&t, received("income", "Venta", 100, "2026-12-02")).await;
    let mut refund = edit("Otra Tienda", 300, "2026-12-03");
    refund["kind"] = json!("refund");
    add(&t, refund).await;
    let kinds = |v: Value| -> Vec<String> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["kind"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        kinds(t.get("/api/payments?flow=in").await),
        ["payback", "refund", "income"]
    );
    assert_eq!(kinds(t.get("/api/payments?flow=out").await), ["purchase"]);
    assert_eq!(kinds(t.get("/api/payments?flow=").await).len(), 4);
    assert_eq!(
        status(&t, "GET", "/api/payments?flow=x", Value::Null).await,
        BAD
    );
}

#[tokio::test]
async fn an_account_grows_with_what_goes_into_it() {
    let t = ready().await;
    let new =
        json!({"name": "Diaria", "group": "daily", "cents": 100000, "quote": null, "units": null});
    let account = t.ok("POST", "/api/accounts", new).await["id"].clone();
    // The reading is from now, 22 December, so only what is dated later moves it.
    let later = "2026-12-23T10:00:00";
    let value = || async { t.get("/api/networth").await["accounts"][0]["value_cents"].clone() };
    let mut sale = received("income", "Venta", 8000, later);
    sale["account_id"] = account.clone();
    if status(&t, "POST", "/api/payments", sale.clone()).await == BAD {
        panic!("a date the form allows");
    }
    let id = t.all().await[0]["id"].clone();
    assert_eq!(value().await, 108000);
    sale["amount_cents"] = json!(9000);
    t.ok("PUT", &format!("/api/payments/{id}"), sale.clone())
        .await;
    assert_eq!(value().await, 109000);
    sale["account_id"] = json!(null);
    t.ok("PUT", &format!("/api/payments/{id}"), sale.clone())
        .await;
    assert_eq!(value().await, 100000);

    let mut refund = edit("Tienda Ficticia", 500, later);
    (refund["kind"], refund["card_last4"], refund["account_id"]) =
        (json!("refund"), json!(null), account.clone());
    add(&t, refund).await;
    assert_eq!(value().await, 100500);
    let dinner = add(&t, edit("Restaurante Ficticio", 6000, "2026-12-01")).await;
    let mut back = payback(&dinner, 3000);
    (back["occurred_at"], back["account_id"]) = (json!(later), account.clone());
    add(&t, back).await;
    assert_eq!(value().await, 103500);

    // It has to be an account with money, and a purchase never says one.
    sale["account_id"] = json!(99);
    assert_eq!(status(&t, "POST", "/api/payments", sale).await, BAD);
    let mut purchase = edit("Tienda Ficticia", 700, later);
    purchase["account_id"] = account;
    let p = add(&t, purchase).await;
    assert_eq!(one(&t, &p).await["account_id"], Value::Null);
}

#[tokio::test]
async fn an_agent_says_the_purchase_or_leaves_it_to_the_person() {
    let t = ready().await;
    let dinner = add(&t, edit("Restaurante Ficticio", 6000, "2026-12-19")).await;
    let bizum = |id: &str, amount: &str| json!({"source": "other", "external_id": id, "merchant": "Persona Inventada", "amount": amount, "kind": "payback", "occurred_at": "2026-12-20"});
    let mut sure = bizum("b1", "20,00 €");
    sure["purchase_id"] = dinner.clone();
    let r = t.register(DOT, sure.clone()).await;
    assert_eq!(spent(&t, "2026-12").await, 4000);
    assert_eq!(
        t.register(DOT, sure.clone()).await["id"],
        r["id"],
        "a retry changes nothing"
    );
    assert_eq!(spent(&t, "2026-12").await, 4000);
    let list = t
        .tool(
            DOT,
            "listar_pagos",
            json!({"desde": "2026-12-01", "hasta": "2026-12-31"}),
        )
        .await
        .unwrap();
    assert_eq!(
        (&list[0]["purchase_id"], &list[1]["back_cents"]),
        (&dinner, &json!(2000))
    );

    // Too much, a purchase that is not there, or a purchase for something else: nothing is saved.
    let before = t.all().await.len();
    for (key, value) in [
        ("amount", json!("40,01 €")),
        ("purchase_id", json!(99)),
        ("kind", json!("income")),
    ] {
        let mut bad = sure.clone();
        (bad["external_id"], bad[key]) = (json!("b2"), value);
        assert!(t.tool(DOT, "registrar_pago", bad).await.is_err(), "{key}");
    }
    assert_eq!(t.all().await.len(), before);

    // Without the purchase the person is asked, and nothing moves until then.
    let id = t.register(DOT, bizum("b3", "15,00 €")).await["id"].clone();
    assert_eq!(issues(&one(&t, &id).await), ["purchase"]);
    assert_eq!(spent(&t, "2026-12").await, 4000);
    let answer = |of: Value| json!({"issue": "purchase", "purchase_id": of});
    assert_eq!(t.resolve(&id, answer(json!(99))).await, BAD);
    assert_eq!(t.resolve(&id, answer(dinner)).await, StatusCode::NO_CONTENT);
    assert_eq!(spent(&t, "2026-12").await, 2500);
    // Or it was for none.
    let id = t.register(DOT, bizum("b4", "7,00 €")).await["id"].clone();
    assert_eq!(
        t.resolve(&id, answer(Value::Null)).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(one(&t, &id).await["kind"], "income");
    assert_eq!(t.month("2026-12").await["income_cents"], 700);
}

#[tokio::test]
async fn the_same_transfer_told_in_two_ways_is_asked() {
    let t = ready().await;
    add(
        &t,
        received("income", "Persona Inventada", 3000, "2026-12-20T10:00:00"),
    )
    .await;
    let args = json!({"source": "other", "external_id": "b", "merchant": "Persona Inventada", "amount": "30,00 €", "kind": "payback", "occurred_at": "2026-12-20T10:01:00"});
    let id = t.register(DOT, args).await["id"].clone();
    assert!(issues(&one(&t, &id).await).contains(&"duplicate"));
    assert_eq!(
        t.resolve(&id, json!({"issue": "duplicate", "action": "same"}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(t.month("2026-12").await["income_cents"], 3000);
}

#[tokio::test]
async fn foreign_money_waits_for_its_euros() {
    let t = ready().await;
    let args = json!({"source": "other", "external_id": "b", "merchant": "Venta", "amount": "30,00 USD", "kind": "income", "occurred_at": "2026-12-20"});
    let id = t.register(DOT, args).await["id"].clone();
    assert_eq!(issues(&one(&t, &id).await), ["fx"]);
    assert_eq!(t.month("2026-12").await["income_cents"], 0);
    t.resolve(&id, json!({"issue": "fx", "eur_cents": 2700}))
        .await;
    assert_eq!(t.month("2026-12").await["income_cents"], 2700);
}

#[tokio::test]
async fn agents_never_see_the_account() {
    let t = ready().await;
    let new =
        json!({"name": "Diaria", "group": "daily", "cents": 100000, "quote": null, "units": null});
    let account = t.ok("POST", "/api/accounts", new).await["id"].clone();
    let mut sale = received("income", "Venta", 8000, "2026-12-20");
    sale["account_id"] = account.clone();
    add(&t, sale).await;
    // One that has to be reviewed too, so that both lists show payments.
    let dinner = add(&t, edit("Cena", 6000, "2026-12-01")).await;
    let mut back = payback(&dinner, 100);
    back["account_id"] = account;
    add(&t, back).await;
    t.ok("DELETE", &format!("/api/payments/{dinner}"), Value::Null)
        .await;
    for (name, args) in [
        ("ver_mes", json!({})),
        ("listar_pendientes", json!({})),
        (
            "listar_pagos",
            json!({"desde": "2026-12-01", "hasta": "2026-12-31"}),
        ),
    ] {
        let text = t.tool(DOT, name, args).await.unwrap().to_string();
        assert!(text.contains("Persona Inventada"), "{name}");
        assert!(!text.contains("account"), "{name}: {text}");
    }
}
