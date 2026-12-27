//! Accounts, investments and net worth, with made-up money and a price reader that never leaves the machine.
mod common;
use app::{prices, wealth};
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use std::{collections::HashMap, future::Future, pin::Pin, sync::Mutex};

const FUND: &str = "IE00B03HCZ61";
const SHARE: &str = "MADE.DE";
const DOLLAR_SHARE: &str = "MADEUS";

// ---------- helpers ----------

fn money(name: &str, group: &str, cents: i64, at: &str) -> Value {
    json!({"name": name, "group": group, "cents": cents, "at": at})
}
fn import(t: &T, list: Value) {
    let now = t.app.now();
    wealth::import(&mut t.app.db(), now, &list.to_string()).unwrap();
}
/// Cards 1111 and 3333 come out of account 1, card 2222 of account 2. Both read on the 10th at noon.
async fn two_accounts() -> T {
    let t = ready().await;
    import(
        &t,
        json!([
            money("Diaria", "daily", 100_000, "2026-12-10T12:00:00+01:00"),
            money("Recibos", "savings", 50_000, "2026-12-10T12:00:00+01:00")
        ]),
    );
    link(&t, &[("1111", 1), ("2222", 2), ("3333", 1)]).await;
    t
}
async fn link(t: &T, links: &[(&str, i64)]) {
    let list: Vec<Value> = links.iter().map(|(card, account)| json!({"last4": card, "name": format!("Tarjeta {card}"), "type": "debit", "account_id": account})).collect();
    t.ok("PUT", "/api/settings/cards", json!(list)).await;
}
async fn networth(t: &T) -> Value {
    t.get("/api/networth").await
}
async fn account(t: &T, id: i64) -> Value {
    networth(t).await["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .expect("account")
        .clone()
}
async fn value(t: &T, id: i64) -> i64 {
    account(t, id).await["value_cents"].as_i64().unwrap()
}
async fn status(t: &T, method: &str, path: &str, body: Value) -> StatusCode {
    t.call(method, path, body).await.0
}
async fn stated(t: &T, balance: &str, at: &str) -> Result<Value, String> {
    let args = json!({"cuenta": 1, "saldo": balance, "fecha": at});
    t.tool(FINO, "actualizar_saldo", args).await
}
async fn paid(t: &T, amount: &str, card: &str, at: &str) {
    // Each shop has its own name, so that nothing looks repeated.
    let merchant = format!("Comercio {amount} {card} {at}");
    t.iphone(wallet(&merchant, amount, card, at)).await;
}

/// Answers from made-up pages and remembers what was asked.
#[derive(Default)]
struct Fake {
    pages: Mutex<HashMap<String, String>>,
    asked: Mutex<Vec<String>>,
    /// Set to prove that the database is free while the answer is on its way.
    app: Option<std::sync::Arc<app::App>>,
}
impl prices::Prices for Fake {
    fn fetch<'a>(
        &'a self,
        quote: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async move {
            if let Some(app) = &self.app {
                assert!(app.db.try_lock().is_ok(), "the database is locked");
            }
            self.asked.lock().unwrap().push(quote.into());
            self.pages.lock().unwrap().get(quote).cloned()
        })
    }
}
fn fund_page(price: &str, currency: &str, date: &str) -> String {
    format!(
        r#"<title>Made-up Fund, {FUND}:EUR summary - FT.com</title><ul><li><span class="mod-ui-data-list__label">Price ({currency})</span><span class="mod-ui-data-list__value">{price}</span></li></ul><div class="mod-disclaimer">Data delayed at least 15 minutes, as of {date}.</div>"#
    )
}
fn chart(symbol: &str, price: &str, currency: &str, day: &str) -> String {
    let time = format!("{day}T12:00:00+01:00")
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_second();
    format!(
        r#"{{"chart":{{"result":[{{"meta":{{"currency":"{currency}","symbol":"{symbol}","regularMarketPrice":{price},"regularMarketTime":{time}}}}}],"error":null}}}}"#
    )
}
impl Fake {
    fn set(&self, quote: &str, page: String) {
        self.pages.lock().unwrap().insert(quote.into(), page);
    }
    fn share(&self, price: &str, day: &str) {
        self.set(SHARE, chart(SHARE, price, "EUR", day));
    }
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}
/// One round, `hours` after the first.
async fn refresh(t: &T, fake: &Fake, hours: i64) {
    prices::refresh(&t.app, fake, 1_800_000_000 + hours * 3600).await;
}
async fn invest(t: &T, quote: &str, cents: i64, units: Value) -> i64 {
    let body = json!({"name": "Fondo", "group": "investment", "cents": cents, "quote": quote, "units": units});
    t.ok("POST", "/api/accounts", body).await["id"]
        .as_i64()
        .unwrap()
}
async fn holding(t: &T, id: i64) -> Value {
    let a = account(t, id).await;
    let mut i = a["investment"].clone();
    i["value_cents"] = a["value_cents"].clone();
    i
}
fn pick(v: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .map(|k| (k.to_string(), v[*k].clone()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}
async fn units(t: &T, id: i64, units: &str, reason: &str) -> StatusCode {
    let path = format!("/api/accounts/{id}/units");
    status(t, "PUT", &path, json!({"units": units, "reason": reason})).await
}

// ---------- balances ----------

#[tokio::test]
async fn only_what_counts_after_the_reading_comes_out_of_the_balance() {
    let t = two_accounts().await;
    assert_eq!(account(&t, 1).await["money"]["estimated"], false);

    // Before the reading, at its very minute, or with only its date: already in the balance.
    paid(&t, "1,00 €", "1111", "2026-12-10T11:59:00").await;
    paid(&t, "2,00 €", "1111", "2026-12-10T12:00:00").await;
    paid(&t, "3,00 €", "1111", "2026-12-10").await;
    paid(&t, "4,00 €", "1111", "2026-12-09T20:00:00").await;
    assert_eq!(value(&t, 1).await, 100_000);
    assert_eq!(account(&t, 1).await["money"]["estimated"], false);

    // After it: a minute later, a later day without a time, and the credit card on its purchase date.
    paid(&t, "10,00 €", "1111", "2026-12-10T12:01:00").await;
    paid(&t, "20,00 €", "1111", "2026-12-11").await;
    paid(&t, "30,00 €", "3333", "2026-12-11T09:00:00").await;
    paid(&t, "-5,00 €", "1111", "2026-12-12T09:00:00").await; // A refund goes back in.
    assert_eq!(value(&t, 1).await, 100_000 - 1000 - 2000 - 3000 + 500);
    assert_eq!(account(&t, 1).await["money"]["estimated"], true);
    assert_eq!(value(&t, 2).await, 50_000);

    // Shared: the bank charged all of it.
    let mut shared = edit("Cena", 9000, "2026-12-13");
    shared["mine_cents"] = json!(3000);
    let id = t.ok("POST", "/api/payments", shared).await["id"]
        .as_i64()
        .unwrap();
    assert_eq!(value(&t, 1).await, 94_500 - 9000);

    // Deleted payments leave, restored ones come back.
    t.ok("DELETE", &format!("/api/payments/{id}"), Value::Null)
        .await;
    assert_eq!(value(&t, 1).await, 94_500);
    t.ok("POST", &format!("/api/payments/{id}/restore"), Value::Null)
        .await;
    assert_eq!(value(&t, 1).await, 85_500);

    // Waiting for a decision, not mine, another card, the card bill and an own transfer: none of them.
    paid(&t, "40,00 USD", "1111", "2026-12-14T09:00:00").await; // No euros yet.
    let mut other = edit("Con otra tarjeta", 5000, "2026-12-14T10:00:00");
    other["card_last4"] = json!("9999");
    t.ok("POST", "/api/payments", other).await;
    t.iphone(wallet(
        "Liquidación tarjeta de crédito",
        "60,00 €",
        "1111",
        "2026-12-14T11:00:00",
    ))
    .await;
    t.iphone(wallet(
        "Traspaso entre cuentas",
        "70,00 €",
        "1111",
        "2026-12-14T12:00:00",
    ))
    .await;
    let mail_copy = json!({"source": "email", "external_id": "m1", "merchant": "Otro nombre", "amount": "10,00 €", "card_last4": "1111", "occurred_at": "2026-12-10T12:01:00+01:00"});
    assert_eq!(t.register(FINO, mail_copy).await["result"], "review"); // Possible repeat.
    assert_eq!(value(&t, 1).await, 85_500);
    let last = t.all().await.pop().unwrap()["id"].clone();
    assert_eq!(
        t.resolve(&last, json!({"issue": "duplicate", "action": "different"}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(value(&t, 1).await, 84_500, "once it counts, it comes out");
    assert_eq!(
        t.resolve(&last, json!({"issue": "category", "action": "not_mine"}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(value(&t, 1).await, 85_500, "not mine");

    // The next reading is the truth again.
    t.ok("POST", "/api/accounts/1/reading", json!({"cents": 80_000}))
        .await;
    let a = account(&t, 1).await;
    assert_eq!(
        (a["value_cents"].clone(), a["money"]["estimated"].clone()),
        (json!(80_000), json!(false))
    );
    assert_eq!(a["money"]["reading"]["by"], "person");
}

#[tokio::test]
async fn card_links_are_kept_until_removed_on_purpose() {
    let t = two_accounts().await;
    paid(&t, "10,00 €", "1111", "2026-12-11T09:00:00").await;
    // Saving cards without the field keeps the link.
    t.cards(&["1111", "2222", "3333"]).await;
    assert_eq!(t.get("/api/settings").await["cards"][0]["account_id"], 1);
    assert_eq!(value(&t, 1).await, 99_000);
    // Removing a card only affects new payments: what it paid still came out.
    t.cards(&["2222", "3333"]).await;
    assert_eq!(value(&t, 1).await, 99_000);
    t.cards(&["1111", "2222", "3333"]).await;
    let off = json!([{"last4": "1111", "name": "Diaria", "type": "debit", "account_id": null}]);
    t.ok("PUT", "/api/settings/cards", off).await;
    assert_eq!(
        t.get("/api/settings").await["cards"][0]["account_id"],
        Value::Null
    );
    assert_eq!(
        value(&t, 1).await,
        99_000,
        "unlinking only affects future payments"
    );
    // Only money accounts that exist, and a refusal changes nothing.
    invest(&t, SHARE, 1000, Value::Null).await;
    for account in [3, 99] {
        let bad =
            json!([{"last4": "1111", "name": "Diaria", "type": "debit", "account_id": account}]);
        assert_eq!(
            status(&t, "PUT", "/api/settings/cards", bad).await,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        t.get("/api/settings").await["cards"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn readings_go_forward_and_only_the_latest_can_be_undone() {
    let t = two_accounts().await;
    let undo = "/api/accounts/1/reading";
    assert_eq!(
        status(&t, "DELETE", undo, Value::Null).await,
        StatusCode::CONFLICT
    );

    assert!(stated(&t, "900,00 €", "2026-12-09T12:00:00+01:00")
        .await
        .unwrap_err()
        .contains("más reciente"));
    assert!(stated(&t, "900,00 €", "2027-01-01T12:00:00+01:00")
        .await
        .unwrap_err()
        .contains("futura"));
    assert!(stated(&t, "900,00 €", "2026-12-12")
        .await
        .unwrap_err()
        .contains("zona"));
    for bad in ["1.234", "900,00 USD", "mucho", ""] {
        assert!(
            stated(&t, bad, "2026-12-12T12:00:00+01:00").await.is_err(),
            "{bad}"
        );
    }
    let bare = json!({"cuenta": 1, "saldo": 900});
    assert!(t.tool(FINO, "actualizar_saldo", bare).await.is_err());

    let at = "2026-12-12T12:00:00+01:00";
    assert_eq!(stated(&t, "-12,34 €", at).await.unwrap()["result"], "saved");
    // The same account, amount and time: nothing happens, also written in another zone.
    assert_eq!(
        stated(&t, "-12,34", "2026-12-12T11:00:00Z").await.unwrap()["result"],
        "already"
    );
    assert_eq!(t.count("readings"), 3);
    let a = account(&t, 1).await;
    assert_eq!(a["value_cents"], -1234);
    assert_eq!(
        a["money"],
        json!({"estimated": false, "can_undo": true, "reading": {"cents": -1234, "at": "2026-12-12T12:00:00", "by": "fino"}})
    );
    assert_eq!(
        stated(&t, "0,00 €", "2026-12-13T12:00:00+01:00")
            .await
            .unwrap()["result"],
        "saved"
    );
    assert_eq!(value(&t, 1).await, 0);

    for expected in [-1234, 100_000] {
        t.ok("DELETE", undo, Value::Null).await;
        assert_eq!(value(&t, 1).await, expected);
    }
    assert_eq!(
        status(&t, "DELETE", undo, Value::Null).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        status(&t, "POST", "/api/accounts/99/reading", json!({"cents": 1})).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        status(&t, "POST", undo, json!({"cents": 100_000_000_000_i64})).await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn accounts_are_checked_edited_and_closed() {
    let t = ready().await;
    let new = |name: &str, group: &str, cents: i64, quote: Value, units: Value| json!({"name": name, "group": group, "cents": cents, "quote": quote, "units": units});
    for bad in [
        new(" ", "daily", 1, Value::Null, Value::Null),
        new("A", "daily", 1, json!(SHARE), Value::Null),
        new("A", "daily", 1, Value::Null, json!("1")),
        new("A", "investment", 1, Value::Null, Value::Null),
        new("A", "investment", 1, json!("../x"), Value::Null),
        new("A", "investment", -1, json!(SHARE), Value::Null),
        new("A", "investment", 1, json!(SHARE), json!("1,5")),
        new("A", "investment", 1, json!(SHARE), json!("1.0000001")),
        new("A", "other", 1, Value::Null, Value::Null),
    ] {
        assert_eq!(
            status(&t, "POST", "/api/accounts", bad.clone()).await,
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    assert_eq!(t.count("accounts"), 0);
    t.ok(
        "POST",
        "/api/accounts",
        new("Colchón", "emergency", -500, Value::Null, Value::Null),
    )
    .await;
    t.ok(
        "POST",
        "/api/accounts",
        new("Fondo", "investment", 7000, json!(SHARE), Value::Null),
    )
    .await;
    let edit_to =
        |group: &str, quote: Value| json!({"name": "Nuevo", "group": group, "quote": quote});
    assert_eq!(
        status(
            &t,
            "PUT",
            "/api/accounts/1",
            edit_to("investment", json!(SHARE))
        )
        .await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        status(&t, "PUT", "/api/accounts/2", edit_to("daily", Value::Null)).await,
        StatusCode::BAD_REQUEST
    );
    t.ok("PUT", "/api/accounts/1", edit_to("daily", Value::Null))
        .await;
    let n = networth(&t).await;
    assert_eq!(
        n["groups"],
        json!({"daily": -500, "savings": 0, "reserve": 0, "bills": 0, "emergency": 0, "investment": 7000})
    );
    assert_eq!(n["total_cents"], 6500);

    t.ok("POST", "/api/accounts/1/close", Value::Null).await;
    let n = networth(&t).await;
    assert_eq!(n["total_cents"], 7000);
    assert_eq!(
        (
            n["accounts"][0]["id"].clone(),
            n["accounts"][1]["closed"].clone()
        ),
        (json!(2), json!(true)),
        "closed last"
    );
    assert_eq!(
        n["history"],
        json!([{"date": "2026-12-22", "total_cents": 7000, "groups": {"daily": 0, "savings": 0, "reserve": 0, "bills": 0, "emergency": 0, "investment": 7000}}])
    );
    t.ok("POST", "/api/accounts/1/reopen", Value::Null).await;
    assert_eq!(networth(&t).await["history"][0]["total_cents"], 6500);
}

#[tokio::test]
async fn history_has_one_row_a_day_and_never_rewrites_the_past() {
    let t = two_accounts().await;
    let day = |d: &str| d.parse().unwrap();
    for d in ["2026-09-01", "2026-12-18", "2026-12-20"] {
        wealth::snapshot(&mut t.app.db(), day(d)).unwrap();
    }
    // A later change writes today only, with no row for the days in between.
    paid(&t, "10,00 €", "1111", "2026-12-11T09:00:00").await;
    t.ok("POST", "/api/accounts/2/close", Value::Null).await;
    let history = networth(&t).await["history"].clone();
    let seen: Vec<_> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["date"].as_str().unwrap().to_string(),
                d["total_cents"].as_i64().unwrap(),
            )
        })
        .collect();
    let expected = [
        ("2026-12-18", 150_000),
        ("2026-12-20", 150_000),
        ("2026-12-22", 99_000),
    ];
    assert_eq!(seen, expected.map(|(d, c)| (d.to_string(), c)));
    assert_eq!(
        t.get("/api/networth?days=3").await["history"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        t.get("/api/networth?days=3660").await["history"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    for bad in ["0", "3661", "x"] {
        assert_eq!(
            status(&t, "GET", &format!("/api/networth?days={bad}"), Value::Null).await,
            StatusCode::BAD_REQUEST
        );
    }
}

// ---------- investments ----------

#[tokio::test]
async fn units_are_estimated_from_the_first_price_and_change_by_trade_or_correction() {
    let t = ready().await;
    let given = invest(&t, SHARE, 100_000, json!("3.5")).await;
    let estimated = invest(&t, FUND, 100_000, Value::Null).await;
    let waiting = json!({"value_cents": 100_000, "units": null, "price": null, "price_state": "waiting", "market_cents": 0});
    let keys = [
        "value_cents",
        "units",
        "price",
        "price_state",
        "market_cents",
    ];
    for id in [given, estimated] {
        assert_eq!(pick(&holding(&t, id).await, &keys), waiting);
    }
    assert_eq!(
        units(&t, given, "4", "trade").await,
        StatusCode::CONFLICT,
        "no price yet"
    );

    let fake = Fake::default();
    fake.share("300", "2026-12-21");
    fake.set(FUND, fund_page("64.11", "EUR", "Dec 21 2026"));
    refresh(&t, &fake, 0).await;
    let a = holding(&t, given).await;
    assert_eq!(
        pick(&a, &keys),
        json!({"value_cents": 105_000, "units": "3.5", "price": "300.00", "price_state": "ok", "market_cents": 5000})
    );
    assert_eq!(a["units_estimated"], false);
    let b = holding(&t, estimated).await;
    // 1000.00 / 64.11 = 15.5981906099…
    assert_eq!(
        pick(&b, &keys),
        json!({"value_cents": 100_000, "units": "15.598191", "price": "64.11", "price_state": "ok", "market_cents": 0})
    );
    assert_eq!(
        (b["units_estimated"].clone(), b["price_date"].clone()),
        (json!(true), json!("2026-12-21"))
    );

    // A purchase is money added, not a gain.
    assert_eq!(
        units(&t, given, "4.5", "trade").await,
        StatusCode::NO_CONTENT
    );
    let a = holding(&t, given).await;
    assert_eq!(
        (
            a["value_cents"].clone(),
            a["added_cents"].clone(),
            a["market_cents"].clone()
        ),
        (json!(135_000), json!(30_000), json!(5000))
    );
    assert_eq!(units(&t, given, "4", "trade").await, StatusCode::NO_CONTENT);
    assert_eq!(holding(&t, given).await["added_cents"], 15_000);
    // A wrong number moves the starting value and leaves the rest alone.
    assert_eq!(
        units(&t, estimated, "20", "correction").await,
        StatusCode::NO_CONTENT
    );
    let b = holding(&t, estimated).await;
    assert_eq!(
        pick(
            &b,
            &["value_cents", "start_cents", "added_cents", "market_cents"]
        ),
        json!({"value_cents": 128_220, "start_cents": 128_220, "added_cents": 0, "market_cents": 0})
    );
    assert_eq!(b["units_estimated"], false);
    for (bad, reason) in [("-1", "trade"), ("1", "gift"), ("2000000000", "correction")] {
        assert_eq!(
            units(&t, given, bad, reason).await,
            StatusCode::BAD_REQUEST,
            "{bad} {reason}"
        );
    }
}

#[tokio::test]
async fn half_a_cent_rounds_up_without_floating_point() {
    let t = ready().await;
    let id = invest(&t, SHARE, 0, json!("1")).await;
    let fake = Fake::default();
    fake.share("2.675", "2026-12-21");
    refresh(&t, &fake, 0).await;
    assert_eq!(holding(&t, id).await["value_cents"], 268);
}

#[tokio::test]
async fn prices_are_asked_rarely_and_bring_nothing_but_the_quote() {
    let t = ready().await;
    // Two accounts in the same quote, one request.
    invest(&t, SHARE, 100, json!("1")).await;
    invest(&t, "made.de", 200, json!("2")).await;
    let fake = Fake {
        app: Some(t.app.clone()),
        ..Default::default()
    };
    fake.share("100", "2026-12-21");
    refresh(&t, &fake, 0).await;
    assert_eq!(fake.asked(), [SHARE]);
    refresh(&t, &fake, 5).await;
    assert_eq!(fake.asked(), Vec::<String>::new());
    refresh(&t, &fake, 6).await;
    assert_eq!(fake.asked(), [SHARE]);
    // Closed accounts are not asked about, and reading the page asks nothing.
    t.ok("POST", "/api/accounts/1/close", Value::Null).await;
    t.ok("POST", "/api/accounts/2/close", Value::Null).await;
    networth(&t).await;
    refresh(&t, &fake, 24).await;
    assert_eq!(fake.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn failures_and_strange_answers_keep_the_last_price() {
    let t = ready().await;
    let id = invest(&t, SHARE, 1000, json!("10")).await;
    let fake = Fake::default();
    fake.share("100", "2026-12-16");
    refresh(&t, &fake, 0).await;
    let state = |v: &Value| pick(v, &["price", "price_date", "price_state"]);
    let stale = json!({"price": "100.00", "price_date": "2026-12-16", "price_state": "stale"});
    assert_eq!(
        state(&holding(&t, id).await),
        stale,
        "more than five days old"
    );
    let strange = [
        chart(SHARE, "110", "GBp", "2026-12-21"),
        chart(SHARE, "110", "CHF", "2026-12-21"),
        chart("OTHER.DE", "110", "EUR", "2026-12-21"),
        chart(SHARE, "-110", "EUR", "2026-12-21"),
        chart(SHARE, "0", "EUR", "2026-12-21"),
        chart(SHARE, "\"110\"", "EUR", "2026-12-21"),
        chart(SHARE, "110", "EUR", "2027-03-01"),
        chart(SHARE, "110", "EUR", "2026-12-01"),
        r#"{"chart":{"result":null,"error":{"code":"Not Found"}}}"#.into(),
        "Too Many Requests".into(),
    ];
    for (i, page) in strange.into_iter().enumerate() {
        fake.set(SHARE, page.clone());
        refresh(&t, &fake, 6 * (i as i64 + 1)).await;
        assert_eq!(state(&holding(&t, id).await), stale, "{page}");
    }
    fake.pages.lock().unwrap().clear(); // The network is down.
    refresh(&t, &fake, 100).await;
    assert_eq!(state(&holding(&t, id).await), stale);
    // Payments go on.
    paid(&t, "10,00 €", "1111", "2026-12-21T09:00:00").await;
    assert_eq!(t.all().await.len(), 1);
    fake.share("101", "2026-12-17");
    refresh(&t, &fake, 200).await;
    assert_eq!(
        state(&holding(&t, id).await),
        json!({"price": "101.00", "price_date": "2026-12-17", "price_state": "ok"}),
        "five days is still fine"
    );
}

#[tokio::test]
async fn a_jump_of_forty_percent_waits_for_the_person() {
    let t = ready().await;
    let id = invest(&t, SHARE, 100_000, json!("10")).await;
    let path = format!("/api/accounts/{id}/price");
    let fake = Fake::default();
    fake.share("100", "2026-12-17");
    refresh(&t, &fake, 0).await;
    assert_eq!(
        status(&t, "POST", &path, json!({"accept": true})).await,
        StatusCode::CONFLICT
    );
    fake.share("139.999999", "2026-12-18");
    refresh(&t, &fake, 6).await;
    assert_eq!(holding(&t, id).await["price_state"], "ok");
    fake.share("100", "2026-12-18");
    refresh(&t, &fake, 12).await;

    let keys = ["price", "new_price", "price_state", "value_cents"];
    let held = json!({"price": "100.00", "new_price": "60.00", "price_state": "check", "value_cents": 100_000});
    fake.share("60", "2026-12-19"); // Exactly 40 % down.
    refresh(&t, &fake, 18).await;
    assert_eq!(pick(&holding(&t, id).await, &keys), held);
    t.ok("POST", &path, json!({"accept": false})).await;
    let refused =
        json!({"price": "100.00", "new_price": null, "price_state": "ok", "value_cents": 100_000});
    assert_eq!(pick(&holding(&t, id).await, &keys), refused);
    refresh(&t, &fake, 24).await;
    assert_eq!(
        pick(&holding(&t, id).await, &keys),
        refused,
        "the same price is not asked about again"
    );
    fake.share("60", "2026-12-21");
    refresh(&t, &fake, 30).await;
    assert_eq!(pick(&holding(&t, id).await, &keys), held, "a newer one is");
    t.ok("POST", &path, json!({"accept": true})).await;
    assert_eq!(
        pick(&holding(&t, id).await, &keys),
        json!({"price": "60.00", "new_price": null, "price_state": "ok", "value_cents": 60_000})
    );
}

#[tokio::test]
async fn dollars_become_euros_with_the_rate_of_the_round() {
    let t = ready().await;
    let a = invest(&t, DOLLAR_SHARE, 0, json!("10")).await;
    let b = invest(&t, FUND, 0, json!("1")).await;
    let fake = Fake::default();
    fake.set(
        DOLLAR_SHARE,
        chart(DOLLAR_SHARE, "117.00", "USD", "2026-12-21"),
    );
    fake.set(FUND, fund_page("1,234.56", "USD", "Dec 21 2026"));
    // Without a believable rate there is no price.
    fake.set("EURUSD=X", chart("EURUSD=X", "117", "USD", "2026-12-21"));
    refresh(&t, &fake, 0).await;
    assert_eq!(holding(&t, a).await["price_state"], "waiting");
    fake.asked();
    fake.set("EURUSD=X", chart("EURUSD=X", "1.17", "USD", "2026-12-21"));
    refresh(&t, &fake, 6).await;
    assert_eq!(
        fake.asked(),
        [FUND, "EURUSD=X", DOLLAR_SHARE],
        "one rate for both"
    );
    assert_eq!(
        pick(&holding(&t, a).await, &["price", "value_cents"]),
        json!({"price": "100.00", "value_cents": 100_000})
    );
    assert_eq!(holding(&t, b).await["price"], "1055.179487");
}

#[tokio::test]
async fn another_quote_forgets_the_price_of_the_old_one() {
    let t = ready().await;
    let id = invest(&t, SHARE, 100_000, Value::Null).await;
    let fake = Fake::default();
    fake.share("10", "2026-12-21");
    refresh(&t, &fake, 0).await;
    let body = json!({"name": "Fondo", "group": "investment", "quote": FUND});
    t.ok("PUT", &format!("/api/accounts/{id}"), body).await;
    let a = holding(&t, id).await;
    assert_eq!(
        pick(&a, &["units", "price", "price_state", "value_cents"]),
        json!({"units": null, "price": null, "price_state": "waiting", "value_cents": 100_000})
    );
    fake.set(FUND, fund_page("50", "EUR", "Dec 21 2026"));
    refresh(&t, &fake, 6).await;
    assert_eq!(holding(&t, id).await["units"], "20");
}

// ---------- purposes and goals ----------

async fn goal(t: &T, name: &str, saved: i64, target: Value) -> i64 {
    let body = json!({"name": name, "saved_cents": saved, "target_cents": target});
    t.ok("POST", "/api/goals", body).await["id"]
        .as_i64()
        .unwrap()
}
async fn split(t: &T) -> Value {
    pick(
        &networth(t).await,
        &["available_cents", "free_cents", "short_cents"],
    )
}

#[tokio::test]
async fn what_is_available_leaves_out_bills_goals_and_emergency() {
    let t = ready().await;
    let at = "2026-12-10T12:00:00+01:00";
    import(
        &t,
        json!([
            money("Principal", "daily", 40_000, at),
            money("Hucha", "savings", 100_000, at),
            money("Apartado", "reserve", 7_000, at),
            money("Recibos", "bills", 5_000, at),
            money("Colchón", "emergency", 300_000, at)
        ]),
    );
    let seen = |available: i64, free: i64, short: i64| json!({"available_cents": available, "free_cents": free, "short_cents": short});
    assert_eq!(split(&t).await, seen(140_000, 100_000, 0));
    let trip = goal(&t, "Viaje", 60_000, json!(90_000)).await;
    goal(&t, "Sin meta", 10_000, Value::Null).await;
    assert_eq!(split(&t).await, seen(70_000, 30_000, 0));
    let all = networth(&t).await;
    assert_eq!(all["total_cents"], 452_000, "a goal is not more money");
    assert_eq!(all["groups"]["reserve"], 7_000);
    assert_eq!(all["groups"]["bills"], 5_000);
    assert_eq!(
        all["goals"],
        json!([{"id": trip, "name": "Viaje", "saved_cents": 60_000, "target_cents": 90_000},
               {"id": trip + 1, "name": "Sin meta", "saved_cents": 10_000, "target_cents": null}])
    );

    // The balance no longer covers the goals: nothing free, and the rest of the money is not touched.
    t.ok("POST", "/api/accounts/2/reading", json!({"cents": 50_000}))
        .await;
    assert_eq!(split(&t).await, seen(40_000, 0, 20_000));
    // Overdrawn savings are said as they are.
    t.ok("POST", "/api/accounts/2/reading", json!({"cents": -1_000}))
        .await;
    assert_eq!(split(&t).await, seen(39_000, -1_000, 70_000));
    // Without savings accounts the goals have nothing behind them.
    t.ok("POST", "/api/accounts/2/close", json!({})).await;
    assert_eq!(split(&t).await, seen(40_000, 0, 70_000));
}

#[tokio::test]
async fn goals_are_edited_deleted_and_checked() {
    let t = ready().await;
    let id = goal(&t, "  Viaje  ", 0, Value::Null).await;
    let path = format!("/api/goals/{id}");
    let edited = json!({"name": "Viaje largo", "saved_cents": 5, "target_cents": 10});
    assert_eq!(
        status(&t, "PUT", &path, edited.clone()).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(networth(&t).await["goals"][0]["name"], "Viaje largo");
    for bad in [
        json!({"name": " ", "saved_cents": 5, "target_cents": 10}),
        json!({"name": "x".repeat(61), "saved_cents": 5, "target_cents": 10}),
        json!({"name": "Viaje", "saved_cents": -1, "target_cents": 10}),
        json!({"name": "Viaje", "saved_cents": 5, "target_cents": 0}),
        json!({"name": "Viaje", "saved_cents": i64::MAX, "target_cents": null}),
        json!({"name": "Viaje", "saved_cents": 5, "target_cents": i64::MAX}),
    ] {
        for (method, to) in [("POST", "/api/goals"), ("PUT", path.as_str())] {
            assert_eq!(
                status(&t, method, to, bad.clone()).await,
                StatusCode::BAD_REQUEST,
                "{bad}"
            );
        }
    }
    assert_eq!(networth(&t).await["goals"][0]["saved_cents"], 5);
    assert_eq!(
        status(&t, "DELETE", &path, json!({})).await,
        StatusCode::NO_CONTENT
    );
    for method in ["DELETE", "PUT"] {
        assert_eq!(
            status(&t, method, &path, edited.clone()).await,
            StatusCode::NOT_FOUND
        );
    }
    for _ in 0..50 {
        goal(&t, "Hucha", 0, Value::Null).await;
    }
    assert_eq!(
        status(&t, "POST", "/api/goals", edited).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(t.count("goals"), 50);
}

#[tokio::test]
async fn moving_an_account_to_bills_keeps_its_balance_its_card_and_its_past() {
    let t = two_accounts().await;
    paid(&t, "10,00 €", "2222", "2026-12-11T09:00:00+01:00").await;
    let before = account(&t, 2).await;
    let body = json!({"name": "Recibos", "group": "bills", "quote": null});
    t.ok("PUT", "/api/accounts/2", body).await;
    let after = account(&t, 2).await;
    assert_eq!(after["group"], "bills");
    assert_eq!(after["value_cents"], 49_000);
    assert_eq!(before["value_cents"], after["value_cents"]);
    assert_eq!(before["money"], after["money"]);
    let wrong = json!({"name": "Recibos", "group": "investment", "quote": FUND});
    assert_eq!(
        status(&t, "PUT", "/api/accounts/2", wrong).await,
        StatusCode::BAD_REQUEST
    );
}

// ---------- agents and starting data ----------

#[tokio::test]
async fn only_fino_sees_and_calls_the_net_worth_tools() {
    let t = two_accounts().await;
    let names = |v: &Value| {
        v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let both = ["ver_patrimonio", "actualizar_saldo"];
    let dot = names(&t.rpc(DOT, "tools/list", json!({})).await.1);
    let fino = names(&t.rpc(FINO, "tools/list", json!({})).await.1);
    assert!(
        both.iter()
            .all(|n| !dot.contains(&n.to_string()) && fino.contains(&n.to_string())),
        "{dot:?} {fino:?}"
    );
    assert_eq!(fino.len(), dot.len() + 2);
    let args = [json!({}), json!({"cuenta": 1, "saldo": "1,00 €"})];
    for (name, args) in both.into_iter().zip(args) {
        let (_, answer) = t
            .rpc(DOT, "tools/call", json!({"name": name, "arguments": args}))
            .await;
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
    assert_eq!(t.count("readings"), 2);

    let seen = t.tool(FINO, "ver_patrimonio", json!({})).await.unwrap();
    assert_eq!(
        seen["accounts"][0],
        json!({"id": 1, "name": "Diaria", "group": "daily", "value_cents": 100_000, "estimated": false, "reading_at": "2026-12-10T12:00:00", "price_date": null})
    );
    assert_eq!(seen["groups"]["savings"], 50_000);
    invest(&t, SHARE, 1, Value::Null).await;
    let not_money = json!({"cuenta": 3, "saldo": "1,00 €"});
    assert!(t
        .tool(FINO, "actualizar_saldo", not_money)
        .await
        .unwrap_err()
        .contains("inversión"));
}

#[tokio::test]
async fn import_takes_all_or_nothing_and_never_repeats_what_it_read() {
    let t = ready().await;
    let now = t.app.now();
    let run = |text: &str| wealth::import(&mut t.app.db(), now, text).map_err(|e| e.1);
    let good = money("Secreta", "daily", 123_456, "2026-12-01T12:00:00+01:00");
    let fund = json!({"name": "Fondo", "group": "investment", "quote": FUND, "units": "2.5", "cents": 5000, "at": "2026-12-01T12:00:00+01:00"});
    for bad in [
        "Secreta 123456".to_string(),
        json!([{"name": "Secreta", "group": "daily", "cents": "123456", "at": "x"}]).to_string(),
        json!([good, money("Secreta", "daily", 123_456, "2026-12-01")]).to_string(),
        json!([
            good,
            money("Secreta", "daily", 123_456, "2027-12-01T12:00:00+01:00")
        ])
        .to_string(),
        json!([
            good,
            money("", "daily", 123_456, "2026-12-01T12:00:00+01:00")
        ])
        .to_string(),
    ] {
        let error = run(&bad).unwrap_err();
        assert!(
            !error.contains("123") && !error.contains("Secreta"),
            "{error}"
        );
        assert_eq!(t.count("accounts"), 0, "{bad}");
    }
    assert_eq!(run(&json!([good, fund]).to_string()), Ok(2));
    assert!(run(&json!([good]).to_string())
        .unwrap_err()
        .contains("Ya hay cuentas"));
    assert_eq!(t.count("accounts"), 2);
}

#[tokio::test]
async fn a_split_changes_the_pieces_and_not_the_result() {
    let keys = [
        "value_cents",
        "units",
        "start_cents",
        "added_cents",
        "market_cents",
        "price_state",
    ];
    // Ten for one, with the price waiting; three for two, with the price already in; and before the price.
    for (new_price, units_after, early) in [
        ("33", "10", false),
        ("220", "1.5", false),
        ("33", "10", true),
    ] {
        let t = ready().await;
        let id = invest(&t, SHARE, 30_000, json!("1")).await;
        assert_eq!(
            units(&t, id, "10", "split").await,
            StatusCode::CONFLICT,
            "no price yet"
        );
        let fake = Fake::default();
        fake.share("300", "2026-12-20");
        refresh(&t, &fake, 0).await;
        if early {
            assert_eq!(
                units(&t, id, units_after, "split").await,
                StatusCode::NO_CONTENT
            );
        }
        fake.share(new_price, "2026-12-21");
        refresh(&t, &fake, 7).await;
        if early {
            let accept = json!({"accept": true});
            let path = format!("/api/accounts/{id}/price");
            assert_eq!(
                status(&t, "POST", &path, accept).await,
                StatusCode::NO_CONTENT
            );
        } else {
            assert_eq!(
                units(&t, id, units_after, "split").await,
                StatusCode::NO_CONTENT
            );
        }
        assert_eq!(
            pick(&holding(&t, id).await, &keys),
            json!({"value_cents": 33_000, "units": units_after, "start_cents": 30_000, "added_cents": 0, "market_cents": 3_000, "price_state": "ok"}),
            "{new_price} {early}"
        );
    }
}

#[tokio::test]
async fn fino_cannot_touch_a_closed_account() {
    let t = two_accounts().await;
    assert_eq!(
        status(&t, "POST", "/api/accounts/1/close", json!({})).await,
        StatusCode::NO_CONTENT
    );
    assert!(stated(&t, "5,00 €", "2026-12-22T09:00:00+01:00")
        .await
        .is_err());
}
