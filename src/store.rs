//! Persistence and everything that changes it. Every source of payments goes through `receive`.
use crate::{domain::*, notice};
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

const PAGE: usize = 50;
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
const MAX_MERCHANT: usize = 200;
const MAX_NOTE: usize = 1000;

#[derive(Debug)]
pub struct Error(pub StatusCode, pub String);
pub type Res<T> = Result<T, Error>;
impl Error {
    pub fn bad(m: impl Into<String>) -> Self {
        Error(StatusCode::BAD_REQUEST, m.into())
    }
    pub fn conflict(m: impl Into<String>) -> Self {
        Error(StatusCode::CONFLICT, m.into())
    }
    pub fn missing(m: impl Into<String>) -> Self {
        Error(StatusCode::NOT_FOUND, m.into())
    }
    fn internal() -> Self {
        Error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "No se ha podido guardar o leer. Inténtalo otra vez.".into(),
        )
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        // Only the code: the message could carry stored values.
        eprintln!("sqlite: {:?}", e.sqlite_error_code());
        Error::internal()
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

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
        include_str!("schema.sql"),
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

pub(crate) fn write(c: &mut Connection) -> Res<Transaction<'_>> {
    Ok(c.transaction_with_behavior(TransactionBehavior::Immediate)?)
}

/// Today and the time of day in Madrid.
#[derive(Clone, Copy)]
pub struct Now {
    pub today: NaiveDate,
    pub time: chrono::NaiveTime,
}
impl Now {
    pub(crate) fn stamp(self) -> String {
        self.today
            .and_time(self.time)
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string()
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Person,
    Iphone,
    Dot,
    Fino,
}
impl Agent {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Agent::Person => "person",
            Agent::Iphone => "iphone",
            Agent::Dot => "dot",
            Agent::Fino => "fino",
        }
    }
}

// ---------- rows ----------

/// What is known about the card of a payment. Stored in `untracked`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tracking {
    /// Configured, or no card at all.
    Followed = 0,
    /// Not one of the person's cards.
    Other = 1,
    /// It arrived while no card was configured: nobody can tell yet whose it is.
    Waiting = 2,
}

#[derive(Clone)]
pub(crate) struct Row {
    id: i64,
    pub(crate) occurred_at: String,
    pub(crate) at_utc: Option<i64>,
    merchant: String,
    pub(crate) kind: Kind,
    amount_cents: Option<i64>,
    currency: String,
    pub(crate) eur_cents: Option<i64>,
    mine_cents: Option<i64>,
    card_last4: Option<String>,
    category: Option<Category>,
    proposal: Option<(Category, Agent)>,
    note: String,
    manual: bool,
    edited: bool,
    card_answered: bool,
    share: i64,
    duplicate_of: Option<i64>,
    /// The payment it may repeat is one the person can see.
    duplicate_open: bool,
    tracking: Tracking,
    not_mine: bool,
    deleted: bool,
    merged_into: Option<i64>,
    /// The purchase that a payback lowers.
    for_payment: Option<i64>,
    /// Where received money went in.
    pub(crate) account_id: Option<i64>,
    back_cents: i64,
    purchase_open: bool,
    /// Paid with a card whose monthly bill is what counts.
    on_bill: bool,
}
impl Row {
    fn blank(kind: Kind, when: &When) -> Self {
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
            back_cents: 0,
            purchase_open: kind == Kind::Payback,
            on_bill: false,
        }
    }
    pub(crate) fn date(&self) -> NaiveDate {
        self.occurred_at
            .get(..10)
            .and_then(|d| d.parse().ok())
            .unwrap_or_default()
    }
    fn month(&self) -> &str {
        self.occurred_at.get(..7).unwrap_or_default()
    }
    fn excluded(&self) -> Option<Excluded> {
        if self.not_mine {
            Some(Excluded::Person)
        } else if self.tracking == Tracking::Other {
            Some(Excluded::UntrackedCard)
        } else {
            None
        }
    }
    /// Somebody else's card, told by an automatic notice: kept, but shown nowhere.
    fn hidden(&self) -> bool {
        self.tracking == Tracking::Other && !self.manual
    }
    pub(crate) fn verdict(&self) -> Verdict {
        let waiting = self.tracking == Tracking::Waiting;
        judge(&Facts {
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
const OLD_COLUMNS: &str = "id,occurred_at,at_utc,merchant,kind,amount_cents,currency,eur_cents,mine_cents,card_last4,category,\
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
        back_cents: 0,
        purchase_open: false,
        on_bill: false,
    })
}

