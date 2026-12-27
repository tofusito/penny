//! What the person probably has to write down by now: the payroll, or a credit card bill.
use super::*;
use crate::domain::*;
use jiff::civil::Date;
use rusqlite::Connection;

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Due {
    Payday {
        key: String,
        month: String,
    },
    Bill {
        key: String,
        month: String,
        last4: String,
        name: String,
    },
}

/// When there is no earlier payday to go by.
const PAYDAY_FROM: i8 = 20;

/// The day of `today`'s month that stands for `day`: short months use their last one.
fn in_month(day: i8, today: Date) -> i8 {
    day.min(today.days_in_month())
}

fn payday_due(c: &Connection, today: Date, month: &str) -> Res<bool> {
    let (marked, earlier): (bool, bool) = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM paydays WHERE month=?1), EXISTS(SELECT 1 FROM payrolls WHERE month<?1)",
        [month],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if marked || !earlier {
        return Ok(false);
    }
    let last: Option<String> = c.query_row(
        "SELECT (SELECT at FROM paydays WHERE month<? ORDER BY month DESC LIMIT 1)",
        [month],
        |r| r.get(0),
    )?;
    let from = last
        .as_deref()
        .and_then(|at| at.get(8..10)?.parse::<i8>().ok())
        // The day before it is expected.
        .map_or_else(
            || in_month(PAYDAY_FROM, today),
            |day| in_month(day, today) - 1,
        );
    Ok(today.day() >= from)
}

/// The cards whose bill of this month is expected and not written. A bill that names one of these cards is
/// its own; one that names none of them (paid from another card or account) could be any of theirs.
fn bills_due(c: &Connection, today: Date, month: &str) -> Res<Vec<(String, String)>> {
    let billed = billed(c)?;
    if billed.is_empty() {
        return Ok(Vec::new());
    }
    let payments = listed(c)?;
    let mut due = Vec::new();
    for card in cards(c)?
        .into_iter()
        .filter(|k| k.archived != Some(true) && billed.contains(&k.last4))
    {
        // Newest first.
        let mut bills = payments.iter().filter(|p| {
            p.kind == Kind::Purchase
                && p.category == Some(Category::Credito)
                && p.verdict().counts
                && p.card_last4
                    .as_ref()
                    .is_none_or(|k| *k == card.last4 || !billed.contains(k))
        });
        if bills.clone().any(|p| p.month() == month) {
            continue;
        }
        let expected = match bills.find(|p| p.month() < month) {
            Some(last) => today.day() >= in_month(last.date().day(), today),
            None => payments.iter().any(|p| {
                p.month() < month && p.on_bill && p.card_last4.as_ref() == Some(&card.last4)
            }),
        };
        if expected {
            due.push((card.last4, card.name));
        }
    }
    Ok(due)
}

/// Only the current month asks for anything.
pub(super) fn due(c: &Connection, today: Date, month: &str) -> Res<Vec<Due>> {
    if today.strftime("%Y-%m").to_string() != month {
        return Ok(Vec::new());
    }
    let mut all = Vec::new();
    if payday_due(c, today, month)? {
        all.push(Due::Payday {
            key: format!("payday-{month}"),
            month: month.into(),
        });
    }
    for (last4, name) in bills_due(c, today, month)? {
        all.push(Due::Bill {
            key: format!("bill-{last4}-{month}"),
            month: month.into(),
            last4,
            name,
        });
    }
    let mut q = c.prepare("SELECT EXISTS(SELECT 1 FROM dismissed_due WHERE key=?)")?;
    let mut shown = Vec::new();
    for d in all {
        let (Due::Payday { key, .. } | Due::Bill { key, .. }) = &d;
        if !q.query_row([key], |r| r.get::<_, bool>(0))? {
            shown.push(d);
        }
    }
    Ok(shown)
}

pub fn dismiss_due(c: &Connection, key: &str, dismissed: bool) -> Res<()> {
    let month = key
        .strip_prefix("payday-")
        .or_else(|| {
            let (card, month) = key.strip_prefix("bill-")?.split_once('-')?;
            four_digits(card).then_some(month)
        })
        .ok_or_else(|| Error::bad("Ese aviso no existe."))?;
    month_start(month)?;
    let sql = if dismissed {
        "INSERT OR IGNORE INTO dismissed_due VALUES(?)"
    } else {
        "DELETE FROM dismissed_due WHERE key=?"
    };
    c.execute(sql, [key])?;
    Ok(())
}
