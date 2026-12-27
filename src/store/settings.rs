//! The settings screen: cards and rules.
use super::*;
use crate::domain::*;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};

pub fn settings(c: &Connection) -> Res<(Vec<Card>, Vec<Rule>)> {
    let mut q = c.prepare("SELECT id,merchant,category FROM rules ORDER BY normalized")?;
    let rules = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter_map(|(id, merchant, k)| {
            Some(Rule {
                id,
                merchant,
                category: Category::parse(&k)?,
            })
        })
        .collect();
    Ok((cards(c)?, rules))
}

pub fn save_cards(c: &mut Connection, list: &[Card]) -> Res<()> {
    let mut seen = HashSet::new();
    let ok = list.len() <= 30
        && list.iter().all(|k| {
            four_digits(&k.last4)
                && seen.insert(&k.last4)
                && !k.name.trim().is_empty()
                && k.name.chars().count() <= 60
                && ["debit", "credit"].contains(&k.kind.as_str())
        });
    if !ok {
        return Err(Error::bad(
            "Revisa las tarjetas: cuatro cifras sin repetir, un nombre y débito o crédito.",
        ));
    }
    let mut usual = list.iter().filter(|k| k.is_default == Some(true));
    let default = usual.next().map(|k| &k.last4);
    if usual.next().is_some() {
        return Err(Error::bad("Solo una tarjeta puede ser la de por defecto."));
    }
    let tx = write(c)?;
    let old: HashMap<_, _> = cards(&tx)?
        .into_iter()
        .map(|k| (k.last4.clone(), k))
        .collect();
    let mut aliases = HashMap::new();
    for k in list {
        let existing = old.get(&k.last4);
        let terms = k
            .aliases
            .as_deref()
            .or_else(|| existing.and_then(|k| k.aliases.as_deref()))
            .unwrap_or_default();
        if terms.len() > 30
            || terms.iter().any(|d| {
                !four_digits(d) || seen.contains(d) || aliases.insert(d, &k.last4).is_some()
            })
        {
            return Err(Error::bad(
                "Las otras terminaciones son cuatro cifras únicas.",
            ));
        }
        let archived = k
            .archived
            .or_else(|| existing.and_then(|k| k.archived))
            .unwrap_or(false);
        if archived
            && k.is_default == Some(true)
            && !existing.is_some_and(|k| k.is_default == Some(true))
        {
            return Err(Error::bad(
                "Una tarjeta caducada no puede ser la predeterminada.",
            ));
        }
    }
    // Capture links before replacing them. NULL is also a historical assignment.
    tx.execute(
        "INSERT OR IGNORE INTO payment_routes
         SELECT payments.id,card_accounts.account_id,0 FROM payments
         LEFT JOIN card_accounts ON card_accounts.last4=payments.card_last4
         WHERE card_last4 IN (SELECT last4 FROM cards UNION SELECT last4 FROM card_accounts)",
        [],
    )?;
    if list.is_empty() {
        tx.execute("DELETE FROM default_card", [])?;
    } else if list.iter().any(|k| k.is_default.is_some()) {
        tx.execute("INSERT OR REPLACE INTO default_card VALUES(1,?)", [default])?;
    }
    tx.execute("DELETE FROM cards", [])?;
    tx.execute("DELETE FROM card_aliases", [])?;
    tx.execute("DELETE FROM archived_cards", [])?;
    for k in list {
        tx.execute(
            "INSERT INTO cards VALUES(?,?,?)",
            params![k.last4, k.name.trim(), k.kind],
        )?;
        if k.archived
            .or_else(|| old.get(&k.last4).and_then(|k| k.archived))
            == Some(true)
        {
            tx.execute("INSERT INTO archived_cards VALUES(?)", [&k.last4])?;
        }
        match k.account_id {
            Some(Some(account)) => {
                let money: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=? AND quote IS NULL AND (closed IS NULL OR id=(SELECT account_id FROM card_accounts WHERE last4=?2)))",
                    params![account, k.last4],
                    |r| r.get(0),
                )?;
                if !money {
                    return Err(Error::bad(
                        "La tarjeta solo puede ir a una cuenta de dinero que exista.",
                    ));
                }
                tx.execute(
                    "INSERT INTO card_accounts VALUES(?,?) ON CONFLICT(last4) DO UPDATE SET account_id=excluded.account_id",
                    params![k.last4, account],
                )?;
            }
            Some(None) => {
                tx.execute("DELETE FROM card_accounts WHERE last4=?", [&k.last4])?;
            }
            None => {}
        }
        if k.kind == "debit" || k.by_bill == Some(false) {
            tx.execute("DELETE FROM card_bills WHERE last4=?", [&k.last4])?;
        } else if k.by_bill == Some(true) {
            tx.execute("INSERT OR IGNORE INTO card_bills VALUES(?)", [&k.last4])?;
        }
        include_old_payments(&tx, &k.last4, &k.last4)?;
    }
    for (alias, card) in aliases {
        tx.execute("INSERT INTO card_aliases VALUES(?,?)", params![alias, card])?;
        include_old_payments(&tx, alias, card)?;
    }
    // What was waiting to know the person's cards and was paid with another one.
    if !list.is_empty() {
        tx.execute("UPDATE payments SET untracked=1 WHERE untracked=2", [])?;
    }
    tx.commit()?;
    Ok(())
}

/// A newly identified card makes an older, previously untracked payment visible.
fn include_old_payments(c: &Connection, term: &str, card: &str) -> Res<()> {
    c.execute(
        "INSERT INTO payment_routes
         SELECT id,(SELECT account_id FROM card_accounts WHERE last4=?2),0
         FROM payments WHERE card_last4=?1 AND untracked<>0
         ON CONFLICT(payment_id) DO UPDATE SET card_account_id=excluded.card_account_id",
        params![term, card],
    )?;
    c.execute(
        "UPDATE payments SET untracked=0,card_last4=?2 WHERE card_last4=?1 AND untracked<>0",
        params![term, card],
    )?;
    Ok(())
}

pub fn save_rule(c: &mut Connection, merchant: &str, category: Category) -> Res<()> {
    if normalize(merchant).is_empty() || merchant.chars().count() > MAX_MERCHANT {
        return Err(Error::bad("Escribe el nombre del comercio."));
    }
    let tx = write(c)?;
    remember(&tx, merchant, category)?;
    tx.commit()?;
    Ok(())
}

pub fn delete_rule(c: &Connection, id: i64) -> Res<()> {
    match c.execute("DELETE FROM rules WHERE id=?", [id])? {
        0 => Err(Error::missing("Esa regla no existe.")),
        _ => Ok(()),
    }
}
