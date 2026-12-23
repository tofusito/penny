//! Pure rules: the vocabulary, whether a payment counts, and how raw text is read. Money is whole cents.
use chrono::{NaiveDate, NaiveDateTime, TimeZone};
use chrono_tz::Europe::Madrid;
use serde::{Deserialize, Serialize};

/// A closed set of words, spelled the same in JSON and in the database.
macro_rules! words {
    ($name:ident { $($variant:ident = $word:literal),+ }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $(#[serde(rename = $word)] $variant),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn as_str(self) -> &'static str { match self { $($name::$variant => $word),+ } }
            pub fn parse(s: &str) -> Option<Self> { match s { $($word => Some($name::$variant),)+ _ => None } }
        }
    };
}
words!(Category { Casa = "casa", Comida = "comida", Transporte = "transporte", Ocio = "ocio", Compras = "compras", Salud = "salud", Viajes = "viajes", Otros = "otros" });
words!(Kind { Purchase = "purchase", Refund = "refund", Settlement = "settlement", Transfer = "transfer" });
words!(Source { Manual = "manual", Wallet = "wallet", Notification = "notification", Email = "email", Subs = "subs", Other = "other" });
words!(Issue { Duplicate = "duplicate", Amount = "amount", Fx = "fx", Card = "card", Share = "share", Category = "category" });
words!(Excluded { UntrackedCard = "untracked_card", Person = "person" });

impl Kind {
    /// Purchases add and refunds subtract. Settlements and transfers move money already counted or still yours.
    pub fn sign(self) -> i64 {
        match self {
            Kind::Purchase => 1,
            Kind::Refund => -1,
            Kind::Settlement | Kind::Transfer => 0,
        }
    }
}

/// Largest amount accepted: anything above is a reading mistake.
pub const MAX_CENTS: i64 = 10_000_000_000;

/// The stored facts that decide what a payment does.
pub struct Facts {
    pub kind: Kind,
    pub amount_cents: Option<i64>,
    pub eur_cents: Option<i64>,
    pub mine_cents: Option<i64>,
    pub has_card: bool,
    /// Entered by the person, who may have paid in cash.
    pub manual: bool,
    pub card_answered: bool,
    pub share_open: bool,
    pub duplicate_open: bool,
    pub has_category: bool,
    pub excluded: Option<Excluded>,
    pub deleted: bool,
}

pub struct Verdict {
    pub issues: Vec<Issue>,
    pub counts: bool,
    /// What it adds to the month: zero when it does not count.
    pub value: i64,
    /// Known euros that would count once the open issues are answered.
    pub waiting: i64,
}

/// The only place that says whether a payment counts. Totals, pockets, history, review and MCP all use it.
pub fn judge(f: &Facts) -> Verdict {
    let mut issues = Vec::new();
    // Excluded and deleted payments ask nothing: there is nothing to decide about them.
    if f.excluded.is_none() && !f.deleted {
        let spending = f.kind.sign() != 0;
        if f.duplicate_open {
            issues.push(Issue::Duplicate);
        }
        if f.amount_cents.is_none() {
            issues.push(Issue::Amount);
        } else if f.eur_cents.is_none() && spending {
            issues.push(Issue::Fx);
        }
        if spending {
            if !f.has_card && !f.manual && !f.card_answered {
                issues.push(Issue::Card);
            }
            if f.share_open && f.kind == Kind::Refund {
                issues.push(Issue::Share);
            }
            if !f.has_category {
                issues.push(Issue::Category);
            }
        }
    }
    let signed = f.kind.sign() * f.mine_cents.or(f.eur_cents).unwrap_or(0);
    let open = f.excluded.is_none() && !f.deleted && f.kind.sign() != 0 && f.eur_cents.is_some();
    let blocked = issues.iter().any(|i| *i != Issue::Category);
    let counts = open && !blocked;
    Verdict {
        issues,
        counts,
        value: if counts { signed } else { 0 },
        waiting: if open && blocked { signed } else { 0 },
    }
}

/// Lowercase words without accents, to compare merchants and phrases.
pub fn normalize(s: &str) -> String {
    let plain: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            c => c,
        })
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect();
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The same shop written two ways: one name appears whole, word by word, inside the other. Empty never matches.
pub fn similar(a: &str, b: &str) -> bool {
    let (a, b) = (normalize(a), normalize(b));
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    if short.is_empty() {
        return false;
    }
    short == long
        || (short.chars().count() >= 3 && format!(" {long} ").contains(&format!(" {short} ")))
}

