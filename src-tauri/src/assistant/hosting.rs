//! Hosting providers behind one small interface. An adapter only translates:
//! it turns an operation on one connected resource into that provider's own
//! requests and reads the answer. What a provider cannot do is reported, not
//! imitated. Requests go to the simulated providers in `practice.rs`; their
//! forms follow the public interfaces but were never tried on a real account.
use super::{keys::Keys, practice, redact::redact, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Map, Value};

#[derive(Clone, Debug)]
pub(super) struct Target { pub id: String, pub project: String, pub provider: String, pub resource: String, pub name: String, pub environment: String, pub branch: String, pub automatic: bool }

#[derive(Clone, Debug)]
pub(super) enum Operation {
    Status, Releases, Logs { release: String },
    Deploy { revision: String }, Restore { release: String }, Settings { values: Map<String, Value> }, Restart, Snapshot { name: String },
}
impl Operation {
    fn name(&self) -> &'static str {
        match self { Self::Status => "status", Self::Releases => "releases", Self::Logs { .. } => "logs", Self::Deploy { .. } => "deploy", Self::Restore { .. } => "restore", Self::Settings { .. } => "settings", Self::Restart => "restart", Self::Snapshot { .. } => "snapshot" }
    }
    pub(super) fn writes(&self) -> bool { !matches!(self, Self::Status | Self::Releases | Self::Logs { .. }) }
}
/// One request in the provider's own form.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Call { pub method: &'static str, pub path: String, pub body: Value }
fn get(path: String) -> Call { Call { method: "GET", path, body: Value::Null } }
fn post(path: String, body: Value) -> Call { Call { method: "POST", path, body } }

/// The right to talk to one resource, either reading only or also changing it.
/// It has no printed form, so it cannot end up in a message by accident.
#[derive(Clone)]
pub(super) struct Key { pub resource: String, pub write: bool, pub token: String }

pub(super) trait Adapter: Sync {
    fn id(&self) -> &'static str;
    /// Everything this provider can do here; the rest is reported as unsupported.
    fn can(&self) -> &'static [&'static str];
    /// An example of the address of one resource.
    fn example(&self) -> &'static str;
    fn resource(&self, r: &str) -> bool;
    fn calls(&self, t: &Target, op: &Operation) -> Vec<Call>;
    /// The common form: a list of releases, log lines, or `{state,revision,facts}`.
    fn read(&self, op: &Operation, answer: &Value) -> Option<Value>;
}

fn word(s: &str) -> bool { !s.is_empty() && s.len() <= 80 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !s.starts_with('.') }
fn pair(s: &str) -> (&str, &str) { s.split_once('/').unwrap_or((s, "")) }
fn state(state: &str, revision: &Value, facts: Value) -> Value { json!({"state":state,"revision":revision,"facts":facts}) }
fn release(id: &Value, revision: &Value, status: &str, at: &Value) -> Value { json!({"id":id,"revision":revision,"status":status,"created_ms":at}) }
fn lines<'a>(all: &'a Value, text: impl Fn(&'a Value) -> &'a Value) -> Option<Value> { Some(all.as_array()?.iter().filter_map(|l| text(l).as_str()).map(redact).collect()) }

