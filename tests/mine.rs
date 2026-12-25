//! FINO may say how much of a purchase is the person's. Nobody else can.
mod common;
use common::*;
use serde_json::{json, Value};

fn purchase(id: &str, mine: Value) -> Value {
    json!({"source": "email", "external_id": id, "merchant": "Tienda Inventada", "amount": "40,00 €",
        "card_last4": "1111", "occurred_at": "2026-12-15T10:00:00", "mine_cents": mine})
}

#[tokio::test]
async fn only_fino_has_the_field() {
    let t = ready().await;
    for (key, has) in [(FINO, true), (DOT, false)] {
        let (_, v) = t.rpc(key, "tools/list", json!({})).await;
        let tools = v["result"]["tools"].as_array().unwrap();
        let tool = tools
            .iter()
            .find(|x| x["name"] == "registrar_pago")
            .unwrap();
        let field = &tool["inputSchema"]["properties"]["mine_cents"];
        assert_eq!(!field.is_null(), has);
    }
    for mine in [json!(1000), json!(null)] {
        assert!(t
            .tool(DOT, "registrar_pago", purchase("d", mine))
            .await
            .is_err());
    }
    assert_eq!(t.count("payments"), 0);
    t.register(FINO, purchase("f", json!(1500))).await;
    let p = &t.all().await[0];
    assert_eq!(
        (&p["mine_cents"], &p["eur_cents"]),
        (&json!(1500), &json!(4000))
    );
    assert_eq!(t.month("2026-12").await["spent_cents"], 1500);
}

#[tokio::test]
async fn it_has_to_fit_the_purchase() {
    let t = ready().await;
    for mine in [json!(-1), json!(4001)] {
        let args = purchase("a", mine.clone());
        assert!(
            t.tool(FINO, "registrar_pago", args).await.is_err(),
            "{mine}"
        );
    }
    let mut refund = purchase("b", json!(100));
    refund["kind"] = json!("refund");
    assert!(t.tool(FINO, "registrar_pago", refund).await.is_err());
    let mut dollars = purchase("c", json!(100));
    dollars["amount"] = json!("40,00 USD");
    assert!(t.tool(FINO, "registrar_pago", dollars).await.is_err());
    assert_eq!(t.count("payments"), 0);
}

#[tokio::test]
async fn reading_the_mail_again_fills_it_once() {
    let t = ready().await;
    t.register(FINO, purchase("m", json!(null))).await;
    t.register(FINO, purchase("m", json!(1500))).await;
    t.register(FINO, purchase("m", json!(2500))).await;
    assert_eq!(t.all().await.len(), 1);
    assert_eq!(t.all().await[0]["mine_cents"], 1500);
}