/// Only a description that is nothing but the phrase (and reference numbers) says what kind of movement it is.
pub fn kind_from_phrase(merchant: &str) -> Option<Kind> {
    const SETTLEMENT: [&str; 7] = [
        "pago tarjeta de credito",
        "pago de tarjeta de credito",
        "recibo tarjeta de credito",
        "recibo de tarjeta de credito",
        "liquidacion tarjeta de credito",
        "liquidacion de tarjeta de credito",
        "liquidacion tarjeta credito",
    ];
    const TRANSFER: [&str; 6] = [
        "traspaso entre cuentas",
        "traspaso entre mis cuentas",
        "traspaso a cuenta propia",
        "transferencia entre cuentas propias",
        "transferencia entre mis cuentas",
        "transferencia a cuenta propia",
    ];
    let text = normalize(merchant)
        .split(' ')
        .filter(|w| !w.chars().all(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ");
    if SETTLEMENT.contains(&text.as_str()) {
        Some(Kind::Settlement)
    } else if TRANSFER.contains(&text.as_str()) {
        Some(Kind::Transfer)
    } else {
        None
    }
}

#[derive(Debug, PartialEq)]
pub struct Money {
    pub cents: i64,
    pub negative: bool,
    /// Only when the text says it.
    pub currency: Option<String>,
}

pub fn currency_code(s: &str) -> Option<String> {
    let s = s.trim();
    match s {
        "€" => Some("EUR".into()),
        "$" => Some("USD".into()),
        "£" => Some("GBP".into()),
        _ if s.len() == 3 && s.chars().all(|c| c.is_ascii_alphabetic()) => {
            Some(s.to_ascii_uppercase())
        }
        _ => None,
    }
}

/// Reads `12,50 €`, `€12.50`, `1.234,56 €`, `1,234.56 USD`, `-5,00 €`. `None` when unreadable or ambiguous.
pub fn parse_money(text: &str) -> Option<Money> {
    // Every kind of space, including the non-breaking ones phones use.
    let mut s: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut negative = false;
    let mut sign = |s: &mut String| {
        if !negative {
            if let Some(rest) = s.strip_prefix(['-', '−']) {
                *s = rest.to_string();
                negative = true;
            } else if let Some(rest) = s.strip_prefix('+') {
                *s = rest.to_string();
            }
        }
    };
    sign(&mut s);
    let is_number = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '−' | '+');
    let start = s.find(is_number)?;
    let end = s.rfind(|c: char| c.is_ascii_digit())? + 1;
    if end <= start {
        return None;
    }
    let (before, rest) = s.split_at(start);
    let (number, after) = rest.split_at(end - start);
    let currency = match (before, after) {
        ("", "") => None,
        (c, "") | ("", c) => Some(currency_code(c)?),
        _ => return None,
    };
    let mut number = number.to_string();
    sign(&mut number);
    Some(Money {
        cents: parse_number(&number)?,
        negative,
        currency,
    })
}

fn parse_number(n: &str) -> Option<i64> {
    if !n.starts_with(|c: char| c.is_ascii_digit())
        || !n
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return None;
    }
    // Which character, if any, separates the decimals.
    let decimal = match (n.rfind('.'), n.rfind(',')) {
        (Some(d), Some(c)) => Some(if d > c { '.' } else { ',' }),
        (None, None) => None,
        _ => {
            let sep = if n.contains('.') { '.' } else { ',' };
            if n.matches(sep).count() > 1 {
                None // Repeated: it can only separate thousands.
            } else {
                match n.len() - n.find(sep)? - 1 {
                    1 | 2 => Some(sep),
                    // `1,234` is a thousand in one country and one and a bit in another.
                    _ => return None,
                }
            }
        }
    };
    let (whole, fraction) = match decimal {
        Some(d) => n.rsplit_once(d)?,
        None => (n, ""),
    };
    if decimal.is_some() && !matches!(fraction.len(), 1 | 2) {
        return None;
    }
    let mut groups = whole.split(['.', ',']);
    let first = groups.next()?;
    let mut digits = first.to_string();
    let grouped = whole.len() != first.len();
    if grouped {
        let sep = whole.chars().find(|c| !c.is_ascii_digit())?;
        if Some(sep) == decimal
            || first.len() > 3
            || first == "0"
            || whole.chars().any(|c| !c.is_ascii_digit() && c != sep)
        {
            return None;
        }
        for g in groups {
            if g.len() != 3 {
                return None;
            }
            digits.push_str(g);
        }
    }
    if digits.is_empty() || digits.len() > 9 {
        return None;
    }
    let cents =
        digits.parse::<i64>().ok()? * 100 + format!("{fraction:0<2}").parse::<i64>().ok()?;
    (cents > 0 && cents <= MAX_CENTS).then_some(cents)
}

