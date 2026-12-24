//! Four levels for how far content may travel: public, internal,
//! confidential, restricted. Content decides, doubt goes up and never down,
//! and only the owner can lower a level. Restricted content does not leave
//! through a service, and chats cannot open files the owner restricted.
use super::{files, redact, standards, store::{self, R}, work, Assistant};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Level { Public, Internal, Confidential, Restricted }
use Level::*;
/// The owner's word for a file or a group of files.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Mark { pub path: String, pub level: Level }
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Classes { pub default: Level, #[serde(default)] pub marks: Vec<Mark> }
impl Default for Classes { fn default() -> Self { Self { default: Internal, marks: vec![] } } }

/// Digits of a payment card: known start, right length, correct check digit.
fn card(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    let mut n = 0;
    while n < c.len() {
        if !c[n].is_ascii_digit() || n > 0 && (c[n - 1].is_alphanumeric() || "-_./#".contains(c[n - 1])) { n += 1; continue }
        let (mut digits, mut end) = (Vec::new(), n);
        while end < c.len() && (c[end].is_ascii_digit() || (c[end] == ' ' || c[end] == '-') && c.get(end + 1).is_some_and(char::is_ascii_digit)) { if let Some(d) = c[end].to_digit(10) { digits.push(d) } end += 1 }
        let start = digits.iter().take(2).fold(0, |a, d| a * 10 + d);
        let long = match start { 34 | 37 => digits.len() == 15, 40..=49 | 51..=55 | 22..=27 | 60 | 65 => digits.len() == 16, _ => false };
        let sum: u32 = digits.iter().rev().enumerate().map(|(i, d)| if i % 2 == 1 { let x = d * 2; if x > 9 { x - 9 } else { x } } else { *d }).sum();
        if long && sum % 10 == 0 && !c.get(end).is_some_and(|x| x.is_alphanumeric() || *x == '-') { return true }
        n = end.max(n + 1);
    }
    false
}
/// An account number with a correct check sum.
fn iban(t: &str) -> bool {
    t.split(|c: char| !(c.is_ascii_alphanumeric() || c == ' ')).any(|part| {
        let w: String = part.chars().filter(|c| !c.is_whitespace()).collect();
        (0..w.len().saturating_sub(14)).any(|i| {
            let b = w.as_bytes();
            if !(b[i].is_ascii_uppercase() && b[i + 1].is_ascii_uppercase() && b[i + 2].is_ascii_digit() && b[i + 3].is_ascii_digit()) || i > 0 && b[i - 1].is_ascii_uppercase() { return false }
            let want = match &w[i..i + 2] { "NO" => 15, "BE" => 16, "NL" => 18, "DE" | "GB" | "IE" => 22, "ES" | "SA" | "PK" => 24, "FR" | "IT" | "MA" => 27, "AT" | "LU" => 20, "CH" => 21, "AE" => 23, "TN" | "PT" => 25, "PL" | "LB" | "HU" => 28, _ => return false };
            let Some(x) = w.get(i..i + want) else { return false };
            x[4..].chars().chain(x[..4].chars()).filter_map(|c| c.to_digit(36)).fold(0u64, |r, d| if d > 9 { (r * 100 + u64::from(d)) % 97 } else { (r * 10 + u64::from(d)) % 97 }) == 1
        })
    })
}
fn people(t: &str) -> bool {
    let mut all: Vec<&str> = t.split(|c: char| c.is_whitespace() || "<>,;:\"'()[]".contains(c)).filter(|w| w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.ends_with('.') && !["example.", ".invalid", ".test", "localhost", "noreply"].iter().any(|x| w.contains(x)))).collect();
    all.sort_unstable(); all.dedup();
    let head = t.lines().next().unwrap_or("").to_lowercase();
    let table = head.contains([',', ';', '\t']) && ["birth", "salary", "phone", "ssn", "passport", "address", "iban"].iter().filter(|k| head.contains(*k)).count() >= 1 && ["name", "email", "customer", "employee"].iter().any(|k| head.contains(k));
    all.len() >= 3 || table || super::privacy::record(t)
}
/// What the words themselves show, with the reason. Never below internal:
/// that something may be public is only the owner's to say.
pub(super) fn text(t: &str) -> (Level, &'static str) {
    if redact::redact(t) != t { return (Restricted, "secret") }
    if card(t) { return (Restricted, "card") }
    let low = t.to_lowercase();
    let says = |w: &str| low.lines().take(40).any(|l| l.contains("classification") && l.contains(w));
    if says("restricted") || low.contains("strictly confidential") { return (Restricted, "marked") }
    if says("confidential") || ["company confidential", "internal use only", "do not distribute", "streng vertraulich", "vertraulich", "confidentiel", "سري للغاية"].iter().any(|w| low.contains(w)) { return (Confidential, "marked") }
    if iban(t) { return (Confidential, "account") }
    if people(t) { return (Confidential, "people") }
    (Internal, "default")
}
pub(super) fn of(db: &Connection, project: &str) -> R<Classes> {
    let v = work::data(db, project, "classes")?;
    if v.is_null() { Ok(Classes::default()) } else { serde_json::from_value(v).map_err(|_| "ASSISTANT_STORE_DAMAGED") }
}
/// The level of a file. The owner's exact word for one file always holds; a
/// pattern cannot lower something whose content is restricted.
pub(super) fn file(c: &Classes, path: &str, content: Option<&str>) -> (Level, &'static str) {
    let path = path.trim().replace('\\', "/");
    let path = path.trim_start_matches("./");
    if let Some(m) = c.marks.iter().find(|m| m.path.eq_ignore_ascii_case(path)) { return (m.level, "owner") }
    // Not readable as text: what is inside is unknown, so it counts higher.
    let (level, why) = match content { Some(t) => text(t), None => (Confidential, "unreadable") };
    let (level, why) = if c.default > level { (c.default, "default") } else { (level, why) };
    match c.marks.iter().filter(|m| standards::matches(&m.path.to_lowercase(), &path.to_lowercase())).map(|m| m.level).max() {
        Some(m) if m > level || level < Restricted => (m, "owner"),
        _ => (level, why),
    }
}
/// Files the owner restricted by name, for tools that show lines of files.
pub(super) fn closed(c: &Classes, path: &str) -> bool { let p = path.trim().replace('\\', "/"); let p = p.trim_start_matches("./"); c.marks.iter().any(|m| m.level == Restricted && (m.path.eq_ignore_ascii_case(p) || standards::matches(&m.path.to_lowercase(), &p.to_lowercase()))) && file(c, p, Some("")).0 == Restricted }

