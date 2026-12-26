//! Changes outside this computer. Each one is recorded with its exact content
//! before it happens, is allowed by the owner for that content only, and can be
//! carried out once. The services behind it are simulated: DAKZO keeps their
//! records itself. Only email is real once the owner connected an account.
use super::{classify, delivery, files, hosting, issues, mail, practice, releases, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};

/// An approval that was left open this long no longer describes a fresh decision.
const OPEN_FOR: i64 = 24 * 3_600_000;
/// Advance permissions and open approvals never come back with old data.
pub(super) const AFTER_RESTORE: &str = "UPDATE records SET state='revoked' WHERE kind='standing' AND state='active'; UPDATE service_actions SET status='expired' WHERE status='pending'; UPDATE service_grants SET revoked=1; UPDATE service_targets SET automatic=0; UPDATE triggers SET enabled=0,next_ms=NULL; UPDATE records SET state='expired' WHERE kind='proposal' AND state='open';";

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    Actions { project_id: String },
    Decide { id: String, approve: bool },
    Tracker { project_id: String },
    TrackerUse { project_id: String, github: bool },
    GithubIssues { project_id: String },
    TurnIssue { project_id: String, id: String, state: String },
    SyncPlan { project_id: String, roadmaps: bool, findings: bool, #[serde(default)] overwrite: Vec<String> },
    Targets { project_id: String },
    Connect { project_id: String, provider: String, resource: String, name: String, environment: String, branch: String },
    Disconnect { id: String },
    Inspect { id: String, what: String, release: String },
    Deploy { id: String, revision: String, settings: serde_json::Map<String, Value> },
    Automatic { id: String, on: bool },
    Change { id: String, what: String },
    PracticeAuto { id: String, on: bool },
    RenewKeys { id: String },
    Rollback { id: String },
    Rehearse { id: String },
    CheckHealth {},
    GrantRollback { id: String, uses: i64, days: i64 },
    Grants { project_id: String },
    Revoke { id: String },
    Emails { project_id: String },
    SaveEmail { project_id: String, id: Option<String>, to: Vec<String>, subject: String, body: String },
    DeleteEmail { id: String },
    AttachEmail { id: String, name: String, #[serde(default)] data: Option<String>, #[serde(default)] saved: Option<String> },
    DetachEmail { id: String, file: String },
    EmailFile { id: String, file: String },
    SendEmail { id: String },
    ConnectMail { address: String, password: String },
    DisconnectMail {},
    GrantEmail { project_id: String, to: Vec<String>, subject_start: String, uses: i64, days: i64 },
    Delivery { project_id: String, work: delivery::Step },
    Releases { id: String },
    Diagnose { id: String, release: String },
    PracticeFault { id: String, fault: String },
    PracticeIssue { project_id: String, id: String, state: String },
    Databases { project_id: String },
    /// Which PostgreSQL is installed here, if any.
    Postgres {},
    AddDatabase { project_id: String, name: String, environment: String, schema: Vec<String>, sample: String, #[serde(default)] engine: String },
    RemoveDatabase { id: String },
    PlanMigration { id: String, up: String, down: String },
    PlanWayBack { id: String, how: String },
}

/// Proof that an allowed change to one place is being carried out right now.
/// Only `carry_out` below can make one, so no other code can get a key that
/// changes something.
pub(super) struct Permit(String);
impl Permit {
    pub(super) fn covers(&self, target: &str) -> bool { !target.is_empty() && self.0 == target }
    #[cfg(test)] pub(super) fn for_test(target: &str) -> Self { Self(target.into()) }
}

/// Changes to running systems; going back stays possible under every policy.
const RELEASES: &[&str] = &["deploy", "change", "migrate", "real"];
pub(super) const NO_RELEASES: &str = "UPDATE service_actions SET status='expired' WHERE status='pending' AND kind IN('deploy','change','migrate','real')";
/// Records a change that waits for the owner. A newer version of the same
/// change replaces the older one, so only the latest can be approved.
pub(super) fn propose(db: &Connection, project: Option<&str>, kind: &str, subject: &str, title: &str, detail: &Value) -> R<String> {
    // Free text goes to people outside; settings of a place are shown hidden.
    if ["email", "sync", "pull_reply"].contains(&kind) && classify::value(detail) == classify::Level::Restricted { return Err("CLASS_RESTRICTED") }
    if RELEASES.contains(&kind) { super::policy::need(db, "releases")? }
    let (id, text, now) = (store::id(), detail.to_string(), store::now_ms());
    let t = db.unchecked_transaction().map_err(store::db_err)?;
    store::exec(&t, "UPDATE service_actions SET status='expired',decided_ms=?3 WHERE kind=?1 AND subject=?2 AND status='pending'", &[&kind, &subject, &now])?;
    store::exec(&t, "INSERT INTO service_actions(id,project_id,kind,subject,title,detail,sha256,status,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,'pending',?8)", &[&id, &project, &kind, &subject, &title, &text, &files::sha(text.as_bytes()), &now])?;
    t.commit().map_err(store::db_err)?;
    Ok(id)
}
fn shown(mut row: Value) -> Value {
    for key in ["detail", "result"] { row[key] = row[key].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null) }
    if row["kind"] == "email" || row["kind"] == "sync" || row["kind"] == "pull_reply" {
        let mut level = classify::value(&row["detail"]);
        // Files were looked at when they were added.
        if row["detail"]["files"].as_array().into_iter().flatten().any(|f| f["level"] == "confidential") { level = level.max(classify::Level::Confidential) }
        row["class"] = json!(level)
    }
    row
}

/// Records of one simulated service.
pub(super) fn simulated(db: &Connection, service: &str) -> R<Vec<(String, Value)>> {
    Ok(store::rows(db, "SELECT id,data FROM simulated WHERE service=?1 ORDER BY CAST(id AS INTEGER),id", &[&service])?.into_iter()
        .map(|r| (r["id"].as_str().unwrap_or("").to_owned(), r["data"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null))).collect())
}
pub(super) fn simulate(db: &Connection, service: &str, id: &str, data: &Value) -> R<()> {
    store::exec(db, "INSERT INTO simulated VALUES(?1,?2,?3) ON CONFLICT(service,id) DO UPDATE SET data=?3", &[&service, &id, &data.to_string()]).map(|_| ())
}

impl Assistant {
    pub(super) fn services(&self, request: Request) -> R<Value> {
        use Request as Q;
        match request {
            Q::Actions { project_id } => {
                let db = self.inner.db()?;
                expire(&db)?;
                Ok(store::rows(&db, "SELECT * FROM service_actions WHERE project_id=?1 ORDER BY status<>'pending',created_ms DESC,rowid DESC LIMIT 50", &[&project_id])?.into_iter().map(shown).collect())
            }
            Q::Databases { project_id } => self.databases(&project_id),
            Q::Postgres {} => Ok(super::postgres::installed().map_or(Value::Null, |(_, n)| json!({"version":n}))),
            Q::AddDatabase { project_id, name, environment, schema, sample, engine } => self.add_database(&project_id, &name, &environment, &schema, &sample, &engine),
            Q::RemoveDatabase { id } => self.remove_database(&id),
            Q::PlanMigration { id, up, down } => self.plan_migration(&id, &up, &down),
            Q::PlanWayBack { id, how } => self.plan_way_back(&id, &how),
            Q::Decide { id, approve } => self.decide_action(&id, approve),
            Q::Tracker { project_id } => self.tracker(&project_id),
            Q::TrackerUse { project_id, github } => self.tracker_use(&project_id, github),
            Q::GithubIssues { project_id } => self.github_issues(&project_id),
            Q::TurnIssue { project_id, id, state } => self.turn_issue(&project_id, &id, &state),
            Q::SyncPlan { project_id, roadmaps, findings, overwrite } => self.sync_plan(&project_id, roadmaps, findings, &overwrite),
            Q::Targets { project_id } => hosting::list(&*self.inner.db()?, &project_id),
            Q::Connect { project_id, provider, resource, name, environment, branch } => hosting::connect(&*self.inner.db()?, &self.keys(), &project_id, &provider, &resource, &name, &environment, &branch),
            Q::Disconnect { id } => self.disconnect(&id),
            Q::Inspect { id, what, release } => self.inspect(&id, &what, &release),
            Q::Deploy { id, revision, settings } => self.plan_release(&id, &revision, settings),
            Q::Automatic { id, on } => self.set_automatic(&id, on),
            Q::Change { id, what } => self.plan_change(&id, &what),
            Q::PracticeAuto { id, on } => { let db = self.inner.db()?; let t = hosting::target(&db, &id)?; practice::auto_deploy(&db, &t.provider, &t.resource, on) }
            Q::RenewKeys { id } => { let db = self.inner.db()?; self.keys().renew(&db, &hosting::target(&db, &id)?)?; Ok(Value::Null) }
            Q::Rollback { id } => self.plan_rollback(&id),
            Q::Rehearse { id } => self.plan_rehearsal(&id),
            Q::CheckHealth {} => Ok(json!({"changed":self.watch_releases()?})),
            Q::GrantRollback { id, uses, days } => self.grant_rollback(&id, uses, days),
            Q::Grants { project_id } => Ok(store::rows(&*self.inner.db()?, "SELECT * FROM service_grants WHERE project_id=?1 AND revoked=0 AND until_ms>?2 ORDER BY created_ms DESC,rowid DESC", &[&project_id, &store::now_ms()])?.into_iter().map(|mut g| { g["scope"] = g["scope"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null); g }).collect()),
            Q::Revoke { id } => { store::one(&*self.inner.db()?, "UPDATE service_grants SET revoked=1 WHERE id=?1 AND revoked=0", &[&id])?; Ok(Value::Null) }
            Q::Emails { project_id } => mail::state(&*self.inner.db()?, &project_id),
            Q::SaveEmail { project_id, id, to, subject, body } => Ok(json!({"id":mail::save(&*self.inner.db()?, &project_id, None, id.as_deref(), &to, &subject, &body)?})),
            Q::DeleteEmail { id } => mail::delete(&*self.inner.db()?, &id).map(|_| Value::Null),
            Q::AttachEmail { id, name, data, saved } => self.attach_email(&id, &name, data.as_deref(), saved.as_deref()),
            Q::DetachEmail { id, file } => self.detach_email(&id, &file),
            Q::EmailFile { id, file } => self.email_file(&id, &file),
            Q::ConnectMail { address, password } => self.gmail_connect(&address, &password),
            Q::DisconnectMail {} => self.gmail_disconnect(),
            Q::SendEmail { id } => self.send_email(&id),
            Q::GrantEmail { project_id, to, subject_start, uses, days } => { (self.inner.fence)()?; mail::grant(&*self.inner.db()?, &project_id, &to, &subject_start, uses, days).map(|_| Value::Null) }
            Q::Delivery { project_id, work } => self.delivery(&project_id, work),
            Q::Releases { id } => releases::history(&*self.inner.db()?, &id),
            Q::Diagnose { id, release } => self.diagnose(&id, &release),
            Q::PracticeFault { id, fault } => { let db = self.inner.db()?; let t = hosting::target(&db, &id)?; practice::fault(&db, &t.provider, &t.resource, &fault) }
            Q::PracticeIssue { project_id, id, state } => issues::practice(&*self.inner.db()?, &project_id, &id, &state),
        }
    }
    fn decide_action(&self, id: &str, approve: bool) -> R<Value> {
        if approve { (self.inner.fence)()? }
        {
            let db = self.inner.db()?;
            expire(&db)?;
            if !approve {
                store::one(&db, "UPDATE service_actions SET status='rejected',decided_ms=?2 WHERE id=?1 AND status='pending'", &[&id, &store::now_ms()]).map_err(|_| "APPROVAL_NOT_PENDING")?;
                return Ok(Value::Null);
            }
        }
        self.carry_out(id, "owner")
    }
    /// Anything not decided by the owner in person needs its own permission.
    fn permitted(&self, action: &Value, allowed_by: &str) -> R<()> {
        if allowed_by == "owner" { return Ok(()) }
        let detail = shown(action.clone())["detail"].take();
        match (allowed_by, action["kind"].as_str()) {
            ("automatic", Some("deploy" | "change" | "rehearsal")) => releases::alone(&*self.inner.db()?, &detail),
            (_, Some("rollback")) => self.use_rollback_grant(allowed_by.strip_prefix("grant:").ok_or("GRANT_NOT_VALID")?, &detail),
            (_, Some("email")) => self.use_email_grant(allowed_by.strip_prefix("grant:").ok_or("GRANT_NOT_VALID")?, &detail),
            _ => Err("SERVICE_UNSUPPORTED"),
        }
    }
    /// Carries out one recorded change. Taking it from pending to running comes
    /// first, so it cannot happen twice, not even after a crash.
    pub(super) fn carry_out(&self, id: &str, allowed_by: &str) -> R<Value> {
        (self.inner.fence)()?;
        let action = {
            let db = self.inner.db()?;
            let now = store::now_ms();
            store::one(&db, "UPDATE service_actions SET status='running',allowed_by=?2,decided_ms=?3 WHERE id=?1 AND status='pending'", &[&id, &allowed_by, &now]).map_err(|_| "APPROVAL_NOT_PENDING")?;
            store::row(&db, "SELECT * FROM service_actions WHERE id=?1", &[&id])?
        };
        let text = action["detail"].as_str().unwrap_or("");
        let outcome = if action["sha256"].as_str() != Some(files::sha(text.as_bytes()).as_str()) { Err("SERVICE_ACTION_CHANGED") } else if let Err(code) = self.permitted(&action, allowed_by) { Err(code) } else {
            let action = shown(action.clone());
            let permit = Permit(action["detail"]["target_id"].as_str().unwrap_or("").to_owned());
            match action["kind"].as_str() {
                Some("sync") => issues::apply(self, action["project_id"].as_str().unwrap_or(""), &action["detail"]),
                Some("email") => self.deliver(&action["detail"]),
                Some("real") => self.real_change(action["project_id"].as_str().unwrap_or(""), &action["detail"], &permit),
                Some("pull_reply") => self.remark_send(&action["detail"]),
                Some("apple_event") => self.apple_write(&action["detail"]),
                Some("change") => self.change(&action["detail"], &permit),
                Some("rollback") => self.roll_back(id, &action["detail"], &permit),
                Some("rehearsal") => self.rehearse(id, &action["detail"], &permit),
                Some("migrate") => self.migrate_database(false, &action["detail"], &permit),
                Some("migrate_back") => self.migrate_database(true, &action["detail"], &permit),
                Some("deploy") => self.release(id, &action["detail"], &permit),
                _ => Err("SERVICE_UNSUPPORTED"),
            }
        };
        let db = self.inner.db()?;
        let (status, result, error) = match &outcome { Ok(v) => ("done", v.to_string(), None), Err(code) => ("failed", "{}".into(), Some(*code)) };
        store::exec(&db, "UPDATE service_actions SET status=?2,result=?3,error=?4,ended_ms=?5 WHERE id=?1", &[&id, &status, &result, &error, &store::now_ms()])?;
        drop(db);
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        outcome
    }
}
fn expire(db: &Connection) -> R<()> {
    let now = store::now_ms();
    store::exec(db, "UPDATE service_actions SET status='expired',decided_ms=?1 WHERE status='pending' AND created_ms<?2", &[&now, &(now - OPEN_FOR)]).map(|_| ())
}

#[cfg(test)]
pub(super) struct Bench { pub a: Assistant, pub dir: std::path::PathBuf, pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>, pub project: String, pub events: std::sync::Arc<std::sync::Mutex<Vec<Value>>> }
#[cfg(test)]
impl Bench {
    pub fn new() -> Self {
        let dir = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("dakzo-services-{}", store::id()));
        std::fs::create_dir_all(dir.join("project")).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (flag, events) = (stop.clone(), std::sync::Arc::<std::sync::Mutex<Vec<Value>>>::default());
        let a = Assistant::new(dir.join("data"), Box::new(move || if flag.load(std::sync::atomic::Ordering::SeqCst) { Err("EMERGENCY_STOP_LATCHED") } else { Ok(()) }), Box::new({ let events = events.clone(); move |e| events.lock().unwrap().push(e) }), None);
        let mut bench = Self { a, dir, stop, project: String::new(), events };
        bench.project = bench.call(json!({"op":"add_project","path":bench.dir.join("project"),"name":"P"})).unwrap()["id"].as_str().unwrap().into();
        // Email starts switched off; these tests are about what happens after the owner allowed it.
        bench.call(json!({"op":"work","request":{"do":"set_permission","key":"email","project_id":null,"on":true}})).unwrap();
        bench
    }
    pub fn call(&self, v: Value) -> R<Value> { self.a.call(serde_json::from_value(v).unwrap()) }
    pub fn ask(&self, v: Value) -> R<Value> { self.call(json!({"op":"services","request":v})) }
    pub fn target(&self, resource: &str, environment: &str) -> String { self.ask(json!({"do":"connect","project_id":self.project,"provider":"render","resource":resource,"name":environment,"environment":environment,"branch":environment})).unwrap()["id"].as_str().unwrap().into() }
    pub fn propose(&self, id: &str, revision: &str, settings: Value) -> R<String> { self.ask(json!({"do":"deploy","id":id,"revision":revision,"settings":settings})).map(|v| v["action_id"].as_str().unwrap().to_owned()) }
    pub fn deploy(&self, id: &str, revision: &str, settings: Value) -> R<Value> { let a = self.propose(id, revision, settings)?; self.ask(json!({"do":"decide","id":a,"approve":true})) }
    pub fn live(&self, id: &str) -> Value { self.ask(json!({"do":"inspect","id":id,"what":"releases","release":""})).unwrap().as_array().unwrap().iter().find(|r| r["status"] == "live").cloned().unwrap_or(Value::Null) }
    pub fn sql(&self, text: &str) { self.a.inner.db().unwrap().execute_batch(text).unwrap() }
}
#[cfg(test)]
impl Drop for Bench { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

#[cfg(test)]
mod tests {
    use super::*;
    fn waiting(b: &Bench) -> String { propose(&b.a.inner.db().unwrap(), Some(&b.project), "sync", "s", "T", &json!({"changes":[]})).unwrap() }
    #[test]
    fn an_approval_covers_one_exact_change_once() {
        let b = Bench::new();
        let (old, new) = (waiting(&b), waiting(&b));
        let decide = |id: &str, approve: bool| b.ask(json!({"do":"decide","id":id,"approve":approve}));
        assert_eq!(decide(&old, true), Err("APPROVAL_NOT_PENDING"));
        decide(&new, true).unwrap();
        assert_eq!(decide(&new, true), Err("APPROVAL_NOT_PENDING"));
        // Changed content, a refusal, an old question and the emergency stop.
        let id = waiting(&b);
        b.sql(&format!("UPDATE service_actions SET detail='{{\"changes\":[1]}}' WHERE id='{id}'"));
        assert_eq!(decide(&id, true), Err("SERVICE_ACTION_CHANGED"));
        let id = waiting(&b);
        decide(&id, false).unwrap();
        assert_eq!(decide(&id, true), Err("APPROVAL_NOT_PENDING"));
        let id = waiting(&b);
        b.sql("UPDATE service_actions SET created_ms=created_ms-90000000 WHERE status='pending'");
        assert_eq!(decide(&id, true), Err("APPROVAL_NOT_PENDING"));
        let id = waiting(&b);
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(decide(&id, true), Err("EMERGENCY_STOP_LATCHED"));
        assert_eq!(b.ask(json!({"do":"actions","project_id":b.project})).unwrap()[0]["status"], "pending");
    }
    #[test]
    fn a_change_cut_off_by_a_crash_is_unknown_and_never_repeated() {
        let b = Bench::new();
        let id = waiting(&b);
        b.sql("UPDATE service_actions SET status='running'");
        let again = store::open(&b.dir.join("data/assistant.sqlite")).unwrap();
        assert_eq!(store::row(&again, "SELECT status FROM service_actions", &[]).unwrap()["status"], "unknown");
        assert_eq!(b.a.carry_out(&id, "owner"), Err("APPROVAL_NOT_PENDING"));
    }
}
