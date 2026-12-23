//! DAKZO's own source as a project: it may suggest improvements from what went
//! wrong here, and develop each one in a separate folder and branch on the
//! guided path with plan, tests and reviews. Nothing here builds, signs or
//! installs a program: the running DAKZO changes only when the owner merges,
//! has a package built and reviewed, and installs it by hand.
use super::{files, redact::redact, store::{self, R}, work, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::Path;

fn own(root: &Path) -> bool { files::read_text(root, "src-tauri/tauri.conf.json").ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some_and(|v| v["identifier"] == "com.dakzo.autonomous") }
fn yes(root: &Path, args: &[&str]) -> bool { files::git(root, args, false, &|| false).is_ok_and(|o| o.ok) }
fn load(db: &Connection, id: &str) -> R<(String, String, String, Value)> {
    let mut r = store::row(db, "SELECT project_id,name,state,data FROM records WHERE id=?1 AND kind='improvement'", &[&id])?;
    work::unpack(&mut r, "data");
    let text = |k: &str| r[k].as_str().unwrap_or("").to_owned();
    Ok((text("project_id"), text("name"), text("state"), r["data"].take()))
}
fn put(db: &Connection, id: &str, state: &str, data: &Value) -> R<()> { store::one(db, "UPDATE records SET state=?2,data=?3,updated_ms=?4 WHERE id=?1", &[&id, &state, &data.to_string(), &store::now_ms()]) }
fn add(db: &Connection, project: &str, name: &str, data: &Value) -> R<()> { let now = store::now_ms(); store::exec(db, "INSERT INTO records VALUES(?1,?2,NULL,'improvement',?3,'idea',?4,?5,?5)", &[&store::id(), &project, &name, &data.to_string(), &now]).map(|_| ()) }
/// What failed more than once in the last month: only codes and numbers,
/// never what was asked or written. A refusal for safety is no failure.
fn signals(db: &Connection) -> R<Vec<(String, i64)>> {
    Ok(store::rows(db, "SELECT error,count(*) AS n FROM activities WHERE status='failed' AND started_ms>?1 GROUP BY error HAVING n>1 ORDER BY n DESC,error LIMIT 60", &[&(store::now_ms() - 30 * 86_400_000)])?.into_iter()
        .filter_map(|r| Some((r["error"].as_str()?.to_owned(), r["n"].as_i64()?))).filter(|(e, _)| !super::ledger::REFUSED.contains(&e.as_str()) && e.len() < 60 && e.contains('_') && e.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')).take(8).collect())
}
fn fits(name: &str, text: &str, points: &[String]) -> bool { !name.is_empty() && name.len() <= 80 && !name.chars().any(char::is_control) && text.len() >= 10 && text.len() <= 2000 && !points.is_empty() && points.len() <= 8 && points.iter().all(|p| !p.trim().is_empty() && p.len() <= 300) && redact(text) == text }

impl Assistant {
    pub(super) fn improvements(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        if !own(&root) { return Ok(json!({"own":false})) }
        let (all, seen, job) = { let db = self.inner.db()?; (store::rows(&db, "SELECT id FROM records WHERE kind='improvement' AND project_id=?1 ORDER BY state='dropped',created_ms DESC,rowid DESC LIMIT 40", &[&project])?, signals(&db)?, super::asking::job(&db, project, "improve")?) };
        let mut list = Vec::new();
        for r in &all {
            let id = r["id"].as_str().unwrap_or("");
            let (_, name, mut state, d) = load(&*self.inner.db()?, id)?;
            let (branch, base) = (d["branch"].as_str().unwrap_or(""), d["base"].as_str().unwrap_or(""));
            let mut next = Value::Null;
            if state == "started" {
                let path = d["project_id"].as_str().and_then(|p| self.features(p).ok()).and_then(|f| f["features"].as_array().and_then(|a| a.last()).cloned()).unwrap_or(Value::Null);
                next = path["next"].clone();
                if path["done"] == true { state = "ready".into() }
                let came = |b: &str, since: &str| !b.is_empty() && yes(&root, &["merge-base", "--is-ancestor", b, "HEAD"]) && !yes(&root, &["merge-base", "--is-ancestor", b, since]);
                if came(branch, base) { state = "in".into() }
                if came(d["undo"]["branch"].as_str().unwrap_or(""), d["undo"]["base"].as_str().unwrap_or("")) { state = "undone".into() }
            }
            list.push(json!({"id":id,"name":name,"state":state,"text":d["text"],"points":d["points"],"cause":d["cause"],"count":d["count"],"by":d["by"],"branch":d["branch"],"project_id":d["project_id"],"undo":d["undo"],"next":next}));
        }
        Ok(json!({"own":true,"list":list,"signals":seen.iter().map(|(e, n)| json!({"error":e,"count":n})).collect::<Vec<_>>(),"job":job}))
    }
    pub(super) fn save_improvement(&self, project: &str, name: &str, text: &str, points: &[String]) -> R<Value> {
        if !own(&self.project_root(project)?) { return Err("IMPROVE_NOT_OWN") }
        let (name, text) = (name.trim(), text.trim());
        if !fits(name, text, points) { return Err("IMPROVE_INCOMPLETE") }
        add(&*self.inner.db()?, project, name, &json!({"text":text,"points":points,"by":"owner"}))?;
        Ok(Value::Null)
    }
    /// A local model suggests; each idea must name one recorded failure.
    pub(super) fn draft_improvements(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        if !own(&root) { return Err("IMPROVE_NOT_OWN") }
        let seen = signals(&*self.inner.db()?)?;
        if seen.is_empty() { return Err("IMPROVE_NOTHING_RECORDED") }
        let p = project.to_owned();
        self.draft_later(project, "improve", "", move |me, stop| {
            let mut places = vec![Vec::new(); seen.len()];
            files::walk(&root, &|| stop().is_some(), &mut |path, _, size| {
                if size < 400_000 && (path.ends_with(".rs") || path.ends_with(".ts") || path.ends_with(".tsx")) && !path.contains("strings") {
                    if let Ok(t) = files::read_text(&root, path) { for (n, (e, _)) in seen.iter().enumerate() { if places[n].len() < 3 && t.contains(e.as_str()) { places[n].push(path.to_owned()) } } }
                }
                true
            })?;
            let facts = seen.iter().zip(&places).map(|((e, n), at)| format!("{e}: {n} times; in {}", at.join(", "))).collect::<Vec<_>>().join("\n");
            let (model, max) = me.inner.writer(false)?;
            let text = json!({"type":"string"});
            let v = me.inner.ask_model(&model, max, "You suggest at most 3 small improvements to DAKZO, a desktop AI assistant, so that recorded failures happen less often or are explained better. Never suggest fewer approvals or weaker checks. `cause` is one code from the list. `points` say how the owner sees that it works.", &facts,
                &json!({"ideas":{"type":"array","items":{"type":"object","properties":{"name":text,"text":text,"cause":text,"points":{"type":"array","items":text}},"required":["name","text","cause","points"]}}}), stop)?;
            let db = me.inner.db()?;
            let open: Vec<String> = store::rows(&db, "SELECT name FROM records WHERE kind='improvement' AND project_id=?1", &[&p])?.iter().filter_map(|r| r["name"].as_str().map(str::to_lowercase)).collect();
            let mut n = 0;
            for i in v["ideas"].as_array().into_iter().flatten().take(3) {
                let get = |k: &str| i[k].as_str().unwrap_or("").trim();
                let points: Vec<String> = i["points"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(|s| s.trim().to_owned())).collect();
                let Some((cause, count)) = seen.iter().find(|s| s.0 == get("cause")) else { continue };
                if !fits(get("name"), get("text"), &points) || open.contains(&get("name").to_lowercase()) { continue }
                add(&db, &p, get("name"), &json!({"text":get("text"),"points":points,"cause":cause,"count":count,"by":"model","model":model}))?;
                n += 1;
            }
            if n == 0 { Err("ANSWER_UNREADABLE") } else { Ok(json!({"n":n})) }
        })
    }
    /// The owner takes an idea on: own folder, own branch, guided path.
    pub(super) fn start_improvement(&self, id: &str, report: &str) -> R<Value> {
        let (project, name, state, mut d) = load(&*self.inner.db()?, id)?;
        if state != "idea" { return Err("IMPROVE_NOT_OPEN") }
        if !own(&self.project_root(&project)?) { return Err("IMPROVE_NOT_OWN") }
        let space = self.new_workspace(&project, &name)?;
        let points: Vec<String> = d["points"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        let made = self.start_feature(space["project_id"].as_str().unwrap_or(""), &name, d["text"].as_str().unwrap_or(""), &points, report);
        if let Err(code) = made { let _ = self.close_workspace(space["id"].as_str().unwrap_or("")); return Err(code) }
        let db = self.inner.db()?;
        let at = store::row(&db, "SELECT data FROM records WHERE id=?1", &[&space["id"].as_str().unwrap_or("")])?["data"].as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()).unwrap_or_default();
        for (k, v) in [("workspace", &space["id"]), ("project_id", &space["project_id"]), ("branch", &space["branch"]), ("base", &at["base"])] { d[k] = v.clone() }
        put(&db, id, "started", &d)?;
        Ok(json!({"project_id":space["project_id"]}))
    }
    /// Before the merge nothing has happened to DAKZO: the folder goes, the
    /// branch with its commits stays in Git.
    pub(super) fn drop_improvement(&self, id: &str) -> R<Value> {
        let (_, _, state, d) = load(&*self.inner.db()?, id)?;
        if state == "dropped" { return Err("IMPROVE_NOT_OPEN") }
        if let Some(space) = d["workspace"].as_str() {
            let open = !store::rows(&*self.inner.db()?, "SELECT id FROM records WHERE id=?1 AND state='open'", &[&space])?.is_empty();
            if open { self.close_workspace(space)?; }
        }
        put(&*self.inner.db()?, id, "dropped", &d)?;
        Ok(Value::Null)
    }
    /// After the merge: a branch with the opposite commits, to be tested and
    /// merged like any other change.
    pub(super) fn undo_improvement(&self, id: &str) -> R<Value> {
        let (project, name, state, mut d) = load(&*self.inner.db()?, id)?;
        let root = self.project_root(&project)?;
        let (branch, base) = (d["branch"].as_str().unwrap_or("").to_owned(), d["base"].as_str().unwrap_or("").to_owned());
        if state != "started" || !d["undo"].is_null() || !yes(&root, &["merge-base", "--is-ancestor", &branch, "HEAD"]) { return Err("IMPROVE_NOT_OPEN") }
        let list = files::git(&root, &["rev-list", "--no-merges", &format!("{base}..{branch}")], false, &|| false)?;
        let commits: Vec<&str> = list.text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if !list.ok || commits.is_empty() || commits.len() > 100 { return Err("IMPROVE_UNDO_FAILED") }
        let space = self.new_workspace(&project, &format!("Undo {name}"))?;
        let there = self.project_root(space["project_id"].as_str().unwrap_or(""))?;
        let start = files::git(&there, &["rev-parse", "HEAD"], false, &|| false)?.text;
        let author = self.inner.author(&there)?;
        let mut args: Vec<&str> = author.iter().map(String::as_str).chain(["revert", "--no-edit"]).collect();
        args.extend(&commits);
        if !files::git(&there, &args, true, &|| (self.inner.fence)().is_err())?.ok {
            let _ = files::git(&there, &["revert", "--abort"], false, &|| false);
            let _ = self.close_workspace(space["id"].as_str().unwrap_or(""));
            return Err("IMPROVE_UNDO_FAILED");
        }
        d["undo"] = json!({"branch":space["branch"],"project_id":space["project_id"],"base":start.trim()});
        put(&*self.inner.db()?, id, "started", &d)?;
        Ok(d["undo"].clone())
    }
}
