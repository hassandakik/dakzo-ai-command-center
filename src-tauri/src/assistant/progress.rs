//! Whether whole tasks turn out better than before, not only single searches.
//! A task counts as good or bad only by what is recorded: tests after the last
//! change, the owner's rating, a request that had to be made again, work that
//! was taken back. Everything else is counted as "not known". Two spans are
//! compared, and a difference is only called one if chance hardly explains it.
use super::{proof, store::{self, R}, work};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const SPAN: usize = 20;
/// Fewer judged tasks than this on either side say nothing.
const ENOUGH: usize = 5;
const MARKS: &str = "tuning_marks";

pub(super) struct Task { kind: &'static str, model: String, pub ms: i64, good: Option<bool>, why: &'static str, minutes: Option<f64> }

/// Requests in chats, judged on the last answer to each of them.
fn chats(db: &Connection) -> R<Vec<Task>> {
    let rows = store::rows(db, "SELECT r.id,r.mode,r.model,r.status,r.feedback,r.created_ms AS ms,r.started_ms,r.ended_ms,
        (SELECT COUNT(*) FROM runs r2 JOIN messages m2 ON m2.id=r2.message_id WHERE m2.parent_id=m.parent_id AND m.parent_id IS NOT NULL AND r2.id<>r.id AND r2.created_ms>=r.created_ms AND r2.rowid>r.rowid) AS again
        FROM runs r JOIN messages m ON m.id=r.message_id WHERE r.ended_ms IS NOT NULL AND r.status IN('completed','failed','interrupted') ORDER BY r.created_ms DESC,r.rowid DESC LIMIT 1000", &[])?;
    let mut out = Vec::new();
    for r in rows {
        let id = r["id"].as_str().unwrap_or("");
        let edits = store::rows(db, "SELECT state,created_ms FROM edits WHERE run_id=?1 AND state IN('applied','undone')", &[&id])?;
        let kind = if !edits.is_empty() { "change" } else if r["mode"] == "execute" && r["status"] == "completed" { "act" } else if r["mode"] == "execute" { "change" } else { "answer" };
        let tests = if edits.is_empty() { Value::Null } else { proof::of(&store::rows(db, "SELECT kind,status,result,error,title,detail,started_ms FROM activities WHERE run_id=?1", &[&id])?, &edits) };
        let vote = r["feedback"].as_i64().unwrap_or(0);
        // The owner's word counts most, then what was measured.
        let (good, why) = if vote < 0 { (Some(false), "rated_bad") }
            else if r["again"].as_i64().unwrap_or(0) > 0 { (Some(false), "asked_again") }
            else if edits.iter().any(|e| e["state"] == "undone") { (Some(false), "undone") }
            else if r["status"] != "completed" { (Some(false), "not_finished") }
            else if tests == "failed" { (Some(false), "tests_failed") }
            else if vote > 0 { (Some(true), "rated_good") }
            else if tests == "passed" { (Some(true), "tests_passed") }
            else { (None, "") };
        let minutes = r["started_ms"].as_i64().zip(r["ended_ms"].as_i64()).map(|(a, b)| (b - a).max(0) as f64 / 60_000.0);
        out.push(Task { kind, model: r["model"].as_str().unwrap_or("").into(), ms: r["ms"].as_i64().unwrap_or(0), good, why, minutes });
    }
    Ok(out)
}
/// Changes DAKZO prepared by itself, and guided work, from their end.
fn prepared(db: &Connection) -> R<Vec<Task>> {
    let mut out = Vec::new();
    for mut r in store::rows(db, "SELECT kind,state,data,created_ms AS ms,updated_ms FROM records WHERE kind IN('proposal','finding') ORDER BY created_ms DESC,rowid DESC LIMIT 1000", &[])? {
        work::unpack(&mut r, "data");
        let (kind, state) = (r["kind"].as_str().unwrap_or(""), r["state"].as_str().unwrap_or(""));
        // A run without the function is a test tool and no change to keep.
        if r["data"]["kind"] == "probe" { continue }
        let (good, why) = match (kind, state) {
            ("proposal", "verified") => (Some(true), "tests_passed"),
            ("proposal", "undone") => (Some(false), "undone"),
            ("proposal", "rejected") => (Some(false), "refused"),
            ("proposal", "failed") => (Some(false), "not_finished"),
            ("finding", "closed") => (Some(true), "tests_passed"),
            ("proposal", "applied") => (None, ""),
            _ => continue,
        };
        out.push(Task { kind: if kind == "finding" { "repair" } else { "prepared" }, model: String::new(), ms: r["ms"].as_i64().unwrap_or(0), good, why, minutes: None });
    }
    Ok(out)
}
/// How likely a difference at least this large is if nothing had changed
/// (Fisher's exact test, both directions).
fn chance(a: usize, all_a: usize, b: usize, all_b: usize) -> f64 {
    let fact = |n: usize| (2..=n).map(|x| (x as f64).ln()).sum::<f64>();
    let choose = |n: usize, k: usize| fact(n) - fact(k) - fact(n - k);
    let (good, all) = (a + b, all_a + all_b);
    let p = |x: usize| (choose(all_a, x) + choose(all_b, good - x) - choose(all, good)).exp();
    let here = p(a);
    (good.saturating_sub(all_b)..=good.min(all_a)).map(p).filter(|x| *x <= here * 1.000_001).sum::<f64>().min(1.0)
}
fn good(all: &[&Task]) -> usize { all.iter().filter(|t| t.good == Some(true)).count() }
/// `better`, `worse`, `same` (nothing to be seen) or `few`.
fn verdict(now: &[&Task], before: &[&Task]) -> &'static str {
    if now.len() < ENOUGH || before.len() < ENOUGH { return "few" }
    let (a, b) = (good(now), good(before));
    if chance(a, now.len(), b, before.len()) > 0.1 { "same" } else if a * before.len() > b * now.len() { "better" } else { "worse" }
}
fn middle(all: &[&Task]) -> Option<f64> { let mut m: Vec<f64> = all.iter().filter(|t| t.good == Some(true)).filter_map(|t| t.minutes).collect(); m.sort_by(f64::total_cmp); (m.len() >= 3).then(|| m[m.len() / 2]) }

