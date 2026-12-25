//! The payroll calculator, one a month: what came in and what is set aside. Only the sums the person
//! writes down; no payment, balance, plan or assistant reads it.
use super::*;
use crate::domain::MAX_CENTS;
use rusqlite::Connection;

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
}

#[derive(Serialize)]
pub struct PayrollMonth {
    #[serde(flatten)]
    payroll: Payroll,
    /// False: nothing is saved for this month, and what comes is only a proposal.
    saved: bool,
    /// The month a proposal takes its parts from.
    from: Option<String>,
    /// Every saved month, newest first.
    months: Vec<Saved>,
}

/// A month without its own starts with the parts of the last one saved before it. What came in is never guessed.
pub fn payroll(c: &Connection, month: &str) -> Res<PayrollMonth> {
    month_start(month)?;
    let mut q = c.prepare("SELECT month, body FROM payrolls ORDER BY month DESC")?;
    let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let (mut months, mut near) = (vec![], None);
    for row in rows {
        let (m, body) = row?;
        let p: Payroll = serde_json::from_str(&body).map_err(|_| Error::internal())?;
        months.push(Saved {
            received_cents: p.received_cents,
            left_cents: p.left(),
            month: m.clone(),
        });
        if near.is_none() && m.as_str() <= month {
            near = Some((m, p));
        }
    }
    let (payroll, saved, from) = match near {
        Some((m, p)) if m == month => (p, true, None),
        Some((m, p)) => (
            Payroll {
                received_cents: None,
                ..p
            },
            false,
            Some(m),
        ),
        None => (Payroll::default(), false, None),
    };
    Ok(PayrollMonth {
        payroll,
        saved,
        from,
        months,
    })
}

/// Half-written parts are fine: it is saved while the person types.
pub fn save_payroll(c: &Connection, month: &str, p: &Payroll) -> Res<()> {
    month_start(month)?;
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
        "INSERT INTO payrolls VALUES(?,?) ON CONFLICT(month) DO UPDATE SET body=excluded.body",
        [month, &body],
    )?;
    Ok(())
}
