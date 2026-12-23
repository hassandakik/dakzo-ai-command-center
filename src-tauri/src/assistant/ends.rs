//! Ends that could not be recorded when they happened. After a crash, a full
//! disk or a clock that was set back, DAKZO looks at what is really there and
//! brings its records in line with it. It repeats nothing by itself.
use super::{files, store::{self, R}, Assistant, Inner};
use rusqlite::Connection;
use serde_json::Value;
use std::path::Path;

/// How one task ended. Kept in memory until it could be written.
pub(crate) struct Ending { pub run: String, pub message: String, pub conversation: String, pub text: String, pub status: &'static str, pub shown: &'static str, pub code: Option<&'static str>, pub at: i64 }
impl Ending {
    /// All of it or nothing, so that a half recorded end is tried again.
    pub(super) fn write(&self, db: &Connection) -> R<()> {
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        store::exec(&t, "UPDATE activities SET status='cancelled',error=?2,ended_ms=?3 WHERE run_id=?1 AND ended_ms IS NULL", &[&self.run, &self.code, &self.at])?;
        store::exec(&t, "UPDATE approvals SET status='expired',decided_ms=?2 WHERE run_id=?1 AND status='pending'", &[&self.run, &self.at])?;
        store::exec(&t, "UPDATE messages SET content=?2,status=?3,error=?4 WHERE id=?1", &[&self.message, &self.text, &self.shown, &self.code])?;
        store::exec(&t, "UPDATE runs SET status=?2,error=?3,ended_ms=?4 WHERE id=?1", &[&self.run, &self.status, &self.code, &self.at])?;
        store::exec(&t, "UPDATE conversations SET updated_ms=?2 WHERE id=?1", &[&self.conversation, &self.at])?;
        t.commit().map_err(store::db_err)
    }
}
/// A change that was begun and never recorded either way: the file itself
/// says whether it happened. Then it can be undone and committed like any
/// other. A file that is neither the old nor the new one stays doubtful.
pub(super) fn settle_edits(db: &Connection, run: Option<&str>) -> R<usize> {
    let mut n = 0;
    for e in store::rows(db, "SELECT e.id,e.path,e.before_sha256,e.after_sha256,p.path AS root FROM edits e JOIN projects p ON p.id=e.project_id WHERE e.state='intent' AND (?1 IS NULL OR e.run_id=?1)", &[&run])? {
        let s = |k: &str| e[k].as_str().unwrap_or("");
        let Ok(root) = files::root(s("root")) else { continue };
        let Ok(place) = files::resolve(&root, s("path")) else { continue };
        let here = match std::fs::symlink_metadata(Path::new(&place)) { Ok(_) => match files::read_bytes(&root, s("path")) { Ok(b) => Some(files::sha(&b)), Err(_) => continue }, Err(e) if e.kind() == std::io::ErrorKind::NotFound => None, Err(_) => continue };
        let state = if here.as_deref() == e["after_sha256"].as_str() { "applied" } else if here.as_deref() == e["before_sha256"].as_str() { "failed" } else { continue };
        n += store::exec(db, "UPDATE edits SET state=?2 WHERE id=?1 AND state='intent'", &[&s("id"), &state])?;
    }
    Ok(n)
}
impl Inner {
    pub(super) fn record_end(&self, end: Ending) {
        if self.db().and_then(|db| end.write(&db)).is_err() { self.unsaved.lock().unwrap_or_else(|e| e.into_inner()).push(end) }
    }
}
/// Small corrections of the clock are normal; more than this is not.
const BACK_MS: i64 = 10 * 60_000;
impl Assistant {
    /// After a crash: only then can an edit be left without an outcome.
    pub(super) fn settle_after_start(&self) { if let Ok(db) = self.inner.db() { let _ = settle_edits(&db, None); } }
    /// Records what could not be recorded before, for example on a full disk.
    pub(super) fn write_ends(&self) -> usize {
        let all = std::mem::take(&mut *self.inner.unsaved.lock().unwrap_or_else(|e| e.into_inner()));
        let mut n = 0;
        for end in all {
            let done = self.inner.db().and_then(|db| { end.write(&db)?; settle_edits(&db, Some(&end.run)) });
            if done.is_ok() { n += 1; (self.inner.emit)(serde_json::json!({"type":"changed","conversation_id":end.conversation})) } else { self.inner.unsaved.lock().unwrap_or_else(|e| e.into_inner()).push(end) }
        }
        n
    }
    /// Notices a clock that was set back. Repeated work is planned anew, or it
    /// would wait until the wrong time comes again. Permissions with an end are
    /// ended, or they would last longer than the owner said.
    pub(super) fn watch_clock(&self, now: i64) -> R<bool> {
        let db = self.inner.db()?;
        let last: i64 = store::setting(&db, "clock_ms").and_then(|v| v.parse().ok()).unwrap_or(0);
        if now < last && last - now < BACK_MS || now >= last && now - last < 60_000 { return Ok(false) }
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        store::exec(&t, "INSERT INTO settings(key,value) VALUES('clock_ms',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&now.to_string()])?;
        if now < last {
            for s in store::rows(&t, "SELECT id,kind,minutes,weekday FROM schedules WHERE enabled=1 AND kind<>'once'", &[])? {
                let next = store::next_run(&t, s["kind"].as_str().unwrap_or(""), None, s["minutes"].as_i64().unwrap_or(0), s["weekday"].as_i64().unwrap_or(0), now)?;
                store::exec(&t, "UPDATE schedules SET next_ms=?2 WHERE id=?1 AND next_ms>?2", &[&s["id"].as_str(), &next])?;
            }
            store::exec(&t, "UPDATE checks SET next_ms=?1+every*60000 WHERE every>0 AND next_ms>?1+every*60000", &[&now])?;
            super::triggers::plan_again(&t, now)?;
            store::exec(&t, "UPDATE records SET data=json_set(data,'$.next_ms',?1) WHERE kind='cloud_task' AND state='waiting' AND json_extract(data,'$.next_ms')>?1", &[&now])?;
            let ended = store::exec(&t, "UPDATE records SET state='revoked' WHERE kind='standing' AND state='active'", &[])? + store::exec(&t, "UPDATE service_grants SET revoked=1 WHERE revoked=0 AND used<uses AND until_ms>?1", &[&now])?;
            store::notify(&t, "warning", "The clock was set back", if ended > 0 { "Permissions with an end were ended, because their end can no longer be told. Give them again if you still want them." } else { "Repeated work was planned again from the time shown now." }, None)?;
        }
        t.commit().map_err(store::db_err)?;
        Ok(now < last)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use serde_json::json;
    #[test]
    fn a_clock_that_is_set_back_ends_timed_permissions_and_plans_work_again() {
        const DAY: i64 = 86_400_000;
        let b = Bench::new();
        let now = store::now_ms();
        let ask = |v: Value| b.call(v).unwrap();
        ask(json!({"op":"work","request":{"do":"grant_standing","project_id":b.project,"what":"edit","paths":["docs/*"],"branch":"","most_lines":20,"uses":5,"days":3}}));
        b.sql("INSERT INTO schedules(id,name,prompt,mode,kind,minutes,weekday,catch_up,enabled,next_ms,created_ms) VALUES('i','I','p','ask','interval',60,0,1,1,0,0),('d','D','p','ask','daily',60,0,1,1,0,0)");
        b.sql(&format!("INSERT INTO schedules(id,name,prompt,mode,kind,at_ms,catch_up,enabled,next_ms,created_ms) VALUES('o','O','p','ask','once',{0},1,1,{0},0)", now + 40 * DAY));
        b.sql(&format!("UPDATE schedules SET next_ms={} WHERE id<>'o'", now + 30 * DAY));
        let next = |id: &str| store::rows(&b.a.inner.db().unwrap(), "SELECT next_ms FROM schedules WHERE id=?1", &[&id]).unwrap()[0]["next_ms"].as_i64().unwrap();
        let active = || store::rows(&b.a.inner.db().unwrap(), "SELECT id FROM records WHERE kind='standing' AND state='active'", &[]).unwrap().len();
        // The clock runs ahead, then a small correction: nothing happens.
        assert_eq!((b.a.watch_clock(now + 30 * DAY), b.a.watch_clock(now + 30 * DAY - 5_000), active()), (Ok(false), Ok(false), 1));
        assert_eq!(b.a.watch_clock(now), Ok(true));
        assert_eq!((active(), next("i"), next("o")), (0, now + 3_600_000, now + 40 * DAY));
        assert!(next("d") > now && next("d") <= now + 25 * 3_600_000);
        assert_eq!(b.a.watch_clock(now + 61_000), Ok(false), "told once");
        let told = store::rows(&b.a.inner.db().unwrap(), "SELECT body FROM notifications WHERE title='The clock was set back'", &[]).unwrap();
        assert!(told.len() == 1 && told[0]["body"].as_str().unwrap().starts_with("Permissions with an end"), "{told:?}");
    }
}
