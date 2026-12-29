//! What arrives from any source, and whether it is a payment already known.
use super::*;
use crate::{domain::*, notice};
use jiff::{civil::Date, ToSpan};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

pub(super) const MAX_MERCHANT: usize = 200;

pub enum Amount {
    Text(String),
    /// Present but not a text: a bare 12 may mean euros or cents.
    Unreadable,
}

/// A payment as a source tells it, before any reading.
pub struct PaymentIn {
    pub source: Source,
    pub external_id: Option<String>,
    /// What tells a retry from a different message.
    pub content: String,
    /// What the person will see in the receipt.
    pub raw: String,
    pub occurred_at: Option<String>,
    pub merchant: Option<String>,
    pub amount: Option<Amount>,
    pub currency: Option<String>,
    pub eur_cents: Option<i64>,
    pub card: Option<String>,
    pub account_name: Option<String>,
    pub kind: Option<Kind>,
    pub category: Option<Category>,
    /// Emails only: the nth payment of that same amount in the message, from 1.
    pub item: u32,
    /// Paybacks only: the purchase it is for, when it is known.
    pub purchase: Option<i64>,
    /// The person's part of a shared purchase in euros, when FINO knows it.
    pub mine: Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Created,
    /// A retry or the same email: no new payment.
    Already,
    /// Joined a payment told by another source.
    Merged,
    /// Stored and waiting for the person.
    Review,
    /// Paid with a card that is not the person's: nothing to see and nothing to retry.
    Ignored,
}

pub struct Received {
    /// None when ignored.
    pub id: Option<i64>,
    pub outcome: Outcome,
    pub counts: bool,
    pub issues: Vec<Issue>,
}

/// What to do with what has just arrived.
enum Route {
    /// Nothing new. `attach` adds this receipt to the payment and fills its gaps.
    Already {
        id: i64,
        attach: bool,
    },
    Join(Box<Row>),
    /// A new payment, possibly repeating another one.
    New(Option<i64>),
}

enum Seen {
    No,
    Retry(i64),
    /// Cannot be a plain retry: kept as a new payment that may repeat this one.
    MayRepeat(i64),
}

fn seen(c: &Connection, i: &PaymentIn, timed: bool) -> Res<Seen> {
    let of = |sql: &str, p: &[&dyn rusqlite::ToSql]| {
        c.query_row(sql, p, |r| r.get::<_, i64>(0)).optional()
    };
    let source = i.source.as_str();
    Ok(match &i.external_id {
        Some(id) => match of("SELECT payment_id FROM receipts WHERE source=? AND external_id=? AND content=? ORDER BY id LIMIT 1", &[&source, id, &i.content])? {
            Some(p) => Seen::Retry(follow(c, p)?),
            None => match of("SELECT payment_id FROM receipts WHERE source=? AND external_id=? ORDER BY id LIMIT 1", &[&source, id])? {
                Some(p) => Seen::MayRepeat(follow(c, p)?),
                None => Seen::No,
            },
        },
        None => match of("SELECT payment_id FROM receipts WHERE source=? AND external_id IS NULL AND content=? ORDER BY id LIMIT 1", &[&source, &i.content])? {
            Some(p) if timed => Seen::Retry(follow(c, p)?),
            Some(p) => Seen::MayRepeat(follow(c, p)?),
            None => Seen::No,
        },
    })
}

