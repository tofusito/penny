//! The shared bills of a home: what each pot holds, and that nothing else is touched.
mod common;
use app::{
    auth::{Password, WebAuth},
    router, store, App,
};
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

const HOUSE: &str = "/api/house";
const KEYS: [&str; 12] = [
    "mortgage",
    "food",
    "instalments",
    "community",
    "power",
    "gas",
    "internet",
    "gym",
    "water",
    "insurance",
    "property_tax",
    "waste",
];

/// A database in a file, served on whatever day a test says: each `on` is a restart.
struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Home {
        let path = std::env::temp_dir().join(format!("house-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Home(path)
    }
    fn on(&self, day: &str) -> T {
        let app = Arc::new(App {
            db: Mutex::new(store::open(self.0.to_str().unwrap()).unwrap()),
            web: WebAuth::Open,
            keys: keys(),
            fixed_today: Some(day.parse().unwrap()),
        });
        T {
            router: router(app.clone(), "/no-existe"),
            app,
        }
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.0.display()));
        }
    }
}

async fn pot(t: &T, name: &str, monthly: i64, day: i64, cents: i64) -> i64 {
    let body = json!({"name": name, "monthly_cents": monthly, "day": day, "cents": cents});
    let (s, v) = t.call("POST", "/api/house/pots", body).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v["id"].as_i64().unwrap()
}

/// The twelve items, with the given ones paid from a pot.
fn items(paid: &[(&str, i64)]) -> Value {
    KEYS.iter()
        .map(|k| {
            let pot = paid.iter().find(|(key, _)| key == k).map(|(_, id)| *id);
            json!({"key": k, "pot_id": pot, "every": 1, "lag_months": 0})
        })
        .collect()
}

async fn pay(t: &T, paid: &[(&str, i64)]) {
    t.ok("PUT", "/api/house/items", items(paid)).await;
}

async fn bill(t: &T, month: &str, item: &str, cents: i64) {
    t.ok(
        "PUT",
        &format!("/api/house/bills/{month}/{item}"),
        json!({ "cents": cents }),
    )
    .await;
}

async fn unbill(t: &T, month: &str, item: &str) {
    t.ok(
        "DELETE",
        &format!("/api/house/bills/{month}/{item}"),
        Value::Null,
    )
    .await;
}

async fn read(t: &T, id: i64, cents: i64) {
    t.ok(
        "POST",
        &format!("/api/house/pots/{id}/reading"),
        json!({ "cents": cents }),
    )
    .await;
}

async fn change(t: &T, id: i64, monthly: i64, day: i64) {
    let body = json!({"name": "Casa", "monthly_cents": monthly, "day": day});
    t.ok("PUT", &format!("/api/house/pots/{id}"), body).await;
}

