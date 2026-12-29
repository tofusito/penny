//! One payment told by several sources, retries and doubts.
mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

const AT: &str = "2026-12-20T10:00:00";

#[tokio::test]
async fn wallet_notification_and_mail_in_any_order_are_one_payment() {
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let t = ready().await;
        for source in order {
            match source {
                0 => {
                    t.iphone(wallet(
                        "Cafe Ejemplo",
                        "2,40 €",
                        "1111",
                        "2026-12-20T10:00:00",
                    ))
                    .await
                }
                1 => {
                    t.iphone(notice(
                        "Compra de 2,40 € en CAFE EJEMPLO con tarjeta *1111",
                        "2026-12-20T10:01:00",
                    ))
                    .await
                }
                _ => drop(
                    t.register(
                        DOT,
                        mail("m1", "Café Ejemplo S.L.", "2,40 EUR", "2026-12-20"),
                    )
                    .await,
                ),
            }
        }
        let all = t.all().await;
        assert_eq!(all.len(), 1, "{order:?}: {all:#?}");
        assert_eq!(all[0]["receipts"].as_array().unwrap().len(), 3, "{order:?}");
        assert_eq!(issues(&all[0]), ["category"], "{order:?}");
        assert_eq!(all[0]["counts"], true);
        assert!(
            all[0]["occurred_at"]
                .as_str()
                .unwrap()
                .starts_with("2026-12-20T10:0"),
            "the time wins over the date"
        );
        assert_eq!(t.month("2026-12").await["spent_cents"], 240);
    }
}

#[tokio::test]
async fn a_notice_without_merchant_joins_only_when_both_have_a_close_time() {
    let t = ready().await;
    t.iphone(notice("Compra de 7,00 € con tarjeta *1111", AT))
        .await;
    t.iphone(wallet(
        "Cine Inventado",
        "7,00 €",
        "1111",
        "2026-12-20T10:10:00",
    ))
    .await;
    let all = t.all().await;
    assert_eq!(
        (all.len(), all[0]["merchant"].as_str()),
        (1, Some("Cine Inventado"))
    );

    // Sixteen minutes, or no time at all, is not enough.
    for other in [
        json!("2026-12-20T10:16:00"),
        json!("2026-12-20"),
        Value::Null,
    ] {
        let t = ready().await;
        t.iphone(notice("Compra de 7,00 € con tarjeta *1111", AT))
            .await;
        let mut w = wallet("Cine Inventado", "7,00 €", "1111", "x");
        w["occurred_at"] = other.clone();
        if other.is_null() {
            // Without a time it is dated today: keep it within a day of the notice.
            t.app
                .db()
                .execute(
                    "UPDATE payments SET occurred_at='2026-12-22', at_utc=NULL",
                    [],
                )
                .unwrap();
        }
        t.iphone(w).await;
        let all = t.all().await;
        assert_eq!(all.len(), 2, "{other}");
        assert_eq!(issues(&all[1])[0], "duplicate", "{other}");
        assert_eq!(
            (
                all[1]["counts"].clone(),
                all[1]["duplicate_of"]["id"].clone()
            ),
            (json!(false), all[0]["id"].clone())
        );
        assert_eq!(all[1]["duplicate_of"]["sources"], json!(["notification"]));
    }
}

