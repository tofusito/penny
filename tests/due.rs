//! What the month says is still to be written down, on made-up days.
mod common;
use app::store;
use common::*;
use serde_json::{json, Value};

/// What the month would say on that day.
fn due(t: &T, today: &str, month: &str) -> Value {
    let month = store::month(&t.app.db(), today.parse().unwrap(), month).unwrap();
    serde_json::to_value(month).unwrap()["due"].clone()
}
fn keys(t: &T, today: &str) -> Vec<String> {
    due(t, today, &today[..7])
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["key"].as_str().unwrap().to_string())
        .collect()
}
async fn payroll(t: &T, month: &str) {
    let body = json!({"received_cents": 200_000, "parts": []});
    t.ok("PUT", &format!("/api/payroll/{month}"), body).await;
}
async fn home() -> T {
    let t = ready().await;
    let list = json!([{"name": "Diaria", "group": "daily", "cents": 100_000, "at": "2026-09-01T12:00:00+02:00"}]);
    let now = t.app.now();
    app::wealth::import(&mut t.app.db(), now, &list.to_string()).unwrap();
    t
}
async fn marked(t: &T, month: &str, on: &str) {
    payroll(t, month).await;
    let body = json!({"account_id": 1, "on": on});
    t.ok("PUT", &format!("/api/payroll/{month}/payday"), body)
        .await;
}

#[tokio::test]
async fn no_earlier_payroll_no_warning() {
    let t = home().await;
    assert_eq!(keys(&t, "2026-12-31"), [""; 0]);
    payroll(&t, "2026-12").await;
    assert_eq!(keys(&t, "2026-12-31"), [""; 0]);
}

#[tokio::test]
async fn without_a_marked_day_it_starts_on_the_twentieth() {
    let t = home().await;
    payroll(&t, "2026-11").await;
    assert_eq!(keys(&t, "2026-12-19"), [""; 0]);
    assert_eq!(
        due(&t, "2026-12-20", "2026-12"),
        json!([{"kind": "payday", "key": "payday-2026-12", "month": "2026-12"}])
    );
    // Only the month one is in asks.
    assert_eq!(due(&t, "2026-12-20", "2026-11"), json!([]));
    assert_eq!(due(&t, "2026-12-20", "2027-01"), json!([]));
    marked(&t, "2026-12", "2026-12-20").await;
    assert_eq!(keys(&t, "2026-12-21"), [""; 0]);
}

#[tokio::test]
async fn the_day_before_the_last_one_and_short_months() {
    let t = home().await;
    marked(&t, "2026-10", "2026-10-31").await;
    assert_eq!(keys(&t, "2026-11-28"), [""; 0]);
    assert_eq!(keys(&t, "2026-11-29"), ["payday-2026-11"]);
    assert_eq!(keys(&t, "2027-02-26"), [""; 0]);
    assert_eq!(keys(&t, "2027-02-27"), ["payday-2027-02"]);
}

#[tokio::test]
async fn dismissing_hides_that_one_until_taken_back() {
    let t = home().await;
    payroll(&t, "2026-11").await;
    let path = "/api/due/payday-2026-12/dismissed";
    for _ in 0..2 {
        t.ok("PUT", path, Value::Null).await;
    }
    assert_eq!(keys(&t, "2026-12-22"), [""; 0]);
    assert_eq!(keys(&t, "2027-01-22"), ["payday-2027-01"]);
    t.ok("DELETE", path, Value::Null).await;
    assert_eq!(keys(&t, "2026-12-22"), ["payday-2026-12"]);
    for key in ["payday-2026-13", "bill-12-2026-12", "otra"] {
        let (status, _) = t
            .call("PUT", &format!("/api/due/{key}/dismissed"), Value::Null)
            .await;
        assert_eq!(status.as_u16(), 400, "{key}");
    }
}

/// 1111 is debit; 3333 and, if asked, 4444 are credit cards that count by their bill.
async fn credit(two: bool) -> T {
    let t = home().await;
    let card = |last4: &str, kind: &str| json!({"last4": last4, "name": format!("Tarjeta {last4}"), "type": kind, "account_id": 1});
    let mut cards = vec![card("1111", "debit")];
    for last4 in if two {
        &["3333", "4444"][..]
    } else {
        &["3333"]
    } {
        let mut c = card(last4, "credit");
        c["by_bill"] = json!(true);
        cards.push(c);
    }
    t.ok("PUT", "/api/settings/cards", json!(cards)).await;
    t
}
async fn pay(t: &T, card: Value, category: &str, at: &str) -> Value {
    let mut p = edit("Banco Inventado", 12_300, at);
    (p["card_last4"], p["category"]) = (card, json!(category));
    t.ok("POST", "/api/payments", p).await["id"].clone()
}

#[tokio::test]
async fn a_bill_is_expected_from_the_day_of_the_last_one() {
    let t = credit(false).await;
    assert_eq!(keys(&t, "2026-12-22"), [""; 0]);
    pay(&t, json!("3333"), "credito", "2026-11-12T10:00:00").await;
    assert_eq!(keys(&t, "2026-12-11"), [""; 0]);
    assert_eq!(
        due(&t, "2026-12-12", "2026-12"),
        json!([{"kind": "bill", "key": "bill-3333-2026-12", "month": "2026-12", "last4": "3333", "name": "Tarjeta 3333"}])
    );
    t.ok("PUT", "/api/due/bill-3333-2026-12/dismissed", Value::Null)
        .await;
    assert_eq!(keys(&t, "2026-12-12"), [""; 0]);
}

#[tokio::test]
async fn with_no_bill_yet_an_earlier_purchase_is_enough() {
    let t = credit(false).await;
    pay(&t, json!("3333"), "otros", "2026-11-25T10:00:00").await;
    assert_eq!(keys(&t, "2026-12-01"), ["bill-3333-2026-12"]);
}

#[tokio::test]
async fn the_bill_of_the_card_itself_is_enough_and_a_deleted_one_is_not() {
    let t = credit(true).await;
    pay(&t, json!("3333"), "credito", "2026-11-12T10:00:00").await;
    pay(&t, json!("4444"), "credito", "2026-11-12T11:00:00").await;
    let id = pay(&t, json!("3333"), "credito", "2026-12-12T10:00:00").await;
    assert_eq!(keys(&t, "2026-12-13"), ["bill-4444-2026-12"]);
    t.ok("DELETE", &format!("/api/payments/{id}"), Value::Null)
        .await;
    assert_eq!(
        keys(&t, "2026-12-13"),
        ["bill-3333-2026-12", "bill-4444-2026-12"]
    );
}

#[tokio::test]
async fn a_bill_paid_from_the_debit_card_counts() {
    for two in [false, true] {
        let t = credit(two).await;
        pay(&t, json!("1111"), "credito", "2026-11-12T10:00:00").await;
        assert_eq!(keys(&t, "2026-12-13").len(), if two { 2 } else { 1 });
        pay(&t, json!("1111"), "credito", "2026-12-12T10:00:00").await;
        assert_eq!(keys(&t, "2026-12-13"), [""; 0], "two cards: {two}");
    }
}
