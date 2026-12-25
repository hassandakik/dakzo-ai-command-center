//! What belongs to a saved rule or lesson besides its sentence. A rule has a
//! subject with one value, a source, the days it holds and the tests that
//! guard it, so two rules clash by meaning and not only by wording. A lesson
//! has the problem, its cause and what did not help; the test results that
//! show it are copied from DAKZO's records and never taken from an answer.
use super::{files, proof, redact::redact, store::{self, R}, Inner};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct More { pub about: String, pub value: String, pub from: String, pub until: String, pub origin: String, pub tests: Vec<String>, pub problem: String, pub cause: String, pub tries: Vec<String> }

pub(super) fn key(id: &str) -> String { format!("memory:more:{id}") }
fn list(all: Vec<String>, most: usize) -> R<Vec<String>> {
    let all: Vec<String> = all.iter().map(|t| redact(t.trim())).filter(|t| !t.is_empty()).collect();
    if all.len() > most || all.iter().any(|t| t.len() > 600) { Err("MEMORY_REJECTED") } else { Ok(all) }
}
impl More {
    /// Keeps what fits the kind of memory, checked and without secrets.
    pub fn checked(self, db: &Connection, kind: &str) -> R<Self> {
        let short = |t: &str| { let t = redact(t.trim()); if t.len() > 1000 { Err("MEMORY_REJECTED") } else { Ok(t) } };
        match kind {
            "rule" => {
                let out = Self { about: short(&self.about)?, value: short(&self.value)?, from: self.from, until: self.until, origin: short(&self.origin)?, tests: list(self.tests, 20)?, ..Self::default() };
                if out.about.is_empty() != out.value.is_empty() { return Err("RULE_NEEDS_VALUE") }
                for day in [&out.from, &out.until] { if !day.is_empty() && !db.query_row("SELECT date(?1) IS ?1", [day], |r| r.get::<_, bool>(0)).map_err(store::db_err)? { return Err("RULE_DAYS_WRONG") } }
                if !out.until.is_empty() && out.until < out.from { return Err("RULE_DAYS_WRONG") }
                Ok(out)
            }
            "lesson" | "solution" => Ok(Self { problem: short(&self.problem)?, cause: short(&self.cause)?, tries: list(self.tries, 10)?, ..Self::default() }),
            _ => Ok(Self::default()),
        }
    }
    /// Whether two rules can hold on the same day.
    fn meets(&self, other: &Self) -> bool {
        let before = |a: &Self, b: &Self| !a.until.is_empty() && !b.from.is_empty() && a.until < b.from;
        !before(self, other) && !before(other, self)
    }
}
pub(super) fn of(m: &Value) -> More { let mut v = m["more"].clone(); if let Some(o) = v.as_object_mut() { o.remove("evidence"); } serde_json::from_value(v).unwrap_or_default() }
pub(super) fn load(db: &Connection, id: &str) -> Value { store::setting(db, &key(id)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null) }
/// Everything a list needs at once: details, and whether a rule holds today.
pub(super) fn attach(db: &Connection, all: &mut [Value]) -> R<()> {
    let today: String = db.query_row("SELECT date('now','localtime')", [], |r| r.get(0)).map_err(store::db_err)?;
    for m in all {
        m["more"] = load(db, m["id"].as_str().unwrap_or(""));
        if m["kind"] == "solution" { m["result"] = super::solutions::load(db, m["id"].as_str().unwrap_or("")) }
        let more = of(m);
        m["holds"] = if !more.from.is_empty() && today < more.from { "later" } else if !more.until.is_empty() && today > more.until { "over" } else { "now" }.into();
    }
    Ok(())
}
/// Evidence stays as recorded, whatever else is changed.
pub(super) fn save(db: &Connection, id: &str, more: &More, evidence: Option<Value>) -> R<()> {
    let evidence = evidence.unwrap_or_else(|| load(db, id)["evidence"].clone());
    if *more == More::default() && evidence.as_array().is_none_or(Vec::is_empty) { return store::exec(db, "DELETE FROM settings WHERE key=?1", &[&key(id)]).map(|_| ()) }
    let mut v = serde_json::to_value(more).map_err(|_| "MEMORY_REJECTED")?;
    v["evidence"] = evidence;
    store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key(id), &v.to_string()]).map(|_| ())
}
/// The steps of a task that failed or tested something, as they were recorded.
pub(super) fn evidence(db: &Connection, run: &str) -> R<Value> {
    let all = store::rows(db, "SELECT a.kind,a.title,a.detail,a.status,a.result,a.error,a.started_ms,r.conversation_id FROM activities a JOIN runs r ON r.id=a.run_id WHERE a.run_id=?1 ORDER BY a.id", &[&run])?;
    let mut out: Vec<Value> = all.iter().filter_map(|a| {
        let ok = proof::outcome(a).or((a["status"] == "failed" && a["error"] != "CANCELLED").then_some(false))?;
        let said = if a["error"].is_string() { &a["error"] } else { &a["result"] };
        Some(json!({"ok":ok,"title":a["title"],"detail":files::clip(&redact(a["detail"].as_str().unwrap_or("")), 200),"result":files::clip(&redact(said.as_str().unwrap_or("")), 300),"ms":a["started_ms"],"conversation_id":a["conversation_id"]}))
    }).collect();
    let extra = out.len().saturating_sub(12);
    out.drain(..extra);
    Ok(out.into())
}
/// `Some(true)`: they clash. `Some(false)`: they do not, whatever the wording.
/// `None`: only the wording can tell.
pub(super) fn clash(a: &More, b: &More, alike: impl Fn(&str, &str) -> bool) -> Option<bool> {
    if !a.meets(b) { return Some(false) }
    if a.about.is_empty() || b.about.is_empty() { return None }
    let value = |m: &More| m.value.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    Some(alike(&a.about, &b.about) && value(a) != value(b))
}
/// What the AI is told besides the sentence.
pub(super) fn told(m: &Value) -> String {
    let more = of(m);
    let mut parts = Vec::new();
    if !more.about.is_empty() { parts.push(format!("{}: {}", more.about, more.value)) }
    if !more.until.is_empty() { parts.push(format!("until {}", more.until)) }
    if !more.tests.is_empty() { parts.push(format!("guarded by {}", more.tests.join(", "))) }
    if !more.problem.is_empty() { parts.push(format!("problem: {}", more.problem)) }
    if !more.cause.is_empty() { parts.push(format!("cause: {}", more.cause)) }
    if !more.tries.is_empty() { parts.push(format!("did not help: {}", more.tries.join("; "))) }
    if parts.is_empty() { String::new() } else { format!(" [{}]", files::clip(&parts.join(" | ").replace('\n', " "), 600)) }
}
/// Approved rules that name this file, for the one who approves a change to it.
pub(super) fn touching(inner: &Inner, project: &str, path: &str) -> R<Vec<Value>> {
    let here = path.replace('\\', "/").to_lowercase();
    Ok(super::knowledge::review(inner, Some(Some(project)))?.iter().filter(|m| m["kind"] == "rule" && m["files"].as_array().into_iter().flatten().any(|f| f.as_str().is_some_and(|f| f.to_lowercase() == here)))
        .map(|m| json!({"rule":m["content"],"tests":of(m).tests})).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn rules_clash_by_subject_value_and_days_and_old_details_are_kept() {
        let b = Bench::new();
        std::fs::write(b.dir.join("project/tax.js"), "rate=21").unwrap();
        std::fs::write(b.dir.join("project/tax.test.js"), "check").unwrap();
        let save = |id: Value, text: &str, more: Value| b.call(json!({"op":"save_memory","id":id,"project_id":b.project,"kind":"rule","content":text,"files":["tax.js"],"more":more}));
        let find = |text: &str| b.call(json!({"op":"memories"})).unwrap().as_array().unwrap().iter().find(|m| m["content"] == text).cloned().unwrap();
        assert_eq!(save(Value::Null, "x", json!({"about":"VAT rate"})), Err("RULE_NEEDS_VALUE"));
        for days in [json!({"from":"2026-02-30"}), json!({"from":"2026-05-02","until":"2026-05-01"}), json!({"until":"soon"})] { assert_eq!(save(Value::Null, "x", days), Err("RULE_DAYS_WRONG")) }
        assert!(save(Value::Null, "x", json!({"tests":["gone.test.js"]})).is_err(), "a test that is not there");
        let id = save(Value::Null, "Customers pay twenty-one percent on top", json!({"about":"VAT rate","value":"21 %","origin":"Tax office letter","tests":["tax.test.js"]})).unwrap()["id"].clone();
        let shown = find("Customers pay twenty-one percent on top");
        assert_eq!((shown["more"]["origin"].clone(), shown["files"].clone(), shown["holds"].clone()), (json!("Tax office letter"), json!(["tax.js", "tax.test.js"]), json!("now")));
        // No shared words, but the same subject with another value.
        save(Value::Null, "We charge nineteen", json!({"about":"The VAT rate","value":"19 %"})).unwrap();
        assert_eq!(find("We charge nineteen")["conflicts"][0]["id"], id);
        assert!(touching(&b.a.inner, &b.project, "TAX.js").unwrap().len() == 2);
        // Another time is no contradiction, and only the one of today is used.
        let old = find("We charge nineteen")["id"].clone();
        save(old, "We charge nineteen", json!({"about":"VAT rate","value":"19 %","until":"2020-12-31"})).unwrap();
        save(id.clone(), "Customers pay twenty-one percent on top", json!({"about":"VAT rate","value":"21 %","from":"2021-01-01","tests":["tax.test.js"]})).unwrap();
        let (past, now) = (find("We charge nineteen"), find("Customers pay twenty-one percent on top"));
        assert_eq!((past["conflicts"].clone(), past["holds"].clone(), now["conflicts"].clone()), (json!([]), json!("over"), json!([])));
        assert_eq!((now["versions"][0]["more"]["origin"].clone(), now["more"]["origin"].clone()), (json!("Tax office letter"), json!("")));
        let hits = touching(&b.a.inner, &b.project, "tax.js").unwrap();
        assert_eq!(hits, [json!({"rule":"Customers pay twenty-one percent on top","tests":["tax.test.js"]})]);
        std::fs::write(b.dir.join("project/tax.test.js"), "other").unwrap();
        assert_eq!(find("Customers pay twenty-one percent on top")["stale"][0]["path"], "tax.test.js");
        // Without a first day a rule always held; one that is over still cannot switch it off.
        save(id.clone(), "Customers pay twenty-one percent on top", json!({"about":"VAT rate","value":"21 %","tests":["tax.test.js"]})).unwrap();
        assert_eq!(find("We charge nineteen")["conflicts"], json!([]));
        // One that starts later is reported in time, and until then today's rule stays in use.
        save(Value::Null, "Twenty-two from then on", json!({"about":"VAT rate","value":"22 %","from":"2999-01-01"})).unwrap();
        assert_eq!((find("Twenty-two from then on")["conflicts"][0]["id"].clone(), touching(&b.a.inner, &b.project, "tax.js").unwrap().len()), (id.clone(), 1));
        // Similar wording about different subjects is fine once both say what they are about.
        save(Value::Null, "Refunds take 14 days", json!({"about":"refund online","value":"14 days"})).unwrap();
        save(Value::Null, "Refunds take 30 days", json!({"about":"refund in shops","value":"30 days"})).unwrap();
        assert_eq!(find("Refunds take 30 days")["conflicts"], json!([]));
        b.call(json!({"op":"delete_memory","id":id})).unwrap();
        assert!(store::setting(&b.a.inner.db().unwrap(), &key(id.as_str().unwrap())).is_none());
    }
}