/// Reads what was sent into a payment. Nothing here guesses: what cannot be read stays empty.
fn understand(c: &Connection, today: Date, by: Agent, i: &PaymentIn) -> Res<Row> {
    let when = i
        .occurred_at
        .as_deref()
        .and_then(When::parse)
        .unwrap_or_else(|| When::day(today));
    let merchant: String = i
        .merchant
        .as_deref()
        .unwrap_or("")
        .trim()
        .chars()
        .take(MAX_MERCHANT)
        .collect();

    let given = i
        .currency
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(currency_code);
    let (cents, negative, written) = match &i.amount {
        Some(Amount::Text(t)) => parse_money(t).map_or((None, false, None), |m| {
            (Some(m.cents), m.negative, m.currency)
        }),
        _ => (None, false, None),
    };
    // An unknown currency, or one that contradicts the text, leaves the amount unread.
    let conflict = match &given {
        Some(None) => true,
        Some(Some(g)) => written.as_ref().is_some_and(|w| w != g),
        None => false,
    };
    let currency = written.or(given.flatten()).unwrap_or_else(|| "EUR".into());
    let eur = i.eur_cents.filter(|n| *n > 0 && *n <= MAX_CENTS);
    let mut amount = cents.filter(|_| !conflict);
    if currency == "EUR" {
        if i.amount.is_none() {
            amount = eur;
        } else if eur.is_some() && eur != amount {
            amount = None;
        }
    }

    let rule = rule_for(c, &merchant)?;
    let mut kind = i.kind.unwrap_or_else(|| {
        if negative {
            Kind::Refund
        } else if rule.is_some() {
            // A merchant with a category is one the person spends at.
            Kind::Purchase
        } else {
            kind_from_phrase(&merchant).unwrap_or(Kind::Purchase)
        }
    });

    // With a card that counts by its bill, the bill is the spending.
    let bill = kind == Kind::Settlement
        && c.query_row(
            "SELECT EXISTS(SELECT 1 FROM card_bills JOIN cards USING(last4)
         WHERE last4 NOT IN (SELECT last4 FROM archived_cards))",
            [],
            |r| r.get::<_, bool>(0),
        )?;
    if bill {
        kind = Kind::Purchase;
    }

    let mut p = Row::blank(kind, &when);
    p.merchant = merchant;
    p.amount_cents = amount;
    p.currency = currency;
    p.eur_cents = match (amount, p.currency.as_str()) {
        (None, _) => None,
        (a, "EUR") => a,
        _ => eur,
    };
    if i.purchase.is_some() && kind != Kind::Payback {
        return Err(Error::bad("La compra solo va con kind payback."));
    }
    p.for_payment = i.purchase;
    if let Some(mine) = i.mine {
        // A settlement that became the bill is not a shared purchase.
        let purchase = i.kind.unwrap_or(kind) == Kind::Purchase && kind == Kind::Purchase;
        let whole = p.eur_cents.filter(|_| purchase && p.currency == "EUR");
        if !whole.is_some_and(|eur| (0..=eur).contains(&mine)) {
            return Err(Error::bad(
                "mine_cents solo va en una compra en euros, de 0 al total.",
            ));
        }
        p.mine_cents = Some(mine);
    }
    p.card_last4 = match &i.card {
        Some(t) if !kind.received() => card_of(c, t)?,
        _ => None,
    };
    if let Some(card) = &p.card_last4 {
        p.tracking = tracking(c, card)?;
        p.card_account_id = current_card_account(c, card)?;
        p.needs_account = archived(c, card)?;
    }
    if kind.sign() != 0 {
        p.category = if by == Agent::Iphone {
            i.category.or(rule).or(bill.then_some(Category::Credito))
        } else {
            rule.or(bill.then_some(Category::Credito))
        };
        if p.category.is_none() && matches!(by, Agent::Dot | Agent::Fino) {
            p.proposal = i.category.map(|k| (k, by));
        }
    }
    if kind.sign() != 0 || kind.received() {
        let named = i
            .account_name
            .as_deref()
            .map(|name| account_named(c, name))
            .transpose()?
            .flatten();
        p.needs_account |= i.account_name.is_some() && named.is_none();
        if p.card_last4.is_some() {
            if let Some(id) = named {
                if p.card_account_id.is_some_and(|linked| linked != id) {
                    p.needs_account = true;
                } else {
                    p.card_account_id = Some(id);
                }
            }
        } else {
            let from_card = if kind.received() && named.is_none() && i.account_name.is_none() {
                match &i.card {
                    Some(t) => match card_of(c, t)? {
                        Some(last4) => current_card_account(c, &last4)?,
                        None => None,
                    },
                    None => None,
                }
            } else {
                None
            };
            p.account_id = named.or(from_card);
            if kind == Kind::Purchase && !bill && p.category != Some(Category::Credito) {
                match debit_hint(c, &p, named)? {
                    DebitHint::Clear(id, category) => {
                        p.account_id = Some(id);
                        p.category = p.category.or(Some(category));
                        p.proposal = None;
                    }
                    DebitHint::Unclear => p.needs_account = true,
                    DebitHint::None => {}
                }
            }
            p.card_answered = p.account_id.is_some();
        }
    }
    Ok(p)
}

