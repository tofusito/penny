//! Reads a bank notification. The real wording is unverified, so this is small, separate and only
//! takes what is unambiguous. Its examples are made up.
use crate::domain::{normalize, parse_money};

#[derive(Debug, Default, PartialEq)]
pub struct Notice {
    pub amount: Option<String>,
    pub merchant: Option<String>,
    pub card: Option<String>,
    pub refund: bool,
}

fn only<T: PartialEq>(mut found: Vec<T>) -> Option<T> {
    found.dedup();
    (found.len() == 1).then(|| found.remove(0))
}

pub fn read(text: &str) -> Notice {
    let words: Vec<&str> = text.split_whitespace().collect();
    let bare = |w: &str| {
        w.trim_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '(' | ')' | '!' | '¡'))
            .to_string()
    };
    let all = normalize(text);
    // A refused payment moved no money: leave the amount unread so that the person looks at it.
    let refused = ["rechazad", "denegad", "cancelad", "anulad"]
        .iter()
        .any(|w| all.contains(w));

    let mut amounts = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let w = bare(w);
        if !w.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        let marker = |s: &str| matches!(s, "€" | "EUR" | "USD" | "GBP" | "$" | "£");
        let joined = match words.get(i + 1).map(|n| bare(n)) {
            Some(n) if marker(&n) => format!("{w} {n}"),
            _ => w.clone(),
        };
        // Only numbers that carry a currency are amounts: references and dates are not.
        if parse_money(&joined).is_some_and(|m| m.currency.is_some()) {
            amounts.push(joined);
        }
    }

    let mut cards = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let w = bare(w);
        let digits = w.trim_start_matches(['*', '•', '·', 'x', 'X']);
        let masked = digits.len() < w.len();
        let previous = words[..i]
            .iter()
            .rev()
            .take(3)
            .any(|p| normalize(p) == "tarjeta" || p.starts_with(['*', '•']));
        if digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit()) && (masked || previous) {
            cards.push(digits.to_string());
        }
    }

    // The merchant is what follows « en » up to « con », a comma or the end of the sentence.
    let mut merchants = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if !w.eq_ignore_ascii_case("en")
            || i.checked_sub(1)
                .is_some_and(|p| matches!(normalize(words[p]).as_str(), "terminada" | "acabada"))
        {
            continue;
        }
        let mut name = Vec::new();
        for n in &words[i + 1..] {
            if matches!(n.to_lowercase().as_str(), "con" | "el" | "por") {
                break;
            }
            let clean = n.trim_end_matches(['.', ',', ';']);
            name.push(clean);
            if clean.len() < n.len() {
                break;
            }
        }
        if !name.is_empty() {
            merchants.push(name.join(" "));
        }
    }

    Notice {
        amount: if refused { None } else { only(amounts) },
        merchant: only(merchants),
        card: only(cards),
        refund: all.contains("devolucion") || all.contains("reembolso"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn made_up_notices() {
        let n = read("Compra de 12,50 € en CAFE EJEMPLO con tarjeta *1111.");
        assert_eq!(
            (
                n.amount.as_deref(),
                n.merchant.as_deref(),
                n.card.as_deref(),
                n.refund
            ),
            (Some("12,50 €"), Some("CAFE EJEMPLO"), Some("1111"), false)
        );
        let n = read("Devolución de 8€ en TIENDA INVENTADA, tarjeta terminada en 2222");
        assert_eq!(
            (
                n.amount.as_deref(),
                n.merchant.as_deref(),
                n.card.as_deref(),
                n.refund
            ),
            (Some("8€"), Some("TIENDA INVENTADA"), Some("2222"), true)
        );
        // Two amounts: which one was paid is a guess.
        assert_eq!(read("Compra de 5,00 €. Saldo 100,00 €").amount, None);
        assert_eq!(read("Pago de 5,00 € rechazado en BAR").amount, None);
        assert_eq!(read("Tienes un aviso 2026"), Notice::default());
    }
}
