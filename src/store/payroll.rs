//! The payroll calculator: what came in and what is set aside. Only the sums the person writes down;
//! no payment, balance, plan or assistant reads it.
use super::*;
use crate::domain::MAX_CENTS;
use rusqlite::{Connection, OptionalExtension};

#[derive(Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub cents: Option<i64>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Payroll {
    pub received_cents: Option<i64>,
    pub parts: Vec<Part>,
}

pub fn payroll(c: &Connection) -> Res<Payroll> {
    let body: Option<String> = c
        .query_row("SELECT body FROM payroll", [], |r| r.get(0))
        .optional()?;
    body.map_or(Ok(Payroll::default()), |b| {
        serde_json::from_str(&b).map_err(|_| Error::internal())
    })
}

/// Half-written parts are fine: it is saved while the person types.
pub fn save_payroll(c: &Connection, p: &Payroll) -> Res<()> {
    let fits = |n: Option<i64>| n.is_none_or(|n| (0..=MAX_CENTS).contains(&n));
    if !fits(p.received_cents)
        || p.parts.len() > 30
        || !p
            .parts
            .iter()
            .all(|x| fits(x.cents) && x.name.chars().count() <= 60)
    {
        return Err(Error::bad(
            "Revisa la calculadora: hay un importe o un nombre que no vale.",
        ));
    }
    let body = serde_json::to_string(p).map_err(|_| Error::internal())?;
    c.execute(
        "INSERT INTO payroll VALUES(1,?) ON CONFLICT(id) DO UPDATE SET body=excluded.body",
        [body],
    )?;
    Ok(())
}
