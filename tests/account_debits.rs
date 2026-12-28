//! Savings account movements, debit notices and the automatic due-date ledger.
mod common;

use app::{auth::WebAuth, router, store, wealth, App};
use axum::http::StatusCode;
use common::*;
use jiff::civil::{date, time};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

fn accounts(t: &T) {
    let list = json!([
        {"name":"Recibos inventados","group":"bills","cents":100000,"at":"2026-12-10T12:00:00+01:00"},
        {"name":"Diaria inventada","group":"daily","cents":50000,"at":"2026-12-10T12:00:00+01:00"}
    ]);
    wealth::import(&mut t.app.db(), t.app.now(), &list.to_string()).unwrap();
}

fn debit(merchant: &str, cents: Option<i64>, day: u8, automatic: bool) -> Value {
    json!({"account_id":1,"merchant":merchant,"category":"casa","day":day,"cents":cents,"automatic":automatic,"active":true})
}

fn email(id: &str, merchant: &str, euros: &str, day: &str) -> Value {
    json!({"source":"email","external_id":id,"merchant":merchant,"amount":euros,"occurred_at":day})
}

async fn movements(t: &T, id: u8, month: &str) -> Vec<Value> {
    t.get(&format!("/api/accounts/{id}/movements?month={month}"))
        .await
        .as_array()
        .unwrap()
        .clone()
}

async fn money(t: &T, id: usize) -> i64 {
    t.get("/api/networth").await["accounts"][id - 1]["value_cents"]
        .as_i64()
        .unwrap()
}

fn run_due(t: &T, y: i16, m: i8, d: i8) {
    store::due_debits(
        &mut t.app.db(),
        store::Now {
            today: date(y, m, d),
            time: time(12, 0, 0, 0),
        },
    )
    .unwrap();
}

