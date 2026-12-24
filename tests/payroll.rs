//! The payroll calculator keeps what is written and touches nothing else.
mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

#[tokio::test]
async fn it_starts_empty_and_keeps_the_last_one() {
    let t = ready().await;
    let empty = json!({"received_cents": null, "parts": []});
    assert_eq!(t.get("/api/payroll").await, empty);
    let half = json!({"received_cents": 200000, "parts": [{"name": "Piso inventado", "cents": 70050}, {"name": "", "cents": null}]});
    for p in [&half, &empty, &half] {
        t.ok("PUT", "/api/payroll", p.clone()).await;
        assert_eq!(&t.get("/api/payroll").await, p);
    }
    let part = |name: &str, cents: i64| json!({"received_cents": 1, "parts": [{"name": name, "cents": cents}]});
    for bad in [
        json!({"received_cents": -1, "parts": []}),
        json!({"received_cents": i64::MAX, "parts": []}),
        json!({"received_cents": 1.5, "parts": []}),
        json!({"received_cents": 1}),
        part("A", -1),
        part(&"a".repeat(61), 1),
        json!({"received_cents": 1, "parts": vec![json!({"name": "A", "cents": 1}); 31]}),
    ] {
        let (s, v) = t.call("PUT", "/api/payroll", bad.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
        assert!(v["error"].is_string());
    }
    assert_eq!(t.get("/api/payroll").await, half, "a refusal keeps it");
}

#[tokio::test]
async fn nothing_else_changes() {
    let t = ready().await;
    t.ok(
        "POST",
        "/api/accounts",
        json!({"name": "Diario", "group": "daily", "cents": 90000, "quote": null, "units": null}),
    )
    .await;
    t.ok("POST", "/api/payments", edit("Cosa", 1000, "2026-12-02"))
        .await;
    let paths = [
        "/api/month/2026-12",
        "/api/payments",
        "/api/networth",
        "/api/history",
        "/api/year/2026",
        "/api/settings",
        "/api/review",
    ];
    let mut before = vec![];
    for p in paths {
        before.push(t.get(p).await);
    }
    t.ok(
        "PUT",
        "/api/payroll",
        json!({"received_cents": 200000, "parts": [{"name": "Piso inventado", "cents": 70000}]}),
    )
    .await;
    for (p, was) in paths.iter().zip(before) {
        assert_eq!(t.get(p).await, was, "{p}");
    }
    assert_eq!(t.month("2026-12").await["left_cents"], Value::Null);
}
