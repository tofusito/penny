//! What the person decides: writing, editing, deleting and answering what is under review.
use super::*;
use crate::domain::*;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::Value;

const MAX_NOTE: usize = 1000;

#[derive(Deserialize)]
pub struct PaymentEdit {
    pub occurred_at: String,
    pub merchant: String,
    pub kind: Kind,
    pub amount_cents: i64,
    pub currency: String,
    pub eur_cents: Option<i64>,
    pub mine_cents: Option<i64>,
    pub card_last4: Option<String>,
    pub category: Option<Category>,
    pub note: String,
    #[serde(default)]
    pub remember: bool,
    /// Paybacks only: the purchase it lowers.
    #[serde(default)]
    pub purchase_id: Option<i64>,
    /// An explicit account for received money or a charge without a card.
    #[serde(default, deserialize_with = "present")]
    pub account_id: Option<Option<i64>>,
}

fn positive(n: i64) -> Res<i64> {
    if n > 0 && n <= MAX_CENTS {
        Ok(n)
    } else {
        Err(Error::bad("El importe tiene que ser mayor que cero."))
    }
}

/// The amount in euros that follows from what the person typed.
fn euros_of(amount: i64, currency: &str, eur: Option<i64>) -> Res<Option<i64>> {
    positive(amount)?;
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(Error::bad(
            "La moneda se escribe con tres letras, como EUR.",
        ));
    }
    let eur = eur.map(positive).transpose()?;
    match (currency, eur) {
        ("EUR", Some(e)) if e != amount => Err(Error::bad(
            "En euros, los dos importes tienen que coincidir.",
        )),
        ("EUR", _) => Ok(Some(amount)),
        _ => Ok(eur),
    }
}

fn check_mine(mine: Option<i64>, eur: Option<i64>) -> Res<()> {
    match (mine, eur) {
        (None, _) => Ok(()),
        (Some(m), Some(e)) if (0..=e).contains(&m) => Ok(()),
        _ => Err(Error::bad("Tu parte no puede pasar del total en euros.")),
    }
}

/// Applies the person's full form over a payment. It answers everything the form shows.
fn apply(c: &Connection, p: &mut Row, e: &PaymentEdit) -> Res<()> {
    let when = When::parse(&e.occurred_at).ok_or_else(|| Error::bad("La fecha no es válida."))?;
    if e.merchant.chars().count() > MAX_MERCHANT || e.note.chars().count() > MAX_NOTE {
        return Err(Error::bad("El comercio o la nota son demasiado largos."));
    }
    let eur = euros_of(e.amount_cents, &e.currency, e.eur_cents)?;
    check_mine(e.mine_cents, eur)?;
    if e.card_last4.as_deref().is_some_and(|d| !four_digits(d)) {
        return Err(Error::bad("La tarjeta son sus cuatro últimas cifras."));
    }
    // A time that the form sends back unchanged keeps its exact instant.
    if when.local != p.occurred_at {
        (p.occurred_at, p.at_utc) = (when.local, when.utc);
    }
    // Removing a card only affects new payments: only a changed card is looked up again.
    if e.card_last4 != p.card_last4 || p.id == 0 || p.needs_account {
        p.card_account_id = match e.card_last4.as_deref() {
            Some(d) => {
                if archived(c, d)? {
                    return Err(Error::bad("Esa tarjeta está caducada."));
                }
                current_card_account(c, d)?
            }
            None => None,
        };
        p.tracking = match &e.card_last4 {
            Some(d) if p.manual && !configured(c, d)? => Tracking::Other,
            Some(d) if !p.manual => tracking(c, d)?,
            _ => Tracking::Followed,
        };
    }
    p.merchant = e.merchant.trim().to_string();
    p.kind = e.kind;
    p.amount_cents = Some(e.amount_cents);
    p.currency.clone_from(&e.currency);
    p.eur_cents = eur;
    p.mine_cents = e.mine_cents;
    p.card_last4.clone_from(&e.card_last4);
    p.category = e.category;
    if e.category.is_some() {
        p.proposal = None;
    }
    p.note = e.note.trim().to_string();
    if e.kind.received() {
        (p.card_last4, p.category, p.proposal, p.mine_cents) = (None, None, None, None);
        p.tracking = Tracking::Followed;
        p.card_account_id = None;
    }
    p.for_payment = e.purchase_id.filter(|_| e.kind == Kind::Payback);
    if e.kind == Kind::Payback && p.for_payment.is_none() {
        return Err(Error::bad("Elige qué compra te están pagando."));
    }
    check_purchase(c, p)?;
    // With a card, the card already says which account it is.
    let account = if e.kind.received() || (e.kind.sign() != 0 && p.card_last4.is_none()) {
        e.account_id.unwrap_or(p.account_id)
    } else {
        None
    };
    if let Some(id) = account.filter(|_| account != p.account_id) {
        open_money_account(c, id)?;
    }
    p.account_id = account;
    p.needs_account = false;
    (p.edited, p.card_answered, p.share) = (true, true, 2);
    Ok(())
}

