//! The configured cards and the category rules.
use super::*;
use crate::domain::*;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
pub struct Card {
    pub last4: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Money account its payments come out of. Absent keeps the link; `null` removes it.
    #[serde(default, deserialize_with = "present")]
    pub account_id: Option<Option<i64>>,
    /// Its monthly bill counts instead of each purchase. Absent keeps what was chosen.
    #[serde(default)]
    pub by_bill: Option<bool>,
    /// Already chosen when the person writes a payment down or reviews one. Sent on no card, it is cash.
    /// Absent on every card keeps what was chosen.
    #[serde(default, rename = "default")]
    pub is_default: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
}

/// Tells a field sent as `null` from one that was not sent.
pub(super) fn present<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Option<i64>>, D::Error> {
    Option::<i64>::deserialize(d).map(Some)
}

#[derive(Serialize)]
pub struct Rule {
    pub id: i64,
    pub merchant: String,
    pub category: Category,
}

pub(super) fn cards(c: &Connection) -> Res<Vec<Card>> {
    let mut q = c.prepare(
        "SELECT last4,name,type,account_id,last4 IN (SELECT last4 FROM card_bills),last4 IN (SELECT last4 FROM archived_cards) FROM cards LEFT JOIN card_accounts USING(last4) ORDER BY cards.rowid",
    )?;
    let mut all = q
        .query_map([], |r| {
            Ok(Card {
                last4: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                account_id: Some(r.get(3)?),
                by_bill: Some(r.get(4)?),
                is_default: Some(false),
                aliases: None,
                archived: Some(r.get(5)?),
            })
        })?
        .collect::<Result<Vec<Card>, _>>()?;
    let mut aliases = c.prepare("SELECT alias FROM card_aliases WHERE last4=? ORDER BY alias")?;
    for k in &mut all {
        let terms = aliases
            .query_map([&k.last4], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        k.aliases = Some(terms);
    }
    let chosen: Option<Option<String>> = c
        .query_row("SELECT last4 FROM default_card", [], |r| r.get(0))
        .optional()?;
    let usual = match chosen {
        Some(last4) => all
            .iter_mut()
            .find(|k| Some(&k.last4) == last4.as_ref() && k.archived != Some(true)),
        None => all.iter_mut().find(|k| k.archived != Some(true)),
    };
    if let Some(card) = usual {
        card.is_default = Some(true);
    }
    Ok(all)
}

pub(super) fn configured(c: &Connection, last4: &str) -> Res<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM cards WHERE last4=?)",
        [last4],
        |r| r.get(0),
    )?)
}

/// Whose card an automatic notice names. Without any card configured there is nothing to compare with.
pub(super) fn tracking(c: &Connection, last4: &str) -> Res<Tracking> {
    Ok(if configured(c, last4)? {
        Tracking::Followed
    } else if cards(c)?.is_empty() {
        Tracking::Waiting
    } else {
        Tracking::Other
    })
}

pub(crate) fn four_digits(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit())
}

/// `1111`, `•••• 1111`, `Visa 1111` or the name of a configured card. Anything else is unknown.
pub(super) fn card_of(c: &Connection, text: &str) -> Res<Option<String>> {
    let name = normalize(text);
    if !name.is_empty() {
        if let Some(card) = cards(c)?.into_iter().find(|k| normalize(&k.name) == name) {
            return Ok(Some(card.last4));
        }
    }
    let text = text.trim();
    let start = text.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
    let term = &text[start..];
    if !four_digits(term) {
        return Ok(None);
    }
    let canonical = c
        .query_row(
            "SELECT last4 FROM card_aliases WHERE alias=?",
            [term],
            |r| r.get(0),
        )
        .optional()?;
    Ok(Some(canonical.unwrap_or_else(|| term.to_string())))
}

pub(super) fn archived(c: &Connection, last4: &str) -> Res<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM archived_cards WHERE last4=?)",
        [last4],
        |r| r.get(0),
    )?)
}

pub(super) fn current_card_account(c: &Connection, last4: &str) -> Res<Option<i64>> {
    Ok(c.query_row(
        "SELECT account_id FROM card_accounts JOIN cards USING(last4) JOIN accounts ON id=account_id
         WHERE last4=? AND closed IS NULL AND last4 NOT IN (SELECT last4 FROM archived_cards)",
        [last4],
        |r| r.get(0),
    ).optional()?)
}

pub(super) fn rule_for(c: &Connection, merchant: &str) -> Res<Option<Category>> {
    let key = normalize(merchant);
    if key.is_empty() {
        return Ok(None);
    }
    let found: Option<String> = c
        .query_row(
            "SELECT category FROM rules WHERE normalized=?",
            [key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(found.as_deref().and_then(Category::parse))
}

/// Writes the rule and classifies what that merchant still had open. Classified payments are not touched.
pub(super) fn remember(c: &Connection, merchant: &str, category: Category) -> Res<()> {
    let key = normalize(merchant);
    if key.is_empty() {
        return Ok(());
    }
    c.execute(
        "INSERT INTO rules(merchant,normalized,category) VALUES(?,?,?)
         ON CONFLICT(normalized) DO UPDATE SET merchant=excluded.merchant, category=excluded.category",
        params![merchant.trim(), key, category.as_str()],
    )?;
    for mut p in select(
        c,
        "WHERE category IS NULL AND deleted=0 AND merged_into IS NULL",
        [],
    )? {
        if normalize(&p.merchant) == key && !p.kind.received() {
            (p.category, p.proposal) = (Some(category), None);
            save(c, &p)?;
        }
    }
    Ok(())
}