struct Render;
impl Render {
    fn status(s: &Value) -> &'static str { match s.as_str() { Some("live") => "live", Some("deactivated") => "replaced", Some(s) if s.ends_with("_failed") || s == "canceled" => "failed", _ => "building" } }
}
impl Adapter for Render {
    fn id(&self) -> &'static str { "render" }
    fn can(&self) -> &'static [&'static str] { &["status", "releases", "logs", "deploy", "restore", "settings", "restart"] }
    fn example(&self) -> &'static str { "tea-team/srv-shop" }
    fn resource(&self, r: &str) -> bool { let (o, s) = pair(r); word(o) && word(s) && s.starts_with("srv-") }
    fn calls(&self, t: &Target, op: &Operation) -> Vec<Call> {
        let (owner, s) = pair(&t.resource);
        match op {
            Operation::Status => vec![get(format!("/v1/services/{s}"))],
            Operation::Releases => vec![get(format!("/v1/services/{s}/deploys?limit=20"))],
            Operation::Logs { release } => vec![get(format!("/v1/logs?ownerId={owner}&resource={s}&instance={release}&limit=100"))],
            Operation::Deploy { revision } => vec![post(format!("/v1/services/{s}/deploys"), json!({"commitId":revision}))],
            Operation::Restore { release } => vec![post(format!("/v1/services/{s}/rollback"), json!({"deployId":release}))],
            Operation::Settings { values } => values.iter().map(|(k, v)| Call { method: "PUT", path: format!("/v1/services/{s}/env-vars/{k}"), body: json!({"value":v}) }).collect(),
            Operation::Restart => vec![post(format!("/v1/services/{s}/restart"), Value::Null)],
            Operation::Snapshot { .. } => vec![],
        }
    }
    fn read(&self, op: &Operation, a: &Value) -> Option<Value> {
        let one = |d: &Value| release(&d["id"], &d["commit"]["id"], Self::status(&d["status"]), &d["createdAt"]);
        Some(match op {
            Operation::Status => state(if a["suspended"] == "not_suspended" { "running" } else { "stopped" }, &Value::Null, json!({"branch":a["branch"],"auto_deploy":a["autoDeploy"],"environment":a["environment"]})),
            Operation::Releases => a.as_array()?.iter().map(|d| one(&d["deploy"])).collect(),
            Operation::Logs { .. } => lines(&a["logs"], |l| &l["message"])?,
            Operation::Deploy { .. } | Operation::Restore { .. } => one(a),
            _ => Value::Null,
        })
    }
}
struct Vercel;
impl Adapter for Vercel {
    fn id(&self) -> &'static str { "vercel" }
    fn can(&self) -> &'static [&'static str] { &["status", "releases", "logs", "deploy", "restore", "settings"] }
    fn example(&self) -> &'static str { "prj_shop" }
    fn resource(&self, r: &str) -> bool { word(r) && r.starts_with("prj_") }
    fn calls(&self, t: &Target, op: &Operation) -> Vec<Call> {
        let p = &t.resource;
        let place = if t.environment == "production" { "production" } else { "preview" };
        match op {
            Operation::Status => vec![get(format!("/v9/projects/{p}"))],
            Operation::Releases => vec![get(format!("/v6/deployments?projectId={p}&limit=20"))],
            Operation::Logs { release } => vec![get(format!("/v3/deployments/{release}/events?projectId={p}&limit=100"))],
            Operation::Deploy { revision } => vec![post("/v13/deployments".into(), json!({"project":p,"name":t.name,"target":place,"gitSource":{"type":"github","ref":t.branch,"sha":revision}}))],
            Operation::Restore { release } => vec![post(format!("/v1/projects/{p}/rollback/{release}"), Value::Null)],
            Operation::Settings { values } => values.iter().map(|(k, v)| post(format!("/v10/projects/{p}/env?upsert=true"), json!({"key":k,"value":v,"type":"encrypted","target":[place]}))).collect(),
            _ => vec![],
        }
    }
    fn read(&self, op: &Operation, a: &Value) -> Option<Value> {
        let one = |d: &Value| release(if d["uid"].is_null() { &d["id"] } else { &d["uid"] }, &d["meta"]["githubCommitSha"], match d["readyState"].as_str().or(d["state"].as_str()) { Some("READY") if d["replaced"] == true => "replaced", Some("READY") => "live", Some("ERROR" | "CANCELED") => "failed", _ => "building" }, &d["created"]);
        Some(match op {
            Operation::Status => state(if a["paused"] == true { "stopped" } else { "running" }, &Value::Null, json!({"branch":a["link"]["productionBranch"],"auto_deploy":if a["link"].is_null() { "no" } else { "yes" },"environment":a["environment"]})),
            Operation::Releases => a["deployments"].as_array()?.iter().map(one).collect(),
            Operation::Logs { .. } => lines(a, |l| &l["payload"]["text"])?,
            Operation::Deploy { .. } | Operation::Restore { .. } => one(a),
            _ => Value::Null,
        })
    }
}
struct Neon;
impl Adapter for Neon {
    fn id(&self) -> &'static str { "neon" }
    fn can(&self) -> &'static [&'static str] { &["status", "releases", "snapshot"] }
    fn example(&self) -> &'static str { "shop-db/br-main" }
    fn resource(&self, r: &str) -> bool { let (p, b) = pair(r); word(p) && word(b) && b.starts_with("br-") }
    fn calls(&self, t: &Target, op: &Operation) -> Vec<Call> {
        let (p, b) = pair(&t.resource);
        match op {
            Operation::Status => vec![get(format!("/api/v2/projects/{p}/branches/{b}"))],
            Operation::Releases => vec![get(format!("/api/v2/projects/{p}/operations?branch_id={b}&limit=20"))],
            Operation::Snapshot { name } => vec![post(format!("/api/v2/projects/{p}/branches"), json!({"branch":{"parent_id":b,"name":name}}))],
            _ => vec![],
        }
    }
    fn read(&self, op: &Operation, a: &Value) -> Option<Value> {
        Some(match op {
            Operation::Status => state(if a["branch"]["current_state"] == "ready" { "running" } else { "stopped" }, &Value::Null, json!({"size":a["branch"]["logical_size"],"environment":a["branch"]["environment"]})),
            Operation::Releases => a["operations"].as_array()?.iter().map(|o| release(&o["id"], &o["action"], match o["status"].as_str() { Some("finished") => "live", Some("failed") => "failed", _ => "building" }, &o["created_at"])).collect(),
            _ => Value::Null,
        })
    }
}
/// A database reached directly. Only these fixed questions are ever asked.
struct Postgres;
const ABOUT: &str = "SELECT version(), pg_database_size(current_database()), pg_is_in_recovery()";
impl Adapter for Postgres {
    fn id(&self) -> &'static str { "postgres" }
    fn can(&self) -> &'static [&'static str] { &["status"] }
    fn example(&self) -> &'static str { "db.example.com:5432/shop" }
    fn resource(&self, r: &str) -> bool { let (h, d) = pair(r); let (h, p) = h.split_once(':').unwrap_or((h, "5432")); word(h) && word(d) && p.parse::<u16>().is_ok_and(|p| p > 0) }
    fn calls(&self, t: &Target, op: &Operation) -> Vec<Call> {
        match op { Operation::Status => vec![Call { method: "SQL", path: t.resource.clone(), body: json!({"text":ABOUT,"read_only":true}) }], _ => vec![] }
    }
    fn read(&self, _: &Operation, a: &Value) -> Option<Value> {
        let row = a["rows"][0].as_array()?;
        Some(state("running", &Value::Null, json!({"version":row.first()?,"size":row.get(1)?,"environment":a["environment"]})))
    }
}
struct Docker;
impl Adapter for Docker {
    fn id(&self) -> &'static str { "docker" }
    fn can(&self) -> &'static [&'static str] { &["status", "logs", "restart"] }
    fn example(&self) -> &'static str { "shop-web" }
    fn resource(&self, r: &str) -> bool { word(r) }
    fn calls(&self, t: &Target, op: &Operation) -> Vec<Call> {
        let c = &t.resource;
        match op {
            Operation::Status => vec![get(format!("/containers/{c}/json"))],
            Operation::Logs { .. } => vec![get(format!("/containers/{c}/logs?stdout=1&stderr=1&tail=100"))],
            Operation::Restart => vec![post(format!("/containers/{c}/restart"), Value::Null)],
            _ => vec![],
        }
    }
    fn read(&self, op: &Operation, a: &Value) -> Option<Value> {
        Some(match op {
            Operation::Status => state(if a["State"]["Running"].as_bool()? { "running" } else { "stopped" }, &a["Config"]["Image"], json!({"restarts":a["RestartCount"],"environment":a["Config"]["Labels"]["environment"]})),
            Operation::Logs { .. } => a.as_str()?.lines().map(redact).collect(),
            _ => Value::Null,
        })
    }
}
/// A further provider is one more entry.
static ADAPTERS: &[&dyn Adapter] = &[&Render, &Vercel, &Neon, &Postgres, &Docker];
pub(super) fn adapter(provider: &str) -> R<&'static dyn Adapter> { ADAPTERS.iter().copied().find(|a| a.id() == provider).ok_or("HOSTING_UNSUPPORTED") }

