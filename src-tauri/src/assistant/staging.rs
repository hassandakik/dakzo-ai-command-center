//! Databases for trying migrations where the owner says so. A database is
//! reached only through `Database`; the one implementation is simulated: DAKZO
//! rebuilds it from its recorded scripts, with SQLite in memory or on a
//! throwaway PostgreSQL server of its own, so no server of the owner is contacted.
//! A migration is rehearsed on a copy, needs an approval for its exact text,
//! and has two ways back: its own script and the state before it. Production
//! takes only what ran and went back on staging first.
use super::{files, migrate, postgres, services::{self, Permit}, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const SERVICE: &str = "database";
/// What any connection to a database must be able to do.
trait Database {
    /// Tables with columns and row counts.
    fn look(&self) -> R<Vec<migrate::Seen>>;
    /// Runs one script completely or not at all.
    fn run(&mut self, sql: &str) -> R<Vec<migrate::Seen>>;
    /// Brings back the state that had this mark.
    fn restore(&mut self, mark: usize) -> R<()>;
    fn mark(&self) -> usize;
}
struct Simulated { log: Vec<String>, real: bool }
impl Simulated { fn play(&self, more: &str) -> R<Vec<migrate::Seen>> { if self.real { postgres::replay(&self.log, more, || false) } else { migrate::replay(&self.log, more) } } }
impl Database for Simulated {
    fn look(&self) -> R<Vec<migrate::Seen>> { self.play("") }
    fn run(&mut self, sql: &str) -> R<Vec<migrate::Seen>> { let seen = self.play(sql)?; self.log.push(sql.to_owned()); Ok(seen) }
    fn restore(&mut self, mark: usize) -> R<()> { if mark == 0 || mark > self.log.len() { return Err("STAGING_NO_WAY_BACK") } self.log.truncate(mark); Ok(()) }
    fn mark(&self) -> usize { self.log.len() }
}
fn load(db: &Connection, id: &str) -> R<Value> { services::simulated(db, SERVICE)?.into_iter().find(|(k, _)| k == id).map(|x| x.1).ok_or("NOT_FOUND") }
fn real(d: &Value) -> bool { d["engine"] == "postgres" }
fn open(d: &Value) -> Simulated { Simulated { real: real(d), log: d["log"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_owned)).collect() } }
fn keep(s: &[migrate::Seen]) -> Value { s.iter().map(|t| json!([t.name, t.rows, t.columns])).collect() }
fn kept(d: &Value) -> Vec<migrate::Seen> { d["seen"].as_array().into_iter().flatten().map(|t| migrate::Seen { name: t[0].as_str().unwrap_or("").into(), rows: t[1].as_u64().unwrap_or(0) as usize, columns: t[2].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_owned)).collect() }).collect() }
fn text<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn note(d: &mut Value, what: &str, name: &str) { if let Some(h) = d["history"].as_array_mut() { h.push(json!({"ms":store::now_ms(),"what":what,"name":name})); if h.len() > 60 { h.remove(0); } } }
/// Whether these two scripts went forward and back on a staging database of
/// the same kind.
fn proven(db: &Connection, project: &str, sha: &str, on: bool) -> R<bool> { Ok(services::simulated(db, SERVICE)?.iter().any(|(_, d)| d["project"] == project && d["environment"] == "staging" && real(d) == on && d["proven"].as_array().is_some_and(|p| p.iter().any(|s| s == sha)))) }

