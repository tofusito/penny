//! Direct debit instructions and one recorded charge per automatic due month.
use super::*;
use crate::domain::{normalize, Category, Kind, Source, When, MAX_CENTS};
use jiff::ToSpan;
use rusqlite::params;

const POSTING_DAYS: i64 = 3;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DebitEdit {
    account_id: i64,
    merchant: String,
    category: Category,
    day: i8,
    cents: Option<i64>,
    automatic: bool,
    active: bool,
}

#[derive(Serialize)]
pub struct DirectDebit {
    id: i64,
    #[serde(flatten)]
    edit: DebitEdit,
}

struct Schedule {
    debit: DirectDebit,
    active_from: Date,
    next_due: Option<Date>,
}

fn read_day(r: &rusqlite::Row, col: usize) -> rusqlite::Result<Option<Date>> {
    r.get::<_, Option<String>>(col)?
        .map(|s| crate::time::parse_date(&s).ok_or(rusqlite::Error::InvalidQuery))
        .transpose()
}

fn schedules(c: &Connection) -> Res<Vec<Schedule>> {
    let mut q = c.prepare(
        "SELECT id,account_id,merchant,category,day,cents,automatic,active,active_from,next_due
         FROM direct_debits ORDER BY id",
    )?;
    let all = q
        .query_map([], |r| {
            let category =
                Category::parse(&r.get::<_, String>(3)?).ok_or(rusqlite::Error::InvalidQuery)?;
            Ok(Schedule {
                debit: DirectDebit {
                    id: r.get(0)?,
                    edit: DebitEdit {
                        account_id: r.get(1)?,
                        merchant: r.get(2)?,
                        category,
                        day: r.get(4)?,
                        cents: r.get(5)?,
                        automatic: r.get(6)?,
                        active: r.get(7)?,
                    },
                },
                active_from: read_day(r, 8)?.ok_or(rusqlite::Error::InvalidQuery)?,
                next_due: read_day(r, 9)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(all)
}

pub fn direct_debits(c: &Connection) -> Res<Vec<DirectDebit>> {
    Ok(schedules(c)?.into_iter().map(|s| s.debit).collect())
}

/// Day 29–31 becomes the last day in shorter months.
fn due_in(date: Date, day: i8) -> Option<Date> {
    date.with().day(day.min(date.days_in_month())).build().ok()
}

fn next_month(day: Date) -> Option<Date> {
    day.first_of_month().checked_add(1.month()).ok()
}

fn first_due(day: i8, today: Date) -> Option<Date> {
    let due = due_in(today, day)?;
    if due >= today {
        Some(due)
    } else {
        due_in(next_month(today)?, day)
    }
}

pub fn save_direct_debit(c: &mut Connection, now: Now, id: Option<i64>, e: &DebitEdit) -> Res<()> {
    let merchant = e.merchant.trim();
    let key = normalize(merchant);
    if key.is_empty()
        || merchant.chars().count() > super::receive::MAX_MERCHANT
        || !(1..=31).contains(&e.day)
        || e.cents.is_some_and(|n| !(1..=MAX_CENTS).contains(&n))
        || (e.automatic && e.cents.is_none())
    {
        return Err(Error::bad(
            "Revisa el comercio, el día y el importe fijo del recibo.",
        ));
    }
    let tx = write(c)?;
    let all = schedules(&tx)?;
    let same = |other: &DebitEdit| {
        other.account_id == e.account_id && normalize(&other.merchant) == key && other.day == e.day
    };
    let old = all.iter().find(|s| Some(s.debit.id) == id);
    if id.is_some() && old.is_none() {
        return Err(Error::missing("Ese recibo no existe."));
    }
    if e.active || old.is_none_or(|s| s.debit.edit.account_id != e.account_id) {
        open_money_account(&tx, e.account_id)?;
    }
    if let Some(other) = all
        .iter()
        .find(|s| Some(s.debit.id) != id && same(&s.debit.edit) && s.debit.edit.active && e.active)
    {
        let other = &other.debit.edit;
        if id.is_none()
            && other.category == e.category
            && other.cents == e.cents
            && other.automatic == e.automatic
            && other.merchant == merchant
        {
            return Ok(());
        }
        return Err(Error::conflict(
            "Ya hay un recibo de ese comercio en esa cuenta y día.",
        ));
    }
    // Record already due months under the old terms before editing or disabling.
    materialize(&tx, now)?;
    let preserve = old.filter(|s| {
        same(&s.debit.edit)
            && s.debit.edit.active == e.active
            && s.debit.edit.automatic == e.automatic
            && s.debit.edit.cents == e.cents
    });
    let from = preserve.map_or(now.today, |s| s.active_from);
    let next = if e.active && e.automatic {
        match preserve {
            Some(s) => tx.query_row(
                "SELECT next_due FROM direct_debits WHERE id=?",
                [s.debit.id],
                |r| read_day(r, 0),
            )?,
            None => first_due(e.day, now.today),
        }
    } else {
        None
    };
    tx.execute(
        "INSERT INTO direct_debits VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET
         account_id=excluded.account_id,merchant=excluded.merchant,category=excluded.category,day=excluded.day,
         cents=excluded.cents,automatic=excluded.automatic,active=excluded.active,
         active_from=excluded.active_from,next_due=excluded.next_due",
        params![id,e.account_id,merchant,e.category.as_str(),e.day,e.cents,e.automatic,e.active,
            from.to_string(),next.map(|d| d.to_string())],
    )?;
    materialize(&tx, now)?;
    tx.commit()?;
    Ok(())
}

pub fn due_debits(c: &mut Connection, now: Now) -> Res<()> {
    let tx = write(c)?;
    materialize(&tx, now)?;
    tx.commit()?;
    Ok(())
}

fn materialize(c: &Connection, now: Now) -> Res<()> {
    for s in schedules(c)? {
        let e = &s.debit.edit;
        let open: bool = c.query_row(
            "SELECT closed IS NULL FROM accounts WHERE id=?",
            [e.account_id],
            |r| r.get(0),
        )?;
        let mut next = s.next_due;
        while let Some(due) = next.filter(|d| *d <= now.today) {
            let month = due.first_of_month().to_string();
            let known: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM direct_debit_months WHERE debit_id=? AND month=?)",
                params![s.debit.id, month],
                |r| r.get(0),
            )?;
            if let Some(cents) = e.cents.filter(|_| !known && open) {
                let mut p = Row::blank(Kind::Purchase, &When::day(due));
                p.account_id = Some(e.account_id);
                p.amount_cents = e.cents;
                p.eur_cents = e.cents;
                p.merchant.clone_from(&e.merchant);
                p.category = Some(e.category);
                p.card_answered = true;
                let id = record_due(c, now, &mut p, s.active_from)?;
                c.execute(
                    "INSERT INTO direct_debit_months VALUES(?,?,?,?,?,?,?)",
                    params![
                        s.debit.id,
                        month,
                        id,
                        normalize(&e.merchant),
                        e.account_id,
                        due.to_string(),
                        cents
                    ],
                )?;
            }
            next = next_month(due).and_then(|d| due_in(d, e.day));
        }
        if next != s.next_due {
            c.execute(
                "UPDATE direct_debits SET next_due=? WHERE id=?",
                params![next.map(|d| d.to_string()), s.debit.id],
            )?;
        }
    }
    Ok(())
}

fn record_due(c: &Connection, now: Now, p: &mut Row, from: Date) -> Res<i64> {
    let month = p.month();
    let before = p.date().saturating_sub(POSTING_DAYS.days()).max(from);
    let after = p.date().saturating_add(POSTING_DAYS.days());
    let rows = select(
        c,
        &format!(
        "WHERE kind='purchase' AND merged_into IS NULL AND (category IS NULL OR category<>'credito' OR ?4='credito')
         AND occurred_at>=?1 AND (substr(occurred_at,1,7)=?2 OR substr(occurred_at,1,10) BETWEEN ?5 AND ?6)
         AND (COALESCE(account_id,{CARD_ACCOUNT})=?3 OR (card_last4 IS NULL AND COALESCE(account_id,{CARD_ACCOUNT}) IS NULL))
         AND id NOT IN (SELECT payment_id FROM direct_debit_months)
         ORDER BY deleted,id"),
        params![from.to_string(), month, p.account_id,p.category.map(Category::as_str),before.to_string(),after.to_string()],
    )?;
    let merchant = normalize(&p.merchant);
    for o in rows
        .into_iter()
        .filter(|o| !o.hidden() && !o.on_bill && normalize(&o.merchant) == merchant)
    {
        if o.confirmed_cash() {
            continue;
        }
        if o.card_last4.is_some()
            && (o.eur_cents != p.eur_cents || o.date() < before || o.date() > after)
        {
            continue;
        }
        // An actual or discarded cardless notice takes precedence over an estimate.
        // An ambiguous account or actual card purchase needs the person's decision.
        if o.card_last4.is_none() && !o.needs_account {
            return Ok(o.id);
        }
        p.duplicate_of = Some(o.id);
        break;
    }
    let id = insert(c, p)?;
    add_receipt(
        c,
        id,
        Source::Manual,
        None,
        "",
        Agent::Person,
        now,
        "",
        None,
    )?;
    Ok(id)
}

pub(super) fn account_named(c: &Connection, name: &str) -> Res<Option<i64>> {
    let key = normalize(name);
    if key.is_empty() {
        return Ok(None);
    }
    let mut q = c.prepare("SELECT id,name FROM accounts WHERE quote IS NULL AND closed IS NULL")?;
    let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut found = None;
    for row in rows {
        let (id, name) = row?;
        if normalize(&name) == key && found.replace(id).is_some() {
            return Ok(None);
        }
    }
    Ok(found)
}

pub(super) enum DebitHint {
    None,
    Clear(i64, Category),
    Unclear,
}

/// An exact merchant can identify a direct debit. A name from the source can distinguish two.
pub(super) fn debit_hint(c: &Connection, p: &Row, account: Option<i64>) -> Res<DebitHint> {
    let key = normalize(&p.merchant);
    if key.is_empty() {
        return Ok(DebitHint::None);
    }
    let mut hints = Vec::new();
    for s in schedules(c)? {
        let e = s.debit.edit;
        if !e.active || p.date() < s.active_from || normalize(&e.merchant) != key {
            continue;
        }
        let open: bool = c.query_row(
            "SELECT closed IS NULL FROM accounts WHERE id=?",
            [e.account_id],
            |r| r.get(0),
        )?;
        if open && !hints.contains(&(e.account_id, e.category)) {
            hints.push((e.account_id, e.category));
        }
    }
    if hints.is_empty() {
        return Ok(DebitHint::None);
    }
    hints.retain(|(id, _)| account.is_none_or(|named| *id == named));
    Ok(match hints.as_slice() {
        [(id, category)] => DebitHint::Clear(*id, *category),
        _ => DebitHint::Unclear,
    })
}

/// Recognize notices of a materialized month even when the bank posts on a different day.
pub(super) fn due_notice(c: &Connection, p: &Row) -> Res<Option<(Row, bool)>> {
    if p.kind != Kind::Purchase {
        return Ok(None);
    }
    let key = normalize(&p.merchant);
    if key.is_empty() {
        return Ok(None);
    }
    let mut q = c.prepare(
        "SELECT payment_id,account_id,cents,month=?1 FROM direct_debit_months
         WHERE merchant_key=?2 AND (month=?1 OR due_on BETWEEN ?3 AND ?4)
         ORDER BY debit_id",
    )?;
    let at = p.date();
    let ids = q.query_map(
        params![
            p.month(),
            key,
            at.saturating_sub(POSTING_DAYS.days()).to_string(),
            at.saturating_add(POSTING_DAYS.days()).to_string()
        ],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, bool>(3)?,
            ))
        },
    )?;
    let mut found = Vec::new();
    for row in ids {
        let (id, account, cents, same_month) = row?;
        let Some(o) = get(c, follow(c, id)?)? else {
            continue;
        };
        let matching_account = p
            .account_id
            .or(p.card_account_id)
            .is_none_or(|id| id == account);
        let matching_amount =
            p.currency == "EUR" && (p.eur_cents == Some(cents) || p.eur_cents == o.eur_cents);
        if p.card_last4.is_some() && (!matching_account || !matching_amount) {
            continue;
        }
        found.push((o, matching_account, matching_amount, same_month));
    }
    if found.iter().any(|(_, account, _, _)| *account) {
        found.retain(|(_, account, _, _)| *account);
    }
    if found.iter().any(|(_, _, amount, _)| *amount) {
        found.retain(|(_, _, amount, _)| *amount);
    }
    if found.iter().any(|(_, _, _, same_month)| *same_month) {
        found.retain(|(_, _, _, same_month)| *same_month);
    }
    let unique = found.len() == 1;
    Ok(found.into_iter().next().map(|(row, account, amount, _)| {
        let clear = unique
            && !p.needs_account
            && account
            && amount
            && p.card_last4.is_none()
            && row.kind == Kind::Purchase;
        (row, clear)
    }))
}