/// A refund of a shop where something was shared lately: whose part came back?
fn ask_whose(c: &Connection, p: &mut Row) -> Res<()> {
    if p.kind != Kind::Refund || p.share != 0 {
        return Ok(());
    }
    let from = p.date().saturating_sub(90.days());
    let shared = select(
        c,
        "WHERE kind='purchase' AND deleted=0 AND not_mine=0 AND merged_into IS NULL",
        [],
    )?;
    if shared
        .iter()
        .filter(|s| s.mine_cents.is_some() || s.back_cents > 0)
        .any(|s| s.date() >= from && s.date() <= p.date() && similar(&s.merchant, &p.merchant))
    {
        p.share = 1;
    }
    Ok(())
}

/// Payments that could be this one told again, closest first. Deleted and excluded ones too; those
/// that are not shown, only when there is no other.
fn candidates(c: &Connection, p: &Row) -> Res<Vec<Row>> {
    let Some(amount) = p.amount_cents else {
        return Ok(Vec::new());
    };
    let found = select(
        c,
        // Income and payback are two ways to tell the same transfer.
        "WHERE merged_into IS NULL AND (kind=?1 OR (?5 AND kind IN('income','payback'))) AND ((amount_cents=?2 AND currency=?3) OR eur_cents=?4)",
        params![p.kind.as_str(), amount, p.currency, p.eur_cents, p.kind.received()],
    )?;
    let direct =
        p.kind.sign() != 0 && p.card_last4.is_none() && p.account_id.is_some() && !p.needs_account;
    let mut near: Vec<Row> = found
        .into_iter()
        // Within a day; a whole date counts when either side has no time.
        .filter(|o| apart(p, o) <= 86_400)
        .filter(|o| !direct || !o.confirmed_cash())
        .filter(|o| !matches!((&p.card_last4, &o.card_last4), (Some(a), Some(b)) if a != b))
        .collect();
    if near.iter().any(|o| !o.hidden()) {
        near.retain(|o| !o.hidden());
    }
    near.sort_by_key(|o| (o.deleted, apart(p, o), o.id));
    Ok(near)
}

fn apart(a: &Row, b: &Row) -> i64 {
    match (a.at_utc, b.at_utc) {
        (Some(a), Some(b)) => (a - b).abs(),
        _ => i64::from((a.date() - b.date()).get_days().abs()) * 86_400,
    }
}

/// Joins only a single, live and unmistakable candidate. Any other one leaves the question to the person.
fn join_or_ask(p: &Row, mut near: Vec<Row>) -> Route {
    let clear = near.len() == 1 && {
        let o = &near[0];
        let close = matches!((p.at_utc, o.at_utc), (Some(a), Some(b)) if (a - b).abs() <= 15 * 60);
        let same_day = (p.at_utc.is_none() || o.at_utc.is_none()) && p.date() == o.date();
        let merchant = if p.merchant.is_empty() != o.merchant.is_empty() {
            close
        } else {
            similar(&p.merchant, &o.merchant) && (close || same_day)
        };
        !o.deleted && !o.hidden() && merchant && o.kind == p.kind && !accounts_conflict(o, p)
    };
    match near.first() {
        Some(_) if clear => Route::Join(Box::new(near.remove(0))),
        o => Route::New(o.map(|o| o.id)),
    }
}

