//! Dates and Madrid time. Text is read here by hand: `jiff`'s own readers accept other forms
//! (basic `20261222`, time zone names, a comma before the fraction), and what the server takes
//! and refuses must not depend on the library.
use jiff::civil::{date, Date, DateTime};
use jiff::tz::{AmbiguousOffset, Offset, TimeZone, TimeZoneDatabase};
use jiff::Timestamp;
use std::sync::LazyLock;

/// Madrid rules from the copy built into the binary: the server's image has no time zone files.
static MADRID: LazyLock<TimeZone> = LazyLock::new(|| {
    TimeZoneDatabase::bundled()
        .get("Europe/Madrid")
        .expect("Europe/Madrid is built in")
});

/// The date and time in Madrid at an instant.
pub(crate) fn in_madrid(at: Timestamp) -> DateTime {
    MADRID.to_datetime(at)
}

/// The instant of a Madrid time. An hour that happens twice is the first of the two;
/// one that the clocks jump over is read with summer time.
pub(crate) fn from_madrid(local: DateTime) -> i64 {
    let at = |offset: Offset| offset.to_timestamp(local).map(Timestamp::as_second);
    match MADRID.to_ambiguous_timestamp(local).offset() {
        AmbiguousOffset::Unambiguous { offset } => at(offset),
        AmbiguousOffset::Fold { before, .. } => at(before),
        AmbiguousOffset::Gap { .. } => at(Offset::UTC).map(|s| s - 3600),
    }
    .unwrap_or_default()
}

/// `YYYY-MM-DD`, with four digits for the year also before year zero.
pub(crate) fn day_text(d: Date) -> String {
    let sign = if d.year() < 0 { "-" } else { "" };
    let year = d.year().unsigned_abs();
    format!("{sign}{year:04}-{:02}-{:02}", d.month(), d.day())
}

/// Between `min` and `max` digits, as many as there are.
fn number(s: &mut &str, min: usize, max: usize) -> Option<i64> {
    let n = s.bytes().take(max).take_while(u8::is_ascii_digit).count();
    if n < min {
        return None;
    }
    let (digits, rest) = s.split_at(n);
    *s = rest;
    digits.parse().ok()
}

fn literal(s: &mut &str, c: char) -> Option<()> {
    *s = s.strip_prefix(c)?;
    Some(())
}

/// A number of up to two digits, with spaces allowed before it.
fn field(s: &mut &str) -> Option<i8> {
    *s = s.trim_start();
    i8::try_from(number(s, 1, 2)?).ok()
}

/// A year: four digits at most, or any number of them after a sign.
fn year(s: &mut &str) -> Option<i64> {
    *s = s.trim_start();
    if literal(s, '-').is_some() {
        number(s, 1, usize::MAX).map(|y| -y)
    } else if literal(s, '+').is_some() {
        number(s, 1, usize::MAX)
    } else {
        number(s, 1, 4)
    }
}

fn civil(year: i64, month: i8, day: i8) -> Option<Date> {
    Date::new(i16::try_from(year).ok()?, month, day).ok()
}

fn date_part(s: &mut &str) -> Option<Date> {
    let y = year(s)?;
    literal(s, '-')?;
    let m = field(s)?;
    literal(s, '-')?;
    civil(y, m, field(s)?)
}

/// A date on its own: `2026-12-22`.
pub(crate) fn parse_date(mut s: &str) -> Option<Date> {
    let d = date_part(&mut s)?;
    s.is_empty().then_some(d)
}

/// A time with no zone: `2026-12-22T09:14`, with a space instead of the `T`, with or without
/// seconds. Second 60 is a leap second, returned apart as `true` with 59 in its place.
pub(crate) fn parse_local(mut s: &str) -> Option<(DateTime, bool)> {
    let s = &mut s;
    let d = date_part(s)?;
    if literal(s, 'T').is_none() {
        *s = s.trim_start();
    }
    let hour = field(s)?;
    literal(s, ':')?;
    let minute = field(s)?;
    let second = match literal(s, ':') {
        Some(()) => field(s)?,
        None => 0,
    };
    if !s.is_empty() || second > 60 {
        return None;
    }
    let t = DateTime::new(
        d.year(),
        d.month(),
        d.day(),
        hour,
        minute,
        second.min(59),
        0,
    )
    .ok()?;
    Some((t, second == 60))
}

