//! Decides what may leave this computer for a cloud AI, and shows it exactly.
//! Nothing is taken along unasked: only the question and the code files the
//! owner named. Business records, private folders and files with credentials
//! are refused; credentials, email addresses, account and card numbers inside
//! a text are taken out, and names, addresses and similar as far as they are
//! recognised. Finding them is a help, not a proof: that is why the owner
//! reads the exact text before it may go.
use super::{files, privacy::{self, Words}, redact::redact, store::R, work, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const MOST: usize = 200_000;
/// Kinds of files that usually hold records of people or business, not code.
const RECORDS: &[&str] = &["csv", "tsv", "xls", "xlsx", "ods", "doc", "docx", "odt", "pdf", "ppt", "pptx", "eml", "msg", "mbox", "ics", "vcf", "db", "sqlite", "sqlite3", "mdb", "accdb", "dump", "bak", "parquet", "log"];
const FOLDERS: &[&str] = &["customers", "customer-data", "clients", "invoices", "contracts", "payroll", "salaries", "finance", "accounting", "hr", "personnel", "confidential", "private"];

pub(super) fn private(db: &Connection, project: &str) -> R<Vec<String>> { Ok(work::data(db, project, "sharing")?["private"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect()) }
/// Why a file stays here, or nothing.
pub(super) fn stays(path: &str, private: &[String]) -> Option<&'static str> {
    let p = path.replace('\\', "/").to_lowercase();
    let p = p.trim_start_matches("./");
    if private.iter().any(|x| { let x = x.to_lowercase(); let x = x.trim_end_matches('/'); p == x || p.starts_with(&format!("{x}/")) }) { return Some("SHARE_PRIVATE") }
    let mut parts: Vec<&str> = p.split('/').collect();
    let name = parts.pop().unwrap_or("");
    if name.rsplit_once('.').is_some_and(|(_, e)| RECORDS.contains(&e)) || parts.iter().any(|f| FOLDERS.contains(f)) { return Some("SHARE_RECORDS") }
    None
}
fn digits(t: &str) -> Vec<u32> { t.chars().filter_map(|c| c.to_digit(10)).collect() }
fn card(t: &str) -> bool {
    let d = digits(t);
    (13..=19).contains(&d.len()) && d.iter().any(|x| *x != d[0]) && d.iter().rev().enumerate().map(|(n, x)| if n % 2 == 1 { let y = x * 2; if y > 9 { y - 9 } else { y } } else { *x }).sum::<u32>() % 10 == 0
}
fn iban(t: &str) -> bool {
    let c: Vec<char> = t.chars().filter(|c| *c != ' ').collect();
    if !(15..=34).contains(&c.len()) || !c.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) || !c[..2].iter().all(char::is_ascii_uppercase) || !c[2..4].iter().all(char::is_ascii_digit) { return false }
    c[4..].iter().chain(&c[..4]).fold(0u64, |r, c| { let v = u64::from(c.to_digit(36).unwrap_or(0)); (r * if v > 9 { 100 } else { 10 } + v) % 97 }) == 1
}
fn email(w: &str) -> bool {
    let Some((a, b)) = w.split_once('@') else { return false };
    let last = b.rsplit('.').next().unwrap_or("");
    !a.is_empty() && b.contains('.') && !b.starts_with('.') && last.len() >= 2 && last.chars().all(|c| c.is_ascii_alphabetic()) && b.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}
