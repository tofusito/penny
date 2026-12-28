//! A payment as it is stored: reading, writing and the rules that look at several at once.
use super::*;
use crate::domain::*;
use crate::time;
use jiff::civil::{date, Date};
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};

/// What is known about the card of a payment. Stored in `untracked`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tracking {
    /// Configured, or no card at all.
    Followed = 0,
    /// Not one of the person's cards.
    Other = 1,
    /// It arrived while no card was configured: nobody can tell yet whose it is.
    Waiting = 2,
}

#[derive(Clone)]
pub(crate) struct Row {
    pub(super) id: i64,
    pub(crate) occurred_at: String,
    pub(crate) at_utc: Option<i64>,
    pub(super) merchant: String,
    pub(crate) kind: Kind,
    pub(super) amount_cents: Option<i64>,
    pub(super) currency: String,
    pub(crate) eur_cents: Option<i64>,
    pub(super) mine_cents: Option<i64>,
    pub(super) card_last4: Option<String>,
    pub(super) category: Option<Category>,
    pub(super) proposal: Option<(Category, Agent)>,
    pub(super) note: String,
    pub(super) manual: bool,
    pub(super) edited: bool,
    pub(super) card_answered: bool,
    pub(super) share: i64,
    pub(super) duplicate_of: Option<i64>,
    /// The payment it may repeat is one the person can see.
    duplicate_open: bool,
    pub(super) tracking: Tracking,
    pub(super) not_mine: bool,
    pub(super) deleted: bool,
    pub(super) merged_into: Option<i64>,
    /// The purchase that a payback lowers.
    pub(super) for_payment: Option<i64>,
    /// Explicit account for received money or a charge without a card.
    pub(crate) account_id: Option<i64>,
    pub(super) card_account_id: Option<i64>,
    pub(super) needs_account: bool,
    pub(super) back_cents: i64,
    purchase_open: bool,
    /// Paid with a card whose monthly bill is what counts.
    pub(super) on_bill: bool,
}

impl Row {
    pub(super) fn blank(kind: Kind, when: &When) -> Self {
        Row {
            id: 0,
            occurred_at: when.local.clone(),
            at_utc: when.utc,
            merchant: String::new(),
            kind,
            amount_cents: None,
            currency: "EUR".into(),
            eur_cents: None,
            mine_cents: None,
            card_last4: None,
            category: None,
            proposal: None,
            note: String::new(),
            manual: false,
            edited: false,
            card_answered: false,
            share: 0,
            duplicate_of: None,
            duplicate_open: false,
            tracking: Tracking::Followed,
            not_mine: false,
            deleted: false,
            merged_into: None,
            for_payment: None,
            account_id: None,
            card_account_id: None,
            needs_account: false,
            back_cents: 0,
            purchase_open: kind == Kind::Payback,
            on_bill: false,
        }
    }
    pub(crate) fn date(&self) -> Date {
        self.occurred_at
            .get(..10)
            .and_then(time::parse_date)
            .unwrap_or(date(1970, 1, 1))
    }
    pub(super) fn month(&self) -> &str {
        self.occurred_at.get(..7).unwrap_or_default()
    }
    pub(super) fn excluded(&self) -> Option<Excluded> {
        if self.not_mine {
            Some(Excluded::Person)
        } else if self.tracking == Tracking::Other {
            Some(Excluded::UntrackedCard)
        } else {
            None
        }
    }
    /// Somebody else's card, told by an automatic notice: kept, but shown nowhere.
    pub(super) fn hidden(&self) -> bool {
        self.tracking == Tracking::Other && !self.manual
    }
    pub(super) fn confirmed_cash(&self) -> bool {
        self.kind.sign() != 0
            && self.category != Some(Category::Credito)
            && self.card_answered
            && !self.needs_account
            && self.card_last4.is_none()
            && self.account_id.is_none()
    }
    pub(crate) fn verdict(&self) -> Verdict {
        let waiting = self.tracking == Tracking::Waiting;
        judge(&Facts {
            needs_account: self.needs_account,
            kind: self.kind,
            amount_cents: self.amount_cents,
            eur_cents: self.eur_cents,
            mine_cents: self.mine_cents,
            back_cents: self.back_cents,
            purchase_open: self.purchase_open,
            has_card: self.card_last4.is_some() && !waiting,
            manual: self.manual,
            card_answered: self.card_answered && !waiting,
            share_open: self.share == 1,
            duplicate_open: self.duplicate_open,
            has_category: self.category.is_some(),
            on_bill: self.on_bill,
            excluded: self.excluded(),
            deleted: self.deleted || self.merged_into.is_some(),
        })
    }
}

