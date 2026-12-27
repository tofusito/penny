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
    rows(c, &OLD)
}
fn rows(c: &Connection, tables: &[impl std::fmt::Display]) -> Vec<Vec<Vec<Value>>> {
    tables
        .iter()
        .map(|table| {
            let mut q = c.prepare(&format!("SELECT * FROM {table}")).unwrap();
            // What version 5 added has nothing to be compared with.
            let kept: Vec<usize> = q
                .column_names()
                .enumerate()
                .filter(|(_, name)| !["for_payment", "account_id"].contains(name))
                .map(|(i, _)| i)
                .collect();
            let rows = q
                .query_map([], |r| kept.iter().map(|i| r.get(*i)).collect())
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
    let (path, copy) = (dir.join("app.db"), dir.join("copias/antes-v5.db"));
    let before = contents(&Connection::open(&path).unwrap());
    assert!(before.iter().all(|t| !t.is_empty()));

    let c = store::open(path.to_str().unwrap()).unwrap();
    assert_eq!(contents(&c), before);
    assert_eq!(version(&path), 5);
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
    assert_eq!(version(&path), 5);
    assert!(!dir.join("copias").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A database of the version before the split of food, with it in every place that names a category.
#[test]
fn food_becomes_groceries_everywhere_and_the_rest_stays() {
    let dir = std::env::temp_dir().join(format!("expenses-food-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.db");
    let c = Connection::open(&path).unwrap();
    // Version 3 changed no table, so its schema is also the one of version 2.
    c.execute_batch(include_str!("v3.sql")).unwrap();
    c.execute_batch(
        "INSERT INTO payments(occurred_at,merchant,kind,amount_cents,currency,eur_cents,manual,category) VALUES
           ('2026-12-01','Mercado Inventado','purchase',500,'EUR',500,1,'comida'),
           ('2026-12-02','Cine Inventado','purchase',700,'EUR',700,1,'ocio'),
           ('2026-12-03','Sin nada','purchase',900,'EUR',900,1,NULL);
         INSERT INTO payments(occurred_at,merchant,kind,amount_cents,currency,eur_cents,manual,proposal_category,proposal_by)
           VALUES('2026-12-04','Bar Inventado','purchase',300,'EUR',300,1,'comida','fino');
         INSERT INTO rules(merchant,normalized,category) VALUES('Mercado Inventado','mercado inventado','comida'),('Cine Inventado','cine inventado','ocio');
         INSERT INTO plans VALUES('2026-11','{\"salary_cents\":100,\"allocations\":[],\"caps\":{\"comida\":30000,\"ocio\":5000}}'),
           ('2026-10','{\"salary_cents\":null,\"allocations\":[],\"caps\":{\"ocio\":4000}}');
         INSERT INTO receipts(payment_id,source,external_id,content,agent,received_at,text) VALUES(1,'other','x','{}','fino','2026-12-01T10:00:00','comida inventada');
         INSERT INTO cards VALUES('1111','Diaria','debit'),('2222','Virtual','debit');
         INSERT INTO accounts(id,name,grp) VALUES(1,'Cuenta Inventada','daily');
         INSERT INTO accounts(id,name,grp,quote,units,start_cents) VALUES(2,'Fondo Inventado','investment','FAKE.MI',2500000,4000);
         INSERT INTO readings(account_id,cents,at,at_utc,agent) VALUES(1,12345,'2026-12-01T10:00:00',1796119200,'person');
         INSERT INTO card_accounts VALUES('1111',1);
         INSERT INTO snapshots VALUES('2026-12-01',1,'daily',12345);
         PRAGMA user_version=2;",
    )
    .unwrap();
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name<>'plans'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let kept = [
        "payments",
        "receipts",
        "cards",
        "rules",
        "accounts",
        "readings",
        "card_accounts",
        "snapshots",
    ];
    assert!(kept.iter().all(|t| tables.iter().any(|x| x == t)));
    let before = contents(&c);
    let whole = rows(&c, &tables);
    drop(c);

    let c = store::open(path.to_str().unwrap()).unwrap();
    assert_eq!(version(&path), 5);
    let copy = dir.join("copias/antes-v5.db");
    assert_eq!(version(&copy), 2);
    assert_eq!(contents(&Connection::open(&copy).unwrap()), before);

    // Only the word changes: everything else is the same, cell by cell.
    let swap = |v: &Value| match v {
        Value::Text(t) if t == "comida" => Value::Text("super".into()),
        v => v.clone(),
    };
    for (old, new) in whole.iter().zip(rows(&c, &tables)) {
        let old: Vec<Vec<Value>> = old.iter().map(|r| r.iter().map(swap).collect()).collect();
        assert_eq!(old, new);
    }
    let caps = |month: &str| -> serde_json::Value {
        let body: String = c
            .query_row("SELECT body FROM plans WHERE month=?", [month], |r| {
                r.get(0)
            })
            .unwrap();
        serde_json::from_str(&body).unwrap()
    };
    assert_eq!(
        caps("2026-11"),
        serde_json::json!({"salary_cents": 100, "allocations": [], "caps": {"super": 30000, "ocio": 5000}})
    );
    assert_eq!(caps("2026-10")["caps"], serde_json::json!({"ocio": 4000}));
    let month = store::month(&c, "2026-12-22".parse().unwrap(), "2026-12").unwrap();
    assert_eq!(month.spent_cents, 2400);
    drop(c);

    // A second start changes nothing.
    let c = store::open(path.to_str().unwrap()).unwrap();
    assert_eq!(caps_of(&c), 1);
    std::fs::remove_dir_all(dir).unwrap();
}
fn caps_of(c: &Connection) -> i64 {
    c.query_row(
        "SELECT count(*) FROM plans WHERE body LIKE '%\"super\":30000%' AND body NOT LIKE '%comida%'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

/// The accounts table is made again to take the new purposes: every row, link and rule has to survive.
#[test]
fn new_purposes_arrive_without_touching_the_accounts() {
    let dir = std::env::temp_dir().join(format!("expenses-purposes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.db");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(include_str!("v3.sql")).unwrap();
    c.execute_batch(
        "INSERT INTO accounts(id,name,grp) VALUES(1,'Diaria','daily'),(4,'Recibos','daily'),(5,'Colchón','emergency');
         INSERT INTO accounts(id,name,grp,closed) VALUES(7,'Vieja','savings','2026-11-30');
         INSERT INTO accounts VALUES(9,'Fondo','investment',NULL,'FAKE.MI',2500000,1,4000,-300,1234567,'2026-12-01',9999999,'2026-12-02','2026-11-01');
         INSERT INTO readings(account_id,cents,at,at_utc,agent) VALUES(1,12345,'2026-12-01T10:00:00',1796119200,'person'),(4,-7,'2026-12-01T10:00:00',1796119200,'fino');
         INSERT INTO cards VALUES('1111','Diaria','debit');
         INSERT INTO card_accounts VALUES('1111',4);
         INSERT INTO snapshots VALUES('2026-12-01',1,'daily',12345),('2026-12-01',9,'investment',500);
         INSERT INTO quote_checks VALUES('FAKE.MI',5);
         PRAGMA user_version=3;",
    )
    .unwrap();
    assert!(
        c.execute("UPDATE accounts SET grp='bills' WHERE id=4", [])
            .is_err(),
        "the old table does not know the new purposes"
    );
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let before = rows(&c, &tables);
    drop(c);

    let c = store::open(path.to_str().unwrap()).unwrap();
    assert_eq!(version(&path), 5);
    assert_eq!(rows(&c, &tables), before);
    let copy = dir.join("copias/antes-v5.db");
    assert_eq!(version(&copy), 3);
    assert_eq!(rows(&Connection::open(&copy).unwrap(), &tables), before);

    // The same tables and indexes as a new installation, and nothing left behind.
    let shape = |c: &Connection| -> Vec<(String, Option<String>)> {
        c.prepare("SELECT name,sql FROM sqlite_schema ORDER BY name")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(
        shape(&c),
        shape(&store::open(dir.join("new.db").to_str().unwrap()).unwrap())
    );
    let count = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(count("SELECT count(*) FROM temp.sqlite_schema"), 0);
    // References are on again, and both new purposes fit.
    assert!(c
        .execute("INSERT INTO card_accounts VALUES('2222',99)", [])
        .is_err());
    assert!(c.execute("DELETE FROM accounts WHERE id=4", []).is_err());
    c.execute("UPDATE accounts SET grp='bills' WHERE id=4", [])
        .unwrap();
    c.execute("UPDATE accounts SET grp='reserve' WHERE id=1", [])
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failed_upgrade_leaves_the_accounts_as_they_were() {
    let dir = std::env::temp_dir().join(format!("expenses-failed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.db");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(include_str!("v3.sql")).unwrap();
    // A balance of an account that is not there: something was wrong before.
    c.execute_batch(
        "PRAGMA foreign_keys=OFF;
         INSERT INTO accounts(id,name,grp) VALUES(1,'Diaria','daily');
         INSERT INTO readings(account_id,cents,at,at_utc,agent) VALUES(8,1,'2026-12-01T10:00:00',1796119200,'person');
         PRAGMA user_version=3;",
    )
    .unwrap();
    let before = rows(&c, &["accounts", "readings"]);
    drop(c);
    assert!(store::open(path.to_str().unwrap()).is_err());
    assert_eq!(version(&path), 3);
    let c = Connection::open(&path).unwrap();
    assert_eq!(rows(&c, &["accounts", "readings"]), before);
    drop(c);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The payments table is made again to take the two kinds of received money.
#[test]
fn received_money_arrives_without_touching_the_payments() {
    let dir = std::env::temp_dir().join(format!("expenses-received-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.db");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(include_str!("v4.sql")).unwrap();
    c.execute_batch(
        "INSERT INTO cards VALUES('1111','Diaria','debit');
         INSERT INTO accounts(id,name,grp) VALUES(1,'Diaria','bills');
         INSERT INTO card_accounts VALUES('1111',1);
         INSERT INTO goals(id,name,saved_cents,target_cents) VALUES(1,'Viaje',500,NULL);
         INSERT INTO payments(id,occurred_at,merchant,kind,amount_cents,currency,eur_cents,mine_cents,card_last4,category,note,manual,share,not_mine,deleted) VALUES
           (3,'2026-12-01T10:00:00','Cena Inventada','purchase',6000,'EUR',6000,3000,'1111','restaurantes','nota',1,1,0,0),
           (5,'2026-12-02','Tienda Ficticia','refund',100,'USD',90,NULL,NULL,NULL,'',0,0,0,1);
         INSERT INTO payments(id,occurred_at,merchant,kind,amount_cents,currency,eur_cents,merged_into) VALUES(9,'2026-12-01','CENA INVENTADA','purchase',6000,'EUR',6000,3);
         INSERT INTO payments(id,occurred_at,merchant,kind,amount_cents,currency,eur_cents,duplicate_of) VALUES(12,'2026-12-01','Cena Inv.','purchase',6000,'EUR',6000,9);
         INSERT INTO receipts(payment_id,source,external_id,content,agent,received_at,text) VALUES(9,'other','x','{}','fino','2026-12-01T10:00:00','texto inventado');
         PRAGMA user_version=4;",
    )
    .unwrap();
    assert!(c
        .execute("UPDATE payments SET kind='income' WHERE id=3", [])
        .is_err());
    let tables = [
        "payments",
        "receipts",
        "cards",
        "accounts",
        "card_accounts",
        "goals",
    ];
    let before = rows(&c, &tables);
    drop(c);

    let c = store::open(path.to_str().unwrap()).unwrap();
    assert_eq!(version(&path), 5);
    assert_eq!(rows(&c, &tables), before);
    let copy = dir.join("copias/antes-v5.db");
    assert_eq!(version(&copy), 4);
    assert_eq!(rows(&Connection::open(&copy).unwrap(), &tables), before);
    let shape = |c: &Connection| -> Vec<(String, Option<String>)> {
        c.prepare("SELECT name,sql FROM sqlite_schema ORDER BY name")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(
        shape(&c),
        shape(&store::open(dir.join("new.db").to_str().unwrap()).unwrap())
    );
    let count = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(count("SELECT count(*) FROM temp.sqlite_schema"), 0);
    // References are on again and both kinds fit. A new row never takes the number of an old one.
    assert!(c
        .execute("UPDATE payments SET for_payment=99 WHERE id=3", [])
        .is_err());
    c.execute("INSERT INTO payments(occurred_at,merchant,kind,currency,for_payment,account_id) VALUES('2026-12-03','A','payback','EUR',3,1)", [])
        .unwrap();
    assert_eq!(c.last_insert_rowid(), 13);
    c.execute("UPDATE payments SET kind='income' WHERE id=13", [])
        .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

/// The names the web, the agents and the stored data share.
#[test]
fn there_are_twenty_one_categories_and_food_is_no_longer_one() {
    use app::domain::Category;
    assert_eq!(Category::ALL.len(), 21);
    assert!(Category::ALL
        .iter()
        .all(|k| Category::parse(k.as_str()) == Some(*k)));
    assert_eq!(Category::parse("comida"), None);
    assert_eq!(Category::parse("fuera"), Some(Category::Fuera));
    assert_eq!(Category::parse("tomar"), Some(Category::Tomar));
}