/// Sends requests to a provider. Only the simulated providers implement it.
pub(super) trait Transport { fn send(&self, provider: &str, call: &Call, key: &Key) -> R<(u16, Value)>; }

/// Carries out one operation on exactly one resource.
pub(super) fn run(adapter: &dyn Adapter, transport: &dyn Transport, t: &Target, key: &Key, op: &Operation) -> R<Value> {
    if !adapter.can().contains(&op.name()) { return Err("HOSTING_UNSUPPORTED") }
    if key.resource != t.resource || op.writes() && !key.write { return Err("HOSTING_KEY_REFUSED") }
    let named = match op { Operation::Logs { release } | Operation::Restore { release } => release.is_empty() && !op.writes() || word(release), Operation::Deploy { revision } => word(revision), Operation::Snapshot { name } => word(name), Operation::Settings { values } => !values.is_empty() && values.keys().all(|k| setting_name(k)), _ => true };
    if !adapter.resource(&t.resource) || !named { return Err("HOSTING_TARGET_REJECTED") }
    let mut last = Value::Null;
    for call in adapter.calls(t, op) {
        let (code, answer) = transport.send(adapter.id(), &call, key)?;
        match code { 200..=299 => last = answer, 401 | 403 => return Err("HOSTING_KEY_REFUSED"), 404 => return Err("HOSTING_NOT_FOUND"), _ => return Err("HOSTING_ANSWER_UNREADABLE") }
    }
    adapter.read(op, &last).ok_or("HOSTING_ANSWER_UNREADABLE")
}
pub(super) fn setting_name(k: &str) -> bool { !k.is_empty() && k.len() <= 60 && k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') && !k.starts_with(|c: char| c.is_ascii_digit()) }

fn from_row(v: &Value) -> Target {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    Target { id: s("id"), project: s("project_id"), provider: s("provider"), resource: s("resource"), name: s("name"), environment: s("environment"), branch: s("branch"), automatic: v["automatic"] == 1 }
}
pub(super) fn target(db: &Connection, id: &str) -> R<Target> { Ok(from_row(&store::row(db, "SELECT * FROM service_targets WHERE id=?1", &[&id])?)) }
pub(super) fn targets(db: &Connection, project: &str) -> R<Vec<Target>> { Ok(store::rows(db, "SELECT * FROM service_targets WHERE project_id=?1 ORDER BY environment='production',environment='staging',name", &[&project])?.iter().map(from_row).collect()) }
pub(super) fn list(db: &Connection, project: &str) -> R<Value> {
    let providers: Vec<Value> = ADAPTERS.iter().map(|a| json!({"id":a.id(),"can":a.can(),"example":a.example()})).collect();
    Ok(json!({"providers":providers,"targets":store::rows(db, "SELECT * FROM service_targets WHERE project_id=?1 ORDER BY environment='production',environment='staging',name", &[&project])?}))
}
/// Connects one resource. Its environment is fixed from then on, and the same
/// resource cannot be connected twice under different names.
pub(super) fn connect(db: &Connection, keys: &Keys, project: &str, provider: &str, resource: &str, name: &str, environment: &str, branch: &str) -> R<Value> {
    let (resource, name, branch) = (resource.trim(), name.trim(), branch.trim());
    if !adapter(provider)?.resource(resource) || name.is_empty() || name.len() > 100 || !["development", "staging", "production"].contains(&environment) || !(branch.is_empty() || branch.len() <= 200 && !branch.contains(char::is_whitespace)) { return Err("HOSTING_TARGET_REJECTED") }
    store::row(db, "SELECT id FROM projects WHERE id=?1 AND archived=0", &[&project])?;
    if !store::rows(db, "SELECT id FROM service_targets WHERE provider=?1 AND resource=?2", &[&provider, &resource])?.is_empty() { return Err("HOSTING_RESOURCE_TAKEN") }
    if practice::environment(db, provider, resource)?.is_some_and(|e| e != environment) { return Err("HOSTING_ENVIRONMENT_DIFFERS") }
    practice::create(db, provider, resource, environment, branch)?;
    let id = store::id();
    store::exec(db, "INSERT INTO service_targets(id,project_id,provider,resource,name,environment,branch,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", &[&id, &project, &provider, &resource, &name, &environment, &branch, &store::now_ms()])?;
    keys.renew(db, &target(db, &id)?)?;
    Ok(json!({"id":id}))
}
impl Assistant {
    /// What a chat may learn about where a project runs. It has only this
    /// reading path; there is no tool that changes a hosting resource.
    pub(super) fn hosting_report(&self, project: &str, place: &str, logs: bool) -> R<String> {
        let all = targets(&*self.inner.db()?, project)?;
        let chosen: Vec<Target> = all.into_iter().filter(|t| place.trim().is_empty() || t.name.eq_ignore_ascii_case(place.trim())).collect();
        if chosen.is_empty() { return Err("NOT_FOUND") }
        let mut out = String::new();
        for t in chosen {
            let can = adapter(&t.provider)?.can();
            let status = self.inspect(&t.id, "status", "");
            out.push_str(&format!("{} ({}, {}): {}\n", t.name, t.environment, t.provider, match &status { Ok(s) => s["state"].as_str().unwrap_or("unknown").to_owned(), Err(code) => format!("not readable, {code}") }));
            if can.contains(&"deploy") { out.push_str(&format!("  answers correctly: {}\n", super::releases::healthy(&*self.inner.db()?, &t)?)) }
            if can.contains(&"releases") { if let Ok(list) = self.inspect(&t.id, "releases", "") { for r in list.as_array().into_iter().flatten().take(3) { out.push_str(&format!("  {} {} {}\n", r["id"].as_str().unwrap_or(""), r["revision"].as_str().unwrap_or(""), r["status"].as_str().unwrap_or(""))) } } }
            if logs && can.contains(&"logs") {
                // The newest release is the interesting one, also when it failed.
                let newest = self.inspect(&t.id, "releases", "").ok().and_then(|l| l[0]["id"].as_str().map(str::to_owned)).unwrap_or_default();
                if let Ok(lines) = self.inspect(&t.id, "logs", &newest) { for l in lines.as_array().into_iter().flatten().filter_map(Value::as_str) { out.push_str(&format!("  | {}\n", super::files::clip(l, 300))) } }
            }
        }
        Ok(super::files::clip(&redact(&out), 12_000))
    }
    /// Reads from a connected resource with a key that cannot change anything.
    pub(super) fn inspect(&self, id: &str, what: &str, release: &str) -> R<Value> {
        let db = self.inner.db()?;
        let t = target(&db, id)?;
        let op = match what { "status" => Operation::Status, "releases" => Operation::Releases, "logs" => Operation::Logs { release: release.into() }, _ => return Err("HOSTING_UNSUPPORTED") };
        run(adapter(&t.provider)?, &practice::Providers(&db), &t, &self.keys().read(&t)?, &op)
    }
    pub(super) fn keys(&self) -> Keys { Keys::at(&self.inner.dir) }
    pub(super) fn disconnect(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        store::exec(&db, "UPDATE service_actions SET status='expired' WHERE subject=?1 AND status='pending'", &[&id])?;
        store::one(&db, "DELETE FROM service_targets WHERE id=?1", &[&id])?;
        self.keys().forget(id)?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::{self, Bench};
    fn add(b: &Bench, provider: &str, resource: &str, environment: &str) -> R<String> {
        b.ask(json!({"do":"connect","project_id":b.project,"provider":provider,"resource":resource,"name":"shop","environment":environment,"branch":"develop"})).map(|v| v["id"].as_str().unwrap().to_owned())
    }
    fn go(b: &Bench, id: &str, op: Operation) -> R<Value> {
        let db = b.a.inner.db().unwrap();
        let t = target(&db, id).unwrap();
        run(adapter(&t.provider).unwrap(), &practice::Providers(&db), &t, &b.a.keys().write(&t, &services::Permit::for_test(&t.id)).unwrap(), &op)
    }
    #[test]
    fn every_provider_does_what_it_can_and_reports_the_rest() {
        let b = Bench::new();
        for a in ADAPTERS {
            let id = add(&b, a.id(), a.example(), "staging").unwrap();
            let status = b.ask(json!({"do":"inspect","id":id,"what":"status","release":""})).unwrap();
            assert_eq!((status["state"].clone(), status["facts"]["environment"].clone()), (json!("running"), json!("staging")), "{}", a.id());
            let settings = json!({"PORT":"8080"}).as_object().unwrap().clone();
            let mut newest = String::new();
            for op in [Operation::Settings { values: settings }, Operation::Deploy { revision: "abc123".into() }, Operation::Releases, Operation::Restart, Operation::Snapshot { name: "test-copy".into() }] {
                let done = go(&b, &id, op.clone());
                if !a.can().contains(&op.name()) { assert_eq!(done, Err("HOSTING_UNSUPPORTED"), "{} {}", a.id(), op.name()); continue }
                let done = done.unwrap_or_else(|e| panic!("{} {}: {e}", a.id(), op.name()));
                if let Operation::Deploy { .. } = op { assert_eq!((done["status"].clone(), done["revision"].clone()), (json!("live"), json!("abc123"))); newest = done["id"].as_str().unwrap().into() }
                if let (Operation::Releases, true) = (&op, a.can().contains(&"deploy")) { assert_eq!(done[0]["id"], json!(newest)) }
            }
            for op in [Operation::Logs { release: newest.clone() }, Operation::Restore { release: newest.clone() }] {
                let done = go(&b, &id, op.clone());
                if a.can().contains(&op.name()) { assert!(done.is_ok(), "{} {} {done:?}", a.id(), op.name()) } else { assert_eq!(done, Err("HOSTING_UNSUPPORTED")) }
            }
        }
    }
    #[test]
    fn requests_have_the_providers_own_form_and_name_only_the_connected_resource() {
        let t = |provider: &str, resource: &str, environment: &str| Target { id: "t".into(), project: "p".into(), provider: provider.into(), resource: resource.into(), name: "shop".into(), environment: environment.into(), branch: "develop".into(), automatic: false };
        let deploy = Operation::Deploy { revision: "abc".into() };
        assert_eq!(Render.calls(&t("render", "tea-a/srv-b", "staging"), &deploy), [post("/v1/services/srv-b/deploys".into(), json!({"commitId":"abc"}))]);
        assert_eq!(Vercel.calls(&t("vercel", "prj_a", "staging"), &deploy)[0].body["target"], "preview");
        assert_eq!(Vercel.calls(&t("vercel", "prj_a", "production"), &deploy)[0].body["target"], "production");
        assert_eq!(Neon.calls(&t("neon", "db/br-a", "staging"), &Operation::Snapshot { name: "x".into() }), [post("/api/v2/projects/db/branches".into(), json!({"branch":{"parent_id":"br-a","name":"x"}}))]);
        assert_eq!(Postgres.calls(&t("postgres", "h:1/d", "staging"), &Operation::Status)[0].body["read_only"], true);
        for bad in ["srv-b", "tea-a/srv-b/deploys", "tea-a/srv-b?x=1", "../srv-b", "tea-a/", "tea-a/srv b"] { assert!(!Render.resource(bad), "{bad}") }
        for bad in ["h/d;DROP", "h:99999/d", "u:p@h/d", "h"] { assert!(!Postgres.resource(bad), "{bad}") }
    }
    #[test]
    fn a_resource_has_one_environment_and_a_key_fits_one_resource() {
        let b = Bench::new();
        let id = add(&b, "render", "tea-a/srv-live", "production").unwrap();
        assert_eq!(add(&b, "render", "tea-a/srv-live", "staging"), Err("HOSTING_RESOURCE_TAKEN"));
        // Disconnecting does not make production look like staging.
        b.ask(json!({"do":"disconnect","id":id})).unwrap();
        assert_eq!(add(&b, "render", "tea-a/srv-live", "staging"), Err("HOSTING_ENVIRONMENT_DIFFERS"));
        let (one, two) = (add(&b, "render", "tea-a/srv-one", "staging").unwrap(), add(&b, "render", "tea-a/srv-two", "staging").unwrap());
        let db = b.a.inner.db().unwrap();
        let (one, two) = (target(&db, &one).unwrap(), target(&db, &two).unwrap());
        let service = practice::Providers(&db);
        let key = b.a.keys().write(&one, &services::Permit::for_test(&one.id)).unwrap();
        assert_eq!(run(&Render, &service, &two, &key, &Operation::Status), Err("HOSTING_KEY_REFUSED"));
        assert_eq!(run(&Render, &service, &one, &Key { write: false, ..key.clone() }, &Operation::Restart), Err("HOSTING_KEY_REFUSED"));
        // The provider checks as well, so a mistake in DAKZO alone is not enough.
        assert_eq!(service.send("render", &get("/v1/services/srv-two".into()), &key).unwrap().0, 403);
        assert_eq!(service.send("render", &post("/v1/services/srv-one/restart".into(), Value::Null), &b.a.keys().read(&one).unwrap()).unwrap().0, 403);
        for bad in ["a b", "x/../y", "a?b"] { assert_eq!(run(&Render, &service, &one, &key, &Operation::Restore { release: bad.into() }), Err("HOSTING_TARGET_REJECTED")) }
    }
    #[test]
    fn another_provider_needs_only_one_adapter() {
        struct Extra;
        impl Adapter for Extra {
            fn id(&self) -> &'static str { "extra" }
            fn can(&self) -> &'static [&'static str] { &["status"] }
            fn example(&self) -> &'static str { "app" }
            fn resource(&self, r: &str) -> bool { word(r) }
            fn calls(&self, t: &Target, _: &Operation) -> Vec<Call> { vec![get(format!("/apps/{}", t.resource))] }
            fn read(&self, _: &Operation, a: &Value) -> Option<Value> { Some(state(a["is"].as_str()?, &Value::Null, json!({}))) }
        }
        struct Fake(u16);
        impl Transport for Fake { fn send(&self, _: &str, call: &Call, _: &Key) -> R<(u16, Value)> { assert_eq!(call.path, "/apps/app"); Ok((self.0, json!({"is":"running"}))) } }
        let t = Target { id: "t".into(), project: "p".into(), provider: "extra".into(), resource: "app".into(), name: "n".into(), environment: "staging".into(), branch: String::new(), automatic: false };
        let key = Key { resource: "app".into(), write: true, token: String::new() };
        assert_eq!(run(&Extra, &Fake(200), &t, &key, &Operation::Status).unwrap()["state"], "running");
        assert_eq!(run(&Extra, &Fake(200), &t, &key, &Operation::Restart), Err("HOSTING_UNSUPPORTED"));
        assert_eq!(run(&Extra, &Fake(404), &t, &key, &Operation::Status), Err("HOSTING_NOT_FOUND"));
        assert_eq!(run(&Extra, &Fake(500), &t, &key, &Operation::Status), Err("HOSTING_ANSWER_UNREADABLE"));
    }
}
