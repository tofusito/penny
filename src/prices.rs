//! Public prices of investments. Two fixed addresses, one quote per request and nothing else about the person.
//! Whatever comes back is untrusted: it is read by small pure functions and checked again before saving.
use crate::{domain::*, wealth, App};
use chrono::NaiveDate;
use chrono_tz::Europe::Madrid;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{future::Future, pin::Pin, time::Duration};

/// A quote is asked about at most this often.
const EVERY: i64 = 6 * 3600;
const LIMIT: usize = 2 * 1024 * 1024;
const DOLLAR: &str = "EURUSD=X";

/// Brings the page of a quote. Tests use a fake: only the real one touches the network.
pub trait Prices: Send + Sync {
    fn fetch<'a>(
        &'a self,
        quote: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>>;
}

#[derive(Debug, PartialEq)]
pub struct Found {
    /// Millionths, in `currency`.
    pub price: i64,
    pub currency: String,
    pub date: NaiveDate,
}

/// The fund page of the Financial Times for `ISIN:EUR`.
pub fn read_fund(page: &str, isin: &str) -> Option<Found> {
    // The page must be about what was asked.
    if !page.contains(&format!(", {isin}:EUR summary")) {
        return None;
    }
    let after = &page[page.find(">Price (")? + ">Price (".len()..];
    let currency = after.get(..3)?;
    let after = after
        .get(3..)?
        .strip_prefix(r#")</span><span class="mod-ui-data-list__value">"#)?;
    let (number, rest) = after.split_once('<')?;
    let rest = &rest[rest.find(", as of ")? + ", as of ".len()..];
    let date = NaiveDate::parse_from_str(rest.get(..11)?, "%b %d %Y").ok()?;
    Some(Found {
        price: parse_decimal(&number.replace(',', "")).filter(|p| *p > 0)?,
        currency: currency.into(),
        date,
    })
}

/// The Yahoo Finance chart answer.
pub fn read_chart(body: &str, symbol: &str) -> Option<Found> {
    #[derive(Deserialize)]
    struct Body<'a> {
        #[serde(borrow)]
        chart: Chart<'a>,
    }
    #[derive(Deserialize)]
    struct Chart<'a> {
        #[serde(borrow)]
        result: Vec<Outcome<'a>>,
    }
    #[derive(Deserialize)]
    struct Outcome<'a> {
        #[serde(borrow)]
        meta: Meta<'a>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Meta<'a> {
        symbol: String,
        currency: String,
        /// The number as written, never through floating point.
        #[serde(borrow)]
        regular_market_price: &'a RawValue,
        regular_market_time: i64,
    }
    let body: Body = serde_json::from_str(body).ok()?;
    let meta = body.chart.result.into_iter().next()?.meta;
    if !meta.symbol.eq_ignore_ascii_case(symbol) {
        return None;
    }
    let time = chrono::DateTime::from_timestamp(meta.regular_market_time, 0)?;
    Some(Found {
        price: parse_decimal(meta.regular_market_price.get()).filter(|p| *p > 0)?,
        currency: meta.currency,
        date: time.with_timezone(&Madrid).date_naive(),
    })
}

async fn look_up(reader: &dyn Prices, quote: &str) -> Option<Found> {
    let page = reader.fetch(quote).await?;
    if is_isin(quote) {
        read_fund(&page, quote)
    } else {
        read_chart(&page, quote)
    }
}

/// Asks about the quotes that are due and saves what can be trusted. A failure keeps the last price.
/// The database is never locked while waiting for the network.
pub async fn refresh(app: &App, reader: &dyn Prices, now: i64) {
    let due = wealth::take_due(&mut app.db(), now, now - EVERY);
    let Ok(due) = due else {
        return eprintln!("No se han podido revisar los precios.");
    };
    // The dollar rate is asked for once per round, and only if something is in dollars.
    let mut rate: Option<Option<i64>> = None;
    let mut failed = false;
    for quote in due {
        let Some(found) = look_up(reader, &quote).await else {
            failed = true;
            continue;
        };
        let price = match found.currency.as_str() {
            "EUR" => Some(found.price),
            "USD" => {
                if rate.is_none() {
                    // One euro has been worth between half a dollar and two: anything else is a misreading.
                    let read = look_up(reader, DOLLAR)
                        .await
                        .filter(|r| r.currency == "USD")
                        .map(|r| r.price)
                        .filter(|r| (MICRO / 2..=2 * MICRO).contains(r));
                    rate = Some(read);
                }
                rate.flatten().map(|r| dollars_to_euros(found.price, r))
            }
            _ => None,
        };
        let today = app.now().today;
        let saved = price
            .filter(|_| (found.date - today).num_days() <= 1)
            .is_some_and(|p| wealth::set_price(&mut app.db(), &quote, p, found.date).is_ok());
        failed |= !saved;
    }
    // Without names: what someone holds is private.
    if failed {
        eprintln!("Algún precio no se ha podido actualizar; se conserva el último.");
    }
    let today = app.now().today;
    if wealth::snapshot(&mut app.db(), today).is_err() {
        eprintln!("No se ha podido guardar el historial de hoy.");
    }
}

/// The real reader.
pub struct Web(reqwest::Client);
impl Web {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .expect("cliente HTTP");
        Web(client)
    }
    async fn get(&self, quote: &str) -> Option<String> {
        // The only two hosts there are. Each got the User-Agent it accepted when it was checked.
        let (mut url, agent) = if is_isin(quote) {
            let url = reqwest::Url::parse_with_params(
                "https://markets.ft.com/data/funds/tearsheet/summary",
                [("s", format!("{quote}:EUR"))],
            );
            (url.ok()?, "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36")
        } else {
            let url = reqwest::Url::parse("https://query1.finance.yahoo.com/v8/finance/chart/");
            (url.ok()?, "Mozilla/5.0")
        };
        if !is_isin(quote) {
            // Quotes are already limited to letters, digits and `.=^-`, starting with no dot.
            url.path_segments_mut().ok()?.pop_if_empty().push(quote);
        }
        let request = self.0.get(url).header(reqwest::header::USER_AGENT, agent);
        let mut response = request.send().await.ok()?;
        if response.status() != reqwest::StatusCode::OK {
            return None;
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if body.len() + chunk.len() > LIMIT {
                return None;
            }
            body.extend_from_slice(&chunk);
        }
        Some(String::from_utf8_lossy(&body).into_owned())
    }
}
impl Prices for Web {
    fn fetch<'a>(
        &'a self,
        quote: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(self.get(quote))
    }
}