/// When a payment happened, in Madrid.
#[derive(Debug, PartialEq, Clone)]
pub struct When {
    pub local: String,
    pub utc: Option<i64>,
    pub date: NaiveDate,
}
impl When {
    pub fn day(date: NaiveDate) -> Self {
        When {
            local: date.to_string(),
            utc: None,
            date,
        }
    }
    fn timed(local: NaiveDateTime, utc: i64) -> Self {
        When {
            local: local.format("%Y-%m-%dT%H:%M:%S").to_string(),
            utc: Some(utc),
            date: local.date(),
        }
    }
    /// Accepts a date, a Madrid local time, or a time with offset (converted to Madrid).
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let when = if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
            When::timed(t.with_timezone(&Madrid).naive_local(), t.timestamp())
        } else if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            When::day(d)
        } else {
            let t = [
                "%Y-%m-%dT%H:%M:%S",
                "%Y-%m-%dT%H:%M",
                "%Y-%m-%d %H:%M:%S",
                "%Y-%m-%d %H:%M",
            ]
            .iter()
            .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())?;
            // In the hour that repeats or does not exist, any reading is at most one hour off.
            let utc = Madrid
                .from_local_datetime(&t)
                .earliest()
                .map_or_else(|| t.and_utc().timestamp() - 3600, |z| z.timestamp());
            When::timed(t, utc)
        };
        use chrono::Datelike;
        (2000..2100).contains(&when.date.year()).then_some(when)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn money(s: &str) -> Option<(i64, bool, Option<&'static str>)> {
        parse_money(s).map(|m| (m.cents, m.negative, m.currency.map(|c| &*c.leak())))
    }
    #[test]
    fn readable_amounts() {
        for (text, cents, negative, currency) in [
            ("12,50 €", 1250, false, Some("EUR")),
            ("€12.50", 1250, false, Some("EUR")),
            ("1.234,56 €", 123456, false, Some("EUR")),
            ("1,234.56 USD", 123456, false, Some("USD")),
            ("-5,00 €", 500, true, Some("EUR")),
            ("€-5,00", 500, true, Some("EUR")),
            ("−5 €", 500, true, Some("EUR")),
            ("12 €", 1200, false, Some("EUR")),
            ("12,5", 1250, false, None),
            ("1\u{a0}234,56\u{202f}€", 123456, false, Some("EUR")),
            ("1.234.567 €", 123456700, false, Some("EUR")),
            ("EUR 3,20", 320, false, Some("EUR")),
        ] {
            assert_eq!(money(text), Some((cents, negative, currency)), "{text}");
        }
    }
    #[test]
    fn ambiguous_or_unreadable_amounts_are_never_guessed() {
        for text in [
            "1,234",
            "1.234",
            "1,234 €",
            "",
            "€",
            "gratis",
            "0,00 €",
            "12,505",
            "1,2,3",
            "12.34.56",
            "1.23,45",
            "0.234,50",
            "12 € 3",
            "--5",
            "5-",
            "12,50 EUROS",
            "99999999999999",
            ".50",
            "12,",
            "1.234,567",
        ] {
            assert_eq!(money(text), None, "{text:?}");
        }
    }
    #[test]
    fn madrid_time_crosses_the_year() {
        assert_eq!(
            When::parse("2026-12-31T23:30:00Z").unwrap().local,
            "2027-01-01T00:30:00"
        );
        assert_eq!(
            When::parse("2026-07-31T22:30:00Z").unwrap().local,
            "2026-08-01T00:30:00"
        );
        assert_eq!(When::parse("2026-12-22").unwrap().utc, None);
        assert_eq!(When::parse("ayer"), None);
    }
}