pub(crate) fn select(c: &Connection, filter: &str, p: impl rusqlite::Params) -> Res<Vec<Row>> {
    let mut q = c.prepare(&format!(
        "SELECT {OLD_COLUMNS},for_payment,account_id FROM payments {filter}"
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
fn billed(c: &Connection) -> Res<HashSet<String>> {
    let mut q = c.prepare_cached("SELECT last4 FROM card_bills JOIN cards USING(last4)")?;
    let all = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(all)
}
/// The purchase a payback lowers, while it is still there.
fn purchase_of(c: &Connection, p: &Row) -> Res<Option<i64>> {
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
fn check_purchase(c: &Connection, p: &Row) -> Res<()> {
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
fn get(c: &Connection, id: i64) -> Res<Option<Row>> {
    Ok(select(c, "WHERE id=?", [id])?.pop())
}
/// A payment that the person can still act on.
fn live(c: &Connection, id: i64) -> Res<Row> {
    get(c, id)?
        .filter(|p| !p.deleted && p.merged_into.is_none())
        .ok_or_else(|| Error::missing("Ese pago no existe."))
}
/// A live payment that the app shows: not one from a card that is not followed.
fn shown(c: &Connection, id: i64) -> Res<Row> {
    let p = live(c, id)?;
    if p.hidden() {
        return Err(Error::missing("Ese pago no existe."));
    }
    Ok(p)
}
/// Every payment still shown, newest first.
fn listed(c: &Connection) -> Res<Vec<Row>> {
    let mut all = select(
        c,
        "WHERE deleted=0 AND merged_into IS NULL ORDER BY occurred_at DESC, id DESC",
        [],
    )?;
    all.retain(|p| !p.hidden());
    Ok(all)
}
/// Where a payment ended up after being joined with others.
fn follow(c: &Connection, mut id: i64) -> Res<i64> {
    while let Some(next) =
        c.query_row("SELECT merged_into FROM payments WHERE id=?", [id], |r| {
            r.get::<_, Option<i64>>(0)
        })?
    {
        id = next;
    }
    Ok(id)
}

fn insert(c: &Connection, p: &Row) -> Res<i64> {
    c.execute(
        "INSERT INTO payments(occurred_at,merchant,kind,currency) VALUES(?,?,?,?)",
        params![p.occurred_at, p.merchant, p.kind.as_str(), p.currency],
    )?;
    let id = c.last_insert_rowid();
    save(c, &Row { id, ..p.clone() })?;
    Ok(id)
}
fn save(c: &Connection, p: &Row) -> Res<()> {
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
    Ok(())
}
#[allow(clippy::too_many_arguments)]
fn add_receipt(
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

// ---------- cards and rules ----------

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
}
/// Tells a field sent as `null` from one that was not sent.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
    Option::<i64>::deserialize(d).map(Some)
}
#[derive(Serialize)]
pub struct Rule {
    pub id: i64,
    pub merchant: String,
    pub category: Category,
}

fn cards(c: &Connection) -> Res<Vec<Card>> {
    let mut q = c.prepare(
        "SELECT last4,name,type,account_id,last4 IN (SELECT last4 FROM card_bills) FROM cards LEFT JOIN card_accounts USING(last4) ORDER BY cards.rowid",
    )?;
    let all = q
        .query_map([], |r| {
            Ok(Card {
                last4: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                account_id: Some(r.get(3)?),
                by_bill: Some(r.get(4)?),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(all)
}
fn configured(c: &Connection, last4: &str) -> Res<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM cards WHERE last4=?)",
        [last4],
        |r| r.get(0),
    )?)
}
/// Whose card an automatic notice names. Without any card configured there is nothing to compare with.
fn tracking(c: &Connection, last4: &str) -> Res<Tracking> {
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
fn card_of(c: &Connection, text: &str) -> Res<Option<String>> {
    let name = normalize(text);
    if !name.is_empty() {
        if let Some(card) = cards(c)?.into_iter().find(|k| normalize(&k.name) == name) {
            return Ok(Some(card.last4));
        }
    }
    let text = text.trim();
    let start = text.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
    Ok(Some(text[start..].to_string()).filter(|d| four_digits(d)))
}

fn rule_for(c: &Connection, merchant: &str) -> Res<Option<Category>> {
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
fn remember(c: &Connection, merchant: &str, category: Category) -> Res<()> {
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

// ---------- receiving ----------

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
    pub kind: Option<Kind>,
    pub category: Option<Category>,
    /// Emails only: the nth payment of that same amount in the message, from 1.
    pub item: u32,
    /// Paybacks only: the purchase it is for, when it is known.
    pub purchase: Option<i64>,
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
fn understand(c: &Connection, today: NaiveDate, by: Agent, i: &PaymentIn) -> Res<Row> {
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
    let bill = kind == Kind::Settlement && !billed(c)?.is_empty();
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
    p.card_last4 = match &i.card {
        Some(t) if !kind.received() => card_of(c, t)?,
        _ => None,
    };
    if let Some(card) = &p.card_last4 {
        p.tracking = tracking(c, card)?;
    }
    if kind.sign() != 0 {
        p.category = rule.or(bill.then_some(Category::Credito));
        if p.category.is_none() && matches!(by, Agent::Dot | Agent::Fino) {
            p.proposal = i.category.map(|k| (k, by));
        }
    }
    Ok(p)
}

/// A refund of a shop where something was shared lately: whose part came back?
fn ask_whose(c: &Connection, p: &mut Row) -> Res<()> {
    if p.kind != Kind::Refund || p.share != 0 {
        return Ok(());
    }
    let from = p.date() - Days::new(90);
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
    let mut near: Vec<Row> = found
        .into_iter()
        // Within a day; a whole date counts when either side has no time.
        .filter(|o| apart(p, o) <= 86_400)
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
        _ => (a.date() - b.date()).num_days().abs() * 86_400,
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
        !o.deleted && !o.hidden() && merchant && o.kind == p.kind
    };
    match near.first() {
        Some(_) if clear => Route::Join(Box::new(near.remove(0))),
        o => Route::New(o.map(|o| o.id)),
    }
}

/// Where each receipt of a payment came from: source, agent and external id.
fn origins(c: &Connection, payment: i64) -> Res<Vec<(String, String, Option<String>)>> {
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
struct EmailKeys {
    key: String,
    facts: String,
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
            // The other agent could not read the amount then: this reading fills it.
            let unread = format!("{}|?", p.kind.as_str());
            for r in known.iter().filter(|r| r.1 == unread) {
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

/// Fills what `into` was missing. What the person wrote is never touched.
fn fill(c: &Connection, into: &mut Row, from: &Row) -> Res<()> {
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
    if into.card_last4.is_none() && !into.card_answered {
        if let Some(card) = &from.card_last4 {
            into.card_last4 = Some(card.clone());
            into.tracking = tracking(c, card)?;
        }
    }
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
    let route = match &email {
        Some(keys) => route_email(&tx, by, i, &p, keys)?,
        None => route_source(&tx, by, i, &p)?,
    };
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
        kind: note.refund.then_some(Kind::Refund),
        category: None,
        raw,
        item: 1,
        purchase: None,
    }
}

// ---------- the person ----------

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
    /// Received money only: the account where it went in.
    #[serde(default)]
    pub account_id: Option<i64>,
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
    if e.card_last4 != p.card_last4 || p.id == 0 {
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
    }
    p.for_payment = e.purchase_id.filter(|_| e.kind == Kind::Payback);
    if e.kind == Kind::Payback && p.for_payment.is_none() {
        return Err(Error::bad("Elige qué compra te están pagando."));
    }
    check_purchase(c, p)?;
    // With a card, the card already says which account it is.
    let account = e
        .account_id
        .filter(|_| e.kind.received() || (e.kind == Kind::Refund && e.card_last4.is_none()));
    if account.is_some() && account != p.account_id {
        let money: bool = c.query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=? AND quote IS NULL AND closed IS NULL)",
            [account],
            |r| r.get(0),
        )?;
        if !money {
            return Err(Error::bad("Elige una cuenta de dinero abierta."));
        }
    }
    p.account_id = account;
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
pub fn set_deleted(c: &mut Connection, id: i64, deleted: bool) -> Res<()> {
    let tx = write(c)?;
    let mut p = get(&tx, id)?
        .filter(|p| p.merged_into.is_none())
        .ok_or_else(|| Error::missing("Ese pago no existe."))?;
    p.deleted = deleted;
    save(&tx, &p)?;
    tx.commit()?;
    Ok(())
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
            Resolution::Card(_) => Issue::Card,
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
            p.card_last4.clone_from(card);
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

// ---------- views ----------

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

fn views(c: &Connection, rows: &[Row]) -> Res<Vec<Payment>> {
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

#[derive(Serialize, Deserialize, Default)]
pub struct Allocation {
    pub name: String,
    pub cents: i64,
    pub kind: String,
}
#[derive(Serialize, Deserialize, Default)]
pub struct Plan {
    pub salary_cents: Option<i64>,
    pub allocations: Vec<Allocation>,
    pub caps: BTreeMap<Category, i64>,
}
impl Plan {
    fn allowance(&self) -> Option<i64> {
        self.salary_cents
            .map(|s| s - self.allocations.iter().map(|a| a.cents).sum::<i64>())
    }
}
pub(crate) fn plan_for(c: &Connection, month: &str) -> Res<(Plan, Option<String>)> {
    let found: Option<(String, String)> = c
        .query_row(
            "SELECT month,body FROM plans WHERE month<=? ORDER BY month DESC LIMIT 1",
            [month],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match found {
        Some((from, body)) => (
            serde_json::from_str(&body).map_err(|_| Error::internal())?,
            Some(from),
        ),
        None => (Plan::default(), None),
    })
}

/// The first day of a `YYYY-MM` month.
pub fn month_start(month: &str) -> Res<NaiveDate> {
    let date = format!("{month}-01")
        .parse::<NaiveDate>()
        .ok()
        .filter(|d| d.format("%Y-%m").to_string() == month);
    date.ok_or_else(|| Error::bad("El mes se escribe como 2026-12."))
}

pub fn save_plan(c: &mut Connection, month: &str, plan: &Plan) -> Res<()> {
    month_start(month)?;
    let fits = |n: i64| (0..=MAX_CENTS).contains(&n);
    let names_ok = plan.allocations.iter().all(|a| {
        !a.name.trim().is_empty()
            && a.name.chars().count() <= 60
            && ["joint", "savings", "other"].contains(&a.kind.as_str())
            && fits(a.cents)
    });
    if !names_ok
        || plan.allocations.len() > 30
        || !plan.salary_cents.is_none_or(fits)
        || !plan.caps.values().all(|c| fits(*c))
    {
        return Err(Error::bad(
            "Revisa el plan: hay un importe o un nombre que no vale.",
        ));
    }
    let body = serde_json::to_string(plan).map_err(|_| Error::internal())?;
    c.execute(
        "INSERT INTO plans VALUES(?,?) ON CONFLICT(month) DO UPDATE SET body=excluded.body",
        params![month, body],
    )?;
    Ok(())
}

#[derive(Serialize)]
pub struct Pocket {
    pub category: Option<Category>,
    pub spent_cents: i64,
    pub cap_cents: Option<i64>,
    pub count: usize,
}
#[derive(Serialize)]
pub struct Month {
    pub month: String,
    pub today: NaiveDate,
    pub plan: Plan,
    pub plan_from: Option<String>,
    pub allowance_cents: Option<i64>,
    pub spent_cents: i64,
    pub previous_cents: Option<i64>,
    /// Allowance less spent, plus what came in.
    pub left_cents: Option<i64>,
    /// Income of the month. Never lowers what was spent.
    pub income_cents: i64,
    pub pockets: Vec<Pocket>,
    pub payments: Vec<Payment>,
    pub review_count: usize,
    pub uncounted_cents: i64,
    pub password: bool,
}

/// What the month before had spent by the same day, so that a month under way compares fairly;
/// all of it once the month is over. None when nothing counted in that month.
fn spent_before(all: &[Row], today: NaiveDate, start: NaiveDate) -> Option<i64> {
    let before = (start - Months::new(1)).format("%Y-%m").to_string();
    let last_day = if today.format("%Y-%m").to_string() == start.format("%Y-%m").to_string() {
        format!("{:02}", today.day())
    } else {
        "31".into()
    };
    let counted: Vec<(&str, i64)> = all
        .iter()
        .filter(|p| p.month() == before)
        .map(|p| (&p.occurred_at[8..10], p.verdict()))
        .filter(|(_, v)| v.counts)
        .map(|(day, v)| (day, v.value))
        .collect();
    (!counted.is_empty()).then(|| {
        counted
            .iter()
            .filter(|(day, _)| *day <= last_day.as_str())
            .map(|(_, value)| value)
            .sum()
    })
}

pub fn month(c: &Connection, today: NaiveDate, month: &str) -> Res<Month> {
    let start = month_start(month)?;
    let all = listed(c)?;
    let previous_cents = spent_before(&all, today, start);
    let review_count = all
        .iter()
        .filter(|p| !p.verdict().issues.is_empty())
        .count();
    let rows: Vec<Row> = all.into_iter().filter(|p| p.month() == month).collect();
    let (plan, plan_from) = plan_for(c, month)?;

    let mut pockets: BTreeMap<Option<Category>, (i64, usize)> =
        plan.caps.keys().map(|k| (Some(*k), (0, 0))).collect();
    let (mut spent, mut uncounted, mut income) = (0, 0, 0);
    for p in &rows {
        let v = p.verdict();
        uncounted += v.waiting;
        if p.kind == Kind::Income {
            income += v.received;
        }
        if v.counts {
            spent += v.value;
            let pocket = pockets.entry(p.category).or_default();
            pocket.0 += v.value;
            pocket.1 += 1;
        }
    }
    let mut pockets: Vec<Pocket> = pockets
        .into_iter()
        .map(|(category, (spent_cents, count))| Pocket {
            category,
            spent_cents,
            cap_cents: category.and_then(|k| plan.caps.get(&k).copied()),
            count,
        })
        .collect();
    // In the order of the categories, with the unclassified last.
    pockets.sort_by_key(|p| (p.category.is_none(), p.category));
    let allowance = plan.allowance();
    Ok(Month {
        month: month.into(),
        today,
        allowance_cents: allowance,
        spent_cents: spent,
        previous_cents,
        left_cents: allowance.map(|a| a - spent + income),
        income_cents: income,
        plan,
        plan_from,
        pockets,
        payments: views(c, &rows)?,
        review_count,
        uncounted_cents: uncounted,
        password: false,
    })
}

#[derive(Serialize)]
pub struct HistoryMonth {
    pub(crate) month: String,
    allowance_cents: Option<i64>,
    pub(crate) spent_cents: i64,
    pub(crate) by_category: BTreeMap<&'static str, i64>,
}

pub fn history(c: &Connection, today: NaiveDate, months: u32) -> Res<Vec<HistoryMonth>> {
    if !(1..=60).contains(&months) {
        return Err(Error::bad("Puedes pedir de 1 a 60 meses."));
    }
    let all = listed(c)?;
    (0..months)
        .rev()
        .map(|back| {
            let month = (today - Months::new(back)).format("%Y-%m").to_string();
            let (mut spent, mut by_category) = (0, BTreeMap::new());
            for p in all.iter().filter(|p| p.month() == month) {
                let v = p.verdict();
                if v.counts {
                    spent += v.value;
                    *by_category
                        .entry(p.category.map_or("none", Category::as_str))
                        .or_insert(0) += v.value;
                }
            }
            let allowance_cents = plan_for(c, &month)?.0.allowance();
            Ok(HistoryMonth {
                month,
                allowance_cents,
                spent_cents: spent,
                by_category,
            })
        })
        .collect()
}

#[derive(Serialize)]
pub struct Merchant {
    merchant: String,
    spent_cents: i64,
    count: usize,
}
#[derive(Serialize)]
pub struct YearCategory {
    category: Option<Category>,
    spent_cents: i64,
    count: usize,
    average_cents: Option<i64>,
    merchants: Vec<Merchant>,
}
#[derive(Serialize)]
pub struct YearMonth {
    month: String,
    spent_cents: i64,
    by_category: BTreeMap<&'static str, i64>,
}
#[derive(Serialize)]
pub struct Year {
    year: i32,
    today: NaiveDate,
    first_year: i32,
    spent_cents: i64,
    count: usize,
    average_cents: Option<i64>,
    months: Vec<YearMonth>,
    categories: Vec<YearCategory>,
    merchants: Vec<Merchant>,
}

/// Payments grouped by shop, the most expensive first. The newest spelling is the one shown.
fn by_merchant<'a>(counted: impl Iterator<Item = &'a (&'a Row, i64)>) -> Vec<Merchant> {
    let mut shops: BTreeMap<String, Merchant> = BTreeMap::new();
    for (p, value) in counted {
        let shop = shops
            .entry(normalize(&p.merchant))
            .or_insert_with(|| Merchant {
                merchant: p.merchant.clone(),
                spent_cents: 0,
                count: 0,
            });
        shop.spent_cents += value;
        shop.count += 1;
    }
    let mut shops: Vec<Merchant> = shops.into_values().collect();
    shops.sort_by_key(|m| std::cmp::Reverse(m.spent_cents));
    shops
}

/// A calendar year up to the current month: where the money went, by month, category and shop.
pub fn year(c: &Connection, today: NaiveDate, year: i32) -> Res<Year> {
    if !(2000..=today.year()).contains(&year) {
        return Err(Error::bad("Ese año no se puede consultar."));
    }
    let now = today.format("%Y-%m").to_string();
    let all = listed(c)?;
    let counted: Vec<(&Row, i64)> = all
        .iter()
        .filter(|p| p.month() <= now.as_str())
        .map(|p| (p, p.verdict()))
        .filter(|(_, v)| v.counts)
        .map(|(p, v)| (p, v.value))
        .collect();
    // Newest first, so the first payment ever is the last one.
    let first_month = counted.last().map_or(now.as_str(), |(p, _)| p.month());
    let first_year = first_month[..4].parse().unwrap_or(today.year());
    let of_year: Vec<(&Row, i64)> = counted
        .iter()
        .filter(|(p, _)| p.month()[..4] == format!("{year:04}"))
        .copied()
        .collect();

    let last = if year == today.year() {
        today.month()
    } else {
        12
    };
    let mut months: Vec<YearMonth> = (1..=last)
        .map(|m| YearMonth {
            month: format!("{year:04}-{m:02}"),
            spent_cents: 0,
            by_category: BTreeMap::new(),
        })
        .collect();
    let mut categories: BTreeMap<Option<Category>, (i64, usize)> = BTreeMap::new();
    for (p, value) in &of_year {
        if let Some(m) = months.iter_mut().find(|m| m.month == p.month()) {
            m.spent_cents += value;
            *m.by_category
                .entry(p.category.map_or("none", Category::as_str))
                .or_insert(0) += value;
        }
        let kept = categories.entry(p.category).or_default();
        kept.0 += value;
        kept.1 += 1;
    }

    // Averages use whole months only, from the first one with payments. The current month is not complete.
    let whole: Vec<&YearMonth> = months
        .iter()
        .filter(|m| m.month.as_str() >= first_month && m.month != now)
        .collect();
    let average = |of: &dyn Fn(&YearMonth) -> i64| {
        let n = whole.len() as i64;
        (n > 0).then(|| (whole.iter().map(|m| of(m)).sum::<i64>() as f64 / n as f64).round() as i64)
    };
    let mut categories: Vec<YearCategory> = categories
        .into_iter()
        .map(|(category, (spent_cents, count))| YearCategory {
            category,
            spent_cents,
            count,
            average_cents: average(&|m| {
                let key = category.map_or("none", Category::as_str);
                m.by_category.get(key).copied().unwrap_or(0)
            }),
            merchants: by_merchant(of_year.iter().filter(|(p, _)| p.category == category)),
        })
        .collect();
    categories.sort_by_key(|k| std::cmp::Reverse(k.spent_cents));
    Ok(Year {
        year,
        today,
        first_year,
        spent_cents: of_year.iter().map(|(_, value)| value).sum(),
        count: of_year.len(),
        average_cents: average(&|m| m.spent_cents),
        categories,
        merchants: by_merchant(of_year.iter()),
        months,
    })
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
        d.parse::<NaiveDate>()
            .ok()
            .filter(|p| p.to_string() == d)
            .ok_or_else(|| Error::bad("Las fechas se escriben como 2026-12-22."))
    };
    let (first, last) = (day(from)?, day(to)?);
    if !(0..31).contains(&(last - first).num_days()) {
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

// ---------- settings ----------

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
    let tx = write(c)?;
    tx.execute("DELETE FROM cards", [])?;
    for k in list {
        tx.execute(
            "INSERT INTO cards VALUES(?,?,?)",
            params![k.last4, k.name.trim(), k.kind],
        )?;
        match k.account_id {
            Some(Some(account)) => {
                let money: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM accounts WHERE id=? AND quote IS NULL)",
                    [account],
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
        // Adding a card also includes what it had already paid.
        tx.execute(
            "UPDATE payments SET untracked=0 WHERE card_last4=?",
            [&k.last4],
        )?;
    }
    // What was waiting to know the person's cards and was paid with another one.
    if !list.is_empty() {
        tx.execute("UPDATE payments SET untracked=1 WHERE untracked=2", [])?;
    }
    tx.commit()?;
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
