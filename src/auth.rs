//! Who gets in. Each key opens only its own door: the person the web API, the iPhone `/ingest`, the agents `/mcp`.
use crate::store::{Agent, Error, Res};
use axum::http::{
    header::{AUTHORIZATION, COOKIE},
    HeaderMap, StatusCode,
};
use jsonwebtoken::{
    decode, decode_header, encode, jwk::JwkSet, Algorithm, DecodingKey, EncodingKey, Header,
    Validation,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;

pub enum WebAuth {
    /// Only for local testing.
    Open,
    Access(Access),
    Password(Password),
}

/// Checks Cloudflare Access passes for one audience.
pub struct Access {
    issuer: String,
    audience: String,
    keys: Mutex<Option<(Instant, JwkSet)>>,
    http: reqwest::Client,
}
impl Access {
    pub fn new(team_domain: &str, audience: String) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("cliente HTTP");
        Access {
            issuer: format!("https://{team_domain}"),
            audience,
            keys: Mutex::new(None),
            http,
        }
    }
    #[doc(hidden)]
    pub fn with_keys(team_domain: &str, audience: String, keys: JwkSet) -> Self {
        Access {
            keys: Mutex::new(Some((Instant::now(), keys))),
            ..Self::new(team_domain, audience)
        }
    }
    async fn key(&self, kid: &str) -> Option<DecodingKey> {
        let mut slot = self.keys.lock().await;
        let find = |s: &JwkSet| s.find(kid).and_then(|k| DecodingKey::from_jwk(k).ok());
        if let Some((at, set)) = &*slot {
            let age = at.elapsed();
            let hit = find(set);
            // Cloudflare rotates its keys: refresh them every hour, or sooner when an unknown one arrives.
            if (hit.is_some() && age < Duration::from_secs(3600)) || age < Duration::from_secs(30) {
                return hit;
            }
        }
        let url = format!("{}/cdn-cgi/access/certs", self.issuer);
        let set: JwkSet = self
            .http
            .get(url)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        let hit = find(&set);
        *slot = Some((Instant::now(), set));
        hit
    }
    /// The claims of a current pass for this audience.
    async fn claims(&self, h: &HeaderMap) -> Option<Value> {
        let token = h.get("cf-access-jwt-assertion")?.to_str().ok()?;
        let head = decode_header(token).ok()?;
        let key = self.key(&head.kid?).await?;
        let mut v = Validation::new(Algorithm::RS256);
        v.set_audience(&[&self.audience]);
        v.set_issuer(&[&self.issuer]);
        v.set_required_spec_claims(&["exp", "aud", "iss"]);
        decode::<Value>(token, &key, &v).ok().map(|t| t.claims)
    }
}