/// The columns up to version 4.
pub(super) const OLD_COLUMNS: &str = "id,occurred_at,at_utc,merchant,kind,amount_cents,currency,eur_cents,mine_cents,card_last4,category,\
proposal_category,proposal_by,note,manual,edited,card_answered,share,duplicate_of,untracked,not_mine,deleted,merged_into";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    let by: Option<String> = r.get(12)?;
    let proposal = r
        .get::<_, Option<String>>(11)?
        .as_deref()
        .and_then(Category::parse)
        .zip(by.map(|b| if b == "fino" { Agent::Fino } else { Agent::Dot }));
    Ok(Row {
        id: r.get(0)?,
        occurred_at: r.get(1)?,
        at_utc: r.get(2)?,
        merchant: r.get(3)?,
        kind: Kind::parse(&r.get::<_, String>(4)?).ok_or(rusqlite::Error::InvalidQuery)?,
        amount_cents: r.get(5)?,
        currency: r.get(6)?,
        eur_cents: r.get(7)?,
        mine_cents: r.get(8)?,
        card_last4: r.get(9)?,
        category: r
            .get::<_, Option<String>>(10)?
            .as_deref()
            .and_then(Category::parse),
        proposal,
        note: r.get(13)?,
        manual: r.get(14)?,
        edited: r.get(15)?,
        card_answered: r.get(16)?,
        share: r.get(17)?,
        duplicate_of: r.get(18)?,
        duplicate_open: false,
        tracking: match r.get::<_, i64>(19)? {
            0 => Tracking::Followed,
            2 => Tracking::Waiting,
            _ => Tracking::Other,
        },
        not_mine: r.get(20)?,
        deleted: r.get(21)?,
        merged_into: r.get(22)?,
        for_payment: r.get(23)?,
        account_id: r.get(24)?,
        card_account_id: r.get(25)?,
        needs_account: r.get(26)?,
        back_cents: 0,
        purchase_open: false,
        on_bill: false,
    })
}

// A saved NULL means the card was unlinked at the time. Fall back only for legacy payments.
pub(crate) const CARD_ACCOUNT: &str = "CASE
    WHEN EXISTS(SELECT 1 FROM payment_routes WHERE payment_id=payments.id)
    THEN (SELECT card_account_id FROM payment_routes WHERE payment_id=payments.id)
    ELSE (SELECT account_id FROM card_accounts WHERE last4=payments.card_last4) END";

pub(crate) fn select(c: &Connection, filter: &str, p: impl rusqlite::Params) -> Res<Vec<Row>> {
    let mut q = c.prepare(&format!(
        "SELECT {OLD_COLUMNS},for_payment,account_id,{CARD_ACCOUNT},
           COALESCE((SELECT needs_account FROM payment_routes WHERE payment_id=payments.id),0)
           FROM payments {filter}"
    ))?;
    let mut rows: Vec<Row> = q.query_map(p, row)?.collect::<Result<_, _>>()?;
    let bills = billed(c)?;
    for p in &mut rows {
        // The bill itself counts, whatever card it says.
        p.on_bill = p.kind.sign() != 0
            && p.category != Some(Category::Credito)
            && p.card_last4.as_ref().is_some_and(|k| bills.contains(k));
        if let Some(of) = p.duplicate_of {
            // Asking about a payment that is not shown would show it.
            p.duplicate_open = c.query_row(
                "SELECT untracked<>1 OR manual FROM payments WHERE id=?",
                [follow(c, of)?],
                |r| r.get(0),
            )?;
        }
        if p.kind == Kind::Payback {
            p.purchase_open = purchase_of(c, p)?.is_none();
        }
    }
    if rows.iter().any(|p| p.kind == Kind::Purchase) {
        let back = paid_back(c)?;
        for p in rows.iter_mut().filter(|p| p.kind == Kind::Purchase) {
            p.back_cents = back.get(&p.id).copied().unwrap_or(0);
        }
    }
    Ok(rows)
}

/// The credit cards that count by their monthly bill.
pub(super) fn billed(c: &Connection) -> Res<HashSet<String>> {
    let mut q = c.prepare_cached("SELECT last4 FROM card_bills")?;
    let all = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(all)
}

/// The purchase a payback lowers, while it is still there.
pub(super) fn purchase_of(c: &Connection, p: &Row) -> Res<Option<i64>> {
    let Some(id) = p.for_payment else {
        return Ok(None);
    };
    let id = follow(c, id)?;
    let there: bool = c.query_row(
        "SELECT kind='purchase' AND deleted=0 FROM payments WHERE id=?",
        [id],
        |r| r.get(0),
    )?;
    Ok(there.then_some(id))
}

/// What each purchase has got back. A payback that still asks something, or is excluded, lowers nothing.
fn paid_back(c: &Connection) -> Res<HashMap<i64, i64>> {
    let mut back = HashMap::new();
    for p in select(
        c,
        "WHERE kind='payback' AND for_payment IS NOT NULL AND deleted=0 AND merged_into IS NULL",
        [],
    )? {
        if let Some(purchase) = purchase_of(c, &p)? {
            *back.entry(purchase).or_default() += p.verdict().received;
        }
    }
    Ok(back)
}

