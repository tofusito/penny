pub mod auth;
pub mod config;
pub mod domain;
pub mod mcp;
pub mod notice;
pub mod prices;
pub mod store;
mod time;
pub mod wealth;

use auth::{cookie, Keys, WebAuth};
use axum::{
    body::Bytes,
    extract::{
        rejection::QueryRejection, DefaultBodyLimit, FromRequest, FromRequestParts, Path, Query,
        Request, State,
    },
    http::{header, request::Parts, HeaderMap, HeaderName, HeaderValue, Method, StatusCode},
    middleware::{from_fn_with_state, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use jiff::{civil::Date, Timestamp};
use rusqlite::Connection;
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, MutexGuard};
use store::{Agent, Card, Error, Now, PaymentEdit, Plan, Res, Resolution, Search};
use tower_http::{
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
};
use wealth::{AccountEdit, AccountNew, GoalEdit, UnitsEdit};

/// Largest body the iPhone may send.
const INGEST_LIMIT: usize = 16 * 1024;

pub struct App {
    pub db: Mutex<Connection>,
    pub web: WebAuth,
    pub keys: Keys,
    pub fixed_today: Option<Date>,
}
impl App {
    pub fn now(&self) -> Now {
        Self::clock(self.fixed_today)
    }
    /// The Madrid clock, with a fixed day in development and tests.
    pub fn clock(fixed_today: Option<Date>) -> Now {
        let now = time::in_madrid(Timestamp::now());
        Now {
            today: fixed_today.unwrap_or(now.date()),
            time: now.time(),
        }
    }
    /// Every write runs in a transaction, so a panic leaves no partial data.
    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}
type S = State<Arc<App>>;

fn invalid() -> Error {
    Error::bad("Hay algún dato que no vale. Revísalo.")
}

/// A JSON body whose errors have the same shape as all others. Demanding the content type also stops
/// another website from writing with the person's session through a plain form.
struct Data<T>(T);
impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Data<T> {
    type Rejection = Error;
    async fn from_request(r: Request, s: &S) -> Res<Self> {
        let json = r
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("application/json"));
        if !json {
            return Err(invalid());
        }
        let body = Bytes::from_request(r, s).await.map_err(|_| invalid())?;
        serde_json::from_slice(&body)
            .map(Data)
            .map_err(|_| invalid())
    }
}
struct Id(i64);
impl<S: Send + Sync> FromRequestParts<S> for Id {
    type Rejection = Error;
    async fn from_request_parts(p: &mut Parts, s: &S) -> Res<Self> {
        Path::<i64>::from_request_parts(p, s)
            .await
            .map(|Path(id)| Id(id))
            .map_err(|_| Error::missing("Eso no existe."))
    }
}