#[tokio::test]
async fn an_identical_retry_changes_nothing_even_after_edit_or_delete() {
    let t = ready().await;
    let mut body = wallet("Libreria Ficticia", "19,90 €", "1111", AT);
    body["id"] = json!("w-1");
    let agent = json!({"source": "other", "external_id": "x-1", "merchant": "Taller Ficticio", "amount": "50,00 €", "card_last4": "2222", "occurred_at": AT});
    t.iphone(body.clone()).await;
    assert_eq!(t.register(FINO, agent.clone()).await["result"], "review");
    t.iphone(body.clone()).await;
    // Another agent, another key order: the same data is the same content.
    assert_eq!(t.register(DOT, agent.clone()).await["result"], "already");
    assert_eq!((t.count("payments"), t.count("receipts")), (2, 2));

    let id = t.all().await[0]["id"].clone();
    t.ok(
        "PUT",
        &format!("/api/payments/{id}"),
        edit("Libreria corregida", 1500, AT),
    )
    .await;
    t.iphone(body.clone()).await;
    let p = t.all().await[0].clone();
    assert_eq!(
        (p["merchant"].as_str(), p["eur_cents"].as_i64()),
        (Some("Libreria corregida"), Some(1500))
    );

    t.ok("DELETE", &format!("/api/payments/{id}"), Value::Null)
        .await;
    t.iphone(body).await;
    assert_eq!(
        (t.all().await.len(), t.count("payments")),
        (1, 2),
        "deleted stays deleted"
    );
    t.ok("POST", &format!("/api/payments/{id}/restore"), Value::Null)
        .await;
    assert_eq!(t.all().await.len(), 2);
}

#[tokio::test]
async fn same_id_with_other_content_keeps_both_on_the_iphone_and_is_refused_to_an_agent() {
    let t = ready().await;
    let mut body = wallet("Bar Inventado", "3,00 €", "1111", AT);
    body["id"] = json!("w-9");
    t.iphone(body.clone()).await;
    body["amount"] = json!("4,00 €");
    t.iphone(body.clone()).await;
    t.iphone(body).await;
    let all = t.all().await;
    assert_eq!(
        (all.len(), issues(&all[1])[0], all[1]["counts"].as_bool()),
        (2, "duplicate", Some(false))
    );

    let mut agent =
        json!({"source": "other", "external_id": "x-2", "merchant": "A", "amount": "1,00 €"});
    t.register(DOT, agent.clone()).await;
    agent["amount"] = json!("2,00 €");
    assert!(t
        .tool(DOT, "registrar_pago", agent)
        .await
        .unwrap_err()
        .contains("external_id"));
    assert_eq!((t.count("payments"), t.count("receipts")), (3, 3));
}

#[tokio::test]
async fn two_equal_coffees_are_two_coffees() {
    let t = ready().await;
    for id in ["a", "b"] {
        let mut v = wallet("Cafe Ejemplo", "1,50 €", "1111", AT);
        v["id"] = json!(id);
        t.iphone(v).await;
    }
    // Without id, different times tell them apart.
    t.iphone(wallet(
        "Cafe Ejemplo",
        "1,50 €",
        "1111",
        "2026-12-20T17:00:00",
    ))
    .await;
    let all = t.all().await;
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|p| p["counts"] == true));
    assert_eq!(t.month("2026-12").await["spent_cents"], 450);
}

#[tokio::test]
async fn equal_bodies_without_time_are_kept_and_questioned() {
    for at in [None, Some("2026-12-20")] {
        let t = ready().await;
        let mut v = json!({"merchant": "Kiosco Inventado", "amount": "2,00 €", "card": "1111"});
        if let Some(at) = at {
            v["occurred_at"] = json!(at);
        }
        t.iphone(v.clone()).await;
        t.iphone(v).await;
        let all = t.all().await;
        assert_eq!(
            (
                all.len(),
                issues(&all[1])[0],
                all[1]["duplicate_of"]["id"].clone()
            ),
            (2, "duplicate", all[0]["id"].clone())
        );
    }
    // With a time, the same body is a retry.
    let t = ready().await;
    for _ in 0..2 {
        t.iphone(wallet("Kiosco Inventado", "2,00 €", "1111", AT))
            .await;
    }
    assert_eq!(t.all().await.len(), 1);
}

