//! The house: the shared bills of a home, apart from everything else. No payment, month, account,
//! balance or assistant reads it.
//!
//! A pot keeps no times, only its balance: every write changes it inside its own transaction, so a
//! reading and a bill noted in the same second stay in the order they arrived.
use super::*;
use crate::{
    domain::MAX_CENTS,
    time::{day_text, parse_date},
};
use jiff::civil::Date;
use rusqlite::{params, Connection, OptionalExtension};

const MAX_POTS: i64 = 6;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HouseKey {
    Mortgage,
    Food,
    Instalments,
    Community,
    Power,
    Gas,
    Internet,
    Gym,
    Water,
    Insurance,
    PropertyTax,
    Waste,
}

impl HouseKey {
    /// In the order they are always listed, with the name each one is stored and sent as.
    const ALL: [(HouseKey, &str); 12] = [
        (HouseKey::Mortgage, "mortgage"),
        (HouseKey::Food, "food"),
        (HouseKey::Instalments, "instalments"),
        (HouseKey::Community, "community"),
        (HouseKey::Power, "power"),
        (HouseKey::Gas, "gas"),
        (HouseKey::Internet, "internet"),
        (HouseKey::Gym, "gym"),
        (HouseKey::Water, "water"),
        (HouseKey::Insurance, "insurance"),
        (HouseKey::PropertyTax, "property_tax"),
        (HouseKey::Waste, "waste"),
    ];

    fn default_every(self) -> i64 {
        match self {
            HouseKey::Water => 3,
            HouseKey::Insurance | HouseKey::PropertyTax | HouseKey::Waste => 12,
            _ => 1,
        }
    }
}

#[derive(Deserialize)]
pub struct PotEdit {
    name: String,
    monthly_cents: i64,
    day: i64,
}

#[derive(Deserialize)]
pub struct PotNew {
    #[serde(flatten)]
    edit: PotEdit,
    cents: i64,
}

#[derive(Serialize)]
pub struct HousePot {
    id: i64,
    name: String,
    monthly_cents: i64,
    day: i64,
    cents: i64,
}

#[derive(Serialize, Deserialize)]
pub struct HouseItem {
    key: HouseKey,
    pot_id: Option<i64>,
    every: i64,
    lag_months: i64,
}

/// An amount that notes itself every month.
#[derive(Serialize, Deserialize)]
pub struct HouseFixed {
    key: HouseKey,
    cents: i64,
}

#[derive(Serialize)]
pub struct HouseBill {
    key: HouseKey,
    month: String,
    cents: i64,
}

#[derive(Serialize)]
pub struct House {
    today: String,
    pots: Vec<HousePot>,
    total_cents: i64,
    items: Vec<HouseItem>,
    fixed: Vec<HouseFixed>,
    bills: Vec<HouseBill>,
}

/// Months counted in a row, so that they can be compared and subtracted.
fn month_number(d: Date) -> i64 {
    i64::from(d.year()) * 12 + i64::from(d.month()) - 1
}

/// The last month whose day has arrived by `today`.
fn arrived(today: Date, day: i64) -> i64 {
    month_number(today) - i64::from(i64::from(today.day()) < day)
}

/// A pot as stored.
struct Pot {
    id: i64,
    name: String,
    monthly_cents: i64,
    day: i64,
    cents: i64,
    read_on: Date,
    through: i64,
}

impl Pot {
    /// How many months have brought their money and are not in `cents` yet: those whose day came
    /// strictly after the reading, up to today, and after the last month already counted.
    fn due(&self, today: Date) -> i64 {
        let read =
            month_number(self.read_on) + i64::from(i64::from(self.read_on.day()) >= self.day);
        let first = read.max(self.through + 1);
        (arrived(today, self.day) - first + 1).max(0)
    }

    fn now(&self, today: Date) -> i64 {
        self.cents + self.due(today) * self.monthly_cents
    }
}

fn pots(c: &Connection) -> Res<Vec<Pot>> {
    let mut q = c.prepare(
        "SELECT id, name, monthly_cents, day, cents, read_on, through FROM house_pots ORDER BY id",
    )?;
    let rows = q.query_map([], |r| {
        Ok((
            Pot {
                id: r.get(0)?,
                name: r.get(1)?,
                monthly_cents: r.get(2)?,
                day: r.get(3)?,
                cents: r.get(4)?,
                read_on: Date::default(),
                through: r.get(6)?,
            },
            r.get::<_, String>(5)?,
        ))
    })?;
    rows.map(|row| {
        let (mut pot, read_on) = row?;
        pot.read_on = parse_date(&read_on).ok_or_else(Error::internal)?;
        Ok(pot)
    })
    .collect()
}

