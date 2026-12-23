//! Checks saved memories against the project files they depend on and against
//! each other. Contradictions are found by wording only, never guessed by a model.
use super::{files, store::{self, R}, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{collections::{BTreeSet, HashMap}, path::{Path, PathBuf}};

/// Files a memory depends on, each with its current hash: those the owner
/// names, which must exist, and any project file mentioned in the text.
pub(super) fn link(root: &Path, content: &str, named: &[String]) -> R<Value> {
    let clean = |s: &str| s.trim().replace('\\', "/");
    let named: Vec<String> = named.iter().map(|f| clean(f)).filter(|f| !f.is_empty()).collect();
    let mentioned = content.split_whitespace().map(|w| clean(w.trim_matches(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '/' | '\\')))))
        .filter(|w| w.len() < 200 && w.contains(['.', '/']) && !w.contains("//"));
    let mut found: Vec<Value> = Vec::new();
    for (i, path) in named.iter().cloned().chain(mentioned).enumerate() {
        if found.iter().any(|f| f["path"] == path.as_str()) { continue }
        match files::read_bytes(root, &path) {
            Ok(bytes) => found.push(json!({"path":path,"sha256":files::sha(&bytes)})),
            Err(_) if i < named.len() => return Err("MEMORY_FILE_NOT_FOUND"),
            Err(_) => {}
        }
        if found.len() > 20 { return Err("MEMORY_REJECTED") }
    }
    Ok(found.into())
}
pub(super) fn revision(root: &Path) -> Option<String> {
    files::git(root, &["rev-parse", "--short", "HEAD"], false, &|| false).ok().filter(|o| o.ok).map(|o| o.text.trim().to_owned())
}

struct Claim { words: BTreeSet<String>, numbers: BTreeSet<String>, negative: bool, stated: Option<(BTreeSet<String>, BTreeSet<String>)> }
const NOT: &[&str] = &["not", "never", "no", "without", "avoid", "ne", "n", "pas", "jamais", "sans", "لا", "ليس", "ليست", "لم", "لن", "بدون", "أبدا", "أبدًا"];
const FILLER: &[&str] = &["a", "an", "the", "is", "are", "be", "do", "does", "to", "must", "should", "always", "please", "le", "la", "les", "un", "une", "est", "sont", "doit", "toujours", "هو", "هي", "يجب", "دائما", "دائمًا"];
fn words(text: &str) -> Vec<String> { text.to_lowercase().replace("n't", " not").replace("n’t", " not").replace("cannot", "can not").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect() }
fn claim(text: &str) -> Claim {
    let core = |t: &str| words(t).into_iter().filter(|w| !NOT.contains(&w.as_str()) && !FILLER.contains(&w.as_str())).collect::<BTreeSet<_>>();
    let digits = |w: &String| w.chars().all(char::is_numeric);
    let all = core(text);
    let lower = format!("{} ", text.to_lowercase());
    // "The default branch is main": the same subject cannot have two short values.
    let stated = [" is ", " are ", " = ", ": ", " est ", " sont ", " هو ", " هي "].iter().filter_map(|v| lower.find(v).map(|at| (at, v.len()))).min()
        .map(|(at, len)| (core(&lower[..at]), core(&lower[at + len..]))).filter(|(s, v)| !s.is_empty() && (1..=3).contains(&v.len()));
    Claim { numbers: all.iter().filter(|w| digits(w)).cloned().collect(), words: all.into_iter().filter(|w| !digits(w)).collect(), negative: words(text).iter().any(|w| NOT.contains(&w.as_str())), stated }
}
fn contradict(a: &Claim, b: &Claim) -> bool {
    let shared = a.words.intersection(&b.words).count();
    let alike = shared > 0 && shared * 4 >= a.words.union(&b.words).count() * 3;
    if a.negative != b.negative { return alike && a.numbers == b.numbers }
    if alike && a.numbers != b.numbers && !a.numbers.is_empty() && !b.numbers.is_empty() { return true }
    !a.negative && matches!((&a.stated, &b.stated), (Some((s, v)), Some((t, w))) if s == t && v != w)
}