impl Assistant {
    pub(super) fn databases(&self, project: &str) -> R<Value> {
        let all: Vec<(String, Value)> = services::simulated(&*self.inner.db()?, SERVICE)?.into_iter().filter(|(_, d)| d["project"] == project).collect();
        Ok(all.into_iter().map(|(id, d)| {
            // Starting a server for every look at the page would be too slow.
            let look = if real(&d) { Ok(kept(&d)) } else { open(&d).look() };
            json!({"engine":if real(&d) { "postgres" } else { "sqlite" },"id":id,"name":d["name"],"environment":d["environment"],"applied":d["applied"].as_array().into_iter().flatten().map(|a| a["name"].clone()).collect::<Vec<_>>(),"history":d["history"],"error":look.as_ref().err(),"tables":look.unwrap_or_default().iter().map(|t| json!({"name":t.name,"rows":t.rows,"columns":t.columns})).collect::<Vec<_>>()})
        }).collect())
    }
    pub(super) fn add_database(&self, project: &str, name: &str, environment: &str, schema: &[String], sample: &str, engine: &str) -> R<Value> {
        (self.inner.fence)()?;
        if !["", "sqlite", "postgres"].contains(&engine) { return Err("STAGING_REJECTED") }
        let (name, root) = (name.trim(), self.project_root(project)?);
        if name.is_empty() || name.len() > 80 || name.chars().any(char::is_control) || !["staging", "production"].contains(&environment) || schema.is_empty() || schema.len() > 200 || sample.len() > 50_000 { return Err("STAGING_REJECTED") }
        let plan = migrate::load(&root, &schema[..schema.len() - 1], &schema[schema.len() - 1], "", sample)?;
        let mut log = plan.schema;
        log.push(plan.up);
        if !sample.trim().is_empty() { log.push(sample.to_owned()) }
        // One entry holds everything that was there before the first migration.
        let base = log.join("\n;\n");
        if base.len() > 2 << 20 { return Err("FILE_TOO_LARGE") }
        let seen = Simulated { log: vec![], real: engine == "postgres" }.play(&base)?;
        let db = self.inner.db()?;
        if services::simulated(&db, SERVICE)?.iter().filter(|(_, d)| d["project"] == project).count() >= 10 { return Err("STAGING_REJECTED") }
        let id = store::id();
        services::simulate(&db, SERVICE, &id, &json!({"project":project,"name":name,"environment":environment,"engine":if engine == "postgres" { engine } else { "sqlite" },"seen":keep(&seen),"log":[base],"applied":[],"proven":[],"history":[{"ms":store::now_ms(),"what":"made","name":schema.join(", ")}]}))?;
        Ok(json!({"id":id}))
    }
    pub(super) fn remove_database(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        store::exec(&db, "UPDATE service_actions SET status='expired' WHERE subject=?1 AND status='pending'", &[&id])?;
        store::one(&db, "DELETE FROM simulated WHERE service=?1 AND id=?2", &[&SERVICE, &id])?;
        Ok(Value::Null)
    }
    /// Rehearses on a copy; only a clean result becomes a question to the owner.
    pub(super) fn plan_migration(&self, id: &str, up: &str, down: &str) -> R<Value> {
        (self.inner.fence)()?;
        let d = load(&*self.inner.db()?, id)?;
        let project = text(&d, "project").to_owned();
        let mut plan = migrate::load(&self.project_root(&project)?, &[], up, down.trim(), "")?;
        plan.schema = open(&d).log;
        let (up_sql, down_sql) = (plan.up.clone(), plan.down.clone());
        if up_sql.len() + down_sql.len() > 200_000 { return Err("FILE_TOO_LARGE") }
        let inner = self.inner.clone();
        let stop = move || (inner.fence)().is_err();
        let report = if real(&d) { migrate::rehearse_on(&mut postgres::real(stop)?, &plan)? } else { migrate::rehearse_here(&plan, stop)? };
        let sha = files::sha(format!("{up_sql}\0{down_sql}").as_bytes());
        let db = self.inner.db()?;
        let (live, tried) = (d["environment"] == "production", proven(&db, &project, &sha, real(&d))?);
        if !report.ok || live && !tried { return Ok(json!({"ok":false,"report":report.text,"error":if report.ok { json!("STAGING_FIRST") } else { Value::Null }})) }
        let action = services::propose(&db, Some(&project), "migrate", id, "Change a database", &json!({"target_id":id,"database":d["name"],"environment":d["environment"],"file":up,"up":up_sql,"down":down_sql,"sha256":sha,"mark":open(&d).mark(),"report":report.text}))?;
        Ok(json!({"ok":true,"report":report.text,"action_id":action}))
    }
    /// `how` is "script" for the migration's own way back or "copy" for the
    /// state before it, which also brings back what the script cannot.
    pub(super) fn plan_way_back(&self, id: &str, how: &str) -> R<Value> {
        (self.inner.fence)()?;
        let d = load(&*self.inner.db()?, id)?;
        let last = d["applied"].as_array().and_then(|a| a.last()).cloned().ok_or("STAGING_NO_WAY_BACK")?;
        if !["script", "copy"].contains(&how) { return Err("STAGING_REJECTED") }
        // Rows that came later would be lost with the copy; the owner sees which.
        let (now, mut then) = (open(&d), open(&d));
        if how == "script" { then.run(text(&last, "down"))?; } else { then.restore(last["mark"].as_u64().unwrap_or(0) as usize)?; }
        let show = |s: Vec<migrate::Seen>| s.iter().map(|t| format!("{} ({})", t.name, t.rows)).collect::<Vec<_>>().join(", ");
        let report = format!("{}\n{}", show(now.look()?), show(then.look()?));
        let db = self.inner.db()?;
        let action = services::propose(&db, Some(text(&d, "project")), "migrate_back", id, "Take a database change back", &json!({"target_id":id,"database":d["name"],"environment":d["environment"],"file":last["name"],"how":how,"up":"","down":if how == "script" { last["down"].clone() } else { json!("") },"mark":now.mark(),"report":report}))?;
        Ok(json!({"action_id":action}))
    }
    /// Carries out what was approved, if the database is still as it was shown.
    pub(super) fn migrate_database(&self, back: bool, a: &Value, permit: &Permit) -> R<Value> {
        let id = text(a, "target_id");
        if !permit.covers(id) { return Err("SERVICE_ACTION_CHANGED") }
        let mut d = load(&*self.inner.db()?, id)?;
        let mut base = open(&d);
        if a["mark"].as_u64() != Some(base.mark() as u64) { return Err("STAGING_MOVED_ON") }
        let name = text(a, "file").to_owned();
        let seen = if back {
            let last = d["applied"].as_array_mut().and_then(Vec::pop).ok_or("STAGING_NO_WAY_BACK")?;
            if a["how"] == "copy" { base.restore(last["mark"].as_u64().unwrap_or(0) as usize)?; } else {
                base.run(text(&last, "down"))?;
                if let Some(p) = d["proven"].as_array_mut() { if !p.contains(&last["sha256"]) { p.push(last["sha256"].clone()) } }
            }
            note(&mut d, if a["how"] == "copy" { "restored" } else { "back" }, &name);
            base.look()?
        } else {
            if d["environment"] == "production" && !proven(&*self.inner.db()?, text(&d, "project"), text(a, "sha256"), real(&d))? { return Err("STAGING_FIRST") }
            let mark = base.mark();
            let seen = base.run(text(a, "up"))?;
            if let Some(l) = d["applied"].as_array_mut() { l.push(json!({"name":name,"down":a["down"],"mark":mark,"sha256":a["sha256"]})) }
            note(&mut d, "applied", &name);
            seen
        };
        d["seen"] = keep(&seen);
        d["log"] = json!(base.log);
        // The rest of DAKZO went on while the scripts ran, the emergency stop too.
        (self.inner.fence)()?;
        let db = self.inner.db()?;
        if open(&load(&db, id)?).log.len() as u64 != a["mark"].as_u64().unwrap_or(0) { return Err("STAGING_MOVED_ON") }
        services::simulate(&db, SERVICE, id, &d)?;
        Ok(json!({"tables":seen.iter().map(|t| format!("{} ({})", t.name, t.rows)).collect::<Vec<_>>()}))
    }
}
