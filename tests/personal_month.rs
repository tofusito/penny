mod common;

use common::*;
use serde_json::{json, Value};

async fn account(t: &T, name: &str, group: &str) -> Value {
    t.ok(
        "POST",
        "/api/accounts",
        json!({"name":name,"group":group,"cents":0}),
    )
    .await["id"]
        .clone()
}

#[tokio::test]
async fn personal_uses_historical_routing_and_net_spending_only_on_the_web() {
    let t = ready().await;
    let joint = account(&t, "Revolut Conjunta", "daily").await;
    let personal = account(&t, "Revolut Pérsonal", "daily").await;
    let payroll = account(&t, "Santander Cuenta Nómina", "daily").await;
    let savings = account(&t, "Ahorros", "savings").await;
    let link = |id: &Value| json!([{"last4":"1111","name":"Tarjeta ficticia","type":"debit","account_id":id}]);
    t.ok("PUT", "/api/settings/cards", link(&personal)).await;

    for (date, amount) in [
        ("2026-11-20", "3,00 €"),
        ("2026-11-25", "8,00 €"),
        ("2026-12-10", "10,00 €"),
    ] {
        t.iphone(wallet(
            "Tienda inventada",
            amount,
            "1111",
            &format!("{date}T10:00:00"),
        ))
        .await;
    }
    t.ok("PUT", "/api/settings/cards", link(&joint)).await;
    t.iphone(wallet(
        "Compra conjunta",
        "7,00 €",
        "1111",
        "2026-12-11T10:00:00",
    ))
    .await;

    for (id, kind, amount, mine) in [
        (&personal, "purchase", 1000, json!(300)),
        (&personal, "refund", 200, Value::Null),
        (&personal, "income", 900, Value::Null),
        (&personal, "transfer", 100, Value::Null),
        (&payroll, "purchase", 1400, Value::Null),
        (&savings, "purchase", 400, Value::Null),
        (&Value::Null, "purchase", 800, Value::Null),
    ] {
        let mut p = edit("Cargo inventado", amount, "2026-12-15");
        p["account_id"] = id.clone();
        p["card_last4"] = Value::Null;
        p["kind"] = json!(kind);
        p["mine_cents"] = mine;
        t.ok("POST", "/api/payments", p).await;
    }
    let mut previous_joint = edit("Cargo conjunto anterior", 600, "2026-11-18");
    previous_joint["account_id"] = joint;
    previous_joint["card_last4"] = Value::Null;
    t.ok("POST", "/api/payments", previous_joint).await;

    t.ok(
        "PUT",
        "/api/payroll/2026-12",
        json!({"received_cents":60000,"parts":[{"name":"Facturas","cents":16000}]}),
    )
    .await;

    let month = t.month("2026-12").await;
    assert_eq!(month["spent_cents"], 4400);
    assert_eq!(month["previous_cents"], 900);
    assert_eq!(
        month["personal"],
        json!({
            "budget_cents":44000,"spent_cents":1100,"left_cents":42900,
            "previous_cents":300,"bills_spent_cents":1400,"bills_budget_cents":16000
        })
    );
    assert_eq!(t.month("2026-11").await["personal"]["spent_cents"], 1100);
    for agent in [FINO, DOT] {
        let m = t
            .tool(agent, "ver_mes", json!({"month":"2026-12"}))
            .await
            .unwrap();
        assert!(m.get("personal").is_none());
        assert_eq!(m["spent_cents"], 4400);
    }
}

#[tokio::test]
async fn personal_requires_identification_and_uses_only_this_months_budget() {
    let t = ready().await;
    account(&t, "Revolut Conjunta", "daily").await;
    account(&t, "Revolut Personal", "savings").await;
    assert_eq!(t.month("2026-12").await["personal"], Value::Null);
    account(&t, "Revolut Personal", "daily").await;
    let bills = account(&t, "Banco de recibos ficticio", "bills").await;
    account(&t, "Cuenta conjunta", "bills").await;
    let mut p = edit("Recibo inventado", 500, "2026-12-20");
    p["account_id"] = bills;
    p["card_last4"] = Value::Null;
    t.ok("POST", "/api/payments", p).await;
    let m = t.month("2026-12").await;
    assert_eq!(
        m["personal"],
        json!({
            "budget_cents":null,"spent_cents":0,"left_cents":null,
            "previous_cents":null,"bills_spent_cents":500,"bills_budget_cents":16000
        })
    );

    t.ok("PUT", "/api/plan/2026-11",
        json!({"salary_cents":50000,"allocations":[{"name":"Ahorro","cents":8000,"kind":"savings"}],"caps":{}})).await;
    t.ok(
        "PUT",
        "/api/payroll/2026-11",
        json!({"received_cents":30000,"parts":[]}),
    )
    .await;
    assert_eq!(t.month("2026-12").await["personal"]["budget_cents"], 42000);
    t.ok(
        "PUT",
        "/api/payroll/2026-12",
        json!({"received_cents":null,"parts":[]}),
    )
    .await;
    assert_eq!(t.month("2026-12").await["personal"]["left_cents"], 42000);
    t.ok(
        "PUT",
        "/api/payroll/2026-12",
        json!({"received_cents":0,"parts":[]}),
    )
    .await;
    assert_eq!(t.month("2026-12").await["personal"]["budget_cents"], 0);

    account(&t, "Cuenta Nómina", "daily").await;
    account(&t, "Santander Cuenta Nómina", "bills").await;
    assert_eq!(
        t.month("2026-12").await["personal"]["bills_spent_cents"],
        Value::Null
    );
    account(&t, "REVOLUT - PERSONAL", "daily").await;
    assert_eq!(t.month("2026-12").await["personal"], Value::Null);
}
