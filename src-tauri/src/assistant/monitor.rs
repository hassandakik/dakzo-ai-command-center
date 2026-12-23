//! Compares the things DAKZO depends on with how they were an hour before:
//! local models, connected hosting, whether releases answer, known problems of
//! the projects and saved tests. It only reads what the owner connected and
//! what is already recorded; nothing new goes online for it. What may be
//! repaired is repaired by the module that has the permission; here it is only
//! said what was done or what waits for the owner.
use super::{hosting, releases, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const HOUR: i64 = 3_600_000;
type Picture = BTreeMap<String, Value>;
struct Event { kind: &'static str, level: &'static str, what: String, detail: String, project: Option<String> }

fn text(v: &Value) -> String { match v { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() } }
fn on(db: &Connection) -> bool { store::setting(db, "monitor").as_deref() != Some("0") }

impl Assistant {
    /// Everything as it is now. A source that does not answer keeps its old
    /// values: silence is not a change of what it would say.
    fn picture(&self, old: &Picture) -> R<Picture> {
        let mut now = Picture::new();
        let keep = |now: &mut Picture, prefix: &str| for (k, v) in old.iter().filter(|(k, _)| k.starts_with(prefix)) { now.insert(k.clone(), v.clone()); };
        match self.inner.models() {
            Ok(all) => { now.insert("engine".into(), json!({"v":"up"})); for m in all { now.insert(format!("model/{}", m.name), json!({"v":format!("{} {}", m.size, m.modified_at),"name":m.name})); } }
            Err(_) => { now.insert("engine".into(), json!({"v":"down"})); keep(&mut now, "model/") }
        }
        let db = self.inner.db()?;
        for row in store::rows(&db, "SELECT t.id,t.name,t.project_id FROM service_targets t JOIN projects p ON p.id=t.project_id WHERE p.archived=0", &[])? {
            let (id, name) = (text(&row["id"]), text(&row["name"]));
            let t = hosting::target(&db, &id)?;
            let base = |v: Value| json!({"v":v,"name":name,"project":row["project_id"],"target":id});
            let can = hosting::adapter(&t.provider)?.can();
            let read = |op| hosting::run(hosting::adapter(&t.provider)?, &super::practice::Providers(&db), &t, &self.keys().read(&t)?, &op);
            match read(hosting::Operation::Status) {
                Ok(s) => { let f = &s["facts"]; now.insert(format!("provider/{id}"), base(json!({"state":s["state"],"branch":f["branch"],"auto_deploy":f["auto_deploy"],"environment":f["environment"],"version":f["version"]}))); }
                Err(_) => keep(&mut now, &format!("provider/{id}")),
            }
            if !can.contains(&"releases") { continue }
            // The live release there against the one recorded here.
            let ours = store::rows(&db, "SELECT external_id,health FROM releases WHERE target_id=?1 AND status='live' ORDER BY created_ms DESC,rowid DESC LIMIT 1", &[&id])?.pop();
            if let (Some(ours), Ok(list)) = (ours, read(hosting::Operation::Releases)) {
                let live = list.as_array().into_iter().flatten().find(|r| r["status"] == "live").map_or(Value::Null, |r| r["id"].clone());
                now.insert(format!("outside/{id}"), base(json!(live != ours["external_id"])));
                now.insert(format!("health/{id}"), base(json!(if releases::healthy(&db, &t)? { "healthy" } else { "unhealthy" })));
            }
        }
        for r in store::rows(&db, "SELECT c.project_id,c.findings,c.ignored,p.name FROM checks c JOIN projects p ON p.id=c.project_id WHERE p.archived=0", &[])? {
            let list = |k: &str| r[k].as_str().and_then(|t| serde_json::from_str::<Vec<Value>>(t).ok()).unwrap_or_default();
            let put = list("ignored");
            for f in list("findings").iter().filter(|f| ["high", "critical"].contains(&f["level"].as_str().unwrap_or("")) && !put.contains(&f["key"])) {
                now.insert(format!("problem/{}/{}", text(&r["project_id"]), text(&f["key"])), json!({"v":f["level"],"name":format!("{}: {}", text(&f["path"]), super::files::clip(&text(&f["note"]), 160)),"kind":f["kind"],"project":r["project_id"]}));
            }
        }
        for r in store::rows(&db, "SELECT s.id,s.name,s.project_id,(SELECT state FROM records x WHERE x.kind='suite_run' AND x.name=s.id ORDER BY x.created_ms DESC,x.rowid DESC LIMIT 1) AS state FROM records s WHERE s.kind='suite'", &[])? {
            if r["state"].is_string() { now.insert(format!("test/{}", text(&r["id"])), json!({"v":r["state"],"name":r["name"],"project":r["project_id"]})); }
        }
        Ok(now)
    }
    /// What the difference means. DAKZO's own changes to a place are no news.
    fn differences(db: &Connection, old: &Picture, now: &Picture, since: i64) -> R<Vec<Event>> {
        let mut out = Vec::new();
        let default = store::setting(db, "default_model").unwrap_or_default();
        let used = |name: &str| -> R<bool> { Ok(name == default || !store::rows(db, "SELECT id FROM conversations WHERE model=?1 AND archived=0 LIMIT 1", &[&name])?.is_empty()) };
        let mut add = |kind, level, v: &Value, detail: String| out.push(Event { kind, level, what: text(&v["name"]), detail, project: v["project"].as_str().map(str::to_owned) });
        for (k, v) in now {
            let (group, was) = (k.split('/').next().unwrap_or(""), old.get(k));
            if was.is_some_and(|w| w["v"] == v["v"]) { continue }
            match (group, was) {
                ("engine", Some(_)) => { let up = v["v"] == "up"; add(if up { "engine_up" } else { "engine_down" }, if up { "info" } else { "warning" }, &json!({"name":"Ollama"}), String::new()) }
                ("model", None) => add("model_new", "info", v, String::new()),
                ("model", Some(_)) => add("model_changed", if used(&text(&v["name"]))? { "warning" } else { "info" }, v, String::new()),
                ("provider", Some(w)) => {
                    let own = !store::rows(db, "SELECT id FROM service_actions WHERE subject=?1 AND ended_ms>=?2", &[&v["target"].as_str(), &since])?.is_empty();
                    let parts: Vec<String> = v["v"].as_object().into_iter().flatten().filter(|(k, x)| w["v"][k.as_str()] != **x).map(|(k, x)| format!("{k}: {} → {}", text(&w["v"][k.as_str()]), text(x))).collect();
                    if !own && !parts.is_empty() { add("provider_changed", "warning", v, parts.join(", ")) }
                }
                ("outside", _) if v["v"] == true => add("release_outside", "warning", v, String::new()),
                ("health", w) if v["v"] == "unhealthy" || w.is_some() => add(if v["v"] == "healthy" { "health_back" } else { "health_lost" }, if v["v"] == "healthy" { "info" } else { "error" }, v, String::new()),
                ("problem", _) => add("problem_new", if v["v"] == "critical" { "error" } else { "warning" }, v, text(&v["kind"])),
                ("test", w) if v["v"] == "failed" || w.is_some() => add(if v["v"] == "passed" { "test_repaired" } else { "test_broken" }, if v["v"] == "passed" { "info" } else { "error" }, v, String::new()),
                _ => {}
            }
        }
        for (k, v) in old.iter().filter(|(k, _)| !now.contains_key(*k)) {
            if k.starts_with("model/") { add("model_gone", if used(&text(&v["name"]))? { "error" } else { "info" }, v, String::new()) }
            if k.starts_with("problem/") { add("problem_gone", "info", v, String::new()) }
        }
        Ok(out)
    }
    /// What was already done about it, or what waits for the owner.
    fn answer(&self, db: &Connection, e: &Event, target: Option<&str>) -> R<&'static str> {
        Ok(match e.kind {
            "health_lost" => match store::rows(db, "SELECT status FROM service_actions WHERE kind='rollback' AND subject=?1 ORDER BY created_ms DESC,rowid DESC LIMIT 1", &[&target])?.pop().as_ref().and_then(|a| a["status"].as_str()) { Some("done") => "rolled_back", Some("pending") => "rollback_waits", _ => "look_hosting" },
            "provider_changed" | "release_outside" => "look_hosting",
            "problem_new" if !store::rows(db, "SELECT id FROM records WHERE kind='proposal' AND project_id=?1 AND state='open'", &[&e.project])?.is_empty() => "proposal_waits",
            "problem_new" => "look_project",
            "test_broken" => "look_tests",
            "model_gone" | "model_changed" if e.level != "info" => "choose_model",
            _ => "none",
        })
    }
    /// One comparison. The first one only remembers.
    pub(super) fn look_around(&self) -> R<usize> {
        let (old, since): (Option<Picture>, i64) = { let db = self.inner.db()?; let v: Value = store::setting(&db, "monitor_seen").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default(); (serde_json::from_value(v["all"].clone()).ok(), v["ms"].as_i64().unwrap_or(0)) };
        let begun = store::now_ms();
        let now = self.picture(old.as_ref().unwrap_or(&Picture::new()))?;
        // Release problems go to the module that may take a release back.
        let _ = self.watch_releases();
        let db = self.inner.db()?;
        let events = match &old { Some(o) => Self::differences(&db, o, &now, since)?, None => vec![] };
        let mut serious = Vec::new();
        for e in &events {
            let target = now.iter().find(|(k, v)| k.starts_with("health/") && v["name"] == e.what.as_str() && v["project"].as_str() == e.project.as_deref()).and_then(|(_, v)| v["target"].as_str());
            let answer = self.answer(&db, e, target)?;
            store::exec(&db, "INSERT INTO records VALUES(?1,?2,NULL,'change',?3,?4,?5,?6,?6)", &[&store::id(), &e.project, &e.kind, &e.level, &json!({"what":e.what,"detail":e.detail,"answer":answer}).to_string(), &begun])?;
            // Lost health and new problems are announced where they are found.
            if e.level != "info" && !["health_lost", "problem_new"].contains(&e.kind) { serious.push(e.what.clone()) }
        }
        store::exec(&db, "DELETE FROM records WHERE kind='change' AND id NOT IN(SELECT id FROM records WHERE kind='change' ORDER BY created_ms DESC,rowid DESC LIMIT 300)", &[])?;
        store::exec(&db, "INSERT INTO settings VALUES('monitor_seen',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&json!({"ms":begun,"all":now}).to_string()])?;
        if !serious.is_empty() { serious.dedup(); store::notify(&db, "warning", "Something DAKZO depends on changed", &super::files::clip(&serious.join(", "), 300), None)? }
        drop(db);
        if !events.is_empty() { (self.inner.emit)(json!({"type":"changed","conversation_id":null})) }
        Ok(events.len())
    }
    pub(super) fn watch_around(&self, now: i64) -> R<usize> {
        let due = { let db = self.inner.db()?; on(&db) && store::setting(&db, "monitor_seen").and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_none_or(|v| v["ms"].as_i64().is_none_or(|m| now - m >= HOUR || m > now)) };
        if due { self.look_around() } else { Ok(0) }
    }
    pub(super) fn monitor(&self) -> R<Value> {
        let db = self.inner.db()?;
        let seen: Value = store::setting(&db, "monitor_seen").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let count = |p: &str| seen["all"].as_object().map_or(0, |a| a.keys().filter(|k| k.starts_with(p)).count());
        let mut all = store::rows(&db, "SELECT r.id,r.name AS kind,r.state AS level,r.data,r.created_ms,p.name AS project,r.project_id FROM records r LEFT JOIN projects p ON p.id=r.project_id WHERE r.kind='change' ORDER BY r.created_ms DESC,r.rowid DESC LIMIT 50", &[])?;
        for r in &mut all { super::work::unpack(r, "data") }
        Ok(json!({"on":on(&db),"looked_ms":seen["ms"],"watched":{"models":count("model/"),"places":count("provider/"),"problems":count("problem/"),"tests":count("test/")},"changes":all}))
    }
    pub(super) fn save_monitor(&self, on: bool) -> R<Value> {
        store::exec(&*self.inner.db()?, "INSERT INTO settings VALUES('monitor',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&if on { "1" } else { "0" }])?;
        self.monitor()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn changed_health_provider_security_and_tests_are_noticed_once_and_answered_within_the_permission() {
        let b = Bench::new();
        let id = b.target("tea-team/srv-shop", "staging");
        b.deploy(&id, "v1", json!({})).unwrap();
        b.deploy(&id, "v2", json!({})).unwrap();
        let findings = |all: Value| b.sql(&format!("INSERT INTO checks(project_id,findings) VALUES('{0}','{1}') ON CONFLICT(project_id) DO UPDATE SET findings='{1}'", b.project, all));
        findings(json!([]));
        b.sql(&format!("INSERT INTO records VALUES('s','{0}',NULL,'suite','Shop','','{{}}',1,1); INSERT INTO records VALUES('r1','{0}',NULL,'suite_run','s','passed','{{}}',1,1)", b.project));
        assert_eq!((b.a.look_around(), b.a.look_around()), (Ok(0), Ok(0)), "the first look only remembers");
        // Seeded: the release stops answering, the provider's switch is moved
        // there, a weakness is found and a saved test breaks.
        b.ask(json!({"do":"practice_fault","id":id,"fault":"broken_now"})).unwrap();
        super::super::practice::auto_deploy(&b.a.inner.db().unwrap(), "render", "tea-team/srv-shop", true).unwrap();
        findings(json!([{"kind":"vulnerable","level":"critical","path":"list 1.0.0","note":"G-1","key":"k"}]));
        b.sql(&format!("INSERT INTO records VALUES('r2','{}',NULL,'suite_run','s','failed','{{}}',2,2)", b.project));
        std::thread::sleep(std::time::Duration::from_millis(5));
        b.sql("UPDATE service_actions SET ended_ms=1");
        assert_eq!(b.a.look_around(), Ok(4));
        assert_eq!(b.a.look_around(), Ok(0), "each change once");
        let m = b.a.monitor().unwrap();
        let of = |kind: &str| m["changes"].as_array().unwrap().iter().find(|c| c["kind"] == kind).cloned().unwrap_or_else(|| panic!("{kind}: {m}"));
        assert_eq!(of("health_lost")["data"]["answer"], "rollback_waits", "going back waits for the owner");
        assert!(of("provider_changed")["data"]["detail"].as_str().unwrap().contains("auto_deploy"));
        assert_eq!((of("problem_new")["level"].clone(), of("test_broken")["data"]["what"].clone()), (json!("error"), json!("Shop")));
        // Everything repaired: noticed as well.
        b.ask(json!({"do":"practice_fault","id":id,"fault":""})).unwrap();
        findings(json!([]));
        b.sql(&format!("INSERT INTO records VALUES('r3','{}',NULL,'suite_run','s','passed','{{}}',3,3)", b.project));
        assert_eq!(b.a.look_around(), Ok(3));
        b.a.save_monitor(false).unwrap();
        assert_eq!(b.a.watch_around(store::now_ms() + 2 * HOUR), Ok(0), "switched off");
    }
    #[test]
    fn a_missing_model_matters_only_where_it_is_used() {
        let b = Bench::new();
        b.sql("INSERT INTO settings VALUES('default_model','a:1')");
        let p = |all: &[(&str, &str)]| all.iter().map(|(k, v)| (format!("model/{k}"), json!({"v":v,"name":k}))).collect::<Picture>();
        let db = b.a.inner.db().unwrap();
        let mut seen: Vec<_> = Assistant::differences(&db, &p(&[("a:1", "1"), ("b:1", "1"), ("c:1", "1")]), &p(&[("c:1", "2"), ("d:1", "1")]), 0).unwrap().iter().map(|e| (e.what.clone(), e.kind, e.level)).collect();
        seen.sort();
        assert_eq!(seen, [("a:1".into(), "model_gone", "error"), ("b:1".into(), "model_gone", "info"), ("c:1".into(), "model_changed", "info"), ("d:1".into(), "model_new", "info")]);
    }
}
