//! Simulated hosting providers. Each answers the same requests as the real
//! service, in the same form, from records kept in DAKZO's own database.
//! Like a real provider it checks the key itself: right resource, right to write.
use super::{files, hosting::{Call, Key, Transport}, services::{simulate, simulated}, store::{self, R}};
use rusqlite::Connection;
use serde_json::{json, Value};

fn service(provider: &str) -> String { format!("hosting:{provider}") }
fn load(db: &Connection, provider: &str, resource: &str) -> R<Option<Value>> { Ok(simulated(db, &service(provider))?.into_iter().find(|(id, _)| id == resource).map(|(_, v)| v)) }
fn save(db: &Connection, provider: &str, resource: &str, v: &Value) -> R<()> { simulate(db, &service(provider), resource, v) }

/// What the provider itself says a resource is used for.
pub(super) fn environment(db: &Connection, provider: &str, resource: &str) -> R<Option<String>> { Ok(load(db, provider, resource)?.and_then(|v| v["environment"].as_str().map(str::to_owned))) }
pub(super) fn create(db: &Connection, provider: &str, resource: &str, environment: &str, branch: &str) -> R<()> {
    if load(db, provider, resource)?.is_some() { return Ok(()) }
    save(db, provider, resource, &json!({"environment":environment,"branch":branch,"settings":{},"releases":[],"restarts":0,"fault":null}))
}

/// Issues a new pair of keys. Like a real provider it keeps only their digests.
pub(super) fn issue(db: &Connection, provider: &str, resource: &str, read: &str, write: &str) -> R<()> {
    let mut s = load(db, provider, resource)?.ok_or("HOSTING_NOT_FOUND")?;
    s["keys"] = json!({"read":files::sha(read.as_bytes()),"write":files::sha(write.as_bytes())});
    save(db, provider, resource, &s)
}
/// Problems the owner can switch on to see how DAKZO deals with them.
pub(super) fn fault(db: &Connection, provider: &str, resource: &str, kind: &str) -> R<Value> {
    if !["", "missing_setting", "wrong_port", "out_of_memory", "missing_module", "failed_migration", "unhealthy", "broken_now"].contains(&kind) { return Err("SERVICE_UNSUPPORTED") }
    let mut s = load(db, provider, resource)?.ok_or("HOSTING_NOT_FOUND")?;
    let live = s["releases"].as_array().into_iter().flatten().rev().find(|r| r["status"] == "live").map(|r| r["revision"].clone());
    s["fault"] = if kind.is_empty() { Value::Null } else if kind == "broken_now" { json!({"kind":"unhealthy","revision":live.ok_or("HOSTING_NOT_FOUND")?}) } else { json!({"kind":kind,"revision":null}) };
    save(db, provider, resource, &s)?;
    Ok(Value::Null)
}
/// The provider's own switch that deploys every push to its branch.
pub(super) fn auto_deploy(db: &Connection, provider: &str, resource: &str, on: bool) -> R<Value> {
    let mut s = load(db, provider, resource)?.ok_or("HOSTING_NOT_FOUND")?;
    s["auto_deploy"] = on.into();
    save(db, provider, resource, &s)?;
    Ok(Value::Null)
}
/// A visit to the app itself: the status code it answers with.
pub(super) fn visit(db: &Connection, provider: &str, resource: &str) -> R<u16> {
    let s = load(db, provider, resource)?.ok_or("HOSTING_NOT_FOUND")?;
    let live = s["releases"].as_array().into_iter().flatten().rev().find(|r| r["status"] == "live").cloned();
    Ok(match live { None => 503, Some(r) if r["revision"] == s["fault"]["revision"] && s["fault"]["kind"] == "unhealthy" => 500, Some(_) => 200 })
}
/// How a release turns out, and what its log says. Problems in the code stay
/// with the first revision that has them; the others end with the right setting.
fn build(state: &mut Value, revision: &str) -> (&'static str, Vec<String>) {
    let kind = state["fault"]["kind"].as_str().unwrap_or("").to_owned();
    let in_code = ["missing_module", "failed_migration", "unhealthy"].contains(&kind.as_str());
    if in_code && state["fault"]["revision"].is_null() { state["fault"]["revision"] = revision.into() }
    let has = |k: &str, v: &str| state["settings"][k].as_str().is_some_and(|x| v.is_empty() || x == v);
    let problem: &[&str] = match kind.as_str() {
        "missing_setting" if !has("DATABASE_URL", "") => &["Error: Missing required environment variable: DATABASE_URL", "    at start (/app/config.js:12:11)", "==> Exited with status 1"],
        "wrong_port" if !has("PORT", "8080") => &["Listening on 3000", "==> No open ports detected, expected port 8080", "==> Port scan timeout reached"],
        "out_of_memory" if !has("NODE_OPTIONS", "--max-old-space-size=1024") => &["FATAL ERROR: Reached heap limit Allocation failed - JavaScript heap out of memory", "==> Exited with status 134"],
        "missing_module" if state["fault"]["revision"] == revision => &["Error: Cannot find module 'left-pad'", "    at Module._resolveFilename (node:internal)", "==> Exited with status 1"],
        "failed_migration" if state["fault"]["revision"] == revision => &["Migration 0007_orders failed: relation \"orders\" already exists", "==> Exited with status 1"],
        _ => &[],
    };
    let mut log = vec![format!("==> Building {revision}")];
    if problem.is_empty() { log.extend(["==> Build successful".into(), "==> Your service is live".into()]); ("live", log) }
    else { log.extend(problem.iter().map(|l| l.to_string())); ("failed", log) }
}
fn deploy(state: &mut Value, revision: &str) -> Value {
    let (status, log) = build(state, revision);
    let all = state["releases"].as_array().cloned().unwrap_or_default();
    let made = json!({"id":format!("dep-{}", all.len() + 1),"revision":revision,"status":status,"at":store::now_ms(),"settings":state["settings"],"log":log});
    let mut all: Vec<Value> = all.into_iter().map(|mut r| { if status == "live" && r["status"] == "live" { r["status"] = "replaced".into() } r }).collect();
    all.push(made.clone());
    state["releases"] = all.into();
    made
}
fn restore(state: &mut Value, id: &str) -> Option<Value> {
    let old = state["releases"].as_array()?.iter().find(|r| r["id"] == id && r["status"] != "failed")?.clone();
    state["settings"] = old["settings"].clone();
    let revision = old["revision"].as_str()?.to_owned();
    Some(deploy(state, &revision))
}

