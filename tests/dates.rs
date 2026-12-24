//! How dates are read, stored and answered, fixed before changing the date library.
mod common;
use app::{domain::When, store};
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

fn read(s: &str) -> Option<(String, Option<i64>, String)> {
    When::parse(s).map(|w| (w.local.clone(), w.utc, w.date.to_string()))
}
fn timed(local: &str, utc: i64) -> Option<(String, Option<i64>, String)> {
    Some((local.into(), Some(utc), local[..10].into()))
}

#[test]
fn every_accepted_way_of_writing_a_time() {
    // 2026-12-22 09:14:00 in Madrid.
    let t = 1_797_927_240;
    for s in [
        "2026-12-22T09:14:00+01:00",
        "2026-12-22t09:14:00+01:00",
        "2026-12-22 09:14:00+01:00",
        "2026-12-22T08:14:00Z",
        "2026-12-22T08:14:00z",
        "2026-12-22T08:14:00.999999999999Z",
        "2026-12-22T03:14:00\u{2212}05:00",
        "2026-12-22T09:14:00",
        "2026-12-22T09:14",
        "2026-12-22 09:14:00",
        "2026-12-22 09:14",
        "  2026-12-22T09:14  ",
        "2026-12-22   9:14",
        "2026- 12- 22T 9: 14",
        "+2026-12-22T09:14",
    ] {
        assert_eq!(read(s), timed("2026-12-22T09:14:00", t), "{s:?}");
    }
    for s in ["2026-12-22", " 2026-12-22 ", "2026- 12- 22"] {
        assert_eq!(
            read(s),
            Some(("2026-12-22".into(), None, "2026-12-22".into())),
            "{s:?}"
        );
    }
    assert_eq!(read("2026-1-5T9:5:7").unwrap().0, "2026-01-05T09:05:07");
    // A leap second is kept as written.
    assert_eq!(
        read("2026-12-31T23:59:60Z"),
        timed("2027-01-01T00:59:60", 1_798_761_599)
    );
    assert_eq!(
        read("2026-12-22T09:14:60"),
        timed("2026-12-22T09:14:60", t + 59)
    );
}

#[test]
fn what_was_not_a_date_still_is_not() {
    for s in [
        "",
        "ayer",
        "22/12/2026",
        "20261222",
        "20261222T091400Z",
        "2026-12",
        "2026-13-01",
        "2026-02-29",
        "2026-12-22T24:00",
        "2026-12-22T09:60",
        "2026-12-22T09",
        "2026-12-22T09:14Z",
        "2026-12-22T09:14+01:00",
        "2026-12-22T09:14:00+0100",
        "2026-12-22T09:14:00+01",
        "2026-12-22T09:14:00+24:00",
        "2026-12-22T09:14:00+01:00[Europe/Madrid]",
        "2026-12-22T09:14:00.5",
        "2026-12-22T09:14:00.Z",
        "2026-12-22T09:14:00,5Z",
        "2026-12-22T9:14:00Z",
        "2026-12-22  09:14:00Z",
        "2026-12-22t09:14",
        "2026-12-22_09:14",
        "2026 -12-22",
        "1999-12-31",
        "2100-01-01",
        "02026-12-22",
        "-2026-12-22",
    ] {
        assert_eq!(read(s), None, "{s:?}");
    }
}

