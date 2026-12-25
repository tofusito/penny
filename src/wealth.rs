//! Accounts, investments and net worth. Nothing here is spending: a balance or a market move never counts.
use crate::{
    domain::*,
    store::{self, Agent, Error, Now, Res},
    time,
};
use jiff::{civil::Date, ToSpan};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const MAX_ACCOUNTS: i64 = 100;
const STALE_DAYS: i64 = 5;

struct Row {
    id: i64,
    name: String,
    group: Group,
    closed: Option<String>,
    quote: Option<String>,
    units: Option<i64>,
    units_estimated: bool,
    start_cents: i64,
    added_cents: i64,
    price: Option<i64>,
    price_date: Option<String>,
    new_price: Option<i64>,
}
const COLUMNS: &str = "id,name,grp,closed,quote,units,units_estimated,start_cents,added_cents,price,price_date,new_price";

fn rows(c: &Connection, filter: &str, p: impl rusqlite::Params) -> Res<Vec<Row>> {
    let mut q = c.prepare(&format!("SELECT {COLUMNS} FROM accounts {filter}"))?;
    let all = q
        .query_map(p, |r| {
            Ok(Row {
                id: r.get(0)?,
                name: r.get(1)?,
                group: Group::parse(&r.get::<_, String>(2)?)
                    .ok_or(rusqlite::Error::InvalidQuery)?,
                closed: r.get(3)?,
                quote: r.get(4)?,
                units: r.get(5)?,
                units_estimated: r.get(6)?,
                start_cents: r.get(7)?,
                added_cents: r.get(8)?,
                price: r.get(9)?,
                price_date: r.get(10)?,
                new_price: r.get(11)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(all)
}
fn account(c: &Connection, id: i64) -> Res<Row> {
    rows(c, "WHERE id=?", [id])?
        .pop()
        .ok_or_else(|| Error::missing("Esa cuenta no existe."))
}
fn money_account(c: &Connection, id: i64) -> Res<Row> {
    Some(account(c, id)?)
        .filter(|a| a.quote.is_none())
        .ok_or_else(|| Error::bad("Esa cuenta es de inversión: no tiene saldo que apuntar."))
}
fn investment_account(c: &Connection, id: i64) -> Res<Row> {
    Some(account(c, id)?)
        .filter(|a| a.quote.is_some())
        .ok_or_else(|| Error::bad("Esa cuenta no es de inversión."))
}

// ---------- readings and balances ----------

struct Reading {
    id: i64,
    cents: i64,
    at: String,
    at_utc: i64,
    by: String,
}
fn latest(c: &Connection, account: i64) -> Res<Option<Reading>> {
    Ok(c.query_row(
        "SELECT id,cents,at,at_utc,agent FROM readings WHERE account_id=? ORDER BY at_utc DESC, id DESC LIMIT 1",
        [account],
        |r| {
            Ok(Reading {
                id: r.get(0)?,
                cents: r.get(1)?,
                at: r.get(2)?,
                at_utc: r.get(3)?,
                by: r.get(4)?,
            })
        },
    )
    .optional()?)
}

/// Whether something happened after the reading. With only a date, from the day after it.
fn after(at: &str, at_utc: Option<i64>, reading: &Reading) -> bool {
    match at_utc {
        Some(utc) => utc > reading.at_utc,
        None => at.get(..10) > reading.at.get(..10),
    }
}

/// What transfers and paydays have put into the account since the reading, and whether there was anything.
/// Worked out each time, so that correcting or undoing them leaves no trace.
fn moved_since(c: &Connection, account: i64, reading: &Reading) -> Res<(i64, bool)> {
    let mut all = store::transfer_shares(c, account)?;
    all.extend(store::payday_shares(c, account)?);
    let (mut total, mut any) = (0, false);
    for s in all {
        if after(&s.at, s.at_utc, reading) {
            total += s.cents;
            any = true;
        }
    }
    Ok((total, any))
}

/// What has gone out of the account since the reading, less what came in, and whether there was anything.
/// It goes out through the linked cards; received money says its account. A payment with only a date applies from the day after the reading.
fn charged_since(c: &Connection, account: i64, reading: &Reading) -> Res<(i64, bool)> {
    let day = reading.at.get(..10).unwrap_or_default();
    let payments = store::select(
        c,
        "WHERE deleted=0 AND merged_into IS NULL AND substr(occurred_at,1,10)>=?2
         AND (account_id=?1 OR card_last4 IN (SELECT last4 FROM card_accounts WHERE account_id=?1))",
        params![account, day],
    )?;
    let (mut total, mut any) = (0, false);
    for p in payments {
        let v = p.verdict();
        if after(&p.occurred_at, p.at_utc, reading) && (v.counts || v.received > 0) {
            // The whole charge, even when only part of it is the person's: the bank took all of it.
            total += p.kind.sign() * p.eur_cents.unwrap_or(0) - v.received;
            any = true;
        }
    }
    Ok((total, any))
}

fn check_balance(cents: i64) -> Res<()> {
    if (-MAX_CENTS..=MAX_CENTS).contains(&cents) {
        Ok(())
    } else {
        Err(Error::bad("Ese saldo no vale."))
    }
}
fn at_now(now: Now) -> Res<When> {
    When::parse(&now.stamp()).ok_or_else(|| Error::bad("La fecha no es válida."))
}
fn add_reading(c: &Connection, account: i64, cents: i64, when: &When, by: Agent) -> Res<()> {
    c.execute(
        "INSERT INTO readings(account_id,cents,at,at_utc,agent) VALUES(?,?,?,?,?)",
        params![account, cents, when.local, when.utc, by.as_str()],
    )?;
    Ok(())
}

/// The person says what there is right now.
pub fn read_now(c: &mut Connection, now: Now, id: i64, cents: i64) -> Res<()> {
    check_balance(cents)?;
    let tx = store::write(c)?;
    money_account(&tx, id)?;
    add_reading(&tx, id, cents, &at_now(now)?, Agent::Person)?;
    tx.commit()?;
    Ok(())
}

/// A balance that FINO passes on, as text. `saved`, or `already` when it was there.
pub fn read_stated(
    c: &mut Connection,
    now: Now,
    id: i64,
    balance: &str,
    at: Option<&str>,
) -> Res<&'static str> {
    let money = parse_balance(balance)
        .filter(|m| m.currency.as_deref().is_none_or(|k| k == "EUR"))
        .ok_or_else(|| Error::bad("El saldo va como texto en euros, por ejemplo «1.234,56 €»."))?;
    let cents = if money.negative {
        -money.cents
    } else {
        money.cents
    };
    let current = at_now(now)?;
    let when = match at {
        None => current.clone(),
        Some(at) => time::parse_instant(at.trim())
            .and_then(|_| When::parse(at))
            .ok_or_else(|| {
                Error::bad("La fecha lleva hora y zona, como 2026-12-22T09:14:00+01:00.")
            })?,
    };
    if when.utc > current.utc {
        return Err(Error::bad("Un saldo no puede ser de una fecha futura."));
    }
    let tx = store::write(c)?;
    if money_account(&tx, id)?.closed.is_some() {
        return Err(Error::conflict("Esa cuenta está cerrada."));
    }
    let known: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM readings WHERE account_id=? AND cents=? AND at_utc=?)",
        params![id, cents, when.utc],
        |r| r.get(0),
    )?;
    if known {
        return Ok("already");
    }
    if latest(&tx, id)?.is_some_and(|r| when.utc < Some(r.at_utc)) {
        return Err(Error::conflict("Ya hay un saldo más reciente que ese."));
    }
    add_reading(&tx, id, cents, &when, Agent::Fino)?;
    tx.commit()?;
    Ok("saved")
}

fn readings_of(c: &Connection, id: i64) -> Res<i64> {
    Ok(c.query_row(
        "SELECT count(*) FROM readings WHERE account_id=?",
        [id],
        |r| r.get(0),
    )?)
}

pub fn undo_reading(c: &mut Connection, id: i64) -> Res<()> {
    let tx = store::write(c)?;
    money_account(&tx, id)?;
    if readings_of(&tx, id)? < 2 {
        return Err(Error::conflict("Es el único saldo: no se puede deshacer."));
    }
    let last = latest(&tx, id)?.ok_or_else(|| Error::missing("No hay saldo."))?;
    tx.execute("DELETE FROM readings WHERE id=?", [last.id])?;
    tx.commit()?;
    Ok(())
}

// ---------- accounts ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountNew {
    pub name: String,
    pub group: Group,
    pub cents: i64,
    pub quote: Option<String>,
    pub units: Option<String>,
}
#[derive(Deserialize)]
pub struct AccountEdit {
    pub name: String,
    pub group: Group,
    pub quote: Option<String>,
}
#[derive(Deserialize)]
pub struct UnitsEdit {
    pub units: String,
    pub reason: Reason,
}
#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    Trade,
    Correction,
    Split,
}