const COOKIE_NAME: &str = "session";
const DAYS: i64 = 90;
/// A single password. The pass is signed with the installation's secret and the password itself, so changing it expires them all.
pub struct Password {
    password: String,
    key: Vec<u8>,
    turn: Mutex<()>,
}
impl Password {
    pub const MIN: usize = 12;
    pub fn new(password: String, mut secret: Vec<u8>) -> Self {
        secret.extend_from_slice(password.as_bytes());
        Password {
            password,
            key: secret,
            turn: Mutex::new(()),
        }
    }
    fn valid(&self, h: &HeaderMap) -> bool {
        let cookies = h
            .get_all(COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'));
        let mut v = Validation::new(Algorithm::HS256);
        v.set_required_spec_claims(&["exp"]);
        // The key is never empty: it holds the password.
        let Ok(key) = DecodingKey::from_secret(&self.key) else {
            return false;
        };
        cookies
            .filter_map(|c| c.trim().strip_prefix(COOKIE_NAME)?.strip_prefix('='))
            .any(|t| decode::<Value>(t, &key, &v).is_ok())
    }
    /// Attempts go one at a time and each failure costs a second, so guessing is slow.
    pub async fn enter(&self, given: &str, h: &HeaderMap) -> Res<String> {
        let _turn = self.turn.try_lock().map_err(|_| {
            Error(
                StatusCode::TOO_MANY_REQUESTS,
                "Espera un momento y prueba otra vez.".into(),
            )
        })?;
        if !same(&self.password, given) {
            tokio::time::sleep(Duration::from_secs(1)).await;
            return Err(Error(
                StatusCode::UNAUTHORIZED,
                "Esa no es la contraseña.".into(),
            ));
        }
        let exp = jiff::Timestamp::now().as_second() + DAYS * 86_400;
        let pass = EncodingKey::from_secret(&self.key)
            .and_then(|key| encode(&Header::default(), &json!({ "exp": exp }), &key))
            .map_err(|_| {
                Error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "No se ha podido entrar. Inténtalo otra vez.".into(),
                )
            })?;
        Ok(cookie(&pass, DAYS * 86_400, h))
    }
}
/// `Secure` only behind HTTPS: on a home network without it, the browser would reject the pass.
pub fn cookie(pass: &str, seconds: i64, h: &HeaderMap) -> String {
    let https = h
        .get("x-forwarded-proto")
        .is_some_and(|v| v.as_bytes().starts_with(b"https"));
    format!(
        "{COOKIE_NAME}={pass}; Path=/api; Max-Age={seconds}; HttpOnly; SameSite=Strict{}",
        if https { "; Secure" } else { "" }
    )
}
impl WebAuth {
    pub async fn check(&self, h: &HeaderMap) -> Res<()> {
        match self {
            WebAuth::Open => Ok(()),
            WebAuth::Access(a) => match a.claims(h).await {
                Some(_) => Ok(()),
                None => Err(Error(
                    StatusCode::FORBIDDEN,
                    "Tu sesión ha caducado. Recarga la página.".into(),
                )),
            },
            // 401 and not 403: the web app shows the sign-in screen.
            WebAuth::Password(p) if p.valid(h) => Ok(()),
            WebAuth::Password(_) => Err(Error(
                StatusCode::UNAUTHORIZED,
                "Entra con tu contraseña.".into(),
            )),
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}
fn bearer(h: &HeaderMap) -> Option<&str> {
    h.get(AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}
fn holds(key: &Option<String>, given: Option<&str>) -> bool {
    matches!((key, given), (Some(k), Some(g)) if same(k, g))
}
fn refused() -> Error {
    Error(StatusCode::UNAUTHORIZED, "Clave no válida.".into())
}

/// The keys of the machines. A missing key keeps its door closed.
#[derive(Default)]
pub struct Keys {
    pub iphone: Option<String>,
    pub fino: Option<String>,
    pub dot: Option<String>,
    /// Cloudflare Access application of the MCP address, for Dot.
    pub dot_access: Option<Access>,
}
impl Keys {
    pub fn iphone(&self, h: &HeaderMap) -> Res<()> {
        if holds(&self.iphone, bearer(h)) {
            Ok(())
        } else {
            Err(refused())
        }
    }
    /// Which agent is calling `/mcp`.
    pub async fn agent(&self, h: &HeaderMap) -> Res<Agent> {
        let given = bearer(h);
        if holds(&self.fino, given) {
            return Ok(Agent::Fino);
        }
        if holds(&self.dot, given) {
            return Ok(Agent::Dot);
        }
        // Behind Cloudflare the bearer is an opaque OAuth token and the identity comes in the Access pass.
        // Our own key for another door never counts as that.
        if holds(&self.iphone, given) {
            return Err(refused());
        }
        if let Some(access) = &self.dot_access {
            let claims = access.claims(h).await;
            if claims.is_some_and(|c| c["email"].as_str().is_some_and(|e| !e.is_empty())) {
                return Ok(Agent::Dot);
            }
        }
        Err(refused())
    }
}
