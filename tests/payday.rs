//! The payday and the transfers move balances that are worked out on each read, with made-up money.
mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

const DEC: &str = "/api/payroll/2026-12";
const MARK: &str = "/api/payroll/2026-12/payday";

/// 1 day to day, 2 bills, 3 savings, 4 a fund. Money accounts were read on the 10th at noon.
async fn home() -> T {
    let t = ready().await;
    let money = |name: &str, group: &str, cents: i64| json!({"name": name, "group": group, "cents": cents, "at": "2026-12-10T12:00:00+01:00"});
    let list = json!([
        money("Diaria", "daily", 100_000),
        money("Recibos", "bills", 50_000),
        money("Hucha", "savings", 10_000)
    ]);
    let now = t.app.now();
    app::wealth::import(&mut t.app.db(), now, &list.to_string()).unwrap();
    t.ok(
        "POST",
        "/api/accounts",
        json!({"name": "Fondo", "group": "investment", "cents": 7000, "quote": "IE00B03HCZ61", "units": "1"}),
    )
    .await;
    t
}
fn payslip(received: i64, rent: i64, to: Value) -> Value {
    json!({"received_cents": received, "parts": [
        {"name": "Piso inventado", "cents": rent, "account_id": to},
        {"name": "Caprichos", "cents": 5_000, "account_id": null}
    ]})
}
/// Account 1, 2 and 3.
async fn values(t: &T) -> [i64; 3] {
    let v = t.get("/api/networth").await;
    [1, 2, 3].map(|id| {
        let all = v["accounts"].as_array().unwrap();
        let a = all.iter().find(|a| a["id"] == id).unwrap();
        a["value_cents"].as_i64().unwrap()
    })
}
async fn mark(t: &T, account: i64, on: Value) {
    let body = json!({"account_id": account, "on": on});
    t.ok("PUT", MARK, body).await;
}
async fn read_balance(t: &T, account: i64, balance: &str, at: &str) {
    let args = json!({"cuenta": account, "saldo": balance, "fecha": at});
    t.tool(FINO, "actualizar_saldo", args).await.unwrap();
}
async fn refused(t: &T, method: &str, path: &str, body: Value, code: u16) {
    let (status, v) = t.call(method, path, body.clone()).await;
    assert_eq!(status.as_u16(), code, "{method} {path} {body}: {v}");
    assert!(v["error"].is_string());
}
fn send(key: &str, from: i64, to: i64, cents: i64, on: Value) -> Value {
    json!({"key": key, "from_account_id": from, "to_account_id": to, "cents": cents, "on": on})
}

#[tokio::test]
async fn marking_shares_it_out_once_and_undoing_leaves_no_trace() {
    let t = home().await;
    refused(&t, "PUT", MARK, json!({"account_id": 1}), 409).await;
    t.ok("PUT", DEC, payslip(200_000, 70_000, json!(2))).await;
    assert_eq!(values(&t).await, [100_000, 50_000, 10_000], "not yet");
    assert_eq!(t.get(DEC).await["suggested_account_id"], 1);

    for _ in 0..2 {
        mark(&t, 1, json!(null)).await;
        assert_eq!(values(&t).await, [225_000, 120_000, 10_000]);
    }
    let dec = t.get(DEC).await;
    assert_eq!(dec["payday"]["account_id"], 1);
    assert_eq!(dec["months"][0]["paid"], true);

    for _ in 0..2 {
        t.ok("DELETE", MARK, Value::Null).await;
        assert_eq!(values(&t).await, [100_000, 50_000, 10_000]);
    }
    assert_eq!(t.get(DEC).await["payday"], Value::Null);
}

#[tokio::test]
async fn a_reading_already_has_what_came_before_it() {
    let t = home().await;
    t.ok("PUT", DEC, payslip(200_000, 70_000, json!(2))).await;
    // Only a date, the same as the reading's: the reading already had it.
    mark(&t, 1, json!("2026-12-10")).await;
    assert_eq!(values(&t).await, [100_000, 50_000, 10_000]);
    mark(&t, 1, json!("2026-12-15")).await;
    assert_eq!(values(&t).await, [225_000, 120_000, 10_000]);
    read_balance(&t, 1, "900,00", "2026-12-18T12:00:00+01:00").await;
    assert_eq!(values(&t).await, [90_000, 120_000, 10_000]);
    // Marking again, with a reading in between, does not add it a second time nor move its day.
    mark(&t, 1, json!(null)).await;
    assert_eq!(values(&t).await, [90_000, 120_000, 10_000]);
    let at = t.get(DEC).await["payday"]["at"].clone();
    assert!(at.as_str().unwrap().starts_with("2026-12-15"), "{at}");
}