fn name_of(name: &str) -> Res<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(Error::bad("Ponle un nombre de hasta 60 letras."));
    }
    Ok(name)
}
/// Money accounts have no quote and investments need one.
fn quote_of(group: Group, quote: Option<&str>) -> Res<Option<String>> {
    match (group == Group::Investment, quote) {
        (false, None) => Ok(None),
        (true, Some(q)) => read_quote(q)
            .map(Some)
            .ok_or_else(|| Error::bad("Ese ISIN o símbolo no vale.")),
        _ => Err(Error::bad(
            "Las inversiones llevan ISIN o símbolo; las cuentas de dinero, no.",
        )),
    }
}
fn units_of(text: &str) -> Res<i64> {
    parse_decimal(text.trim())
        .filter(|u| *u <= MAX_UNITS && text.trim().split('.').nth(1).is_none_or(|d| d.len() <= 6))
        .ok_or_else(|| {
            Error::bad("Las participaciones son un número con punto y hasta 6 decimales, como 3.5.")
        })
}

fn add(c: &Connection, n: &AccountNew, when: &When, by: Agent) -> Res<i64> {
    let name = name_of(&n.name)?;
    let quote = quote_of(n.group, n.quote.as_deref())?;
    check_balance(n.cents)?;
    let units = n.units.as_deref().map(units_of).transpose()?;
    if quote.is_none() && units.is_some() {
        return Err(Error::bad("Una cuenta de dinero no tiene participaciones."));
    }
    if quote.is_some() && n.cents < 0 {
        return Err(Error::bad("Una inversión no puede empezar en negativo."));
    }
    let total: i64 = c.query_row("SELECT count(*) FROM accounts", [], |r| r.get(0))?;
    if total >= MAX_ACCOUNTS {
        return Err(Error::bad("Ya hay demasiadas cuentas."));
    }
    let start = if quote.is_some() { n.cents } else { 0 };
    c.execute(
        "INSERT INTO accounts(name,grp,quote,units,start_cents) VALUES(?,?,?,?,?)",
        params![name, n.group.as_str(), quote, units, start],
    )?;
    let id = c.last_insert_rowid();
    if quote.is_none() {
        add_reading(c, id, n.cents, when, by)?;
    }
    Ok(id)
}

