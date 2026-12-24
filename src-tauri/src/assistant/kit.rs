//! Which tools a request carries. On a computer without a fast graphics card,
//! reading the description of a tool takes the model about as long as writing
//! an answer, so tools for rare jobs are sent only when the owner's words fit.
//! The others stay within reach: the model sees their names and can get one.
//! This changes what is described, never what is allowed.
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(super) const MORE: &str = "more_tools";
/// Hiding less than this would not be worth the extra step.
const WORTH: usize = 500;
/// Tools for rare jobs, with parts of words that ask for them in the three languages of DAKZO.
const RARE: &[(&str, &[&str])] = &[
    ("test_migration", &["migrat", "sql", "database", "schema", "column", "base de donn", "colonne", "قاعدة", "ترحيل", "عمود"]),
    ("test_local_page", &["browser", "page", "web", "site", "click", "localhost", "http", "button", "screen", "navigateur", "bouton", "écran", "متصفح", "صفحة", "موقع", "زر", "شاشة"]),
    ("run_browser_tests", &["browser", "suite", "end-to-end", "e2e", "navigateur", "متصفح"]),
    ("draft_email", &["mail", "courriel", "letter", "lettre", "write to", "écri", "send", "envoy", "reply", "répon", "بريد", "رسالة", "أرسل", "ارسل", "رد "]),
    ("add_package", &["packag", "librar", "depend", "install", "npm", "pip", "cargo", "crate", "modul", "paquet", "biblioth", "dépend", "حزمة", "مكتبة", "ثبت", "ثبّت", "تثبيت"]),
    ("request_software", &["install", "software", "program", "missing", "logiciel", "manqu", "ثبت", "ثبّت", "تثبيت", "برنامج"]),
    ("resolve_conflict", &["conflict", "merg", "conflit", "fusion", "تعارض", "دمج"]),
    ("search_chats", &["chat", "earlier", "before", "last ", "previous", "again", "remember", "yesterday", "conversation", "discut", "avant", "dernier", "hier", "encore", "محادثة", "سابق", "قبل", "أمس", "تذكر", "مرة أخرى"]),
    ("check_standards", &["standard", "rule", "style", "convention", "lint", "règle", "norme", "معيار", "معايير", "قاعدة", "قواعد"]),
    ("read_checks", &["check", "test", " ci", "build", "fail", "vérif", "échou", "فحص", "اختبار", "فشل"]),
];
fn name(t: &Value) -> &str { t["function"]["name"].as_str().unwrap_or("") }

/// The tools to describe for these words of the owner; `got` was asked for by the model.
pub(super) fn fit(all: Vec<Value>, words: &str, got: &BTreeSet<String>) -> Vec<Value> {
    let words = format!(" {} ", words.to_lowercase());
    let wanted = |t: &Value| got.contains(name(t)) || RARE.iter().find(|(n, _)| *n == name(t)).is_none_or(|(_, parts)| parts.iter().any(|p| words.contains(p)));
    let (mut shown, rest): (Vec<Value>, Vec<Value>) = all.iter().cloned().partition(wanted);
    if rest.iter().map(|t| t.to_string().len()).sum::<usize>() < WORTH { return all }
    shown.push(json!({"type":"function","function":{"name":MORE,"description":"Get one of these further tools when the task needs it. It is available from the next step on.","parameters":{"type":"object","properties":{"name":{"type":"string","enum":rest.iter().map(name).collect::<Vec<_>>()}},"required":["name"]}}}));
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rare_tools_are_named_and_described_only_when_the_words_fit() {
        let tool = |n: &str| json!({"type":"function","function":{"name":n,"description":"x".repeat(300)}});
        let all = || vec![tool("read_file"), tool("edit_file"), tool("test_migration"), tool("draft_email"), tool("add_package")];
        let names = |v: &[Value]| v.iter().map(|t| name(t).to_owned()).collect::<Vec<_>>();
        let some = fit(all(), "Replace the word Hello", &BTreeSet::new());
        assert_eq!(names(&some), ["read_file", "edit_file", MORE]);
        assert_eq!(some[2]["function"]["parameters"]["properties"]["name"]["enum"], json!(["test_migration", "draft_email", "add_package"]));
        for (words, tool) in [("Add a COLUMN to the table", "test_migration"), ("Écris un courriel", "draft_email"), ("ثبّت هذه المكتبة", "add_package")] { assert!(names(&fit(all(), words, &BTreeSet::new())).contains(&tool.to_owned()), "{words}") }
        assert_eq!(names(&fit(all(), "", &["draft_email".to_owned()].into())), ["read_file", "edit_file", "draft_email", MORE]);
        // Little to save: nothing is hidden.
        assert_eq!(names(&fit(vec![tool("read_file"), tool("draft_email")], "", &BTreeSet::new())), ["read_file", "draft_email"]);
    }
}