/// Replaces what the test recognises, also when other words stand next to it.
fn swap(line: &str, allowed: fn(char) -> bool, is: fn(&str) -> bool, with: &str) -> String {
    let (mut out, mut run) = (String::new(), String::new());
    let end = |run: &mut String, out: &mut String| {
        let words: Vec<&str> = run.split(' ').collect();
        let mut from = 0;
        while from < words.len() {
            let hit = (from..words.len().min(from + 12)).rev().find_map(|to| { let all = words[from..=to].join(" "); let core = all.trim_matches(['.', '-', '_', '+']); (!core.is_empty() && is(core)).then(|| (to, all.replacen(core, with, 1))) });
            if from > 0 { out.push(' ') }
            match hit { Some((to, t)) => { out.push_str(&t); from = to + 1 } None => { out.push_str(words[from]); from += 1 } }
        }
        run.clear();
    };
    for c in line.chars() { if allowed(c) { run.push(c) } else { end(&mut run, &mut out); out.push(c) } }
    end(&mut run, &mut out);
    out
}
/// The text without what must not leave, and what was taken out on which line.
pub(super) fn clean(text: &str, words: &Words) -> (String, Vec<Value>) {
    let mut found = Vec::new();
    let lines: Vec<String> = redact(text).split('\n').enumerate().map(|(n, line)| {
        if line.contains("[redacted") { found.push(json!({"line":n + 1,"what":"secret"})) }
        let mut line = line.to_owned();
        for (what, allowed, is, with) in [
            ("email", (|c: char| c.is_ascii_alphanumeric() || "@._%+-".contains(c)) as fn(char) -> bool, email as fn(&str) -> bool, "[email]"),
            ("account", |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == ' ', iban, "[account]"),
            ("card", |c: char| c.is_ascii_digit() || c == ' ' || c == '-', card, "[card]"),
        ] {
            let next = swap(&line, allowed, is, with);
            if next != line { found.push(json!({"line":n + 1,"what":what})); line = next }
        }
        line
    }).collect();
    let (text, people) = privacy::hide(&lines.join("\n"), words);
    found.extend(people.into_iter().map(|(line, what)| json!({"line":line,"what":what})));
    found.sort_by_key(|f| f["line"].as_u64());
    (text, found)
}
/// A text in pieces of about this size, cut at the end of a line.
fn pieces(t: &str, size: usize) -> Vec<&str> {
    let (mut all, mut from, mut at) = (Vec::new(), 0, 0);
    for l in t.split_inclusive('\n') { at += l.len(); if at - from >= size { all.push(&t[from..at]); from = at } }
    if from < t.len() { all.push(&t[from..]) }
    all
}
/// Everything that would leave, word for word.
pub(super) struct Packet { pub text: String, pub files: Vec<String>, pub report: Value, pub digest: String }
impl Assistant {
    pub(super) fn packet(&self, project: &str, question: &str, wanted: &[String]) -> R<Packet> {
        let root = self.project_root(project)?;
        let (private, words) = { let db = self.inner.db()?; (private(&db, project)?, Words::of(&db, project)?) };
        let question = question.trim();
        if question.is_empty() || question.len() > 20_000 || wanted.len() > 30 { return Err("SHARE_REJECTED") }
        let (mut text, removed) = clean(question, &words);
        let mut report = json!({"question":removed,"files":[],"refused":[]});
        let mut paths: Vec<String> = Vec::new();
        for path in wanted.iter().map(|p| p.trim().replace('\\', "/")).filter(|p| !p.is_empty()) {
            if paths.contains(&path) { continue }
            let read = match stays(&path, &private) { Some(why) => Err(why), None => files::read_text(&root, &path) };
            match read {
                Ok(t) => {
                    let (t, removed) = clean(&t, &words);
                    text.push_str(&format!("\n\nFile {path}:\n{t}"));
                    if let Some(f) = report["files"].as_array_mut() { f.push(json!({"path":path,"size":t.len(),"removed":removed})) }
                    paths.push(path);
                }
                Err(why) => if let Some(r) = report["refused"].as_array_mut() { r.push(json!({"path":path,"why":why})) },
            }
        }
        if text.len() > MOST { return Err("SHARE_TOO_LARGE") }
        let digest = files::sha(text.as_bytes());
        Ok(Packet { text, files: paths, report, digest })
    }
    pub(super) fn cloud_preview(&self, project: &str, question: &str, wanted: &[String]) -> R<Value> {
        let p = self.packet(project, question, wanted)?;
        let costs = super::online::costs(&*self.inner.db()?, &p.text);
        Ok(json!({"costs":costs,"text":p.text,"digest":p.digest,"report":p.report,"system":super::cloud::SYSTEM}))
    }
    /// A model on this computer reads the text for what the fixed rules missed.
    /// Only words that really stand there count; the owner decides about them.
    pub(super) fn cloud_look(&self, project: &str, question: &str, wanted: &[String]) -> R<Value> {
        let p = self.packet(project, question, wanted)?;
        let keep = Words::of(&*self.inner.db()?, project)?.keep;
        self.draft_later(project, "look", &p.digest.clone(), move |me, stop| {
            let (model, max) = me.inner.writer(false)?;
            // Pieces a small model can read with care.
            let (mut words, mut read) = (Vec::<String>::new(), 0);
            for piece in pieces(&p.text, 3000).into_iter().take(12) {
                if let Some(code) = stop() { return Err(code) }
                let v = me.inner.ask_model(&model, max, "The text goes to a stranger. List every private detail about a person or a customer that still stands in it: names of people and customers, addresses, telephone numbers, dates of birth, account numbers. Copy each exactly as written. Do not list names of programs, files, functions or variables, and no marks like [name]. If there is nothing, give an empty list.", piece, &json!({"private":{"type":"array","items":{"type":"string"}}}), stop)?;
                words.extend(v["private"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|w| w.trim().to_owned()));
                read += piece.len();
            }
            let mut seen = std::collections::BTreeSet::new();
            words.retain(|w| (2..=80).contains(&w.chars().count()) && !w.contains(['[', ']', '\n']) && p.text.contains(w.as_str()) && w.chars().any(char::is_alphanumeric) && !keep.contains(w) && seen.insert(w.clone()));
            words.truncate(40);
            Ok(json!({"digest":p.digest,"model":model,"words":words,"part":read < p.text.len()}))
        })
    }
    /// Words that always go out of a text, and words that may stay.
    pub(super) fn cloud_words(&self, project: &str, out: &[String], keep: &[String]) -> R<Value> {
        let tidy = |list: &[String]| -> R<Vec<String>> {
            let mut l: Vec<String> = Vec::new();
            for w in list.iter().map(|w| w.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|w| !w.is_empty()) { if !(2..=80).contains(&w.chars().count()) { return Err("SHARE_WORDS") } if !l.contains(&w) { l.push(w) } }
            if l.len() > 500 { Err("SHARE_WORDS") } else { Ok(l) }
        };
        let (out, keep) = (tidy(out)?, tidy(keep)?);
        let db = self.inner.db()?;
        let mut v = work::data(&db, project, "sharing")?;
        if !v.is_object() { v = json!({}) }
        v["out"] = json!(out); v["keep"] = json!(keep);
        work::put(&db, project, "sharing", &v)?;
        Ok(Value::Null)
    }
    pub(super) fn cloud_private(&self, project: &str, paths: &[String]) -> R<Value> {
        let paths: Vec<String> = paths.iter().map(|p| p.trim().replace('\\', "/").trim_matches('/').to_owned()).filter(|p| !p.is_empty()).collect();
        if paths.len() > 100 || paths.iter().any(|p| p.len() > 300 || p.split('/').any(|x| x == "..")) { return Err("SHARE_REJECTED") }
        let db = self.inner.db()?;
        let mut v = work::data(&db, project, "sharing")?;
        if !v.is_object() { v = json!({}) }
        v["private"] = json!(paths);
        work::put(&db, project, "sharing", &v)?;
        Ok(Value::Null)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_and_private_folders_stay_and_code_may_go() {
        let private = vec!["src/pricing".to_owned()];
        for (path, why) in [("data/orders.CSV", "SHARE_RECORDS"), ("Customers/readme.md", "SHARE_RECORDS"), ("src\\Pricing\\rules.js", "SHARE_PRIVATE"), ("./src/pricing/a.js", "SHARE_PRIVATE")] { assert_eq!(stays(path, &private), Some(why), "{path}") }
        for path in ["src/cart.mjs", "src/pricing.js", "docs/customers.md"] { assert_eq!(stays(path, &private), None, "{path}") }
    }
    #[test]
    fn personal_numbers_and_credentials_are_taken_out_and_code_is_kept() {
        let key = format!("ghp_{}", "a1B2".repeat(9));
        let (t, found) = clean(&format!("mail sam.ali@shop.example now\nIBAN DE89 3704 0044 0532 0130 00.\ncard 12 4111-1111-1111-1111\nconst t = '{key}'\nimport x from '@scope/pkg@18.2.0'; id=1234567890123456"), &Words::default());
        assert_eq!(t.lines().take(3).collect::<Vec<_>>(), ["mail [email] now", "IBAN [account].", "card 12 [card]"]);
        assert!(!t.contains(&key) && t.ends_with("import x from '@scope/pkg@18.2.0'; id=1234567890123456"));
        assert_eq!(found.iter().map(|f| (f["line"].as_i64().unwrap(), f["what"].as_str().unwrap())).collect::<Vec<_>>(), [(1, "email"), (2, "account"), (3, "card"), (4, "secret")]);
        let (t, found) = clean("Ask sam@shop.example or Anna Schmidt,\n12 High Street, about Falcon", &Words { out: vec!["falcon".into()], keep: vec![] });
        assert_eq!((t.as_str(), found.len()), ("Ask [email] or [name],\n[address], about [private]", 4));
        assert_eq!(pieces("ab\ncd\nef", 3), ["ab\n", "cd\n", "ef"]);
    }
}
