//! What a task can show for its changes: which tests really ran after the last
//! change and how they ended. Only recorded results count, never a claim in an
//! answer.
use super::store::{self, R};
use rusqlite::Connection;
use serde_json::Value;

pub(super) const PASSED: &str = "RESULT: every step passed.";
pub(super) const FAILED: &str = "RESULT: a step failed.";
/// A test that did not run, because the place for it is missing.
pub(super) const NOT_RUN: &str = "Not run:";

/// How a recorded step ended as a test. A test that could not run, or a page
/// that was only opened, proves nothing.
pub(super) fn outcome(a: &Value) -> Option<bool> {
    let (kind, status, result) = (a["kind"].as_str()?, a["status"].as_str()?, a["result"].as_str().unwrap_or(""));
    match kind {
        "browser" if status == "done" => if result.starts_with(PASSED) { Some(true) } else if result.starts_with(FAILED) { Some(false) } else { None },
        "test" if status == "done" => (!result.starts_with(NOT_RUN)).then_some(true),
        "test" if a["error"] == "CHECK_FAILED" => Some(false),
        "test" if a["error"] == "MIGRATION_HAS_PROBLEMS" => Some(false),
        _ => None,
    }
}
/// `passed`, `failed`, `older` (changed again since) or `none`. Repeating the
/// same test counts with its latest result. `null` without changes.
pub(super) fn of(activities: &[Value], edits: &[Value]) -> Value {
    let Some(last) = edits.iter().filter(|e| e["state"] == "applied").filter_map(|e| e["created_ms"].as_i64()).max() else { return Value::Null };
    let tests: Vec<_> = activities.iter().filter_map(|a| Some((a, outcome(a)?))).collect();
    let mut latest: Vec<(&Value, &Value, bool)> = Vec::new();
    for (a, ok) in tests.iter().filter(|(a, _)| a["started_ms"].as_i64().unwrap_or(0) >= last) {
        latest.retain(|(t, d, _)| (*t, *d) != (&a["title"], &a["detail"]));
        latest.push((&a["title"], &a["detail"], *ok));
    }
    if tests.is_empty() { "none" } else if latest.is_empty() { "older" } else if latest.iter().all(|t| t.2) { "passed" } else { "failed" }.into()
}
/// Whether the last test of each kind in this task passed, changes or not.
pub(super) fn tested(db: &Connection, run: &str) -> R<bool> {
    let activities = store::rows(db, "SELECT kind,title,detail,status,result,error,started_ms FROM activities WHERE run_id=?1 ORDER BY id", &[&run])?;
    let edits = store::rows(db, "SELECT state,created_ms FROM edits WHERE run_id=?1", &[&run])?;
    // Without a change the start of the task is what the tests are measured from.
    let edits = if edits.iter().any(|e| e["state"] == "applied") { edits } else { vec![serde_json::json!({"state":"applied","created_ms":0})] };
    Ok(of(&activities, &edits) == "passed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_tests_after_the_last_change_prove_something() {
        let e = |ms: i64, state: &str| json!({"state":state,"created_ms":ms});
        let b = |ms: i64, detail: &str, result: &str| json!({"kind":"browser","title":"Testing a page in the browser","detail":detail,"status":"done","result":result,"started_ms":ms});
        assert_eq!(of(&[b(5, "a", PASSED)], &[]), Value::Null);
        assert_eq!(of(&[b(5, "a", PASSED)], &[e(1, "undone")]), Value::Null);
        assert_eq!(of(&[], &[e(1, "applied")]), "none");
        assert_eq!(of(&[b(5, "a", "RESULT: the page opened. No steps were given.")], &[e(1, "applied")]), "none");
        assert_eq!(of(&[b(5, "a", PASSED)], &[e(1, "applied"), e(9, "applied")]), "older");
        assert_eq!(of(&[b(5, "a", FAILED), b(6, "a", PASSED)], &[e(1, "applied")]), "passed");
        assert_eq!(of(&[b(5, "a", FAILED), b(6, "b", PASSED)], &[e(1, "applied")]), "failed");
        let m = |status: &str, error: Value| json!({"kind":"test","title":"m","detail":"","status":status,"error":error,"started_ms":5});
        assert_eq!(of(&[m("failed", json!("MIGRATION_HAS_PROBLEMS"))], &[e(1, "applied")]), "failed");
        assert_eq!(of(&[m("failed", json!("CANCELLED"))], &[e(1, "applied")]), "none");
    }
}
