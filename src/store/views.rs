//! Payments as the web app and the agents see them.
use super::*;
use crate::domain::*;
use crate::time;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const PAGE: usize = 50;

#[derive(Serialize)]
pub struct Receipt {
    source: Source,
    by: Agent,
    received_at: String,
    text: String,
}

#[derive(Serialize)]
pub struct Proposal {
    category: Category,
    by: Agent,
}

#[derive(Serialize)]
pub struct Original {
    id: i64,
    occurred_at: String,
    merchant: String,
    eur_cents: Option<i64>,
    sources: Vec<Source>,
}

#[derive(Serialize)]
pub struct Purchase {
    id: i64,
    occurred_at: String,
    merchant: String,
    eur_cents: Option<i64>,
}

#[derive(Serialize)]
pub struct Payment {
    pub id: i64,
    pub occurred_at: String,
    pub merchant: String,
    pub kind: Kind,
    pub amount_cents: Option<i64>,
    pub currency: String,
    pub eur_cents: Option<i64>,
    pub mine_cents: Option<i64>,
    /// What others have paid back of this purchase.
    pub back_cents: i64,
    /// What it adds to the spending, or would: the person's part, less what came back.
    pub own_cents: Option<i64>,
    /// Paybacks only: the purchase it lowers.
    pub purchase: Option<Purchase>,
    pub account_id: Option<i64>,
    pub card_last4: Option<String>,
    pub category: Option<Category>,
    pub proposal: Option<Proposal>,
    pub note: String,
    pub counts: bool,
    /// Left out because its card counts by the monthly bill.
    pub on_bill: bool,
    pub excluded: Option<Excluded>,
    pub issues: Vec<Issue>,
    pub duplicate_of: Option<Original>,
    pub receipts: Vec<Receipt>,
}