/// Where each receipt of a payment came from: source, agent and external id.
pub(super) fn origins(c: &Connection, payment: i64) -> Res<Vec<(String, String, Option<String>)>> {
    let mut q =
        c.prepare_cached("SELECT source,agent,external_id FROM receipts WHERE payment_id=?")?;
    let all = q
        .query_map([payment], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    Ok(all)
}

/// Anything but email: a retry by id or content, else the same payment from another source.
fn route_source(c: &Connection, by: Agent, i: &PaymentIn, p: &Row) -> Res<Route> {
    let timed = i
        .occurred_at
        .as_deref()
        .and_then(When::parse)
        .is_some_and(|w| w.utc.is_some());
    Ok(match seen(c, i, timed)? {
        Seen::Retry(id) => Route::Already { id, attach: false },
        // The iPhone cannot act on an error, so both stay; an agent can, so it gets one.
        Seen::MayRepeat(_) if i.external_id.is_some() && by != Agent::Iphone && !p.hidden() => {
            return Err(Error::conflict("Ese external_id ya se usó con otros datos. No se ha guardado nada: repite con los mismos datos o usa otro id si es otro pago."))
        }
        Seen::MayRepeat(id) => Route::New(Some(id)),
        Seen::No => {
            let mut near = Vec::new();
            for o in candidates(c, p)? {
                if !origins(c, o.id)?.iter().any(|r| r.0 == i.source.as_str()) {
                    near.push(o);
                }
            }
            join_or_ask(p, near)
        }
    })
}

/// What identifies an email payment, the same whichever agent reads it.
pub(super) struct EmailKeys {
    pub(super) key: String,
    pub(super) facts: String,
}

fn email_keys(p: &Row, item: u32) -> EmailKeys {
    let key = match p.amount_cents {
        Some(amount) => format!("{}|{amount}|{}|{item}", p.kind.as_str(), p.currency),
        None => format!("{}|?", p.kind.as_str()),
    };
    let facts = format!("{key}|{}|{}", normalize(&p.merchant), p.occurred_at);
    EmailKeys { key, facts }
}

/// Two agents read the same mailbox, so the key belongs to the message and never to the agent.
fn route_email(c: &Connection, by: Agent, i: &PaymentIn, p: &Row, keys: &EmailKeys) -> Res<Route> {
    let list = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> Res<Vec<(i64, String, Option<String>)>> {
        let mut q = c.prepare(sql)?;
        let all = q
            .query_map(p, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        Ok(all)
    };
    let holds = |payment: i64, key: Option<&str>| -> Res<bool> {
        Ok(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM receipts WHERE payment_id=?1 AND source='email' AND agent=?2 AND (?3 IS NULL OR email_key=?3))",
            params![payment, by.as_str(), key],
            |r| r.get(0),
        )?)
    };
    if let Some(message) = &i.external_id {
        let known = list("SELECT payment_id,email_key,agent FROM receipts WHERE source='email' AND external_id=? ORDER BY id", &[message])?;
        if let Some(first) = known.first() {
            if p.amount_cents.is_none() {
                let id = follow(c, first.0)?;
                return Ok(Route::Already {
                    id,
                    attach: !holds(id, None)?,
                });
            }
            if let Some(same) = known.iter().find(|r| r.1 == keys.key) {
                let id = follow(c, same.0)?;
                return Ok(Route::Already {
                    id,
                    attach: !holds(id, Some(&keys.key))?,
                });
            }
            // An unread receipt can take its first complete key, but cannot stand in for another item.
            let unread = format!("{}|?", p.kind.as_str());
            for r in known.iter().filter(|r| r.1 == unread) {
                if known
                    .iter()
                    .any(|receipt| receipt.0 == r.0 && !receipt.1.ends_with("|?"))
                {
                    continue;
                }
                let id = follow(c, r.0)?;
                let o = get(c, id)?.ok_or_else(Error::internal)?;
                if o.amount_cents.is_none()
                    || (o.amount_cents == p.amount_cents && o.currency == p.currency)
                {
                    return Ok(Route::Already { id, attach: true });
                }
            }
            // Another amount may be a second payment or a misreading. Another item of the same amount is just the next one.
            let same_amount = keys
                .key
                .rsplit_once('|')
                .map(|k| format!("{}|", k.0))
                .unwrap_or_default();
            if !known.iter().any(|r| r.1.starts_with(&same_amount)) {
                return Ok(Route::New(Some(follow(c, first.0)?)));
            }
        }
    } else {
        let mine = list(
            "SELECT payment_id,facts,agent FROM receipts WHERE agent=? AND facts=? ORDER BY id",
            &[&by.as_str(), &keys.facts],
        )?;
        if let Some(first) = mine.first() {
            let id = follow(c, first.0)?;
            if p.at_utc.is_some() {
                return Ok(Route::Already { id, attach: false });
            }
            // With only a date it may be a second purchase, even after the first was deleted. One copy
            // waits for the person, never more, and a discarded copy does not come back.
            for r in &mine {
                let o = get(c, follow(c, r.0)?)?.ok_or_else(Error::internal)?;
                if o.duplicate_of.is_some() || (o.deleted && o.id != id) {
                    return Ok(Route::Already {
                        id: o.id,
                        attach: false,
                    });
                }
            }
            return Ok(Route::New(Some(id)));
        }
    }

    let (mut others, mut emails) = (Vec::new(), Vec::new());
    for o in candidates(c, p)? {
        let mail: Vec<_> = origins(c, o.id)?
            .into_iter()
            .filter(|r| r.0 == "email")
            .collect();
        if i.external_id.is_some() && mail.iter().any(|r| r.2 == i.external_id) {
            continue; // Another payment of this very message.
        }
        // A different message, or the same agent: never joined on its own.
        let apart = mail
            .iter()
            .any(|r| r.1 == by.as_str() || (i.external_id.is_some() && r.2.is_some()));
        if apart {
            emails.push(o);
        } else {
            others.push(o);
        }
    }
    Ok(match (others.is_empty(), emails.first()) {
        (true, Some(o)) => Route::New(Some(o.id)),
        _ => join_or_ask(p, others),
    })
}