/// What each pot holds, in the order they were made.
async fn held(t: &T) -> Vec<i64> {
    let v = t.get(HOUSE).await;
    let all: Vec<i64> = v["pots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["cents"].as_i64().unwrap())
        .collect();
    assert_eq!(v["total_cents"], all.iter().sum::<i64>());
    all
}

#[tokio::test]
async fn it_starts_with_the_twelve_and_their_defaults() {
    let t = ready().await;
    let v = t.get(HOUSE).await;
    let every = |k: &str| match k {
        "water" => 3,
        "insurance" | "property_tax" | "waste" => 12,
        _ => 1,
    };
    let expected: Vec<Value> = KEYS
        .iter()
        .map(|k| json!({"key": k, "pot_id": null, "every": every(k), "lag_months": 0}))
        .collect();
    assert_eq!(
        v,
        json!({"today": "2026-12-22", "pots": [], "total_cents": 0, "items": expected, "fixed": [], "bills": []})
    );
}

#[tokio::test]
async fn a_bill_moves_only_the_difference() {
    let t = ready().await;
    let id = pot(&t, "  Casa ", 0, 1, 100_000).await;
    pay(&t, &[("power", id)]).await;
    assert_eq!(
        t.get(HOUSE).await["pots"],
        json!([{"id": id, "name": "Casa", "monthly_cents": 0, "day": 1, "cents": 100_000}])
    );
    for (cents, left) in [
        (4000, 96_000),
        (4000, 96_000),
        (5500, 94_500),
        (1000, 99_000),
    ] {
        bill(&t, "2026-12", "power", cents).await;
        assert_eq!(held(&t).await, [left], "noted as {cents}");
    }
    assert_eq!(
        t.get(HOUSE).await["bills"],
        json!([{"key": "power", "month": "2026-12", "cents": 1000}])
    );
    for _ in 0..2 {
        unbill(&t, "2026-12", "power").await;
        assert_eq!(held(&t).await, [100_000]);
    }
    assert_eq!(t.get(HOUSE).await["bills"], json!([]));
}

#[tokio::test]
async fn bills_come_oldest_month_first() {
    let t = ready().await;
    bill(&t, "2026-12", "gas", 1).await;
    bill(&t, "2025-01", "waste", 2).await;
    bill(&t, "2026-12", "food", 3).await;
    assert_eq!(
        t.get(HOUSE).await["bills"],
        json!([
            {"key": "waste", "month": "2025-01", "cents": 2},
            {"key": "food", "month": "2026-12", "cents": 3},
            {"key": "gas", "month": "2026-12", "cents": 1},
        ])
    );
}

#[tokio::test]
async fn a_reading_is_the_truth() {
    let t = ready().await;
    let id = pot(&t, "Casa", 0, 1, 100_000).await;
    pay(&t, &[("power", id), ("gas", id)]).await;
    // Noted, read and noted again within the same second.
    bill(&t, "2026-12", "power", 4000).await;
    read(&t, id, 80_000).await;
    assert_eq!(held(&t).await, [80_000]);
    bill(&t, "2026-12", "gas", 1000).await;
    assert_eq!(held(&t).await, [79_000]);
    bill(&t, "2026-12", "power", 4500).await;
    assert_eq!(held(&t).await, [78_500], "only the difference");
    // A month before the reading's: the bank had it.
    bill(&t, "2026-11", "power", 9000).await;
    assert_eq!(held(&t).await, [78_500]);
    bill(&t, "2026-11", "power", 100).await;
    unbill(&t, "2026-11", "power").await;
    assert_eq!(held(&t).await, [78_500]);
    // Removing gives back what the bill is, also one noted before the reading.
    unbill(&t, "2026-12", "power").await;
    assert_eq!(held(&t).await, [83_000]);
    read(&t, id, -500).await;
    assert_eq!(held(&t).await, [-500]);
    read(&t, id, 0).await;
    assert_eq!(held(&t).await, [0]);
}

#[tokio::test]
async fn a_bill_of_a_month_before_the_reading_stays_out() {
    let home = Home::new("older");
    let t = home.on("2026-11-20");
    let id = pot(&t, "Casa", 0, 1, 100_000).await;
    pay(&t, &[("power", id)]).await;
    bill(&t, "2026-11", "power", 4000).await;
    assert_eq!(held(&t).await, [96_000]);
    let t = home.on("2026-12-02");
    // No new reading: a late bill of November still comes off.
    bill(&t, "2026-11", "power", 4100).await;
    assert_eq!(held(&t).await, [95_900]);
    read(&t, id, 90_000).await;
    bill(&t, "2026-11", "power", 5000).await;
    unbill(&t, "2026-11", "power").await;
    assert_eq!(held(&t).await, [90_000]);
}

#[tokio::test]
async fn the_month_arrives_on_its_day_and_never_twice() {
    let home = Home::new("monthly");
    let t = home.on("2026-10-10");
    let id = pot(&t, "Casa", 1000, 15, 50).await;
    for (day, cents) in [
        ("2026-10-10", 50),
        ("2026-10-14", 50),
        ("2026-10-15", 1050),
        ("2026-11-14", 1050),
        ("2026-11-15", 2050),
        ("2027-01-20", 4050),
        ("2028-01-15", 16_050),
    ] {
        assert_eq!(held(&home.on(day)).await, [cents], "{day}");
    }
    // Read on the very day: it is in the reading already.
    let t = home.on("2027-01-15");
    read(&t, id, 100).await;
    assert_eq!(held(&t).await, [100]);
    assert_eq!(held(&home.on("2027-02-14")).await, [100]);
    assert_eq!(held(&home.on("2027-02-15")).await, [1100]);
}

#[tokio::test]
async fn a_new_amount_or_day_counts_from_today() {
    // Read on the 1st of December, 1000 on the 10th.
    async fn start(name: &str, today: &str) -> (Home, T, i64) {
        let home = Home::new(name);
        let t = home.on("2026-12-01");
        let id = pot(&t, "Casa", 1000, 10, 0).await;
        let t = home.on(today);
        (home, t, id)
    }

    // After it arrived: December stays as it was, and a later day does not bring it again.
    let (home, t, id) = start("after", "2026-12-12").await;
    change(&t, id, 3000, 20).await;
    assert_eq!(held(&t).await, [1000]);
    assert_eq!(held(&home.on("2026-12-20")).await, [1000]);
    assert_eq!(held(&home.on("2027-01-19")).await, [1000]);
    assert_eq!(held(&home.on("2027-01-20")).await, [4000]);
    // Nor after a reading taken before the new day.
    read(&home.on("2026-12-15"), id, 500).await;
    assert_eq!(held(&home.on("2026-12-31")).await, [500]);

    // Before it arrived: the new amount and day are the ones of December.
    let (home, t, id) = start("before", "2026-12-05").await;
    change(&t, id, 3000, 20).await;
    assert_eq!(held(&home.on("2026-12-19")).await, [0]);
    assert_eq!(held(&home.on("2026-12-20")).await, [3000]);

    // Moved to a day already gone, and after the reading: December is not lost.
    let (home, t, id) = start("earlier", "2026-12-05").await;
    change(&t, id, 1000, 3).await;
    assert_eq!(held(&t).await, [1000]);
    change(&t, id, 1000, 28).await;
    assert_eq!(held(&home.on("2026-12-28")).await, [1000], "and only once");
    assert_eq!(held(&home.on("2027-01-28")).await, [2000]);

    // Moved to a day before the reading: that money is in the reading. Moving it back still works.
    let (home, t, id) = start("read", "2026-12-05").await;
    read(&t, id, 700).await;
    change(&t, id, 1000, 3).await;
    assert_eq!(held(&t).await, [700]);
    change(&t, id, 1000, 10).await;
    assert_eq!(held(&home.on("2026-12-10")).await, [1700]);

    // Several months unsettled, then a change: they keep the old amount.
    let (home, _, id) = start("several", "2026-12-01").await;
    let t = home.on("2027-03-12");
    change(&t, id, 50, 10).await;
    assert_eq!(held(&t).await, [4000]);
    assert_eq!(held(&home.on("2027-04-10")).await, [4050]);
}

#[tokio::test]
async fn a_bill_stays_with_its_pot() {
    let t = ready().await;
    let one = pot(&t, "Uno", 0, 1, 10_000).await;
    let two = pot(&t, "Dos", 0, 1, 10_000).await;
    // Without a pot: noted, and nothing moves, also once the item has one.
    bill(&t, "2026-12", "gym", 300).await;
    pay(&t, &[("power", one), ("gym", one)]).await;
    bill(&t, "2026-12", "gym", 900).await;
    assert_eq!(held(&t).await, [10_000, 10_000]);
    bill(&t, "2026-12", "power", 1000).await;
    pay(&t, &[("power", two)]).await;
    bill(&t, "2026-12", "power", 1500).await;
    assert_eq!(held(&t).await, [8500, 10_000]);
    unbill(&t, "2026-12", "power").await;
    assert_eq!(held(&t).await, [10_000, 10_000]);
    // Noted anew, it goes to the pot of today.
    bill(&t, "2026-12", "power", 1000).await;
    assert_eq!(held(&t).await, [10_000, 9000]);
}

#[tokio::test]
async fn a_pot_in_use_is_not_removed() {
    let t = ready().await;
    let one = pot(&t, "Uno", 0, 1, 0).await;
    let path = format!("/api/house/pots/{one}");
    let refused = || async {
        let (s, v) = t.call("DELETE", &path, Value::Null).await;
        assert_eq!(s, StatusCode::CONFLICT, "{v}");
        assert!(v["error"].is_string());
    };
    pay(&t, &[("power", one)]).await;
    refused().await;
    bill(&t, "2026-12", "power", 100).await;
    pay(&t, &[]).await;
    refused().await;
    unbill(&t, "2026-12", "power").await;
    t.ok("DELETE", &path, Value::Null).await;
    assert_eq!(held(&t).await, [0i64; 0]);
}

#[tokio::test]
async fn what_is_refused_changes_nothing() {
    let t = ready().await;
    let long = "a".repeat(40);
    let one = pot(&t, &long, 0, 28, 0).await;
    for n in 2..=6 {
        pot(
            &t,
            &format!("Cuenta {n}"),
            10_000_000_000,
            1,
            -10_000_000_000,
        )
        .await;
    }
    let before = t.get(HOUSE).await;

    let new = |name: &str, monthly: i64, day: i64, cents: i64| json!({"name": name, "monthly_cents": monthly, "day": day, "cents": cents});
    let mut bad: Vec<(&str, String, Value)> = vec![];
    for body in [
        new("Siete", 0, 1, 0),
        new("Otra", -1, 1, 0),
        new("Otra", 0, 0, 0),
        new("Otra", 0, 29, 0),
        new("Otra", 0, 1, 10_000_000_001),
    ] {
        bad.push(("POST", "/api/house/pots".into(), body));
    }
    let edit = format!("/api/house/pots/{one}");
    for body in [
        new("  ", 0, 1, 0),
        new(&"a".repeat(41), 0, 1, 0),
        new(" CUENTA 2 ", 0, 1, 0),
        new("Otra", 10_000_000_001, 1, 0),
        json!({"name": "Otra"}),
    ] {
        bad.push(("PUT", edit.clone(), body));
    }
    for cents in [json!(10_000_000_001_i64), json!(1.5), Value::Null] {
        bad.push(("POST", format!("{edit}/reading"), json!({ "cents": cents })));
    }
    for path in [
        "2027-01/power",
        "2026-13/power",
        "2026-1/power",
        "-001-01/power",
        "2026-12/rent",
    ] {
        let path = format!("/api/house/bills/{path}");
        bad.push(("PUT", path.clone(), json!({"cents": 100})));
        bad.push(("DELETE", path, Value::Null));
    }
    for cents in [0, -1, 10_000_000_001_i64] {
        bad.push((
            "PUT",
            "/api/house/bills/2026-12/power".into(),
            json!({ "cents": cents }),
        ));
    }
    let but = |field: &str, value: Value| {
        let mut list = items(&[("power", one)]);
        list[11][field] = value;
        list
    };
    let mut eleven = items(&[]);
    eleven.as_array_mut().unwrap().pop();
    for body in [
        eleven,
        but("key", json!("power")),
        but("key", json!("rent")),
        but("every", json!(4)),
        but("every", json!(0)),
        but("lag_months", json!(-1)),
        but("lag_months", json!(13)),
        but("pot_id", json!(999)),
    ] {
        bad.push(("PUT", "/api/house/items".into(), body));
    }
    for (method, path, body) in bad {
        let (s, v) = t.call(method, &path, body.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{method} {path} {body}: {v}");
        assert!(v["error"].is_string());
    }
    for (method, path, body) in [
        ("PUT", "/api/house/pots/999", new("Otra", 0, 1, 0)),
        ("POST", "/api/house/pots/999/reading", json!({"cents": 1})),
        ("DELETE", "/api/house/pots/999", Value::Null),
        ("PUT", "/api/house/pots/uno", new("Otra", 0, 1, 0)),
    ] {
        let (s, _) = t.call(method, path, body).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{method} {path}");
    }
    assert_eq!(t.get(HOUSE).await, before);
    // A pot keeps its own name, and the limits themselves are fine.
    t.ok("PUT", &edit, new(&long, 0, 28, 0)).await;
    let mut list = items(&[("power", one)]);
    list[11]["every"] = json!(6);
    list[11]["lag_months"] = json!(12);
    list.as_array_mut().unwrap().reverse();
    t.ok("PUT", "/api/house/items", list).await;
    let saved = t.get(HOUSE).await;
    assert_eq!(
        saved["items"][11],
        json!({"key": "waste", "pot_id": null, "every": 6, "lag_months": 12})
    );
    assert_eq!(saved["items"][4]["pot_id"], one);
}

#[tokio::test]
async fn without_a_session_it_is_refused() {
    let t = server(
        WebAuth::Password(Password::new(
            "made-up password of the tests".into(),
            vec![7; 32],
        )),
        keys(),
    );
    for (method, path) in [
        ("GET", HOUSE),
        ("PUT", "/api/house/bills/2026-12/power"),
        ("DELETE", "/api/house/bills/2026-12/power"),
        ("POST", "/api/house/pots"),
        ("PUT", "/api/house/pots/1"),
        ("POST", "/api/house/pots/1/reading"),
        ("DELETE", "/api/house/pots/1"),
        ("PUT", "/api/house/items"),
        ("PUT", "/api/house/fixed"),
    ] {
        let (s, _) = t.call(method, path, json!({"cents": 1})).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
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
        "/api/payroll/2026-12",
    ];
    // A POST like any other: asked first, so that the snapshots can be cleared after it.
    let tools = t.rpc(FINO, "tools/list", json!({})).await;
    // No row of the daily snapshot may be written by the house.
    t.app.db().execute("DELETE FROM snapshots", []).unwrap();
    let mut before = vec![];
    for p in paths {
        before.push(t.get(p).await);
    }
    let id = pot(&t, "Casa", 1000, 1, 5000).await;
    pay(&t, &[("power", id)]).await;
    bill(&t, "2026-12", "power", 4000).await;
    change(&t, id, 2000, 2).await;
    read(&t, id, 100).await;
    unbill(&t, "2026-12", "power").await;
    pay(&t, &[]).await;
    bill(&t, "2026-12", "gas", 700).await;
    let other = pot(&t, "Otra", 0, 1, 0).await;
    t.ok("DELETE", &format!("/api/house/pots/{other}"), Value::Null)
        .await;
    assert_eq!(t.count("snapshots"), 0);
    for (p, was) in paths.iter().zip(before) {
        assert_eq!(t.get(p).await, was, "{p}");
    }
    assert_eq!(t.rpc(FINO, "tools/list", json!({})).await, tools);
}

#[tokio::test]
async fn a_database_from_before_keeps_its_rows() {
    let home = Home::new("upgrade");
    let t = home.on("2026-12-22");
    t.ok("POST", "/api/payments", edit("Cosa", 1000, "2026-12-02"))
        .await;
    let payments = t.get("/api/payments").await;
    // As the version before left it.
    t.app
        .db()
        .execute_batch("DROP TABLE house_fixed; DROP TABLE house_bills; DROP TABLE house_items; DROP TABLE house_pots;")
        .unwrap();
    drop(t);
    let t = home.on("2026-12-22");
    assert_eq!(t.get("/api/payments").await, payments);
    let id = pot(&t, "Casa", 0, 1, 1000).await;
    pay(&t, &[("power", id)]).await;
    bill(&t, "2026-12", "power", 400).await;
    let house = t.get(HOUSE).await;
    drop(t);
    let t = home.on("2026-12-22");
    assert_eq!(t.get(HOUSE).await, house, "after a restart");
    let version: i64 = t
        .app
        .db()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 5);
}

fn fixed(list: &[(&str, i64)]) -> Value {
    list.iter()
        .map(|(k, cents)| json!({"key": k, "cents": cents}))
        .collect()
}

async fn fix(t: &T, list: &[(&str, i64)]) {
    t.ok("PUT", "/api/house/fixed", fixed(list)).await;
}

/// Every bill, as month, item and cents.
async fn noted(t: &T) -> Vec<(String, String, i64)> {
    let v = t.get(HOUSE).await;
    let text = |b: &Value, k: &str| b[k].as_str().unwrap().to_string();
    let bills = v["bills"].as_array().unwrap().iter();
    bills
        .map(|b| {
            (
                text(b, "month"),
                text(b, "key"),
                b["cents"].as_i64().unwrap(),
            )
        })
        .collect()
}

fn row(month: &str, item: &str, cents: i64) -> (String, String, i64) {
    (month.into(), item.into(), cents)
}

#[tokio::test]
async fn a_fixed_bill_notes_itself_from_next_month() {
    let home = Home::new("fixed");
    let t = home.on("2026-12-25");
    let id = pot(&t, "Casa", 10000, 1, 50000).await;
    pay(&t, &[("mortgage", id)]).await;
    fix(&t, &[("mortgage", 7000), ("gym", 3000)]).await;
    assert_eq!(
        t.get(HOUSE).await["fixed"],
        fixed(&[("mortgage", 7000), ("gym", 3000)])
    );
    assert_eq!(noted(&t).await, [], "nothing this month");
    assert_eq!(held(&t).await, [50000]);
    // Next month: its money and its bills, once, however often it is opened or restarted.
    for day in ["2027-01-01", "2027-01-01", "2027-01-31"] {
        let t = home.on(day);
        assert_eq!(held(&t).await, [53000], "{day}");
        assert_eq!(held(&t).await, [53000], "{day}, again");
        assert_eq!(
            noted(&t).await,
            [
                row("2027-01", "mortgage", 7000),
                row("2027-01", "gym", 3000)
            ]
        );
    }
    // Nobody opened it in February: it is noted all the same.
    let t = home.on("2027-03-02");
    assert_eq!(held(&t).await, [59000]);
    assert_eq!(noted(&t).await.len(), 6);
}

#[tokio::test]
async fn a_fixed_bill_changes_or_goes_for_one_month() {
    let home = Home::new("fixed-one");
    let t = home.on("2026-12-25");
    let id = pot(&t, "Casa", 0, 1, 50000).await;
    pay(&t, &[("mortgage", id), ("gym", id)]).await;
    fix(&t, &[("mortgage", 7000), ("gym", 3000)]).await;
    // The first thing the month sees is a write.
    let t = home.on("2027-01-05");
    unbill(&t, "2027-01", "gym").await;
    bill(&t, "2027-01", "mortgage", 7500).await;
    let t = home.on("2027-01-20");
    assert_eq!(noted(&t).await, [row("2027-01", "mortgage", 7500)]);
    assert_eq!(held(&t).await, [42500]);
    let t = home.on("2027-02-01");
    assert_eq!(held(&t).await, [32500], "the usual amounts again");
}

#[tokio::test]
async fn a_new_fixed_amount_leaves_the_past_alone() {
    let home = Home::new("fixed-new");
    let t = home.on("2026-12-25");
    let id = pot(&t, "Casa", 0, 1, 50000).await;
    pay(&t, &[("mortgage", id), ("gym", id)]).await;
    fix(&t, &[("mortgage", 7000), ("gym", 3000)]).await;
    // January was not opened before the change: it still has the old amounts.
    let t = home.on("2027-01-10");
    fix(&t, &[("mortgage", 8000)]).await;
    assert_eq!(
        noted(&t).await,
        [
            row("2027-01", "mortgage", 7000),
            row("2027-01", "gym", 3000)
        ]
    );
    let t = home.on("2027-02-01");
    assert_eq!(held(&t).await, [32000]);
    assert_eq!(
        noted(&t).await.last(),
        Some(&row("2027-02", "mortgage", 8000))
    );
    // Once it comes every three months it is not fixed any more.
    let mut list = items(&[("mortgage", id)]);
    list[0]["every"] = json!(3);
    t.ok("PUT", "/api/house/items", list).await;
    assert_eq!(t.get(HOUSE).await["fixed"], json!([]));
}

#[tokio::test]
async fn a_reading_already_has_the_fixed_bills() {
    let home = Home::new("fixed-reading");
    let t = home.on("2026-12-25");
    let id = pot(&t, "Casa", 0, 1, 50000).await;
    pay(&t, &[("mortgage", id)]).await;
    fix(&t, &[("mortgage", 7000)]).await;
    let t = home.on("2027-01-10");
    read(&t, id, 41000).await;
    assert_eq!(held(&t).await, [41000]);
    // Paid from another pot from now on; January stays with the first.
    let other = pot(&t, "Otra", 0, 1, 9000).await;
    pay(&t, &[("mortgage", other)]).await;
    let t = home.on("2027-02-01");
    assert_eq!(held(&t).await, [41000, 2000]);
}

#[tokio::test]
async fn a_fixed_list_that_is_refused_changes_nothing() {
    let t = ready().await;
    fix(&t, &[("gym", 3000)]).await;
    for bad in [
        fixed(&[("mortgage", 0)]),
        fixed(&[("mortgage", -1)]),
        fixed(&[("mortgage", i64::MAX)]),
        fixed(&[("mortgage", 1), ("mortgage", 2)]),
        fixed(&[("internet", 100), ("water", 100)]),
        fixed(&[("rent", 100)]),
    ] {
        let (s, v) = t.call("PUT", "/api/house/fixed", bad.clone()).await;
        assert!(s.is_client_error(), "{bad} {s} {v}");
        assert_eq!(
            t.get(HOUSE).await["fixed"],
            fixed(&[("gym", 3000)]),
            "{bad}"
        );
    }
}