/// A payback can only lower a purchase that is there, and by no more than is left of it.
pub(super) fn check_purchase(c: &Connection, p: &Row) -> Res<()> {
    let Some(id) = p.for_payment else {
        return Ok(());
    };
    let gone = || Error::bad("Esa compra ya no existe.");
    get(c, id)?.ok_or_else(gone)?;
    let of = get(c, follow(c, id)?)?.ok_or_else(gone)?;
    if of.id == p.id || of.kind != Kind::Purchase || of.deleted || of.hidden() {
        return Err(gone());
    }
    let Some(eur) = of.eur_cents else {
        return Err(Error::bad("A esa compra le falta el importe en euros."));
    };
    let before = get(c, p.id)?;
    let already = before
        .filter(|b| b.kind == Kind::Payback && b.for_payment == p.for_payment)
        .map_or(0, |b| b.verdict().received);
    if p.eur_cents.unwrap_or(0) > eur - (of.back_cents - already) {
        return Err(Error::bad(
            "Te devuelven más de lo que queda de esa compra. Revisa el importe o elige otra.",
        ));
    }
    Ok(())
}

pub(super) fn get(c: &Connection, id: i64) -> Res<Option<Row>> {
    Ok(select(c, "WHERE id=?", [id])?.pop())
}

/// A payment that the person can still act on.
pub(super) fn live(c: &Connection, id: i64) -> Res<Row> {
    get(c, id)?
        .filter(|p| !p.deleted && p.merged_into.is_none())
        .ok_or_else(|| Error::missing("Ese pago no existe."))
}

/// A live payment that the app shows: not one from a card that is not followed.
pub(super) fn shown(c: &Connection, id: i64) -> Res<Row> {
    let p = live(c, id)?;
    if p.hidden() {
        return Err(Error::missing("Ese pago no existe."));
    }
    Ok(p)
}

/// Every payment still shown, newest first.
pub(super) fn listed(c: &Connection) -> Res<Vec<Row>> {
    let mut all = select(
        c,
        "WHERE deleted=0 AND merged_into IS NULL ORDER BY occurred_at DESC, id DESC",
        [],
    )?;
    all.retain(|p| !p.hidden());
    Ok(all)
}

/// Where a payment ended up after being joined with others.
pub(super) fn follow(c: &Connection, mut id: i64) -> Res<i64> {
    while let Some(next) =
        c.query_row("SELECT merged_into FROM payments WHERE id=?", [id], |r| {
            r.get::<_, Option<i64>>(0)
        })?
    {
        id = next;
    }
    Ok(id)
}

pub(super) fn insert(c: &Connection, p: &Row) -> Res<i64> {
    c.execute(
        "INSERT INTO payments(occurred_at,merchant,kind,currency) VALUES(?,?,?,?)",
        params![p.occurred_at, p.merchant, p.kind.as_str(), p.currency],
    )?;
    let id = c.last_insert_rowid();
    save(c, &Row { id, ..p.clone() })?;
    Ok(id)
}

pub(super) fn save(c: &Connection, p: &Row) -> Res<()> {
    c.execute(
        "UPDATE payments SET occurred_at=?2,at_utc=?3,merchant=?4,kind=?5,amount_cents=?6,currency=?7,eur_cents=?8,mine_cents=?9,
         card_last4=?10,category=?11,proposal_category=?12,proposal_by=?13,note=?14,manual=?15,edited=?16,card_answered=?17,share=?18,
         duplicate_of=?19,untracked=?20,not_mine=?21,deleted=?22,merged_into=?23,for_payment=?24,account_id=?25 WHERE id=?1",
        params![
            p.id, p.occurred_at, p.at_utc, p.merchant, p.kind.as_str(), p.amount_cents, p.currency, p.eur_cents, p.mine_cents, p.card_last4,
            p.category.map(Category::as_str), p.proposal.map(|x| x.0.as_str()), p.proposal.map(|x| x.1.as_str()), p.note, p.manual,
            p.edited, p.card_answered, p.share, p.duplicate_of, p.tracking as i64, p.not_mine, p.deleted, p.merged_into,
            p.for_payment, p.account_id
        ],
    )?;
    c.execute(
        "INSERT INTO payment_routes VALUES(?,?,?) ON CONFLICT(payment_id) DO UPDATE
         SET card_account_id=excluded.card_account_id, needs_account=excluded.needs_account",
        params![p.id, p.card_account_id, p.needs_account],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn add_receipt(
    c: &Connection,
    payment: i64,
    source: Source,
    external_id: Option<&str>,
    content: &str,
    by: Agent,
    now: Now,
    text: &str,
    email: Option<&EmailKeys>,
) -> Res<()> {
    c.execute(
        "INSERT INTO receipts(payment_id,source,external_id,content,email_key,facts,agent,received_at,text) VALUES(?,?,?,?,?,?,?,?,?)",
        params![payment, source.as_str(), external_id, content, email.map(|e| &e.key), email.map(|e| &e.facts), by.as_str(), now.stamp(), text],
    )?;
    Ok(())
}
