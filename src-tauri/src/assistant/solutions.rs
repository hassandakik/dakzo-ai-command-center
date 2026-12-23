//! A saved solution is more than a sentence: DAKZO keeps what it cost to find
//! and what came of it later. It is only offered to a task about the same
//! thing, and one that failed more often than it helped is not offered again.
use super::{knowledge, proof, store::{self, R}, tuning};
use rusqlite::Connection;
use serde_json::{json, Value};

pub(super) fn key(id: &str) -> String { format!("memory:result:{id}") }
pub(super) fn load(db: &Connection, id: &str) -> Value { store::setting(db, &key(id)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null) }
fn save(db: &Connection, id: &str, v: &Value) -> R<()> { store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key(id), &v.to_string()]).map(|_| ()) }
/// What the task that found it needed until now, from its record.
pub(super) fn found(db: &Connection, id: &str, run: &str) -> R<()> {
    let r = store::row(db, "SELECT model,?2-COALESCE(started_ms,created_ms) AS took_ms,input_tokens+output_tokens AS tokens,(SELECT COUNT(*) FROM activities a WHERE a.run_id=runs.id) AS steps FROM runs WHERE id=?1", &[&run, &store::now_ms()])?;
    let mut v = load(db, id);
    for k in ["model", "took_ms", "tokens", "steps"] { v[k] = r[k].clone() }
    save(db, id, &v)
}
/// What came of a task that was given these solutions. A task that merely
/// ended proves nothing; a passed test does.
pub(super) fn came_of(db: &Connection, ids: &[String], run: &str, status: &str) -> R<()> {
    let k = match status { "failed" => "failed", "completed" => if proof::tested(db, run)? { "helped" } else { "used" }, _ => return Ok(()) };
    for id in ids {
        // It may have been forgotten meanwhile.
        if store::rows(db, "SELECT id FROM memories WHERE id=?1", &[id])?.is_empty() { continue }
        let mut v = load(db, id);
        v[k] = json!(v[k].as_i64().unwrap_or(0) + 1);
        v["last_ms"] = json!(store::now_ms());
        save(db, id, &v)?;
    }
    Ok(())
}
/// Tried at least twice, and it went wrong more often than it helped.
pub(super) fn bad(result: &Value) -> bool { let n = |k: &str| result[k].as_i64().unwrap_or(0); n("failed") >= 2 && n("failed") > n("helped") }
/// Whether a solution is about what is asked. A question without any telling
/// word ("go on") says nothing against it.
pub(super) fn about(m: &Value, question: &str) -> bool {
    let asked = tuning::keywords(question);
    if asked.is_empty() { return true }
    let own = tuning::keywords(&format!("{} {} {}", m["content"].as_str().unwrap_or(""), m["more"]["problem"].as_str().unwrap_or(""), m["files"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")));
    let alike = |a: &str, b: &str| a == b || a.chars().count().min(b.chars().count()) >= 5 && (a.starts_with(b) || b.starts_with(a));
    asked.iter().any(|a| own.iter().any(|b| alike(a, b)))
}
pub(super) fn told(m: &Value) -> String {
    let n = |k: &str| m["result"][k].as_i64().unwrap_or(0);
    if m["source"] == knowledge::TESTED || n("helped") > 0 { format!(" [passed a test when found: {}; helped in {} later task(s) with a passed test, failed in {}]", if m["source"] == knowledge::TESTED { "yes" } else { "no" }, n("helped"), n("failed")) } else { String::new() }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_solution_fits_its_own_subject_and_two_failures_put_it_aside() {
        let m = json!({"content":"Create the table before filling it","more":{"problem":"The insert failed"},"files":["db/up.sql"]});
        assert!(about(&m, "Why does the insert fail?") && about(&m, "Add two tables") && about(&m, "go on"));
        assert!(!about(&m, "Write a letter to my landlord"));
        assert!(!bad(&json!({"failed":1})) && bad(&json!({"failed":2})) && !bad(&json!({"failed":2,"helped":2})) && !bad(&Value::Null));
    }
}
