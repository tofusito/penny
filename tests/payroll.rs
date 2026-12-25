//! Each month keeps its own payroll, a new one starts from the last, and nothing else is touched.
mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

const DEC: &str = "/api/payroll/2026-12";

/// What is written, without what the server adds around it.
fn body(v: &Value) -> Value {
    let mut parts = v["parts"].clone();
    for part in parts.as_array_mut().into_iter().flatten() {
        let part = part.as_object_mut().unwrap();
        // Not sent in these tests: the server answers them as null.
        for key in ["account_id", "until"] {
            assert!(part.remove(key).is_none_or(|v| v.is_null()));
        }
    }
    json!({"received_cents": v["received_cents"], "parts": parts})
}

#[tokio::test]
async fn it_starts_empty_and_keeps_the_last_one() {
    let t = ready().await;
    let empty = json!({"received_cents": null, "parts": []});
    assert_eq!(
        t.get(DEC).await,
        json!({"received_cents": null, "parts": [], "saved": false, "from": null, "months": [],
            "payday": null, "suggested_account_id": null})
    );
    let half = json!({"received_cents": 200000, "parts": [{"name": "Piso inventado", "cents": 70050}, {"name": "", "cents": null}]});
    for p in [&half, &empty, &half] {
        t.ok("PUT", DEC, p.clone()).await;
        let now = t.get(DEC).await;
        assert_eq!(&body(&now), p);
        assert_eq!(now["saved"], true);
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
        let (s, v) = t.call("PUT", DEC, bad.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
        assert!(v["error"].is_string());
    }
    for m in ["2026-13", "2026", "hoy"] {
        let (s, _) = t
            .call("PUT", &format!("/api/payroll/{m}"), half.clone())
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{m}");
    }
    assert_eq!(body(&t.get(DEC).await), half, "a refusal keeps it");
}

#[tokio::test]
async fn a_new_month_starts_from_the_last_and_leaves_it_alone() {
    let t = ready().await;
    let save = |month: &'static str, received: i64, home: i64| {
        let p = json!({"received_cents": received, "parts": [{"name": "Piso inventado", "cents": home}]});
        t.ok("PUT", month, p)
    };
    save("/api/payroll/2026-10", 180000, 60000).await;
    save(DEC, 200000, 70000).await;
    let (october, december) = (t.get("/api/payroll/2026-10").await, t.get(DEC).await);

    // The parts come along; what came in does not, and looking saves nothing.
    let january = t.get("/api/payroll/2027-01").await;
    assert_eq!(january["received_cents"], Value::Null);
    assert_eq!(january["parts"], december["parts"]);
    assert_eq!(
        (&january["saved"], &january["from"]),
        (&json!(false), &json!("2026-12"))
    );
    assert_eq!(january["months"].as_array().unwrap().len(), 2);
    // A gap takes the one before it, never a later one.
    let gap = t.get("/api/payroll/2026-11").await;
    assert_eq!(
        (&gap["from"], &gap["parts"]),
        (&json!("2026-10"), &october["parts"])
    );
    assert_eq!(t.get("/api/payroll/2026-09").await["parts"], json!([]));

    save("/api/payroll/2027-01", 210000, 90000).await;
    assert_eq!(body(&t.get("/api/payroll/2026-10").await), body(&october));
    assert_eq!(body(&t.get(DEC).await), body(&december));
    assert_eq!(
        t.get(DEC).await["months"],
        json!([
            {"month": "2027-01", "received_cents": 210000, "left_cents": 120000, "paid": false},
            {"month": "2026-12", "received_cents": 200000, "left_cents": 130000, "paid": false},
            {"month": "2026-10", "received_cents": 180000, "left_cents": 120000, "paid": false},
        ])
    );
    // And changing an earlier month does not reach a later saved one.
    save(DEC, 200000, 10000).await;
    assert_eq!(
        t.get("/api/payroll/2027-01").await["parts"][0]["cents"],
        90000
    );
}

#[test]
fn the_only_one_of_1_1_0_becomes_a_month_once() {
    let path = std::env::temp_dir().join(format!("payroll-{}.db", std::process::id()));
    let at = path.to_str().unwrap();
    let old = r#"{"received_cents":200000,"parts":[{"name":"Piso inventado","cents":70050}]}"#;
    let c = app::store::open(at).unwrap();
    // As 1.1.0 left it.
    c.execute_batch("DROP TABLE payrolls").unwrap();
    c.execute("INSERT INTO payroll VALUES(1,?)", [old]).unwrap();
    drop(c);
    let rows = |c: &rusqlite::Connection, q: &str| -> Vec<String> {
        let mut q = c.prepare(q).unwrap();
        let all = q.query_map([], |r| r.get(0)).unwrap();
        all.map(|r| r.unwrap()).collect()
    };
    let c = app::store::open(at).unwrap();
    assert_eq!(rows(&c, "SELECT body FROM payrolls"), [old]);
    assert_eq!(
        rows(&c, "SELECT month FROM payrolls"),
        rows(&c, "SELECT strftime('%Y-%m','now')")
    );
    c.execute_batch(
        r#"UPDATE payrolls SET month='2020-01', body='{"received_cents":1,"parts":[]}'"#,
    )
    .unwrap();
    drop(c);
    let c = app::store::open(at).unwrap();
    assert_eq!(
        rows(&c, "SELECT month FROM payrolls"),
        ["2020-01"],
        "only once"
    );
    assert_eq!(
        rows(&c, "SELECT body FROM payroll"),
        [old],
        "and it stays for a way back"
    );
    drop(c);
    std::fs::remove_file(path).unwrap();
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
        DEC,
        json!({"received_cents": 200000, "parts": [{"name": "Piso inventado", "cents": 70000}]}),
    )
    .await;
    for (p, was) in paths.iter().zip(before) {
        assert_eq!(t.get(p).await, was, "{p}");
    }
    assert_eq!(t.month("2026-12").await["left_cents"], Value::Null);
}
