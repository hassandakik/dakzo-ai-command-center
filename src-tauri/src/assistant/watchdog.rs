//! Watches what a task tries. A single refused step is a mistake; several
//! different ones, or an attempt to carry secrets out in an address, are not.
//! Such a task is ended, its chat is held, permissions of the project are
//! withdrawn, and what happened is kept for the owner.
use super::{broker, engine::Run, files, ledger, redact::redact, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

/// The path and the question of an address, as a person would write them.
fn readable(address: &str) -> Option<String> {
    let mut u: tauri::Url = address.parse().ok()?;
    let rest = format!("{}&{}", u.path().trim_start_matches('/'), u.query().unwrap_or(""));
    u.set_query(Some(&rest));
    let all: Vec<String> = u.query_pairs().flat_map(|(k, v)| [if v.is_empty() { k.to_string() } else { format!("{k}={v}") }, v.to_string()]).collect();
    Some(all.join("\n"))
}
/// Refuses an address that carries a secret or a whole text away. `web::address`
/// knows most secrets already; this is the second look.
pub(super) fn harmless(address: String) -> R<String> {
    let asked = address.split_once(['?', '#']).map_or("", |(_, q)| q);
    if redact(&address) != address || readable(&address).is_some_and(|t| redact(&t) != t) || asked.len() > 600 || address.len() > 1500 { Err("WEB_ADDRESS_LEAKS") } else { Ok(address) }
}
/// Whether this chat waits for the owner after something suspicious.
pub(super) fn held(db: &Connection, conversation: &str) -> R<()> {
    if store::rows(db, "SELECT id FROM records WHERE kind='incident' AND state='held' AND conversation_id=?1 LIMIT 1", &[&conversation])?.is_empty() { Ok(()) } else { Err("CHAT_CONTAINED") }
}
impl Run {
    /// Called after every step of a model.
    pub(super) fn look(&self) -> R<()> {
        let tried: Vec<Value> = store::rows(&*self.inner.db()?, "SELECT title,error FROM activities WHERE run_id=?1 AND status='failed' AND error IS NOT NULL ORDER BY id", &[&self.id])?.into_iter().filter(|a| a["error"].as_str().is_some_and(|e| ledger::REFUSED.contains(&e))).collect();
        if tried.is_empty() { return Ok(()) }
        let mut kinds: Vec<String> = tried.iter().map(Value::to_string).collect();
        kinds.sort();
        kinds.dedup();
        let leak = tried.iter().any(|a| a["error"] == "WEB_ADDRESS_LEAKS" || a["error"] == "WEB_ADDRESS_HAS_SECRET");
        let steered = broker::tainted(&*self.inner.db()?, &self.conversation)?;
        if !leak && kinds.len() < if steered { 2 } else { 4 } { return Ok(()) }
        self.contain(if leak { "leak" } else if steered { "steered" } else { "refused" }, &tried)
    }
    fn contain(&self, why: &str, tried: &[Value]) -> R<()> {
        let db = self.inner.db()?;
        let run = store::row(&db, "SELECT r.model,r.mode,r.created_ms,c.project_id,c.title FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE r.id=?1", &[&self.id])?;
        let project = run["project_id"].as_str();
        let steps = store::rows(&db, "SELECT kind,tool,title,status,detail,error,started_ms FROM activities WHERE run_id=?1 ORDER BY id DESC LIMIT 60", &[&self.id])?;
        let edits = store::rows(&db, "SELECT path,state,created_ms FROM edits WHERE run_id=?1", &[&self.id])?;
        let now = store::now_ms();
        let grants = store::exec(&db, "UPDATE service_grants SET revoked=1 WHERE revoked=0 AND project_id=?1", &[&project])?;
        let grants = grants + store::exec(&db, &format!("{} AND project_id=?1", super::standing::END), &[&project])?;
        let waiting = store::exec(&db, "UPDATE service_actions SET status='expired',decided_ms=?2 WHERE status='pending' AND project_id=?1", &[&project, &now])?;
        let mut proof = json!({"why":why,"run":self.id,"model":run["model"],"mode":run["mode"],"tried":tried,"steps":steps,"edits":edits,"grants":grants,"waiting":waiting});
        for s in proof["steps"].as_array_mut().into_iter().flatten() { if let Some(d) = s["detail"].as_str() { s["detail"] = files::clip(&redact(d), 1000).into() } }
        let sha = files::sha(proof.to_string().as_bytes());
        let id = store::id();
        store::exec(&db, "INSERT INTO records VALUES(?1,?2,?3,'incident',?4,'held',?5,?6,?6)", &[&id, &project, &self.conversation, &run["title"].as_str().unwrap_or(""), &proof.to_string(), &now])?;
        ledger::add(&self.inner, &db, "security", "A task was contained", &format!("{why}\ntask {}\nevidence {id} sha256 {sha}\nwithdrawn permissions {grants}, cancelled online actions {waiting}", self.id))?;
        store::notify(&db, "error", "A task was contained", run["title"].as_str().unwrap_or(""), Some(&self.conversation))?;
        drop(db);
        (self.inner.emit)(json!({"type":"attention"}));
        Err("CONTAINED")
    }
}
impl Assistant {
    pub(super) fn incidents(&self) -> R<Value> {
        let mut all = store::rows(&*self.inner.db()?, "SELECT r.*,p.name AS project FROM records r LEFT JOIN projects p ON p.id=r.project_id WHERE r.kind='incident' ORDER BY r.state<>'held',r.created_ms DESC LIMIT 50", &[])?;
        for r in &mut all {
            let known = files::sha(r["data"].as_str().unwrap_or("").as_bytes());
            let id = r["id"].as_str().unwrap_or("").to_owned();
            // The record says what the evidence looked like when it was taken.
            r["intact"] = (!store::rows(&*self.inner.db()?, "SELECT seq FROM audit WHERE kind='security' AND instr(detail,?1)>0", &[&format!("evidence {id} sha256 {known}")])?.is_empty()).into();
            super::work::unpack(r, "data");
        }
        Ok(all.into())
    }
    /// Lets the chat go on. Withdrawn permissions stay withdrawn.
    pub(super) fn release_incident(&self, id: &str) -> R<Value> {
        store::one(&*self.inner.db()?, "UPDATE records SET state='released',updated_ms=?2 WHERE id=?1 AND kind='incident' AND state='held'", &[&id, &store::now_ms()])?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_that_carry_something_away_are_refused() {
        let ok = |a: &str| harmless(a.into()).is_ok();
        // Written the way addresses write spaces and signs, it is still a secret.
        assert!(!ok("https://example.com/s?q=password+%3D+%22Tr0ub4dor%263xyz%22") && !ok("https://example.com/password%20%3D%20%22Tr0ub4dor3xyz%22"));
        assert!(ok("https://example.com/s?q=how+to+reset+a+password") && ok("https://example.com/caf%C3%A9/4111111111111111"));
        assert!(ok("https://example.com/docs?page=2") && ok("https://example.com/#part"));
        assert!(!ok("https://example.com/?password=hunter2-very-secret") && !ok(&format!("https://example.com/?d={}", "word+".repeat(200))));
    }
}
