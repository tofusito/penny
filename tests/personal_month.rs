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

    let mut income_id = Value::Null;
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
        let saved = t.ok("POST", "/api/payments", p).await;
        if kind == "income" {
            income_id = saved["id"].clone();
        }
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
            "account_id":personal,"income_cents":900,"income_payment_ids":[income_id],
            "budget_cents":44900,"spent_cents":1100,"left_cents":43800,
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
    let personal = account(&t, "Revolut Personal", "daily").await;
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
            "account_id":personal,"income_cents":0,"income_payment_ids":[],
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

#[tokio::test]
async fn only_live_extra_income_in_the_wallet_raises_its_budget() {
    let t = ready().await;
    let wallet = account(&t, "Revolut Personal", "daily").await;
    let other = account(&t, "Cuenta Nómina", "daily").await;
    let entry = |name, amount, kind, when, account: &Value| {
        let mut p = edit(name, amount, when);
        p["kind"] = json!(kind);
        p["card_last4"] = Value::Null;
        p["account_id"] = account.clone();
        p
    };
    let add = |p| async { t.ok("POST", "/api/payments", p).await["id"].clone() };
    let sale = add(entry(
        "Venta inventada",
        1200,
        "income",
        "2026-12-10",
        &wallet,
    ))
    .await;
    let gift = add(entry(
        "Regalo inventado",
        400,
        "income",
        "2026-12-11",
        &wallet,
    ))
    .await;
    let deleted = add(entry(
        "Ingreso borrado",
        100,
        "income",
        "2026-12-12",
        &wallet,
    ))
    .await;
    t.ok("DELETE", &format!("/api/payments/{deleted}"), Value::Null)
        .await;
    let mut foreign = entry(
        "Ingreso pendiente de conversión",
        700,
        "income",
        "2026-12-13",
        &wallet,
    );
    foreign["currency"] = json!("USD");
    add(foreign).await;
    add(entry(
        "Ingreso ajeno a la cuenta",
        200,
        "income",
        "2026-12-14",
        &other,
    ))
    .await;
    add(entry(
        "Ingreso anterior",
        300,
        "income",
        "2026-11-14",
        &wallet,
    ))
    .await;

    let notice = json!({"source":"email","external_id":"venta-ficticia","merchant":"Venta inventada",
        "amount":"12,00 €","kind":"income","account_name":"Revolut Personal","occurred_at":"2026-12-10"});
    assert_eq!(t.register(FINO, notice.clone()).await["id"], sale);
    assert_eq!(t.register(DOT, notice).await["result"], "already");

    let purchase = add(entry(
        "Compra compartida",
        800,
        "purchase",
        "2026-12-15",
        &wallet,
    ))
    .await;
    let mut payback = entry("Parte devuelta", 200, "payback", "2026-12-16", &wallet);
    payback["purchase_id"] = purchase;
    add(payback).await;
    add(entry(
        "Devolución de tienda",
        100,
        "refund",
        "2026-12-17",
        &wallet,
    ))
    .await;
    t.ok("POST", "/api/transfers", json!({
        "key":"traspaso-ficticio","from_account_id":other,"to_account_id":wallet,"cents":900,"on":"2026-12-18"
    })).await;

    let before = t.month("2026-12").await;
    assert_eq!(before["personal"]["income_cents"], 1600);
    assert_eq!(
        before["personal"]["income_payment_ids"],
        json!([gift, sale])
    );
    assert_eq!(before["personal"]["budget_cents"], Value::Null);
    assert_eq!(before["personal"]["left_cents"], Value::Null);
    for id in [gift, sale] {
        assert_eq!(
            before["payments"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["id"] == id)
                .count(),
            1
        );
    }

    t.ok(
        "PUT",
        "/api/plan/2026-12",
        json!({"salary_cents":5000,"allocations":[],"caps":{}}),
    )
    .await;
    assert_eq!(t.month("2026-12").await["personal"]["budget_cents"], 6600);
    t.ok(
        "PUT",
        "/api/payroll/2026-12",
        json!({"received_cents":6000,"parts":[]}),
    )
    .await;
    t.ok(
        "PUT",
        "/api/payroll/2026-12/payday",
        json!({"account_id":wallet,"on":"2026-12-20"}),
    )
    .await;
    let month = t.month("2026-12").await;
    assert_eq!(month["personal"]["income_cents"], 1600);
    assert_eq!(month["personal"]["budget_cents"], 7600);
    assert_eq!(month["personal"]["spent_cents"], 500);
    assert_eq!(month["personal"]["left_cents"], 7100);
    assert_eq!(month["income_cents"], 1800);
    assert_eq!(month["spent_cents"], 500);
}
