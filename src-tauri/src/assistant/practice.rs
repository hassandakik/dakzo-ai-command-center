//! Simulated hosting providers. Each answers the same requests as the real
//! service, in the same form, from records kept in DAKZO's own database.
//! Like a real provider it checks the key itself: right resource, right to write.
use super::{hosting::{Call, Key, Transport}, services::{simulate, simulated}, store::{self, R}};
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

/// How a release turns out, and what its log says.
fn build(state: &Value, revision: &str) -> (&'static str, Vec<String>) {
    let _ = state;
    ("live", vec![format!("==> Building {revision}"), "==> Build successful".into(), "==> Your service is live".into()])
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

pub(super) struct Providers<'a>(pub &'a Connection);
impl Transport for Providers<'_> {
    fn send(&self, provider: &str, call: &Call, key: &Key) -> R<(u16, Value)> {
        let write = !matches!(call.method, "GET" | "SQL") || call.method == "SQL" && call.body["read_only"] != true;
        if write && !key.write { return Ok((403, Value::Null)) }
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
            ("render", "PUT", ["v1", "services", _, "env-vars", k]) => { s["settings"][*k] = call.body["value"].clone(); json!({"key":k}) }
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
            ("vercel", "POST", ["v10", "projects", _, "env"]) => { s["settings"][body("key")] = call.body["value"].clone(); json!({"created":{"key":body("key")}}) }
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
