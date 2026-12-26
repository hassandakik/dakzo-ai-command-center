//! The owner's own hosting accounts, for looking. Every question here is a
//! GET to one fixed address of the provider the key belongs to; nothing in this
//! file can start, change or delete anything there (`real.rs` can, after an
//! approval). Names and states are read,
//! never settings, passwords or connection strings.
use super::{ledger, redact::redact, store::R, web, work, Assistant};
use serde_json::{json, Value};

/// A question to one provider: path in, status and answer out.
type Ask<'a> = &'a dyn Fn(&str) -> R<(u16, Value)>;
pub(super) struct House { pub id: &'static str, name: &'static str, pub home: &'static str, begins: &'static [&'static str] }
pub(super) const HOUSES: [House; 3] = [
    House { id: "render", name: "Render", home: "https://api.render.com/v1", begins: &["rnd_"] },
    // Neither has one fixed form of key, so only foreign ones are recognised.
    House { id: "vercel", name: "Vercel", home: "https://api.vercel.com", begins: &[] },
    House { id: "neon", name: "Neon", home: "https://console.neon.tech/api/v2", begins: &[] },
];
const FOREIGN: [&str; 10] = ["rnd_", "napi_", "sk-", "gsk_", "xai-", "AIza", "AQ.", "ghp_", "github_pat_", "vcp_"];
pub(super) fn house(id: &str) -> R<&'static House> { HOUSES.iter().find(|h| h.id == id).ok_or("HOSTING_UNSUPPORTED") }
fn shaped(h: &House, key: &str) -> bool {
    let own: &[&str] = match h.id { "render" => &["rnd_"], "neon" => &["napi_"], _ => &["vcp_"] };
    (20..=200).contains(&key.len()) && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && (h.begins.is_empty() || h.begins.iter().any(|b| key.starts_with(b))) && !FOREIGN.iter().any(|f| key.starts_with(f) && !own.contains(f))
}
fn word(s: &str) -> bool { !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') }
/// The answer, or why there is none. `None`: it does not exist there.
fn see(ask: Ask, path: &str) -> R<Option<Value>> {
    match ask(path)? { (200, v) => Ok(Some(v)), (401, _) => Err("HOSTED_KEY_REFUSED"), (403, _) => Err("HOSTED_NO_RIGHT"), (404 | 410, _) => Ok(None), (429, _) => Err("HOSTED_BUSY"), _ => Err("HOSTED_NOT_REACHABLE") }
}
fn there(ask: Ask, path: &str) -> R<Value> { see(ask, path)?.ok_or("HOSTED_GONE") }
fn short(v: &Value, max: usize) -> String { v.as_str().map(|s| redact(s.lines().next().unwrap_or("")).chars().take(max).collect()).unwrap_or_default() }
fn list(v: &Value) -> impl Iterator<Item = &Value> { v.as_array().into_iter().flatten() }
/// Whose key it is, as the provider says.
fn owner(h: &House, ask: Ask) -> R<String> {
    Ok(match h.id {
        "render" => short(&there(ask, "/owners?limit=1")?[0]["owner"]["name"], 80),
        "vercel" => { let v = there(ask, "/v2/user")?; short(&v["user"]["username"], 80) }
        _ => { let v = there(ask, "/auth")?; if v["auth_method"] == "api_key_org" { "organization".into() } else { short(&v["account_id"], 80) } }
    })
}
/// Everything the key can see: `{id,name,kind,team}`.
fn places(h: &House, ask: Ask) -> R<Vec<Value>> {
    let mut out = vec![];
    match h.id {
        "render" => {
            for (path, what) in [("/services?limit=100", "service"), ("/postgres?limit=100", "postgres")] {
                for x in list(&there(ask, path)?) { let s = &x[what]; out.push(json!({"id":s["id"],"name":short(&s["name"], 100),"kind":if what == "postgres" { "database" } else { s["type"].as_str().unwrap_or("web_service") },"team":""})) }
            }
        }
        "vercel" => {
            let teams = see(ask, "/v2/teams?limit=20")?.unwrap_or_default();
            for team in std::iter::once("").chain(list(&teams["teams"]).filter_map(|t| t["id"].as_str()).filter(|t| word(t))) {
                // A key can be limited to some teams.
                let found = match see(ask, &format!("/v10/projects?limit=100{}", of(team))) { Err("HOSTED_NO_RIGHT") => continue, other => other?.unwrap_or_default() };
                for p in list(if found.is_array() { &found } else { &found["projects"] }) { if !out.iter().any(|o: &Value| o["id"] == p["id"]) { out.push(json!({"id":p["id"],"name":short(&p["name"], 100),"kind":"site","team":team})) } }
            }
        }
        _ => {
            // A key of one organization cannot ask for the list of them and needs no name.
            let homes = match see(ask, "/users/me/organizations") { Ok(v) => v.unwrap_or_default(), Err("HOSTED_NO_RIGHT" | "HOSTED_NOT_REACHABLE") => Value::Null, Err(e) => return Err(e) };
            let homes: Vec<&str> = list(&homes["organizations"]).filter_map(|o| o["id"].as_str()).filter(|o| word(o)).collect();
            for org in if homes.is_empty() { vec![""] } else { homes } {
                let found = there(ask, &format!("/projects?limit=100{}", if org.is_empty() { String::new() } else { format!("&org_id={org}") }))?;
                for p in list(&found["projects"]) { out.push(json!({"id":p["id"],"name":short(&p["name"], 100),"kind":"database","team":org})) }
            }
        }
    }
    out.retain(|x| x["id"].as_str().is_some_and(word));
    Ok(out)
}
fn source(v: &Value) -> String { v.as_str().and_then(super::engine::github).map(|(o, n)| format!("{o}/{n}")).unwrap_or_default() }
fn of(team: &str) -> String { if team.is_empty() { String::new() } else { format!("&teamId={team}") } }
fn step(id: &Value, state: &str, revision: &Value, words: String, at: &Value) -> Value { json!({"id":id,"state":state,"revision":revision.as_str().map(|r| r.chars().take(12).collect::<String>()),"words":words,"at":at}) }
/// State and latest releases of one place, in one common form.
pub(super) fn look(h: &House, id: &str, team: &str, ask: Ask) -> R<Value> {
    if !word(id) || !team.is_empty() && !word(team) { return Err("HOSTING_TARGET_REJECTED") }
    Ok(match h.id {
        "render" if id.starts_with("dpg-") => {
            let v = there(ask, &format!("/postgres/{id}"))?;
            json!({"state":if v["status"] == "available" { "running" } else if v["suspended"] == "suspended" { "stopped" } else { "building" },"address":"","branch":Value::Null,"facts":{"plan":v["plan"],"version":v["version"],"ends":v["expiresAt"]},"steps":[]})
        }
        "render" => {
            let v = there(ask, &format!("/services/{id}"))?;
            let steps: Vec<Value> = list(&there(ask, &format!("/services/{id}/deploys?limit=8"))?).map(|x| { let d = &x["deploy"]; step(&d["id"], match d["status"].as_str() { Some("live") => "live", Some("deactivated") => "replaced", Some(s) if s.ends_with("_failed") || s == "canceled" => "failed", _ => "building" }, &d["commit"]["id"], short(&d["commit"]["message"], 120), &d["createdAt"]) }).collect();
            json!({"state":if v["suspended"] == "suspended" { "stopped" } else { "running" },"address":v["serviceDetails"]["url"].as_str().unwrap_or(""),"branch":v["branch"],"to":{"repo":source(&v["repo"])},"facts":{"plan":v["serviceDetails"]["plan"],"by_itself":v["autoDeploy"] == "yes"},"steps":steps})
        }
        "vercel" => {
            let v = there(ask, &format!("/v9/projects/{id}?x=1{}", of(team)))?;
            // After going back, the newest version for everyone is not the one that is online.
            let named = v["targets"]["production"]["id"].as_str();
            let mut live = false;
            let steps: Vec<Value> = list(&there(ask, &format!("/v7/deployments?projectId={id}&limit=8{}", of(team)))?["deployments"]).map(|d| {
                let state = match d["readyState"].as_str().or(d["state"].as_str()) { Some("READY") if d["target"] == "production" && !live && named.is_none_or(|n| d["uid"] == n || d["id"] == n) => { live = true; "live" } Some("READY") if d["target"] == "production" => "replaced", Some("READY") => "ready", Some("ERROR" | "CANCELED" | "BLOCKED" | "DELETED") => "failed", _ => "building" };
                step(if d["uid"].is_null() { &d["id"] } else { &d["uid"] }, state, &d["meta"]["githubCommitSha"], short(&d["meta"]["githubCommitMessage"], 120), if d["created"].is_null() { &d["createdAt"] } else { &d["created"] })
            }).collect();
            let site = v["targets"]["production"]["alias"][0].as_str().filter(|a| a.len() < 200 && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'));
            json!({"state":if v["paused"] == true { "stopped" } else { "running" },"address":site.map(|s| format!("https://{s}")).unwrap_or_default(),"branch":v["link"]["productionBranch"],"to":{"type":v["link"]["type"],"repo_id":v["link"]["repoId"],"repo":match (v["link"]["org"].as_str(), v["link"]["repo"].as_str()) { (Some(o), Some(r)) => format!("{o}/{r}"), _ => String::new() }},"facts":{"by_itself":!v["link"].is_null()},"steps":steps})
        }
        _ => {
            let v = there(ask, &format!("/projects/{id}"))?;
            let v = &v["project"];
            let branches = there(ask, &format!("/projects/{id}/branches?limit=100"))?;
            let main = list(&branches["branches"]).find(|b| b["default"] == true).cloned().unwrap_or_default();
            let steps: Vec<Value> = list(&there(ask, &format!("/projects/{id}/operations?limit=8"))?["operations"]).map(|o| step(&o["id"], match o["status"].as_str() { Some("finished" | "skipped") => "ready", Some("failed" | "error" | "cancelled") => "failed", _ => "building" }, &Value::Null, short(&o["action"], 60).replace('_', " "), &o["created_at"])).collect();
            json!({"state":if main["current_state"] == "ready" { "running" } else { "building" },"address":"","branch":main["name"],"to":{"branch_id":main["id"]},"facts":{"version":v["pg_version"],"size":main["logical_size"],"branches":list(&branches["branches"]).count()},"steps":steps})
        }
    })
}

impl Assistant {
    pub(super) fn hosted_key(&self, h: &House) -> R<String> { self.keys().secret(&slot(h.id), None).ok_or("HOSTED_KEY_MISSING") }
    pub(super) fn hosted_ask(&self, h: &'static House) -> R<impl Fn(&str) -> R<(u16, Value)>> {
        let key = self.keys().secret(&slot(h.id), None).ok_or("HOSTED_KEY_MISSING")?;
        Ok(move |path: &str| web::looked(h.home, path, &key))
    }
    pub(super) fn hosted(&self, project: &str) -> R<Value> {
        let all = self.keys().all();
        let chosen = work::data(&*self.inner.db()?, project, "hosted")?;
        Ok(json!({"accounts":HOUSES.iter().map(|h| json!({"id":h.id,"name":h.name,"who":all[slot(h.id)]["user"]})).collect::<Vec<_>>(),"chosen":chosen["list"].as_array().cloned().unwrap_or_default()}))
    }
    pub(super) fn hosted_connect(&self, id: &str, key: &str) -> R<Value> { let (h, key) = (house(id)?, key.trim()); self.hosted_connect_by(h, key, &|path| web::looked(h.home, path, key)) }
    fn hosted_connect_by(&self, h: &'static House, key: &str, ask: Ask) -> R<Value> {
        (self.inner.fence)()?;
        if !shaped(h, key) { return Err("HOSTED_KEY_SHAPE") }
        let who = owner(h, ask)?;
        (self.inner.fence)()?;
        self.keys().set_secret(&slot(h.id), Some(if who.is_empty() { h.name } else { &who }), key)?;
        ledger::add(&self.inner, &*self.inner.db()?, "hosting", &format!("Connected {} for looking", h.name), "")?;
        Ok(Value::Null)
    }
    pub(super) fn hosted_disconnect(&self, id: &str) -> R<Value> {
        let h = house(id)?;
        self.keys().forget(&slot(h.id))?;
        ledger::add(&self.inner, &*self.inner.db()?, "hosting", &format!("Disconnected {}", h.name), "")?;
        Ok(Value::Null)
    }
    pub(super) fn hosted_places(&self, id: &str) -> R<Value> { (self.inner.fence)()?; let h = house(id)?; Ok(places(h, &self.hosted_ask(h)?)?.into()) }
    pub(super) fn hosted_look(&self, id: &str, place: &str, team: &str) -> R<Value> { (self.inner.fence)()?; let h = house(id)?; look(h, place, team, &self.hosted_ask(h)?) }
    /// Which places belong to this project; only their names are kept.
    pub(super) fn hosted_choose(&self, project: &str, wanted: &[Value]) -> R<Value> {
        let fine = |x: &Value| house(x["provider"].as_str().unwrap_or("")).is_ok() && x["id"].as_str().is_some_and(word) && x["team"].as_str().is_some_and(|t| t.is_empty() || word(t)) && x["name"].as_str().is_some_and(|n| n.chars().count() <= 100) && x["kind"].as_str().is_some_and(word);
        if wanted.len() > 20 || !wanted.iter().all(fine) { return Err("HOSTING_TARGET_REJECTED") }
        let db = self.inner.db()?;
        let old = work::data(&db, project, "hosted")?;
        // What the owner allowed for a place stays; a new place starts without it.
        let may = |x: &Value| old["list"].as_array().into_iter().flatten().any(|o| o["provider"] == x["provider"] && o["id"] == x["id"] && o["change"] == true);
        let list: Vec<Value> = wanted.iter().map(|x| { let mut v = json!({"provider":x["provider"],"id":x["id"],"team":x["team"],"name":x["name"],"kind":x["kind"]}); if may(x) { v["change"] = true.into() } v }).collect();
        work::put(&db, project, "hosted", &json!({"list":list,"every":old["every"].as_i64().unwrap_or(0)}))?;
        Ok(Value::Null)
    }
}
fn slot(id: &str) -> String { format!("host:{id}") }

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::sync::Mutex;
    fn made(begin: &str) -> String { format!("{begin}{}", "a1B2".repeat(8)) }
    fn answers(path: &str) -> R<(u16, Value)> {
        Ok((200, match path {
            "/owners?limit=1" => json!([{"owner":{"id":"tea-1","name":"Tea team"}}]),
            "/services?limit=100" => json!([{"service":{"id":"srv-1","name":"shop","type":"web_service"},"cursor":"x"}]),
            "/postgres?limit=100" => json!([{"postgres":{"id":"dpg-1","name":"orders"}}]),
            "/services/srv-1" => json!({"id":"srv-1","suspended":"not_suspended","branch":"main","autoDeploy":"yes","serviceDetails":{"url":"https://shop.onrender.com","plan":"starter"}}),
            "/services/srv-1/deploys?limit=8" => json!([{"deploy":{"id":"dep-2","status":"build_failed","commit":{"id":"0123456789abcdef","message":"Add cart\npassword=\"hunter2hunter2\""},"createdAt":"2026-12-01T10:00:00Z"}},{"deploy":{"id":"dep-1","status":"live","commit":{"id":"ff","message":"Start"},"createdAt":"2026-11-01T10:00:00Z"}}]),
            "/postgres/dpg-1" => json!({"status":"available","suspended":"not_suspended","plan":"free","version":"18","expiresAt":"2027-01-01T00:00:00Z"}),
            "/v2/user" => json!({"user":{"username":"sam","email":"sam@shop.example"}}),
            "/v2/teams?limit=20" => json!({"teams":[{"id":"team_a"},{"id":"team_b"}]}),
            "/v10/projects?limit=100" => json!({"projects":[{"id":"prj_1","name":"site"}]}),
            "/v10/projects?limit=100&teamId=team_a" => json!({"projects":[{"id":"prj_1","name":"site"},{"id":"prj_2","name":"blog"}]}),
            "/v10/projects?limit=100&teamId=team_b" => return Ok((403, Value::Null)),
            "/v9/projects/prj_2?x=1&teamId=team_a" => json!({"id":"prj_2","link":{"productionBranch":"main"},"targets":{"production":{"alias":["blog.vercel.app"]}},"env":[{"value":"secret"}]}),
            "/v7/deployments?projectId=prj_2&limit=8&teamId=team_a" => json!({"deployments":[{"uid":"d3","readyState":"READY","target":null,"created":3},{"uid":"d2","readyState":"READY","target":"production","created":2,"meta":{"githubCommitSha":"abc"}},{"uid":"d1","readyState":"READY","target":"production","created":1}]}),
            "/auth" => json!({"account_id":"user-1","auth_method":"api_key_user"}),
            "/users/me/organizations" => json!({"organizations":[{"id":"org-1"}]}),
            "/projects?limit=100&org_id=org-1" => json!({"projects":[{"id":"calm-sea-1","name":"orders"}]}),
            "/projects/calm-sea-1" => json!({"project":{"id":"calm-sea-1","pg_version":18}}),
            "/projects/calm-sea-1/branches?limit=100" => json!({"branches":[{"id":"br-1","name":"main","default":true,"current_state":"ready","logical_size":1024},{"id":"br-2","name":"test"}]}),
            "/projects/calm-sea-1/operations?limit=8" => json!({"operations":[{"id":"o1","action":"start_compute","status":"finished","created_at":"2026-12-01T10:00:00Z"}]}),
            other => panic!("asked for {other}"),
        }))
    }
    #[test]
    fn real_places_are_read_in_the_form_of_each_provider() {
        let see = |h: &str, id: &str, team: &str| look(house(h).unwrap(), id, team, &answers).unwrap();
        assert_eq!(places(house("render").unwrap(), &answers).unwrap().iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>(), ["shop", "orders"]);
        let shop = see("render", "srv-1", "");
        assert_eq!((shop["state"].clone(), shop["address"].clone(), shop["steps"][0]["state"].clone(), shop["steps"][0]["words"].clone(), shop["steps"][1]["state"].clone()), (json!("running"), json!("https://shop.onrender.com"), json!("failed"), json!("Add cart"), json!("live")));
        assert_eq!(see("render", "dpg-1", "")["facts"]["ends"], "2027-01-01T00:00:00Z");
        // One team refuses this key; the others are still shown, and nothing twice.
        assert_eq!(places(house("vercel").unwrap(), &answers).unwrap().iter().map(|p| (p["id"].as_str().unwrap().to_owned(), p["team"].as_str().unwrap().to_owned())).collect::<Vec<_>>(), [("prj_1".into(), "".into()), ("prj_2".into(), "team_a".into())]);
        let blog = see("vercel", "prj_2", "team_a");
        assert_eq!(blog["steps"].as_array().unwrap().iter().map(|s| s["state"].as_str().unwrap()).collect::<Vec<_>>(), ["ready", "live", "replaced"]);
        assert!(!blog.to_string().contains("secret"), "settings are never passed on");
        assert_eq!(places(house("neon").unwrap(), &answers).unwrap()[0]["team"], "org-1");
        let db = see("neon", "calm-sea-1", "org-1");
        assert_eq!((db["branch"].clone(), db["facts"]["branches"].clone(), db["steps"][0]["words"].clone()), (json!("main"), json!(2), json!("start compute")));
        for bad in ["", "a/b", "a?b", "../x"] { assert_eq!(look(house("neon").unwrap(), bad, "", &|_| panic!("asked")), Err("HOSTING_TARGET_REJECTED")) }
        for (code, why) in [(401, "HOSTED_KEY_REFUSED"), (403, "HOSTED_NO_RIGHT"), (404, "HOSTED_GONE"), (429, "HOSTED_BUSY"), (500, "HOSTED_NOT_REACHABLE")] { assert_eq!(look(house("render").unwrap(), "srv-1", "", &|_| Ok((code, Value::Null))), Err(why)) }
    }
    #[test]
    fn a_hosting_key_is_checked_kept_apart_and_goes_only_to_its_own_provider() {
        let b = Bench::new();
        let render = house("render").unwrap();
        for wrong in [String::new(), made("napi_"), made("sk-"), "rnd_ab cd".into()] { assert_eq!(b.a.hosted_connect_by(render, &wrong, &|_| panic!("asked")), Err("HOSTED_KEY_SHAPE")) }
        assert_eq!(b.a.hosted_connect_by(house("vercel").unwrap(), &made("rnd_"), &|_| panic!("asked")), Err("HOSTED_KEY_SHAPE"));
        assert_eq!(b.a.hosted_connect_by(render, &made("rnd_"), &|_| Ok((401, Value::Null))), Err("HOSTED_KEY_REFUSED"));
        let asked = Mutex::new(vec![]);
        b.a.hosted_connect_by(render, &made("rnd_"), &|p| { asked.lock().unwrap().push(p.to_owned()); answers(p) }).unwrap();
        assert_eq!(*asked.lock().unwrap(), ["/owners?limit=1"]);
        let shown = b.call(json!({"op":"work","request":{"do":"hosted","project_id":b.project}})).unwrap();
        assert_eq!((shown["accounts"][0]["who"].clone(), shown["accounts"][1]["who"].clone()), (json!("Tea team"), Value::Null));
        assert!(!shown.to_string().contains(&made("rnd_")));
        for (home, path) in [("https://example.com", "/x"), ("https://api.render.com/v1", "x"), ("https://api.render.com/v1", "/../x"), ("https://api.render.com/v1", "/a b")] { assert_eq!(web::looked(home, path, &made("rnd_")), Err("WEB_ADDRESS_REJECTED")) }
        let shop = json!({"provider":"render","id":"srv-1","team":"","name":"shop","kind":"web_service","key":"x"});
        b.call(json!({"op":"work","request":{"do":"hosted_choose","project_id":b.project,"list":[shop]}})).unwrap();
        assert_eq!(b.a.hosted(&b.project).unwrap()["chosen"], json!([{"provider":"render","id":"srv-1","team":"","name":"shop","kind":"web_service"}]));
        assert_eq!(b.call(json!({"op":"work","request":{"do":"hosted_choose","project_id":b.project,"list":[{"provider":"render","id":"a/b","team":"","name":"x","kind":"site"}]}})), Err("HOSTING_TARGET_REJECTED"));
        // The emergency stop also ends looking.
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.hosted_look("render", "srv-1", "").is_err());
        b.a.hosted_disconnect("render").unwrap();
        assert_eq!(b.a.hosted(&b.project).unwrap()["accounts"][0]["who"], Value::Null);
    }
    /// Made-up keys must be refused, by the providers themselves.
    #[test]
    #[ignore = "needs a direct way to the internet"]
    fn real_doors_answer_for_each_hosting_provider() {
        for (id, begin) in [("render", "rnd_"), ("vercel", "vcp_"), ("neon", "napi_")] { let r = Bench::new().a.hosted_connect(id, &made(begin)); assert!(matches!(r, Err("HOSTED_KEY_REFUSED" | "HOSTED_NO_RIGHT")), "{id}: {r:?}") }
    }
}