/// The person's part, only where there is none and they have not answered about it.
fn fill_mine(into: &mut Row, from: &Row) -> bool {
    let fits = |mine| {
        into.eur_cents
            .is_some_and(|eur| into.currency == "EUR" && mine <= eur)
    };
    let fills = !into.edited
        && into.share != 2
        && into.kind == Kind::Purchase
        && into.mine_cents.is_none()
        && from.mine_cents.is_some_and(fits);
    if fills {
        into.mine_cents = from.mine_cents;
    }
    fills
}

fn accounts_conflict(a: &Row, b: &Row) -> bool {
    if a.card_last4.is_some()
        && a.card_last4 == b.card_last4
        && a.account_id.is_none()
        && b.account_id.is_none()
    {
        return false;
    }
    a.account_id
        .or(a.card_account_id)
        .zip(b.account_id.or(b.card_account_id))
        .is_some_and(|(a, b)| a != b)
}

/// Fills what `into` was missing. What the person wrote is never touched.
pub(super) fn fill(c: &Connection, into: &mut Row, from: &Row) -> Res<()> {
    if into.edited {
        return Ok(());
    }
    if into.merchant.is_empty() {
        into.merchant.clone_from(&from.merchant);
    }
    if into.at_utc.is_none() && from.at_utc.is_some() {
        into.occurred_at.clone_from(&from.occurred_at);
        into.at_utc = from.at_utc;
    }
    if into.amount_cents.is_none() {
        into.amount_cents = from.amount_cents;
        into.currency.clone_from(&from.currency);
    }
    if into.eur_cents.is_none()
        && into.amount_cents == from.amount_cents
        && into.currency == from.currency
    {
        into.eur_cents = from.eur_cents;
    }
    if !into.card_answered || into.account_id.is_some() {
        into.needs_account |= from.needs_account || accounts_conflict(into, from);
    }
    if into.card_last4.is_none() && !into.card_answered {
        if let Some(card) = &from.card_last4 {
            into.card_last4 = Some(card.clone());
            into.tracking = tracking(c, card)?;
            into.card_account_id = from.card_account_id;
        }
    }
    if into.card_last4.is_none() && !into.card_answered {
        into.account_id = from.account_id;
        into.card_answered = from.card_answered;
    }
    fill_mine(into, from);
    if into.kind == Kind::Payback {
        into.for_payment = into.for_payment.or(from.for_payment);
    }
    if into.category.is_none() && into.kind.sign() != 0 {
        into.category = from.category.or(rule_for(c, &into.merchant)?);
    }
    into.proposal = if into.category.is_some() {
        None
    } else {
        into.proposal.or(from.proposal)
    };
    ask_whose(c, into)
}

