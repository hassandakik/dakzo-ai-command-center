//! The owner's real applications at Render, Vercel and Neon: watched where the
//! owner switched that on, explained when a version could not go online, and
//! changed only after the owner approved one exact change. Every real place
//! counts as production. There is no permission in advance for any of it.
use super::{engine, files, hosted::{self, house, House}, ledger, redact::redact, releases, services::{self, Permit}, store::{self, R}, web, work, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

const MINUTE: i64 = 60_000;
const DAY: i64 = 86_400_000;
/// So long a change may take before it is called unclear.
const PATIENCE: i64 = 60 * MINUTE;
const NEWS: usize = 40;
const NOW: &str = "hosted-now";
type Ask<'a> = &'a dyn Fn(&str) -> R<(u16, Value)>;
type Send<'a> = &'a dyn Fn(&str, &Value) -> R<(u16, Value)>;
/// Whether an address answers. `None`: this could not be found out.
type Knock<'a> = &'a dyn Fn(&str) -> Option<bool>;

fn text<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn key(x: &Value) -> String { format!("{}/{}", text(x, "provider"), text(x, "id")) }
fn live(look: &Value) -> Value { look["steps"].as_array().into_iter().flatten().find(|s| s["state"] == "live").map_or(Value::Null, |s| s["id"].clone()) }
fn of(team: &str) -> String { if team.is_empty() { String::new() } else { format!("&teamId={team}") } }
fn plain_id(s: &str) -> bool { !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') }
fn why(code: u16) -> &'static str { match code { 401 => "HOSTED_KEY_REFUSED", 402 => "REAL_PAYMENT", 403 => "HOSTED_NO_RIGHT", 404 | 410 => "HOSTED_GONE", 400 | 409 | 422 => "REAL_REFUSED", 429 => "HOSTED_BUSY", _ => "REAL_UNSURE" } }

struct News { level: &'static str, kind: &'static str, words: String }
/// What the difference between two looks means. The first look only remembers.
/// An address must stay silent twice, because one lost answer means little.
fn compare(old: &Value, look: &R<Value>, up: Option<bool>, now: i64) -> (Value, Vec<News>) {
    let (mut v, mut news) = (if old.is_object() { old.clone() } else { json!({}) }, vec![]);
    let first = !old["seen_ms"].is_i64();
    let mut say = |level, kind, words: &str| news.push(News { level, kind, words: words.to_owned() });
    v["seen_ms"] = now.into();
    let l = match look {
        Err(e) => {
            if ["HOSTED_GONE", "HOSTED_KEY_REFUSED"].contains(e) && old["error"] != *e && !first { say("error", if *e == "HOSTED_GONE" { "gone" } else { "key" }, "") }
            v["error"] = (*e).into();
            // Without its provider nothing is concluded from silence: perhaps this computer is offline.
            return (v, news);
        }
        Ok(l) => l,
    };
    v["error"] = Value::Null;
    let steps = l["steps"].as_array().cloned().unwrap_or_default();
    let failed = steps.first().filter(|s| s["state"] == "failed").cloned().unwrap_or_default();
    let mut ours: Vec<Value> = v["ours"].as_array().cloned().unwrap_or_default();
    let on = live(l);
    if !first {
        match (text(old, "state"), text(l, "state")) { ("stopped", "running") => say("info", "running", ""), (a, "stopped") if a != "stopped" => say("error", "stopped", ""), _ => {} }
        if failed["id"].is_string() && failed["id"] != old["failed"] && !ours.contains(&failed["id"]) { say("error", "failed", text(&failed, "words")) }
        if on.is_string() && on != old["live"] && !ours.contains(&on) { say("info", "live", steps.iter().find(|s| s["id"] == on).map_or("", |s| text(s, "words"))) }
        for (k, now) in [("branch", &l["branch"]), ("version", &l["facts"]["version"]), ("by_itself", &l["facts"]["by_itself"]), ("plan", &l["facts"]["plan"])] { if !old[k].is_null() && *now != old[k] { let show = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned); say("warning", "changed", &format!("{k}: {} → {}", show(&old[k]), show(now))) } }
    }
    for (k, x) in [("state", &l["state"]), ("branch", &l["branch"]), ("version", &l["facts"]["version"]), ("by_itself", &l["facts"]["by_itself"]), ("plan", &l["facts"]["plan"]), ("live", &on), ("failed", &failed["id"]), ("address", &l["address"])] { v[k] = x.clone() }
    // A stopped place is meant to be silent.
    match up.filter(|_| l["state"] != "stopped") {
        Some(true) => { if old["down_ms"].is_i64() { say("info", "up", &((now - old["down_ms"].as_i64().unwrap_or(now)) / MINUTE).to_string()) } (v["silent"], v["down_ms"], v["up"]) = (0.into(), Value::Null, true.into()) }
        Some(false) => {
            let n = old["silent"].as_i64().unwrap_or(0) + 1;
            (v["silent"], v["up"]) = (n.into(), false.into());
            if n == 2 { v["down_ms"] = now.into(); say("error", "down", "") }
        }
        None => {}
    }
    // The change the owner approved: is it online, and does it answer?
    let e = v["expect"].clone();
    if e.is_object() {
        let step = steps.iter().find(|s| s["id"] == e["step"]);
        let late = now - e["ms"].as_i64().unwrap_or(now) > PATIENCE;
        let end = match (step.map(|s| text(s, "state")), e["step"].is_string()) { (Some("live"), _) => Some(true), (Some("failed"), _) => Some(false), (_, false) if l["state"] == "running" => Some(true), _ => None };
        // An address may need a moment after a start; three silent looks are an answer.
        let quiet = if up == Some(false) { e["quiet"].as_i64().unwrap_or(0) + 1 } else { 0 };
        match end {
            Some(true) if quiet == 0 => { say("done", "arrived", ""); v["expect"] = Value::Null }
            Some(true) if quiet >= 3 => { say("error", "mute", ""); v["expect"] = Value::Null }
            Some(true) => v["expect"]["quiet"] = quiet.into(),
            Some(false) => { say("error", "missed", step.map_or("", |s| text(s, "words"))); v["expect"] = Value::Null }
            None if late => { say("warning", "unclear", ""); v["expect"] = Value::Null }
            None => {}
        }
    }
    if ours.len() > 20 { ours.drain(..ours.len() - 20); v["ours"] = json!(ours) }
    (v, news)
}
fn body(kind: &str, name: &str) -> String {
    match kind {
        "gone" => format!("{name} no longer exists at the provider"), "key" => format!("The key for {name} is no longer accepted"),
        "running" => format!("{name} runs again"), "stopped" => format!("{name} was stopped at the provider"), "failed" => format!("A new version of {name} could not go online"),
        "live" => format!("{name} now runs another version"), "changed" => format!("{name} has other settings at the provider"), "up" => format!("{name} answers again"),
        "down" => format!("{name} no longer answers at its address"), "ends" => format!("{name} ends in less than 7 days"), "arrived" => format!("{name} is online with the approved change and answers"),
        "mute" => format!("{name} does not answer after the approved change"), "missed" => format!("The approved change of {name} did not come online"), _ => format!("It is not clear whether the approved change of {name} came online"),
    }
}
/// The lines a provider wrote while a version was built, oldest first.
fn log(h: &House, x: &Value, step: &str, ask: Ask) -> R<Vec<String>> {
    if !plain_id(step) || !plain_id(text(x, "id")) || !text(x, "team").is_empty() && !plain_id(text(x, "team")) { return Err("HOSTING_TARGET_REJECTED") }
    let (id, team) = (text(x, "id"), text(x, "team"));
    let get = |p: &str| -> R<Value> { match ask(p)? { (200, v) => Ok(v), (404 | 410, _) => Err("REAL_LOG_GONE"), (code, _) => Err(match why(code) { "REAL_UNSURE" | "REAL_REFUSED" => "HOSTED_NOT_REACHABLE", w => w }) } };
    let mut out: Vec<String> = vec![];
    match h.id {
        "render" => {
            let (s, d) = (get(&format!("/services/{id}"))?, get(&format!("/services/{id}/deploys/{step}"))?);
            let owner = s["ownerId"].as_str().filter(|o| plain_id(o)).ok_or("REAL_LOG_GONE")?;
            let time = |v: &Value| v.as_str().filter(|t| t.len() < 40 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-:.".contains(&b))).map(str::to_owned);
            let from = time(&d["startedAt"]).or(time(&d["createdAt"])).ok_or("REAL_LOG_GONE")?;
            let to = time(&d["finishedAt"]).map(|t| format!("&endTime={t}")).unwrap_or_default();
            let l = get(&format!("/logs?ownerId={owner}&resource={id}&type=build&type=app&startTime={from}{to}&direction=backward&limit=100"))?;
            out.extend(l["logs"].as_array().into_iter().flatten().filter_map(|l| l["message"].as_str().map(str::to_owned)));
            out.reverse();
        }
        "vercel" => {
            let l = get(&format!("/v3/deployments/{step}/events?direction=backward&limit=300&builds=1{}", of(team)))?;
            let mut l: Vec<&Value> = l.as_array().into_iter().flatten().collect();
            l.reverse();
            out.extend(l.iter().filter_map(|e| e["payload"]["text"].as_str().or(e["text"].as_str()).map(str::to_owned)));
            let d = get(&format!("/v13/deployments/{step}?x=1{}", of(team)))?;
            if let Some(m) = d["errorMessage"].as_str() { out.push(m.to_owned()) }
        }
        _ => { let o = get(&format!("/projects/{id}/operations/{step}"))?; if let Some(m) = o["operation"]["error"].as_str() { out.push(m.to_owned()) } }
    }
    Ok(out.iter().flat_map(|l| l.lines()).map(|l| files::clip(&bare(l), 500)).filter(|l| !l.trim().is_empty()).collect())
}
/// Without the colours a terminal would show.
fn bare(l: &str) -> String {
    let (mut out, mut it) = (String::new(), l.chars().peekable());
    while let Some(c) = it.next() { if c == '\u{1b}' { if it.peek() == Some(&'[') { it.next(); for c in it.by_ref() { if c.is_ascii_alphabetic() { break } } } } else if !c.is_control() || c == '\t' { out.push(c) } }
    out
}
/// Exactly what is sent for an approved change.
fn order(d: &Value) -> R<(String, Value)> {
    let (id, team, step) = (text(d, "id"), text(d, "team"), text(d, "step"));
    if !plain_id(id) || !team.is_empty() && !plain_id(team) || !step.is_empty() && !plain_id(step) { return Err("HOSTING_TARGET_REJECTED") }
    Ok(match (text(d, "provider"), text(d, "what")) {
        ("render", "publish") => (format!("/services/{id}/deploys"), json!({"commitId":d["commit"],"clearCache":"do_not_clear"})),
        ("render", "back") if !step.is_empty() => (format!("/services/{id}/rollback"), json!({"deployId":step})),
        ("render", "restart") => (format!("/services/{id}/restart"), json!({})),
        ("vercel", "publish") => (format!("/v13/deployments?forceNew=1{}", of(team)), if step.is_empty() { json!({"name":d["name"],"project":id,"target":"production","gitSource":{"type":"github","repoId":d["repo_id"],"ref":d["branch"],"sha":d["commit"]}}) } else { json!({"name":d["name"],"project":id,"target":"production","deploymentId":step}) }),
        ("vercel", "back") if !step.is_empty() => (format!("/v1/projects/{id}/rollback/{step}?x=1{}", of(team)), json!({})),
        ("neon", "copy") => (format!("/projects/{id}/branches"), json!({"branch":{"name":d["copy"],"parent_id":d["branch_id"]}})),
        ("neon", "back") => { let b = Some(text(d, "branch_id")).filter(|b| plain_id(b)).ok_or("HOSTING_TARGET_REJECTED")?; (format!("/projects/{id}/branches/{b}/restore"), json!({"source_branch_id":b,"source_timestamp":d["moment"],"preserve_under_name":d["copy"]})) }
        _ => return Err("HOSTING_UNSUPPORTED"),
    })
}

impl Assistant {
    fn real_place(&self, db: &Connection, project: &str, provider: &str, id: &str) -> R<Value> {
        work::data(db, project, "hosted")?["list"].as_array().into_iter().flatten().find(|x| x["provider"] == provider && x["id"] == id).cloned().ok_or("NOT_FOUND")
    }
    /// What was seen, how often it is looked at, and what happened.
    pub(super) fn real_state(&self, project: &str) -> R<Value> {
        let db = self.inner.db()?;
        let h = work::data(&db, project, "hosted")?;
        let now = work::data(&db, project, NOW)?;
        Ok(json!({"every":h["every"].as_i64().unwrap_or(0),"places":now["places"],"news":now["news"].as_array().cloned().unwrap_or_default(),"allowed":h["list"].as_array().into_iter().flatten().filter(|x| x["change"] == true).map(key).collect::<Vec<_>>()}))
    }
    pub(super) fn real_watch(&self, project: &str, every: i64) -> R<Value> {
        if ![0, 5, 15, 60].contains(&every) { return Err("REAL_EVERY") }
        if every > 0 { (self.inner.fence)()? }
        let db = self.inner.db()?;
        let mut h = work::data(&db, project, "hosted")?;
        if every > 0 && h["list"].as_array().is_none_or(Vec::is_empty) { return Err("REAL_NOTHING_CHOSEN") }
        h["every"] = every.into();
        work::put(&db, project, "hosted", &h)?;
        ledger::add(&self.inner, &db, "hosting", if every > 0 { "Began to watch the real applications" } else { "Stopped watching the real applications" }, "")?;
        Ok(Value::Null)
    }
    /// Whether DAKZO may put changes of this place before the owner at all.
    pub(super) fn real_allow(&self, project: &str, provider: &str, id: &str, on: bool) -> R<Value> {
        if on { (self.inner.fence)()? }
        let db = self.inner.db()?;
        if on { super::policy::need(&db, "releases")? }
        let name = text(&self.real_place(&db, project, provider, id)?, "name").to_owned();
        let mut h = work::data(&db, project, "hosted")?;
        for x in h["list"].as_array_mut().into_iter().flatten() { if x["provider"] == provider && x["id"] == id { x["change"] = on.into() } }
        work::put(&db, project, "hosted", &h)?;
        if !on { store::exec(&db, "UPDATE service_actions SET status='expired',decided_ms=?2 WHERE kind='real' AND status='pending' AND subject LIKE ?1", &[&format!("{provider}/{id}%"), &store::now_ms()])?; }
        ledger::add(&self.inner, &db, "hosting", if on { "Allowed changes of a real application after approval" } else { "Ended changes of a real application" }, &name)?;
        Ok(Value::Null)
    }
    pub(super) fn real_why(&self, project: &str, provider: &str, id: &str, step: &str) -> R<Value> { let h = house(provider)?; let ask = self.hosted_ask(h)?; self.real_why_by(project, h, id, step, &ask) }
    fn real_why_by(&self, project: &str, h: &House, id: &str, step: &str, ask: Ask) -> R<Value> {
        (self.inner.fence)()?;
        let x = self.real_place(&*self.inner.db()?, project, h.id, id)?;
        let lines = log(h, &x, step, ask)?;
        if lines.is_empty() { return Err("REAL_LOG_GONE") }
        let last: Vec<String> = lines.iter().rev().take(60).rev().map(|l| redact(l)).collect();
        Ok(json!({"cause":releases::cause(&lines),"lines":last}))
    }
    /// Puts one exact change before the owner. Nothing is sent to the provider.
    pub(super) fn real_plan(&self, project: &str, provider: &str, id: &str, what: &str, step: &str, commit: &str, at_ms: i64) -> R<Value> { let ask = self.hosted_ask(house(provider)?)?; self.real_plan_by(project, provider, id, what, step, commit, at_ms, &ask) }
    #[allow(clippy::too_many_arguments)]
    fn real_plan_by(&self, project: &str, provider: &str, id: &str, what: &str, step: &str, commit: &str, at_ms: i64, ask: Ask) -> R<Value> {
        (self.inner.fence)()?;
        let h = house(provider)?;
        let x = { let db = self.inner.db()?; super::policy::need(&db, "releases")?; self.real_place(&db, project, provider, id)? };
        if x["change"] != true { return Err("REAL_NOT_ALLOWED") }
        let l = hosted::look(h, id, text(&x, "team"), ask)?;
        let steps = l["steps"].as_array().cloned().unwrap_or_default();
        let branch = text(&l, "branch").to_owned();
        let mut d = json!({"provider":provider,"id":id,"team":x["team"],"place":x["name"],"kind":x["kind"],"what":what,"address":l["address"],"branch":branch,"live":live(&l),"by_itself":l["facts"]["by_itself"],"step":"","name":x["name"]});
        let pick = |states: &[&str]| steps.iter().find(|s| s["id"] == step && states.contains(&text(s, "state"))).cloned();
        match (provider, what) {
            ("vercel", "publish") if !step.is_empty() => { let s = pick(&["ready"]).ok_or("REAL_STEP")?; (d["step"], d["commit"], d["words"]) = (s["id"].clone(), s["revision"].clone(), s["words"].clone()) }
            ("render" | "vercel", "publish") => {
                if x["kind"] == "database" { return Err("HOSTING_UNSUPPORTED") }
                let root = self.project_root(project)?;
                let git = |args: &[&str]| files::git(&root, args, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text.trim().to_owned());
                if !root.join(".git").exists() || branch.is_empty() || branch.starts_with('-') || branch.len() > 200 { return Err("REAL_NO_SOURCE") }
                // The provider builds from its own copy: it must be the same repository and the commit must be there.
                let here = git(&["remote", "get-url", "origin"]).and_then(|u| engine::github(&u)).map(|(o, n)| format!("{o}/{n}").to_lowercase()).ok_or("PULL_NOT_GITHUB")?;
                if text(&l["to"], "repo").to_lowercase() != here { return Err("REAL_OTHER_REPO") }
                let sha = releases::revision(self, project, commit)?;
                if git(&["merge-base", "--is-ancestor", &sha, &format!("refs/remotes/origin/{branch}")]).is_none() { return Err("PULL_NOT_PUSHED") }
                if provider == "vercel" { if l["to"]["type"] != "github" || l["to"]["repo_id"].is_null() { return Err("REAL_NO_SOURCE") } d["repo_id"] = l["to"]["repo_id"].clone() }
                d["words"] = files::clip(&redact(&git(&["log", "-1", "--format=%s", &sha]).unwrap_or_default()), 120).into();
                d["commit"] = sha.into();
            }
            ("render" | "vercel", "back") => { let s = pick(&["replaced"]).ok_or("REAL_STEP")?; (d["step"], d["commit"], d["words"]) = (s["id"].clone(), s["revision"].clone(), s["words"].clone()) }
            ("render", "restart") if x["kind"] != "database" => {}
            ("neon", "copy" | "back") => {
                let now = store::now_ms();
                d["branch_id"] = l["to"]["branch_id"].clone();
                let db = self.inner.db()?;
                let stamp: String = db.query_row("SELECT strftime('%Y%m%d-%H%M%S',?1/1000,'unixepoch')", [now], |r| r.get(0)).map_err(store::db_err)?;
                d["copy"] = format!("{}-{stamp}", if what == "back" { "before-restore" } else { "dakzo-copy" }).into();
                if what == "back" {
                    if at_ms >= now - MINUTE || at_ms < now - 30 * DAY { return Err("REAL_MOMENT") }
                    d["moment"] = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ',?1/1000,'unixepoch')", [at_ms], |r| r.get::<_, String>(0)).map_err(store::db_err)?.into();
                }
            }
            _ => return Err("HOSTING_UNSUPPORTED"),
        }
        order(&d)?;
        let title = match what { "publish" => "Publish a version of a real application", "back" => "Go back to an earlier state of a real application", "copy" => "Make a copy of a real database", _ => "Restart a real application" };
        let id = services::propose(&*self.inner.db()?, Some(project), "real", &format!("{}:{what}", key(&x)), title, &d)?;
        Ok(json!({"action_id":id,"detail":d}))
    }
    /// Sends exactly the approved change. Only `carry_out` has the permit.
    pub(super) fn real_change(&self, project: &str, d: &Value, permit: &Permit) -> R<Value> {
        let h = house(text(d, "provider"))?;
        let (ask, key) = (self.hosted_ask(h)?, self.hosted_key(h)?);
        self.real_change_by(project, d, permit, &ask, &|path, body| web::ordered(h.home, path, &key, body))
    }
    fn real_change_by(&self, project: &str, d: &Value, _permit: &Permit, ask: Ask, send: Send) -> R<Value> {
        let h = house(text(d, "provider"))?;
        { let db = self.inner.db()?; super::policy::need(&db, "releases")?; if self.real_place(&db, project, h.id, text(d, "id"))?["change"] != true { return Err("REAL_NOT_ALLOWED") } }
        // What was approved was a change of the state the owner saw.
        if live(&hosted::look(h, text(d, "id"), text(d, "team"), ask)?) != d["live"] { return Err("REAL_CHANGED") }
        let (path, body) = order(d)?;
        (self.inner.fence)()?;
        let (code, v) = send(&path, &body)?;
        if !(200..300).contains(&code) { return Err(why(code)) }
        let step = match (h.id, text(d, "what")) { ("render", "publish" | "back") => v["id"].clone(), ("vercel", "publish") => v["id"].clone(), ("vercel", "back") => d["step"].clone(), _ => Value::Null };
        let db = self.inner.db()?;
        let mut n = work::data(&db, project, NOW)?;
        if !n.is_object() { n = json!({}) }
        let place = &mut n["places"][key(d)];
        if !place.is_object() { *place = json!({}) }
        let mut ours = place["ours"].as_array().cloned().unwrap_or_default();
        if step.is_string() { ours.push(step.clone()) }
        place["ours"] = json!(ours);
        if text(d, "what") != "copy" { place["expect"] = json!({"what":d["what"],"step":step,"ms":store::now_ms(),"before":d["live"]}) }
        work::put(&db, project, NOW, &n)?;
        ledger::add(&self.inner, &db, "hosting", "Changed a real application after approval", &format!("{} {}", text(d, "place"), text(d, "what")))?;
        Ok(json!({"step":step}))
    }
    /// Looks at everything that is due, away from the clock of the other work.
    pub(super) fn watch_real(&self) {
        static BUSY: AtomicBool = AtomicBool::new(false);
        if !self.real_due(store::now_ms()).is_ok_and(|l| !l.is_empty()) || BUSY.swap(true, Ordering::SeqCst) { return }
        let a = Assistant { inner: self.inner.clone() };
        if std::thread::Builder::new().name("dakzo-real".into()).spawn(move || {
            for (project, x) in a.real_due(store::now_ms()).unwrap_or_default() {
                let Ok(h) = house(text(&x, "provider")) else { continue };
                let Ok(ask) = a.hosted_ask(h) else { continue };
                let _ = a.real_look(&project, h, &x, &ask, &web::knock, store::now_ms());
            }
            BUSY.store(false, Ordering::SeqCst);
        }).is_err() { BUSY.store(false, Ordering::SeqCst) }
    }
    fn real_due(&self, now: i64) -> R<Vec<(String, Value)>> {
        (self.inner.fence)()?;
        let db = self.inner.db()?;
        let mut out = vec![];
        for r in store::rows(&db, "SELECT d.project_id FROM project_data d JOIN projects p ON p.id=d.project_id WHERE d.kind='hosted' AND p.archived=0", &[])? {
            let project = text(&r, "project_id").to_owned();
            let (h, n) = (work::data(&db, &project, "hosted")?, work::data(&db, &project, NOW)?);
            let every = h["every"].as_i64().unwrap_or(0) * MINUTE;
            for x in h["list"].as_array().into_iter().flatten() {
                let p = &n["places"][key(x)];
                // A change that is on its way is followed each minute, watched or not; so is an address that was silent once.
                let gap = if p["expect"].is_object() || every > 0 && p["silent"] == 1 { MINUTE } else if every > 0 { every } else { continue };
                if now - p["seen_ms"].as_i64().unwrap_or(0) >= gap - 5000 { out.push((project.clone(), x.clone())) }
            }
        }
        Ok(out)
    }
    pub(super) fn real_now(&self, project: &str, provider: &str, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let h = house(provider)?;
        let x = self.real_place(&*self.inner.db()?, project, provider, id)?;
        self.real_look(project, h, &x, &self.hosted_ask(h)?, &web::knock, store::now_ms())?;
        self.real_state(project)
    }
    fn real_look(&self, project: &str, h: &House, x: &Value, ask: Ask, knock: Knock, now: i64) -> R<()> {
        let look = hosted::look(h, text(x, "id"), text(x, "team"), ask);
        let up = look.as_ref().ok().and_then(|l| l["address"].as_str()).filter(|a| a.starts_with("https://")).and_then(knock);
        (self.inner.fence)()?;
        let db = self.inner.db()?;
        let mut n = work::data(&db, project, NOW)?;
        if !n.is_object() { n = json!({}) }
        let old = n["places"][key(x)].clone();
        let (mut v, mut news) = compare(&old, &look, up, now);
        if let Some(end) = look.as_ref().ok().and_then(|l| l["facts"]["ends"].as_str()) {
            let ms: Option<i64> = db.query_row("SELECT CAST(strftime('%s',?1) AS INTEGER)*1000", [end], |r| r.get(0)).unwrap_or(None);
            if ms.is_some_and(|ms| ms - now < 7 * DAY) && v["ends"] != end { v["ends"] = end.into(); news.push(News { level: "warning", kind: "ends", words: end.to_owned() }) }
        }
        n["places"][key(x)] = v;
        let mut all = n["news"].as_array().cloned().unwrap_or_default();
        for e in &news {
            all.insert(0, json!({"ms":now,"place":key(x),"name":x["name"],"kind":e.kind,"level":e.level,"words":redact(&e.words)}));
            let (level, title) = match e.level { "done" => ("info", "A change is online"), "error" => ("error", "A real application needs attention"), l => (l, "A real application changed") };
            store::notify(&db, level, title, &body(e.kind, text(x, "name")), None)?;
        }
        all.truncate(NEWS);
        n["news"] = json!(all);
        work::put(&db, project, NOW, &n)?;
        drop(db);
        // The way back is prepared, never taken: the owner decides.
        let before = old["expect"]["before"].as_str().unwrap_or("").to_owned();
        if news.iter().any(|e| e.kind == "mute") && old["expect"]["what"] == "publish" && !before.is_empty() { let _ = self.real_plan_by(project, h.id, text(x, "id"), "back", &before, "", 0, ask); }
        if !news.is_empty() { (self.inner.emit)(json!({"type":"changed","conversation_id":null})) }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{hosted::HOUSES, services::Bench};
    use std::cell::RefCell;
    fn place(provider: &str, id: &str, kind: &str) -> Value { json!({"provider":provider,"id":id,"team":"","name":"shop","kind":kind}) }
    fn ready(provider: &str, id: &str, kind: &str) -> Bench { let b = Bench::new(); b.a.hosted_choose(&b.project, &[place(provider, id, kind)]).unwrap(); b }
    fn deploy(id: &str, status: &str) -> Value { json!({"deploy":{"id":id,"status":status,"commit":{"id":format!("{id}0123456789"),"message":format!("Work {id}")},"createdAt":"2026-12-26T08:00:00Z"}}) }
    fn render(deploys: &[Value], more: Value) -> impl Fn(&str) -> R<(u16, Value)> {
        let (deploys, more) = (json!(deploys), more);
        move |p| Ok((200, if p.ends_with("/deploys?limit=8") { deploys.clone() } else { let mut s = json!({"suspended":"not_suspended","branch":"main","autoDeploy":"yes","ownerId":"tea-1","repo":"https://github.com/Sam/Shop","serviceDetails":{"url":"https://shop.onrender.com","plan":"free"}}); for (k, v) in more.as_object().into_iter().flatten() { s[k] = v.clone() } s }))
    }
    fn kinds(b: &Bench) -> Vec<String> { b.a.real_state(&b.project).unwrap()["news"].as_array().unwrap().iter().rev().map(|n| text(n, "kind").to_owned()).collect() }
    #[test]
    fn outages_and_changes_are_told_once_and_silence_of_the_provider_means_nothing() {
        let b = ready("render", "srv-1", "web_service");
        let (h, x) = (&HOUSES[0], place("render", "srv-1", "web_service"));
        let t = std::cell::Cell::new(1_798_272_000_000i64);
        let look = |ask: Ask, up: Option<bool>| { t.set(t.get() + 5 * MINUTE); b.a.real_look(&b.project, h, &x, ask, &|a| { assert_eq!(a, "https://shop.onrender.com"); up }, t.get()).unwrap(); };
        let good = render(&[deploy("dep-1", "live")], json!({}));
        look(&good, Some(true));
        assert!(kinds(&b).is_empty(), "the first look only remembers");
        look(&good, Some(false)); look(&good, Some(true));
        assert!(kinds(&b).is_empty(), "one lost answer is no outage");
        look(&good, Some(false)); look(&|_| Err("HOSTED_NOT_REACHABLE"), Some(false)); look(&good, Some(false)); look(&good, Some(false));
        assert_eq!(kinds(&b), ["down"]);
        look(&good, Some(true));
        assert_eq!(kinds(&b), ["down", "up"]);
        let state = b.a.real_state(&b.project).unwrap();
        assert_eq!((state["news"][0]["words"].clone(), state["places"]["render/srv-1"]["down_ms"].clone()), (json!("10"), Value::Null));
        let bad = render(&[deploy("dep-2", "build_failed"), deploy("dep-1", "live")], json!({"branch":"next"}));
        look(&bad, Some(true)); look(&bad, Some(true));
        look(&render(&[deploy("dep-3", "live")], json!({"branch":"next","suspended":"suspended"})), Some(false));
        look(&|_| Ok((401, Value::Null)), None); look(&|_| Ok((401, Value::Null)), None);
        assert_eq!(kinds(&b)[2..], ["failed", "changed", "stopped", "live", "key"]);
        let told = store::rows(&b.a.inner.db().unwrap(), "SELECT title,body FROM notifications WHERE title LIKE 'A real%' ORDER BY id", &[]).unwrap();
        assert_eq!((told.len(), told[0]["body"].clone()), (7, json!("shop no longer answers at its address")));
    }
    #[test]
    fn places_are_looked_at_only_as_often_as_the_owner_chose() {
        let b = ready("render", "srv-1", "web_service");
        let now = store::now_ms();
        assert!(b.a.real_due(now).unwrap().is_empty());
        assert_eq!(b.a.real_watch(&b.project, 1).err(), Some("REAL_EVERY"));
        b.a.real_watch(&b.project, 15).unwrap();
        assert_eq!(b.a.real_due(now).unwrap().len(), 1);
        let good = render(&[deploy("dep-1", "live")], json!({}));
        b.a.real_look(&b.project, &HOUSES[0], &place("render", "srv-1", "web_service"), &good, &|_| Some(true), now).unwrap();
        assert!(b.a.real_due(now + 14 * MINUTE).unwrap().is_empty());
        assert_eq!(b.a.real_due(now + 15 * MINUTE).unwrap().len(), 1);
        // Choosing again keeps the interval.
        b.a.hosted_choose(&b.project, &[place("render", "srv-1", "web_service"), place("render", "srv-2", "web_service")]).unwrap();
        assert_eq!(b.a.real_state(&b.project).unwrap()["every"], 15);
        b.stop.store(true, Ordering::SeqCst);
        assert!(b.a.real_due(now + DAY).is_err());
        b.a.real_watch(&b.project, 0).unwrap();
    }
    fn repo(b: &Bench) -> String {
        let root = b.dir.join("project");
        let git = |args: &[&str]| { let o = std::process::Command::new("git").arg("-C").arg(&root).args(["-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]).args(args).output().unwrap(); assert!(o.status.success(), "{args:?}"); String::from_utf8(o.stdout).unwrap().trim().to_owned() };
        git(&["init", "-q", "-b", "main"]); std::fs::write(root.join("a.txt"), "1").unwrap(); git(&["add", "."]); git(&["commit", "-qm", "First"]);
        git(&["remote", "add", "origin", "https://github.com/sam/shop.git"]); let sha = git(&["rev-parse", "HEAD"]); git(&["update-ref", "refs/remotes/origin/main", &sha]);
        std::fs::write(root.join("a.txt"), "2").unwrap(); git(&["commit", "-qam", "Not pushed"]);
        sha
    }
    #[test]
    fn a_version_goes_online_only_after_approval_is_followed_and_the_way_back_is_prepared() {
        let b = ready("render", "srv-1", "web_service");
        let sha = repo(&b);
        let good = render(&[deploy("dep-2", "live"), deploy("dep-1", "deactivated")], json!({}));
        let plan = |what: &str, step: &str, commit: &str, ask: Ask| b.a.real_plan_by(&b.project, "render", "srv-1", what, step, commit, 0, ask);
        assert_eq!(plan("publish", "", &sha, &good).err(), Some("REAL_NOT_ALLOWED"));
        b.a.real_allow(&b.project, "render", "srv-1", true).unwrap();
        assert_eq!(plan("publish", "", "HEAD", &good).err(), Some("PULL_NOT_PUSHED"));
        assert_eq!(plan("publish", "", &sha, &render(&[deploy("dep-2", "live")], json!({"repo":"https://github.com/sam/other"}))).err(), Some("REAL_OTHER_REPO"));
        assert_eq!(plan("back", "dep-2", "", &good).err(), Some("REAL_STEP"), "what is live is no way back");
        assert_eq!(plan("delete", "", "", &good).err(), Some("HOSTING_UNSUPPORTED"));
        let d = plan("publish", "", &sha, &good).unwrap()["detail"].clone();
        assert_eq!((d["words"].clone(), d["live"].clone(), d["commit"].clone()), (json!("First"), json!("dep-2"), json!(sha)));
        // Without a key the approved change ends as failed and nothing was sent.
        let id = store::rows(&b.a.inner.db().unwrap(), "SELECT id FROM service_actions WHERE kind='real' AND status='pending'", &[]).unwrap()[0]["id"].clone();
        assert_eq!(b.ask(json!({"do":"decide","id":id,"approve":true})).err(), Some("HOSTED_KEY_MISSING"));
        let sent = RefCell::new(vec![]);
        let send = |p: &str, v: &Value| { sent.borrow_mut().push((p.to_owned(), v.clone())); Ok((201, json!({"id":"dep-3"}))) };
        let permit = Permit::for_test("");
        assert_eq!(b.a.real_change_by(&b.project, &d, &permit, &render(&[deploy("dep-9", "live")], json!({})), &send).err(), Some("REAL_CHANGED"));
        b.stop.store(true, Ordering::SeqCst);
        assert!(b.a.real_change_by(&b.project, &d, &permit, &good, &send).is_err() && sent.borrow().is_empty());
        b.stop.store(false, Ordering::SeqCst);
        b.a.real_change_by(&b.project, &d, &permit, &good, &send).unwrap();
        assert_eq!(*sent.borrow(), [("/services/srv-1/deploys".to_owned(), json!({"commitId":sha,"clearCache":"do_not_clear"}))]);
        // Followed each minute, also without watching. It comes online and stays silent.
        let (x, now) = (place("render", "srv-1", "web_service"), store::now_ms());
        assert_eq!(b.a.real_due(now + MINUTE).unwrap().len(), 1);
        let look = |ask: Ask, up: bool, n: i64| b.a.real_look(&b.project, &HOUSES[0], &x, ask, &|_| Some(up), now + n * MINUTE).unwrap();
        look(&render(&[deploy("dep-3", "build_in_progress"), deploy("dep-2", "live")], json!({})), true, 1);
        assert!(kinds(&b).is_empty());
        let new = render(&[deploy("dep-3", "live"), deploy("dep-2", "deactivated")], json!({}));
        look(&new, false, 2); look(&new, false, 3); look(&new, false, 4);
        assert_eq!(kinds(&b), ["down", "mute"]);
        let open = store::rows(&b.a.inner.db().unwrap(), "SELECT detail FROM service_actions WHERE kind='real' AND status='pending'", &[]).unwrap();
        let back: Value = serde_json::from_str(text(&open[0], "detail")).unwrap();
        assert_eq!((open.len(), back["what"].clone(), back["step"].clone(), sent.borrow().len()), (1, json!("back"), json!("dep-2"), 1));
        b.a.real_change_by(&b.project, &back, &permit, &new, &|p, v| { assert_eq!((p, v), ("/services/srv-1/rollback", &json!({"deployId":"dep-2"}))); Ok((201, json!({"id":"dep-4"}))) }).unwrap();
        look(&render(&[deploy("dep-4", "live")], json!({})), true, 6);
        assert_eq!(kinds(&b)[2..], ["up", "arrived"]);
        // A refusal is a refusal, a broken line is unclear.
        for (code, why) in [(402, "REAL_PAYMENT"), (422, "REAL_REFUSED"), (500, "REAL_UNSURE")] { let mut d = d.clone(); d["live"] = "dep-2".into(); assert_eq!(b.a.real_change_by(&b.project, &d, &permit, &good, &|_, _| Ok((code, Value::Null))).err(), Some(why)) }
        b.a.real_allow(&b.project, "render", "srv-1", false).unwrap();
        assert_eq!(b.a.real_change_by(&b.project, &d, &permit, &good, &|_, _| panic!("sent")).err(), Some("REAL_NOT_ALLOWED"));
    }
    #[test]
    fn each_provider_gets_its_own_form_of_a_change() {
        let of = |d: Value| order(&d).unwrap();
        assert_eq!(of(json!({"provider":"vercel","id":"prj_1","team":"team_a","what":"publish","step":"","name":"site","repo_id":5,"branch":"main","commit":"abc"})), ("/v13/deployments?forceNew=1&teamId=team_a".into(), json!({"name":"site","project":"prj_1","target":"production","gitSource":{"type":"github","repoId":5,"ref":"main","sha":"abc"}})));
        assert_eq!(of(json!({"provider":"vercel","id":"prj_1","team":"","what":"publish","step":"dpl_1","name":"site"})).1, json!({"name":"site","project":"prj_1","target":"production","deploymentId":"dpl_1"}));
        assert_eq!(of(json!({"provider":"vercel","id":"prj_1","team":"","what":"back","step":"dpl_1"})).0, "/v1/projects/prj_1/rollback/dpl_1?x=1");
        assert_eq!(of(json!({"provider":"neon","id":"sea-1","team":"","what":"back","branch_id":"br-1","moment":"2026-12-26T08:00:00Z","copy":"before"})), ("/projects/sea-1/branches/br-1/restore".into(), json!({"source_branch_id":"br-1","source_timestamp":"2026-12-26T08:00:00Z","preserve_under_name":"before"})));
        for bad in [json!({"provider":"render","id":"a/b","team":"","what":"restart"}), json!({"provider":"render","id":"a","team":"","what":"back","step":"../x"}), json!({"provider":"neon","id":"a","team":"","what":"back","branch_id":""})] { assert_eq!(order(&bad).err(), Some("HOSTING_TARGET_REJECTED")) }
        // A database is copied and set back to a moment, with the present kept beside it.
        let b = ready("neon", "sea-1", "database");
        b.a.real_allow(&b.project, "neon", "sea-1", true).unwrap();
        let ask = |p: &str| Ok((200, if p.contains("/branches") { json!({"branches":[{"id":"br-1","name":"main","default":true,"current_state":"ready"}]}) } else if p.contains("/operations") { json!({"operations":[]}) } else { json!({"project":{"pg_version":18}}) }));
        let plan = |what: &str, at: i64| b.a.real_plan_by(&b.project, "neon", "sea-1", what, "", "", at, &ask);
        assert!(plan("copy", 0).unwrap()["detail"]["copy"].as_str().unwrap().starts_with("dakzo-copy-20"));
        assert_eq!((plan("back", store::now_ms()).err(), plan("back", 5).err(), plan("publish", 0).err()), (Some("REAL_MOMENT"), Some("REAL_MOMENT"), Some("HOSTING_UNSUPPORTED")));
        assert_eq!(plan("back", store::now_ms() - DAY).unwrap()["detail"]["branch_id"], "br-1");
    }
    #[test]
    fn the_log_of_a_failed_version_is_read_and_its_cause_named() {
        let b = ready("render", "srv-1", "web_service");
        let asked = RefCell::new(vec![]);
        let ask = |p: &str| { asked.borrow_mut().push(p.to_owned()); Ok((200, if p.starts_with("/logs") { json!({"logs":[{"message":"==> Build failed"},{"message":"\u{1b}[31mnpm error Missing script: \"build\"\u{1b}[0m"},{"message":"token=\"hunter2hunter2\""}]}) } else if p.ends_with("dep-2") { json!({"startedAt":"2026-12-26T08:00:00Z","finishedAt":"2026-12-26T08:02:00Z"}) } else { json!({"ownerId":"tea-1"}) })) };
        let v = b.a.real_why_by(&b.project, &HOUSES[0], "srv-1", "dep-2", &ask).unwrap();
        assert_eq!((v["cause"]["kind"].clone(), v["lines"][1].clone()), (json!("wrong_command"), json!("npm error Missing script: \"build\"")));
        assert!(!v.to_string().contains("hunter2"));
        assert_eq!(asked.borrow()[2], "/logs?ownerId=tea-1&resource=srv-1&type=build&type=app&startTime=2026-12-26T08:00:00Z&endTime=2026-12-26T08:02:00Z&direction=backward&limit=100");
        assert_eq!(b.a.real_why_by(&b.project, &HOUSES[0], "srv-1", "../x", &ask).err(), Some("HOSTING_TARGET_REJECTED"));
        let v = log(&HOUSES[1], &place("vercel", "prj_1", "site"), "dpl_1", &|p| Ok((200, if p.contains("/events") { json!([{"type":"stderr","payload":{"text":"second"}},{"type":"stdout","text":"first"}]) } else { json!({"errorMessage":"Command failed"}) }))).unwrap();
        assert_eq!(v, ["first", "second", "Command failed"]);
        for (line, kind) in [("npm ci can only install packages when your package.json and package-lock.json are in sync", "lock_file"), ("src/a.ts(3,1): error TS2322: Type", "code_error"), ("SyntaxError: Unexpected token", "code_error"), ("sh: vite: command not found", "wrong_command"), ("error a@1: The engine \"node\" is incompatible with this module", "wrong_engine"), ("Error: connect ECONNREFUSED 127.0.0.1:5432", "no_database"), ("ENOSPC: no space left on device", "no_space"), ("All fine", "unknown")] { assert_eq!(releases::cause(&[line.to_owned()])["kind"], kind, "{line}") }
    }
}
