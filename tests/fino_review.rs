//! FINO's review through the in-process HTTP router.
mod common;
use common::*;
use serde_json::{json, Value};

async fn list(t: &T, from: &str, to: &str) -> Value {
    t.tool(FINO, "listar_pagos", json!({"desde": from, "hasta": to}))
        .await
        .unwrap()
}

async fn pending(t: &T) -> Value {
    t.tool(FINO, "listar_pendientes", json!({})).await.unwrap()
}

async fn month(t: &T, month: &str) -> Value {
    t.tool(FINO, "ver_mes", json!({"month": month}))
        .await
        .unwrap()
}

#[tokio::test]
async fn reading_an_unreadable_email_does_not_consume_a_second_item() {
    let t = ready().await;
    let at = "2026-12-20T10:00:00";
    let unread = t
        .register(DOT, mail("m1", "Tienda Ficticia", "1,234", at))
        .await;
    assert_eq!(unread["issues"], json!(["amount", "category"]));

    let first = mail("m1", "Tienda Ficticia", "12,34 €", at);
    let read = t.register(FINO, first.clone()).await;
    assert_eq!(read["result"], "already");
    assert_eq!(read["id"], unread["id"]);

    let mut second = first;
    second["item"] = json!(2);
    let added = t.register(FINO, second.clone()).await;
    assert_ne!(added["id"], read["id"]);
    assert_eq!(added["result"], "review");
    assert_eq!(added["issues"], json!(["category"]));
    assert_eq!(added["counts"], true);
    for reader in [FINO, DOT] {
        let retry = t.register(reader, second.clone()).await;
        assert_eq!(retry["result"], "already");
        assert_eq!(retry["id"], added["id"]);
    }

    let day = list(&t, "2026-12-20", "2026-12-20").await;
    assert_eq!(day.as_array().unwrap().len(), 2);
    assert_eq!(day[0]["id"], added["id"]);
    assert_eq!(day[1]["id"], read["id"]);
    assert_eq!(pending(&t).await.as_array().unwrap().len(), 2);
    assert_eq!(month(&t, "2026-12").await["spent_cents"], 2468);
}

#[tokio::test]
async fn fino_reads_a_week_across_months_without_losing_or_counting_pending_twice() {
    let t = ready().await;
    let at = "2026-11-30T23:05:00Z"; // December 1 in Madrid.
    t.iphone(wallet("Tienda Ficticia", "8,00 €", "1111", at))
        .await;
    t.iphone(notice(
        "Pago de 8,00 EUR en Tienda Ficticia con tarjeta 1111",
        at,
    ))
    .await;
    let payment = t
        .register(
            FINO,
            mail("tienda", "Tienda Ficticia", "8,00 €", "2026-12-01"),
        )
        .await;
    assert_eq!(payment["result"], "merged");
    let other = t
        .register(FINO, mail("pasarela", "Pasarela Ficticia", "8,00 €", at))
        .await;
    assert_eq!(other["result"], "review");

    let november = t
        .register(
            FINO,
            mail(
                "kiosco",
                "Kiosco Ficticio",
                "2,00 €",
                "2026-11-30T22:59:59Z",
            ),
        )
        .await;
    let day = list(&t, "2026-12-01", "2026-12-01").await;
    assert_eq!(day.as_array().unwrap().len(), 2);
    assert_eq!(day[0]["id"], other["id"]);
    assert_eq!(day[0]["issues"], json!(["duplicate", "category"]));
    assert_eq!(day[0]["counts"], false);
    assert_eq!(day[1]["id"], payment["id"]);
    assert_eq!(day[1]["occurred_at"], "2026-12-01T00:05:00");
    assert_eq!(
        day[1]["sources"],
        json!(["email", "notification", "wallet"])
    );
    assert_eq!(day[1]["email_ids"], json!(["tienda"]));
    assert_eq!(day[1]["issues"], json!(["category"]));
    assert_eq!(day[1]["counts"], true);

    let week = list(&t, "2026-11-27", "2026-12-03").await;
    assert_eq!(week.as_array().unwrap().len(), 3);
    assert_eq!(week[0], day[0]);
    assert_eq!(week[1], day[1]);
    assert_eq!(week[2]["id"], november["id"]);
    assert_eq!(week[2]["occurred_at"], "2026-11-30T23:59:59");
    assert_eq!(month(&t, "2026-11").await["spent_cents"], 200);
    let december = month(&t, "2026-12").await;
    assert_eq!(december["spent_cents"], 800);
    assert_eq!(december["uncounted_cents"], 800);
    assert_eq!(
        december["pockets"],
        json!([
            {"category": null, "spent_cents": 800, "count": 1, "cap_cents": null}
        ])
    );
    let review = pending(&t).await;
    assert_eq!(review.as_array().unwrap().len(), 3);
    assert_eq!(review[0]["duplicate_of"]["id"], payment["id"]);

    t.tool(
        FINO,
        "proponer_categoria",
        json!({"id": payment["id"], "category": "compras"}),
    )
    .await
    .unwrap();
    let review = pending(&t).await;
    assert_eq!(review[1]["issues"], json!(["category"]));
    assert_eq!(
        review[1]["proposal"],
        json!({"category": "compras", "by": "fino"})
    );
    assert_eq!(month(&t, "2026-12").await["spent_cents"], 800);
}