/// Notes a change of DAKZO's own way of working, so that what came after it
/// can be told from what came before.
pub(super) fn mark(db: &Connection, what: &str, value: &str, before: Value, now: i64) -> R<()> {
    let mut all = marks(db);
    all.push(json!({"what":what,"value":value,"before":before,"ms":now}));
    let from = all.len().saturating_sub(30);
    store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&MARKS, &json!(all[from..]).to_string()]).map(|_| ())
}
pub(super) fn marks(db: &Connection) -> Vec<Value> { store::setting(db, MARKS).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
/// The version that runs now; a new one is noted once.
pub(super) fn version(db: &Connection, now: i64) -> R<()> {
    let own = env!("CARGO_PKG_VERSION");
    let last = marks(db).into_iter().rev().find(|m| m["what"] == "version");
    if last.is_some_and(|m| m["value"] == own) { return Ok(()) }
    mark(db, "version", own, Value::Null, now)
}
pub(super) fn all(db: &Connection) -> R<Vec<Task>> { let mut all = chats(db)?; all.extend(prepared(db)?); all.sort_by_key(|t| std::cmp::Reverse(t.ms)); Ok(all) }
/// All judged tasks right before and right after a moment.
pub(super) fn around(all: &[Task], ms: i64) -> (&'static str, [usize; 4]) {
    let judged: Vec<&Task> = all.iter().filter(|t| t.good.is_some()).collect();
    let after: Vec<&Task> = judged.iter().rev().copied().filter(|t| t.ms >= ms).take(2 * SPAN).collect();
    let before: Vec<&Task> = judged.iter().copied().filter(|t| t.ms < ms).take(2 * SPAN).collect();
    (verdict(&after, &before), [good(&after), after.len(), good(&before), before.len()])
}
/// Each kind of work: the last judged tasks beside the ones before them.
pub(super) fn report(db: &Connection, all: &[Task]) -> R<Value> {
    let mut kinds = Vec::new();
    for kind in ["change", "answer", "act", "prepared", "repair"] {
        let mine: Vec<&Task> = all.iter().filter(|t| t.kind == kind).collect();
        if mine.is_empty() { continue }
        let judged: Vec<&Task> = mine.iter().copied().filter(|t| t.good.is_some()).collect();
        // With few tasks both halves are of the same size.
        let half = (judged.len() / 2).min(SPAN);
        let (now, before) = if half >= ENOUGH { (&judged[..half], &judged[half..2 * half]) } else { (&judged[..judged.len().min(SPAN)], &judged[..0]) };
        let mut why: BTreeMap<&str, usize> = BTreeMap::new();
        for t in now.iter().filter(|t| t.good == Some(false)) { *why.entry(t.why).or_default() += 1 }
        let mut why: Vec<(&str, usize)> = why.into_iter().collect();
        why.sort_by_key(|w| std::cmp::Reverse(w.1));
        let mut models: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for t in judged.iter().filter(|t| !t.model.is_empty()) { let m = models.entry(&t.model).or_default(); m.1 += 1; m.0 += usize::from(t.good == Some(true)) }
        kinds.push(json!({"kind":kind,"now":[good(now),now.len()],"before":[good(before),before.len()],"verdict":verdict(now, before),"unknown":mine.len() - judged.len(),
            "minutes":[middle(now),middle(before)],"why":why.iter().take(4).map(|(w, n)| json!([w, n])).collect::<Vec<_>>(),
            "models":models.iter().filter(|m| m.1.1 >= ENOUGH).map(|(m, n)| json!([m, n.0, n.1])).collect::<Vec<_>>()}));
    }
    let marks: Vec<Value> = marks(db).iter().rev().take(6).map(|m| { let (v, n) = around(all, m["ms"].as_i64().unwrap_or(0)); json!({"what":m["what"],"value":m["value"],"ms":m["ms"],"verdict":v,"tasks":n}) }).collect();
    Ok(json!({"kinds":kinds,"marks":marks}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn a_difference_is_only_named_when_chance_hardly_explains_it() {
        assert!((chance(3, 4, 1, 4) - 0.485_714).abs() < 1e-5, "the known example of the lady tasting tea");
        assert!((chance(5, 5, 5, 5) - 1.0).abs() < 1e-9 && chance(18, 20, 6, 20) < 0.001);
        let t = |good, n: usize| (0..n).map(|i| Task { kind: "change", model: String::new(), ms: 0, good: Some(i < good), why: "", minutes: None }).collect::<Vec<_>>();
        let of = |a: (usize, usize), b: (usize, usize)| { let (a, b) = (t(a.0, a.1), t(b.0, b.1)); verdict(&a.iter().collect::<Vec<_>>(), &b.iter().collect::<Vec<_>>()) };
        assert_eq!([of((4, 4), (0, 20)), of((11, 20), (9, 20)), of((18, 20), (8, 20)), of((2, 10), (9, 10))], ["few", "same", "better", "worse"]);
    }
    /// One request with its end, at a time of its own.
    fn task(b: &Bench, n: usize, state: &str, vote: i64, test: Option<bool>) {
        let (p, ms) = (&b.project, n * 1000);
        b.sql(&format!("INSERT INTO conversations(id,project_id,title,created_ms,updated_ms) VALUES('c{n}','{p}','T',{ms},{ms});
            INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('u{n}','c{n}','user','Do {n}','done',{ms});
            INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('a{n}','c{n}','u{n}','assistant','x','done',{ms});
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,feedback,created_ms,started_ms,ended_ms) VALUES('r{n}','c{n}','a{n}','execute','m{}','completed',{vote},{ms},{ms},{ms}+60000);
            INSERT INTO edits VALUES('e{n}','r{n}','{p}','a.txt',NULL,'x','+x','{state}',{ms});", n % 2));
        if let Some(ok) = test { b.sql(&format!("INSERT INTO activities(run_id,kind,tool,title,status,error,started_ms) VALUES('r{n}','test','T','Test','{}',{},{ms}+1);", if ok { "done" } else { "failed" }, if ok { "NULL" } else { "'MIGRATION_HAS_PROBLEMS'" })) }
    }
    #[test]
    fn whole_tasks_are_judged_by_what_is_recorded_and_a_harmful_change_can_be_taken_back() {
        let b = Bench::new();
        let run = || b.call(json!({"op":"tuning","run":true})).unwrap()["report"].clone();
        // Ten that went well, two nobody judged.
        for n in 1..=10 { task(&b, n, "applied", i64::from(n % 2 == 0), Some(true)) }
        for n in 11..=12 { task(&b, n, "applied", 0, None) }
        let r = run()["progress"]["kinds"][0].clone();
        assert_eq!((r["kind"].clone(), r["now"].clone(), r["before"].clone(), r["verdict"].clone(), r["unknown"].clone()), (json!("change"), json!([5, 5]), json!([5, 5]), json!("same"), json!(2)));
        assert_eq!(r["minutes"], json!([1.0, 1.0]));
        // The owner accepted another way of searching; afterwards tasks fail.
        let old = super::super::tuning::policy(&b.a.inner.db().unwrap());
        mark(&b.a.inner.db().unwrap(), "finder", "1", serde_json::to_value(&old).unwrap(), 12_500).unwrap();
        b.sql("INSERT INTO settings(key,value) VALUES('tuning_policy','{\"words\":{},\"finder\":1}');");
        assert_eq!(run()["ideas"], json!([]), "nothing is known about the time after it");
        task(&b, 13, "undone", 0, Some(true));
        task(&b, 14, "applied", -1, Some(true));
        task(&b, 15, "applied", 0, Some(false));
        task(&b, 16, "applied", 0, Some(true));
        b.sql("INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('z','c16','u16','assistant','x','done',16500);
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('z','c16','z','ask','m1','completed',16500,16600);");
        for n in 17..=19 { task(&b, n, "undone", 0, None) }
        let r = run();
        let k = r["progress"]["kinds"][0].clone();
        assert_eq!((k["now"].clone(), k["before"].clone(), k["verdict"].clone()), (json!([1, 8]), json!([8, 8]), json!("worse")), "{k}");
        assert_eq!(k["why"][0], json!(["undone", 4]));
        let m = r["progress"]["marks"].as_array().unwrap().iter().find(|m| m["what"] == "finder").unwrap().clone();
        assert_eq!((m["verdict"].clone(), m["tasks"].clone()), (json!("worse"), json!([0, 7, 10, 10])));
        let i = r["ideas"].as_array().unwrap().iter().find(|i| i["kind"] == "back").unwrap().clone();
        b.call(json!({"op":"decide_tuning","id":i["id"],"accept":true})).unwrap();
        assert_eq!(super::super::tuning::policy(&b.a.inner.db().unwrap()), old);
        assert!(run()["ideas"].as_array().unwrap().iter().all(|i| i["kind"] != "back"), "it is offered once");
    }
}