#[tokio::test]
async fn correcting_the_payroll_corrects_the_balances() {
    let t = home().await;
    t.ok("PUT", DEC, payslip(200_000, 70_000, json!(2))).await;
    mark(&t, 1, json!(null)).await;
    t.ok("PUT", DEC, payslip(210_000, 80_000, json!(3))).await;
    assert_eq!(values(&t).await, [225_000, 50_000, 90_000]);
    mark(&t, 2, json!(null)).await;
    assert_eq!(values(&t).await, [100_000, 175_000, 90_000]);
    // Less came in than is set aside: nothing is left over, and nothing is taken away.
    t.ok("PUT", DEC, payslip(10_000, 80_000, json!(3))).await;
    assert_eq!(values(&t).await, [100_000, 50_000, 90_000]);
    refused(&t, "PUT", MARK, json!({"account_id": 1}), 409).await;
    t.ok("DELETE", MARK, Value::Null).await;
    assert_eq!(values(&t).await, [100_000, 50_000, 10_000]);
}

#[tokio::test]
async fn what_a_payday_refuses() {
    let t = home().await;
    for to in [json!(4), json!(99)] {
        refused(&t, "PUT", DEC, payslip(200_000, 70_000, to), 400).await;
    }
    let mut bad = payslip(200_000, 70_000, json!(2));
    bad["parts"][0]["until"] = json!("pronto");
    refused(&t, "PUT", DEC, bad, 400).await;
    t.ok("PUT", DEC, payslip(200_000, 70_000, json!(2))).await;
    for body in [
        json!({"account_id": 4}),
        json!({"account_id": 99}),
        json!({"account_id": 1, "on": "2026-12-23"}),
        json!({"account_id": 1, "on": "ayer"}),
        json!({"account_id": 1, "extra": 1}),
    ] {
        let (status, _) = t.call("PUT", MARK, body.clone()).await;
        assert!(status.is_client_error(), "{body}");
    }
    t.ok("POST", "/api/accounts/3/close", Value::Null).await;
    refused(&t, "PUT", MARK, json!({"account_id": 3}), 400).await;
    let closed = payslip(200_000, 70_000, json!(3));
    refused(&t, "PUT", DEC, closed, 400).await;
    // One that was already there may be closed later and the payroll still saves.
    t.ok("POST", "/api/accounts/2/close", Value::Null).await;
    t.ok("PUT", DEC, payslip(210_000, 70_000, json!(2))).await;
    assert_eq!(t.get(DEC).await["payday"], Value::Null);
}

#[tokio::test]
async fn a_part_stops_being_proposed_after_its_last_month() {
    let t = home().await;
    let mut dec = payslip(200_000, 70_000, json!(2));
    dec["parts"][0]["until"] = json!("2027-02");
    t.ok("PUT", DEC, dec.clone()).await;
    dec["parts"][1]["until"] = Value::Null;
    assert_eq!(t.get(DEC).await["parts"], dec["parts"]);
    let names = |v: &Value| v["parts"].as_array().unwrap().len();
    assert_eq!(names(&t.get("/api/payroll/2027-02").await), 2);
    assert_eq!(names(&t.get("/api/payroll/2027-03").await), 1);
}

#[tokio::test]
async fn a_payroll_saved_before_reads_the_same() {
    let t = home().await;
    t.app
        .db()
        .execute(
            r#"INSERT INTO payrolls VALUES('2026-12','{"received_cents":200000,"parts":[{"name":"Piso inventado","cents":70000}]}')"#,
            [],
        )
        .unwrap();
    let dec = t.get(DEC).await;
    assert_eq!(
        dec["parts"],
        json!([{"name": "Piso inventado", "cents": 70_000, "account_id": null, "until": null}])
    );
    mark(&t, 1, json!(null)).await;
    assert_eq!(values(&t).await, [230_000, 50_000, 10_000]);
}

