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
words!(Category {
    Casa = "casa", Super = "super", Fuera = "fuera", Transporte = "transporte", Moto = "moto", Suscripciones = "suscripciones",
    Ocio = "ocio", Compras = "compras", Ropa = "ropa", Tecnologia = "tecnologia", Salud = "salud", Deporte = "deporte",
    Cuidado = "cuidado", Regalos = "regalos", Formacion = "formacion", Mascota = "mascota", Seguros = "seguros", Viajes = "viajes",
    // The monthly bill of a credit card.
    Credito = "credito", Otros = "otros"
});
words!(Kind {
    Purchase = "purchase", Refund = "refund", Settlement = "settlement", Transfer = "transfer",
    // Somebody pays the person their part of a purchase.
    Payback = "payback",
    // Money that is new: a sale, a present.
    Income = "income"
});
words!(Source { Manual = "manual", Wallet = "wallet", Notification = "notification", Email = "email", Subs = "subs", Other = "other" });
words!(Issue { Duplicate = "duplicate", Amount = "amount", Fx = "fx", Card = "card", Share = "share", Category = "category", Purchase = "purchase" });
words!(Excluded { UntrackedCard = "untracked_card", Person = "person" });
// What each account is for. `reserve` is put aside for the bills and `bills` is where they are charged.
words!(Group {
    Daily = "daily", Savings = "savings", Reserve = "reserve", Bills = "bills", Emergency = "emergency", Investment = "investment"
});

impl Kind {
    /// Purchases add and refunds subtract. Settlements and transfers move money already counted or still yours.
    /// A payback lowers its purchase instead, and income is never spending.
    pub fn sign(self) -> i64 {
        match self {
            Kind::Purchase => 1,
            Kind::Refund => -1,
            Kind::Settlement | Kind::Transfer | Kind::Payback | Kind::Income => 0,
        }
    }
    /// Money received that is not a refund: it has no card, category or share.
    pub fn received(self) -> bool {
        matches!(self, Kind::Payback | Kind::Income)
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
    /// What others have paid back of this purchase.
    pub back_cents: i64,
    /// A payback whose purchase is not known, or is gone.
    pub purchase_open: bool,
    pub has_card: bool,
    /// Entered by the person, who may have paid in cash.
    pub manual: bool,
    pub card_answered: bool,
    pub share_open: bool,
    pub duplicate_open: bool,
    pub has_category: bool,
    /// Paid with a card whose monthly bill is what counts.
    pub on_bill: bool,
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
    /// The person's part, less what others paid back.
    pub own: i64,
    /// Euros that came in as a payback or income. Never part of the spending.
    pub received: i64,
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
        } else if f.eur_cents.is_none() && (spending || f.kind.received()) {
            issues.push(Issue::Fx);
        }
        if f.kind == Kind::Payback && f.purchase_open {
            issues.push(Issue::Purchase);
        }
        if spending {
            if !f.has_card && !f.manual && !f.card_answered {
                issues.push(Issue::Card);
            }
            if f.share_open && f.kind == Kind::Refund && !f.on_bill {
                issues.push(Issue::Share);
            }
            if !f.has_category && !f.on_bill {
                issues.push(Issue::Category);
            }
        }
    }
    // What others pay back covers their part first, so a purchase already shared is not lowered twice.
    let mut own = f.mine_cents.or(f.eur_cents).unwrap_or(0);
    if let (Kind::Purchase, Some(eur)) = (f.kind, f.eur_cents) {
        own = own.min((eur - f.back_cents).max(0));
    }
    let signed = f.kind.sign() * own;
    let live = f.excluded.is_none() && !f.deleted;
    let open = live && f.kind.sign() != 0 && f.eur_cents.is_some() && !f.on_bill;
    // The money came in even when nobody knows yet which purchase it was for.
    let arrived = live && f.kind.received() && issues.iter().all(|i| *i == Issue::Purchase);
    let blocked = issues.iter().any(|i| *i != Issue::Category);
    let counts = open && !blocked;
    Verdict {
        issues,
        counts,
        value: if counts { signed } else { 0 },
        waiting: if open && blocked { signed } else { 0 },
        own,
        received: f.eur_cents.filter(|_| arrived).unwrap_or(0),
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
    read_money(text).filter(|m| m.cents > 0)
}

/// An account balance: the same reader, but zero is a real balance.
pub fn parse_balance(text: &str) -> Option<Money> {
    read_money(text)
}

fn read_money(text: &str) -> Option<Money> {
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
    (cents <= MAX_CENTS).then_some(cents)
}

/// Units and prices are whole millionths, so that no value ever goes through floating point.
pub const MICRO: i64 = 1_000_000;
pub const MAX_UNITS: i64 = 1_000_000_000 * MICRO;
pub const MAX_PRICE: i64 = 10_000_000 * MICRO;

