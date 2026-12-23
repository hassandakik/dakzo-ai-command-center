//! Reports about roadmaps at the points the owner chose: after a number of
//! finished steps, at the end, or when a roadmap cannot go on. A report counts
//! only what is recorded for each step; a step without a recorded change or
//! test is shown as exactly that. Roadmaps are only read here.
use super::{files, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const KEY: &str = "milestones";
const SEEN: &str = "milestones_seen";
const PARTS: [&str; 5] = ["steps", "changes", "tests", "blockers", "next"];
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config { pub on: bool, pub every: usize, pub finished: bool, pub blocked: bool, pub parts: Vec<String>, #[serde(default)] pub projects: Vec<String> }
impl Default for Config { fn default() -> Self { Config { on: false, every: 3, finished: true, blocked: true, parts: PARTS.map(String::from).to_vec(), projects: vec![] } } }

fn config(db: &Connection) -> Config { store::setting(db, KEY).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn keep(db: &Connection, key: &str, v: &impl Serialize) -> R<()> { store::exec(db, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key, &json!(v).to_string()]).map(|_| ()) }
#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Seen { done: usize, status: String }
fn state(db: &Connection) -> R<Vec<(String, String, Option<String>, Seen, usize)>> {
    Ok(store::rows(db, "SELECT g.id,g.title,g.project_id,g.status,COUNT(s.id) AS total,COALESCE(SUM(s.status='done'),0) AS done FROM goals g LEFT JOIN goal_steps s ON s.goal_id=g.id GROUP BY g.id", &[])?.into_iter().map(|g| {
        let t = |k: &str| g[k].as_str().unwrap_or("").to_owned();
        (t("id"), t("title"), g["project_id"].as_str().map(str::to_owned), Seen { done: g["done"].as_u64().unwrap_or(0) as usize, status: t("status") }, g["total"].as_u64().unwrap_or(0) as usize)
    }).collect())
}
/// What is recorded for one step, from its own run.
fn evidence(db: &Connection, step: &Value) -> R<Value> {
    let run = step["run_id"].as_str();
    let paths: Vec<Value> = store::rows(db, "SELECT DISTINCT path FROM edits WHERE run_id=?1 AND state='applied' ORDER BY path LIMIT 50", &[&run])?.into_iter().map(|r| r["path"].clone()).collect();
    let commits: Vec<Value> = store::rows(db, "SELECT result FROM activities WHERE run_id=?1 AND kind='git' AND status='done' AND title LIKE 'Committing to %' ORDER BY id", &[&run])?.into_iter().map(|r| r["result"].clone()).collect();
    // The recorded result decides, not that the test ran to its end.
    let tests: Vec<Value> = store::rows(db, "SELECT kind,title,status,result,error FROM activities WHERE run_id=?1 AND kind IN('browser','test') ORDER BY id LIMIT 50", &[&run])?.iter().filter_map(|a| super::proof::outcome(a).map(|ok| json!({"title":a["title"],"status":if ok { "done" } else { "failed" },"error":a["error"]}))).collect();
    let end = store::rows(db, "SELECT status,ended_ms FROM runs WHERE id=?1", &[&run])?.pop().unwrap_or(Value::Null);
    Ok(json!({"title":step["title"],"status":step["status"],"error":step["error"],"conversation_id":step["conversation_id"],"run":end["status"],"ended_ms":end["ended_ms"],"files":paths,"commits":commits,"tests":tests}))
}
fn report(db: &Connection, goal: &str, why: &str, before: usize, parts: &[String]) -> R<Value> {
    let g = store::row(db, "SELECT g.title,g.status,p.name AS project FROM goals g LEFT JOIN projects p ON p.id=g.project_id WHERE g.id=?1", &[&goal])?;
    let steps = store::rows(db, "SELECT id,title,status,error,conversation_id,run_id,position FROM goal_steps WHERE goal_id=?1 ORDER BY position", &[&goal])?;
    let all: Vec<Value> = steps.iter().map(|s| evidence(db, s)).collect::<R<_>>()?;
    let of = |status: &str| all.iter().filter(|s| s["status"] == status).cloned().collect::<Vec<_>>();
    let has = |p: &str| parts.iter().any(|x| x == p);
    let mut out = json!({"goal_id":goal,"title":g["title"],"project":g["project"],"why":why,"status":g["status"],"done":of("done").len(),"before":before,"total":all.len(),"parts":parts});
    if has("steps") || has("changes") || has("tests") {
        out["steps"] = of("done").into_iter().map(|mut s| { if !has("changes") { s["files"] = Value::Null; s["commits"] = Value::Null } if !has("tests") { s["tests"] = Value::Null } s }).collect();
    }
    if has("blockers") { out["blockers"] = all.iter().filter(|s| s["status"] == "failed").map(|s| json!({"title":s["title"],"error":s["error"],"conversation_id":s["conversation_id"]})).collect() }
    if has("next") { out["next"] = all.iter().filter(|s| s["status"] == "pending" || s["status"] == "running").map(|s| s["title"].clone()).take(10).collect() }
    Ok(out)
}
impl Assistant {
    pub(super) fn milestones(&self) -> R<Value> {
        let db = self.inner.db()?;
        let mut all = store::rows(&db, "SELECT id,name,state,data,created_ms FROM records WHERE kind='milestone' ORDER BY created_ms DESC,rowid DESC LIMIT 50", &[])?;
        for r in &mut all { super::work::unpack(r, "data") }
        Ok(json!({"config":config(&db),"reports":all}))
    }
    pub(super) fn save_milestones(&self, c: Config) -> R<Value> {
        if c.every > 50 || c.parts.is_empty() || c.parts.iter().any(|p| !PARTS.contains(&p.as_str())) || c.projects.len() > 200 { return Err("MILESTONES_REJECTED") }
        {
            let db = self.inner.db()?;
            // Switching on starts from today's state: nothing old is reported as new.
            if c.on && !config(&db).on { keep(&db, SEEN, &state(&db)?.into_iter().map(|(id, _, _, s, _)| (id, s)).collect::<BTreeMap<_, _>>())? }
            keep(&db, KEY, &c)?;
        }
        self.milestones()
    }
    /// The report the owner asks for now, whatever is configured.
    pub(super) fn report_milestone(&self, goal: &str) -> R<Value> {
        let db = self.inner.db()?;
        let c = config(&db);
        let r = report(&db, goal, "asked", 0, &c.parts)?;
        self.file(&db, goal, &r)
    }
    fn file(&self, db: &Connection, goal: &str, r: &Value) -> R<Value> {
        let (id, now) = (store::id(), store::now_ms());
        let project = store::row(db, "SELECT project_id FROM goals WHERE id=?1", &[&goal])?["project_id"].as_str().map(str::to_owned);
        store::exec(db, "INSERT INTO records VALUES(?1,?2,NULL,'milestone',?3,?4,?5,?6,?6)", &[&id, &project, &r["title"].as_str(), &r["why"].as_str(), &r.to_string(), &now])?;
        // Old reports go; the newest 200 stay.
        store::exec(db, "DELETE FROM records WHERE kind='milestone' AND id NOT IN(SELECT id FROM records WHERE kind='milestone' ORDER BY created_ms DESC,rowid DESC LIMIT 200)", &[])?;
        Ok(json!({"id":id}))
    }
    pub(super) fn watch_milestones(&self) -> R<usize> {
        let db = self.inner.db()?;
        let c = config(&db);
        if !c.on { return Ok(0) }
        let old: BTreeMap<String, Seen> = store::setting(&db, SEEN).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let (mut new, mut made) = (BTreeMap::new(), 0);
        for (id, title, project, now, total) in state(&db)? {
            let was = old.get(&id).cloned().unwrap_or(Seen { done: 0, status: "draft".into() });
            let mine = c.projects.is_empty() || project.as_ref().is_some_and(|p| c.projects.contains(p));
            let turned = |to: &str| now.status == to && was.status != to;
            let why = if turned("done") { if c.finished { Some("finished") } else { None } } else if turned("blocked") { if c.blocked { Some("blocked") } else { None } }
                else if c.every > 0 && now.done > was.done && now.done / c.every > was.done / c.every { Some("steps") } else { None };
            if let Some(why) = why.filter(|_| mine) {
                let r = report(&db, &id, why, was.done, &c.parts)?;
                self.file(&db, &id, &r)?;
                made += 1;
                // The end and a stop are announced by the roadmap itself.
                if why == "steps" { store::notify(&db, "info", "Milestone reached", &format!("{}: {} / {total}", files::clip(&title, 100), now.done), None)? }
            }
            // Steps between two reports still count towards the next one.
            let done = if why.is_some() || now.done < was.done || c.every == 0 { now.done } else { was.done };
            new.insert(id, Seen { done, status: now.status });
        }
        if new.len() != old.len() || new.iter().any(|(k, v)| old.get(k) != Some(v)) { keep(&db, SEEN, &new)? }
        drop(db);
        if made > 0 { (self.inner.emit)(json!({"type":"changed","conversation_id":null})) }
        Ok(made)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn reports_come_at_the_chosen_points_and_show_only_recorded_evidence() {
        let b = Bench::new();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        b.sql("INSERT INTO goals VALUES('g',NULL,'Launch','o','running',1,1)");
        for n in 0..5 { b.sql(&format!("INSERT INTO goal_steps(id,goal_id,position,title,prompt,mode,depends,status) VALUES('s{n}','g',{n},'Step {n}','p','execute','[]','{}')", if n == 0 { "done" } else { "pending" })) }
        let config = json!({"on":true,"every":2,"finished":true,"blocked":true,"parts":["steps","changes","tests","blockers","next"],"projects":[]});
        assert_eq!(b.a.watch_milestones(), Ok(0), "off at first");
        assert_eq!(ask(json!({"do":"save_milestones","config":{"on":true,"every":2,"finished":true,"blocked":true,"parts":["feelings"]}})), Err("MILESTONES_REJECTED"));
        ask(json!({"do":"save_milestones","config":config})).unwrap();
        assert_eq!(b.a.watch_milestones(), Ok(0), "what was done before is not news");
        b.sql("INSERT INTO conversations(id,title,created_ms,updated_ms) VALUES('c','C',1,1)");
        b.sql("INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('m','c','assistant','','done',1)");
        b.sql("INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('r','c','m','execute','x','completed',1,9)");
        b.sql(&format!("INSERT INTO edits VALUES('e','r','{}','src/a.js',NULL,'x','+a','applied',1)", b.project));
        for (n, r) in [super::super::proof::PASSED, super::super::proof::FAILED, "RESULT: the page opened. No steps were given."].iter().enumerate() { b.sql(&format!("INSERT INTO activities(run_id,kind,tool,title,status,detail,result,started_ms,ended_ms) VALUES('r','browser','Browser','T{n}','done','','{r}',2,3)")) }
        b.sql("UPDATE goal_steps SET status='done',run_id='r',conversation_id='c' WHERE id='s1'");
        assert_eq!((b.a.watch_milestones(), b.a.watch_milestones()), (Ok(1), Ok(0)), "once");
        let r = ask(json!({"do":"milestones"})).unwrap()["reports"][0]["data"].clone();
        assert_eq!((r["why"].as_str(), r["done"].as_i64(), r["total"].as_i64()), (Some("steps"), Some(2), Some(5)));
        assert_eq!((r["steps"][0]["files"].clone(), r["steps"][0]["run"].clone(), r["steps"][1]["files"].clone()), (json!([]), Value::Null, json!(["src/a.js"])));
        assert_eq!(r["next"].as_array().unwrap().len(), 3);
        assert_eq!(r["steps"][1]["tests"].as_array().unwrap().iter().map(|t| t["status"].as_str().unwrap()).collect::<Vec<_>>(), ["done", "failed"], "a failed test is never shown as passed");
        // One more step is no milestone; a stop is.
        b.sql("UPDATE goal_steps SET status='done' WHERE id='s2'");
        assert_eq!(b.a.watch_milestones(), Ok(0));
        b.sql("UPDATE goal_steps SET status='failed',error='WEB_UNREACHABLE' WHERE id='s3'");
        b.sql("UPDATE goals SET status='blocked'");
        assert_eq!(b.a.watch_milestones(), Ok(1));
        let r = ask(json!({"do":"milestones"})).unwrap()["reports"][0]["data"].clone();
        assert_eq!((r["why"].as_str(), r["blockers"].clone()), (Some("blocked"), json!([{"title":"Step 3","error":"WEB_UNREACHABLE","conversation_id":null}])));
        // Other projects only, nothing at the end, fewer parts.
        ask(json!({"do":"save_milestones","config":{"on":true,"every":1,"finished":true,"blocked":true,"parts":["next"],"projects":["other"]}})).unwrap();
        b.sql("UPDATE goal_steps SET status='done'");
        b.sql("UPDATE goals SET status='done'");
        assert_eq!(b.a.watch_milestones(), Ok(0));
        ask(json!({"do":"report_milestone","goal_id":"g"})).unwrap();
        let r = ask(json!({"do":"milestones"})).unwrap()["reports"][0]["data"].clone();
        assert!(r["why"] == "asked" && r["steps"].is_null() && r["next"] == json!([]));
    }
}
