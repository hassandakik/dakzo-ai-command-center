//! The security record: decisions of the owner, use of permissions, refused
//! actions and security events. Every entry carries the fingerprint of the one
//! before it, and the newest fingerprint is also kept in a file beside the
//! database, so changed, missing or cut-off entries are noticed. Someone who
//! can rewrite both the database and that file could still hide it.
use super::{files, redact::redact, services, store::{self, R}, work, Assistant, Inner, Request};
use rusqlite::Connection;
use serde_json::{json, Value};

/// Refusals that say what a task tried although it may not.
pub(super) const REFUSED: &[&str] = &["PATH_REJECTED", "PATH_REDIRECT_REFUSED", "SECRET_FILE_REFUSED", "CLASS_CLOSED", "CLASS_RESTRICTED", "WEB_ADDRESS_REJECTED", "WEB_ADDRESS_LEAKS", "WEB_ADDRESS_HAS_SECRET", "RULE_PROTECTED", "The model asked for a tool that is not allowed in this mode"];

fn seal(seq: i64, ms: i64, kind: &str, subject: &str, detail: &str, previous: &str) -> String {
    // A list in JSON keeps the parts apart, whatever they contain.
    files::sha(json!([seq, ms, kind, subject, detail, previous]).to_string().as_bytes())
}
fn head(db: &Connection) -> R<(i64, String)> {
    Ok(store::rows(db, "SELECT seq,sha256 FROM audit ORDER BY seq DESC LIMIT 1", &[])?.pop().map_or((0, String::new()), |r| (r["seq"].as_i64().unwrap_or(0), r["sha256"].as_str().unwrap_or("").into())))
}
fn anchor(inner: &Inner) -> Option<Value> { std::fs::read_to_string(inner.dir.join("audit.anchor")).ok().and_then(|t| serde_json::from_str(&t).ok()) }
fn keep(inner: &Inner, seq: i64, sha: &str, broken: Value) -> R<()> {
    let (to, part) = (inner.dir.join("audit.anchor"), inner.dir.join("audit.anchor.new"));
    std::fs::write(&part, json!({"seq":seq,"sha256":sha,"broken":broken}).to_string()).and_then(|()| std::fs::rename(&part, &to)).map_err(|_| "ASSISTANT_STORE_FAILED")
}
/// What the file beside the database says about its newest entry.
fn compare(inner: &Inner, db: &Connection) -> R<Vec<Value>> {
    let (seq, sha) = head(db)?;
    let Some(a) = anchor(inner) else { return Ok(if seq == 0 { vec![] } else { vec![json!({"seq":seq,"why":"no_anchor"})] }) };
    let mut out = a["broken"].as_array().cloned().unwrap_or_default();
    let (was, want) = (a["seq"].as_i64().unwrap_or(0), a["sha256"].as_str().unwrap_or(""));
    if (was, want) == (seq, sha.as_str()) { return Ok(out) }
    let there = store::rows(db, "SELECT sha256 FROM audit WHERE seq=?1", &[&was])?.pop().map(|r| r["sha256"] == want).unwrap_or(was == 0);
    // Ended between the entry and its file: one entry ahead, nothing lost.
    if there && seq == was + 1 { return Ok(out) }
    let new = json!({"seq":was,"why":if was > seq { "cut" } else { "changed" }});
    if !out.contains(&new) { out.push(new) }
    Ok(out)
}
pub(super) fn add(inner: &Inner, db: &Connection, kind: &str, subject: &str, detail: &str) -> R<()> {
    let broken = compare(inner, db)?;
    let (last, previous) = head(db)?;
    // Numbers that were once used are not used again after a cut.
    let seq = last.max(anchor(inner).and_then(|a| a["seq"].as_i64()).unwrap_or(0)) + 1;
    let (ms, subject, detail) = (store::now_ms(), files::clip(&redact(subject), 300), files::clip(&redact(detail), 2000));
    let sha = seal(seq, ms, kind, &subject, &detail, &previous);
    store::exec(db, "INSERT INTO audit VALUES(?1,?2,?3,?4,?5,?6,?7)", &[&seq, &ms, &kind, &subject, &detail, &previous, &sha])?;
    keep(inner, seq, &sha, broken.into())
}
/// Recalculates every entry.
pub(super) fn verify(inner: &Inner, db: &Connection) -> R<Value> {
    let mut bad = compare(inner, db)?;
    let (mut previous, mut next, mut count) = (String::new(), 1, 0);
    let mut all = db.prepare("SELECT seq,ms,kind,subject,detail,previous,sha256 FROM audit ORDER BY seq").map_err(store::db_err)?;
    let mut rows = all.query([]).map_err(store::db_err)?;
    while let Some(r) = rows.next().map_err(store::db_err)? {
        let text = |n: usize| r.get::<_, String>(n).map_err(store::db_err);
        let (seq, ms): (i64, i64) = (r.get(0).map_err(store::db_err)?, r.get(1).map_err(store::db_err)?);
        let (before, sha) = (text(5)?, text(6)?);
        if seal(seq, ms, &text(2)?, &text(3)?, &text(4)?, &before) != sha { bad.push(json!({"seq":seq,"why":"changed"})) }
        else if seq != next || before != previous { bad.push(json!({"seq":seq,"why":"missing_before"})) }
        (previous, next, count) = (sha, seq + 1, count + 1);
    }
    bad.dedup();
    Ok(json!({"ok":bad.is_empty(),"entries":count,"problems":bad.into_iter().take(20).collect::<Vec<_>>(),"checked_ms":store::now_ms()}))
}
/// After a damaged database was replaced. A backup or an empty start brings
/// another record, so the last known mark of the lost one is written into it.
/// A repaired file is compared as usual: entries that were lost stay visible.
pub(super) fn after_rescue(inner: &Inner, db: &Connection, how: &str) -> R<()> {
    let before = anchor(inner);
    if how != "repair" { let (seq, sha) = head(db)?; keep(inner, seq, &sha, json!([]))? }
    let mark = before.map_or("unknown".to_owned(), |a| format!("entry {} sha256 {}{}", a["seq"], a["sha256"].as_str().unwrap_or(""), if a["broken"].as_array().is_some_and(|b| !b.is_empty()) { ", already changed before" } else { "" }));
    add(inner, db, "security", "Rescued damaged data", &format!("{how}\nrecord before: {mark}"))
}
/// Called when a step of a task ends; only what matters for safety is kept.
pub(super) fn activity(inner: &Inner, db: &Connection, id: i64, error: Option<&str>) -> R<()> {
    let row = store::row(db, "SELECT kind,title,result,run_id FROM activities WHERE id=?1", &[&id])?;
    let of = |k: &str| row[k].as_str().unwrap_or("");
    let about = |more: &str| format!("{more}\ntask {}", of("run_id"));
    match (of("kind"), error) {
        (_, Some(code)) if REFUSED.contains(&code) => add(inner, db, "violation", of("title"), &about(code)),
        ("security", None) => add(inner, db, "security", of("title"), &about(of("result"))),
        ("approval", None) if !of("result").starts_with("Approved by you") => add(inner, db, "permission", of("title"), &about(of("result"))),
        _ => Ok(()),
    }
}

