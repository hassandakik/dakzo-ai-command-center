//! Serious security problems go before other work. A chat that repairs one
//! takes the next free place, and tasks that would change the same project by
//! themselves wait until the owner starts the repair, ignores the problem or
//! lets the work go on. When every place is taken, a running task gives its
//! own up between two steps: background work for a message of the owner, and
//! any other work for a repair. Whoever waits long moves up, so nobody waits for ever.
use super::{engine::Run, findings, ledger, store::{self, R}, work, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{sync::atomic::Ordering, time::Instant};

const KINDS: [&str; 3] = ["secret", "secret_file", "vulnerable"];
/// Waiting this long counts as much as one step of importance.
const STEP_UP_SECS: u64 = 600;
/// What the last check and the written cases of a project call serious.
fn serious(db: &Connection, project: &str) -> R<Vec<Value>> {
    let list = |v: &Value| v.as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()).unwrap_or(json!([]));
    let row = store::rows(db, "SELECT findings,ignored FROM checks WHERE project_id=?1", &[&project])?.pop().unwrap_or_default();
    let (found, ignored) = (list(&row["findings"]), list(&row["ignored"]));
    let mut all: Vec<Value> = found.as_array().into_iter().flatten().filter(|f| f["level"] == "high" && KINDS.iter().any(|k| f["kind"] == *k) && !ignored.as_array().is_some_and(|i| i.contains(&f["key"]))).cloned().collect();
    for c in findings::open(db, project)? {
        if c["data"]["severity"] == "critical" && c["state"] != "disputed" && !all.iter().any(|f| f["key"] == c["data"]["key"]) { all.push(json!({"key":c["id"],"kind":"case","level":"high","path":"","line":null,"note":format!("{} {}", c["data"]["number"].as_str().unwrap_or(""), c["name"].as_str().unwrap_or(""))})) }
    }
    Ok(all)
}
/// Whether tasks nobody waits for may change this project now.
fn first(db: &Connection, project: &str) -> R<bool> {
    let passed = work::data(db, project, "urgent")?["passed"].clone();
    Ok(serious(db, project)?.iter().any(|f| !passed.as_array().is_some_and(|p| p.contains(&f["key"]))))
}
fn repairs(db: &Connection, conversation: &str) -> bool {
    store::rows(db, "SELECT id FROM records WHERE conversation_id=?1 AND (kind='urgent' OR kind='finding' AND state='repairing' AND json_extract(data,'$.severity')='critical') LIMIT 1", &[&conversation]).is_ok_and(|r| !r.is_empty())
}
fn class(repair: bool, background: bool) -> u64 { if repair { 0 } else if background { 2 } else { 1 } }
#[derive(Clone)]
pub(super) struct Waiting { run: String, class: u64, since: Instant }
impl Waiting { fn score(&self, now: Instant) -> (u64, Instant) { (self.class.saturating_sub(now.duration_since(self.since).as_secs() / STEP_UP_SECS), self.since) } }
/// A place in the line; leaving it, however that happens, frees it.
pub(super) struct Place { inner: std::sync::Arc<Inner>, run: String, repair: bool }
impl Drop for Place { fn drop(&mut self) { self.inner.line.lock().unwrap_or_else(|e| e.into_inner()).retain(|w| w.run != self.run) } }
impl Place {
    pub(super) fn new(run: &Run) -> R<Self> {
        let repair = repairs(&*run.inner.db()?, &run.conversation);
        run.inner.line.lock().unwrap_or_else(|e| e.into_inner()).push(Waiting { run: run.id.clone(), class: class(repair, run.control.background.load(Ordering::Acquire)), since: Instant::now() });
        Ok(Self { inner: run.inner.clone(), run: run.id.clone(), repair })
    }
    /// Whether nobody more important, or as important and earlier, waits too.
    pub(super) fn next(&self, background: bool) -> bool {
        let (mut line, now) = (self.inner.line.lock().unwrap_or_else(|e| e.into_inner()), Instant::now());
        let Some(me) = line.iter_mut().find(|w| w.run == self.run) else { return true };
        me.class = class(self.repair, background);
        let mine = me.score(now);
        line.iter().all(|w| w.run == self.run || w.score(now) > mine)
    }
}
impl Run {
    /// Whether somebody more important waits for a place that only this task can free.
    pub(super) fn outranked(&self) -> R<bool> {
        if !self.holds_slot || self.inner.line.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return Ok(false) }
        let mine = class(repairs(&*self.inner.db()?, &self.conversation), self.control.background.load(Ordering::Acquire));
        let max = self.slots_now();
        if *self.inner.slots.lock().unwrap_or_else(|e| e.into_inner()) < max { return Ok(false) }
        Ok(self.inner.line.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|w| w.class < mine))
    }
    /// Set while this task should leave the project alone.
    pub(super) fn security_first(&self) -> R<Option<&'static str>> {
        let db = self.inner.db()?;
        let row = store::row(&db, "SELECT c.project_id,r.mode FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE r.id=?1", &[&self.id])?;
        let Some(p) = row["project_id"].as_str().filter(|_| row["mode"] == "execute") else { return Ok(None) };
        Ok((first(&db, p)? && !repairs(&db, &self.conversation)).then_some("SECURITY_FIRST"))
    }
}
impl Assistant {
    pub(super) fn urgent(&self) -> R<Value> {
        let db = self.inner.db()?;
        let mut out = Vec::new();
        for p in store::rows(&db, "SELECT id,name FROM projects WHERE archived=0 ORDER BY name COLLATE NOCASE", &[])? {
            let id = p["id"].as_str().unwrap_or("");
            let passed = work::data(&db, id, "urgent")?["passed"].clone();
            for f in serious(&db, id)? {
                let chat = store::rows(&db, "SELECT r.conversation_id FROM records r WHERE r.kind='urgent' AND r.project_id=?1 AND r.name=?2 AND r.conversation_id IS NOT NULL ORDER BY r.created_ms DESC LIMIT 1", &[&id, &f["key"].as_str()])?.pop().map_or(Value::Null, |r| r["conversation_id"].clone());
                out.push(json!({"project_id":id,"project":p["name"],"finding":f,"passed":passed.as_array().is_some_and(|l| l.contains(&f["key"])),"conversation_id":chat}));
            }
        }
        Ok(out.into())
    }
    fn is_serious(&self, project: &str, key: &str) -> R<()> { if serious(&*self.inner.db()?, project)?.iter().any(|f| f["key"] == key) { Ok(()) } else { Err("NOT_FOUND") } }
    /// Starts the repair in a chat of its own, ahead of everything that waits.
    pub(super) fn repair_first(&self, project: &str, key: &str, text: &str) -> R<Value> {
        (self.inner.fence)()?;
        self.is_serious(project, key)?;
        if text.trim().is_empty() || text.len() > 4000 { return Err("MESSAGE_TOO_LARGE") }
        let chat = {
            let db = self.inner.db()?;
            let chat = store::new_conversation(&db, Some(project), "execute", "")?;
            store::exec(&db, "INSERT INTO records VALUES(?1,?2,?3,'urgent',?4,'','{}',?5,?5)", &[&store::id(), &project, &chat, &key, &store::now_ms()])?;
            chat
        };
        self.send(Some(chat), None, text, "execute", "", &[], None)
    }
    /// The owner's own order of things: other work goes on despite this one.
    pub(super) fn pass_urgent(&self, project: &str, key: &str, on: bool) -> R<Value> {
        self.is_serious(project, key)?;
        let db = self.inner.db()?;
        let mut d = work::data(&db, project, "urgent")?;
        let mut list: Vec<Value> = d["passed"].as_array().cloned().unwrap_or_default();
        list.retain(|k| *k != key);
        if on { list.push(key.into()); ledger::add(&self.inner, &db, "security", "Let other work go on despite a security problem", key)? }
        d["passed"] = list.into();
        work::put(&db, project, "urgent", &d)?;
        Ok(Value::Null)
    }
    /// Tells the owner once about each new serious problem.
    pub(super) fn watch_urgent(&self) -> R<()> {
        let db = self.inner.db()?;
        for p in store::rows(&db, "SELECT p.id,p.name FROM projects p JOIN checks c ON c.project_id=p.id WHERE p.archived=0 AND c.checked_ms IS NOT NULL", &[])? {
            let (id, mut d) = (p["id"].as_str().unwrap_or(""), work::data(&db, p["id"].as_str().unwrap_or(""), "urgent")?);
            let keys: Vec<Value> = serious(&db, id)?.iter().map(|f| f["key"].clone()).collect();
            if d["told"] == json!(keys) || keys.is_empty() && d["told"].is_null() { continue }
            let new = keys.iter().filter(|k| !d["told"].as_array().is_some_and(|t| t.contains(k))).count();
            if new > 0 { store::notify(&db, "error", "A serious security problem comes first", &format!("{}: {new}", p["name"].as_str().unwrap_or("")), None)? }
            // A problem that went away and comes back is told and held again.
            if let Some(l) = d["passed"].as_array_mut() { l.retain(|k| keys.contains(k)) }
            d["told"] = keys.into();
            work::put(&db, id, "urgent", &d)?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn a_repair_goes_first_and_long_waiting_moves_up() {
        let start = Instant::now();
        let at = |class, secs| Waiting { run: String::new(), class, since: start + Duration::from_secs(secs) };
        let now = start + Duration::from_secs(1300);
        assert!(at(0, 1290).score(now) < at(1, 1200).score(now) && at(1, 1290).score(now) < at(2, 1280).score(now));
        assert!(at(2, 0).score(now) < at(1, 1290).score(now), "twenty minutes in the line count");
        assert!(at(1, 10).score(start + Duration::from_secs(20)) < at(1, 11).score(start + Duration::from_secs(20)), "first come, first served");
    }
}