#[tokio::test]
async fn aliases_and_card_changes_leave_old_charges_in_their_account() {
    let t = ready().await;
    accounts(&t);
    {
        // A payment from an older writer has no route row. The first card change captures it too.
        let c = t.app.db();
        c.execute_batch("INSERT INTO card_accounts VALUES('1111',1);
         INSERT INTO payments(occurred_at,merchant,kind,amount_cents,currency,eur_cents,card_last4,category)
           VALUES('2026-12-11','Tienda anterior','purchase',500,'EUR',500,'1111','casa');").unwrap();
    }
    let card = json!({"last4":"1111","name":"Débito prueba","type":"debit","account_id":1,"aliases":["9999"],"default":true});
    t.ok("PUT", "/api/settings/cards", json!([card])).await;
    t.iphone(wallet(
        "Tienda Uno",
        "10,00 €",
        "9999",
        "2026-12-12T10:00:00",
    ))
    .await;
    let mut copy = email("same", "Tienda Uno", "10,00 €", "2026-12-12T10:01:00");
    copy["card_last4"] = json!("1111");
    assert_eq!(t.register(FINO, copy).await["result"], "merged");

    let move_to = |account: Value| json!({"last4":"1111","name":"Débito prueba","type":"debit","account_id":account});
    t.ok("PUT", "/api/settings/cards", json!([move_to(json!(2))]))
        .await;
    t.iphone(wallet(
        "Tienda Dos",
        "11,00 €",
        "9999",
        "2026-12-13T10:00:00",
    ))
    .await;
    t.ok("PUT", "/api/settings/cards", json!([move_to(Value::Null)]))
        .await;
    t.iphone(wallet(
        "Tienda Tres",
        "12,00 €",
        "9999",
        "2026-12-14T10:00:00",
    ))
    .await;

    let mut archived = move_to(json!(2));
    archived["archived"] = json!(true);
    t.ok("PUT", "/api/settings/cards", json!([archived])).await;
    t.iphone(wallet(
        "Tienda Cuatro",
        "13,00 €",
        "9999",
        "2026-12-15T10:00:00",
    ))
    .await;
    assert!(issues(&t.all().await[4]).contains(&"card"));
    assert_eq!(money(&t, 1).await, 98_500);
    assert_eq!(money(&t, 2).await, 48_900);
    let list = movements(&t, 1, "2026-12").await;
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["card_last4"], "1111");
    assert_eq!(movements(&t, 2, "2026-12").await.len(), 1);
    let saved = t.get("/api/settings").await;
    assert_eq!(saved["cards"][0]["aliases"], json!(["9999"]));
    assert_eq!(saved["cards"][0]["archived"], true);
    assert_eq!(saved["cards"][0]["default"], false);

    let collision = json!({"last4":"9999","name":"Colisión","type":"debit"});
    assert_eq!(
        t.call(
            "PUT",
            "/api/settings/cards",
            json!([move_to(json!(2)), collision])
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(t.get("/api/settings").await, saved);
}

#[tokio::test]
async fn direct_charges_refunds_and_review_update_the_balance_without_exposing_the_account() {
    let t = ready().await;
    accounts(&t);
    let mut manual = edit("Pan inventado", 700, "2026-12-09");
    manual["account_id"] = json!(1);
    manual["card_last4"] = Value::Null;
    t.ok("POST", "/api/payments", manual.clone()).await;
    manual["occurred_at"] = json!("2026-12-16");
    manual["kind"] = json!("refund");
    manual["amount_cents"] = json!(250);
    t.ok("POST", "/api/payments", manual).await;
    assert_eq!(money(&t, 1).await, 100_250);

    let mut known = email("explicit", "Compra inventada", "10,00 €", "2026-12-17");
    known["account_name"] = json!("recíbos inventados");
    let entered = t.register(DOT, known).await;
    assert_eq!(entered["counts"], true);
    let payment = t.get(&format!("/api/payments/{}", entered["id"])).await;
    assert_eq!(payment["account_id"], 1);
    let listed = t
        .tool(
            DOT,
            "listar_pagos",
            json!({"desde":"2026-12-01","hasta":"2026-12-31"}),
        )
        .await
        .unwrap();
    assert!(!listed.to_string().contains("account_id"));
    assert!(!listed.to_string().contains("inventados"));
    let pending = t
        .register(FINO, {
            let mut p = email("unknown", "Taller inventado", "25,00 €", "2026-12-18");
            p["account_name"] = json!("Desconocida");
            p
        })
        .await;
    assert_eq!(pending["result"], "review");
    assert!(issues(&pending).contains(&"card"));
    assert_eq!(money(&t, 1).await, 99_250);
    assert_eq!(
        t.resolve(&pending["id"], json!({"issue":"card","account_id":1}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(money(&t, 1).await, 96_750);

    let moved = json!({"key":"movimiento inventado","from_account_id":1,"to_account_id":2,"cents":1000,"on":"2026-12-20"});
    t.ok("POST", "/api/transfers", moved).await;
    assert_eq!(money(&t, 1).await, 95_750);
    assert_eq!(money(&t, 2).await, 51_000);
    assert_eq!(movements(&t, 1, "2026-12").await.len(), 4);
    assert!(movements(&t, 1, "2027-01").await.is_empty());
}

#[tokio::test]
async fn fixed_debits_catch_up_from_enrolment_and_fold_late_notices_and_retries() {
    let t = ready().await;
    accounts(&t);
    let fixed = debit("Fibra inventada", Some(1600), 31, true);
    let variable = debit("Luz inventada", None, 31, false);
    t.ok("POST", "/api/direct-debits", fixed.clone()).await;
    t.ok("POST", "/api/direct-debits", fixed.clone()).await;
    t.ok("POST", "/api/direct-debits", variable).await;
    assert_eq!(
        t.get("/api/direct-debits").await.as_array().unwrap().len(),
        2
    );
    assert!(movements(&t, 1, "2026-11").await.is_empty());
    assert!(movements(&t, 1, "2026-12").await.is_empty());

    run_due(&t, 2027, 2, 28);
    run_due(&t, 2027, 2, 28);
    for (month, day) in [("2026-12", "31"), ("2027-01", "31"), ("2027-02", "28")] {
        let p = movements(&t, 1, month).await;
        assert_eq!(p.len(), 1);
        assert_eq!(p[0]["occurred_at"], format!("{month}-{day}"));
        assert_eq!(p[0]["amount_cents"], 1600);
    }
    let sent = email("late", "Fibra inventada", "16,00 €", "2026-12-29");
    let merged = t.register(FINO, sent.clone()).await;
    assert_eq!(merged["result"], "merged");
    assert_eq!(t.register(DOT, sent).await["result"], "already");
    assert_eq!(movements(&t, 1, "2026-12").await.len(), 1);

    let diff = t
        .register(
            DOT,
            email("odd", "Fibra inventada", "17,00 €", "2027-01-30"),
        )
        .await;
    assert_eq!(diff["result"], "review");
    assert!(issues(&diff).contains(&"duplicate"));
    let manual_notice = t
        .register(
            FINO,
            email("variable", "Luz inventada", "14,25 €", "2027-02-26"),
        )
        .await;
    assert_eq!(manual_notice["counts"], true);
    assert_eq!(movements(&t, 1, "2027-02").await.len(), 2);

    let mut off = fixed;
    off["active"] = json!(false);
    t.ok("PUT", "/api/direct-debits/1", off).await;
    run_due(&t, 2027, 3, 31);
    assert!(movements(&t, 1, "2027-03").await.is_empty());
}

#[tokio::test]
async fn an_early_notice_wins_and_an_ambiguous_match_needs_review() {
    let t = ready().await;
    accounts(&t);
    let fixed = debit("Agua inventada", Some(1200), 23, true);
    t.ok("POST", "/api/direct-debits", fixed).await;
    let reported = t
        .register(
            FINO,
            email("early", "Agua inventada", "12,00 €", "2026-12-22"),
        )
        .await;
    run_due(&t, 2026, 12, 23);
    let list = movements(&t, 1, "2026-12").await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], reported["id"]);

    let mut another = debit("Agua inventada", None, 28, false);
    another["account_id"] = json!(2);
    t.ok("POST", "/api/direct-debits", another).await;
    let pending = t
        .register(
            DOT,
            email("ambiguous", "Agua inventada", "19,00 €", "2027-01-21"),
        )
        .await;
    assert_eq!(pending["counts"], false);
    assert!(issues(&pending).contains(&"card"));
    assert!(movements(&t, 2, "2027-01").await.is_empty());
    assert_eq!(
        t.call("POST", "/api/direct-debits", debit("Otro", None, 31, true))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        t.call(
            "GET",
            "/api/accounts/99/movements?month=2026-12",
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn additive_tables_preserve_schema_five_and_survive_reopening() {
    let dir = std::env::temp_dir().join(format!("penny-debits-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("test.db");
    let path = path.to_str().unwrap();
    let open = || {
        let app = Arc::new(App {
            db: Mutex::new(store::open(path).unwrap()),
            web: WebAuth::Open,
            keys: keys(),
            fixed_today: Some(date(2026, 12, 22)),
        });
        T {
            router: router(app.clone(), "/no-existe"),
            app,
        }
    };
    let t = open();
    accounts(&t);
    {
        let c = t.app.db();
        c.execute_batch("DROP TABLE direct_debit_months; DROP TABLE direct_debits;
         DROP TABLE payment_routes; DROP TABLE card_aliases; DROP TABLE archived_cards;
         INSERT INTO cards VALUES('1111','Tarjeta anterior','debit');
         INSERT INTO card_accounts VALUES('1111',1);
         INSERT INTO payments(occurred_at,merchant,kind,amount_cents,currency,eur_cents,card_last4,category)
           VALUES('2026-12-11','Tienda anterior','purchase',500,'EUR',500,'1111','casa');").unwrap();
    }
    drop(t);
    let t = open();
    assert_eq!(money(&t, 1).await, 99_500);
    t.ok(
        "PUT",
        "/api/settings/cards",
        json!([{"last4":"1111","name":"Tarjeta anterior","type":"debit","account_id":2}]),
    )
    .await;
    t.ok(
        "POST",
        "/api/direct-debits",
        debit("Agua inventada", Some(1200), 22, true),
    )
    .await;
    drop(t);
    let t = open();
    run_due(&t, 2026, 12, 22);
    assert_eq!(movements(&t, 1, "2026-12").await.len(), 2);
    assert_eq!(money(&t, 1).await, 98_300);
    let db = t.app.db();
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 5);
    drop(db);
    drop(t);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_bank_date_in_the_next_month_confirms_the_same_charge() {
    let t = ready().await;
    accounts(&t);
    t.ok(
        "POST",
        "/api/direct-debits",
        debit("Internet inventado", Some(1600), 31, true),
    )
    .await;
    run_due(&t, 2026, 12, 31);
    let id = movements(&t, 1, "2026-12").await[0]["id"].clone();
    let bank = t
        .register(
            FINO,
            email(
                "new-month",
                "Internet inventado",
                "16,00 €",
                "2027-01-02T09:00:00+01:00",
            ),
        )
        .await;
    assert_eq!(bank["result"], "merged");
    assert_eq!(bank["id"], id);
    assert_eq!(money(&t, 1).await, 98_400);
    run_due(&t, 2027, 1, 31);
    assert_eq!(t.all().await.len(), 2, "next cycle has its own charge");
}

#[tokio::test]
async fn credit_by_bill_does_not_count_card_purchases_after_archiving() {
    let t = ready().await;
    accounts(&t);
    let credit = json!({"last4":"3333","name":"Crédito inventado","type":"credit","account_id":1,"by_bill":true});
    t.ok("PUT", "/api/settings/cards", json!([credit.clone()]))
        .await;
    t.iphone(wallet(
        "Compra crédito",
        "40,00 €",
        "3333",
        "2026-12-12T10:00:00",
    ))
    .await;
    let mut bill = edit("Recibo mensual", 4000, "2026-12-20");
    bill["card_last4"] = json!("3333");
    bill["category"] = json!("credito");
    t.ok("POST", "/api/payments", bill).await;
    let mut archived = credit;
    archived["archived"] = json!(true);
    archived["account_id"] = json!(2);
    t.ok("PUT", "/api/settings/cards", json!([archived])).await;
    assert_eq!(money(&t, 1).await, 96_000);
    assert_eq!(money(&t, 2).await, 50_000);
    assert!(t.month("2026-12").await["due"]
        .as_array()
        .unwrap()
        .iter()
        .all(|d| d["kind"] != "bill"));
}

#[tokio::test]
async fn editing_the_payment_method_moves_only_that_payment() {
    let t = ready().await;
    accounts(&t);
    t.ok(
        "PUT",
        "/api/settings/cards",
        json!([{"last4":"1111","name":"Débito prueba","type":"debit","account_id":2}]),
    )
    .await;
    t.iphone(wallet(
        "Comercio Wallet",
        "11,00 €",
        "1111",
        "2026-12-12T10:00:00",
    ))
    .await;
    let wallet = movements(&t, 2, "2026-12").await;
    assert_eq!(wallet.len(), 1);
    assert_eq!(wallet[0]["card_last4"], "1111");

    let mut body = edit("Cargo inventado", 700, "2026-12-15");
    body["card_last4"] = Value::Null;
    body["account_id"] = json!(1);
    let id = t.ok("POST", "/api/payments", body.clone()).await["id"].clone();
    let path = format!("/api/payments/{id}");
    let saved = t.get(&path).await;
    assert_eq!(saved["account_id"], 1);
    assert_eq!(saved["card_last4"], Value::Null);
    assert_eq!(movements(&t, 1, "2026-12").await, vec![saved]);
    assert_eq!(money(&t, 1).await, 99_300);
    assert_eq!(money(&t, 2).await, 48_900);

    body["amount_cents"] = json!(800);
    body.as_object_mut().unwrap().remove("account_id");
    t.ok("PUT", &path, body.clone()).await;
    assert_eq!(t.get(&path).await["account_id"], 1);
    assert_eq!(money(&t, 1).await, 99_200);

    body["account_id"] = json!(99);
    assert_eq!(
        t.call("PUT", &path, body.clone()).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(money(&t, 1).await, 99_200);

    body["account_id"] = json!(2);
    t.ok("PUT", &path, body.clone()).await;
    assert!(movements(&t, 1, "2026-12").await.is_empty());
    assert_eq!(movements(&t, 2, "2026-12").await[0]["id"], id);
    assert_eq!(money(&t, 1).await, 100_000);
    assert_eq!(money(&t, 2).await, 48_100);

    body["card_last4"] = json!("1111");
    body["account_id"] = Value::Null;
    t.ok("PUT", &path, body.clone()).await;
    assert_eq!(t.get(&path).await["card_last4"], "1111");
    assert_eq!(t.get(&path).await["account_id"], Value::Null);
    assert_eq!(money(&t, 2).await, 48_100);

    body["card_last4"] = Value::Null;
    t.ok("PUT", &path, body.clone()).await;
    assert_eq!(movements(&t, 2, "2026-12").await, wallet);
    assert_eq!(money(&t, 2).await, 48_900);

    body["account_id"] = json!(1);
    body["occurred_at"] = json!("2026-11-30");
    t.ok("PUT", &path, body).await;
    assert_eq!(movements(&t, 1, "2026-11").await[0]["id"], id);
    assert!(movements(&t, 1, "2026-12").await.is_empty());
    assert!(movements(&t, 2, "2026-11").await.is_empty());
    assert_eq!(movements(&t, 2, "2026-12").await, wallet);
    assert_eq!(
        money(&t, 1).await,
        100_000,
        "the older charge is included in the reading"
    );
}

#[tokio::test]
async fn fixed_debits_use_their_own_account_and_do_not_consume_cash_payments() {
    let t = ready().await;
    accounts(&t);
    let mut first = debit("Agua vecinal", Some(1200), 23, true);
    for id in [1, 2] {
        first["account_id"] = json!(id);
        t.ok("POST", "/api/direct-debits", first.clone()).await;
        t.ok("POST", "/api/direct-debits", first.clone()).await;
    }
    let mut cash = edit("Agua vecinal", 1200, "2026-12-22");
    cash["card_last4"] = Value::Null;
    cash["account_id"] = Value::Null;
    let cash_id = t.ok("POST", "/api/payments", cash).await["id"].clone();

    for _ in 0..2 {
        run_due(&t, 2026, 12, 23);
    }
    for (account, key, name, balance) in [
        (1, FINO, "Recibos inventados", 98_800),
        (2, DOT, "Diaria inventada", 48_800),
    ] {
        let list = movements(&t, account, "2026-12").await;
        assert_eq!(list.len(), 1, "account {account} needs its own charge");
        let p = &list[0];
        assert_eq!(p["account_id"], account);
        assert_ne!(p["id"], cash_id);
        assert_eq!(p["card_last4"], Value::Null);

        let mut notice = email(name, "Agua vecinal", "12,00 €", "2026-12-23");
        notice["account_name"] = json!(name);
        let result = t.register(key, notice.clone()).await;
        assert_eq!(result["result"], "merged");
        assert_eq!(result["id"], p["id"]);
        assert_eq!(result["counts"], true);
        assert!(result.get("account_id").is_none());
        assert!(result.get("account_name").is_none());
        assert_eq!(t.register(key, notice).await["result"], "already");
        assert_eq!(movements(&t, account, "2026-12").await.len(), 1);
        assert_eq!(money(&t, account as usize).await, balance);
    }
    assert_eq!(t.all().await.len(), 3);
}

#[tokio::test]
async fn an_early_bank_notice_does_not_merge_into_confirmed_cash() {
    let t = ready().await;
    accounts(&t);
    t.ok(
        "POST",
        "/api/direct-debits",
        debit("Fibra inventada", Some(1600), 23, true),
    )
    .await;
    let mut cash = edit("Fibra inventada", 1600, "2026-12-22");
    cash["card_last4"] = Value::Null;
    cash["account_id"] = Value::Null;
    let cash_id = t.ok("POST", "/api/payments", cash).await["id"].clone();

    let mut notice = email("early-bank", "Fibra inventada", "16,00 €", "2026-12-22");
    notice["account_name"] = json!("Recibos inventados");
    let entered = t.register(FINO, notice).await;
    assert_eq!(entered["result"], "created");
    assert_ne!(entered["id"], cash_id);
    assert_eq!(entered["counts"], true);

    run_due(&t, 2026, 12, 23);
    let list = movements(&t, 1, "2026-12").await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], entered["id"]);
    assert_eq!(money(&t, 1).await, 98_400);
    assert_eq!(t.all().await.len(), 2);
}
