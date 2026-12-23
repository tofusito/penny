//! A server in memory with made-up keys and cards, driven only through HTTP.
#![allow(dead_code)]
use app::{
    auth::{Keys, WebAuth},
    router, store, App,
};
use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

pub const IPHONE: &str = "made-up-iphone-key-0000000000000000";
pub const FINO: &str = "made-up-fino-key-000000000000000000";
pub const DOT: &str = "made-up-dot-key-0000000000000000000";

pub fn keys() -> Keys {
    Keys {
        iphone: Some(IPHONE.into()),
        fino: Some(FINO.into()),
        dot: Some(DOT.into()),
        dot_access: None,
    }
}

pub struct T {
    pub app: Arc<App>,
    pub router: Router,
}

pub fn server(web: WebAuth, keys: Keys) -> T {
    let db = store::open(":memory:").unwrap();
    let app = Arc::new(App {
        db: Mutex::new(db),
        web,
        keys,
        fixed_today: Some("2026-12-22".parse().unwrap()),
    });
    T {
        router: router(app.clone(), "/no-existe"),
        app,
    }
}

/// Open web, all keys and the three made-up cards.
pub async fn ready() -> T {
    let t = server(WebAuth::Open, keys());
    t.cards(&["1111", "2222", "3333"]).await;
    t
}

impl T {
    pub async fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let mut r = Request::builder().method(method).uri(path);
        for (k, v) in headers {
            r = r.header(*k, *v);
        }
        let r = self
            .router
            .clone()
            .oneshot(r.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = r.status();
        let bytes = r.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    pub async fn call(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let body = if body.is_null() {
            Vec::new()
        } else {
            body.to_string().into_bytes()
        };
        self.send(method, path, &[("content-type", "application/json")], body)
            .await
    }
    pub async fn get(&self, path: &str) -> Value {
        let (s, v) = self.call("GET", path, Value::Null).await;
        assert_eq!(s, StatusCode::OK, "{path}: {v}");
        v
    }
    /// A write that must work.
    pub async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (s, v) = self.call(method, path, body).await;
        assert!(s.is_success(), "{method} {path}: {s} {v}");
        v
    }
    pub async fn cards(&self, list: &[&str]) {
        let list: Vec<Value> = list.iter().map(|d| json!({"last4": d, "name": format!("Tarjeta {d}"), "type": if *d == "3333" { "credit" } else { "debit" }})).collect();
        self.ok("PUT", "/api/settings/cards", json!(list)).await;
    }
    pub async fn iphone_raw(&self, body: &[u8]) -> (StatusCode, Value) {
        let auth = format!("Bearer {IPHONE}");
        self.send(
            "POST",
            "/ingest",
            &[("authorization", &auth)],
            body.to_vec(),
        )
        .await
    }
    pub async fn iphone(&self, body: Value) {
        let (s, v) = self.iphone_raw(body.to_string().as_bytes()).await;
        assert_eq!((s, v), (StatusCode::OK, json!({"saved": true})));
    }
    pub async fn rpc(&self, key: &str, method: &str, params: Value) -> (StatusCode, Value) {
        let auth = format!("Bearer {key}");
        let body =
            json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
        self.send(
            "POST",
            "/mcp",
            &[
                ("content-type", "application/json"),
                ("authorization", &auth),
            ],
            body.into_bytes(),
        )
        .await
    }
    /// A tool call: its parsed answer, or the error text.
    pub async fn tool(&self, key: &str, name: &str, args: Value) -> Result<Value, String> {
        let (s, v) = self
            .rpc(key, "tools/call", json!({"name": name, "arguments": args}))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let text = v["result"]["content"][0]["text"]
            .as_str()
            .expect("text")
            .to_string();
        if v["result"]["isError"] == true {
            Err(text)
        } else {
            Ok(serde_json::from_str(&text).unwrap())
        }
    }
    pub async fn register(&self, key: &str, args: Value) -> Value {
        self.tool(key, "registrar_pago", args).await.unwrap()
    }
    pub async fn month(&self, m: &str) -> Value {
        self.get(&format!("/api/month/{m}")).await
    }
    /// Every payment still shown, oldest id first.
    pub async fn all(&self) -> Vec<Value> {
        let mut v = self.get("/api/payments").await["items"]
            .as_array()
            .unwrap()
            .clone();
        v.sort_by_key(|p| p["id"].as_i64());
        v
    }
    pub async fn resolve(&self, id: &Value, body: Value) -> StatusCode {
        self.call("POST", &format!("/api/payments/{id}/resolve"), body)
            .await
            .0
    }
    pub fn count(&self, table: &str) -> i64 {
        self.app
            .db()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}

pub fn wallet(merchant: &str, amount: &str, card: &str, at: &str) -> Value {
    json!({"source": "wallet", "merchant": merchant, "amount": amount, "card": card, "occurred_at": at})
}
pub fn notice(text: &str, at: &str) -> Value {
    json!({"source": "notification", "text": text, "occurred_at": at})
}
pub fn mail(id: &str, merchant: &str, amount: &str, at: &str) -> Value {
    let mut v = json!({"source": "email", "merchant": merchant, "amount": amount, "card_last4": "1111", "occurred_at": at});
    if !id.is_empty() {
        v["external_id"] = json!(id);
    }
    v
}
/// The full form of the web app.
pub fn edit(merchant: &str, cents: i64, at: &str) -> Value {
    json!({"occurred_at": at, "merchant": merchant, "kind": "purchase", "amount_cents": cents, "currency": "EUR", "eur_cents": null,
        "mine_cents": null, "card_last4": "1111", "category": "otros", "note": "", "remember": false})
}
pub fn issues(p: &Value) -> Vec<&str> {
    p["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i.as_str().unwrap())
        .collect()
}