pub fn create(c: &mut Connection, now: Now, n: &AccountNew) -> Res<i64> {
    let tx = store::write(c)?;
    let id = add(&tx, n, &at_now(now)?, Agent::Person)?;
    tx.commit()?;
    Ok(id)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Starting {
    name: String,
    group: Group,
    quote: Option<String>,
    units: Option<String>,
    cents: i64,
    at: String,
}

/// All the starting accounts or none. Errors never repeat what was sent.
pub fn import(c: &mut Connection, now: Now, json: &str) -> Res<usize> {
    let list: Vec<Starting> = serde_json::from_str(json).map_err(|_| {
        Error::bad(
            "No entiendo las cuentas. Es una lista con name, group, quote, units, cents y at.",
        )
    })?;
    let current = at_now(now)?;
    let tx = store::write(c)?;
    let any: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM accounts)", [], |r| r.get(0))?;
    if any {
        return Err(Error::conflict("Ya hay cuentas: no importo nada."));
    }
    let count = list.len();
    for (i, s) in list.into_iter().enumerate() {
        let place = |m: &str| Error::bad(format!("Cuenta {}: {m}", i + 1));
        let when = When::parse(&s.at)
            .filter(|w| w.utc.is_some() && w.utc <= current.utc)
            .ok_or_else(|| place("«at» es una fecha pasada con hora."))?;
        let new = AccountNew {
            name: s.name,
            group: s.group,
            cents: s.cents,
            quote: s.quote,
            units: s.units,
        };
        add(&tx, &new, &when, Agent::Person).map_err(|e| place(&e.1))?;
    }
    tx.commit()?;
    Ok(count)
}