/// The same thing said twice, in other order or with other small words.
fn same(a: &Claim, b: &Claim) -> bool { !a.words.is_empty() && a.negative == b.negative && a.words == b.words && a.numbers == b.numbers }
pub(super) const TESTED: &str = "Suggested by the assistant after a passed test";
/// How far a memory can be relied on, from what is known about it. No model
/// guesses a number here; each level has a reason the owner can check.
fn trust(m: &Value, now: i64) -> (&'static str, &'static str) {
    const HALF_YEAR: i64 = 182 * 86_400_000;
    if m["status"] != "approved" { return ("low", "suggested") }
    if m["conflicts"].as_array().is_some_and(|c| !c.is_empty()) { return ("low", "contradicted") }
    if m["stale"].as_array().is_some_and(|s| !s.is_empty()) { return ("low", "changed") }
    if super::solutions::bad(&m["result"]) { return ("low", "did_not_help") }
    if m["files"].as_array().is_some_and(|f| !f.is_empty()) { return ("high", "files") }
    // Wishes and rules hold until the owner says otherwise; facts age.
    if ["fact", "solution"].contains(&m["kind"].as_str().unwrap_or("")) && now - m["updated_ms"].as_i64().unwrap_or(now) > HALF_YEAR { return ("medium", "old") }
    if m["source"] == TESTED { return ("high", "tested") }
    if m["source"] == "Added by you" { ("high", "owner") } else { ("medium", "approved") }
}
fn meet(a: &Value, b: &Value) -> bool { a["project_id"].is_null() || b["project_id"].is_null() || a["project_id"] == b["project_id"] }
/// Which of two contradicting memories to suggest: approved, still matching its
/// files, specific to the project, written by the owner, then the newer one.
fn weight(m: &Value) -> (bool, bool, bool, bool, i64) {
    (m["status"] == "approved", m["stale"] == json!([]), !m["project_id"].is_null(), m["source"] == "Added by you", m["updated_ms"].as_i64().unwrap_or(0))
}

/// Memories in use, or suggested, with `stale` files and `conflicts` filled in.
/// With `only`, just those that apply to a chat in that project.
pub(super) fn review(inner: &Inner, only: Option<Option<&str>>) -> R<Vec<Value>> {
    let (mut all, roots, settled) = {
        let db = inner.db()?;
        let mut all = store::rows(&db, "SELECT m.*,p.name AS project FROM memories m LEFT JOIN projects p ON p.id=m.project_id WHERE m.superseded_by IS NULL ORDER BY m.status DESC,m.updated_ms DESC", &[])?;
        super::lessons::attach(&db, &mut all)?;
        let roots: HashMap<String, String> = store::rows(&db, "SELECT id,path FROM projects", &[])?.into_iter().filter_map(|p| Some((p["id"].as_str()?.into(), p["path"].as_str()?.into()))).collect();
        let settled: BTreeSet<(String, String)> = store::rows(&db, "SELECT a,b FROM memory_pairs", &[])?.into_iter().filter_map(|p| Some((p["a"].as_str()?.into(), p["b"].as_str()?.into()))).collect();
        (all, roots, settled)
    };
    // Files are read without holding the database.
    if let Some(project) = only { all.retain(|m| m["status"] == "approved" && m["holds"] == "now" && (m["project_id"].is_null() || m["project_id"].as_str() == project)) }
    let mut opened: HashMap<String, Option<PathBuf>> = HashMap::new();
    for m in &mut all {
        let linked: Vec<Value> = m["files"].as_str().and_then(|f| serde_json::from_str(f).ok()).unwrap_or_default();
        let id = m["project_id"].as_str().unwrap_or("").to_owned();
        let root = opened.entry(id).or_insert_with_key(|id| roots.get(id).and_then(|p| files::root(p).ok()));
        let stale: Vec<Value> = linked.iter().filter_map(|f| {
            let now = root.as_ref().and_then(|r| files::read_bytes(r, f["path"].as_str()?).ok()).map(|b| files::sha(&b));
            (now.as_deref() != f["sha256"].as_str()).then(|| json!({"path":f["path"],"missing":now.is_none()}))
        }).collect();
        m["files"] = linked.iter().map(|f| f["path"].clone()).collect();
        m["stale"] = stale.into();
        m["conflicts"] = json!([]);
        m["twins"] = json!([]);
    }
    let claims: Vec<Claim> = all.iter().map(|m| claim(m["content"].as_str().unwrap_or(""))).collect();
    let more: Vec<super::lessons::More> = all.iter().map(super::lessons::of).collect();
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            // What is over contradicts nothing any more.
            if !meet(&all[i], &all[j]) || all[i]["holds"] == "over" || all[j]["holds"] == "over" { continue }
            let told = super::lessons::clash(&more[i], &more[j], |a, b| same(&claim(a), &claim(b)));
            let list = if told.unwrap_or_else(|| contradict(&claims[i], &claims[j])) { "conflicts" } else if told.is_some() { continue } else if same(&claims[i], &claims[j]) { "twins" } else { continue };
            let id = |n: usize| all[n]["id"].as_str().unwrap_or("").to_owned();
            if settled.contains(&pair(&id(i), &id(j))) { continue }
            let first = weight(&all[i]) >= weight(&all[j]);
            for (m, other, preferred) in [(i, j, first), (j, i, !first)] {
                let entry = json!({"id":all[other]["id"],"status":all[other]["status"],"preferred":preferred});
                if let Some(list) = all[m][list].as_array_mut() { list.push(entry) }
            }
        }
    }
    let now = store::now_ms();
    for m in &mut all { let (level, why) = trust(m, now); m["trust"] = json!({"level":level,"why":why}) }
    Ok(all)
}
fn pair(a: &str, b: &str) -> (String, String) { if a < b { (a.into(), b.into()) } else { (b.into(), a.into()) } }