type Entry = (&'static str, &'static str, String);
/// Requests of the owner that belong in the record.
fn describe(db: &Connection, request: &Request) -> Option<Entry> {
    use Request as Q;
    let named = |table: &str, id: &str| store::rows(db, &format!("SELECT * FROM {table} WHERE id=?1"), &[&id]).ok().and_then(|mut r| r.pop()).map(|r| ["title", "name", "kind"].iter().find_map(|k| r[*k].as_str()).unwrap_or("").to_owned()).unwrap_or_default();
    let project = |id: &str| named("projects", id);
    let limits = |uses: &i64, days: &i64| format!("{uses} times, {days} days");
    Some(match request {
        Q::Decide { approval_id, approve, allow_edits, without_review, .. } => ("approval", if *approve { "Approved in a chat" } else { "Rejected in a chat" }, format!("{}{}{}", named("approvals", approval_id), if *approve && *allow_edits { " + all edits of this task" } else { "" }, if *approve && *without_review { " (without the required review)" } else { "" })),
        Q::Work { request } => match request {
            work::Request::DecideProposal { id, approve, without_review } => ("approval", if *approve { "Approved a prepared change" } else { "Rejected a prepared change" }, format!("{}{}", named("records", id), if *without_review == Some(true) { " (without the required review)" } else { "" })),
            work::Request::UndoProposal { id } => ("sensitive", "Undid a prepared change", named("records", id)),
            work::Request::SaveClasses { project_id, .. } => ("permission", "Changed data levels", project(project_id)),
            work::Request::GrantStanding { project_id, what, paths, uses, days, .. } => ("permission", "Gave a standing work permission", format!("{}: {what} {} ({})", project(project_id), paths.join(", "), limits(uses, days))),
            work::Request::RevokeStanding { id } => ("permission", "Withdrew a standing permission", named("records", id)),
            work::Request::DecideSoftware { id, state } => ("approval", "Answered a software request", format!("{}: {state}", named("records", id))),
            work::Request::SettleReview { test, answer, .. } => ("approval", "Settled a disagreement", if test.is_empty() { answer.clone() } else { format!("test {test}") }),
            work::Request::SaveMending { project_id, on } => ("permission", if *on { "Switched automatic fixing on" } else { "Switched automatic fixing off" }, project(project_id)),
            work::Request::ChooseModel { role, model } => ("approval", "Chose the model for a kind of work", format!("{role}: {}", model.as_deref().unwrap_or("automatic"))),
            work::Request::ReleaseIncident { id } => ("security", "Released a contained chat", named("records", id)),
            _ => return None,
        },
        Q::Services { request } => match request {
            services::Request::Decide { id, approve } => ("approval", if *approve { "Approved an online action" } else { "Rejected an online action" }, named("service_actions", id)),
            services::Request::GrantEmail { project_id, to, uses, days, .. } => ("permission", "Gave a standing email permission", format!("{}: {} ({})", project(project_id), to.join(", "), limits(uses, days))),
            services::Request::GrantRollback { id, uses, days } => ("permission", "Gave a standing rollback permission", format!("{} ({})", named("service_targets", id), limits(uses, days))),
            services::Request::Revoke { id } => ("permission", "Withdrew a standing permission", id.clone()),
            services::Request::Automatic { id, on } => ("permission", if *on { "Switched automatic releases on" } else { "Switched automatic releases off" }, named("service_targets", id)),
            services::Request::RenewKeys { id } => ("sensitive", "Renewed service keys", named("service_targets", id)),
            services::Request::Connect { name, environment, .. } => ("permission", "Connected a hosting place", format!("{name} ({environment})")),
            services::Request::Disconnect { id } => ("permission", "Disconnected a hosting place", named("service_targets", id)),
            _ => return None,
        },
        Q::SaveRules { id, rules } => ("permission", "Changed protected files", format!("{}: {}", project(id), rules.len())),
        Q::SaveSetting { key, value } if !["theme", "accent", "language", "home"].contains(&key.as_str()) => ("permission", "Changed a setting", format!("{key} = {value}")),
        Q::AddProject { path, .. } => ("permission", "Gave access to a folder", path.clone()),
        Q::UndoEdit { edit_id } => ("sensitive", "Took an edit back", edit_id.clone()),
        Q::DeleteConversation { id } => ("sensitive", "Deleted a chat", id.clone()),
        Q::OutsideOn { dir, .. } => ("permission", "Chose a second place for backups", dir.clone()),
        Q::OutsideOff {} => ("permission", "Stopped copies to the second place for backups", String::new()),
        Q::DeleteBackup { name } => ("sensitive", "Deleted a backup", name.clone()),
        Q::ExportBackup { name, .. } => ("sensitive", "Exported a backup", name.clone()),
        Q::RestoreBackup { name, .. } => ("sensitive", "Restored a backup", name.clone()),
        // Never the passcode itself, only that something was tried.
        Q::SetLock { passcode, .. } => ("permission", if passcode.is_some() { "Set the app lock" } else { "Removed the app lock" }, String::new()),
        Q::Unlock { .. } => ("security", "Unlocked the app", String::new()),
        _ => return None,
    })
}
impl Assistant {
    pub(crate) fn call(&self, request: Request) -> R<Value> {
        let entry = self.inner.db().ok().and_then(|db| describe(&db, &request));
        let Some((kind, subject, detail)) = entry else { return self.serve(request) };
        let restores = matches!(request, Request::RestoreBackup { .. });
        // A restored database brings its own older record; this one is kept as a file.
        let kept = if restores { Some(self.set_aside()?) } else { None };
        let result = self.serve(request);
        let wrote = self.inner.db().and_then(|db| {
            if let (Some(file), Ok(_)) = (&kept, &result) {
                let (seq, sha) = head(&db)?;
                keep(&self.inner, seq, &sha, json!([]))?;
                add(&self.inner, &db, "security", "The record before a restored backup was kept", file)?;
            }
            add(&self.inner, &db, kind, subject, &match &result { Ok(_) => detail.clone(), Err(code) => format!("{detail}\nnot done: {code}") })
        });
        // What was done stays done, but a record that cannot be kept is said aloud.
        if wrote.is_err() { if let Ok(db) = self.inner.db() { let _ = store::notify(&db, "error", "The security record could not be written", subject, None); } }
        result
    }
    fn set_aside(&self) -> R<String> {
        let db = self.inner.db()?;
        let all = store::rows(&db, "SELECT * FROM audit ORDER BY seq", &[])?;
        let state = verify(&self.inner, &db)?;
        let text = json!({"state":state,"entries":all}).to_string();
        let name = format!("audit-{}.json", store::now_ms());
        super::vault::write(&self.inner.dir.join(&name), text.as_bytes()).map_err(|_| "ASSISTANT_STORE_FAILED")?;
        Ok(format!("{name} · {} entries · sha256 {}", all.len(), files::sha(text.as_bytes())))
    }
    pub(super) fn audit(&self, kind: &str) -> R<Value> {
        let db = self.inner.db()?;
        Ok(json!({"state":verify(&self.inner, &db)?,"entries":store::rows(&db, "SELECT seq,ms,kind,subject,detail,substr(sha256,1,12) AS mark FROM audit WHERE ?1='' OR kind=?1 ORDER BY seq DESC LIMIT 200", &[&kind])?}))
    }
    /// Once a day, and says so once when something no longer fits.
    pub(super) fn watch_audit(&self) -> R<()> {
        let db = self.inner.db()?;
        let last = store::rows(&db, "SELECT state,updated_ms FROM records WHERE id='audit-check'", &[])?.pop();
        if last.as_ref().and_then(|r| r["updated_ms"].as_i64()).is_some_and(|t| store::now_ms() - t < 86_400_000) { return Ok(()) }
        let v = verify(&self.inner, &db)?;
        let (state, now) = (if v["ok"] == true { "ok" } else { "broken" }, store::now_ms());
        if state == "broken" && last.is_none_or(|r| r["state"] != "broken") { store::notify(&db, "error", "The security record was changed", "Open Security to see where.", None)? }
        store::exec(&db, "INSERT INTO records VALUES('audit-check',NULL,NULL,'audit_check','',?1,?2,?3,?3) ON CONFLICT(id) DO UPDATE SET state=?1,data=?2,updated_ms=?3", &[&state, &v.to_string(), &now]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn fill(b: &Bench) { let db = b.a.inner.db().unwrap(); for n in 0..4 { add(&b.a.inner, &db, "approval", &format!("Entry {n}"), "password=hunter2-long-secret").unwrap() } }
    fn state(b: &Bench) -> Value { verify(&b.a.inner, &b.a.inner.db().unwrap()).unwrap() }
    fn tamper(b: &Bench, sql: &str) { b.a.inner.db().unwrap().execute_batch(&format!("DROP TRIGGER audit_no_change; DROP TRIGGER audit_no_delete; {sql}")).unwrap() }
    #[test]
    fn every_kind_of_tampering_is_noticed_and_stays_noticed() {
        for (sql, why) in [("UPDATE audit SET detail='nothing' WHERE seq=2", "changed"), ("DELETE FROM audit WHERE seq=2", "missing_before"), ("DELETE FROM audit WHERE seq>=3", "cut"), ("DELETE FROM audit", "cut"), ("UPDATE audit SET sha256='x' WHERE seq=(SELECT MAX(seq) FROM audit)", "changed")] {
            let b = Bench::new();
            fill(&b);
            assert_eq!(state(&b)["ok"], true);
            assert!(b.a.inner.db().unwrap().execute("UPDATE audit SET detail='x'", []).is_err(), "ordinary changes are refused");
            tamper(&b, sql);
            let has = || state(&b)["problems"].as_array().unwrap().iter().any(|p| p["why"] == why);
            assert!(has(), "{sql}");
            add(&b.a.inner, &b.a.inner.db().unwrap(), "approval", "Later", "").unwrap();
            assert!(has(), "{sql}: a later entry does not cover it up");
            b.a.watch_audit().unwrap();
            b.a.watch_audit().unwrap();
            assert_eq!(store::rows(&b.a.inner.db().unwrap(), "SELECT id FROM notifications WHERE title='The security record was changed'", &[]).unwrap().len(), 1);
        }
        let b = Bench::new();
        fill(&b);
        std::fs::remove_file(b.a.inner.dir.join("audit.anchor")).unwrap();
        assert_eq!(state(&b)["problems"][0]["why"], "no_anchor");
    }
    #[test]
    fn decisions_are_recorded_without_secrets_and_failures_are_named() {
        let b = Bench::new();
        fill(&b);
        std::fs::write(b.dir.join("project/keep.txt"), "x").unwrap();
        b.call(json!({"op":"save_rules","id":b.project,"rules":[{"path":"keep.txt","text":"Never touch"}]})).unwrap();
        b.call(json!({"op":"save_setting","key":"theme","value":"dark"})).unwrap();
        let _ = b.call(json!({"op":"set_lock","current":"wrong-current-1","passcode":"4711-secret-code"}));
        let _ = b.call(json!({"op":"decide","approval_id":"none","approve":true,"note":"","allow_edits":false}));
        let v = b.call(json!({"op":"work","request":{"do":"audit","kind":""}})).unwrap();
        let text = v.to_string();
        assert!(!text.contains("hunter2") && !text.contains("4711") && !text.contains("wrong-current"));
        assert!(text.contains("Changed protected files") && text.contains("NOT_FOUND") && !text.contains("dark"));
        assert_eq!(v["state"]["ok"], true);
        assert!(b.call(json!({"op":"work","request":{"do":"audit","kind":"permission"}})).unwrap()["entries"].as_array().unwrap().iter().all(|e| e["kind"] == "permission"));
    }
}
