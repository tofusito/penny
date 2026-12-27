//! Persistence and everything that changes it. Every source of payments goes through `receive`.
mod cards;
mod debits;
mod due;
mod house;
mod months;
mod open;
mod payroll;
mod person;
mod receive;
mod rows;
mod settings;
mod transfers;
mod views;

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
pub use cards::*;
pub use debits::*;
pub use due::*;
pub use house::*;
use jiff::civil::{Date, Time};
pub use months::*;
pub use open::*;
pub use payroll::*;
pub use person::*;
pub use receive::*;
pub(crate) use rows::*;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
pub use settings::*;
pub use transfers::*;
pub use views::*;

#[derive(Debug)]
pub struct Error(pub StatusCode, pub String);

pub type Res<T> = Result<T, Error>;

impl Error {
    pub fn bad(m: impl Into<String>) -> Self {
        Error(StatusCode::BAD_REQUEST, m.into())
    }
    pub fn conflict(m: impl Into<String>) -> Self {
        Error(StatusCode::CONFLICT, m.into())
    }
    pub fn missing(m: impl Into<String>) -> Self {
        Error(StatusCode::NOT_FOUND, m.into())
    }
    fn internal() -> Self {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "No se ha podido guardar o leer. Inténtalo otra vez.".into(),
        )
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        // Only the code: the message could carry stored values.
        eprintln!("sqlite: {:?}", e.sqlite_error_code());
        Error::internal()
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

pub(crate) fn write(c: &mut Connection) -> Res<Transaction<'_>> {
    Ok(c.transaction_with_behavior(TransactionBehavior::Immediate)?)
}

/// Today and the time of day in Madrid.
#[derive(Clone, Copy)]
pub struct Now {
    pub today: Date,
    pub time: Time,
}

impl Now {
    pub(crate) fn stamp(self) -> String {
        self.today
            .to_datetime(self.time)
            .strftime("%Y-%m-%dT%H:%M:%S")
            .to_string()
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Person,
    Iphone,
    Dot,
    Fino,
}

impl Agent {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Agent::Person => "person",
            Agent::Iphone => "iphone",
            Agent::Dot => "dot",
            Agent::Fino => "fino",
        }
    }
}
