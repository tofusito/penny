//! Each key opens only its own door.
mod common;
use app::auth::{Access, Keys, Password, WebAuth};
use axum::http::StatusCode;
use common::*;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use serde_json::{json, Value};

const TEAM: &str = "equipo.cloudflareaccess.com";

fn access(audience: &str) -> Access {
    Access::with_keys(
        TEAM,
        audience.into(),
        serde_json::from_str(include_str!("test-only.jwks.json")).unwrap(),
    )
}
/// Signed with a key made up for these tests: it opens nothing.
fn pass(aud: &str, email: Option<&str>, issuer: &str, ttl: i64, alg: Algorithm) -> String {
    let mut h = Header::new(alg);
    h.kid = Some("k1".into());
    let key = if alg == Algorithm::HS256 {
        EncodingKey::from_secret(b"x").unwrap()
    } else {
        EncodingKey::from_rsa_pem(include_bytes!("test-only.pem")).unwrap()
    };
    let mut claims = json!({"aud": [aud], "iss": format!("https://{issuer}"), "exp": jiff::Timestamp::now().as_second() + ttl});
    if let Some(email) = email {
        claims["email"] = json!(email);
    }
    encode(&h, &claims, &key).unwrap()
}
fn good(aud: &str, email: Option<&str>) -> String {
    pass(aud, email, TEAM, 600, Algorithm::RS256)
}

/// Name, headers, and whether it opens (web, ingest, mcp).
type Who = (&'static str, Vec<(&'static str, String)>, [bool; 3]);

/// Every route with a valid request, so that only the key decides.
fn routes() -> Vec<(&'static str, &'static str, Value)> {
    let e = edit("A", 100, "2026-12-01");
    vec![
        ("GET", "/api/month/2026-12", Value::Null),
        ("GET", "/api/history", Value::Null),
        ("GET", "/api/year/2026", Value::Null),
        ("GET", "/api/payments", Value::Null),
        ("POST", "/api/payments", e.clone()),
        ("GET", "/api/payments/1", Value::Null),
        ("PUT", "/api/payments/1", e),
        ("DELETE", "/api/payments/1", Value::Null),
        ("POST", "/api/payments/1/restore", Value::Null),
        ("POST", "/api/payments/1/mine", Value::Null),
        ("GET", "/api/review", Value::Null),
        (
            "POST",
            "/api/payments/1/resolve",
            json!({"issue": "duplicate", "action": "same"}),
        ),
        (
            "PUT",
            "/api/plan/2026-12",
            json!({"salary_cents": null, "allocations": [], "caps": {}}),
        ),
        ("GET", "/api/payroll/2026-12", Value::Null),
        (
            "PUT",
            "/api/payroll/2026-12",
            json!({"received_cents": 1, "parts": []}),
        ),
        ("GET", "/api/settings", Value::Null),
        ("PUT", "/api/settings/cards", json!([])),
        (
            "PUT",
            "/api/rules",
            json!({"merchant": "A", "category": "casa"}),
        ),
        ("DELETE", "/api/rules/1", Value::Null),
        (
            "GET",
            "/api/accounts/1/movements?month=2026-12",
            Value::Null,
        ),
        ("GET", "/api/direct-debits", Value::Null),
        (
            "POST",
            "/api/direct-debits",
            json!({"account_id":1,"merchant":"Luz inventada","category":"casa","day":22,"cents":100,"automatic":false,"active":true}),
        ),
        (
            "PUT",
            "/api/direct-debits/1",
            json!({"account_id":1,"merchant":"Luz inventada","category":"casa","day":22,"cents":100,"automatic":false,"active":true}),
        ),
        ("GET", "/api/networth", Value::Null),
        (
            "POST",
            "/api/accounts",
            json!({"name": "A", "group": "daily", "cents": 1, "quote": null, "units": null}),
        ),
        (
            "PUT",
            "/api/accounts/1",
            json!({"name": "A", "group": "daily", "quote": null}),
        ),
        ("POST", "/api/accounts/1/reading", json!({"cents": 1})),
        ("DELETE", "/api/accounts/1/reading", Value::Null),
        (
            "PUT",
            "/api/accounts/1/units",
            json!({"units": "1", "reason": "correction"}),
        ),
        ("POST", "/api/accounts/1/price", json!({"accept": true})),
        ("POST", "/api/accounts/1/close", Value::Null),
        ("POST", "/api/accounts/1/reopen", Value::Null),
        (
            "POST",
            "/api/goals",
            json!({"name": "A", "saved_cents": 1, "target_cents": null}),
        ),
        (
            "PUT",
            "/api/goals/1",
            json!({"name": "A", "saved_cents": 1, "target_cents": null}),
        ),
        ("DELETE", "/api/goals/1", Value::Null),
        ("POST", "/ingest", json!({"amount": "1,00 €"})),
        (
            "POST",
            "/mcp",
            json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
        ),
    ]
}

