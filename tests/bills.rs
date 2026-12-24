//! Credit cards that count by their monthly bill.
mod common;
use common::*;
use serde_json::{json, Value};

/// 1111 is debit and 3333 is credit, both out of account 1 with 1.000,00 € on the 10th at noon.
async fn by_bill(on: Value) -> T {
    let t = ready().await;
    let now = t.app.now();
    let list = json!([{"name": "Diaria", "group": "daily", "cents": 100_000, "at": "2026-12-10T12:00:00+01:00"}]);
    app::wealth::import(&mut t.app.db(), now, &list.to_string()).unwrap();
    choose(&t, on).await;
    t
}
async fn choose(t: &T, on: Value) {
    let mut credit = json!({"last4": "3333", "name": "Crédito", "type": "credit", "account_id": 1});
    if !on.is_null() {
        credit["by_bill"] = on;
    }
    let debit = json!({"last4": "1111", "name": "Diaria", "type": "debit", "account_id": 1});
    t.ok("PUT", "/api/settings/cards", json!([debit, credit]))
        .await;
}
async fn add(t: &T, cents: i64, card: &str, category: Value) -> Value {
    let mut p = edit("Tienda Inventada", cents, "2026-12-15T10:00:00");
    (p["card_last4"], p["category"]) = (json!(card), category);
    let id = t.ok("POST", "/api/payments", p).await["id"].clone();
    t.get(&format!("/api/payments/{id}")).await
}
async fn totals(t: &T) -> (i64, i64) {
    let worth = t.get("/api/networth").await;
    (
        t.month("2026-12").await["spent_cents"].as_i64().unwrap(),
        worth["accounts"][0]["value_cents"].as_i64().unwrap(),
    )
}

#[tokio::test]
async fn only_the_bill_counts_and_leaves_the_account() {
    let t = by_bill(json!(true)).await;
    let bought = add(&t, 4000, "3333", Value::Null).await;
    assert_eq!(
        (&bought["counts"], &bought["on_bill"], &bought["own_cents"]),
        (&json!(false), &json!(true), &json!(4000))
    );
    assert!(issues(&bought).is_empty(), "nothing to decide");
    assert_eq!(totals(&t).await, (0, 100_000));
    assert!(t.get("/api/review").await.as_array().unwrap().is_empty());

    add(&t, 1000, "1111", json!("super")).await;
    let bill = add(&t, 4000, "1111", json!("credito")).await;
    assert_eq!(
        (&bill["counts"], &bill["on_bill"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(totals(&t).await, (5000, 95_000));
    // Saved with the credit card by mistake, the bill still counts.
    add(&t, 700, "3333", json!("credito")).await;
    assert_eq!(totals(&t).await, (5700, 94_300));
}

#[tokio::test]
async fn it_is_chosen_per_card_and_can_be_undone() {
    let t = by_bill(Value::Null).await;
    add(&t, 4000, "3333", json!("ocio")).await;
    assert_eq!(totals(&t).await, (4000, 96_000), "each purchase by default");
    choose(&t, json!(true)).await;
    assert_eq!(totals(&t).await, (0, 100_000));
    choose(&t, Value::Null).await;
    assert_eq!(
        totals(&t).await,
        (0, 100_000),
        "not sent: keeps what was chosen"
    );
    assert_eq!(t.get("/api/settings").await["cards"][1]["by_bill"], true);
    choose(&t, json!(false)).await;
    assert_eq!(totals(&t).await, (4000, 96_000));

    // Never on a debit card.
    let debit = json!([{"last4": "1111", "name": "Diaria", "type": "debit", "by_bill": true}]);
    t.ok("PUT", "/api/settings/cards", debit).await;
    assert_eq!(t.get("/api/settings").await["cards"][0]["by_bill"], false);
}

#[tokio::test]
async fn a_notice_of_the_bill_counts_only_when_its_purchases_do_not() {
    for (on, expected) in [(true, ("purchase", true)), (false, ("settlement", false))] {
        let t = by_bill(json!(on)).await;
        t.iphone(json!({"source": "wallet", "merchant": "Recibo de tarjeta de crédito", "amount": "40,00 €", "card": "1111", "occurred_at": "2026-12-20T09:00:00"})).await;
        let p = t.month("2026-12").await["payments"][0].clone();
        assert_eq!(
            (p["kind"].as_str().unwrap(), p["counts"].as_bool().unwrap()),
            expected
        );
        if on {
            assert_eq!(p["category"], "credito");
        }
    }
}