fn pot(c: &Connection, id: i64) -> Res<Pot> {
    pots(c)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| Error::missing("Esa cuenta no existe."))
}

fn items(c: &Connection) -> Res<Vec<HouseItem>> {
    let mut q = c.prepare("SELECT pot_id, every, lag_months FROM house_items WHERE item=?")?;
    HouseKey::ALL
        .iter()
        .map(|&(key, name)| {
            let saved = q
                .query_row([name], |r| {
                    Ok(HouseItem {
                        key,
                        pot_id: r.get(0)?,
                        every: r.get(1)?,
                        lag_months: r.get(2)?,
                    })
                })
                .optional()?;
            Ok(saved.unwrap_or(HouseItem {
                key,
                pot_id: None,
                every: key.default_every(),
                lag_months: 0,
            }))
        })
        .collect()
}

fn bills(c: &Connection) -> Res<Vec<HouseBill>> {
    let mut q = c.prepare("SELECT month, item, cents FROM house_bills ORDER BY month")?;
    let rows = q.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut all = vec![];
    for row in rows {
        let (month, item, cents) = row?;
        let (at, key) = key_of(&item).map_err(|_| Error::internal())?;
        all.push((at, HouseBill { key, month, cents }));
    }
    // Within a month, in the order of the items.
    all.sort_by(|(a, x), (b, y)| (&x.month, a).cmp(&(&y.month, b)));
    Ok(all.into_iter().map(|(_, bill)| bill).collect())
}

fn fixed(c: &Connection) -> Res<Vec<HouseFixed>> {
    let mut q = c.prepare("SELECT cents FROM house_fixed WHERE item=?")?;
    let mut all = vec![];
    for (key, name) in HouseKey::ALL {
        if let Some(cents) = q.query_row([name], |r| r.get(0)).optional()? {
            all.push(HouseFixed { key, cents });
        }
    }
    Ok(all)
}

/// The pot an item is paid from now.
fn payer(c: &Connection, item: &str) -> Res<Option<i64>> {
    Ok(
        c.query_row("SELECT pot_id FROM house_items WHERE item=?", [item], |r| {
            r.get(0)
        })
        .optional()?
        .flatten(),
    )
}

/// Notes the fixed bills of every month that has begun since the last time, unless the person noted
/// one first. Every write calls it before anything else, so that what follows finds them noted.
fn settle(c: &Connection, today: Date) -> Res<()> {
    let now = month_number(today);
    let due: Vec<(String, i64, i64)> = c
        .prepare("SELECT item, cents, through FROM house_fixed WHERE through<?")?
        .query_map([now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (item, cents, through) in due {
        let pot_id = payer(c, &item)?;
        for n in through + 1..=now {
            let month = format!("{:04}-{:02}", n / 12, n % 12 + 1);
            let new = c.execute(
                "INSERT INTO house_bills VALUES(?,?,?,?) ON CONFLICT(month,item) DO NOTHING",
                params![month, item, cents, pot_id],
            )?;
            if new == 1 {
                take(c, pot_id, &month, cents)?;
            }
        }
        c.execute(
            "UPDATE house_fixed SET through=? WHERE item=?",
            params![now, item],
        )?;
    }
    Ok(())
}

pub fn house(c: &mut Connection, today: Date) -> Res<House> {
    let due: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM house_fixed WHERE through<?)",
        [month_number(today)],
        |r| r.get(0),
    )?;
    if due {
        let tx = write(c)?;
        settle(&tx, today)?;
        tx.commit()?;
    }
    let pots: Vec<HousePot> = pots(c)?
        .into_iter()
        .map(|p| HousePot {
            cents: p.now(today),
            id: p.id,
            name: p.name,
            monthly_cents: p.monthly_cents,
            day: p.day,
        })
        .collect();
    Ok(House {
        today: day_text(today),
        total_cents: pots.iter().map(|p| p.cents).sum(),
        pots,
        items: items(c)?,
        fixed: fixed(c)?,
        bills: bills(c)?,
    })
}

fn key_of(item: &str) -> Res<(usize, HouseKey)> {
    HouseKey::ALL
        .iter()
        .enumerate()
        .find(|(_, (_, name))| *name == item)
        .map(|(at, &(key, _))| (at, key))
        .ok_or_else(|| Error::bad("Ese gasto no existe."))
}

