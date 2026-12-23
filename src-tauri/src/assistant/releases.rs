//! Releases: finding out why one failed, trying the fix in staging and asking
//! before production. Production only accepts what already runs healthy in
//! staging. Values of settings are never written to DAKZO's database.
use super::{files, hosting::{self, adapter, run, setting_name, Key, Operation, Target}, practice, redact::redact, services, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use std::{collections::BTreeMap, sync::Mutex};

/// Settings that are not secret and may be shown and recorded.
pub(super) const PLAIN: &[&str] = &["PORT", "NODE_ENV", "NODE_OPTIONS", "LOG_LEVEL"];
const HIDDEN: &str = "(hidden)";
/// Values typed for a change that still waits. They live only in memory.
pub(super) type Held = Mutex<BTreeMap<String, Map<String, Value>>>;

fn text(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or("").to_owned() }
fn between<'a>(line: &'a str, from: &str, to: &str) -> Option<&'a str> { let rest = &line[line.find(from)? + from.len()..]; Some(&rest[..rest.find(to).unwrap_or(rest.len())]).map(str::trim).filter(|s| !s.is_empty()) }

/// Reads the first line that explains the failure; later ones usually follow
/// from it. An unknown failure is called unknown.
pub(super) fn cause(log: &[String]) -> Value {
    for (n, line) in log.iter().enumerate() {
        let low = line.to_ascii_lowercase();
        let found = if low.contains("missing required environment variable") {
            let name = between(line, ": ", " ").map(|s| s.rsplit(' ').next().unwrap_or(s).to_owned()).filter(|s| setting_name(s)).or_else(|| line.split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')).find(|w| w.len() > 2 && w.contains('_') && setting_name(w)).map(str::to_owned));
            name.map(|n| json!({"kind":"missing_setting","name":n,"needs":[n],"settings":{}}))
        } else if low.contains("no open ports detected") || low.contains("port scan timeout") {
            log.iter().find_map(|l| between(l, "expected port ", " ")).and_then(|p| p.trim_end_matches('.').parse::<u16>().ok()).map(|p| json!({"kind":"wrong_port","name":p.to_string(),"needs":[],"settings":{"PORT":p.to_string()}}))
                .or_else(|| Some(json!({"kind":"wrong_port","name":"PORT","needs":["PORT"],"settings":{}})))
        } else if low.contains("heap out of memory") {
            Some(json!({"kind":"out_of_memory","name":"NODE_OPTIONS","needs":[],"settings":{"NODE_OPTIONS":"--max-old-space-size=1024"}}))
        } else if let Some(m) = between(line, "Cannot find module '", "'").or_else(|| between(line, "No module named '", "'")) {
            Some(json!({"kind":"missing_module","name":redact(m),"code":true}))
        } else if low.contains("migration") && (low.contains("failed") || low.contains("error")) {
            Some(json!({"kind":"failed_migration","name":"","code":true}))
        } else { None };
        if let Some(mut v) = found {
            v["evidence"] = log.iter().skip(n.saturating_sub(1)).take(4).map(|l| redact(l)).collect();
            return v;
        }
    }
    json!({"kind":"unknown","name":"","evidence":log.iter().rev().take(4).rev().map(|l| redact(l)).collect::<Vec<_>>()})
}

/// Exact commit in the project; without Git the provider's own name for it.
fn revision(a: &Assistant, project: &str, wanted: &str) -> R<String> {
    let root = a.project_root(project)?;
    let wanted = wanted.trim();
    if root.join(".git").exists() {
        let name = if wanted.is_empty() { "HEAD" } else { wanted };
        if name.starts_with('-') || name.len() > 200 { return Err("RELEASE_REVISION_UNKNOWN") }
        let out = files::git(&root, &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{name}^{{commit}}")], false, &|| false)?;
        return if out.ok && out.text.trim().len() >= 40 { Ok(out.text.trim().to_owned()) } else { Err("RELEASE_REVISION_UNKNOWN") };
    }
    if wanted.is_empty() || wanted.len() > 80 || !wanted.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) { return Err("RELEASE_REVISION_UNKNOWN") }
    Ok(wanted.to_owned())
}
/// What may be shown and stored about settings.
fn public(settings: &Map<String, Value>) -> Map<String, Value> { settings.iter().map(|(k, v)| (k.clone(), if PLAIN.contains(&k.as_str()) { v.clone() } else { HIDDEN.into() })).collect() }

/// A release that ran healthy in staging with this revision and these settings.
fn proven(db: &Connection, project: &str, revision: &str, settings: &Map<String, Value>) -> R<Option<String>> {
    let all = store::rows(db, "SELECT r.id,r.settings FROM releases r JOIN service_targets t ON t.id=r.target_id WHERE t.project_id=?1 AND t.environment='staging' AND r.revision=?2 AND r.health='healthy' AND r.status IN('live','replaced') ORDER BY r.created_ms DESC", &[&project, &revision])?;
    Ok(all.iter().find(|r| { let had: Map<String, Value> = serde_json::from_str(r["settings"].as_str().unwrap_or("")).unwrap_or_default(); settings.iter().all(|(k, v)| had.get(k) == Some(v)) }).map(|r| text(r, "id")))
}

impl Assistant {
    /// Writes down one exact deployment and leaves the decision to the owner.
    pub(super) fn plan_release(&self, id: &str, wanted: &str, settings: Map<String, Value>) -> R<Value> {
        let t = hosting::target(&*self.inner.db()?, id)?;
        let can = adapter(&t.provider)?.can();
        if !can.contains(&"deploy") { return Err("HOSTING_UNSUPPORTED") }
        if settings.len() > 20 || settings.iter().any(|(k, v)| !setting_name(k) || v.as_str().is_none_or(|v| v.is_empty() || v.len() > 4000)) { return Err("RELEASE_SETTINGS_REJECTED") }
        let revision = revision(self, &t.project, wanted)?;
        let shown = public(&settings);
        let db = self.inner.db()?;
        let proof = if t.environment == "production" { Some(proven(&db, &t.project, &revision, &shown)?.ok_or("RELEASE_NEEDS_STAGING")?) } else { None };
        let detail = json!({"target_id":t.id,"name":t.name,"provider":t.provider,"resource":t.resource,"environment":t.environment,"revision":revision,"settings":shown,"proof":proof});
        let action = services::propose(&db, Some(&t.project), "deploy", &t.id, &format!("Deploy {} to {}", files::clip(&revision, 12), t.name), &detail)?;
        let mut held = self.inner.held.lock().unwrap_or_else(|e| e.into_inner());
        // Values of changes that can no longer be approved are forgotten.
        let open: Vec<String> = store::rows(&db, "SELECT id FROM service_actions WHERE status='pending'", &[])?.iter().map(|r| text(r, "id")).collect();
        held.retain(|k, _| open.contains(k));
        held.insert(action.clone(), settings);
        Ok(json!({"action_id":action}))
    }
    /// Carries out an allowed deployment, then checks that the app answers.
    pub(super) fn release(&self, action: &str, detail: &Value) -> R<Value> {
        let settings = self.inner.held.lock().unwrap_or_else(|e| e.into_inner()).remove(action).unwrap_or_default();
        let wanted = detail["settings"].as_object().cloned().unwrap_or_default();
        if public(&settings) != wanted { return Err("RELEASE_VALUES_GONE") }
        let db = self.inner.db()?;
        let t = hosting::target(&db, &text(detail, "target_id"))?;
        let revision = text(detail, "revision");
        // The place must still be what the owner saw, also in the provider's own view.
        if t.resource != text(detail, "resource") || t.environment != text(detail, "environment") || practice::environment(&db, &t.provider, &t.resource)?.as_deref() != Some(t.environment.as_str()) { return Err("HOSTING_ENVIRONMENT_DIFFERS") }
        if t.environment == "production" && proven(&db, &t.project, &revision, &wanted)?.is_none() { return Err("RELEASE_NEEDS_STAGING") }
        let (provider, service, key) = (adapter(&t.provider)?, practice::Providers(&db), Key { resource: t.resource.clone(), write: true });
        if !settings.is_empty() { run(provider, &service, &t, &key, &Operation::Settings { values: settings })?; }
        let made = run(provider, &service, &t, &key, &Operation::Deploy { revision: revision.clone() })?;
        record(&db, &t, Some(action), &made, &wanted)
    }
    pub(super) fn diagnose(&self, id: &str, release: &str) -> R<Value> {
        let log: Vec<String> = serde_json::from_value(self.inspect(id, "logs", release)?).map_err(|_| "HOSTING_ANSWER_UNREADABLE")?;
        Ok(cause(&log))
    }
}
/// Notes a new release, the settings in force and whether it answers.
pub(super) fn record(db: &Connection, t: &Target, action: Option<&str>, made: &Value, changed: &Map<String, Value>) -> R<Value> {
    let mut settings: Map<String, Value> = store::rows(db, "SELECT settings FROM releases WHERE target_id=?1 AND status='live' ORDER BY created_ms DESC,rowid DESC LIMIT 1", &[&t.id])?.first().and_then(|r| serde_json::from_str(r["settings"].as_str()?).ok()).unwrap_or_default();
    settings.extend(changed.clone());
    let external = text(made, "id");
    let status = match made["status"].as_str() { Some("live") => "live", Some("failed") => "failed", _ => "building" };
    let health = match status { "live" => if healthy(db, t)? { "healthy" } else { "unhealthy" }, _ => "unknown" };
    let why = if status == "failed" {
        let log = run(adapter(&t.provider)?, &practice::Providers(db), t, &Key { resource: t.resource.clone(), write: false }, &Operation::Logs { release: external.clone() })?;
        cause(&serde_json::from_value::<Vec<String>>(log).unwrap_or_default())
    } else { json!({}) };
    if status == "live" { store::exec(db, "UPDATE releases SET status='replaced' WHERE target_id=?1 AND status='live'", &[&t.id])?; }
    let id = store::id();
    store::exec(db, "INSERT INTO releases(id,target_id,action_id,external_id,revision,settings,status,health,cause,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", &[&id, &t.id, &action, &external, &text(made, "revision"), &Value::Object(settings).to_string(), &status, &health, &why.to_string(), &store::now_ms()])?;
    if status == "failed" || health == "unhealthy" { store::notify(db, "error", if status == "failed" { "Deployment failed" } else { "A release does not answer correctly" }, &t.name, None)? }
    Ok(json!({"id":id,"status":status,"health":health,"cause":why}))
}
/// Three visits in a row must succeed.
pub(super) fn healthy(db: &Connection, t: &Target) -> R<bool> {
    for _ in 0..3 { if !(200..400).contains(&practice::visit(db, &t.provider, &t.resource)?) { return Ok(false) } }
    Ok(true)
}
pub(super) fn history(db: &Connection, target: &str) -> R<Value> {
    Ok(store::rows(db, "SELECT * FROM releases WHERE target_id=?1 ORDER BY created_ms DESC,rowid DESC LIMIT 20", &[&target])?.into_iter().map(|mut r| {
        for k in ["settings", "cause"] { r[k] = r[k].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null) }
        r
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::services::Bench;
    fn log(lines: &[&str]) -> Vec<String> { lines.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn the_first_explaining_line_names_the_cause_and_unknown_stays_unknown() {
        let c = cause(&log(&["==> Building abc", "Error: Missing required environment variable: DATABASE_URL", "Error: Cannot find module 'x'"]));
        assert_eq!((c["kind"].clone(), c["needs"].clone(), c["settings"].clone()), (json!("missing_setting"), json!(["DATABASE_URL"]), json!({})));
        let c = cause(&log(&["==> No open ports detected, expected port 8080."]));
        assert_eq!((c["kind"].clone(), c["settings"].clone()), (json!("wrong_port"), json!({"PORT":"8080"})));
        assert_eq!(cause(&log(&["FATAL ERROR: JavaScript heap out of memory"]))["kind"], "out_of_memory");
        assert_eq!(cause(&log(&["Error: Cannot find module 'left-pad'"]))["name"], "left-pad");
        assert_eq!(cause(&log(&["Migration 0007_orders failed: relation \"orders\" already exists"]))["code"], true);
        let c = cause(&log(&["Something odd, password=\"hunter2hunter2\"", "exit 1"]));
        assert_eq!(c["kind"], "unknown");
        assert!(!c.to_string().contains("hunter2"));
        assert_eq!(cause(&[])["kind"], "unknown");
    }
    #[test]
    fn a_failed_release_is_explained_fixed_in_staging_and_gated_before_production() {
        let b = Bench::new();
        let (staging, live_id) = (b.target("tea-a/srv-s", "staging"), b.target("tea-a/srv-p", "production"));
        for id in [&staging, &live_id] { b.ask(json!({"do":"practice_fault","id":id,"fault":"missing_setting"})).unwrap(); }
        // Production refuses what staging has not shown to work.
        assert_eq!(b.propose(&live_id, "v2", json!({})), Err("RELEASE_NEEDS_STAGING"));
        let failed = b.deploy(&staging, "v2", json!({})).unwrap();
        assert_eq!((failed["status"].clone(), failed["cause"]["kind"].clone(), failed["cause"]["name"].clone()), (json!("failed"), json!("missing_setting"), json!("DATABASE_URL")));
        assert!(failed["cause"]["evidence"].to_string().contains("Missing required environment variable"));
        assert_eq!(b.propose(&live_id, "v2", json!({})), Err("RELEASE_NEEDS_STAGING"));
        let external = b.ask(json!({"do":"inspect","id":staging,"what":"releases","release":""})).unwrap()[0]["id"].clone();
        assert_eq!(b.ask(json!({"do":"diagnose","id":staging,"release":external})).unwrap()["name"], "DATABASE_URL");
        let fixed = b.deploy(&staging, "v2", json!({"DATABASE_URL":"postgres://u:topsecretvalue@h/d"})).unwrap();
        assert_eq!((fixed["status"].clone(), fixed["health"].clone()), (json!("live"), json!("healthy")));
        // A setting that was never tried in staging is refused as well.
        assert_eq!(b.propose(&live_id, "v2", json!({"DATABASE_URL":"x","PORT":"1"})), Err("RELEASE_NEEDS_STAGING"));
        let action = b.propose(&live_id, "v2", json!({"DATABASE_URL":"postgres://u:othersecret@h/live"})).unwrap();
        assert_eq!(b.live(&live_id), Value::Null, "nothing reaches production before approval");
        b.ask(json!({"do":"decide","id":action,"approve":false})).unwrap();
        assert_eq!((b.ask(json!({"do":"decide","id":action,"approve":true})), b.live(&live_id)), (Err("APPROVAL_NOT_PENDING"), Value::Null));
        assert_eq!(b.deploy(&live_id, "v2", json!({"DATABASE_URL":"postgres://u:othersecret@h/live"})).unwrap()["health"], "healthy");
        assert_eq!(b.live(&live_id)["revision"], "v2");
        // Neither value is anywhere in the database.
        let db = b.a.inner.db().unwrap();
        for table in ["service_actions", "releases", "simulated", "notifications"] { let all = json!(store::rows(&db, &format!("SELECT * FROM {table}"), &[]).unwrap()).to_string(); assert!(!all.contains("topsecretvalue") && !all.contains("othersecret"), "{table}") }
    }
    #[test]
    fn code_problems_need_a_new_revision_and_typed_values_do_not_survive_a_restart() {
        let b = Bench::new();
        let id = b.target("tea-a/srv-s", "staging");
        b.ask(json!({"do":"practice_fault","id":id,"fault":"missing_module"})).unwrap();
        let failed = b.deploy(&id, "v1", json!({})).unwrap();
        assert_eq!(failed["cause"]["code"], true);
        assert_eq!(b.deploy(&id, "v1", json!({})).unwrap()["status"], "failed");
        assert_eq!(b.deploy(&id, "v2", json!({})).unwrap()["status"], "live");
        for (fault, settings) in [("wrong_port", json!({"PORT":"8080"})), ("out_of_memory", json!({"NODE_OPTIONS":"--max-old-space-size=1024"}))] {
            b.ask(json!({"do":"practice_fault","id":id,"fault":fault})).unwrap();
            let failed = b.deploy(&id, "v3", json!({})).unwrap();
            assert_eq!((failed["cause"]["kind"].clone(), failed["cause"]["settings"].clone()), (json!(fault), settings.clone()));
            assert_eq!(b.deploy(&id, "v3", settings).unwrap()["health"], "healthy");
        }
        b.ask(json!({"do":"practice_fault","id":id,"fault":"unhealthy"})).unwrap();
        assert_eq!(b.deploy(&id, "v4", json!({})).unwrap()["health"], "unhealthy");
        let action = b.propose(&id, "v5", json!({"API_KEY":"value"})).unwrap();
        b.a.inner.held.lock().unwrap().remove(&action);
        assert_eq!(b.ask(json!({"do":"decide","id":action,"approve":true})), Err("RELEASE_VALUES_GONE"));
        assert_eq!(b.propose(&id, "v5", json!({"bad name":"x"})), Err("RELEASE_SETTINGS_REJECTED"));
        assert_eq!(b.propose(&id, "a b", json!({})), Err("RELEASE_REVISION_UNKNOWN"));
    }
}
