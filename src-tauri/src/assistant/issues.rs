//! Keeps roadmaps, steps, project findings and pushed branches in step with an
//! issue tracker. Every outside record carries the key of the DAKZO item it
//! belongs to, so a repeated or interrupted run finds it again instead of
//! creating a second one. Text changed on both sides is left for the owner.
use super::{files, redact::redact, services, store::{self, R}, Assistant};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const SERVICE: &str = "tracker";

/// One outside record: number, DAKZO key, kind and its fields.
#[derive(Clone, Debug)]
pub(super) struct Record { pub id: String, pub key: String, pub kind: String, pub fields: Value }
/// What a tracker must be able to do. One is simulated; the other is the
/// issues of the owner's GitHub repository (`tracked.rs`).
pub(super) trait Tracker {
    fn list(&self) -> R<Vec<Record>>;
    /// The record as it is right now, by its number or else by its key.
    fn now(&self, id: &str, key: &str) -> R<Option<Record>> { Ok(self.list()?.into_iter().find(|r| if id.is_empty() { r.key == key } else { r.id == id })) }
    fn create(&self, kind: &str, key: &str, fields: &Value) -> R<Record>;
    fn update(&self, id: &str, fields: &Value) -> R<Record>;
}
struct Simulated<'a> { db: &'a Connection, service: String }
impl<'a> Simulated<'a> { fn new(db: &'a Connection, project: &str) -> Self { Self { db, service: format!("{SERVICE}:{project}") } } }
impl Tracker for Simulated<'_> {
    fn list(&self) -> R<Vec<Record>> {
        Ok(services::simulated(self.db, &self.service)?.into_iter().map(|(id, v)| Record { id, key: text(&v, "key"), kind: text(&v, "kind"), fields: v["fields"].clone() }).collect())
    }
    fn create(&self, kind: &str, key: &str, fields: &Value) -> R<Record> {
        let next = self.list()?.iter().filter_map(|r| r.id.parse::<u64>().ok()).max().unwrap_or(0) + 1;
        let r = Record { id: next.to_string(), key: key.into(), kind: kind.into(), fields: fields.clone() };
        services::simulate(self.db, &self.service, &r.id, &json!({"key":r.key,"kind":r.kind,"fields":r.fields}))?;
        Ok(r)
    }
    fn update(&self, id: &str, fields: &Value) -> R<Record> {
        let mut r = self.list()?.into_iter().find(|r| r.id == id).ok_or("NOT_FOUND")?;
        r.fields = fields.clone();
        services::simulate(self.db, &self.service, id, &json!({"key":r.key,"kind":r.kind,"fields":r.fields}))?;
        Ok(r)
    }
}

pub(super) fn text(v: &Value, key: &str) -> String { v[key].as_str().unwrap_or("").to_owned() }
fn digest(v: &Value) -> String { files::sha(v.to_string().as_bytes()) }
fn clean(s: &str, max: usize) -> String { files::clip(&redact(s.trim()), max) }

struct Item { key: String, kind: &'static str, fields: Value }

/// What DAKZO knows, as the tracker should show it. Roadmaps that were never
/// started are left out: they are still being written.
fn local(db: &Connection, project: &str, roadmaps: bool, findings: bool, outside: &[Record]) -> R<Vec<Item>> {
    let (mut out, mut pulls) = (Vec::new(), BTreeMap::<String, Item>::new());
    if roadmaps {
        for g in store::rows(db, "SELECT * FROM goals WHERE project_id=?1 AND status<>'draft' ORDER BY created_ms,rowid", &[&project])? {
            let goal = text(&g, "id");
            let milestone = format!("roadmap:{goal}");
            out.push(Item { key: milestone.clone(), kind: "milestone", fields: json!({"title":clean(&text(&g, "title"), 200),"body":clean(&text(&g, "objective"), 4000),"state":if g["status"] == "done" { "closed" } else { "open" }}) });
            for s in store::rows(db, "SELECT * FROM goal_steps WHERE goal_id=?1 ORDER BY position", &[&goal])? {
                let key = format!("step:{}", text(&s, "id"));
                let mut body = clean(&text(&s, "prompt"), 4000);
                let run = text(&s, "run_id");
                let pushed = store::rows(db, "SELECT title,result FROM activities WHERE run_id=?1 AND tool='GitHub' AND title LIKE 'Pushing %' AND status='done' ORDER BY id", &[&run])?;
                if s["status"] == "done" {
                    body.push_str("\n\nCompletion evidence:");
                    let ended = db.query_row("SELECT strftime('%Y-%m-%d %H:%M',ended_ms/1000,'unixepoch') FROM runs WHERE id=?1", [&run], |r| r.get::<_, Option<String>>(0)).optional().map_err(store::db_err)?.flatten();
                    body.push_str(&match ended { Some(at) => format!("\n- Task finished {at} UTC"), None => "\n- Finished; its task record was deleted".into() });
                    let edits: i64 = db.query_row("SELECT count(*) FROM edits WHERE run_id=?1 AND state='applied'", [&run], |r| r.get(0)).map_err(store::db_err)?;
                    if edits > 0 { body.push_str(&format!("\n- File edits applied: {edits}")) }
                    for p in &pushed { if let Some(line) = text(p, "result").lines().next() { body.push_str(&format!("\n- {}", clean(line, 200))) } }
                }
                for p in &pushed {
                    let title = text(p, "title");
                    let branch = title.trim_start_matches("Pushing ");
                    let pull = format!("pr:{branch}");
                    if let Some(r) = outside.iter().find(|r| r.key == pull) { body.push_str(&format!("\n- Pull request #{} ({branch}): {}", r.id, text(&r.fields, "state"))) }
                    pulls.entry(pull.clone()).or_insert_with(|| Item { key: pull, kind: "pull_request", fields: json!({"title":clean(&text(&s, "title"), 200),"branch":branch,"issue":key,"state":"open"}) });
                }
                let status = text(&s, "status");
                out.push(Item { key, kind: "issue", fields: json!({"title":clean(&text(&s, "title"), 200),"body":body,"state":if status == "done" { "closed" } else { "open" },"status":status,"priority":"normal","milestone":milestone}) });
            }
        }
    }
    if findings {
        if let Some(c) = store::rows(db, "SELECT * FROM checks WHERE project_id=?1 AND checked_ms IS NOT NULL", &[&project])?.first() {
            let list = |k: &str| c[k].as_str().and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok()).unwrap_or_default();
            let (found, ignored) = (list("findings"), list("ignored"));
            for f in found.iter().filter(|f| f["level"] != "low" && !ignored.contains(&f["key"])) {
                let at = format!("{}{}", text(f, "path"), f["line"].as_u64().map_or(String::new(), |l| format!(":{l}")));
                out.push(Item { key: format!("finding:{}", text(f, "key")), kind: "issue", fields: json!({"title":clean(&format!("{} {}", text(f, "kind").replace('_', " "), text(f, "path")), 200),"body":clean(&format!("Found by the project check.\n{at}\n{}", text(f, "note")), 2000),"state":"open","status":"pending","priority":text(f, "level"),"milestone":""}) });
            }
            // Gone from a check that worked: solved. Ignored ones stay as they are.
            if c["error"].is_null() {
                for r in outside.iter().filter(|r| r.key.strip_prefix("finding:").is_some_and(|k| !found.iter().any(|f| f["key"] == k))) {
                    let mut fields = r.fields.clone();
                    (fields["state"], fields["status"]) = ("closed".into(), "done".into());
                    if r.fields["state"] == "open" { fields["body"] = format!("{}\n\nCompletion evidence:\n- No longer found by the project check", text(&r.fields, "body")).into() }
                    out.push(Item { key: r.key.clone(), kind: "issue", fields });
                }
            }
        }
    }
    out.extend(pulls.into_values());
    Ok(out)
}

pub(super) fn links(db: &Connection, project: &str, service: &str) -> R<BTreeMap<String, (String, Value)>> {
    Ok(store::rows(db, "SELECT * FROM service_links WHERE project_id=?1 AND service=?2", &[&project, &service])?.into_iter()
        .map(|r| (text(&r, "local_key"), (text(&r, "external_id"), r["data"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null)))).collect())
}
/// Remembers both sides as they were when they last matched.
fn link(db: &Connection, project: &str, service: &str, key: &str, id: &str, mine: &Value, theirs: &Value) -> R<()> {
    // A number can be given out again after its record was deleted there.
    store::exec(db, "DELETE FROM service_links WHERE project_id=?1 AND service=?2 AND external_id=?3 AND local_key<>?4", &[&project, &service, &id, &key])?;
    store::exec(db, "INSERT INTO service_links VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(project_id,service,local_key) DO UPDATE SET external_id=?4,data=?5,synced_ms=?6",
        &[&project, &service, &key, &id, &json!({"mine":mine,"theirs":theirs}).to_string(), &store::now_ms()]).map(|_| ())
}
/// Field by field: a side that did not change since the last time gives way.
/// Returns the wanted fields and the names of those changed on both sides.
fn merge(kind: &str, mine: &Value, theirs: &Value, base: Option<&Value>, force: bool) -> (Value, Vec<String>) {
    let (mut out, mut both) = (theirs.as_object().cloned().unwrap_or_default(), Vec::new());
    for (name, value) in mine.as_object().unwrap_or(&Map::new()) {
        // Whether a pull request is merged is decided where it lives.
        if kind == "pull_request" && name == "state" { continue }
        let i_changed = base.is_none_or(|b| b["mine"][name] != *value);
        let they_changed = base.is_some_and(|b| b["theirs"][name] != theirs[name]);
        if !i_changed && !force || *value == theirs[name] { continue }
        if they_changed && !force { both.push(name.clone()) } else { out.insert(name.clone(), value.clone()); }
    }
    (out.into(), both)
}

/// Compares both sides. Changes to the tracker are only recorded as a question
/// for the owner; news from the tracker is taken over at once.
pub(super) fn plan(db: &Connection, project: &str, roadmaps: bool, findings: bool, overwrite: &[String]) -> R<Value> {
    let outside = Simulated::new(db, project).list()?;
    compare(db, project, roadmaps, findings, overwrite, SERVICE, &outside)
}
/// The same for the records of any tracker, already read.
pub(super) fn compare(db: &Connection, project: &str, roadmaps: bool, findings: bool, overwrite: &[String], service: &str, outside: &[Record]) -> R<Value> {
    store::row(db, "SELECT id FROM projects WHERE id=?1 AND archived=0", &[&project])?;
    let known = links(db, project, service)?;
    let (mut changes, mut conflicts, mut removed, mut news) = (Vec::new(), Vec::new(), Vec::new(), 0);
    for item in local(db, project, roadmaps, findings, outside)? {
        // A real pull request is opened only with its own approval.
        if service != SERVICE && item.kind == "pull_request" { continue }
        let force = overwrite.contains(&item.key);
        let old = known.get(&item.key);
        let there = old.and_then(|(id, _)| outside.iter().find(|r| r.id == *id)).or_else(|| outside.iter().find(|r| r.key == item.key));
        let Some(there) = there else {
            if old.is_some() && !force { removed.push(json!({"key":item.key,"kind":item.kind,"title":item.fields["title"]})); continue }
            changes.push(json!({"what":"create","key":item.key,"kind":item.kind,"fields":item.fields,"mine":item.fields}));
            continue;
        };
        let base = old.map(|(_, data)| data);
        let (wanted, both) = merge(item.kind, &item.fields, &there.fields, base, force);
        if !both.is_empty() { conflicts.push(json!({"key":item.key,"kind":item.kind,"id":there.id,"title":there.fields["title"],"fields":both,"mine":item.fields,"theirs":there.fields})); continue }
        let changed: Vec<&String> = wanted.as_object().into_iter().flatten().filter(|(k, v)| there.fields[*k] != **v).map(|(k, _)| k).collect();
        if changed.is_empty() {
            if base.is_none_or(|b| b["theirs"] != there.fields || b["mine"] != item.fields) {
                if base.is_some_and(|b| b["theirs"] != there.fields) { news += 1 }
                link(db, project, service, &item.key, &there.id, &item.fields, &there.fields)?;
            }
        } else {
            changes.push(json!({"what":"update","key":item.key,"kind":item.kind,"id":there.id,"changed":changed,"fields":wanted,"mine":item.fields,"seen":digest(&there.fields)}));
        }
    }
    let action = if changes.is_empty() {
        store::exec(db, "UPDATE service_actions SET status='expired' WHERE kind='sync' AND subject=?1 AND status='pending'", &[&project])?;
        None
    } else { Some(services::propose(db, Some(project), "sync", project, &format!("Update the issue tracker: {} change(s)", changes.len()), &json!({"service":if service == SERVICE { "simulated" } else { service },"changes":changes}))?) };
    Ok(json!({"action_id":action,"changes":changes.len(),"conflicts":conflicts,"removed":removed,"news":news}))
}

/// Writes the approved changes. The tracker is read again first: a record that
/// exists by now is not created again, and one that changed is left alone.
pub(super) fn apply(a: &Assistant, project: &str, detail: &Value) -> R<Value> {
    match detail["service"].as_str().and_then(|s| s.strip_prefix("github:")) {
        Some(place) => a.track(project, place, detail),
        None => write(a, project, SERVICE, detail, &|f| { let db = a.inner.db()?; f(&Simulated::new(&db, project)) }),
    }
}
/// `with` lends the tracker for one step, so that the database is free while a
/// real service answers.
pub(super) fn write(a: &Assistant, project: &str, name: &str, detail: &Value, with: &dyn Fn(&mut dyn FnMut(&dyn Tracker) -> R<()>) -> R<()>) -> R<Value> {
    let (mut created, mut updated, mut skipped) = (0, 0, Vec::new());
    for change in detail["changes"].as_array().ok_or("SERVICE_ACTION_CHANGED")? {
        // An emergency stop also ends a list that is half done.
        (a.inner.fence)()?;
        let (key, id) = (text(change, "key"), text(change, "id"));
        let mut done = None;
        with(&mut |service| {
            done = match (change["what"].as_str(), service.now(&id, &key)?) {
                (Some("create"), None) => { created += 1; Some(service.create(&text(change, "kind"), &key, &change["fields"])?) }
                (Some("update"), Some(r)) if digest(&r.fields) == text(change, "seen") => { updated += 1; Some(service.update(&r.id, &change["fields"])?) }
                _ => None,
            };
            Ok(())
        })?;
        match done {
            // A record made there by somebody belongs to nothing here.
            Some(_) if key.is_empty() => {}
            Some(done) => link(&*a.inner.db()?, project, name, &key, &done.id, &change["mine"], &done.fields)?,
            None => skipped.push(change["fields"]["title"].clone()),
        }
    }
    Ok(json!({"created":created,"updated":updated,"skipped":skipped}))
}
/// Asks the owner whether an issue somebody made there may be closed or reopened.
pub(super) fn turn(db: &Connection, project: &str, service: &str, r: &Record, state: &str) -> R<Value> {
    if r.kind != "issue" || !["open", "closed"].contains(&state) { return Err("SERVICE_UNSUPPORTED") }
    let mut fields = r.fields.clone();
    fields["state"] = state.into();
    let change = json!({"what":"update","key":r.key,"kind":r.kind,"id":r.id,"changed":["state"],"fields":fields,"mine":fields,"seen":digest(&r.fields)});
    let id = services::propose(db, Some(project), "sync", project, "Update the issue tracker: 1 change(s)", &json!({"service":service,"changes":[change]}))?;
    Ok(json!({"action_id":id}))
}

pub(super) fn state(db: &Connection, project: &str, real: Option<&str>) -> R<Value> {
    let name = real.unwrap_or(SERVICE);
    let known = links(db, project, name)?;
    let records: Vec<Value> = if real.is_some() { vec![] } else { Simulated::new(db, project).list()? }.into_iter().map(|r| json!({"id":r.id,"key":r.key,"kind":r.kind,"fields":r.fields,"linked":known.contains_key(&r.key)})).collect();
    let last: Option<i64> = db.query_row("SELECT MAX(synced_ms) FROM service_links WHERE project_id=?1 AND service=?2", [project, name], |r| r.get(0)).map_err(store::db_err)?;
    Ok(json!({"records":records,"synced_ms":last}))
}
/// Plays the part of someone who works in the tracker directly.
pub(super) fn practice(db: &Connection, project: &str, id: &str, state: &str) -> R<Value> {
    let service = Simulated::new(db, project);
    let r = service.list()?.into_iter().find(|r| r.id == id).ok_or("NOT_FOUND")?;
    if !(state == "open" || state == "closed" || state == "merged" && r.kind == "pull_request") { return Err("SERVICE_UNSUPPORTED") }
    let mut fields = r.fields;
    fields["state"] = state.into();
    service.update(id, &fields)?;
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::services::Bench;
    fn seeded() -> Bench {
        let b = Bench::new();
        let p = &b.project;
        b.sql(&format!("INSERT INTO conversations(id,project_id,title,created_ms,updated_ms) VALUES('c','{p}','T',1,1);
            INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('m','c','assistant','x','done',1);
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('r','c','m','execute','q','completed',1,1766480000000);
            INSERT INTO activities(run_id,kind,tool,title,status,result,started_ms) VALUES('r','git','GitHub','Pushing dakzo/login','done','Remote dakzo/login verified at abc123',1);
            INSERT INTO goals VALUES('g','{p}','Login','Let people sign in','running',1,1),('d','{p}','Draft','Not yet','draft',2,2);
            INSERT INTO goal_steps(id,goal_id,position,title,prompt,mode,status,run_id) VALUES('s1','g',1,'Form','Build it, password=\"hunter2hunter2\"','execute','done','r'),('s2','g',2,'Check','Look at it','review','pending',NULL),('s3','d',1,'Later','x','ask','pending',NULL);
            INSERT INTO checks(project_id,checked_ms,findings) VALUES('{p}',1,'[{{\"key\":\"k1\",\"kind\":\"secret\",\"level\":\"high\",\"path\":\"a.js\",\"line\":3,\"note\":\"\"}},{{\"key\":\"k2\",\"kind\":\"large_file\",\"level\":\"low\",\"path\":\"b.js\",\"line\":null,\"note\":\"\"}}]')"));
        b
    }
    fn plan(b: &Bench, overwrite: Value) -> Value { b.ask(json!({"do":"sync_plan","project_id":b.project,"roadmaps":true,"findings":true,"overwrite":overwrite})).unwrap() }
    fn sync(b: &Bench) -> Value { let p = plan(b, json!([])); if let Some(id) = p["action_id"].as_str() { b.ask(json!({"do":"decide","id":id,"approve":true})).unwrap(); } p }
    fn records(b: &Bench) -> Vec<Value> { b.ask(json!({"do":"tracker","project_id":b.project})).unwrap()["records"].as_array().unwrap().clone() }
    fn find(b: &Bench, key: &str) -> Value { records(b).into_iter().find(|r| r["key"] == key).unwrap() }

    #[test]
    fn a_second_sync_creates_no_second_record() {
        let b = seeded();
        let first = plan(&b, json!([]));
        assert!(records(&b).is_empty(), "nothing is written before approval");
        assert_eq!(first["changes"], 5);
        sync(&b);
        let keys: Vec<String> = records(&b).iter().map(|r| r["key"].as_str().unwrap().to_owned()).collect();
        assert_eq!(keys, ["roadmap:g", "step:s1", "step:s2", "finding:k1", "pr:dakzo/login"]);
        let step = find(&b, "step:s1");
        assert_eq!((step["fields"]["state"].clone(), step["fields"]["milestone"].clone()), (json!("closed"), json!("roadmap:g")));
        assert!(step["fields"]["body"].as_str().unwrap().contains("verified at abc123"));
        assert!(!json!(records(&b)).to_string().contains("hunter2"));
        // The pull request now exists, so its state joins the evidence once.
        assert_eq!(sync(&b)["changes"], 1);
        assert_eq!((sync(&b)["changes"].clone(), records(&b).len()), (json!(0), 5));
        // Even without its own notes DAKZO recognises its records.
        b.sql("DELETE FROM service_links");
        assert_eq!((sync(&b)["changes"].clone(), records(&b).len()), (json!(0), 5));
    }
    #[test]
    fn a_run_cut_off_halfway_is_continued_without_duplicates() {
        let b = seeded();
        let id = plan(&b, json!([]))["action_id"].as_str().unwrap().to_owned();
        let detail: Value = serde_json::from_str(store::row(&b.a.inner.db().unwrap(), "SELECT detail FROM service_actions WHERE id=?1", &[&id]).unwrap()["detail"].as_str().unwrap()).unwrap();
        {
            // The record arrived, but DAKZO ended before noting it.
            let db = b.a.inner.db().unwrap();
            let c = &detail["changes"][0];
            Simulated::new(&db, &b.project).create("milestone", c["key"].as_str().unwrap(), &c["fields"]).unwrap();
        }
        let done = b.ask(json!({"do":"decide","id":id,"approve":true})).unwrap();
        assert_eq!((done["created"].clone(), done["skipped"].clone()), (json!(4), json!(["Login"])));
        sync(&b);
        assert_eq!((sync(&b)["changes"].clone(), records(&b).len()), (json!(0), 5));
    }
    #[test]
    fn changes_from_both_sides_meet_and_contradictions_wait() {
        let b = seeded();
        sync(&b); sync(&b);
        let outside = |key: &str, state: &str| { let id = find(&b, key)["id"].clone(); b.ask(json!({"do":"practice_issue","project_id":b.project,"id":id,"state":state})).unwrap(); };
        // Closed there, renamed here: both survive.
        outside("step:s2", "closed");
        b.sql("UPDATE goal_steps SET title='Check twice' WHERE id='s2'");
        sync(&b);
        assert_eq!((find(&b, "step:s2")["fields"]["title"].clone(), find(&b, "step:s2")["fields"]["state"].clone()), (json!("Check twice"), json!("closed")));
        // A merge is taken over and never undone from here.
        outside("pr:dakzo/login", "merged");
        sync(&b);
        assert_eq!(find(&b, "pr:dakzo/login")["fields"]["state"], "merged");
        assert!(find(&b, "step:s1")["fields"]["body"].as_str().unwrap().contains("(dakzo/login): merged"));
        // The same field changed differently on both sides.
        {
            let r = find(&b, "roadmap:g");
            let mut fields = r["fields"].clone(); fields["title"] = "Theirs".into();
            Simulated::new(&b.a.inner.db().unwrap(), &b.project).update(r["id"].as_str().unwrap(), &fields).unwrap();
        }
        b.sql("UPDATE goals SET title='Mine' WHERE id='g'");
        let p = sync(&b);
        assert_eq!((p["conflicts"][0]["key"].clone(), p["conflicts"][0]["fields"].clone(), find(&b, "roadmap:g")["fields"]["title"].clone()), (json!("roadmap:g"), json!(["title"]), json!("Theirs")));
        let id = plan(&b, json!(["roadmap:g"]))["action_id"].clone();
        b.ask(json!({"do":"decide","id":id,"approve":true})).unwrap();
        assert_eq!(find(&b, "roadmap:g")["fields"]["title"], "Mine");
        assert_eq!(sync(&b)["conflicts"], json!([]));
    }
    #[test]
    fn a_solved_finding_closes_its_issue_and_a_deleted_record_stays_deleted() {
        let b = seeded();
        sync(&b); sync(&b);
        b.sql("UPDATE checks SET findings='[]',error='CANCELLED'");
        assert_eq!(sync(&b)["changes"], 0, "a failed check proves nothing");
        b.sql("UPDATE checks SET error=NULL");
        sync(&b);
        let f = find(&b, "finding:k1");
        assert_eq!(f["fields"]["state"], "closed");
        assert!(f["fields"]["body"].as_str().unwrap().contains("No longer found"));
        assert_eq!(sync(&b)["changes"], 0);
        b.sql("DELETE FROM simulated WHERE data LIKE '%step:s2%' AND data NOT LIKE '%\"pull_request\"%'");
        let p = sync(&b);
        assert_eq!((p["changes"].clone(), p["removed"][0]["key"].clone()), (json!(0), json!("step:s2")));
        assert_eq!(plan(&b, json!(["step:s2"]))["changes"], 1);
    }
}