pub fn create(c: &mut Connection, now: Now, e: &PaymentEdit) -> Res<i64> {
    let tx = write(c)?;
    let mut p = Row::blank(e.kind, &When::day(now.today));
    p.manual = true;
    apply(&tx, &mut p, e)?;
    p.id = insert(&tx, &p)?;
    add_receipt(
        &tx,
        p.id,
        Source::Manual,
        None,
        "",
        Agent::Person,
        now,
        "",
        None,
    )?;
    if let (true, Some(k)) = (e.remember, e.category) {
        remember(&tx, &p.merchant, k)?;
    }
    tx.commit()?;
    Ok(p.id)
}

pub fn update(c: &mut Connection, id: i64, e: &PaymentEdit) -> Res<()> {
    let tx = write(c)?;
    let mut p = live(&tx, id)?;
    apply(&tx, &mut p, e)?;
    save(&tx, &p)?;
    if let (true, Some(k)) = (e.remember, e.category) {
        remember(&tx, &p.merchant, k)?;
    }
    tx.commit()?;
    Ok(())
}

/// Deleting is soft, so a retry from the source does not bring the payment back.
/// `paybacks`: what others paid back of this purchase goes too. Answers which ones went, to undo exactly that.
pub fn delete(c: &mut Connection, id: i64, paybacks: bool) -> Res<Vec<i64>> {
    let tx = write(c)?;
    flag(&tx, id, true)?;
    let mut gone = Vec::new();
    if paybacks {
        for p in select(&tx, "WHERE deleted=0 AND merged_into IS NULL", [])? {
            if pays_back(&tx, &p, id)? {
                flag(&tx, p.id, true)?;
                gone.push(p.id);
            }
        }
    }
    tx.commit()?;
    Ok(gone)
}

/// Undoes `delete`, with the paybacks that went along.
pub fn restore(c: &mut Connection, id: i64, paybacks: &[i64]) -> Res<()> {
    let tx = write(c)?;
    flag(&tx, id, false)?;
    for &back in paybacks {
        let p = get(&tx, back)?.ok_or_else(|| Error::missing("Ese pago no existe."))?;
        if !pays_back(&tx, &p, id)? {
            return Err(Error::bad("Ese cobro no es de esa compra."));
        }
        flag(&tx, back, false)?;
    }
    tx.commit()?;
    Ok(())
}

fn flag(c: &Connection, id: i64, deleted: bool) -> Res<()> {
    let mut p = get(c, id)?
        .filter(|p| p.merged_into.is_none())
        .ok_or_else(|| Error::missing("Ese pago no existe."))?;
    p.deleted = deleted;
    save(c, &p)
}

/// Whether it names this purchase, deleted or not.
fn pays_back(c: &Connection, p: &Row, purchase: i64) -> Res<bool> {
    Ok(match p.for_payment {
        Some(of) if p.kind == Kind::Payback => follow(c, of)? == purchase,
        _ => false,
    })
}

/// Takes back "not mine": the payment counts again, or waits for what it still had open.
pub fn set_mine(c: &mut Connection, id: i64) -> Res<()> {
    let tx = write(c)?;
    let mut p = shown(&tx, id)?;
    p.not_mine = false;
    save(&tx, &p)?;
    tx.commit()?;
    Ok(())
}

pub enum Resolution {
    Same,
    Different,
    Category(Category, bool),
    Amount(i64, String, Option<i64>),
    Fx(i64),
    Card(Option<String>),
    Account(i64),
    Share(Option<i64>),
    /// The purchase it was for. None: it was for none, so it is income.
    Purchase(Option<i64>),
    NotMine(Issue),
}