/// `64.11` as millionths, rounded half up. Digits and one point only.
pub fn parse_decimal(text: &str) -> Option<i64> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(fraction) || whole.len() > 12 {
        return None;
    }
    let six: String = fraction.chars().chain("000000".chars()).take(6).collect();
    let up = fraction.as_bytes().get(6).is_some_and(|d| *d >= b'5');
    Some(whole.parse::<i64>().ok()? * MICRO + six.parse::<i64>().ok()? + i64::from(up))
}

/// The decimal text of a number of millionths, with at least `places` decimals.
pub fn format_decimal(micro: i64, places: usize) -> String {
    let fraction = format!("{:06}", micro % MICRO);
    let keep = fraction.trim_end_matches('0').len().max(places);
    let whole = micro / MICRO;
    if keep == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{}", &fraction[..keep])
    }
}

/// `numerator / denominator`, rounded half up. Both positive or zero.
fn divide(numerator: i128, denominator: i128) -> i64 {
    i64::try_from((numerator + denominator / 2) / denominator).unwrap_or(i64::MAX)
}
/// Cents that `units` are worth at `price`, rounded half up.
pub fn value_cents(units: i64, price: i64) -> i64 {
    divide(i128::from(units) * i128::from(price), 10_000_000_000)
}
/// The units that `cents` buy at `price`.
pub fn units_for(cents: i64, price: i64) -> i64 {
    divide(i128::from(cents.max(0)) * 10_000_000_000, price.into())
}
/// A price in dollars as euros, `rate` being the dollars that one euro costs.
pub fn dollars_to_euros(price: i64, rate: i64) -> i64 {
    divide(i128::from(price) * i128::from(MICRO), rate.into())
}

/// Two letters, nine letters or digits and a valid check digit.
pub fn is_isin(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 12
        || !b[..2].iter().all(u8::is_ascii_uppercase)
        || !b[2..11]
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        || !b[11].is_ascii_digit()
    {
        return false;
    }
    // Luhn over the digits, each letter being the two digits of 10 to 35.
    let digits: Vec<u32> = s
        .chars()
        .filter_map(|c| c.to_digit(36))
        .flat_map(|n| {
            if n < 10 {
                vec![n]
            } else {
                vec![n / 10, n % 10]
            }
        })
        .collect();
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| {
            if i % 2 == 1 {
                d * 2 / 10 + d * 2 % 10
            } else {
                *d
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

/// An ISIN or a market symbol such as `NVD.DE`, in capitals. It ends up in an address: nothing else passes.
pub fn read_quote(s: &str) -> Option<String> {
    let q = s.trim().to_ascii_uppercase();
    let first = q.chars().next()?;
    let ok = q.len() <= 20
        && (first.is_ascii_alphanumeric() || first == '^')
        && q.chars()
            .all(|c| c.is_ascii_alphanumeric() || ".=^-".contains(c));
    ok.then_some(q)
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
    fn units_and_prices_are_exact_and_round_half_up() {
        assert_eq!(parse_decimal("3.5"), Some(3_500_000));
        assert_eq!(parse_decimal("171.25999950"), Some(171_260_000));
        assert_eq!(parse_decimal("0.0000004999"), Some(0));
        for bad in ["", ".5", "5.", "1,5", "-1", "1e3", "1.2.3"] {
            assert_eq!(parse_decimal(bad), None, "{bad}");
        }
        assert_eq!(format_decimal(3_500_000, 0), "3.5");
        assert_eq!(format_decimal(3_000_000, 0), "3");
        assert_eq!(format_decimal(12_500_000, 2), "12.50");
        assert_eq!(format_decimal(1, 2), "0.000001");
        // Exactly half a cent goes up; a hair below does not. 2.675 is the classic float trap.
        assert_eq!(value_cents(MICRO, 2_675_000), 268);
        assert_eq!(value_cents(MICRO, 2_674_999), 267);
        assert_eq!(value_cents(MAX_UNITS, MAX_PRICE), 1_000_000_000_000_000_000);
        assert_eq!(units_for(10_000, 3 * MICRO), 33_333_333);
        assert_eq!(value_cents(units_for(10_000, 3 * MICRO), 3 * MICRO), 10_000);
        assert_eq!(dollars_to_euros(117 * MICRO, 1_170_000), 100 * MICRO);
    }
    #[test]
    fn quotes() {
        assert!(is_isin("IE00B03HCZ61") && is_isin("US0378331005"));
        assert!(!is_isin("IE00B03HCZ62") && !is_isin("NVD.DE"));
        assert_eq!(read_quote(" nvd.de "), Some("NVD.DE".into()));
        for bad in ["", "..", "A/B", "A?x=1", "A B", "ABCDEFGHIJKLMNOPQRSTU"] {
            assert_eq!(read_quote(bad), None, "{bad}");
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
