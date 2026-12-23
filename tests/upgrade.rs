//! From the previous version's database to this one, without losing anything.
use app::store;
use rusqlite::{types::Value, Connection};
use std::path::{Path, PathBuf};

const OLD: [&str; 6] = [
    "payments",
    "receipts",
    "cards",
    "rules",
    "plans",
    "session_key",
];

/// A version 1 database with a bit of everything, made with its own schema.
fn old_database(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("expenses-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let c = Connection::open(dir.join("app.db")).unwrap();
    c.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    c.execute_batch(include_str!("v1.sql")).unwrap();
    c.execute_batch(
        "INSERT INTO payments(occurred_at,merchant,kind,amount_cents,currency,eur_cents,card_last4,category) VALUES('2026-12-01','Tienda Ficticia','purchase',500,'EUR',500,'1111','otros');
         INSERT INTO receipts(payment_id,source,external_id,content,agent,received_at,text) VALUES(1,'other','x','{}','fino','2026-12-01T10:00:00','texto inventado');
         INSERT INTO cards VALUES('1111','Diaria','debit');
         INSERT INTO rules(merchant,normalized,category) VALUES('Tienda Ficticia','tienda ficticia','otros');
         INSERT INTO plans VALUES('2026-12','{\"salary_cents\":100,\"allocations\":[],\"caps\":{}}');
         PRAGMA user_version=1;",
    )
    .unwrap();
    dir
}
fn contents(c: &Connection) -> Vec<Vec<Vec<Value>>> {
    OLD.iter()
        .map(|table| {
            let mut q = c.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let n = q.column_count();
            let rows = q
                .query_map([], |r| (0..n).map(|i| r.get(i)).collect())
                .unwrap();
            rows.map(Result::unwrap).collect()
        })
        .collect()
}
fn version(path: &Path) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn nothing_is_lost_and_a_copy_of_the_old_data_stays() {
    let dir = old_database("upgrade");
    let (path, copy) = (dir.join("app.db"), dir.join("copias/antes-v2.db"));
    let before = contents(&Connection::open(&path).unwrap());
    assert!(before.iter().all(|t| !t.is_empty()));

    let c = store::open(path.to_str().unwrap()).unwrap();
    assert_eq!(contents(&c), before);
    assert_eq!(version(&path), 2);
    assert_eq!(version(&copy), 1, "the previous version can read the copy");
    assert_eq!(contents(&Connection::open(&copy).unwrap()), before);
    // What the app reads from the old data still works.
    assert_eq!(
        store::month(&c, "2026-12-22".parse().unwrap(), "2026-12")
            .unwrap()
            .spent_cents,
        500
    );
    drop(c);
    // Opening again does not copy again.
    std::fs::remove_file(&copy).unwrap();
    store::open(path.to_str().unwrap()).unwrap();
    assert!(!copy.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn without_the_copy_nothing_is_touched() {
    let dir = old_database("no-copy");
    let path = dir.join("app.db");
    let before = contents(&Connection::open(&path).unwrap());
    std::fs::write(dir.join("copias"), "not a folder").unwrap();
    let error = store::open(path.to_str().unwrap()).unwrap_err().to_string();
    assert!(error.contains("copiar"), "{error}");
    let c = Connection::open(&path).unwrap();
    assert_eq!(version(&path), 1);
    assert_eq!(contents(&c), before);
    let added: i64 = c
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name='accounts'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(added, 0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_new_installation_needs_no_copy() {
    let dir = std::env::temp_dir().join(format!("expenses-fresh-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.db");
    store::open(path.to_str().unwrap()).unwrap();
    assert_eq!(version(&path), 2);
    assert!(!dir.join("copias").exists());
    std::fs::remove_dir_all(dir).unwrap();
}
