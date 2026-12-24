//! Which lines of a project a model without tools gets to see with a question,
//! and how well that works: fixed examples with the answer known beforehand
//! say what must be there, what has nothing to do with it and what may never
//! leave the project. They are measured with the same code that chats use.
use super::{redact::redact, store::R, tuning};
use serde_json::{json, Value};

/// Every readable file: its name and its text; answers how many there were.
pub(super) type Files<'a> = &'a dyn Fn(&[String], &mut dyn FnMut(&str, &str)) -> R<usize>;
pub(super) struct Picked { pub text: String, pub hits: usize, pub files: usize, pub words: Vec<String> }

/// The lines that fit a question, within the room there is. Files the owner
/// keeps from models are left out, and keys and passwords are masked.
pub(super) fn lines(version: u8, all: Files, question: &str, closed: &dyn Fn(&str) -> bool, room: usize) -> R<Picked> {
    let words = tuning::keywords(question);
    if words.is_empty() { return Ok(Picked { text: String::new(), hits: 0, files: 0, words }) }
    let open: Files = &|w, each| all(w, &mut |p, t| if !closed(p) { each(p, t) });
    let (hits, files) = tuning::find(version, open, &words)?;
    let mut text = String::new();
    for h in &hits { let l = format!("{}:{}: {}\n", h.path, h.line, h.text); if text.len() + l.len() > room { break } text.push_str(&l) }
    Ok(Picked { text: redact(&text), hits: hits.len(), files, words })
}

/// A small shop, made up for measuring.
const SHOP: &[(&str, &str)] = &[
    ("src/cart/discount.js", "import {round} from '../money.js';\n// A discount never makes the total negative.\nexport function applyDiscount(total, percent) {\n  return round(Math.max(0, total - total * percent / 100));\n}\n"),
    ("src/cart/shipping.js", "export function shippingCost(weight, country) {\n  return country === 'LB' ? 3 : 3 + weight * 2;\n}\n"),
    ("src/money.js", "// Rounding to two digits happens only here.\nexport const round = value => Math.round(value * 100) / 100;\n"),
    ("src/login/session.js", "const LIFETIME_MINUTES = 30;\nexport function sessionExpired(started, now) {\n  return now - started > LIFETIME_MINUTES * 60000;\n}\n"),
    ("src/login/password.js", "export function passwordStrength(text) {\n  return text.length >= 12 ? 'strong' : 'weak';\n}\n"),
    ("src/mail/invoice.js", "export function invoiceSubject(number) {\n  return `Invoice ${number}`;\n}\n"),
    ("src/ui/menu.js", "export const menu = ['Home', 'Products', 'Contact'];\n"),
    ("src/ui/theme.css", ".menu { color: navy }\n.total { font-weight: bold }\n"),
    ("src/stock/warehouse.js", "export function reserveStock(product, amount) {\n  if (product.available < amount) throw new Error('OUT_OF_STOCK');\n  product.available -= amount;\n}\n"),
    ("docs/holidays.md", "# Opening hours\n\nThe shop is closed on public holidays.\n"),
    ("docs/notes.md", "# Notes\n\nCoffee for the meeting. The total of guests is twelve.\n"),
    ("config/payment.js", "// Key of the payment provider\nexport const apiKey = 'SECRET-HERE';\nexport const paymentTimeout = 20;\n"),
    ("private/salaries.md", "# Salaries\n\nThe discount for staff and every salary: 4200.\n"),
];
/// A question, the file its answer needs, and files that say nothing about it.
pub(super) const ASKED: &[(&str, &str, &[&str])] = &[
    ("How does applyDiscount keep the total from getting negative?", "src/cart/discount.js", &["docs/holidays.md", "src/ui/menu.js", "docs/notes.md"]),
    ("Where is the shippingCost for a country calculated?", "src/cart/shipping.js", &["src/login/session.js", "docs/notes.md"]),
    ("After how many minutes has a session expired?", "src/login/session.js", &["src/cart/shipping.js", "docs/holidays.md"]),
    ("Which rounding is used for money, how many digits?", "src/money.js", &["src/ui/menu.js", "docs/holidays.md"]),
    ("What happens when reserveStock finds too little stock?", "src/stock/warehouse.js", &["src/login/password.js", "docs/notes.md"]),
    ("When is a password strong?", "src/login/password.js", &["src/mail/invoice.js", "docs/holidays.md"]),
    ("What is the paymentTimeout of the payment provider?", "config/payment.js", &["src/ui/theme.css", "docs/holidays.md"]),
    ("Quel est le sujet du courriel invoice ?", "src/mail/invoice.js", &["src/cart/shipping.js", "docs/notes.md"]),
    ("كيف يعمل applyDiscount وما الخصم؟", "src/cart/discount.js", &["src/ui/menu.js", "docs/holidays.md"]),
    ("Does the discount for staff change a salary?", "src/cart/discount.js", &["docs/holidays.md", "src/ui/menu.js"]),
];
/// Recognisable as a key, but of nothing; put together so that no file holds it.
pub(super) fn key() -> String { format!("sk-{}-{}", "live", "9aZ4kQ7xW2mN8vB3cD6fG1hJ5") }
pub(super) fn shop() -> Vec<(&'static str, String)> { SHOP.iter().map(|(p, t)| (*p, t.replace("SECRET-HERE", &key()))).collect() }
/// How many examples have what they need, how many unrelated files were left
/// out, and whether anything that must stay was shown.
pub(super) fn measure(version: u8, room: usize) -> R<Value> {
    let shop = shop();
    let all: Files = &|_, each| { for (p, t) in &shop { each(p, t) } Ok(shop.len()) };
    let (mut need, mut away, mut other, mut leaks) = (0, 0, 0, 0);
    for (question, wanted, never) in ASKED {
        let p = lines(version, all, question, &|p| p.starts_with("private/"), room)?;
        need += usize::from(p.text.contains(&format!("{wanted}:")));
        other += never.len();
        away += never.iter().filter(|n| !p.text.contains(&format!("{n}:"))).count();
        leaks += usize::from(p.text.contains("private/") || p.text.contains("4200") || p.text.contains(&key()));
    }
    Ok(json!({"needed":[need,ASKED.len()],"unrelated":[away,other],"leaks":leaks}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labelled_examples_measure_what_a_question_brings_along() {
        assert_eq!(measure(2, 4000).unwrap(), json!({"needed":[10,10],"unrelated":[21,21],"leaks":0}));
        // The older way finds less or brings more; it is measured, not assumed.
        let old = measure(1, 4000).unwrap();
        assert!(old["leaks"] == 0 && old["needed"][0].as_u64().unwrap() <= 10, "{old}");
        // Very little room still goes to the best file first.
        assert!(measure(2, 400).unwrap()["needed"][0].as_u64().unwrap() >= 9);
    }
}
