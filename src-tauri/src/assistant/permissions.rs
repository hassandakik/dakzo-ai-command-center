//! Every permission in one list. Personal services are off until the owner
//! switches each one on; switched off, it is refused where the work happens,
//! not only hidden. Only when and how often something was used is kept here,
//! never what was read or written.
use super::{ledger, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

/// Personal services, each with the setting that holds the owner's word.
const PERSONAL: &[(&str, &str)] = &[("web", "web"), ("email", "perm_email"), ("inbox", "perm_inbox"), ("calendar", "perm_calendar"), ("office", "perm_office"), ("browser", "perm_browser"), ("desktop", "perm_desktop"), ("cloud", "perm_cloud"), ("models", "perm_models"), ("voice", "perm_voice"), ("dictation", "perm_dictation")];
fn setting(key: &str) -> R<&'static str> { PERSONAL.iter().find(|p| p.0 == key).map(|p| p.1).ok_or("NOT_FOUND") }
pub(super) fn on(db: &Connection, key: &str) -> bool { setting(key).is_ok_and(|s| store::setting(db, s).as_deref() == Some("1")) }
pub(super) fn need(db: &Connection, key: &str) -> R<()> { if on(db, key) { Ok(()) } else { Err("PERMISSION_OFF") } }
fn put(db: &Connection, key: &str, value: &str) -> R<()> { store::exec(db, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key, &value]).map(|_| ()) }
fn uses(db: &Connection, key: &str) -> (Option<i64>, i64) {
    let v = store::setting(db, &format!("used_{key}")).unwrap_or_default();
    v.split_once(' ').and_then(|(ms, n)| Some((Some(ms.parse().ok()?), n.parse().ok()?))).unwrap_or((None, 0))
}
/// Switches one off; a key that is no personal service is left alone.
pub(super) fn end(db: &Connection, key: &str) -> R<()> { setting(key).map_or(Ok(()), |s| put(db, s, "0")) }
/// Notes one use. It is refused when the owner has not allowed it.
pub(super) fn used(db: &Connection, key: &str) -> R<()> { need(db, key)?; let n = uses(db, key).1 + 1; put(db, &format!("used_{key}"), &format!("{} {n}", store::now_ms())) }

impl Assistant {
    pub(super) fn permissions(&self) -> R<Value> {
        let db = self.inner.db()?;
        let personal: Vec<Value> = PERSONAL.iter().map(|(key, _)| {
            let (mut last, mut count) = uses(&db, key);
            // Pages were already recorded one by one before this list existed.
            if *key == "web" { let r = store::rows(&db, "SELECT max(ended_ms) AS last,count(*) AS n FROM activities WHERE kind='web' AND status='done' AND title<>'Refusing a web address'", &[])?.pop().unwrap_or_default(); (last, count) = (r["last"].as_i64(), r["n"].as_i64().unwrap_or(0)) }
            Ok(json!({"key":key,"on":on(&db, key),"last_ms":last,"count":count}))
        }).collect::<R<_>>()?;
        let mut projects = store::rows(&db, "SELECT 'checks' AS key,c.project_id,p.name,c.checked_ms AS last_ms FROM checks c JOIN projects p ON p.id=c.project_id WHERE c.online=1 AND p.archived=0", &[])?;
        projects.extend(store::rows(&db, "SELECT 'updates' AS key,d.project_id,p.name,json_extract(d.data,'$.looked_ms') AS last_ms FROM project_data d JOIN projects p ON p.id=d.project_id WHERE d.kind='updates' AND json_extract(d.data,'$.online')=1 AND p.archived=0", &[])?);
        let services = store::rows(&db, "SELECT t.id,t.name,t.provider,p.name AS project,(SELECT max(coalesce(ended_ms,created_ms)) FROM service_actions a WHERE a.subject=t.id) AS last_ms FROM service_targets t JOIN projects p ON p.id=t.project_id ORDER BY t.created_ms", &[])?;
        let grants = store::rows(&db, "SELECT g.id,g.kind,g.uses,g.used,g.until_ms,p.name AS project FROM service_grants g LEFT JOIN projects p ON p.id=g.project_id WHERE g.revoked=0 AND g.used<g.uses AND g.until_ms>?1 ORDER BY g.created_ms", &[&store::now_ms()])?;
        Ok(json!({"personal":personal,"projects":projects,"services":services,"grants":grants}))
    }
    /// Taking a permission back always works, also during an emergency stop.
    pub(super) fn set_permission(&self, key: &str, project: Option<&str>, allow: bool) -> R<Value> {
        if allow { (self.inner.fence)()? }
        let db = self.inner.db()?;
        match (key, project) {
            // Allowing this for a project happens where the project says what is sent.
            ("checks", Some(p)) if !allow => { store::one(&db, "UPDATE checks SET online=0 WHERE project_id=?1 AND online=1", &[&p])? }
            ("updates", Some(p)) if !allow => { store::one(&db, "UPDATE project_data SET data=json_set(data,'$.online',json('false')) WHERE project_id=?1 AND kind='updates'", &[&p])? }
            (_, None) => { let s = setting(key)?; if allow { super::policy::need(&db, key)? } if on(&db, key) == allow { return Ok(Value::Null) } put(&db, s, if allow { "1" } else { "0" })? }
            _ => return Err("NOT_FOUND"),
        }
        ledger::add(&self.inner, &db, "permission", if allow { "Switched a permission on" } else { "Switched a permission off" }, &project.map_or(key.to_owned(), |p| format!("{key}\nproject {p}")))?;
        drop(db);
        Ok(Value::Null)
    }
}
