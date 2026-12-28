//! The plan, and the month, history and year views.
use super::*;
use crate::domain::*;
use crate::time;
use jiff::{civil::date, civil::Date, ToSpan};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
pub fn month_start(month: &str) -> Res<Date> {
    let found = time::exact_day(&format!("{month}-01")).and_then(|(_, year)| {
        let number = month.rsplit('-').next()?.parse().ok()?;
        // A year no `Date` holds has no payments either way: the nearest one does as well.
        Some(date(year.clamp(-9998, 9999) as i16, number, 1))
    });
    found.ok_or_else(|| Error::bad("El mes se escribe como 2026-12."))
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
    pub today: Date,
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
    /// Only in the current month.
    pub due: Vec<Due>,
    pub password: bool,
}

/// What the month before had spent by the same day, so that a month under way compares fairly;
/// all of it once the month is over. None when nothing counted in that month.
fn spent_before<'a>(
    all: impl IntoIterator<Item = &'a Row>,
    today: Date,
    start: Date,
) -> Option<i64> {
    let before = start
        .saturating_sub(1.month())
        .strftime("%Y-%m")
        .to_string();
    let last_day = if today.strftime("%Y-%m").to_string() == start.strftime("%Y-%m").to_string() {
        format!("{:02}", today.day())
    } else {
        "31".into()
    };
    let counted: Vec<(&str, i64)> = all
        .into_iter()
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

pub fn month(c: &Connection, today: Date, month: &str) -> Res<Month> {
    let start = month_start(month)?;
    month_view(c, today, month, start, listed(c)?)
}

fn month_view(c: &Connection, today: Date, month: &str, start: Date, all: Vec<Row>) -> Res<Month> {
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
        due: due(c, today, month)?,
        password: false,
    })
}

#[derive(Serialize)]
pub(crate) struct WebMonth {
    #[serde(flatten)]
    month: Month,
    personal: Option<PersonalMonth>,
}

#[derive(Serialize)]
struct PersonalMonth {
    account_id: i64,
    income_cents: i64,
    income_payment_ids: Vec<i64>,
    budget_cents: Option<i64>,
    spent_cents: i64,
    left_cents: Option<i64>,
    previous_cents: Option<i64>,
    bills_spent_cents: Option<i64>,
    bills_budget_cents: i64,
}

fn personal_accounts(c: &Connection) -> Res<(Option<i64>, Option<i64>)> {
    let mut q = c.prepare(
        "SELECT id,name,grp FROM accounts WHERE quote IS NULL AND grp IN ('daily','bills')",
    )?;
    let accounts = q.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let (mut personal, mut payroll, mut bills) = (Vec::new(), Vec::new(), Vec::new());
    for account in accounts {
        let (id, name, group) = account?;
        let name = normalize(&name);
        match name.as_str() {
            "revolut personal" if group == "daily" => personal.push(id),
            "cuenta nomina" | "santander cuenta nomina" => payroll.push(id),
            "revolut personal" => {}
            _ if group == "bills"
                && !name.split_whitespace().any(|word| {
                    matches!(
                        word,
                        "conjunta" | "conjunto" | "joint" | "ahorro" | "ahorros" | "savings"
                    )
                }) =>
            {
                bills.push(id)
            }
            _ => {}
        }
    }
    let one = |ids: &[i64]| match ids {
        [id] => Some(*id),
        _ => None,
    };
    let payroll = if payroll.is_empty() {
        one(&bills)
    } else {
        one(&payroll)
    };
    Ok((one(&personal), payroll))
}

fn on_account(rows: &[Row], account: i64) -> impl Iterator<Item = &Row> {
    rows.iter()
        .filter(move |p| p.account_id.or(p.card_account_id) == Some(account))
}

fn account_spending(rows: &[Row], account: i64, month: &str) -> i64 {
    on_account(rows, account)
        .filter(|p| p.month() == month)
        .map(Row::verdict)
        .filter(|v| v.counts)
        .map(|v| v.value)
        .sum()
}

pub(crate) fn web_month(c: &Connection, today: Date, month: &str, password: bool) -> Res<WebMonth> {
    let start = month_start(month)?;
    let all = listed(c)?;
    let (personal, bills) = personal_accounts(c)?;
    let mut personal = if let Some(account_id) = personal {
        let mut income_cents = 0;
        let mut income_payment_ids = Vec::new();
        for p in
            on_account(&all, account_id).filter(|p| p.month() == month && p.kind == Kind::Income)
        {
            let received = p.verdict().received;
            if received > 0 {
                income_cents += received;
                income_payment_ids.push(p.id);
            }
        }
        Some(PersonalMonth {
            account_id,
            income_cents,
            income_payment_ids,
            budget_cents: super::payroll::saved_payroll_left(c, month)?,
            spent_cents: account_spending(&all, account_id, month),
            left_cents: None,
            previous_cents: spent_before(on_account(&all, account_id), today, start),
            bills_spent_cents: bills.map(|id| account_spending(&all, id, month)),
            bills_budget_cents: 16_000,
        })
    } else {
        None
    };
    let mut view = month_view(c, today, month, start, all)?;
    view.password = password;
    if let Some(p) = &mut personal {
        p.budget_cents = p
            .budget_cents
            .or(view.allowance_cents)
            .map(|base| base + p.income_cents);
        p.left_cents = p.budget_cents.map(|budget| budget - p.spent_cents);
    }
    Ok(WebMonth {
        month: view,
        personal,
    })
}

#[derive(Serialize)]
pub struct HistoryMonth {
    pub(crate) month: String,
    allowance_cents: Option<i64>,
    pub(crate) spent_cents: i64,
    pub(crate) by_category: BTreeMap<&'static str, i64>,
}

pub fn history(c: &Connection, today: Date, months: u32) -> Res<Vec<HistoryMonth>> {
    if !(1..=60).contains(&months) {
        return Err(Error::bad("Puedes pedir de 1 a 60 meses."));
    }
    let all = listed(c)?;
    (0..months)
        .rev()
        .map(|back| {
            let month = today
                .saturating_sub(i64::from(back).months())
                .strftime("%Y-%m")
                .to_string();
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
    today: Date,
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
pub fn year(c: &Connection, today: Date, year: i32) -> Res<Year> {
    if !(2000..=i32::from(today.year())).contains(&year) {
        return Err(Error::bad("Ese año no se puede consultar."));
    }
    let now = today.strftime("%Y-%m").to_string();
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
    let first_year = first_month[..4].parse().unwrap_or(today.year().into());
    let of_year: Vec<(&Row, i64)> = counted
        .iter()
        .filter(|(p, _)| p.month()[..4] == format!("{year:04}"))
        .copied()
        .collect();

    let last = if year == i32::from(today.year()) {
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
