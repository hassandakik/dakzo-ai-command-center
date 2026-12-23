//! How long things are kept: old chats are deleted after a time the owner
//! chooses, earlier wordings of memories are kept, and what was deleted is
//! remembered by number only, so that a restored backup need not bring it back.
use super::{store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const DAY: i64 = 86_400_000;
const DELETED: &str = "deleted";
/// Settings that belong to one feature and are never shown or reported as settings.
pub(super) const INTERNAL: &str = "key NOT LIKE 'rules:%' AND key NOT LIKE 'tuning%' AND key NOT LIKE 'goal:%' AND key NOT LIKE 'prompt:%' AND key NOT LIKE 'memory:%' AND key NOT LIKE 'summary:%' AND key NOT LIKE 'careful:%' AND key NOT LIKE 'meaning:%' AND key NOT LIKE 'speed:%' AND key NOT LIKE 'night:%' AND key NOT LIKE 'space:%' AND key<>'model_download' AND key<>'deleted' AND key<>'renewed' AND key<>'monitor_seen'";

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
            store::exec(restored, "DELETE FROM settings WHERE key=?1", &[&super::recall::key(id)])?;
            store::exec(restored, "DELETE FROM settings WHERE key=?1", &[&super::broker::key(id)])?;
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
    store::exec(db, "DELETE FROM settings WHERE key=?1", &[&super::lessons::key(id)])?;
    store::exec(db, "DELETE FROM settings WHERE key=?1", &[&super::solutions::key(id)])?;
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
        store::exec(&t, "DELETE FROM settings WHERE key=?1", &[&super::recall::key(id)])?;
        store::exec(&t, "DELETE FROM settings WHERE key=?1", &[&super::broker::key(id)])?;
        deleted(&t, id)?;
        t.commit().map_err(store::db_err)?;
        self.inner.forget_meaning("chat", Some(id));
        for a in stored { let _ = std::fs::remove_file(self.inner.dir.join("attachments").join(a["id"].as_str().unwrap_or("-"))); }
        Ok(())
    }
    /// What DAKZO's own data takes on this disk.
    pub(super) fn storage(&self) -> R<Value> {
        let size = |dir: &str| std::fs::read_dir(self.inner.dir.join(dir)).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum::<u64>();
        let database: u64 = ["", "-wal", "-shm"].iter().filter_map(|s| std::fs::metadata(self.inner.dir.join(format!("assistant.sqlite{s}"))).ok()).map(|m| m.len()).sum();
        Ok(json!({"chats":database,"attachments":size("attachments"),"artifacts":size("artifacts"),"undo":size("backups"),"saves":size("saves"),"free":free_space(&self.inner.dir)}))
    }
    /// Keeps automatic backups below the owner's limit, oldest first out. The
    /// two newest, those the owner made and those before a restore always stay.
    pub(super) fn trim_saves(&self) -> R<usize> {
        let limit = store::setting(&*self.inner.db()?, "backup_mb").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) << 20;
        if limit == 0 { return Ok(0) }
        let mut all: Vec<_> = std::fs::read_dir(self.inner.dir.join("saves")).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), e.metadata().ok().filter(|m| m.is_file())?.len()))).collect();
        all.sort();
        let mut total: u64 = all.iter().map(|a| a.1).sum();
        let auto: Vec<_> = all.into_iter().filter(|a| a.0.to_string_lossy().ends_with("-auto.dakzo")).collect();
        let mut gone = 0;
        for (path, size) in &auto[..auto.len().saturating_sub(2)] {
            if total <= limit { break }
            if std::fs::remove_file(path).is_ok() { total -= size; gone += 1 }
        }
        Ok(gone)
    }
    /// Earlier versions of saved files and copies for undo from before `days`.
    /// The newest version of every file stays, whatever its age.
    fn worn(&self, days: i64, now: i64) -> R<(Vec<String>, Vec<String>)> {
        if ![30, 90, 180, 365].contains(&days) { return Ok((vec![], vec![])) }
        let db = self.inner.db()?;
        let ids = |sql: &str| -> R<Vec<String>> { Ok(store::rows(&db, sql, &[&(now - days * DAY)])?.iter().filter_map(|r| r["id"].as_str().map(str::to_owned)).collect()) };
        let versions = ids("SELECT id FROM artifacts a WHERE created_ms<?1 AND EXISTS(SELECT 1 FROM artifacts b WHERE b.conversation_id IS a.conversation_id AND b.project_id IS a.project_id AND b.name=a.name AND b.version>a.version) ORDER BY created_ms")?;
        let mut undo = ids("SELECT id FROM edits WHERE created_ms<?1 AND before_sha256 IS NOT NULL AND run_id NOT IN(SELECT id FROM runs WHERE ended_ms IS NULL) ORDER BY created_ms")?;
        drop(db);
        undo.retain(|id| self.inner.dir.join("backups").join(id).is_file());
        Ok((versions, undo))
    }
    pub(super) fn old_files(&self, days: i64) -> R<Value> { let (versions, undo) = self.worn(days, store::now_ms())?; Ok(json!({"versions":versions.len(),"undo":undo.len()})) }
    pub(super) fn tidy_files(&self, now: i64) -> R<usize> {
        let days = store::setting(&*self.inner.db()?, "file_days").and_then(|d| d.parse().ok()).unwrap_or(0);
        let (versions, undo) = self.worn(days, now)?;
        let mut gone = 0;
        for id in versions.iter().take(50) {
            store::one(&*self.inner.db()?, "DELETE FROM artifacts WHERE id=?1", &[id])?;
            let _ = std::fs::remove_file(self.inner.dir.join("artifacts").join(id));
            gone += 1;
        }
        for id in undo.iter().take(50) { if std::fs::remove_file(self.inner.dir.join("backups").join(id)).is_ok() { gone += 1 } }
        Ok(gone)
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
#[cfg(windows)]
pub(super) fn free_space(dir: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" { fn GetDiskFreeSpaceExW(dir: *const u16, free: *mut u64, total: *mut u64, all: *mut u64) -> i32; }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: the path ends with zero; only the one integer is filled.
    (unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) } != 0).then_some(free)
}
#[cfg(not(windows))]
pub(super) fn free_space(dir: &std::path::Path) -> Option<u64> {
    let o = std::process::Command::new("df").arg("-Pk").arg(dir).output().ok().filter(|o| o.status.success())?;
    String::from_utf8(o.stdout).ok()?.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok().map(|k| k * 1024)
}
/// Free space on the disk with DAKZO's data. A full disk cannot save chats,
/// so background work waits early and starts again with some room to spare.
#[derive(Default)]
pub(crate) struct Disk { pub free: Option<u64>, pub short: bool }
impl Disk {
    /// Whether it just became short.
    fn add(&mut self, free: Option<u64>) -> bool {
        let was = self.short;
        self.free = free;
        self.short = free.is_some_and(|f| f < if was { 2 << 30 } else { 1 << 30 });
        self.short && !was
    }
}
impl Assistant {
    pub(super) fn watch_disk(&self) {
        let free = free_space(&self.inner.dir);
        let new = self.inner.disk.lock().unwrap_or_else(|e| e.into_inner()).add(free);
        if new { if let Ok(db) = self.inner.db() { let _ = store::notify(&db, "warning", "Little disk space is left", "Schedules and roadmaps wait until more is free.", None); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_short_disk_is_told_once_and_needs_room_to_recover() {
        let mut d = Disk::default();
        let gb = |n: u64| Some(n << 30);
        assert_eq!([gb(5), Some(900 << 20), Some(1500 << 20), gb(3), None].map(|f| (d.add(f), d.short)), [(false, false), (true, true), (false, true), (false, false), (false, false)]);
        assert!(free_space(&std::env::temp_dir()).is_some_and(|f| f > 0));
    }
}