#[tokio::test]
async fn a_transfer_moves_money_and_changes_no_total() {
    let t = home().await;
    let worth = t.get("/api/networth").await["total_cents"].clone();
    let spent = t.month("2026-12").await["spent_cents"].clone();
    let body = send("uno", 1, 2, 30_000, json!("2026-12-15"));
    let (status, first) = t.call("POST", "/api/transfers", body.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(t.ok("POST", "/api/transfers", body).await, first);
    assert_eq!(t.count("transfers"), 1);
    assert_eq!(values(&t).await, [70_000, 80_000, 10_000]);
    let now = t.get("/api/networth").await;
    assert_eq!(now["total_cents"], worth);
    assert_eq!(now["transfers"].as_array().unwrap().len(), 1);
    assert_eq!(t.month("2026-12").await["spent_cents"], spent);
    let other = send("uno", 1, 2, 30_001, json!("2026-12-15"));
    refused(&t, "POST", "/api/transfers", other, 409).await;

    let path = format!("/api/transfers/{}", first["id"]);
    t.ok("DELETE", &path, Value::Null).await;
    assert_eq!(values(&t).await, [100_000, 50_000, 10_000]);
    assert_eq!(t.get("/api/networth").await["transfers"], json!([]));
    t.ok("POST", &format!("{path}/restore"), Value::Null).await;
    assert_eq!(values(&t).await, [70_000, 80_000, 10_000]);
    refused(&t, "DELETE", "/api/transfers/99", Value::Null, 404).await;

    // A later reading already has it; one dated the day of the reading too.
    read_balance(&t, 1, "700,00", "2026-12-18T12:00:00+01:00").await;
    read_balance(&t, 2, "800,00", "2026-12-10T13:00:00+01:00").await;
    assert_eq!(values(&t).await, [70_000, 110_000, 10_000]);
    let same_day = send("dos", 1, 3, 500, json!("2026-12-10"));
    t.ok("POST", "/api/transfers", same_day).await;
    assert_eq!(values(&t).await, [70_000, 110_000, 10_000]);
}

#[tokio::test]
async fn what_a_transfer_refuses() {
    let t = home().await;
    t.ok("POST", "/api/accounts/3/close", Value::Null).await;
    for body in [
        send("a", 1, 4, 100, json!(null)),
        send("b", 4, 1, 100, json!(null)),
        send("c", 1, 3, 100, json!(null)),
        send("d", 1, 1, 100, json!(null)),
        send("e", 1, 2, 0, json!(null)),
        send("f", 1, 2, -100, json!(null)),
        send("g", 1, 2, 100, json!("2026-12-23")),
        send("", 1, 2, 100, json!(null)),
        send("h", 1, 99, 100, json!(null)),
    ] {
        refused(&t, "POST", "/api/transfers", body, 400).await;
    }
    assert_eq!(t.count("transfers"), 0);
}

#[tokio::test]
async fn agents_see_neither_the_payroll_nor_the_transfers() {
    let t = home().await;
    let mut slip = payslip(234_567, 70_000, json!(2));
    slip["parts"][0]["name"] = json!("Apartado secreto");
    t.ok("PUT", DEC, slip).await;
    mark(&t, 1, json!(null)).await;
    let body = send("clave-secreta", 1, 2, 4_321, json!(null));
    t.ok("POST", "/api/transfers", body).await;
    for key in [FINO, DOT] {
        let (_, tools) = t.rpc(key, "tools/list", json!({})).await;
        for tool in tools["result"]["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            assert!(!["nomina", "traspaso", "transfer", "payroll", "payday"]
                .iter()
                .any(|w| name.contains(w)));
            let Ok(out) = t.tool(key, name, json!({})).await else {
                continue;
            };
            let text = out.to_string();
            // Balances do move for FINO; what must not appear is the payroll or the transfer itself.
            for hidden in [
                "Apartado secreto",
                "234567",
                "clave-secreta",
                "transfer",
                "received_cents",
                "from_account_id",
                "\"due\"",
            ] {
                assert!(!text.contains(hidden), "{name}: {hidden}");
            }
        }
    }
    let auth = format!("Bearer {IPHONE}");
    for path in [MARK, "/api/transfers"] {
        let (status, _) = t
            .send("GET", path, &[("authorization", &auth)], Vec::new())
            .await;
        assert!(!status.is_success(), "{path}");
    }
}
