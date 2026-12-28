//! The payroll calculator, one a month, and the day it arrives. It moves no balance until the person says so,
//! and even then nothing is added up and stored: `payday_shares` is read each time a balance is.
use super::*;
use crate::domain::{When, MAX_CENTS};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashSet;

#[derive(Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    pub cents: Option<i64>,
    /// The money account where it goes. None: it leaves.
    #[serde(default)]
    pub account_id: Option<i64>,
    /// The last month that has it. Later months do not propose it.
    #[serde(default)]
    pub until: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Payroll {
    pub received_cents: Option<i64>,
    pub parts: Vec<Part>,
}

impl Payroll {
    /// What is left for the person. None until they write what came in.
    fn left(&self) -> Option<i64> {
        let aside: i64 = self.parts.iter().filter_map(|p| p.cents).sum();
        self.received_cents.map(|r| r - aside)
    }
}

#[derive(Serialize)]
pub struct Saved {
    month: String,
    received_cents: Option<i64>,
    left_cents: Option<i64>,
    paid: bool,
}

#[derive(Serialize)]
pub struct Payday {
    at: String,
    account_id: i64,
}

#[derive(Serialize)]
pub struct PayrollMonth {
    #[serde(flatten)]
    payroll: Payroll,
    /// False: nothing is saved for this month, and what comes is only a proposal.
    saved: bool,
    /// The month a proposal takes its parts from.
    from: Option<String>,
    payday: Option<Payday>,
    /// The account to offer when the pay arrives.
    suggested_account_id: Option<i64>,
    /// Every saved month, newest first.
    months: Vec<Saved>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaydayEdit {
    pub account_id: i64,
    /// A past day, or None for right now.
    pub on: Option<String>,
}

fn read_body(body: &str) -> Res<Payroll> {
    serde_json::from_str(body).map_err(|_| Error::internal())
}

fn saved_payroll(c: &Connection, month: &str) -> Res<Option<Payroll>> {
    let body: Option<String> = c
        .query_row("SELECT body FROM payrolls WHERE month=?", [month], |r| {
            r.get(0)
        })
        .optional()?;
    body.as_deref().map(read_body).transpose()
}

pub(super) fn saved_payroll_left(c: &Connection, month: &str) -> Res<Option<i64>> {
    Ok(saved_payroll(c, month)?.and_then(|p| p.left()))
}

/// The account of the latest payday while it is open, else the first open day to day one.
fn suggested_account(c: &Connection) -> Res<Option<i64>> {
    Ok(c.query_row(
        "SELECT id FROM accounts WHERE closed IS NULL AND quote IS NULL
         AND (grp='daily' OR id=(SELECT account_id FROM paydays ORDER BY month DESC LIMIT 1))
         ORDER BY id=(SELECT account_id FROM paydays ORDER BY month DESC LIMIT 1) DESC, id LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()?)
}

/// A month without its own starts with the parts of the last one saved before it. What came in is never guessed.
pub fn payroll(c: &Connection, month: &str) -> Res<PayrollMonth> {
    month_start(month)?;
    let paid: HashSet<String> = c
        .prepare("SELECT month FROM paydays")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut q = c.prepare("SELECT month, body FROM payrolls ORDER BY month DESC")?;
    let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let (mut months, mut near) = (vec![], None);
    for row in rows {
        let (m, body) = row?;
        let p = read_body(&body)?;
        months.push(Saved {
            received_cents: p.received_cents,
            left_cents: p.left(),
            paid: paid.contains(&m),
            month: m.clone(),
        });
        if near.is_none() && m.as_str() <= month {
            near = Some((m, p));
        }
    }
    let (payroll, saved, from) = match near {
        Some((m, p)) if m == month => (p, true, None),
        Some((m, mut p)) => {
            p.received_cents = None;
            p.parts
                .retain(|x| x.until.as_deref().is_none_or(|u| u >= month));
            (p, false, Some(m))
        }
        None => (Payroll::default(), false, None),
    };
    let payday = c
        .query_row(
            "SELECT at,account_id FROM paydays WHERE month=?",
            [month],
            |r| {
                Ok(Payday {
                    at: r.get(0)?,
                    account_id: r.get(1)?,
                })
            },
        )
        .optional()?;
    Ok(PayrollMonth {
        payroll,
        saved,
        from,
        payday,
        suggested_account_id: suggested_account(c)?,
        months,
    })
}

/// Half-written parts are fine: it is saved while the person types.
pub fn save_payroll(c: &mut Connection, month: &str, p: &Payroll) -> Res<()> {
    month_start(month)?;
    let fits = |n: Option<i64>| n.is_none_or(|n| (0..=MAX_CENTS).contains(&n));
    if !fits(p.received_cents)
        || p.parts.len() > 30
        || !p.parts.iter().all(|x| {
            fits(x.cents)
                && x.name.chars().count() <= 60
                && x.until.as_deref().is_none_or(|u| month_start(u).is_ok())
        })
    {
        return Err(Error::bad(
            "Revisa la calculadora: hay un importe o un nombre que no vale.",
        ));
    }
    let tx = write(c)?;
    // An account that was already there, in this month or the one it was proposed from, may have been
    // closed since: keeping it is not choosing it.
    let before: Option<String> = tx
        .query_row(
            "SELECT body FROM payrolls WHERE month<=? ORDER BY month DESC LIMIT 1",
            [month],
            |r| r.get(0),
        )
        .optional()?;
    let kept: HashSet<i64> = before
        .as_deref()
        .map(read_body)
        .transpose()?
        .unwrap_or_default()
        .parts
        .iter()
        .filter_map(|x| x.account_id)
        .collect();
    for id in p.parts.iter().filter_map(|x| x.account_id) {
        if !kept.contains(&id) {
            open_money_account(&tx, id)?;
        }
    }
    let body = serde_json::to_string(p).map_err(|_| Error::internal())?;
    tx.execute(
        "INSERT INTO payrolls VALUES(?,?) ON CONFLICT(month) DO UPDATE SET body=excluded.body",
        [month, &body],
    )?;
    tx.commit()?;
    Ok(())
}

/// The day the person says money moved: `on`, which is never in the future, or right now.
pub(crate) fn moved_at(now: Now, on: Option<&str>) -> Res<When> {
    let Some(on) = on else {
        return When::parse(&now.stamp()).ok_or_else(|| Error::bad("La fecha no es válida."));
    };
    let day = crate::time::parse_date(on)
        .filter(|d| crate::time::day_text(*d) == on && d.year() >= 2000)
        .ok_or_else(|| Error::bad("La fecha se escribe como 2026-12-22."))?;
    if day > now.today {
        return Err(Error::bad("La fecha no puede ser futura."));
    }
    Ok(When::day(day))
}

pub(crate) fn open_money_account(c: &Connection, id: i64) -> Res<()> {
    let open: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=? AND quote IS NULL AND closed IS NULL)",
        [id],
        |r| r.get(0),
    )?;
    if open {
        Ok(())
    } else {
        Err(Error::bad("Elige una cuenta de dinero abierta."))
    }
}