/// Every text in a value.
fn texts<'a>(v: &'a Value, out: &mut Vec<&'a str>) { match v { Value::String(s) => out.push(s), Value::Array(a) => a.iter().for_each(|x| texts(x, out)), Value::Object(o) => o.values().for_each(|x| texts(x, out)), _ => {} } }
pub(super) fn value(v: &Value) -> Level { let mut all = Vec::new(); texts(v, &mut all); text(&all.join("\n")).0 }
/// The highest level among the project files a chat has opened.
pub(super) fn touched(db: &Connection, project: &str, conversation: &str) -> R<Level> {
    let c = of(db, project)?;
    let root = store::row(db, "SELECT path FROM projects WHERE id=?1", &[&project])?["path"].as_str().unwrap_or("").to_owned();
    let Ok(root) = files::root(&root) else { return Ok(Confidential) };
    let mut top = c.default;
    for a in store::rows(db, "SELECT DISTINCT a.title FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 AND a.kind='read' AND a.tool='Files'", &[&conversation])? {
        let Some(path) = a["title"].as_str().and_then(|t| t.strip_prefix("Reading ")) else { continue };
        top = top.max(file(&c, path, files::read_text(&root, path).ok().as_deref()).0);
    }
    Ok(top)
}

impl Assistant {
    pub(super) fn classes(&self, project: &str) -> R<Value> {
        let (root, c) = (self.project_root(project)?, of(&*self.inner.db()?, project)?);
        let (mut counts, mut list) = ([0usize; 4], Vec::new());
        let cut = files::walk(&root, &|| false, &mut |path, full, size| {
            let content = (size <= files::MAX_READ).then(|| std::fs::read(full).ok()).flatten().filter(|b| !b.contains(&0)).and_then(|b| String::from_utf8(b).ok());
            let (level, why) = file(&c, path, content.as_deref());
            counts[level as usize] += 1;
            if level != c.default || why == "owner" { list.push((std::cmp::Reverse(level), path.to_owned(), why)) }
            true
        })?;
        list.sort();
        Ok(json!({"default":c.default,"marks":c.marks,"counts":{"public":counts[0],"internal":counts[1],"confidential":counts[2],"restricted":counts[3]},"cut":cut,"files":list.iter().take(200).map(|(l, p, w)| json!({"path":p,"level":l.0,"why":w})).collect::<Vec<_>>()}))
    }
    pub(super) fn save_classes(&self, project: &str, c: Classes) -> R<Value> {
        // "Everything is public" would undo the point of a careful default.
        if c.default == Public || c.marks.len() > 200 || c.marks.iter().enumerate().any(|(n, m)| m.path.trim().is_empty() || m.path.len() > 300 || m.path.chars().any(char::is_control) || c.marks[..n].iter().any(|o| o.path.eq_ignore_ascii_case(&m.path))) || c.marks.iter().any(|m| m.level == Public && m.path.trim_matches(['*', '/']).is_empty()) { return Err("CLASS_REJECTED") }
        work::put(&*self.inner.db()?, project, "classes", &json!(c)).map(|_| Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn four_levels_are_told_apart_and_doubt_goes_up() {
        for (t, want) in [
            ("function a() {}", Internal), ("Classification: public\nhello", Internal), ("order 1700000000000 sum 4111111111111112", Internal), ("id 4111111111111111abc", Internal),
            ("Card 4111 1111 1111 1111 paid", Restricted), ("password = \"hunter2hunter2\"", Restricted), ("# Classification: Restricted", Restricted), ("Strictly confidential", Restricted),
            ("Company Confidential plan", Confidential), ("Pay to DE89 3704 0044 0532 0130 00", Confidential), ("Pay to DE89 3704 0044 0532 0130 01", Internal), ("name,phone,city\nA,1,B", Confidential),
            ("a@firm.de b@firm.de c@firm.de", Confidential), ("a@example.com b@example.com c@example.com", Internal),
        ] { assert_eq!(text(t).0, want, "{t}") }
        let c = Classes { default: Internal, marks: vec![Mark { path: "site/**".into(), level: Public }, Mark { path: "plans/**".into(), level: Restricted }, Mark { path: "plans/open.md".into(), level: Public }] };
        assert_eq!((file(&c, "x.bin", None).0, file(&c, "site/a.html", Some("hi")).0, file(&c, "site/b", Some("password = \"hunter2hunter2\"")).0), (Confidential, Public, Restricted), "a pattern never opens a secret");
        assert_eq!((file(&c, "Plans\\a.md", Some("hi")).0, file(&c, "plans/open.md", Some("hi")).0, closed(&c, "./plans/a.md"), closed(&c, "plans/open.md")), (Restricted, Public, true, false));
    }
    #[test]
    fn restricted_content_never_reaches_a_service_and_the_owner_can_correct_levels() {
        let b = Bench::new();
        let mail = |body: &str| { let id = b.ask(json!({"do":"save_email","project_id":b.project,"id":null,"to":["a@example.com"],"subject":"Hello there","body":body})).unwrap()["id"].clone(); b.ask(json!({"do":"send_email","id":id})) };
        assert_eq!(mail("The card is 4111 1111 1111 1111"), Err("CLASS_RESTRICTED"));
        assert_eq!(b.ask(json!({"do":"actions","project_id":b.project})).unwrap(), json!([]));
        mail("name,phone\nAnna,123").unwrap();
        assert_eq!(b.ask(json!({"do":"actions","project_id":b.project})).unwrap()[0]["class"], "confidential");
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        std::fs::write(b.dir.join("project/a.csv"), "name,phone\nAnna,123").unwrap();
        let level = || ask(json!({"do":"classes","project_id":b.project})).unwrap()["files"].clone();
        assert_eq!(level(), json!([{"path":"a.csv","level":"confidential","why":"people"}]));
        ask(json!({"do":"save_classes","project_id":b.project,"classes":{"default":"internal","marks":[{"path":"a.csv","level":"public"}]}})).unwrap();
        assert_eq!(level()[0]["level"], "public");
        for bad in [json!({"default":"public","marks":[]}), json!({"default":"internal","marks":[{"path":"**","level":"public"}]})] { assert_eq!(ask(json!({"do":"save_classes","project_id":b.project,"classes":bad})), Err("CLASS_REJECTED")) }
    }
}