#[tokio::test]
async fn every_credential_against_every_route() {
    for web_is_access in [false, true] {
        let web = if web_is_access {
            WebAuth::Access(access("web"))
        } else {
            WebAuth::Password(Password::new("una frase larga".into(), vec![1]))
        };
        let t = server(
            web,
            Keys {
                dot_access: Some(access("mcp")),
                ..keys()
            },
        );
        let session = if web_is_access {
            (
                "cf-access-jwt-assertion",
                good("web", Some("persona@ejemplo.test")),
            )
        } else {
            let (_, cookie) = enter(&t, "una frase larga").await;
            ("cookie", cookie)
        };
        let bearer = |k: &str| ("authorization", format!("Bearer {k}"));
        let jwt = |t: String| ("cf-access-jwt-assertion", t);
        let who: Vec<Who> = vec![
            ("nothing", vec![], [false, false, false]),
            ("person", vec![session.clone()], [true, false, false]),
            ("iphone", vec![bearer(IPHONE)], [false, true, false]),
            ("fino", vec![bearer(FINO)], [false, false, true]),
            ("dot", vec![bearer(DOT)], [false, false, true]),
            ("empty bearer", vec![bearer("")], [false, false, false]),
            (
                "unknown bearer",
                vec![bearer("opaque-oauth-token")],
                [false, false, false],
            ),
            (
                "mcp pass",
                vec![jwt(good("mcp", Some("persona@ejemplo.test")))],
                [false, false, true],
            ),
            (
                "opaque bearer and mcp pass",
                vec![
                    bearer("opaque-oauth-token"),
                    jwt(good("mcp", Some("persona@ejemplo.test"))),
                ],
                [false, false, true],
            ),
            (
                "iphone key and mcp pass",
                vec![
                    bearer(IPHONE),
                    jwt(good("mcp", Some("persona@ejemplo.test"))),
                ],
                [false, true, false],
            ),
            (
                "mcp pass without email",
                vec![jwt(good("mcp", None))],
                [false, false, false],
            ),
            (
                "mcp pass with empty email",
                vec![jwt(good("mcp", Some("")))],
                [false, false, false],
            ),
            (
                "web pass",
                vec![jwt(good("web", Some("persona@ejemplo.test")))],
                [web_is_access, false, false],
            ),
            (
                "other audience",
                vec![jwt(good("otra", Some("persona@ejemplo.test")))],
                [false, false, false],
            ),
            (
                "other team",
                vec![jwt(pass(
                    "mcp",
                    Some("a@b.test"),
                    "otro.cloudflareaccess.com",
                    600,
                    Algorithm::RS256,
                ))],
                [false, false, false],
            ),
            (
                "expired",
                vec![jwt(pass(
                    "mcp",
                    Some("a@b.test"),
                    TEAM,
                    -600,
                    Algorithm::RS256,
                ))],
                [false, false, false],
            ),
            (
                "wrong signature",
                vec![jwt(pass(
                    "mcp",
                    Some("a@b.test"),
                    TEAM,
                    600,
                    Algorithm::HS256,
                ))],
                [false, false, false],
            ),
            (
                "garbage pass",
                vec![jwt("a.b.c".into())],
                [false, false, false],
            ),
        ];
        for (name, headers, [web, ingest, mcp]) in who {
            for (method, path, body) in routes() {
                let mut h: Vec<(&str, &str)> =
                    headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
                h.push(("content-type", "application/json"));
                let body = if body.is_null() {
                    Vec::new()
                } else {
                    body.to_string().into_bytes()
                };
                let (status, _) = t.send(method, path, &h, body).await;
                let open = match path {
                    "/ingest" => ingest,
                    "/mcp" => mcp,
                    _ => web,
                };
                let refused = matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN);
                assert_eq!(!refused, open, "{name} {method} {path}: {status}");
                if refused && path.starts_with("/api") {
                    assert_eq!(
                        status,
                        if web_is_access {
                            StatusCode::FORBIDDEN
                        } else {
                            StatusCode::UNAUTHORIZED
                        }
                    );
                }
            }
        }
    }
}

#[tokio::test]
async fn a_pass_records_as_dot() {
    let t = server(
        WebAuth::Open,
        Keys {
            dot_access: Some(access("mcp")),
            ..Keys::default()
        },
    );
    let jwt = good("mcp", Some("persona@ejemplo.test"));
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "registrar_pago", "arguments": {"source": "other", "external_id": "1", "amount": "1,00 €"}}});
    let h = [
        ("content-type", "application/json"),
        ("authorization", "Bearer opaco"),
        ("cf-access-jwt-assertion", jwt.as_str()),
    ];
    assert_eq!(
        t.send("POST", "/mcp", &h, body.to_string().into_bytes())
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        t.get("/api/payments").await["items"][0]["receipts"][0]["by"],
        "dot"
    );
    // Without keys, their doors stay closed.
    assert_eq!(t.iphone_raw(b"{}").await.0, StatusCode::UNAUTHORIZED);
}

async fn enter(t: &T, password: &str) -> (StatusCode, String) {
    use tower::ServiceExt;
    let r = axum::http::Request::post("/api/session")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            json!({ "password": password }).to_string(),
        ))
        .unwrap();
    let r = t.router.clone().oneshot(r).await.unwrap();
    let cookie = r
        .headers()
        .get("set-cookie")
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    (r.status(), cookie.split(';').next().unwrap().to_string())
}

