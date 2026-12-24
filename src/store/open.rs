//! Opening the database and bringing an older one up to date.
use super::*;
use rusqlite::Connection;
use std::path::Path;

const SCHEMA: i64 = 5;

/// Version 4 adds two purposes for accounts. SQLite cannot change a CHECK, so the table is made again with the same rows.
const KEEP_ACCOUNTS: &str =
    "CREATE TEMP TABLE kept AS SELECT * FROM accounts; DROP TABLE accounts;";

const PUT_ACCOUNTS_BACK: &str = "INSERT INTO accounts SELECT * FROM kept; DROP TABLE kept;";

/// Version 5 adds two kinds of payment, so that table is made again too.
const KEEP_PAYMENTS: &str =
    "CREATE TEMP TABLE kept_payments AS SELECT * FROM payments; DROP TABLE payments;";

/// Version 3 splits food in two: groceries (`super`) and eating out (`fuera`). What was saved as food becomes groceries.
const SPLIT_FOOD: &str = "
UPDATE payments SET category='super' WHERE category='comida';
UPDATE payments SET proposal_category='super' WHERE proposal_category='comida';
UPDATE rules SET category='super' WHERE category='comida';
UPDATE plans SET body=json_remove(json_set(body,'$.caps.super',json_extract(body,'$.caps.comida')),'$.caps.comida')
  WHERE json_extract(body,'$.caps.comida') IS NOT NULL;";

pub fn open(path: &str) -> Result<Connection, Box<dyn std::error::Error>> {
    let c = Connection::open(path)?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=OFF; PRAGMA busy_timeout=5000; PRAGMA temp_store=MEMORY;")?;
    let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > SCHEMA {
        return Err("La base de datos es de una versión más nueva. No la toco.".into());
    }
    if (1..SCHEMA).contains(&version) {
        copy_before_upgrade(&c, Path::new(path))?;
    }
    let had_accounts = (2..4).contains(&version);
    let had_payments = (1..5).contains(&version);
    let put_payments_back = format!(
        "INSERT INTO payments({OLD_COLUMNS}) SELECT {OLD_COLUMNS} FROM kept_payments; DROP TABLE kept_payments;"
    );
    // All or nothing: a failure drops the connection, and with it everything since BEGIN.
    c.execute_batch(&format!(
        "BEGIN; {} {} {} {} {} {} PRAGMA user_version={SCHEMA};",
        if had_accounts { KEEP_ACCOUNTS } else { "" },
        if had_payments { KEEP_PAYMENTS } else { "" },
        include_str!("../schema.sql"),
        if had_accounts { PUT_ACCOUNTS_BACK } else { "" },
        if had_payments { &put_payments_back } else { "" },
        if version < 3 { SPLIT_FOOD } else { "" }
    ))?;
    if had_payments {
        let loose: i64 = c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
            r.get(0)
        })?;
        if loose > 0 {
            return Err("La base de datos tiene datos sueltos. No la actualizo.".into());
        }
    }
    // References are off until here because those tables are made again.
    c.execute_batch("COMMIT; PRAGMA foreign_keys=ON;")?;
    Ok(c)
}

/// One consistent copy of the old data before touching it. No copy, no upgrade.
fn copy_before_upgrade(c: &Connection, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let copy = || -> Result<(), Box<dyn std::error::Error>> {
        let dir = path.parent().unwrap_or(Path::new("")).join("copias");
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("antes-v{SCHEMA}.tmp"));
        let _ = std::fs::remove_file(&tmp);
        c.execute("VACUUM INTO ?", [tmp.to_str().ok_or("ruta no válida")?])?;
        std::fs::File::open(&tmp)?.sync_all()?;
        std::fs::rename(&tmp, dir.join(format!("antes-v{SCHEMA}.db")))?;
        std::fs::File::open(&dir)?.sync_all()?;
        Ok(())
    };
    copy().map_err(|_| {
        "No he podido copiar la base de datos antes de actualizarla. No la toco.".into()
    })
}

/// Signs this installation's passes.
pub fn session_key(c: &Connection) -> rusqlite::Result<Vec<u8>> {
    c.query_row("SELECT secret FROM session_key", [], |r| r.get(0))
}
