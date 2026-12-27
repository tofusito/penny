//! Eating out and going for a drink have separate categories and a single spending total.
mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

#[tokio::test]
async fn editing_an_old_payment_keeps_the_others_rules_and_caps() {
    let t = ready().await;
    let plan = |caps| json!({"salary_cents":null,"allocations":[],"caps":caps});
    t.ok("PUT", "/api/plan/2026-11", plan(json!({"fuera":5000})))
        .await;
    t.ok(
        "PUT",
        "/api/rules",
        json!({"merchant":"Café Ficticio","category":"fuera"}),
    )
    .await;
    let rules = t.get("/api/settings").await["rules"].clone();
    let mut previous = edit("Café Ficticio", 450, "2026-11-18");
    previous["category"] = json!("fuera");
    let id = t.ok("POST", "/api/payments", previous.clone()).await["id"].clone();
    let mut other = edit("Restaurante Inventado", 1850, "2026-11-20");
    other["category"] = json!("fuera");
    let other_id = t.ok("POST", "/api/payments", other).await["id"].clone();
    let other_path = format!("/api/payments/{other_id}");
    let other_before = t.get(&other_path).await;

    let old_month = t.month("2026-11").await;
    assert_eq!(old_month["plan"]["caps"], json!({"fuera":5000}));
    assert_eq!(old_month["pockets"].as_array().unwrap().len(), 1);
    previous["category"] = json!("tomar");
    t.ok("PUT", &format!("/api/payments/{id}"), previous).await;
    let month = t.month("2026-11").await;
    assert_eq!(month["spent_cents"], 2300);
    assert_eq!(month["plan"], old_month["plan"]);
    assert_eq!(
        month["pockets"],
        json!([
            {"category":"fuera","spent_cents":1850,"cap_cents":5000,"count":1},
            {"category":"tomar","spent_cents":450,"cap_cents":null,"count":1}
        ])
    );
    assert_eq!(t.get(&other_path).await, other_before);
    assert_eq!(t.get("/api/settings").await["rules"], rules);

    t.ok(
        "PUT",
        "/api/plan/2026-12",
        plan(json!({"fuera":6000,"tomar":1500})),
    )
    .await;
    assert_eq!(
        t.month("2026-12").await["plan"]["caps"],
        json!({"fuera":6000,"tomar":1500})
    );
    assert_eq!(
        t.month("2026-11").await["plan"]["caps"],
        json!({"fuera":5000})
    );
    assert_eq!(
        t.get("/api/payments?category=tomar").await["items"][0]["id"],
        id
    );
    let year = t.get("/api/year/2026").await;
    assert_eq!(
        year["months"][10]["by_category"],
        json!({"fuera":1850,"tomar":450})
    );
    assert_eq!(year["spent_cents"], 2300);
    let history = t.get("/api/history?months=2").await;
    assert_eq!(history[0]["by_category"], json!({"fuera":1850,"tomar":450}));

    t.iphone(wallet(
        "Café Ficticio",
        "2,50 €",
        "1111",
        "2026-12-20T10:00:00",
    ))
    .await;
    assert_eq!(t.month("2026-12").await["payments"][0]["category"], "fuera");
}

#[tokio::test]
async fn agents_can_propose_tomar_but_only_the_person_can_confirm_it() {
    let t = ready().await;
    for (agent, date) in [(FINO, "2026-12-10"), (DOT, "2026-12-12")] {
        let tools = t.rpc(agent, "tools/list", json!({})).await.1;
        let tools = tools["result"]["tools"].as_array().unwrap();
        for name in ["registrar_pago", "proponer_categoria"] {
            let tool = tools.iter().find(|t| t["name"] == name).unwrap();
            let category = &tool["inputSchema"]["properties"]["category"];
            assert!(category["enum"]
                .as_array()
                .unwrap()
                .contains(&json!("tomar")));
            assert!(category["description"]
                .as_str()
                .unwrap()
                .contains("No deduzcas"));
        }
        let mut notice = mail(&format!("mail-{date}"), "Bar Inventado", "2,00 €", date);
        notice["category"] = json!("tomar");
        let done = t.register(agent, notice).await;
        assert_eq!(done["result"], "review");
        let id = &done["id"];
        let path = format!("/api/payments/{id}");
        let payment = t.get(&path).await;
        assert_eq!(payment["category"], Value::Null);
        assert_eq!(payment["proposal"]["category"], "tomar");
        assert!(t
            .tool(
                agent,
                "proponer_categoria",
                json!({"id":id,"category":"tomar"})
            )
            .await
            .is_ok());
        assert_eq!(t.get(&path).await["category"], Value::Null);
        assert_eq!(
            t.resolve(
                id,
                json!({"issue":"category","category":"tomar","remember":false})
            )
            .await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(t.get(&path).await["category"], "tomar");
    }

    t.iphone(wallet(
        "Café Sin Regla",
        "1,50 €",
        "1111",
        "2026-12-20T10:00:00",
    ))
    .await;
    let p = &t.month("2026-12").await["payments"][0];
    assert_eq!(p["category"], Value::Null);
    assert!(issues(p).contains(&"category"));
}