#[tokio::test]
async fn password_sessions() {
    let door = |p: &str, secret: &[u8]| {
        server(
            WebAuth::Password(Password::new(p.into(), secret.to_vec())),
            keys(),
        )
    };
    let t = door("una frase larga", b"secreto");
    assert_eq!(
        enter(&t, "una frase corta").await,
        (StatusCode::UNAUTHORIZED, String::new())
    );
    let (s, cookie) = enter(&t, "una frase larga").await;
    assert_eq!(
        (s, cookie.starts_with("session=")),
        (StatusCode::NO_CONTENT, true)
    );
    let see = |t: T, c: String| async move {
        t.send("GET", "/api/settings", &[("cookie", &c)], vec![])
            .await
    };
    let (s, v) = see(t, format!("otra=1; {cookie}")).await;
    assert_eq!((s, v["password"].as_bool()), (StatusCode::OK, Some(true)));
    // The pass survives a restart, but not another password or another installation.
    assert_eq!(
        see(door("una frase larga", b"secreto"), cookie.clone())
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        see(door("otra frase larga", b"secreto"), cookie.clone())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        see(door("una frase larga", b"otro"), cookie).await.0,
        StatusCode::UNAUTHORIZED
    );

    let t = door("una frase larga", b"secreto");
    let attempt = || enter(&t, "no");
    let (x, y) = tokio::join!(attempt(), attempt());
    assert_eq!(
        [x.0, y.0],
        [StatusCode::UNAUTHORIZED, StatusCode::TOO_MANY_REQUESTS]
    );
}

/// A cookie signed by the previous release (jsonwebtoken 9) for the password and secret below, good until 2100.
const ISSUED_BEFORE: &str = "session=eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJleHAiOjQxMDI0NDQ4MDB9.2rVTaieJ954GfM9I2816pnx_jM9tNRaoeu0pZF_HqEo";

/// Claims signed as they come, whatever their types.
fn signed(claims: &Value, alg: Algorithm) -> String {
    let mut h = Header::new(alg);
    h.kid = Some("k1".into());
    let key = if alg == Algorithm::HS256 {
        EncodingKey::from_secret(b"secretouna frase larga").unwrap()
    } else {
        EncodingKey::from_rsa_pem(include_bytes!("test-only.pem")).unwrap()
    };
    encode(&h, claims, &key).unwrap()
}

#[tokio::test]
async fn claims_of_the_wrong_shape_never_open_more() {
    let later = jiff::Timestamp::now().as_second() + 600;
    let pass = json!({"aud": ["web"], "iss": format!("https://{TEAM}"), "exp": later});
    let with = |base: &Value, claim: &str, value: Value| {
        let mut c = base.clone();
        if value.is_null() {
            c.as_object_mut().unwrap().remove(claim);
        } else {
            c[claim] = value;
        }
        c
    };
    let behind_access = server(WebAuth::Access(access("web")), keys());
    let behind_password = server(
        WebAuth::Password(Password::new("una frase larga".into(), b"secreto".to_vec())),
        keys(),
    );
    let opens = |t: &T, name: &'static str, value: String| {
        let router = T {
            app: t.app.clone(),
            router: t.router.clone(),
        };
        async move {
            let (status, _) = router
                .send("GET", "/api/settings", &[(name, &value)], vec![])
                .await;
            status == StatusCode::OK
        }
    };
    let access_opens = |c: Value| {
        opens(
            &behind_access,
            "cf-access-jwt-assertion",
            signed(&c, Algorithm::RS256),
        )
    };
    let cookie_opens = |c: Value| {
        opens(
            &behind_password,
            "cookie",
            format!("session={}", signed(&c, Algorithm::HS256)),
        )
    };
    let cookie = json!({"exp": later});

    assert!(access_opens(pass.clone()).await);
    assert!(cookie_opens(cookie.clone()).await);
    assert!(opens(&behind_password, "cookie", ISSUED_BEFORE.into()).await);
    for bad in [json!("4102444800"), json!("mañana"), json!({}), Value::Null] {
        assert!(
            !access_opens(with(&pass, "exp", bad.clone())).await,
            "{bad}"
        );
        assert!(
            !cookie_opens(with(&cookie, "exp", bad.clone())).await,
            "{bad}"
        );
    }
    for claim in ["aud", "iss"] {
        assert!(
            !access_opens(with(&pass, claim, Value::Null)).await,
            "{claim}"
        );
    }
    // `nbf` is not part of what we check: a malformed one changes nothing, and neither saves an expired pass.
    for bad in [json!("pronto"), json!("4102444800")] {
        assert!(access_opens(with(&pass, "nbf", bad.clone())).await, "{bad}");
        assert!(
            cookie_opens(with(&cookie, "nbf", bad.clone())).await,
            "{bad}"
        );
        let expired = with(&with(&pass, "nbf", bad.clone()), "exp", json!(later - 1200));
        assert!(!access_opens(expired).await, "{bad}");
    }
}