/// A real provider keeps the value. Here only the fact that it is set is kept.
fn kept(name: &str, value: &Value) -> Value { if super::releases::PLAIN.contains(&name) { value.clone() } else { "set".into() } }

pub(super) struct Providers<'a>(pub &'a Connection);
impl Transport for Providers<'_> {
    fn send(&self, provider: &str, call: &Call, key: &Key) -> R<(u16, Value)> {
        let write = !matches!(call.method, "GET" | "SQL") || call.method == "SQL" && call.body["read_only"] != true;
        let (path, query) = call.path.split_once('?').unwrap_or((&call.path, ""));
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let ask = |name: &str| query.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).unwrap_or("");
        let body = |k: &str| call.body[k].as_str().unwrap_or("").to_owned();
        // The one resource this request is about, as the provider names it.
        let (owner, name) = key.resource.split_once('/').unwrap_or(("", &key.resource));
        let asked = match (provider, parts.as_slice()) {
            ("render", ["v1", "services", s, ..]) => *s == name,
            ("render", ["v1", "logs"]) => ask("ownerId") == owner && ask("resource") == name,
            ("vercel", ["v9" | "v1" | "v10", "projects", p, ..]) => *p == name,
            ("vercel", ["v13", "deployments"]) => body("project") == name,
            ("vercel", _) => ask("projectId") == name,
            ("neon", ["api", "v2", "projects", p, "branches", b]) => *p == owner && *b == name,
            ("neon", ["api", "v2", "projects", p, "branches"]) => *p == owner && call.body["branch"]["parent_id"] == name,
            ("neon", ["api", "v2", "projects", p, "operations"]) => *p == owner && ask("branch_id") == name,
            ("postgres", _) => call.path == key.resource,
            ("docker", ["containers", c, _]) => *c == name,
            _ => return Ok((404, Value::Null)),
        };
        if !asked { return Ok((403, Value::Null)) }
        let Some(mut s) = load(self.0, provider, &key.resource)? else { return Ok((404, Value::Null)) };
        let shown = files::sha(key.token.as_bytes());
        let may_write = s["keys"]["write"] == shown.as_str();
        if !may_write && s["keys"]["read"] != shown.as_str() { return Ok((401, Value::Null)) }
        if write && !may_write { return Ok((403, Value::Null)) }
        let before = s.clone();
        let releases = s["releases"].as_array().cloned().unwrap_or_default();
        let live = releases.iter().rev().find(|r| r["status"] == "live").cloned().unwrap_or(Value::Null);
        let log = |id: &str| releases.iter().find(|r| r["id"] == id).unwrap_or(&live)["log"].clone();
        let render = |r: &Value| json!({"id":r["id"],"commit":{"id":r["revision"]},"status":match r["status"].as_str() { Some("live") => "live", Some("replaced") => "deactivated", _ => "update_failed" },"createdAt":r["at"]});
        let vercel = |r: &Value| json!({"uid":r["id"],"readyState":if r["status"] == "failed" { "ERROR" } else { "READY" },"replaced":r["status"] == "replaced","created":r["at"],"meta":{"githubCommitSha":r["revision"]}});
        let texts = |id: &str| log(id).as_array().cloned().unwrap_or_default();
        let answer = match (provider, call.method, parts.as_slice()) {
            ("render", "GET", ["v1", "services", _]) => json!({"suspended":"not_suspended","branch":s["branch"],"autoDeploy":if s["auto_deploy"] == true { "yes" } else { "no" },"environment":s["environment"]}),
            ("render", "GET", ["v1", "services", _, "deploys"]) => releases.iter().rev().take(20).map(|r| json!({"deploy":render(r)})).collect(),
            ("render", "GET", ["v1", "logs"]) => json!({"logs":texts(ask("instance")).iter().map(|l| json!({"message":l})).collect::<Vec<_>>()}),
            ("render", "POST", ["v1", "services", _, "deploys"]) => render(&deploy(&mut s, &body("commitId"))),
            ("render", "POST", ["v1", "services", _, "rollback"]) => match restore(&mut s, &body("deployId")) { Some(r) => render(&r), None => return Ok((404, Value::Null)) },
            ("render", "PUT", ["v1", "services", _, "env-vars", k]) => { s["settings"][*k] = kept(k, &call.body["value"]); json!({"key":k}) }
            ("render", "POST", ["v1", "services", _, "restart"]) | ("docker", "POST", ["containers", _, "restart"]) => { s["restarts"] = (s["restarts"].as_i64().unwrap_or(0) + 1).into(); Value::Null }
            ("vercel", "GET", ["v9", "projects", _]) => json!({"paused":false,"link":if s["auto_deploy"] == true { json!({"productionBranch":s["branch"]}) } else { Value::Null },"environment":s["environment"]}),
            ("vercel", "GET", ["v6", "deployments"]) => json!({"deployments":releases.iter().rev().take(20).map(vercel).collect::<Vec<_>>()}),
            ("vercel", "GET", ["v3", "deployments", id, "events"]) => texts(id).iter().map(|l| json!({"type":"stdout","payload":{"text":l}})).collect(),
            ("vercel", "POST", ["v13", "deployments"]) => {
                // A production address asked for through a preview resource, or the reverse.
                if (call.body["target"] == "production") != (s["environment"] == "production") { return Ok((403, Value::Null)) }
                vercel(&deploy(&mut s, call.body["gitSource"]["sha"].as_str().unwrap_or("")))
            }
            ("vercel", "POST", ["v1", "projects", _, "rollback", id]) => match restore(&mut s, id) { Some(r) => vercel(&r), None => return Ok((404, Value::Null)) },
            ("vercel", "POST", ["v10", "projects", _, "env"]) => { s["settings"][body("key")] = kept(&body("key"), &call.body["value"]); json!({"created":{"key":body("key")}}) }
            ("neon", "GET", [.., "branches", _]) => json!({"branch":{"current_state":"ready","logical_size":31_457_280,"environment":s["environment"]}}),
            ("neon", "GET", [.., "operations"]) => json!({"operations":releases.iter().rev().map(|r| json!({"id":r["id"],"action":r["revision"],"status":"finished","created_at":r["at"]})).collect::<Vec<_>>()}),
            ("neon", "POST", [.., "branches"]) => { deploy(&mut s, "create_branch"); json!({"branch":{"id":"br-copy","name":call.body["branch"]["name"]}}) }
            ("postgres", "SQL", _) => json!({"rows":[["PostgreSQL 17 (simulated)", 31_457_280, false]],"environment":s["environment"]}),
            ("docker", "GET", ["containers", _, "json"]) => json!({"State":{"Running":true},"RestartCount":s["restarts"],"Config":{"Image":format!("{name}:latest"),"Labels":{"environment":s["environment"]}}}),
            ("docker", "GET", ["containers", _, "logs"]) => json!("Listening on 8080\n"),
            _ => return Ok((404, Value::Null)),
        };
        if s != before { save(self.0, provider, &key.resource, &s)? }
        Ok((200, answer))
    }
}