impl Resolution {
    pub fn read(v: &Value) -> Res<Self> {
        let no = || Error::bad("Esa respuesta no vale.");
        let issue = v["issue"].as_str().and_then(Issue::parse).ok_or_else(no)?;
        match v.get("action").and_then(Value::as_str) {
            Some("not_mine") => return Ok(Resolution::NotMine(issue)),
            Some("same") if issue == Issue::Duplicate => return Ok(Resolution::Same),
            Some("different") if issue == Issue::Duplicate => return Ok(Resolution::Different),
            Some(_) => return Err(no()),
            None => {}
        }
        // A field that must be present, even when it is null.
        let optional_number = |k: &str| match v.get(k) {
            Some(Value::Null) => Ok(None),
            Some(n) => n.as_i64().map(Some).ok_or_else(no),
            None => Err(no()),
        };
        Ok(match issue {
            Issue::Category => Resolution::Category(
                v["category"]
                    .as_str()
                    .and_then(Category::parse)
                    .ok_or_else(no)?,
                v["remember"].as_bool().ok_or_else(no)?,
            ),
            Issue::Amount => Resolution::Amount(
                v["amount_cents"].as_i64().ok_or_else(no)?,
                v["currency"].as_str().ok_or_else(no)?.into(),
                optional_number("eur_cents")?,
            ),
            Issue::Fx => Resolution::Fx(v["eur_cents"].as_i64().ok_or_else(no)?),
            Issue::Card if v.get("account_id").is_some() && v.get("card_last4").is_none() => {
                Resolution::Account(v["account_id"].as_i64().ok_or_else(no)?)
            }
            Issue::Card if v.get("account_id").is_some() => return Err(no()),
            Issue::Card => Resolution::Card(match v.get("card_last4") {
                Some(Value::Null) => None,
                Some(Value::String(s)) if four_digits(s) => Some(s.clone()),
                _ => return Err(no()),
            }),
            Issue::Share => Resolution::Share(optional_number("mine_cents")?),
            Issue::Purchase => Resolution::Purchase(optional_number("purchase_id")?),
            Issue::Duplicate => return Err(no()),
        })
    }
    fn issue(&self) -> Issue {
        match self {
            Resolution::Same | Resolution::Different => Issue::Duplicate,
            Resolution::Category(..) => Issue::Category,
            Resolution::Amount(..) => Issue::Amount,
            Resolution::Fx(_) => Issue::Fx,
            Resolution::Card(_) | Resolution::Account(_) => Issue::Card,
            Resolution::Share(_) => Issue::Share,
            Resolution::Purchase(_) => Issue::Purchase,
            Resolution::NotMine(i) => *i,
        }
    }
}

pub fn resolve(c: &mut Connection, id: i64, r: &Resolution) -> Res<()> {
    let tx = write(c)?;
    let mut p = get(&tx, id)?
        .filter(|p| !p.deleted)
        .ok_or_else(|| Error::missing("Ese pago no existe."))?;
    if p.merged_into.is_some() || !p.verdict().issues.contains(&r.issue()) {
        return Err(Error::conflict("Eso ya está resuelto."));
    }
    match r {
        Resolution::Same => {
            let target = follow(&tx, p.duplicate_of.ok_or_else(Error::internal)?)?;
            let mut into = get(&tx, target)?.ok_or_else(Error::internal)?;
            if into.id == p.id {
                return Err(Error::conflict("Eso ya está resuelto."));
            }
            fill(&tx, &mut into, &p)?;
            if into.duplicate_of == Some(p.id) {
                into.duplicate_of = None;
            }
            save(&tx, &into)?;
            tx.execute(
                "UPDATE receipts SET payment_id=? WHERE payment_id=?",
                [into.id, p.id],
            )?;
            (p.merged_into, p.duplicate_of) = (Some(into.id), None);
        }
        Resolution::Different => p.duplicate_of = None,
        Resolution::Category(k, keep) => {
            (p.category, p.proposal) = (Some(*k), None);
            save(&tx, &p)?;
            if *keep {
                remember(&tx, &p.merchant, *k)?;
            }
        }
        Resolution::Amount(amount, currency, eur) => {
            p.eur_cents = euros_of(*amount, currency, *eur)?;
            p.amount_cents = Some(*amount);
            p.currency.clone_from(currency);
        }
        Resolution::Fx(eur) => p.eur_cents = Some(positive(*eur)?),
        Resolution::Card(card) => {
            p.card_answered = true;
            p.tracking = match card {
                Some(d) => tracking(&tx, d)?,
                None => Tracking::Followed,
            };
            p.needs_account = false;
            p.account_id = None;
            p.card_account_id = match card.as_deref() {
                Some(d) if archived(&tx, d)? => {
                    return Err(Error::bad("Esa tarjeta está caducada."))
                }
                Some(d) => current_card_account(&tx, d)?,
                None => None,
            };
            p.card_last4.clone_from(card);
        }
        Resolution::Account(account) => {
            open_money_account(&tx, *account)?;
            p.account_id = Some(*account);
            p.card_last4 = None;
            p.card_account_id = None;
            p.tracking = Tracking::Followed;
            p.card_answered = true;
            p.needs_account = false;
        }
        Resolution::Share(mine) => {
            check_mine(*mine, p.eur_cents)?;
            (p.mine_cents, p.share) = (*mine, 2);
        }
        Resolution::Purchase(of) => {
            p.for_payment = *of;
            if of.is_none() {
                p.kind = Kind::Income;
            }
            check_purchase(&tx, &p)?;
        }
        Resolution::NotMine(_) => p.not_mine = true,
    }
    save(&tx, &p)?;
    tx.commit()?;
    Ok(())
}

/// An agent's suggestion. The person decides with one tap.
pub fn propose(c: &mut Connection, id: i64, category: Category, by: Agent) -> Res<()> {
    let tx = write(c)?;
    let mut p = live(&tx, id)?;
    if !p.verdict().issues.contains(&Issue::Category) {
        return Err(Error::conflict("Ese pago no está esperando categoría."));
    }
    p.proposal = Some((category, by));
    save(&tx, &p)?;
    tx.commit()?;
    Ok(())
}