#[tokio::test]
async fn a_doubtful_match_waits_and_the_person_decides() {
    let t = ready().await;
    t.iphone(wallet("Tienda Uno", "30,00 €", "1111", AT)).await;
    // Same amount and time, a merchant that looks nothing alike.
    t.register(DOT, mail("m1", "Pasarela de Pago", "30,00 €", AT))
        .await;
    let all = t.all().await;
    assert_eq!((all.len(), issues(&all[1])[0]), (2, "duplicate"));
    let m = t.month("2026-12").await;
    assert_eq!(
        (
            m["spent_cents"].as_i64(),
            m["uncounted_cents"].as_i64(),
            m["review_count"].as_i64()
        ),
        (Some(3000), Some(3000), Some(2))
    );

    let id = &all[1]["id"];
    assert_eq!(
        t.resolve(id, json!({"issue": "fx", "eur_cents": 5})).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        t.resolve(id, json!({"issue": "duplicate", "action": "same"}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        t.resolve(id, json!({"issue": "duplicate", "action": "same"}))
            .await,
        StatusCode::CONFLICT
    );
    let all = t.all().await;
    assert_eq!(
        (
            all.len(),
            all[0]["receipts"].as_array().unwrap().len(),
            t.count("receipts")
        ),
        (1, 2, 2)
    );
    // The receipt that moved still answers its retry.
    assert_eq!(
        t.register(DOT, mail("m1", "Pasarela de Pago", "30,00 €", AT))
            .await["result"],
        "already"
    );
    assert_eq!(t.all().await.len(), 1);

    let t = ready().await;
    t.iphone(wallet("Tienda Uno", "30,00 €", "1111", AT)).await;
    t.register(DOT, mail("m1", "Pasarela de Pago", "30,00 €", AT))
        .await;
    let id = t.all().await[1]["id"].clone();
    assert_eq!(
        t.resolve(&id, json!({"issue": "duplicate", "action": "different"}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(t.month("2026-12").await["spent_cents"], 6000);
}

#[tokio::test]
async fn contradicting_cards_or_distant_days_are_different_payments() {
    let t = ready().await;
    t.iphone(wallet("Tienda Uno", "30,00 €", "1111", AT)).await;
    t.iphone(notice(
        "Compra de 30,00 € en TIENDA UNO con tarjeta *2222",
        AT,
    ))
    .await;
    t.register(DOT, mail("m1", "Tienda Uno", "30,00 €", "2026-12-18"))
        .await;
    let all = t.all().await;
    assert_eq!(all.len(), 3);
    assert!(
        all.iter().all(|p| !issues(p).contains(&"duplicate")),
        "{all:#?}"
    );
}

#[tokio::test]
async fn a_subs_charge_that_also_arrives_by_card_counts_once() {
    let subs = json!({"source": "subs", "external_id": "s-1", "merchant": "Video Ficticio", "amount": "12,99 €", "occurred_at": "2026-12-08"});
    let card = wallet(
        "VIDEO FICTICIO.COM",
        "12,99 €",
        "1111",
        "2026-12-08T03:12:00",
    );
    for subs_first in [true, false] {
        let t = ready().await;
        if subs_first {
            t.register(FINO, subs.clone()).await;
            t.iphone(card.clone()).await;
        } else {
            t.iphone(card.clone()).await;
            assert_eq!(t.register(FINO, subs.clone()).await["result"], "merged");
        }
        let all = t.all().await;
        assert_eq!(
            (all.len(), all[0]["card_last4"].as_str()),
            (1, Some("1111"))
        );
        assert_eq!(t.month("2026-12").await["spent_cents"], 1299);
    }
}

#[tokio::test]
async fn a_body_that_is_not_json_is_kept_and_only_three_things_are_refused() {
    let t = ready().await;
    for body in [
        "hola, 12,50 € en algun sitio",
        "[1,2]",
        "{\"amount\": {\"x\": 1}, \"merchant\": 7}",
    ] {
        let (s, v) = t.iphone_raw(body.as_bytes()).await;
        assert_eq!((s, v), (StatusCode::OK, json!({"saved": true})), "{body}");
    }
    let (s, _) = t.iphone_raw(&[0xff, 0xfe, 0x00]).await;
    assert_eq!(s, StatusCode::OK);
    let all = t.all().await;
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|p| issues(p).contains(&"amount")
        && p["counts"] == false
        && p["amount_cents"].is_null()));
    assert_eq!(
        all[0]["receipts"][0]["text"],
        "hola, 12,50 € en algun sitio"
    );

    assert_eq!(t.iphone_raw(b"").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(t.iphone_raw(&vec![b'a'; 16 * 1024]).await.0, StatusCode::OK);
    assert_eq!(
        t.iphone_raw(&vec![b'a'; 16 * 1024 + 1]).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(t.count("payments"), 5);
}

#[tokio::test]
async fn payment_and_receipt_are_written_together_or_not_at_all() {
    let t = ready().await;
    for table in ["receipts", "payments"] {
        t.app
            .db()
            .execute_batch(&format!(
                "CREATE TRIGGER fail BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, 'x'); END"
            ))
            .unwrap();
        let (s, v) = t
            .iphone_raw(
                wallet("Tienda Uno", "1,00 €", "1111", AT)
                    .to_string()
                    .as_bytes(),
            )
            .await;
        assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(v["error"].is_string());
        assert_eq!(
            (t.count("payments"), t.count("receipts")),
            (0, 0),
            "{table}"
        );
        t.app.db().execute_batch("DROP TRIGGER fail").unwrap();
    }
    // The retry after the failure works.
    t.iphone(wallet("Tienda Uno", "1,00 €", "1111", AT)).await;
    assert_eq!((t.count("payments"), t.count("receipts")), (1, 1));
}

#[tokio::test]
async fn iphone_optional_kind_category_and_account() {
    let t = ready().await;
    let acct_id = t
        .ok(
            "POST",
            "/api/accounts",
            json!({"name": "Revolut personal", "group": "daily", "cents": 10000}),
        )
        .await["id"]
        .as_i64()
        .unwrap();
    // Link card 1111 to Revolut personal; leave 2222 unlinked.
    t.ok(
        "PUT",
        "/api/settings/cards",
        json!([
            {"last4": "1111", "name": "Tarjeta 1111", "type": "debit", "account_id": acct_id},
            {"last4": "2222", "name": "Tarjeta 2222", "type": "debit", "account_id": null}
        ]),
    )
    .await;
    // Merchant rule says "super"; iPhone explicit category should take priority.
    t.ok(
        "PUT",
        "/api/rules",
        json!({"merchant": "Bar Prueba", "category": "super"}),
    )
    .await;

    // 1. Purchase with explicit valid category overrides rule; response stays {"saved": true}.
    t.iphone(json!({
        "source": "wallet",
        "merchant": "Bar Prueba",
        "amount": "4,50 €",
        "card": "1111",
        "kind": "purchase",
        "category": "tomar",
        "occurred_at": "2026-12-20T09:00:00"
    }))
    .await;
    // 2. Purchase with unknown category falls back to rule without error.
    t.iphone(json!({
        "source": "wallet",
        "merchant": "Bar Prueba",
        "amount": "6,00 €",
        "card": "1111",
        "category": "inventada",
        "occurred_at": "2026-12-20T09:10:00"
    }))
    .await;
    // 3. Refund with valid category.
    t.iphone(json!({
        "source": "wallet",
        "merchant": "Tienda Devolucion",
        "amount": "2,00 €",
        "card": "1111",
        "kind": "refund",
        "category": "compras",
        "occurred_at": "2026-12-20T09:20:00"
    }))
    .await;
    // 4. Income with explicit account name does not affect spent_cents.
    t.iphone(json!({
        "merchant": "Venta Libro",
        "amount": "15,00 €",
        "kind": "income",
        "account": "Revolut personal",
        "occurred_at": "2026-12-20T09:30:00"
    }))
    .await;
    // 5. Income with linked card (no account field) resolves to linked account via current_card_account.
    t.iphone(json!({
        "merchant": "Regalo",
        "amount": "20,00 €",
        "kind": "income",
        "card": "1111",
        "occurred_at": "2026-12-20T09:40:00"
    }))
    .await;
    // 6. Income with unlinked card leaves account_id null without failing.
    t.iphone(json!({
        "merchant": "Otro Ingreso",
        "amount": "5,00 €",
        "kind": "income",
        "card": "2222",
        "occurred_at": "2026-12-20T09:50:00"
    }))
    .await;
    // 7. Payback without purchase enters review with issue "purchase" and resolves linked card account.
    t.iphone(json!({
        "merchant": "Amigo Bizum",
        "amount": "10,00 €",
        "kind": "payback",
        "card": "1111",
        "occurred_at": "2026-12-20T10:00:00"
    }))
    .await;
    // 8. Empty or unknown kind is ignored without error and keeps purchase default.
    for bad_kind in ["", "transfer", "desconocido"] {
        t.iphone(json!({
            "merchant": "Cafe Normal",
            "amount": "1,00 €",
            "card": "1111",
            "kind": bad_kind,
            "occurred_at": format!("2026-12-20T10:{:02}:00", 10 + bad_kind.len())
        }))
        .await;
    }

    let all = t.all().await;
    assert_eq!(all.len(), 10);

    // Purchase 1: category "tomar" overrode rule "super".
    assert_eq!(
        (all[0]["kind"].as_str(), all[0]["category"].as_str()),
        (Some("purchase"), Some("tomar"))
    );
    // Purchase 2: unknown category fell back to rule "super".
    assert_eq!(
        (all[1]["kind"].as_str(), all[1]["category"].as_str()),
        (Some("purchase"), Some("super"))
    );
    // Refund 3: kind "refund" and category "compras".
    assert_eq!(
        (all[2]["kind"].as_str(), all[2]["category"].as_str()),
        (Some("refund"), Some("compras"))
    );
    // Income 4: explicit account resolved, does not count as spending.
    assert_eq!(
        (
            all[3]["kind"].as_str(),
            all[3]["account_id"].as_i64(),
            all[3]["counts"].as_bool()
        ),
        (Some("income"), Some(acct_id), Some(false))
    );
    // Income 5: linked card resolved to account.
    assert_eq!(
        (
            all[4]["kind"].as_str(),
            all[4]["account_id"].as_i64(),
            all[4]["counts"].as_bool()
        ),
        (Some("income"), Some(acct_id), Some(false))
    );
    // Income 6: unlinked card stays without account.
    assert_eq!(
        (all[5]["kind"].as_str(), all[5]["account_id"].is_null()),
        (Some("income"), true)
    );
    // Payback 7: enters review with issue "purchase" and linked account.
    assert_eq!(
        (
            all[6]["kind"].as_str(),
            all[6]["account_id"].as_i64(),
            issues(&all[6])
        ),
        (Some("payback"), Some(acct_id), vec!["purchase"])
    );
    // Entries 8-10: unknown/empty kind defaulted to purchase.
    for p in &all[7..10] {
        assert_eq!(p["kind"].as_str(), Some("purchase"));
    }

    // Spent = 450 + 600 - 200 + 300 = 1150 cents (income and payback do not touch spent_cents).
    let m = t.month("2026-12").await;
    assert_eq!(m["spent_cents"], 1150);
    // Payback is in review queue.
    let rev = t.get("/api/review").await;
    assert!(rev
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == all[6]["id"]));
}

#[tokio::test]
async fn iphone_unknown_card_still_returns_ignored_without_leaking() {
    let t = ready().await;
    let body = json!({
        "source": "wallet",
        "merchant": "Otra Tarjeta",
        "amount": "9,00 €",
        "card": "9999",
        "kind": "purchase",
        "category": "super",
        "occurred_at": AT
    });
    let (s, v) = t.iphone_raw(body.to_string().as_bytes()).await;
    assert_eq!(
        (s, v),
        (StatusCode::OK, json!({"saved": false, "ignored": true}))
    );
    assert_eq!(t.all().await.len(), 0);
}