/// A bill's month and item, as they come in the address.
fn check_bill(today: Date, month: &str, item: &str) -> Res<()> {
    // Four digits for the year: months are compared and ordered as text.
    if month.len() != 7 || !month.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(Error::bad("Ese mes no vale."));
    }
    if month_number(month_start(month)?) > month_number(today) {
        return Err(Error::bad("Ese mes aún no ha llegado."));
    }
    key_of(item)?;
    Ok(())
}

/// What a bill is now and the pot it was first noted on.
fn noted(c: &Connection, month: &str, item: &str) -> Res<Option<(i64, Option<i64>)>> {
    Ok(c.query_row(
        "SELECT cents, pot_id FROM house_bills WHERE month=? AND item=?",
        [month, item],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?)
}

/// Takes `more` off the pot, unless the bill is of a month before its reading: the bank had it then.
fn take(c: &Connection, pot_id: Option<i64>, month: &str, more: i64) -> Res<()> {
    if let Some(id) = pot_id {
        c.execute(
            "UPDATE house_pots SET cents=cents-? WHERE id=? AND substr(read_on,1,7)<=?",
            params![more, id, month],
        )?;
    }
    Ok(())
}

pub fn save_bill(c: &mut Connection, today: Date, month: &str, item: &str, cents: i64) -> Res<()> {
    check_bill(today, month, item)?;
    if !(1..=MAX_CENTS).contains(&cents) {
        return Err(Error::bad("Ese importe no vale."));
    }
    let tx = write(c)?;
    settle(&tx, today)?;
    let (was, pot_id) = match noted(&tx, month, item)? {
        Some(bill) => bill,
        None => (0, payer(&tx, item)?),
    };
    tx.execute(
        "INSERT INTO house_bills VALUES(?,?,?,?) ON CONFLICT(month,item) DO UPDATE SET cents=excluded.cents",
        params![month, item, cents, pot_id],
    )?;
    take(&tx, pot_id, month, cents - was)?;
    tx.commit()?;
    Ok(())
}

pub fn delete_bill(c: &mut Connection, today: Date, month: &str, item: &str) -> Res<()> {
    check_bill(today, month, item)?;
    let tx = write(c)?;
    settle(&tx, today)?;
    if let Some((was, pot_id)) = noted(&tx, month, item)? {
        tx.execute(
            "DELETE FROM house_bills WHERE month=? AND item=?",
            [month, item],
        )?;
        take(&tx, pot_id, month, -was)?;
    }
    tx.commit()?;
    Ok(())
}

fn check_balance(cents: i64) -> Res<()> {
    if (-MAX_CENTS..=MAX_CENTS).contains(&cents) {
        Ok(())
    } else {
        Err(Error::bad("Ese saldo no vale."))
    }
}

/// The name as it is kept. `id` is the pot being changed, which may keep its own.
fn check_pot<'a>(c: &Connection, id: Option<i64>, p: &'a PotEdit) -> Res<&'a str> {
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(Error::bad("Ponle un nombre de hasta 40 letras."));
    }
    if !(0..=MAX_CENTS).contains(&p.monthly_cents) {
        return Err(Error::bad("Lo que entra cada mes no vale."));
    }
    if !(1..=28).contains(&p.day) {
        return Err(Error::bad("El día tiene que ser del 1 al 28."));
    }
    let same = name.to_lowercase();
    if pots(c)?
        .iter()
        .any(|o| Some(o.id) != id && o.name.to_lowercase() == same)
    {
        return Err(Error::bad("Ya tienes una cuenta con ese nombre."));
    }
    Ok(name)
}