async fn web_guard(State(a): S, r: Request, next: Next) -> Response {
    match a.web.check(r.headers()).await {
        Ok(()) => next.run(r).await,
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct Enter {
    password: String,
}
async fn enter(State(a): S, h: HeaderMap, Data(e): Data<Enter>) -> Res<Response> {
    let WebAuth::Password(p) = &a.web else {
        return Err(Error::missing("Aquí no se entra con contraseña."));
    };
    Ok((
        [(header::SET_COOKIE, p.enter(&e.password, &h).await?)],
        StatusCode::NO_CONTENT,
    )
        .into_response())
}
async fn leave(h: HeaderMap) -> Response {
    (
        [(header::SET_COOKIE, cookie("", 0, &h))],
        StatusCode::NO_CONTENT,
    )
        .into_response()
}

fn password(a: &App) -> bool {
    matches!(a.web, WebAuth::Password(_))
}
async fn month(State(a): S, Path(m): Path<String>) -> Res<Response> {
    Ok(Json(store::web_month(&a.db(), a.now().today, &m, password(&a))?).into_response())
}
#[derive(Deserialize)]
struct Span {
    months: Option<String>,
}
async fn history(State(a): S, Query(s): Query<Span>) -> Res<Response> {
    let months = s
        .months
        .map_or(Ok(12), |m| m.parse())
        .map_err(|_| invalid())?;
    Ok(Json(store::history(&a.db(), a.now().today, months)?).into_response())
}
async fn year(State(a): S, Path(y): Path<String>) -> Res<Response> {
    let year = y.parse().map_err(|_| invalid())?;
    Ok(Json(store::year(&a.db(), a.now().today, year)?).into_response())
}
async fn payments(State(a): S, Query(s): Query<Search>) -> Res<Response> {
    Ok(Json(store::payments(&a.db(), &s)?).into_response())
}
async fn create(State(a): S, Data(e): Data<PaymentEdit>) -> Res<Response> {
    let id = store::create(&mut a.db(), a.now(), &e)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}
async fn payment(State(a): S, Id(id): Id) -> Res<Response> {
    Ok(Json(store::payment(&a.db(), id)?).into_response())
}
async fn update(State(a): S, Id(id): Id, Data(e): Data<PaymentEdit>) -> Res<StatusCode> {
    store::update(&mut a.db(), id, &e)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct With {
    /// Ids separated by commas when restoring; anything when deleting.
    paybacks: Option<String>,
}
async fn remove(State(a): S, Id(id): Id, Query(with): Query<With>) -> Res<Response> {
    let gone = store::delete(&mut a.db(), id, with.paybacks.is_some())?;
    Ok(match with.paybacks {
        Some(_) => Json(json!({ "paybacks": gone })).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}
async fn restore(State(a): S, Id(id): Id, Query(with): Query<With>) -> Res<StatusCode> {
    let paybacks = with
        .paybacks
        .iter()
        .flat_map(|ids| ids.split(',').filter(|x| !x.is_empty()))
        .map(|x| x.parse().map_err(|_| invalid()))
        .collect::<Res<Vec<i64>>>()?;
    store::restore(&mut a.db(), id, &paybacks)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn mine(State(a): S, Id(id): Id) -> Res<StatusCode> {
    store::set_mine(&mut a.db(), id)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn review(State(a): S) -> Res<Response> {
    Ok(Json(store::review(&a.db())?).into_response())
}
async fn resolve(State(a): S, Id(id): Id, Data(v): Data<Value>) -> Res<StatusCode> {
    store::resolve(&mut a.db(), id, &Resolution::read(&v)?)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn plan(State(a): S, Path(m): Path<String>, Data(p): Data<Plan>) -> Res<StatusCode> {
    store::save_plan(&mut a.db(), &m, &p)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn payroll(State(a): S, Path(m): Path<String>) -> Res<Response> {
    Ok(Json(store::payroll(&a.db(), &m)?).into_response())
}
async fn save_payroll(
    State(a): S,
    Path(m): Path<String>,
    Data(p): Data<store::Payroll>,
) -> Res<StatusCode> {
    store::save_payroll(&mut a.db(), &m, &p)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn mark_payday(
    State(a): S,
    Path(m): Path<String>,
    Data(e): Data<store::PaydayEdit>,
) -> Res<StatusCode> {
    store::mark_payday(&mut a.db(), a.now(), &m, &e)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn undo_payday(State(a): S, Path(m): Path<String>) -> Res<StatusCode> {
    store::undo_payday(&a.db(), &m)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn new_transfer(State(a): S, Data(t): Data<store::TransferNew>) -> Res<Response> {
    let id = store::transfer(&mut a.db(), a.now(), &t)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}
async fn delete_transfer(State(a): S, Id(id): Id) -> Res<StatusCode> {
    store::set_transfer_deleted(&a.db(), id, true)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn restore_transfer(State(a): S, Id(id): Id) -> Res<StatusCode> {
    store::set_transfer_deleted(&a.db(), id, false)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn dismiss_due(State(a): S, Path(k): Path<String>) -> Res<StatusCode> {
    store::dismiss_due(&a.db(), &k, true)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn show_due(State(a): S, Path(k): Path<String>) -> Res<StatusCode> {
    store::dismiss_due(&a.db(), &k, false)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn house(State(a): S) -> Res<Response> {
    Ok(Json(store::house(&mut a.db(), a.now().today)?).into_response())
}
async fn save_bill(
    State(a): S,
    Path((month, item)): Path<(String, String)>,
    Data(b): Data<Balance>,
) -> Res<StatusCode> {
    store::save_bill(&mut a.db(), a.now().today, &month, &item, b.cents)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn delete_bill(State(a): S, Path((month, item)): Path<(String, String)>) -> Res<StatusCode> {
    store::delete_bill(&mut a.db(), a.now().today, &month, &item)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn new_pot(State(a): S, Data(p): Data<store::PotNew>) -> Res<Response> {
    let id = store::create_pot(&mut a.db(), a.now().today, &p)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}
async fn edit_pot(State(a): S, Id(id): Id, Data(e): Data<store::PotEdit>) -> Res<StatusCode> {
    store::edit_pot(&mut a.db(), a.now().today, id, &e)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn read_pot(State(a): S, Id(id): Id, Data(b): Data<Balance>) -> Res<StatusCode> {
    store::read_pot(&mut a.db(), a.now().today, id, b.cents)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn delete_pot(State(a): S, Id(id): Id) -> Res<StatusCode> {
    store::delete_pot(&mut a.db(), id)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn house_items(State(a): S, Data(list): Data<Vec<store::HouseItem>>) -> Res<StatusCode> {
    store::save_house_items(&mut a.db(), a.now().today, &list)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn house_fixed(State(a): S, Data(list): Data<Vec<store::HouseFixed>>) -> Res<StatusCode> {
    store::save_house_fixed(&mut a.db(), a.now().today, &list)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn settings(State(a): S) -> Res<Json<Value>> {
    let (cards, rules) = store::settings(&a.db())?;
    Ok(Json(
        json!({ "cards": cards, "rules": rules, "password": password(&a) }),
    ))
}
async fn cards(State(a): S, Data(list): Data<Vec<Card>>) -> Res<StatusCode> {
    store::save_cards(&mut a.db(), &list)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct NewRule {
    merchant: String,
    category: domain::Category,
}
async fn save_rule(State(a): S, Data(r): Data<NewRule>) -> Res<StatusCode> {
    store::save_rule(&mut a.db(), &r.merchant, r.category)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn delete_rule(State(a): S, Id(id): Id) -> Res<StatusCode> {
    store::delete_rule(&a.db(), id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Days {
    days: Option<String>,
}
async fn networth(State(a): S, Query(q): Query<Days>) -> Res<Response> {
    let days = q
        .days
        .map_or(Ok(90), |d| d.parse())
        .map_err(|_| invalid())?;
    Ok(Json(wealth::networth(&a.db(), a.now().today, days)?).into_response())
}
async fn new_account(State(a): S, Data(n): Data<AccountNew>) -> Res<Response> {
    let id = wealth::create(&mut a.db(), a.now(), &n)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}
async fn edit_account(State(a): S, Id(id): Id, Data(e): Data<AccountEdit>) -> Res<StatusCode> {
    wealth::edit(&mut a.db(), id, &e)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct MovementMonth {
    month: String,
}
async fn account_movements(
    State(a): S,
    Id(id): Id,
    query: Result<Query<MovementMonth>, QueryRejection>,
) -> Res<Response> {
    let Query(query) = query.map_err(|_| invalid())?;
    Ok(Json(store::movements(&a.db(), id, &query.month)?).into_response())
}
async fn direct_debits(State(a): S) -> Res<Response> {
    Ok(Json(store::direct_debits(&a.db())?).into_response())
}
async fn new_direct_debit(State(a): S, Data(e): Data<store::DebitEdit>) -> Res<StatusCode> {
    store::save_direct_debit(&mut a.db(), a.now(), None, &e)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn edit_direct_debit(
    State(a): S,
    Id(id): Id,
    Data(e): Data<store::DebitEdit>,
) -> Res<StatusCode> {
    store::save_direct_debit(&mut a.db(), a.now(), Some(id), &e)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Balance {
    cents: i64,
}
async fn read_balance(State(a): S, Id(id): Id, Data(b): Data<Balance>) -> Res<StatusCode> {
    wealth::read_now(&mut a.db(), a.now(), id, b.cents)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn undo_balance(State(a): S, Id(id): Id) -> Res<StatusCode> {
    wealth::undo_reading(&mut a.db(), id)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn set_units(State(a): S, Id(id): Id, Data(u): Data<UnitsEdit>) -> Res<StatusCode> {
    wealth::set_units(&mut a.db(), id, &u)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct Answer {
    accept: bool,
}
async fn answer_price(State(a): S, Id(id): Id, Data(v): Data<Answer>) -> Res<StatusCode> {
    wealth::answer_price(&mut a.db(), id, v.accept)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn close(State(a): S, Id(id): Id) -> Res<StatusCode> {
    wealth::set_closed(&mut a.db(), id, Some(a.now().today))?;
    Ok(StatusCode::NO_CONTENT)
}
async fn reopen(State(a): S, Id(id): Id) -> Res<StatusCode> {
    wealth::set_closed(&mut a.db(), id, None)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn new_goal(State(a): S, Data(g): Data<GoalEdit>) -> Res<Response> {
    let id = wealth::create_goal(&mut a.db(), &g)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}
async fn edit_goal(State(a): S, Id(id): Id, Data(g): Data<GoalEdit>) -> Res<StatusCode> {
    wealth::edit_goal(&a.db(), id, &g)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn delete_goal(State(a): S, Id(id): Id) -> Res<StatusCode> {
    wealth::delete_goal(&a.db(), id)?;
    Ok(StatusCode::NO_CONTENT)
}

/// After any change, today's balances are written down. A failure here never undoes what was saved.
async fn keep_history(State(a): S, r: Request, next: Next) -> Response {
    // The house is apart from net worth: writing there writes down nothing else.
    let change = r.method() != Method::GET && !r.uri().path().starts_with("/api/house/");
    let response = next.run(r).await;
    if change && response.status().is_success() {
        let today = a.now().today;
        if wealth::snapshot(&mut a.db(), today).is_err() {
            eprintln!("No se ha podido guardar el historial de hoy.");
        }
    }
    response
}

/// The key is checked before the body is read.
async fn ingest(State(a): S, r: Request) -> Res<Json<Value>> {
    a.keys.iphone(r.headers())?;
    let body = axum::body::to_bytes(r.into_body(), INGEST_LIMIT)
        .await
        .map_err(|_| {
            Error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "El aviso es demasiado grande.".into(),
            )
        })?;
    if body.is_empty() {
        return Err(Error::bad("El aviso está vacío."));
    }
    let done = store::receive(
        &mut a.db(),
        a.now(),
        Agent::Iphone,
        &store::from_iphone(&body),
    )?;
    // Whoever holds this key learns nothing about what is stored, only that another card is left out.
    Ok(Json(if done.outcome == store::Outcome::Ignored {
        json!({ "saved": false, "ignored": true })
    } else {
        json!({ "saved": true })
    }))
}
async fn mcp_post(State(a): S, r: Request) -> Res<Response> {
    let by = a.keys.agent(r.headers()).await?;
    let Data(m) = Data::<Value>::from_request(r, &()).await?;
    Ok(match mcp::handle(&mut a.db(), a.now(), by, &m) {
        Some(v) => Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    })
}
async fn health(State(a): S) -> Res<&'static str> {
    a.db().query_row("SELECT 1", [], |_| Ok(()))?;
    Ok("ok")
}

pub fn router(app: Arc<App>, web_dir: &str) -> Router {
    let web = Router::new()
        .route("/month/{month}", get(month))
        .route("/history", get(history))
        .route("/year/{year}", get(year))
        .route("/payments", get(payments).post(create))
        .route("/payments/{id}", get(payment).put(update).delete(remove))
        .route("/payments/{id}/restore", post(restore))
        .route("/payments/{id}/mine", post(mine))
        .route("/payments/{id}/resolve", post(resolve))
        .route("/review", get(review))
        .route("/plan/{month}", put(plan))
        .route("/payroll/{month}", get(payroll).put(save_payroll))
        .route(
            "/payroll/{month}/payday",
            put(mark_payday).delete(undo_payday),
        )
        .route("/transfers", post(new_transfer))
        .route("/transfers/{id}", delete(delete_transfer))
        .route("/transfers/{id}/restore", post(restore_transfer))
        .route("/due/{key}/dismissed", put(dismiss_due).delete(show_due))
        .route("/house", get(house))
        .route(
            "/house/bills/{month}/{item}",
            put(save_bill).delete(delete_bill),
        )
        .route("/house/pots", post(new_pot))
        .route("/house/pots/{id}", put(edit_pot).delete(delete_pot))
        .route("/house/pots/{id}/reading", post(read_pot))
        .route("/house/items", put(house_items))
        .route("/house/fixed", put(house_fixed))
        .route("/settings", get(settings))
        .route("/settings/cards", put(cards))
        .route("/rules", put(save_rule))
        .route("/rules/{id}", delete(delete_rule))
        .route("/networth", get(networth))
        .route("/accounts", post(new_account))
        .route("/accounts/{id}", put(edit_account))
        .route("/accounts/{id}/movements", get(account_movements))
        .route("/direct-debits", get(direct_debits).post(new_direct_debit))
        .route("/direct-debits/{id}", put(edit_direct_debit))
        .route(
            "/accounts/{id}/reading",
            post(read_balance).delete(undo_balance),
        )
        .route("/accounts/{id}/units", put(set_units))
        .route("/accounts/{id}/price", post(answer_price))
        .route("/accounts/{id}/close", post(close))
        .route("/accounts/{id}/reopen", post(reopen))
        .route("/goals", post(new_goal))
        .route("/goals/{id}", put(edit_goal).delete(delete_goal))
        .layer(from_fn_with_state(app.clone(), web_guard))
        // The only part of the web app that can be called without a pass.
        .route("/session", post(enter).delete(leave));
    let files = ServeDir::new(web_dir).fallback(ServeFile::new(format!("{web_dir}/index.html")));
    let h = |n: HeaderName, v: &'static str| {
        SetResponseHeaderLayer::if_not_present(n, HeaderValue::from_static(v))
    };
    Router::new()
        .route("/health", get(health))
        .nest("/api", web.fallback(|| async { Error::missing("Esa ruta no existe.") }))
        .route("/ingest", post(ingest))
        .route("/mcp", post(mcp_post))
        .fallback_service(files)
        .layer(from_fn_with_state(app.clone(), keep_history))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(h(header::CONTENT_SECURITY_POLICY, "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"))
        .layer(h(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(h(header::REFERRER_POLICY, "no-referrer"))
        .layer(h(header::CACHE_CONTROL, "no-cache"))
        .with_state(app)
}
