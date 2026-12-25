//! 1.4.0 only adds tables, so 1.3.0 can open the database again.
use rusqlite::Connection;

fn tables(c: &Connection) -> Vec<(String, String)> {
    let mut q = c
        .prepare(
            "SELECT name, sql FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'",
        )
        .unwrap();
    let all = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    all.map(|r| r.unwrap()).collect()
}

#[test]
fn an_older_database_gains_tables_and_loses_nothing() {
    let path = std::env::temp_dir().join(format!("rollback-{}.db", std::process::id()));
    let at = path.to_str().unwrap();
    let c = app::store::open(at).unwrap();
    let before = tables(&c);
    // As 1.3.0 left it.
    c.execute_batch("DROP TABLE paydays; DROP TABLE transfers; DROP TABLE dismissed_due")
        .unwrap();
    c.execute_batch(r#"INSERT INTO payrolls VALUES('2026-11','{"received_cents":1,"parts":[]}')"#)
        .unwrap();
    let old = tables(&c);
    drop(c);
    let c = app::store::open(at).unwrap();
    let now = tables(&c);
    assert_eq!(now.len(), before.len());
    assert!(old.iter().all(|t| now.contains(t)), "no old table changes");
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 5);
    let payrolls: i64 = c
        .query_row("SELECT count(*) FROM payrolls", [], |r| r.get(0))
        .unwrap();
    assert_eq!(payrolls, 1);
    drop(c);
    std::fs::remove_file(path).unwrap();
}