pub fn create_pot(c: &mut Connection, today: Date, p: &PotNew) -> Res<i64> {
    check_balance(p.cents)?;
    let tx = write(c)?;
    let name = check_pot(&tx, None, &p.edit)?;
    let have: i64 = tx.query_row("SELECT count(*) FROM house_pots", [], |r| r.get(0))?;
    if have >= MAX_POTS {
        return Err(Error::bad("No caben más de 6 cuentas."));
    }
    tx.execute(
        "INSERT INTO house_pots(name,monthly_cents,day,cents,read_on,through) VALUES(?,?,?,?,?,?)",
        params![
            name,
            p.edit.monthly_cents,
            p.edit.day,
            p.cents,
            day_text(today),
            arrived(today, p.edit.day)
        ],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(id)
}

/// The new amount and day count from today: what had arrived is settled with the old ones first,
/// and a month settled once is never counted again.
pub fn edit_pot(c: &mut Connection, today: Date, id: i64, e: &PotEdit) -> Res<()> {
    let tx = write(c)?;
    settle(&tx, today)?;
    let old = pot(&tx, id)?;
    let name = check_pot(&tx, Some(id), e)?;
    let through = if old.due(today) > 0 {
        arrived(today, old.day)
    } else {
        old.through
    };
    tx.execute(
        "UPDATE house_pots SET name=?, monthly_cents=?, day=?, cents=?, through=? WHERE id=?",
        params![name, e.monthly_cents, e.day, old.now(today), through, id],
    )?;
    tx.commit()?;
    Ok(())
}

/// What the pot holds now, as the person sees it at the bank.
pub fn read_pot(c: &mut Connection, today: Date, id: i64, cents: i64) -> Res<()> {
    check_balance(cents)?;
    let tx = write(c)?;
    settle(&tx, today)?;
    let old = pot(&tx, id)?;
    tx.execute(
        "UPDATE house_pots SET cents=?, read_on=?, through=? WHERE id=?",
        params![
            cents,
            day_text(today),
            old.through.max(arrived(today, old.day)),
            id
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn delete_pot(c: &mut Connection, id: i64) -> Res<()> {
    let tx = write(c)?;
    pot(&tx, id)?;
    let used: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM house_items WHERE pot_id=?1)
             OR EXISTS(SELECT 1 FROM house_bills WHERE pot_id=?1)",
        [id],
        |r| r.get(0),
    )?;
    if used {
        return Err(Error::conflict(
            "Esa cuenta tiene gastos o recibos. No se puede quitar.",
        ));
    }
    tx.execute("DELETE FROM house_pots WHERE id=?", [id])?;
    tx.commit()?;
    Ok(())
}

/// All twelve at once. Bills already noted stay with their pot. What no longer comes every month
/// stops being fixed.
pub fn save_house_items(c: &mut Connection, today: Date, list: &[HouseItem]) -> Res<()> {
    let all = list.len() == HouseKey::ALL.len()
        && HouseKey::ALL
            .iter()
            .all(|(key, _)| list.iter().any(|i| i.key == *key));
    if !all {
        return Err(Error::bad("Faltan gastos o hay alguno repetido."));
    }
    let tx = write(c)?;
    settle(&tx, today)?;
    let known = pots(&tx)?;
    for i in list {
        if !matches!(i.every, 1 | 2 | 3 | 6 | 12) || !(0..=12).contains(&i.lag_months) {
            return Err(Error::bad("Revisa cada cuánto llega y de qué mes es."));
        }
        if i.pot_id.is_some_and(|id| known.iter().all(|p| p.id != id)) {
            return Err(Error::bad("Esa cuenta no existe."));
        }
    }
    for (key, name) in HouseKey::ALL {
        for i in list.iter().filter(|i| i.key == key) {
            tx.execute(
                "INSERT INTO house_items VALUES(?,?,?,?) ON CONFLICT(item) DO UPDATE SET
                 pot_id=excluded.pot_id, every=excluded.every, lag_months=excluded.lag_months",
                params![name, i.pot_id, i.every, i.lag_months],
            )?;
            if i.every != 1 {
                tx.execute("DELETE FROM house_fixed WHERE item=?", [name])?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

/// The whole list: what is not in it is no longer fixed. It counts from next month, and the bills
/// already noted stay as they are.
pub fn save_house_fixed(c: &mut Connection, today: Date, list: &[HouseFixed]) -> Res<()> {
    let tx = write(c)?;
    settle(&tx, today)?;
    let monthly = items(&tx)?;
    tx.execute("DELETE FROM house_fixed", [])?;
    for (at, f) in list.iter().enumerate() {
        if !(1..=MAX_CENTS).contains(&f.cents) {
            return Err(Error::bad("Ese importe no vale."));
        }
        if list[..at].iter().any(|o| o.key == f.key) {
            return Err(Error::bad("Hay un gasto repetido."));
        }
        if monthly.iter().any(|i| i.key == f.key && i.every != 1) {
            return Err(Error::bad("Solo puede ser fijo lo que llega cada mes."));
        }
        for (_, name) in HouseKey::ALL.iter().filter(|(key, _)| *key == f.key) {
            tx.execute(
                "INSERT INTO house_fixed VALUES(?,?,?)",
                params![name, f.cents, month_number(today)],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}