pub fn edit(c: &mut Connection, id: i64, e: &AccountEdit) -> Res<()> {
    let tx = store::write(c)?;
    let a = account(&tx, id)?;
    if a.quote.is_some() != (e.group == Group::Investment) {
        return Err(Error::bad(
            "Una cuenta de dinero no puede pasar a inversión, ni al revés.",
        ));
    }
    let name = name_of(&e.name)?;
    let quote = quote_of(e.group, e.quote.as_deref())?;
    tx.execute(
        "UPDATE accounts SET name=?, grp=?, quote=? WHERE id=?",
        params![name, e.group.as_str(), quote, id],
    )?;
    // Another quote, another price: forget the old one, and the units if they came from it.
    if quote != a.quote {
        tx.execute(
            "UPDATE accounts SET price=NULL, price_date=NULL, new_price=NULL, new_date=NULL, refused_date=NULL,
             units=CASE WHEN units_estimated THEN NULL ELSE units END, units_estimated=0 WHERE id=?",
            [id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// A trade is money put in or taken out. A correction fixes a wrong number, so the starting value
/// moves and neither what was added nor the market result changes. A split is the same holding in
/// other pieces: only the units change, and the price that was waiting because of it is accepted.
pub fn set_units(c: &mut Connection, id: i64, u: &UnitsEdit) -> Res<()> {
    let units = units_of(&u.units)?;
    let tx = store::write(c)?;
    let a = investment_account(&tx, id)?;
    let split = u.reason == Reason::Split;
    let (mut start, mut added) = (a.start_cents, a.added_cents);
    match a.new_price.filter(|_| split).or(a.price) {
        Some(price) => {
            let new = value_cents(units, price);
            if new > MAX_CENTS {
                return Err(Error::bad("Son demasiadas participaciones."));
            }
            let moved = new - value_cents(a.units.unwrap_or(0), price);
            match u.reason {
                Reason::Trade => added += moved,
                Reason::Correction => start += moved,
                Reason::Split => {}
            }
        }
        None if u.reason != Reason::Correction => {
            return Err(Error::conflict(
                "Aún no hay precio. Espera al primero o corrige el dato.",
            ))
        }
        None => {}
    }
    tx.execute(
        "UPDATE accounts SET units=?, units_estimated=0, start_cents=?, added_cents=? WHERE id=?",
        params![units, start, added, id],
    )?;
    if split && a.new_price.is_some() {
        tx.execute(
            "UPDATE accounts SET price=new_price, price_date=new_date, new_price=NULL, new_date=NULL WHERE id=?",
            [id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// The person accepts or refuses a price that jumped too much.
pub fn answer_price(c: &mut Connection, id: i64, accept: bool) -> Res<()> {
    let tx = store::write(c)?;
    let a = investment_account(&tx, id)?;
    if a.new_price.is_none() {
        return Err(Error::conflict("No hay ningún precio esperando respuesta."));
    }
    let change = if accept {
        "price=new_price, price_date=new_date"
    } else {
        "refused_date=new_date"
    };
    tx.execute(&format!("UPDATE accounts SET {change} WHERE id=?"), [id])?;
    tx.execute(
        "UPDATE accounts SET new_price=NULL, new_date=NULL WHERE id=?",
        [id],
    )?;
    tx.commit()?;
    Ok(())
}

/// Closing keeps the history and takes the account out of totals from that day.
pub fn set_closed(c: &mut Connection, id: i64, on: Option<Date>) -> Res<()> {
    let tx = store::write(c)?;
    let a = account(&tx, id)?;
    // Closing twice keeps the first day.
    let closed = on.map(|d| a.closed.unwrap_or_else(|| d.to_string()));
    tx.execute(
        "UPDATE accounts SET closed=? WHERE id=?",
        params![closed, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- goals ----------

const MAX_GOALS: i64 = 50;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalEdit {
    pub name: String,
    pub saved_cents: i64,
    pub target_cents: Option<i64>,
}
#[derive(Serialize)]
pub struct Goal {
    id: i64,
    name: String,
    saved_cents: i64,
    target_cents: Option<i64>,
}

fn check_goal(g: &GoalEdit) -> Res<&str> {
    if !(0..=MAX_CENTS).contains(&g.saved_cents) {
        return Err(Error::bad("Lo apartado no vale."));
    }
    if g.target_cents
        .is_some_and(|t| !(1..=MAX_CENTS).contains(&t))
    {
        return Err(Error::bad("La meta tiene que ser mayor que cero."));
    }
    name_of(&g.name)
}
fn found(changed: usize) -> Res<()> {
    if changed == 0 {
        return Err(Error::missing("Ese objetivo ya no existe."));
    }
    Ok(())
}

pub fn create_goal(c: &mut Connection, g: &GoalEdit) -> Res<i64> {
    let name = check_goal(g)?;
    let tx = store::write(c)?;
    let total: i64 = tx.query_row("SELECT count(*) FROM goals", [], |r| r.get(0))?;
    if total >= MAX_GOALS {
        return Err(Error::bad("Ya hay demasiados objetivos."));
    }
    tx.execute(
        "INSERT INTO goals(name,saved_cents,target_cents) VALUES(?,?,?)",
        params![name, g.saved_cents, g.target_cents],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(id)
}
pub fn edit_goal(c: &Connection, id: i64, g: &GoalEdit) -> Res<()> {
    let name = check_goal(g)?;
    found(c.execute(
        "UPDATE goals SET name=?, saved_cents=?, target_cents=? WHERE id=?",
        params![name, g.saved_cents, g.target_cents, id],
    )?)
}
/// Only the label goes: the money stays in its account, free again.
pub fn delete_goal(c: &Connection, id: i64) -> Res<()> {
    found(c.execute("DELETE FROM goals WHERE id=?", [id])?)
}
fn goals(c: &Connection) -> Res<Vec<Goal>> {
    let mut q = c.prepare("SELECT id,name,saved_cents,target_cents FROM goals ORDER BY id")?;
    let all = q
        .query_map([], |r| {
            Ok(Goal {
                id: r.get(0)?,
                name: r.get(1)?,
                saved_cents: r.get(2)?,
                target_cents: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(all)
}

/// What the goals leave free of the savings, and what the savings lack to cover them.
fn split_savings(savings: i64, goals: &[Goal]) -> (i64, i64) {
    let set_aside: i64 = goals.iter().map(|g| g.saved_cents).sum();
    let short = (set_aside - savings.max(0)).max(0);
    (savings - set_aside + short, short)
}

// ---------- prices ----------

/// The quotes of open investments that have not been asked about since `before`, marked as asked now.
pub(crate) fn take_due(c: &mut Connection, now: i64, before: i64) -> Res<Vec<String>> {
    let tx = store::write(c)?;
    let due = {
        let mut q = tx.prepare(
            "SELECT DISTINCT quote FROM accounts LEFT JOIN quote_checks USING(quote)
             WHERE quote IS NOT NULL AND closed IS NULL AND (checked_at IS NULL OR checked_at<=?) ORDER BY quote",
        )?;
        let due = q
            .query_map([before], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        due
    };
    for quote in &due {
        tx.execute(
            "INSERT INTO quote_checks VALUES(?,?) ON CONFLICT(quote) DO UPDATE SET checked_at=excluded.checked_at",
            params![quote, now],
        )?;
    }
    tx.commit()?;
    Ok(due)
}

/// A new price in euros for every account that follows this quote.
pub(crate) fn set_price(c: &mut Connection, quote: &str, price: i64, date: Date) -> Res<()> {
    if price <= 0 || price > MAX_PRICE {
        return Ok(());
    }
    let tx = store::write(c)?;
    let day = time::day_text(date);
    for a in rows(&tx, "WHERE quote=? AND closed IS NULL", [quote])? {
        // An older price than the one in use says nothing new.
        if a.price_date.as_deref().is_some_and(|d| day.as_str() < d) {
            continue;
        }
        let units = a
            .units
            .unwrap_or_else(|| units_for(a.start_cents + a.added_cents, price));
        if units > MAX_UNITS || value_cents(units, price) > MAX_CENTS {
            continue;
        }
        let jump = a
            .price
            .is_some_and(|old| i128::from((price - old).abs()) * 100 >= i128::from(old) * 40);
        if jump {
            tx.execute(
                "UPDATE accounts SET new_price=?1, new_date=?2 WHERE id=?3 AND (refused_date IS NULL OR refused_date<?2)",
                params![price, day, a.id],
            )?;
        } else {
            tx.execute(
                "UPDATE accounts SET price=?, price_date=?, new_price=NULL, new_date=NULL, units=?,
                 units_estimated=units_estimated OR ? WHERE id=?",
                params![price, day, units, a.units.is_none(), a.id],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

// ---------- views ----------

#[derive(Serialize)]
pub struct ReadingView {
    cents: i64,
    at: String,
    by: String,
}
#[derive(Serialize)]
pub struct MoneyView {
    estimated: bool,
    reading: ReadingView,
    can_undo: bool,
}
#[derive(Serialize)]
pub struct InvestmentView {
    quote: String,
    units: Option<String>,
    units_estimated: bool,
    price: Option<String>,
    price_date: Option<String>,
    price_state: &'static str,
    new_price: Option<String>,
    start_cents: i64,
    added_cents: i64,
    market_cents: i64,
}
#[derive(Serialize)]
pub struct Account {
    id: i64,
    name: String,
    group: Group,
    value_cents: i64,
    closed: bool,
    money: Option<MoneyView>,
    investment: Option<InvestmentView>,
}

fn view(c: &Connection, today: Date, a: Row) -> Res<Account> {
    let (value, money, investment) = match a.quote {
        None => {
            let reading = latest(c, a.id)?
                .ok_or_else(|| Error::missing("A esa cuenta le falta el saldo."))?;
            let (charged, estimated) = charged_since(c, a.id, &reading)?;
            let (moved, any) = moved_since(c, a.id, &reading)?;
            let value = reading.cents - charged + moved;
            let money = MoneyView {
                estimated: estimated || any,
                can_undo: readings_of(c, a.id)? > 1,
                reading: ReadingView {
                    cents: reading.cents,
                    at: reading.at,
                    by: reading.by,
                },
            };
            (value, Some(money), None)
        }
        Some(quote) => {
            // Until the first price, what was said it is worth.
            let value = match (a.price, a.units) {
                (Some(price), Some(units)) => value_cents(units, price),
                _ => a.start_cents + a.added_cents,
            };
            let old = |d: &str| {
                time::parse_date(d).is_some_and(|d| i64::from((today - d).get_days()) > STALE_DAYS)
            };
            let price_state = if a.new_price.is_some() {
                "check"
            } else if a.price.is_none() {
                "waiting"
            } else if a.price_date.as_deref().is_some_and(old) {
                "stale"
            } else {
                "ok"
            };
            let investment = InvestmentView {
                quote,
                units: a
                    .units
                    .filter(|_| a.price.is_some())
                    .map(|u| format_decimal(u, 0)),
                units_estimated: a.units_estimated,
                price: a.price.map(|p| format_decimal(p, 2)),
                price_date: a.price_date,
                price_state,
                new_price: a.new_price.map(|p| format_decimal(p, 2)),
                start_cents: a.start_cents,
                added_cents: a.added_cents,
                market_cents: value - a.start_cents - a.added_cents,
            };
            (value, None, Some(investment))
        }
    };
    Ok(Account {
        id: a.id,
        name: a.name,
        group: a.group,
        value_cents: value,
        closed: a.closed.is_some(),
        money,
        investment,
    })
}

/// Every account, closed ones last.
fn accounts(c: &Connection, today: Date) -> Res<Vec<Account>> {
    rows(c, "ORDER BY closed IS NOT NULL, id", [])?
        .into_iter()
        .map(|a| view(c, today, a))
        .collect()
}

/// Writes today's balance of each open account. Past days are never touched.
pub fn snapshot(c: &mut Connection, today: Date) -> Res<()> {
    let tx = store::write(c)?;
    let day = today.to_string();
    for a in accounts(&tx, today)? {
        if a.closed {
            tx.execute(
                "DELETE FROM snapshots WHERE day=? AND account_id=?",
                params![day, a.id],
            )?;
        } else {
            tx.execute(
                "INSERT INTO snapshots VALUES(?,?,?,?) ON CONFLICT(day,account_id) DO UPDATE SET grp=excluded.grp, cents=excluded.cents",
                params![day, a.id, a.group.as_str(), a.value_cents],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

type Groups = BTreeMap<Group, i64>;
fn no_money() -> Groups {
    Group::ALL.iter().map(|g| (*g, 0)).collect()
}
fn totals(accounts: &[Account]) -> Groups {
    let mut groups = no_money();
    for a in accounts.iter().filter(|a| !a.closed) {
        *groups.entry(a.group).or_default() += a.value_cents;
    }
    groups
}

#[derive(Serialize)]
pub struct Day {
    date: String,
    total_cents: i64,
    groups: Groups,
}
#[derive(Serialize)]
pub struct NetWorth {
    today: Date,
    total_cents: i64,
    groups: Groups,
    accounts: Vec<Account>,
    history: Vec<Day>,
    goals: Vec<Goal>,
    /// The last ones, newest first.
    transfers: Vec<store::Transfer>,
    /// Savings without a goal.
    free_cents: i64,
    /// What the savings lack to cover the goals.
    short_cents: i64,
    /// Day to day plus free savings: neither bills, nor goals, nor emergency.
    available_cents: i64,
}

fn history(c: &Connection, today: Date, days: u32) -> Res<Vec<Day>> {
    let from = today.saturating_sub((i64::from(days) - 1).days());
    let mut q = c.prepare(
        "SELECT day,grp,sum(cents) FROM snapshots WHERE day BETWEEN ? AND ? GROUP BY day,grp ORDER BY day",
    )?;
    let found = q.query_map([from.to_string(), today.to_string()], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut history: Vec<Day> = Vec::new();
    for row in found {
        let (date, group, cents) = row?;
        if history.last().is_none_or(|d| d.date != date) {
            history.push(Day {
                date,
                total_cents: 0,
                groups: no_money(),
            });
        }
        if let (Some(day), Some(group)) = (history.last_mut(), Group::parse(&group)) {
            day.total_cents += cents;
            day.groups.insert(group, cents);
        }
    }
    Ok(history)
}

pub fn networth(c: &Connection, today: Date, days: u32) -> Res<NetWorth> {
    if !(1..=3660).contains(&days) {
        return Err(Error::bad("Puedes pedir de 1 a 3660 días."));
    }
    let accounts = accounts(c, today)?;
    let groups = totals(&accounts);
    let goals = goals(c)?;
    let (free_cents, short_cents) = split_savings(groups[&Group::Savings], &goals);
    Ok(NetWorth {
        today,
        total_cents: groups.values().sum(),
        available_cents: groups[&Group::Daily] + free_cents,
        free_cents,
        short_cents,
        goals,
        transfers: store::last_transfers(c)?,
        history: history(c, today, days)?,
        groups,
        accounts,
    })
}

/// What FINO sees: the open accounts and the totals.
pub fn summary(c: &Connection, today: Date) -> Res<Value> {
    let all = accounts(c, today)?;
    let groups = totals(&all);
    let list: Vec<Value> = all
        .iter()
        .filter(|a| !a.closed)
        .map(|a| {
            json!({
                "id": a.id, "name": a.name, "group": a.group, "value_cents": a.value_cents,
                "estimated": a.money.as_ref().map(|m| m.estimated),
                "reading_at": a.money.as_ref().map(|m| &m.reading.at),
                "price_date": a.investment.as_ref().and_then(|i| i.price_date.as_ref()),
            })
        })
        .collect();
    Ok(json!({"accounts": list, "groups": groups}))
}
