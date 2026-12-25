//! One day of recorded work, counted from the database. No model writes it.
use super::{store::{self, R}, Assistant};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// `day` is a local date; without one, today.
pub(super) fn day(db: &Connection, day: Option<&str>, now: i64) -> R<Value> {
    let (name, from, to): (String, i64, i64) = db.query_row(
        "SELECT d,CAST(strftime('%s',d,'utc') AS INTEGER)*1000,CAST(strftime('%s',d,'+1 day','utc') AS INTEGER)*1000 FROM (SELECT COALESCE(?1,date(?2/1000,'unixepoch','localtime')) AS d) WHERE date(d)=d",
        params![day, now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
    let count = |sql: &str| db.query_row(sql, [from, to], |r| r.get::<_, i64>(0)).map_err(store::db_err);
    let ended = |status: &str| count(&format!("SELECT COUNT(*) FROM runs WHERE ended_ms>=?1 AND ended_ms<?2 AND status IN({status})"));
    Ok(json!({
        "day": name,
        "completed": ended("'completed'")?, "failed": ended("'failed','interrupted'")?, "cancelled": ended("'cancelled'")?,
        "files_changed": count("SELECT COUNT(DISTINCT project_id||':'||path) FROM edits WHERE state='applied' AND created_ms>=?1 AND created_ms<?2")?,
        "commits": count("SELECT COUNT(*) FROM activities WHERE kind='git' AND status='done' AND title LIKE 'Committing to %' AND ended_ms>=?1 AND ended_ms<?2")?,
        "pushes": count("SELECT COUNT(*) FROM activities WHERE kind='git' AND tool='GitHub' AND status='done' AND title LIKE 'Pushing %' AND ended_ms>=?1 AND ended_ms<?2")?,
        "approved": count("SELECT COUNT(*) FROM approvals WHERE status='approved' AND decided_ms>=?1 AND decided_ms<?2")?,
        "rejected": count("SELECT COUNT(*) FROM approvals WHERE status='rejected' AND decided_ms>=?1 AND decided_ms<?2")?,
        "saved_files": count("SELECT COUNT(*) FROM artifacts WHERE created_ms>=?1 AND created_ms<?2")?,
        "tasks": store::rows(db, "SELECT r.id,r.conversation_id,r.status,r.error,r.ended_ms,c.title,(SELECT COUNT(DISTINCT path) FROM edits WHERE run_id=r.id AND state='applied') AS files,(SELECT COUNT(*) FROM activities WHERE run_id=r.id AND kind='git' AND status='done' AND title LIKE 'Committing to %') AS commits,(SELECT COUNT(*) FROM activities WHERE run_id=r.id AND (kind='browser' AND (result LIKE 'RESULT: every step passed.%' OR result LIKE 'RESULT: a step failed.%') OR kind='test' AND (status='done' OR error='MIGRATION_HAS_PROBLEMS'))) AS tests FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE r.ended_ms>=?1 AND r.ended_ms<?2 ORDER BY r.status='completed',r.ended_ms DESC LIMIT 100", &[&from, &to])?,
        // What needs the owner now, whichever day is shown.
        "blocked": store::rows(db, "SELECT title FROM goals WHERE status='blocked' ORDER BY updated_ms DESC LIMIT 20", &[])?,
    }))
}

impl Assistant {
    /// One notification a day at the chosen time, or later that day if DAKZO
    /// was closed then. A day without work is not announced.
    pub(super) fn summary_if_due(&self, now: i64) -> R<bool> {
        let db = self.inner.db()?;
        let Some(at) = store::setting(&db, "daily_summary").filter(|v| v.len() == 5) else { return Ok(false) };
        let (today, time): (String, String) = db.query_row("SELECT date(?1/1000,'unixepoch','localtime'),strftime('%H:%M',?1/1000,'unixepoch','localtime')", [now], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store::db_err)?;
        if time < at || store::setting(&db, "summary_sent").as_deref() == Some(&today) { return Ok(false) }
        let s = day(&db, None, now)?;
        store::exec(&db, "INSERT INTO settings VALUES('summary_sent',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&today])?;
        if s["tasks"] == json!([]) && s["blocked"] == json!([]) { return Ok(false) }
        let body = format!("Completed: {} · Not finished: {} · Files changed: {} · Blocked roadmaps: {}", s["completed"], s["failed"], s["files_changed"], s["blocked"].as_array().map_or(0, Vec::len));
        store::notify(&db, "info", "Daily summary", &body, None)?;
        Ok(true)
    }
}