/// The one door for payments from any source. Payment and receipt are written together or not at all.
pub fn receive(c: &mut Connection, now: Now, by: Agent, i: &PaymentIn) -> Res<Received> {
    let tx = write(c)?;
    let mut p = understand(&tx, now.today, by, i)?;
    let email = (i.source == Source::Email).then(|| email_keys(&p, i.item));
    let mut route = match &email {
        Some(keys) => route_email(&tx, by, i, &p, keys)?,
        None => route_source(&tx, by, i, &p)?,
    };
    let on_bill = match &p.card_last4 {
        Some(card) if p.category != Some(Category::Credito) => billed(&tx)?.contains(card),
        _ => false,
    };
    if !on_bill && !matches!(route, Route::Already { .. }) {
        if let Some((due, clear)) = due_notice(&tx, &p)? {
            route = if clear {
                if due.deleted || due.not_mine {
                    Route::Already {
                        id: due.id,
                        attach: true,
                    }
                } else {
                    Route::Join(Box::new(due))
                }
            } else {
                Route::New(Some(due.id))
            };
        }
    }
    let ignored = Received {
        id: None,
        outcome: Outcome::Ignored,
        counts: false,
        issues: Vec::new(),
    };
    // Another card never makes a payment nor touches one, unless this very notice was already stored.
    if p.hidden() && !matches!(route, Route::Already { .. }) {
        return Ok(ignored);
    }
    let receipt = |id: i64| {
        add_receipt(
            &tx,
            id,
            i.source,
            i.external_id.as_deref(),
            &i.content,
            by,
            now,
            &i.raw,
            email.as_ref(),
        )
    };
    let (id, outcome) = match route {
        Route::Already { id, attach } => {
            if attach {
                let mut into = get(&tx, id)?.ok_or_else(Error::internal)?;
                fill(&tx, &mut into, &p)?;
                save(&tx, &into)?;
                receipt(id)?;
            } else if email.is_some() && p.mine_cents.is_some() {
                // The same email read again, now knowing the person's part.
                let mut into = get(&tx, id)?.ok_or_else(Error::internal)?;
                if fill_mine(&mut into, &p) {
                    save(&tx, &into)?;
                }
            }
            (id, Outcome::Already)
        }
        Route::Join(mut into) => {
            fill(&tx, &mut into, &p)?;
            check_purchase(&tx, &into)?;
            save(&tx, &into)?;
            receipt(into.id)?;
            (into.id, Outcome::Merged)
        }
        Route::New(repeats) => {
            p.duplicate_of = repeats;
            ask_whose(&tx, &mut p)?;
            check_purchase(&tx, &p)?;
            let id = insert(&tx, &p)?;
            receipt(id)?;
            (id, Outcome::Created)
        }
    };
    let saved = get(&tx, id)?.ok_or_else(Error::internal)?;
    let verdict = saved.verdict();
    tx.commit()?;
    if saved.hidden() {
        return Ok(ignored);
    }
    let outcome = if outcome == Outcome::Created && !verdict.issues.is_empty() {
        Outcome::Review
    } else {
        outcome
    };
    Ok(Received {
        id: Some(id),
        outcome,
        counts: verdict.counts,
        issues: verdict.issues,
    })
}

fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn amount_of(v: &Value) -> Option<Amount> {
    match v {
        Value::Null => None,
        Value::String(s) if s.trim().is_empty() => None,
        Value::String(s) => Some(Amount::Text(s.clone())),
        _ => Some(Amount::Unreadable),
    }
}

/// What the iPhone sends. Every field is optional and a body that is not JSON is kept as it came.
pub fn from_iphone(body: &[u8]) -> PaymentIn {
    let raw = String::from_utf8_lossy(body).into_owned();
    let json = serde_json::from_slice::<Value>(body)
        .ok()
        .filter(Value::is_object);
    let v = json.unwrap_or(Value::Null);
    let field = |k: &str| v.get(k).and_then(text_of);
    let text = field("text");
    let source = match v.get("source").and_then(Value::as_str) {
        Some("wallet") => Source::Wallet,
        Some("notification") => Source::Notification,
        _ if v.is_null() => Source::Other,
        _ if text.is_some() => Source::Notification,
        _ => Source::Wallet,
    };
    let note = text.as_deref().map(notice::read).unwrap_or_default();
    let amount = v
        .get("amount")
        .and_then(amount_of)
        .or(note.amount.map(Amount::Text));
    let kind = field("kind")
        .and_then(|s| match s.trim().to_ascii_lowercase().as_str() {
            "purchase" => Some(Kind::Purchase),
            "income" => Some(Kind::Income),
            "payback" => Some(Kind::Payback),
            "refund" => Some(Kind::Refund),
            _ => None,
        })
        .or_else(|| note.refund.then_some(Kind::Refund));
    let category = field("category").and_then(|s| Category::parse(&s.trim().to_ascii_lowercase()));
    let account_name = field("account").map(|s| s.trim().to_string());
    PaymentIn {
        source,
        external_id: field("id"),
        content: raw.clone(),
        occurred_at: field("occurred_at"),
        merchant: field("merchant").or(note.merchant),
        amount,
        currency: None,
        eur_cents: None,
        card: field("card").or(note.card),
        account_name,
        kind,
        category,
        raw,
        item: 1,
        purchase: None,
        mine: None,
    }
}