fn receipts(c: &Connection, payment: i64) -> Res<Vec<Receipt>> {
    let mut q = c.prepare_cached(
        "SELECT source,agent,received_at,text FROM receipts WHERE payment_id=? ORDER BY id",
    )?;
    let all = q
        .query_map([payment], |r| {
            let by = match r.get::<_, String>(1)?.as_str() {
                "iphone" => Agent::Iphone,
                "dot" => Agent::Dot,
                "fino" => Agent::Fino,
                _ => Agent::Person,
            };
            Ok(Receipt {
                source: Source::parse(&r.get::<_, String>(0)?).unwrap_or(Source::Other),
                by,
                received_at: r.get(2)?,
                text: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(all)
}

pub(super) fn views(c: &Connection, rows: &[Row]) -> Res<Vec<Payment>> {
    let mut originals: HashMap<i64, Row> = HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for p in rows {
        let v = p.verdict();
        let mut duplicate_of = None;
        if v.issues.contains(&Issue::Duplicate) {
            if let Some(of) = p.duplicate_of {
                let of = follow(c, of)?;
                if let std::collections::hash_map::Entry::Vacant(slot) = originals.entry(of) {
                    slot.insert(get(c, of)?.ok_or_else(Error::internal)?);
                }
                let o = &originals[&of];
                let mut sources: Vec<Source> = receipts(c, of)?.iter().map(|r| r.source).collect();
                sources.sort();
                sources.dedup();
                duplicate_of = Some(Original {
                    id: of,
                    occurred_at: o.occurred_at.clone(),
                    merchant: o.merchant.clone(),
                    eur_cents: o.eur_cents,
                    sources,
                });
            }
        }
        let purchase = match purchase_of(c, p)? {
            Some(of) => get(c, of)?.map(|o| Purchase {
                id: o.id,
                occurred_at: o.occurred_at,
                merchant: o.merchant,
                eur_cents: o.eur_cents,
            }),
            None => None,
        };
        out.push(Payment {
            id: p.id,
            occurred_at: p.occurred_at.clone(),
            merchant: p.merchant.clone(),
            kind: p.kind,
            amount_cents: p.amount_cents,
            currency: p.currency.clone(),
            eur_cents: p.eur_cents,
            mine_cents: p.mine_cents,
            back_cents: p.back_cents,
            own_cents: p.eur_cents.map(|_| v.own),
            purchase,
            account_id: p.account_id,
            card_last4: p.card_last4.clone(),
            category: p.category,
            proposal: p.proposal.map(|(category, by)| Proposal { category, by }),
            note: p.note.clone(),
            counts: v.counts,
            on_bill: p.on_bill,
            excluded: p.excluded(),
            issues: v.issues,
            duplicate_of,
            receipts: receipts(c, p.id)?,
        });
    }
    Ok(out)
}

#[derive(Deserialize, Default)]
pub struct Search {
    q: Option<String>,
    month: Option<String>,
    category: Option<String>,
    /// `in`: only money received; `out`: only purchases that count.
    flow: Option<String>,
    before: Option<String>,
}

#[derive(Serialize)]
pub struct Page {
    items: Vec<Payment>,
    next: Option<String>,
}

pub fn payments(c: &Connection, s: &Search) -> Res<Page> {
    let given = |v: &Option<String>| v.clone().filter(|v| !v.is_empty());
    let month = given(&s.month);
    if let Some(m) = &month {
        month_start(m)?;
    }
    let category = given(&s.category)
        .map(|k| Category::parse(&k).ok_or_else(|| Error::bad("Esa categoría no existe.")))
        .transpose()?;
    let flow = given(&s.flow);
    if flow.as_deref().is_some_and(|f| !["in", "out"].contains(&f)) {
        return Err(Error::bad("Ese filtro no existe."));
    }
    // The cursor is the last payment of the page before.
    let before = given(&s.before)
        .map(|b| {
            b.split_once('~')
                .and_then(|(at, id)| Some((at.to_string(), id.parse::<i64>().ok()?)))
                .ok_or_else(|| Error::bad("No se puede seguir desde ahí."))
        })
        .transpose()?;
    let q = normalize(s.q.as_deref().unwrap_or(""));
    let mut rows: Vec<Row> = listed(c)?
        .into_iter()
        .filter(|p| month.as_deref().is_none_or(|m| p.month() == m))
        .filter(|p| category.is_none_or(|k| p.category == Some(k)))
        .filter(|p| match flow.as_deref() {
            Some("in") => p.kind.received() || p.kind == Kind::Refund,
            Some(_) => p.kind == Kind::Purchase && p.verdict().counts,
            None => true,
        })
        .filter(|p| q.is_empty() || normalize(&format!("{} {}", p.merchant, p.note)).contains(&q))
        .filter(|p| {
            before
                .as_ref()
                .is_none_or(|(at, id)| (&p.occurred_at, p.id) < (at, *id))
        })
        .take(PAGE + 1)
        .collect();
    let more = rows.len() > PAGE;
    rows.truncate(PAGE);
    let next = more
        .then(|| rows.last().map(|p| format!("{}~{}", p.occurred_at, p.id)))
        .flatten();
    Ok(Page {
        items: views(c, &rows)?,
        next,
    })
}

/// One payment, under the same rules as the list.
pub fn payment(c: &Connection, id: i64) -> Res<Payment> {
    views(c, &[shown(c, id)?])?
        .pop()
        .ok_or_else(Error::internal)
}

pub fn review(c: &Connection) -> Res<Vec<Payment>> {
    let rows: Vec<Row> = listed(c)?
        .into_iter()
        .filter(|p| !p.verdict().issues.is_empty())
        .collect();
    views(c, &rows)
}

/// What an agent needs to compare: no notes and no received text.
#[derive(Serialize)]
pub struct Entry {
    id: i64,
    occurred_at: String,
    merchant: String,
    kind: Kind,
    amount_cents: Option<i64>,
    currency: String,
    eur_cents: Option<i64>,
    /// What others have already paid back of this purchase.
    back_cents: i64,
    /// Paybacks only: the purchase it lowers.
    purchase_id: Option<i64>,
    card_last4: Option<String>,
    counts: bool,
    /// Left out because its card counts by the monthly bill.
    on_bill: bool,
    issues: Vec<Issue>,
    excluded: Option<Excluded>,
    deleted: bool,
    sources: Vec<String>,
    email_ids: Vec<String>,
}

pub fn between(c: &Connection, from: &str, to: &str) -> Res<Vec<Entry>> {
    let day = |d: &str| {
        time::exact_day(d)
            .map(|(days, _)| days)
            .ok_or_else(|| Error::bad("Las fechas se escriben como 2026-12-22."))
    };
    let (first, last) = (day(from)?, day(to)?);
    if !(0..31).contains(&(last - first)) {
        return Err(Error::bad("El rango va de «desde» a «hasta», con 31 días como máximo. Pide varios rangos si necesitas más."));
    }
    let mut rows = select(c, "WHERE merged_into IS NULL AND substr(occurred_at,1,10) BETWEEN ?1 AND ?2 ORDER BY occurred_at DESC, id DESC", [from, to])?;
    rows.retain(|p| !p.hidden());
    rows.into_iter()
        .map(|p| {
            let v = p.verdict();
            let origins = origins(c, p.id)?;
            let mut sources: Vec<String> = origins.iter().map(|r| r.0.clone()).collect();
            let mut email_ids: Vec<String> = origins
                .into_iter()
                .filter(|r| r.0 == "email")
                .filter_map(|r| r.2)
                .collect();
            for list in [&mut sources, &mut email_ids] {
                list.sort();
                list.dedup();
            }
            let excluded = p.excluded();
            let purchase_id = purchase_of(c, &p)?;
            Ok(Entry {
                id: p.id,
                occurred_at: p.occurred_at,
                merchant: p.merchant,
                kind: p.kind,
                amount_cents: p.amount_cents,
                currency: p.currency,
                eur_cents: p.eur_cents,
                back_cents: p.back_cents,
                purchase_id,
                card_last4: p.card_last4,
                counts: v.counts,
                on_bill: p.on_bill,
                issues: v.issues,
                excluded,
                deleted: p.deleted,
                sources,
                email_ids,
            })
        })
        .collect()
}

pub fn movements(c: &Connection, account: i64, month: &str) -> Res<Vec<Payment>> {
    use rusqlite::{params, OptionalExtension};

    month_start(month)?;
    let money = c
        .query_row(
            "SELECT quote IS NULL FROM accounts WHERE id=?",
            [account],
            |r| r.get::<_, bool>(0),
        )
        .optional()?;
    match money {
        None => return Err(Error::missing("Esa cuenta no existe.")),
        Some(false) => return Err(Error::bad("Elige una cuenta de dinero.")),
        Some(true) => {}
    }
    let mut rows = select(
        c,
        &format!(
            "WHERE occurred_at LIKE ?2 AND deleted=0 AND merged_into IS NULL AND COALESCE(account_id,{CARD_ACCOUNT})=?1
                  ORDER BY occurred_at DESC,id DESC"
        ),
        params![account, format!("{month}-%")],
    )?;
    rows.retain(|p| !p.hidden());
    views(c, &rows)
}