/// An RFC 3339 instant, whole seconds only. The flag is true for a leap second.
pub(crate) fn parse_instant(s: &str) -> Option<(Timestamp, bool)> {
    let b = s.as_bytes();
    // `YYYY-MM-DDTHH:MM:SS`, every field at its full width.
    let shape = b.get(..19)?.iter().enumerate().all(|(i, c)| match i {
        4 | 7 => *c == b'-',
        10 => matches!(c, b'T' | b't' | b' '),
        13 | 16 => *c == b':',
        _ => c.is_ascii_digit(),
    });
    if !shape {
        return None;
    }
    let two = |i: usize| ((b[i] - b'0') * 10 + (b[i + 1] - b'0')) as i8;
    let y = i16::from(two(0)) * 100 + i16::from(two(2));
    let second = two(17);
    let d = Date::new(y, two(5), two(8)).ok()?;
    if second > 60 {
        return None;
    }
    let local = DateTime::new(y, d.month(), d.day(), two(11), two(14), second.min(59), 0).ok()?;

    let mut rest = &s[19..];
    if literal(&mut rest, '.').is_some() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        rest = &rest[digits..];
    }
    let offset = if matches!(rest, "Z" | "z") {
        0
    } else {
        let sign = match rest.chars().next()? {
            '+' => 1,
            '-' | '\u{2212}' => -1,
            _ => return None,
        };
        let z = &rest.as_bytes()[rest.chars().next()?.len_utf8()..];
        let [h1 @ b'0'..=b'9', h2 @ b'0'..=b'9', b':', m1 @ b'0'..=b'5', m2 @ b'0'..=b'9'] = *z
        else {
            return None;
        };
        let hours = i64::from((h1 - b'0') * 10 + (h2 - b'0'));
        let minutes = i64::from((m1 - b'0') * 10 + (m2 - b'0'));
        if hours > 23 {
            return None;
        }
        sign * (hours * 3600 + minutes * 60)
    };
    let utc = Offset::UTC.to_timestamp(local).ok()?.as_second() - offset;
    Some((Timestamp::from_second(utc).ok()?, second == 60))
}

/// The date of a fund page, `Dec 22 2026`.
pub(crate) fn parse_page_date(s: &str) -> Option<Date> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let name = s.get(..3)?;
    let month = MONTHS.iter().position(|m| name.eq_ignore_ascii_case(m))? as i8 + 1;
    let mut s = &s[3..];
    let day = field(&mut s)?;
    let y = year(&mut s)?;
    s.is_empty().then(|| civil(y, month, day))?
}

/// A day written exactly as `YYYY-MM-DD`, as days from 2000-01-01, and its year. Years past what a
/// `Date` holds are taken too, as the server always has: the calendar repeats every 400 years.
pub(crate) fn exact_day(s: &str) -> Option<(i64, i64)> {
    const LIMIT: i64 = 262_142;
    let mut rest = s;
    let y = year(&mut rest)?;
    literal(&mut rest, '-')?;
    let m = field(&mut rest)?;
    literal(&mut rest, '-')?;
    let d = field(&mut rest)?;
    if !(-LIMIT - 1..=LIMIT).contains(&y) {
        return None;
    }
    let sign = match y {
        ..0 => "-",
        10_000.. => "+",
        _ => "",
    };
    if s != format!("{sign}{:04}-{m:02}-{d:02}", y.unsigned_abs()) {
        return None;
    }
    let same = date(2000, 1, 1).year() + i16::try_from(y.rem_euclid(400)).ok()?;
    let within = Date::new(same, m, d).ok()?.since(date(2000, 1, 1)).ok()?;
    // Counted from 2000-01-01.
    let cycles = y.div_euclid(400) - 5;
    Some((cycles * 146_097 + i64::from(within.get_days()), y))
}
