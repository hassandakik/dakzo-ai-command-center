//! How long things are kept: old chats are deleted after a time the owner
//! chooses, earlier wordings of memories are kept, and what was deleted is
//! remembered by number only, so that a restored backup need not bring it back.
use super::{store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const DAY: i64 = 86_400_000;
const DELETED: &str = "deleted";
/// Settings that belong to one feature and are never shown or reported as settings.
pub(super) const INTERNAL: &str = "key NOT LIKE 'rules:%' AND key NOT LIKE 'tuning%' AND key NOT LIKE 'goal:%' AND key NOT LIKE 'prompt:%' AND key NOT LIKE 'memory:%' AND key<>'deleted'";

fn put(db: &Connection, key: &str, value: &Value) -> R<()> { store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key, &value.to_string()]).map(|_| ()) }
/// Earlier wordings, newest first.
pub(super) fn versions(db: &Connection, key: &str) -> Vec<Value> { store::setting(db, key).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
pub(super) fn remember(db: &Connection, key: &str, old: Value) -> R<()> {
    let mut all = versions(db, key);
    all.insert(0, old);
    all.truncate(20);
    put(db, key, &json!(all))
}
/// Notes that something was deleted: its number, never its content.
pub(super) fn deleted(db: &Connection, id: &str) -> R<()> {
    let mut all = versions(db, DELETED);
    all.insert(0, json!(id));
    all.truncate(20_000);
    put(db, DELETED, &json!(all))
}
/// Keeps the notes of the present data in restored data and, if the owner
/// wants, deletes again what they had deleted since the backup.
pub(super) fn after_restore(now: &Connection, restored: &Connection, again: bool) -> R<()> {
    let mut notes = versions(now, DELETED);
    if again {
        restored.execute_batch("PRAGMA foreign_keys=ON").map_err(store::db_err)?;
        for id in notes.iter().filter_map(Value::as_str) {
            store::exec(restored, "DELETE FROM conversations WHERE id=?1", &[&id])?;
            forget(restored, id)?;
        }
        store::exec(restored, "DELETE FROM bundle WHERE kind='attachments' AND id NOT IN(SELECT id FROM attachments)", &[])?;
    } else {
        // What came back is no longer deleted.
        let here = |id: &Value| restored.query_row("SELECT EXISTS(SELECT 1 FROM conversations WHERE id=?1) OR EXISTS(SELECT 1 FROM memories WHERE id=?1)", [id.as_str()], |r| r.get::<_, bool>(0)).unwrap_or(false);
        notes.retain(|id| !here(id));
    }
    put(restored, DELETED, &json!(notes))
}
fn forget(db: &Connection, id: &str) -> R<usize> {
    store::exec(db, "DELETE FROM settings WHERE key=?1", &[&format!("memory:{id}")])?;
    store::exec(db, "DELETE FROM memory_pairs WHERE a=?1 OR b=?1", &[&id])?;
    store::exec(db, "DELETE FROM memories WHERE id=?1", &[&id])
}
/// Forgets a memory with its earlier wordings.
pub(super) fn forget_memory(db: &Connection, id: &str) -> R<()> {
    let t = db.unchecked_transaction().map_err(store::db_err)?;
    if forget(&t, id)? != 1 { return Err("NOT_FOUND") }
    deleted(&t, id)?;
    t.commit().map_err(store::db_err)
}
/// Chats unused for so long. Pinned ones and those of unfinished roadmaps stay.
fn old(db: &Connection, days: i64, now: i64) -> R<Vec<String>> {
    if ![30, 90, 180, 365].contains(&days) { return Ok(vec![]) }
    Ok(store::rows(db, "SELECT id FROM conversations WHERE pinned=0 AND updated_ms<?1 AND id NOT IN(SELECT s.conversation_id FROM goal_steps s JOIN goals g ON g.id=s.goal_id WHERE g.status<>'done' AND s.conversation_id IS NOT NULL) AND id NOT IN(SELECT conversation_id FROM runs WHERE ended_ms IS NULL) ORDER BY updated_ms", &[&(now - days * DAY)])?.iter().filter_map(|r| r["id"].as_str().map(str::to_owned)).collect())
}
impl Assistant {
    pub(super) fn delete_conversation(&self, id: &str) -> R<()> {
        self.idle(id)?;
        let db = self.inner.db()?;
        let stored = store::rows(&db, "SELECT id FROM attachments WHERE conversation_id=?1", &[&id])?;
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        store::one(&t, "DELETE FROM conversations WHERE id=?1", &[&id])?;
        deleted(&t, id)?;
        t.commit().map_err(store::db_err)?;
        for a in stored { let _ = std::fs::remove_file(self.inner.dir.join("attachments").join(a["id"].as_str().unwrap_or("-"))); }
        Ok(())
    }
    pub(super) fn old_chats(&self, days: i64) -> R<Value> { Ok(json!({"count":old(&*self.inner.db()?, days, store::now_ms())?.len()})) }
    /// Deletes a few old chats at a time, so nothing else has to wait.
    pub(super) fn tidy(&self, now: i64) -> R<usize> {
        let ids = { let db = self.inner.db()?; let days = store::setting(&db, "chat_days").and_then(|d| d.parse().ok()).unwrap_or(0); old(&db, days, now)? };
        let mut gone = 0;
        for id in ids.iter().take(50) { if self.delete_conversation(id).is_ok() { gone += 1 } }
        if gone > 0 { (self.inner.emit)(json!({"type":"changed","conversation_id":""})) }
        Ok(gone)
    }
}
