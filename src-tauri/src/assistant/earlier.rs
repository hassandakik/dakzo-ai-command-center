//! What did not work before in a project, told to the next task that touches
//! the same files or is asked nearly the same. Only DAKZO's records count: a
//! change the owner took back, refused or rated badly, or one whose tests
//! failed. A later change of the same file that went well ends the matter.
//! The same change is not simply made again; it is held back once.
use super::{proof, redact::redact, store::{self, R}, tuning, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A small model gets a few lines, not a history.
const MOST: usize = 3;
const OUT: &str = "earlier:out";
#[derive(Clone, Debug)]
struct Miss { id: String, run: String, path: String, ms: i64, why: &'static str, note: String, diff: String, question: String }

pub(super) fn on(db: &Connection) -> bool { store::setting(db, "earlier").as_deref() != Some("0") && !super::modules::off(db, "memory") }
fn left_out(db: &Connection) -> Vec<String> { store::setting(db, OUT).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
/// Only the lines that change, so that the same change is known again although the file moved on.
fn lines(diff: &str) -> Vec<String> { diff.lines().filter(|l| (l.starts_with('+') && !l.starts_with("+++") || l.starts_with('-') && !l.starts_with("---")) && l.len() > 1).map(|l| format!("{}{}", &l[..1], l[1..].trim())).filter(|l| l.len() > 1).collect() }
fn short(text: &str, n: usize) -> String { let t = text.split_whitespace().collect::<Vec<_>>().join(" "); if t.chars().count() > n { format!("{}…", t.chars().take(n).collect::<String>()) } else { t } }

/// Everything that went wrong in this project, newest first.
fn misses(db: &Connection, project: &str) -> R<Vec<Miss>> {
    const ASKED: &str = "(SELECT u.content FROM messages m JOIN messages u ON u.id=m.parent_id WHERE m.id=r.message_id)";
    let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let edits = store::rows(db, &format!("SELECT e.id,e.run_id,e.path,e.diff,e.state,e.created_ms AS ms,r.feedback,{ASKED} AS question FROM edits e JOIN runs r ON r.id=e.run_id WHERE e.project_id=?1 AND e.state IN('applied','undone') ORDER BY e.created_ms DESC,e.rowid DESC LIMIT 300"), &[&project])?;
    let refused = store::rows(db, &format!("SELECT a.id,a.run_id,a.detail,a.note,a.decided_ms AS ms,{ASKED} AS question FROM approvals a JOIN runs r ON r.id=a.run_id JOIN conversations c ON c.id=a.conversation_id WHERE c.project_id=?1 AND a.kind='edit' AND a.status='rejected' ORDER BY a.decided_ms DESC LIMIT 100"), &[&project])?;
    let mut tests: BTreeMap<String, (Value, String)> = BTreeMap::new();
    for e in &edits {
        let run = s(&e["run_id"]);
        if tests.contains_key(&run) { continue }
        let steps = store::rows(db, "SELECT kind,status,result,error,title,detail,started_ms FROM activities WHERE run_id=?1 ORDER BY id", &[&run])?;
        let said = steps.iter().rev().find(|a| proof::outcome(a) == Some(false)).map(|a| { let t = s(&a["result"]); t.lines().find(|l| l.contains("FAIL")).or(t.lines().nth(1)).map_or_else(|| s(&a["error"]), str::to_owned) }).unwrap_or_default();
        let mine: Vec<Value> = edits.iter().filter(|x| x["run_id"] == run.as_str()).map(|x| json!({"state":x["state"],"created_ms":x["ms"]})).collect();
        tests.insert(run, (proof::of(&steps, &mine), said));
    }
    // The newest change of a file that went well; what lies before it is settled.
    let mut well: BTreeMap<String, i64> = BTreeMap::new();
    for e in edits.iter().filter(|e| e["state"] == "applied" && e["feedback"].as_i64().unwrap_or(0) >= 0 && (e["feedback"].as_i64().unwrap_or(0) > 0 || tests[&s(&e["run_id"])].0 == "passed")) { let at = well.entry(s(&e["path"]).replace('\\', "/")).or_default(); *at = (*at).max(e["ms"].as_i64().unwrap_or(0)) }
    let mut all: Vec<Miss> = Vec::new();
    for e in &edits {
        let (run, bad) = (s(&e["run_id"]), e["feedback"].as_i64().unwrap_or(0) < 0);
        let (why, note) = if e["state"] == "undone" { ("undone", String::new()) } else if tests[&run].0 == "failed" { ("tests_failed", tests[&run].1.clone()) } else if bad { ("rated_bad", String::new()) } else { continue };
        all.push(Miss { id: s(&e["id"]), run, path: s(&e["path"]).replace('\\', "/"), ms: e["ms"].as_i64().unwrap_or(0), why, note, diff: s(&e["diff"]), question: s(&e["question"]) });
    }
    for a in &refused {
        let d: Value = serde_json::from_str(a["detail"].as_str().unwrap_or("")).unwrap_or_default();
        all.push(Miss { id: s(&a["id"]), run: s(&a["run_id"]), path: s(&d["path"]).replace('\\', "/"), ms: a["ms"].as_i64().unwrap_or(0), why: "refused", note: s(&a["note"]), diff: s(&d["diff"]), question: s(&a["question"]) });
    }
    let out = left_out(db);
    let classes = super::classify::of(db, project)?;
    all.retain(|m| !m.path.is_empty() && !out.contains(&m.id) && well.get(&m.path).is_none_or(|w| *w < m.ms) && !super::classify::closed(&classes, &m.path));
    all.sort_by_key(|m| std::cmp::Reverse(m.ms));
    let mut seen = BTreeSet::new();
    all.retain(|m| seen.insert((m.path.clone(), lines(&m.diff))));
    Ok(all)
}
/// Whether two requests want nearly the same.
fn alike(a: &str, b: &str) -> bool {
    let (a, b): (BTreeSet<String>, BTreeSet<String>) = (tuning::keywords(a).into_iter().collect(), tuning::keywords(b).into_iter().collect());
    let both = a.intersection(&b).count();
    both >= 2 && both * 5 >= a.len().min(b.len()) * 3 && both * 3 >= a.len().max(b.len())
}
fn names(question: &str, path: &str) -> bool { let (q, p) = (question.replace('\\', "/").to_lowercase(), path.to_lowercase()); let file = p.rsplit('/').next().unwrap_or(&p); q.contains(&p) || file.len() > 3 && q.split(|c: char| c.is_whitespace() || "`'\"“”(),;:?!/".contains(c)).any(|w| w.trim_end_matches('.') == file) }
fn reason(m: &Miss) -> String {
    let more = |t: &str| if m.note.trim().is_empty() { String::new() } else { format!("{t}“{}”", short(&m.note, 140)) };
    match m.why { "undone" => "the owner took it back".into(), "refused" => format!("the owner refused it{}", more(" and said ")), "rated_bad" => "the owner rated the result as bad".into(), _ => format!("its tests failed{}", more(": ")) }
}
fn change(m: &Miss) -> String { let all = lines(&m.diff); let some = |c: char| all.iter().filter(|l| l.starts_with(c)).take(2).map(|l| short(l, 100)).collect::<Vec<_>>(); let mut v = some('-'); v.extend(some('+')); v.join("  ") }
/// A few lines for a task that starts, and how many there are.
pub(super) fn told(db: &Connection, project: &str, question: &str, run: &str) -> R<(String, usize)> {
    if !on(db) { return Ok(Default::default()) }
    let all = misses(db, project)?;
    let (mut hit, rest): (Vec<&Miss>, Vec<&Miss>) = all.iter().filter(|m| m.run != run).partition(|m| names(question, &m.path));
    hit.extend(rest.into_iter().filter(|m| alike(question, &m.question)));
    hit.truncate(MOST);
    if hit.is_empty() { return Ok(Default::default()) }
    let day = |ms: i64| db.query_row("SELECT date(?1/1000,'unixepoch','localtime')", [ms], |r| r.get::<_, String>(0)).unwrap_or_default();
    let list: String = hit.iter().map(|m| format!("- {} on {}: {}. Lines: {}\n", m.path, day(m.ms), reason(m), change(m))).collect();
    Ok((redact(&format!("Earlier changes here that did not work, from DAKZO's records. Do not repeat them; choose another way:\n{list}")), hit.len()))
}
/// The same change of the same file, if it did not work before.
pub(super) fn same(db: &Connection, project: &str, path: &str, diff: &str, run: &str) -> R<Option<(String, String)>> {
    if !on(db) { return Ok(None) }
    let (path, now) = (path.replace('\\', "/"), lines(&redact(diff)));
    Ok(misses(db, project)?.into_iter().find(|m| m.run != run && m.path == path && !now.is_empty() && lines(&redact(&m.diff)) == now).map(|m| (reason(&m), m.id)))
}
impl Assistant {
    /// What later tasks are told, for the owner to look at.
    pub(super) fn earlier(&self) -> R<Value> {
        let db = self.inner.db()?;
        let mut all: Vec<(i64, Value)> = Vec::new();
        if on(&db) {
            for p in store::rows(&db, "SELECT id,name FROM projects WHERE archived=0", &[])? {
                for m in misses(&db, p["id"].as_str().unwrap_or(""))?.into_iter().take(10) { all.push((m.ms, json!({"id":m.id,"project":p["name"],"path":m.path,"ms":m.ms,"why":m.why,"note":redact(&short(&m.note, 200)),"change":redact(&change(&m))}))) }
            }
        }
        all.sort_by_key(|a| std::cmp::Reverse(a.0));
        Ok(json!({"on":on(&db),"items":all.into_iter().take(10).map(|a| a.1).collect::<Vec<_>>()}))
    }
    pub(super) fn leave_out(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        if store::rows(&db, "SELECT id FROM edits WHERE id=?1 UNION SELECT id FROM approvals WHERE id=?1", &[&id])?.is_empty() { return Err("NOT_FOUND") }
        let mut all = left_out(&db);
        if !all.iter().any(|x| x == id) { all.push(id.into()) }
        let from = all.len().saturating_sub(500);
        store::exec(&db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&OUT, &json!(all[from..]).to_string()])?;
        Ok(Value::Null)
    }
}
impl Inner {
    pub(super) fn did_not_work(&self, project: &str, question: &str, run: &str) -> R<(String, usize)> { told(&*self.db()?, project, question, run) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_same_file_or_nearly_the_same_wish_counts() {
        assert!(names("Fix the total in src/price.ts please", "src/price.ts") && names("Why is price.ts wrong?", "src/price.ts") && !names("Look at the price", "src/price.ts") && !names("Fix subprice.ts", "src/price.ts"));
        assert!(alike("Round the invoice total to two digits", "Please round every invoice total to two digits"));
        assert!(!alike("Round the invoice total to two digits", "Translate the invoice page into French"));
        assert_eq!(lines("--- a\n+++ b\n@@ -1 +1 @@\n-  let a = 1;\n+  let a = 2;\n same\n+\n"), ["-let a = 1;", "+let a = 2;"]);
    }
}
