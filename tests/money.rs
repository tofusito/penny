//! What counts, in which month, and what the person decides.
mod common;
use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

const AT: &str = "2026-12-20T10:00:00";

#[tokio::test]
async fn amounts_as_text() {
    let t = ready().await;
    let good = [
        ("12,50 €", 1250),
        ("€12.50", 1250),
        ("1.234,56 €", 123456),
        ("1,234.56 EUR", 123456),
        ("12\u{a0}€", 1200),
    ];
    for (n, (text, _)) in good.iter().enumerate() {
        t.iphone(wallet(&format!("Tienda {n}"), text, "1111", AT))
            .await;
    }
    for text in ["1,234", "gratis", "", "0,00 €"] {
        t.iphone(wallet("Dudosa", text, "1111", AT)).await;
    }
    let all = t.all().await;
    for (p, (text, cents)) in all.iter().zip(good) {
        assert_eq!(p["eur_cents"], cents, "{text}");
    }
    for p in &all[good.len()..] {
        assert_eq!(
            (
                p["amount_cents"].clone(),
                issues(p).contains(&"amount"),
                p["counts"].clone()
            ),
            (Value::Null, true, json!(false))
        );
    }
    let id = &all[good.len()]["id"];
    assert_eq!(
        t.resolve(
            id,
            json!({"issue": "amount", "amount_cents": 0, "currency": "EUR", "eur_cents": null})
        )
        .await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        t.resolve(
            id,
            json!({"issue": "amount", "amount_cents": 500, "currency": "EUR", "eur_cents": null})
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(t.all().await[good.len()]["eur_cents"], 500);
}

#[tokio::test]
async fn a_bare_number_is_never_taken_as_an_amount() {
    let t = ready().await;
    for n in [json!(12), json!(12.5)] {
        let args =
            json!({"source": "other", "external_id": "n", "merchant": "Tienda", "amount": n});
        assert!(t.tool(DOT, "registrar_pago", args).await.is_err());
        let mut body = wallet(&format!("Tienda {n}"), "", "1111", AT);
        body["amount"] = n;
        t.iphone(body).await;
    }
    let all = t.all().await;
    assert_eq!(all.len(), 2, "the refused ones left nothing");
    for p in &all {
        assert_eq!(p["counts"], false);
        assert!(issues(p).contains(&"amount"));
    }
}

#[tokio::test]
async fn other_currencies_count_only_with_their_euros() {
    let t = ready().await;
    t.iphone(wallet("Hotel Inventado", "100,00 USD", "1111", AT))
        .await;
    let mut paid = mail("m1", "Museo Ficticio", "10,00 GBP", AT);
    paid["eur_cents"] = json!(1150);
    t.register(DOT, paid).await;
    let all = t.all().await;
    assert_eq!(
        (
            all[0]["currency"].as_str(),
            all[0]["eur_cents"].clone(),
            issues(&all[0])[0]
        ),
        (Some("USD"), Value::Null, "fx")
    );
    assert_eq!(
        (all[1]["amount_cents"].as_i64(), all[1]["counts"].as_bool()),
        (Some(1000), Some(true))
    );
    assert_eq!(t.month("2026-12").await["spent_cents"], 1150);
    assert_eq!(
        t.resolve(&all[0]["id"], json!({"issue": "fx", "eur_cents": 9200}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(t.month("2026-12").await["spent_cents"], 10350);
}

#[tokio::test]
async fn shared_payments_and_their_refunds() {
    let t = ready().await;
    let mut dinner = edit("Restaurante Ficticio", 6000, "2026-12-01");
    dinner["mine_cents"] = json!(3000);
    t.ok("POST", "/api/payments", dinner.clone()).await;
    assert_eq!(
        t.month("2026-12").await["spent_cents"],
        3000,
        "only my part"
    );
    dinner["mine_cents"] = json!(6001);
    assert_eq!(
        t.call("POST", "/api/payments", dinner).await.0,
        StatusCode::BAD_REQUEST
    );

    t.iphone(wallet("RESTAURANTE FICTICIO", "-20,00 €", "1111", AT))
        .await;
    let refund = t.all().await[1].clone();
    assert_eq!(
        (refund["kind"].as_str(), refund["amount_cents"].as_i64()),
        (Some("refund"), Some(2000))
    );
    assert_eq!(
        (issues(&refund), refund["counts"].as_bool()),
        (vec!["share", "category"], Some(false))
    );
    assert_eq!(
        t.resolve(&refund["id"], json!({"issue": "share", "mine_cents": 1000}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(t.month("2026-12").await["spent_cents"], 2000);

    // An ordinary refund just subtracts, in the month it arrives.
    t.iphone(wallet(
        "Otra Tienda",
        "-5,00 €",
        "1111",
        "2027-01-03T10:00:00",
    ))
    .await;
    assert_eq!(t.month("2027-01").await["spent_cents"], -500);
}

#[tokio::test]
async fn removing_a_card_only_affects_later_payments() {
    let t = ready().await;
    t.iphone(wallet("Tienda Uno", "15,00 €", "•••• 2222", AT))
        .await;
    t.cards(&["1111"]).await;
    assert_eq!(t.month("2026-12").await["spent_cents"], 1500);
    let later = wallet("Tienda Uno", "1,00 €", "2222", "2026-12-21T10:00:00");
    t.iphone_raw(later.to_string().as_bytes()).await;
    assert_eq!(t.all().await.len(), 1);
}

#[tokio::test]
async fn a_missing_card_is_asked_unless_typed_by_hand() {
    let t = ready().await;
    t.iphone(json!({"merchant": "Tienda Uno", "amount": "4,00 €", "occurred_at": AT}))
        .await;
    t.iphone(json!({"merchant": "Tienda Dos", "amount": "6,00 €", "card": "Tarjeta 2222", "occurred_at": AT})).await;
    let mut cash = edit("Mercadillo", 500, "2026-12-20");
    cash["card_last4"] = Value::Null;
    t.ok("POST", "/api/payments", cash).await;
    let all = t.all().await;
    assert_eq!(
        (
            issues(&all[0]),
            all[1]["card_last4"].as_str(),
            all[2]["counts"].as_bool()
        ),
        (vec!["card", "category"], Some("2222"), Some(true))
    );
    assert_eq!(t.month("2026-12").await["spent_cents"], 1100);
    assert_eq!(
        t.resolve(&all[0]["id"], json!({"issue": "card", "card_last4": null}))
            .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(t.month("2026-12").await["spent_cents"], 1500);
    let id = &t.all().await[1]["id"];
    assert_eq!(
        t.resolve(id, json!({"issue": "category", "action": "not_mine"}))
            .await,
        StatusCode::NO_CONTENT
    );
    let p = t.all().await[1].clone();
    assert_eq!(
        (p["excluded"].as_str(), p["counts"].as_bool()),
        (Some("person"), Some(false))
    );

    // A slip is not final: it waits again for exactly what it still had open.
    let id = p["id"].as_i64().unwrap();
    let waits = |list: Value| list.as_array().unwrap().iter().any(|r| r["id"] == id);
    assert!(!waits(t.get("/api/review").await));
    let path = format!("/api/payments/{id}/mine");
    t.ok("POST", &path, Value::Null).await;
    let p = t.all().await[1].clone();
    assert_eq!(
        (&p["excluded"], &p["issues"]),
        (&Value::Null, &json!(["category"]))
    );
    assert!(waits(t.get("/api/review").await));
    let (status, _) = t.call("POST", "/api/payments/999/mine", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Read by its number it is the same as in the list, until it is deleted.
    let path = format!("/api/payments/{id}");
    assert_eq!(t.get(&path).await, p);
    t.ok("DELETE", &path, Value::Null).await;
    let (status, _) = t.call("GET", &path, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn card_bills_and_own_transfers_do_not_count_but_lookalike_shops_do() {
    let t = ready().await;
    for (n, merchant) in [
        "PAGO TARJETA DE CRÉDITO 0042",
        "Traspaso entre cuentas",
        "Traspaso Bar",
        "La Liquidacion Outlet",
        "Bar Pago de Tarjeta de Credito",
    ]
    .iter()
    .enumerate()
    {
        t.iphone(wallet(
            merchant,
            "50,00 €",
            "1111",
            &format!("2026-12-0{}T10:00:00", n + 1),
        ))
        .await;
    }
    let all = t.all().await;
    let kinds: Vec<_> = all.iter().map(|p| p["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        ["settlement", "transfer", "purchase", "purchase", "purchase"]
    );
    assert!(issues(&all[0]).is_empty() && all[0]["counts"] == false && issues(&all[1]).is_empty());
    assert_eq!(t.month("2026-12").await["spent_cents"], 15000);
}

#[tokio::test]
async fn months_and_years_are_counted_in_madrid_from_utc() {
    let t = ready().await;
    // Winter is UTC+1 and summer UTC+2.
    for (n, at) in [
        "2026-11-30T23:30:00Z",
        "2026-12-31T23:30:00Z",
        "2026-07-31T22:30:00Z",
        "2026-12-31T22:59:00Z",
    ]
    .iter()
    .enumerate()
    {
        t.iphone(wallet(&format!("Tienda {n}"), "1,00 €", "1111", at))
            .await;
    }
    let dates: Vec<_> = t
        .all()
        .await
        .iter()
        .map(|p| p["occurred_at"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        dates,
        [
            "2026-12-01T00:30:00",
            "2027-01-01T00:30:00",
            "2026-08-01T00:30:00",
            "2026-12-31T23:59:00"
        ]
    );
    for (month, spent) in [
        ("2026-07", 0),
        ("2026-08", 100),
        ("2026-11", 0),
        ("2026-12", 200),
        ("2027-01", 100),
    ] {
        assert_eq!(t.month(month).await["spent_cents"], spent, "{month}");
    }
}

#[tokio::test]
async fn a_new_plan_does_not_rewrite_earlier_months() {
    let t = ready().await;
    let m = t.month("2026-12").await;
    assert_eq!(
        (
            m["plan"]["salary_cents"].clone(),
            m["allowance_cents"].clone(),
            m["left_cents"].clone(),
            m["plan_from"].clone()
        ),
        (Value::Null, Value::Null, Value::Null, Value::Null)
    );
    let plan = |salary: i64, cap: i64| json!({"salary_cents": salary, "allocations": [{"name": "Comun", "cents": 80000, "kind": "joint"}], "caps": {"comida": cap}});
    t.ok("PUT", "/api/plan/2026-10", plan(200000, 30000)).await;
    t.ok("PUT", "/api/plan/2026-12", plan(220000, 35000)).await;
    for (month, allowance, from) in [
        ("2026-11", 120000, "2026-10"),
        ("2026-12", 140000, "2026-12"),
        ("2027-03", 140000, "2026-12"),
    ] {
        let m = t.month(month).await;
        assert_eq!(
            (m["allowance_cents"].as_i64(), m["plan_from"].as_str()),
            (Some(allowance), Some(from)),
            "{month}"
        );
    }
    t.ok("POST", "/api/payments", edit("Cosa", 1000, "2026-12-02"))
        .await;
    let m = t.month("2026-12").await;
    assert_eq!(m["left_cents"], 139000);
    assert_eq!(
        m["pockets"],
        json!([{"category": "comida", "spent_cents": 0, "cap_cents": 35000, "count": 0}, {"category": "otros", "spent_cents": 1000, "cap_cents": null, "count": 1}])
    );

    let h = t.get("/api/history?months=3").await;
    let months: Vec<_> = h
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["month"].as_str().unwrap(),
                m["allowance_cents"].clone(),
                m["spent_cents"].clone(),
            )
        })
        .collect();
    assert_eq!(
        months,
        [
            ("2026-10", json!(120000), json!(0)),
            ("2026-11", json!(120000), json!(0)),
            ("2026-12", json!(140000), json!(1000))
        ]
    );
    assert_eq!(h[2]["by_category"], json!({"otros": 1000}));
    assert_eq!(t.get("/api/history").await.as_array().unwrap().len(), 12);
    for (method, path, body) in [
        ("PUT", "/api/plan/2026-13", plan(1, 1)),
        ("PUT", "/api/plan/2026-12", plan(-1, 1)),
        ("PUT", "/api/plan/2026-12", json!({"salary_cents": 1})),
        ("GET", "/api/month/2026-1", Value::Null),
        ("GET", "/api/history?months=0", Value::Null),
        ("GET", "/api/history?months=x", Value::Null),
    ] {
        let (s, v) = t.call(method, path, body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}");
        assert!(v["error"].is_string(), "{path}: {v}");
    }
}

#[tokio::test]
async fn a_month_compares_with_the_one_before_by_the_same_day() {
    let t = ready().await;
    assert_eq!(t.month("2026-12").await["previous_cents"], Value::Null);
    for (cents, day) in [
        (1000, "2026-11-22"),
        (500, "2026-11-23"),
        (300, "2026-12-05"),
    ] {
        t.ok("POST", "/api/payments", edit("Cosa", cents, day))
            .await;
    }
    // Today is 22 December: what November spent after the 22nd does not count yet.
    assert_eq!(t.month("2026-12").await["previous_cents"], 1000);
    assert_eq!(t.month("2026-11").await["previous_cents"], Value::Null);
    t.ok("POST", "/api/payments", edit("Cosa", 700, "2026-10-31"))
        .await;
    assert_eq!(t.month("2026-11").await["previous_cents"], 700);
}

#[tokio::test]
async fn a_year_adds_up_by_month_category_and_shop() {
    let t = ready().await;
    let empty = t.get("/api/year/2026").await;
    assert_eq!(
        (empty["spent_cents"].clone(), empty["average_cents"].clone()),
        (json!(0), Value::Null)
    );
    assert_eq!(empty["months"].as_array().unwrap().len(), 12);
    assert_eq!(empty["first_year"], 2026);

    for (shop, cents, day, category, kind) in [
        ("Mercado Río", 9900, "2025-12-31", "comida", "purchase"),
        ("Mercado Río", 1000, "2026-01-10", "comida", "purchase"),
        ("MERCADO RIO", 3000, "2026-11-10", "comida", "purchase"),
        ("Mercado Río", 500, "2026-11-12", "comida", "refund"),
        ("Mercado Río", 200, "2026-12-01", "compras", "purchase"),
        ("Cine", 800, "2026-12-02", "ocio", "purchase"),
        ("Cargo", 90000, "2026-12-03", "otros", "settlement"),
    ] {
        let mut p = edit(shop, cents, day);
        p["category"] = json!(category);
        p["kind"] = json!(kind);
        t.ok("POST", "/api/payments", p).await;
    }
    let y = t.get("/api/year/2026").await;
    assert_eq!(
        (&y["spent_cents"], &y["count"], &y["first_year"]),
        (&json!(4500), &json!(5), &json!(2025))
    );
    // December is not over: 3500 between the eleven whole months.
    assert_eq!(y["average_cents"], 318);
    assert_eq!(y["months"][10]["spent_cents"], 2500);
    assert_eq!(
        y["months"][11]["by_category"],
        json!({"compras": 200, "ocio": 800})
    );
    let names: Vec<_> = y["categories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k["category"].as_str().unwrap(), &k["spent_cents"]))
        .collect();
    assert_eq!(
        names,
        [
            ("comida", &json!(3500)),
            ("ocio", &json!(800)),
            ("compras", &json!(200))
        ]
    );
    assert_eq!(
        y["categories"][0]["merchants"],
        json!([{"merchant": "Mercado Río", "spent_cents": 3500, "count": 3}])
    );
    assert_eq!(
        y["merchants"],
        json!([{"merchant": "Mercado Río", "spent_cents": 3700, "count": 4}, {"merchant": "Cine", "spent_cents": 800, "count": 1}])
    );
    let last = t.get("/api/year/2025").await;
    assert_eq!(
        (&last["spent_cents"], &last["average_cents"]),
        (&json!(9900), &json!(9900))
    );
    for path in ["/api/year/2027", "/api/year/1999", "/api/year/x"] {
        assert_eq!(
            t.call("GET", path, Value::Null).await.0,
            StatusCode::BAD_REQUEST,
            "{path}"
        );
    }
}

#[tokio::test]
async fn rules_classify_what_comes_and_what_was_open_only() {
    let t = ready().await;
    for (merchant, day) in [
        ("Super Ficticio", "01"),
        ("SUPER FICTICIO", "02"),
        ("Super Ficticio", "03"),
        ("", "04"),
    ] {
        t.iphone(wallet(
            merchant,
            "10,00 €",
            "1111",
            &format!("2026-12-{day}T10:00:00"),
        ))
        .await;
    }
    let ids: Vec<Value> = t.all().await.iter().map(|p| p["id"].clone()).collect();
    assert_eq!(
        t.resolve(
            &ids[0],
            json!({"issue": "category", "category": "ocio", "remember": false})
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        t.resolve(
            &ids[1],
            json!({"issue": "category", "category": "comida", "remember": true})
        )
        .await,
        StatusCode::NO_CONTENT
    );
    let categories: Vec<_> = t
        .all()
        .await
        .iter()
        .map(|p| p["category"].clone())
        .collect();
    assert_eq!(
        categories,
        [json!("ocio"), json!("comida"), json!("comida"), Value::Null]
    );
    t.iphone(wallet(
        "super ficticio",
        "1,00 €",
        "1111",
        "2026-12-05T10:00:00",
    ))
    .await;
    assert_eq!(t.all().await[4]["category"], "comida");

    let s = t.get("/api/settings").await;
    assert_eq!(
        (
            s["rules"].as_array().unwrap().len(),
            s["cards"].as_array().unwrap().len(),
            s["password"].as_bool()
        ),
        (1, 3, Some(false))
    );
    // A hint from an agent is only a suggestion.
    let mut hinted = mail("m1", "Gimnasio Inventado", "30,00 €", AT);
    hinted["category"] = json!("salud");
    t.register(DOT, hinted).await;
    let p = t.all().await[5].clone();
    assert_eq!(
        (p["category"].clone(), p["proposal"].clone()),
        (Value::Null, json!({"category": "salud", "by": "dot"}))
    );
    t.ok(
        "PUT",
        "/api/rules",
        json!({"merchant": "Gimnasio Inventado", "category": "salud"}),
    )
    .await;
    assert_eq!(t.all().await[5]["category"], "salud");
    let rule = t.get("/api/settings").await["rules"][0]["id"].clone();
    t.ok("DELETE", &format!("/api/rules/{rule}"), Value::Null)
        .await;
    assert_eq!(
        t.call("DELETE", &format!("/api/rules/{rule}"), Value::Null)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        t.call(
            "PUT",
            "/api/rules",
            json!({"merchant": "  ", "category": "salud"})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn pages_search_and_bad_requests() {
    let t = ready().await;
    for n in 0..55 {
        t.ok(
            "POST",
            "/api/payments",
            edit(
                &format!("Puesto {n:02}"),
                100 + n,
                &format!("2026-12-{:02}", 1 + n % 3),
            ),
        )
        .await;
    }
    let first = t.get("/api/payments").await;
    assert_eq!(first["items"].as_array().unwrap().len(), 50);
    let second = t
        .get(&format!(
            "/api/payments?before={}",
            first["next"].as_str().unwrap()
        ))
        .await;
    assert_eq!(
        (
            second["items"].as_array().unwrap().len(),
            second["next"].clone()
        ),
        (5, Value::Null)
    );
    let mut ids: Vec<_> = [&first, &second]
        .iter()
        .flat_map(|p| {
            p["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["id"].as_i64().unwrap())
        })
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 55);
    assert_eq!(
        t.get("/api/payments?q=puesto%2007&month=2026-12&category=otros")
            .await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(t.get("/api/payments?month=2026-11").await["items"]
        .as_array()
        .unwrap()
        .is_empty());
    for path in [
        "/api/payments?before=x",
        "/api/payments?category=nada",
        "/api/payments?month=ayer",
    ] {
        assert_eq!(
            t.call("GET", path, Value::Null).await.0,
            StatusCode::BAD_REQUEST,
            "{path}"
        );
    }
    let mut bad = edit("A", 100, "2026-12-01");
    bad["card_last4"] = json!("11a1");
    assert_eq!(
        t.call("POST", "/api/payments", bad).await.0,
        StatusCode::BAD_REQUEST
    );
    for path in ["/api/payments/999", "/api/payments/abc"] {
        assert_eq!(
            t.call("PUT", path, edit("A", 100, "2026-12-01")).await.0,
            StatusCode::NOT_FOUND
        );
    }
    // A plain form from another site cannot write.
    let (s, _) = t
        .send(
            "POST",
            "/api/payments",
            &[("content-type", "text/plain")],
            edit("A", 100, "2026-12-01").to_string().into_bytes(),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}
