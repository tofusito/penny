//! Money moved between two accounts of the person. Never spending nor income.
use super::*;
use crate::domain::MAX_CENTS;
use rusqlite::{params, Connection, OptionalExtension};

const SHOWN: i64 = 20;
const MAX_KEY: usize = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferNew {
    /// Made once by the client, so that a retry is the same transfer.
    pub key: String,
    pub from_account_id: i64,
    pub to_account_id: i64,
    pub cents: i64,
    /// A past day, or None for right now.
    pub on: Option<String>,
}

#[derive(Serialize)]
pub struct Transfer {
    id: i64,
    from_account_id: i64,
    to_account_id: i64,
    cents: i64,
    at: String,
}

pub fn transfer(c: &mut Connection, now: Now, t: &TransferNew) -> Res<i64> {
    if t.key.trim().is_empty() || t.key.chars().count() > MAX_KEY {
        return Err(Error::bad("A ese traspaso le falta su clave."));
    }
    let tx = write(c)?;
    // Before anything else: a retry answers the same even if an account has been closed since.
    let known: Option<(i64, bool)> = tx
        .query_row(
            "SELECT id, from_account_id=?2 AND to_account_id=?3 AND cents=?4 AND on_day IS ?5 FROM transfers WHERE key=?1",
            params![t.key, t.from_account_id, t.to_account_id, t.cents, t.on],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, same)) = known {
        return if same {
            Ok(id)
        } else {
            Err(Error::conflict(
                "Ese traspaso ya se guardó con otros datos.",
            ))
        };
    }
    if t.from_account_id == t.to_account_id {
        return Err(Error::bad("Elige dos cuentas distintas."));
    }
    if !(1..=MAX_CENTS).contains(&t.cents) {
        return Err(Error::bad("El importe tiene que ser mayor que cero."));
    }
    let when = moved_at(now, t.on.as_deref())?;
    open_money_account(&tx, t.from_account_id)?;
    open_money_account(&tx, t.to_account_id)?;
    tx.execute(
        "INSERT INTO transfers(key,from_account_id,to_account_id,cents,on_day,at,at_utc) VALUES(?,?,?,?,?,?,?)",
        params![t.key, t.from_account_id, t.to_account_id, t.cents, t.on, when.local, when.utc],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(id)
}

/// Deleting is soft, so that it can be taken back.
pub fn set_transfer_deleted(c: &Connection, id: i64, deleted: bool) -> Res<()> {
    match c.execute(
        "UPDATE transfers SET deleted=? WHERE id=?",
        params![deleted, id],
    )? {
        0 => Err(Error::missing("Ese traspaso no existe.")),
        _ => Ok(()),
    }
}

pub(crate) fn last_transfers(c: &Connection) -> Res<Vec<Transfer>> {
    let mut q = c.prepare(
        "SELECT id,from_account_id,to_account_id,cents,at FROM transfers WHERE deleted=0 ORDER BY at DESC, id DESC LIMIT ?",
    )?;
    let all = q
        .query_map([SHOWN], |r| {
            Ok(Transfer {
                id: r.get(0)?,
                from_account_id: r.get(1)?,
                to_account_id: r.get(2)?,
                cents: r.get(3)?,
                at: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(all)
}

/// What transfers put into an account (negative: took out of it).
pub(crate) fn transfer_shares(c: &Connection, account: i64) -> Res<Vec<Share>> {
    let mut q = c.prepare_cached(
        "SELECT CASE WHEN to_account_id=?1 THEN cents ELSE -cents END, at, at_utc FROM transfers
         WHERE deleted=0 AND (from_account_id=?1 OR to_account_id=?1)",
    )?;
    let all = q
        .query_map([account], |r| {
            Ok(Share {
                cents: r.get(0)?,
                at: r.get(1)?,
                at_utc: r.get(2)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(all)
}