#[test]
fn madrid_hours_that_repeat_or_do_not_exist() {
    // 25 October 2026: at 03:00 the clock goes back to 02:00.
    let first = 1_792_888_200; // 02:30 summer time.
    assert_eq!(
        read("2026-10-25T02:30:00"),
        timed("2026-10-25T02:30:00", first)
    );
    assert_eq!(
        read("2026-10-25T02:30:00+02:00"),
        timed("2026-10-25T02:30:00", first)
    );
    assert_eq!(
        read("2026-10-25T02:30:00+01:00"),
        timed("2026-10-25T02:30:00", first + 3600)
    );
    assert_eq!(
        read("2026-10-25T00:59:59Z"),
        timed("2026-10-25T02:59:59", 1_792_889_999)
    );
    assert_eq!(
        read("2026-10-25T01:00:00Z"),
        timed("2026-10-25T02:00:00", 1_792_890_000)
    );
    // 29 March 2026: at 02:00 it jumps to 03:00. A local time in the gap is read as summer time.
    let gap = 1_774_747_800; // 02:30 read with a two hour offset.
    assert_eq!(
        read("2026-03-29T02:30:00"),
        timed("2026-03-29T02:30:00", gap)
    );
    assert_eq!(
        read("2026-03-29T01:59:59"),
        timed("2026-03-29T01:59:59", 1_774_745_999)
    );
    assert_eq!(
        read("2026-03-29T03:00:00"),
        timed("2026-03-29T03:00:00", 1_774_746_000)
    );
    assert_eq!(
        read("2026-03-29T01:00:00Z"),
        timed("2026-03-29T03:00:00", 1_774_746_000)
    );
    // Far from today, the same rules.
    assert_eq!(
        read("2000-07-01T12:00:00Z").unwrap().0,
        "2000-07-01T14:00:00"
    );
    assert_eq!(
        read("2099-03-29T01:00:00Z").unwrap().0,
        "2099-03-29T03:00:00"
    );
}

#[tokio::test]
async fn the_same_text_is_stored_and_answered() {
    let t = ready().await;
    t.iphone(wallet("Uno", "1,00 €", "1111", "2026-10-25T01:30:00Z"))
        .await;
    t.iphone(wallet("Dos", "2,00 €", "1111", "2026-12-21"))
        .await;
    let stored: Vec<(String, Option<i64>)> = {
        let db = t.app.db();
        let mut q = db
            .prepare("SELECT occurred_at,at_utc FROM payments ORDER BY id")
            .unwrap();
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        rows.map(Result::unwrap).collect()
    };
    assert_eq!(
        stored,
        [
            ("2026-10-25T02:30:00".into(), Some(1_792_891_800)),
            ("2026-12-21".into(), None)
        ]
    );
    let received: String = t
        .app
        .db()
        .query_row("SELECT received_at FROM receipts LIMIT 1", [], |r| r.get(0))
        .unwrap();
    let shape: String = received
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    assert_eq!(
        (shape.as_str(), &received[..10]),
        ("0000-00-00T00:00:00", "2026-12-22")
    );

    for path in ["/api/month/2026-12", "/api/year/2026", "/api/networth"] {
        assert_eq!(t.get(path).await["today"], "2026-12-22", "{path}");
    }
    assert_eq!(
        t.get("/api/payments?month=2026-10").await["items"][0]["occurred_at"],
        "2026-10-25T02:30:00"
    );
    assert_eq!(
        t.get("/api/history?months=3")
            .await
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["month"].clone())
            .collect::<Vec<Value>>(),
        [json!("2026-10"), json!("2026-11"), json!("2026-12")]
    );

    for bad in [
        "2026-1",
        "2026-13",
        "2026-12-01",
        "26-12",
        "%202026-12",
        "2026-12%20",
    ] {
        let status = t
            .call("GET", &format!("/api/month/{bad}"), Value::Null)
            .await
            .0;
        assert!(status == StatusCode::BAD_REQUEST, "{bad}: {status}");
    }
    let db = t.app.db();
    assert_eq!(
        store::between(&db, "2026-12-01", "2026-12-31")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        store::between(&db, "2026-10-01", "2026-10-31")
            .unwrap()
            .len(),
        1
    );
    for (from, to) in [
        ("2026-12-1", "2026-12-02"),
        (" 2026-12-01", "2026-12-02"),
        ("2026-12-01", "2026-12-02 "),
        ("2026-02-29", "2026-03-01"),
        ("2026-12-02", "2026-12-01"),
        ("2026-11-30", "2026-12-31"),
    ] {
        assert!(store::between(&db, from, to).is_err(), "{from} {to}");
    }
}

#[test]
fn a_month_back_stops_at_its_last_day() {
    let db = store::open(":memory:").unwrap();
    let months: Vec<String> = store::history(&db, "2026-12-31".parse().unwrap(), 12)
        .unwrap()
        .into_iter()
        .map(|m| {
            serde_json::to_value(m).unwrap()["month"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    let all: Vec<String> = (1..=12).map(|n| format!("2026-{n:02}")).collect();
    assert_eq!(months, all);
}