/// Marking again keeps the first time unless a day is given, so a retry never moves it past a reading.
pub fn mark_payday(c: &mut Connection, now: Now, month: &str, e: &PaydayEdit) -> Res<()> {
    month_start(month)?;
    let when = moved_at(now, e.on.as_deref())?;
    let tx = write(c)?;
    let left = saved_payroll(&tx, month)?.and_then(|p| p.left());
    if left.is_none_or(|left| left < 0) {
        return Err(Error::conflict(
            "Guarda antes la nómina de ese mes: lo que ha llegado, y que dé para lo que apartas.",
        ));
    }
    let marked: Option<i64> = tx
        .query_row(
            "SELECT account_id FROM paydays WHERE month=?",
            [month],
            |r| r.get(0),
        )
        .optional()?;
    // The same account again is a retry, even if it has been closed in between.
    if marked != Some(e.account_id) {
        open_money_account(&tx, e.account_id)?;
    }
    let keep_time = marked.is_some() && e.on.is_none();
    tx.execute(
        "INSERT INTO paydays VALUES(?1,?2,?3,?4) ON CONFLICT(month) DO UPDATE SET account_id=?2,
         at=CASE WHEN ?5 THEN at ELSE ?3 END, at_utc=CASE WHEN ?5 THEN at_utc ELSE ?4 END",
        params![month, e.account_id, when.local, when.utc, keep_time],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn undo_payday(c: &Connection, month: &str) -> Res<()> {
    month_start(month)?;
    c.execute("DELETE FROM paydays WHERE month=?", [month])?;
    Ok(())
}

/// Money that goes into an account at a moment.
pub(crate) struct Share {
    pub cents: i64,
    pub at: String,
    pub at_utc: Option<i64>,
}

/// What the marked paydays put into an account, from each payroll as it is now.
pub(crate) fn payday_shares(c: &Connection, account: i64) -> Res<Vec<Share>> {
    let mut q = c.prepare_cached(
        "SELECT body,account_id,at,at_utc FROM paydays JOIN payrolls USING(month)",
    )?;
    let rows = q.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get(3)?,
        ))
    })?;
    let mut shares = Vec::new();
    for row in rows {
        let (body, rest_to, at, at_utc) = row?;
        let p = read_body(&body)?;
        let mut cents: i64 = p
            .parts
            .iter()
            .filter(|x| x.account_id == Some(account))
            .filter_map(|x| x.cents)
            .sum();
        if rest_to == account {
            cents += p.left().map_or(0, |left| left.max(0));
        }
        if cents > 0 {
            shares.push(Share { cents, at, at_utc });
        }
    }
    Ok(shares)
}