/// The owner's decision: keep one and set the other aside, or keep both.
pub(super) fn resolve(db: &Connection, keep: &str, other: &str, both: bool) -> R<()> {
    let known: i64 = db.query_row("SELECT COUNT(*) FROM memories WHERE id IN(?1,?2) AND superseded_by IS NULL", [keep, other], |r| r.get(0)).map_err(store::db_err)?;
    if known != 2 { return Err("NOT_FOUND") }
    if both { let (a, b) = pair(keep, other); return store::exec(db, "INSERT OR IGNORE INTO memory_pairs VALUES(?1,?2)", &[&a, &b]).map(|_| ()) }
    let t = db.unchecked_transaction().map_err(store::db_err)?;
    store::one(&t, "UPDATE memories SET status='approved' WHERE id=?1", &[&keep])?;
    store::one(&t, "UPDATE memories SET superseded_by=?2 WHERE id=?1", &[&other, &keep])?;
    t.commit().map_err(store::db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_memories_are_seen_and_trust_has_a_reason() {
        let twin = |a: &str, b: &str| same(&claim(a), &claim(b));
        assert!(twin("The default branch is main", "Default branch is main.") && twin("Always use tabs in Python", "In Python use tabs"));
        assert!(!twin("VAT is 21 percent", "VAT is 19 percent") && !twin("Use tabs", "Never use tabs") && !twin("Use tabs", "Use tabs in Python") && !twin("the", "a"));
        let m = |kind: &str, status: &str, source: &str, files: Value, stale: Value, age: i64| trust(&json!({"kind":kind,"status":status,"source":source,"files":files,"stale":stale,"conflicts":[],"updated_ms":1_000_000_000_000i64 - age * 86_400_000}), 1_000_000_000_000);
        assert_eq!(m("fact", "approved", "Added by you", json!([]), json!([]), 10), ("high", "owner"));
        assert_eq!(m("fact", "approved", "Added by you", json!([]), json!([]), 200), ("medium", "old"));
        assert_eq!(m("preference", "approved", "Added by you", json!([]), json!([]), 900), ("high", "owner"));
        assert_eq!(m("fact", "approved", "x", json!(["a"]), json!([]), 200), ("high", "files"));
        assert_eq!(m("fact", "approved", "x", json!(["a"]), json!([{"path":"a"}]), 1), ("low", "changed"));
        assert_eq!((m("fact", "approved", "Chat", json!([]), json!([]), 1), m("fact", "proposed", "Chat", json!([]), json!([]), 1)), (("medium", "approved"), ("low", "suggested")));
    }
    #[test]
    fn contradictions_are_found_and_compatible_facts_are_left_alone() {
        let clash = |a: &str, b: &str| contradict(&claim(a), &claim(b)) && contradict(&claim(b), &claim(a));
        for (a, b) in [("The default branch is main", "Default branch is develop"), ("VAT is 21 percent", "VAT is 19 percent"), ("Always use tabs in Python", "Don't use tabs in Python"),
            ("Refunds take 14 days", "Refunds take 30 days"), ("استخدم الجداول في التقارير", "لا استخدم الجداول في التقارير"), ("La devise est euro", "La devise est dollar")] { assert!(clash(a, b), "{a} / {b}") }
        for (a, b) in [("I prefer short answers", "I prefer dark mode"), ("Default branch is main", "The default branch is main."), ("Use tabs in Python", "Never push on Friday"),
            ("Orders ship from Berlin", "Orders ship within 2 days"), ("Never use tabs", "Do not use tabs")] { assert!(!clash(a, b), "{a} / {b}") }
    }
}
