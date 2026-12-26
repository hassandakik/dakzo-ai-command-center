//! Durable assistant data: conversations, message tree, runs, activity,
//! approvals, memory, schedules, artifacts. Separate from the controller
//! journal, whose locked schema and stop state are never modified here.
use rusqlite::{params, types::ValueRef, Connection, OptionalExtension, ToSql};
use serde_json::{json, Map, Value};
use std::{path::Path, time::{Duration, SystemTime, UNIX_EPOCH}};
use uuid::Uuid;

pub(crate) type R<T> = Result<T, &'static str>;
const SCHEMA: &str = "
CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL UNIQUE, instructions TEXT NOT NULL DEFAULT '', archived INTEGER NOT NULL DEFAULT 0, created_ms INTEGER NOT NULL) STRICT;
CREATE TABLE conversations(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id), title TEXT NOT NULL, title_auto INTEGER NOT NULL DEFAULT 1, pinned INTEGER NOT NULL DEFAULT 0, archived INTEGER NOT NULL DEFAULT 0, mode TEXT NOT NULL DEFAULT 'auto', model TEXT NOT NULL DEFAULT '', leaf_id TEXT, created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL) STRICT;
CREATE TABLE messages(id TEXT PRIMARY KEY, conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE, parent_id TEXT REFERENCES messages(id) ON DELETE CASCADE, role TEXT NOT NULL CHECK(role IN('user','assistant')), content TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('done','streaming','stopped','failed','interrupted')), error TEXT, steering TEXT NOT NULL DEFAULT '[]', created_ms INTEGER NOT NULL) STRICT;
CREATE INDEX messages_conversation ON messages(conversation_id,created_ms);
CREATE TABLE attachments(id TEXT PRIMARY KEY, conversation_id TEXT REFERENCES conversations(id) ON DELETE CASCADE, message_id TEXT REFERENCES messages(id) ON DELETE CASCADE, name TEXT NOT NULL, mime TEXT NOT NULL, kind TEXT NOT NULL CHECK(kind IN('text','image','other')), size INTEGER NOT NULL, sha256 TEXT NOT NULL, created_ms INTEGER NOT NULL) STRICT;
CREATE TABLE runs(id TEXT PRIMARY KEY, conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE, message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE, mode TEXT NOT NULL, model TEXT NOT NULL, route TEXT NOT NULL DEFAULT '', status TEXT NOT NULL CHECK(status IN('queued','running','pausing','paused','waiting_approval','completed','failed','cancelled','interrupted')), error TEXT, input_tokens INTEGER NOT NULL DEFAULT 0, output_tokens INTEGER NOT NULL DEFAULT 0, feedback INTEGER NOT NULL DEFAULT 0, created_ms INTEGER NOT NULL, started_ms INTEGER, ended_ms INTEGER) STRICT;
CREATE INDEX runs_conversation ON runs(conversation_id,created_ms);
CREATE TABLE activities(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE, kind TEXT NOT NULL, tool TEXT NOT NULL, title TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('running','done','failed','waiting','cancelled','interrupted')), detail TEXT NOT NULL DEFAULT '', result TEXT NOT NULL DEFAULT '', error TEXT, started_ms INTEGER NOT NULL, ended_ms INTEGER) STRICT;
CREATE INDEX activities_run ON activities(run_id,id);
CREATE TABLE approvals(id TEXT PRIMARY KEY, run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE, conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE, kind TEXT NOT NULL, title TEXT NOT NULL, risk TEXT NOT NULL, detail TEXT NOT NULL, action_sha256 TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('pending','approved','rejected','expired')), note TEXT NOT NULL DEFAULT '', created_ms INTEGER NOT NULL, decided_ms INTEGER) STRICT;
CREATE TABLE edits(id TEXT PRIMARY KEY, run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE, project_id TEXT NOT NULL REFERENCES projects(id), path TEXT NOT NULL, before_sha256 TEXT, after_sha256 TEXT NOT NULL, diff TEXT NOT NULL, state TEXT NOT NULL CHECK(state IN('intent','applied','undone','failed')), created_ms INTEGER NOT NULL) STRICT;
CREATE TABLE artifacts(id TEXT PRIMARY KEY, conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL, project_id TEXT REFERENCES projects(id), run_id TEXT, name TEXT NOT NULL, version INTEGER NOT NULL, mime TEXT NOT NULL, size INTEGER NOT NULL, sha256 TEXT NOT NULL, created_ms INTEGER NOT NULL) STRICT;
CREATE TABLE memories(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id), kind TEXT NOT NULL CHECK(kind IN('preference','fact','rule','lesson','solution')), content TEXT NOT NULL, source TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('proposed','approved')), created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL) STRICT;
CREATE TABLE schedules(id TEXT PRIMARY KEY, name TEXT NOT NULL, prompt TEXT NOT NULL, mode TEXT NOT NULL CHECK(mode IN('ask','plan','review')), project_id TEXT REFERENCES projects(id), kind TEXT NOT NULL CHECK(kind IN('once','interval','daily','weekly')), at_ms INTEGER, minutes INTEGER NOT NULL DEFAULT 0, weekday INTEGER NOT NULL DEFAULT 0, catch_up INTEGER NOT NULL DEFAULT 1, enabled INTEGER NOT NULL DEFAULT 1, next_ms INTEGER, last_ms INTEGER, conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL, created_ms INTEGER NOT NULL) STRICT;
CREATE TABLE notifications(id INTEGER PRIMARY KEY AUTOINCREMENT, severity TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL, conversation_id TEXT, read INTEGER NOT NULL DEFAULT 0, created_ms INTEGER NOT NULL) STRICT;
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
PRAGMA user_version=1;";
/// Each later version is one added script; released scripts never change.
const UPGRADES: &[&str] = &["
CREATE TABLE prompts(id TEXT PRIMARY KEY, name TEXT NOT NULL, content TEXT NOT NULL, updated_ms INTEGER NOT NULL) STRICT;
CREATE TABLE goals(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id), title TEXT NOT NULL, objective TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('draft','running','paused','blocked','done')), created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL) STRICT;
CREATE TABLE goal_steps(id TEXT PRIMARY KEY, goal_id TEXT NOT NULL REFERENCES goals(id) ON DELETE CASCADE, position INTEGER NOT NULL, title TEXT NOT NULL, prompt TEXT NOT NULL, mode TEXT NOT NULL CHECK(mode IN('ask','plan','execute','review')), depends TEXT NOT NULL DEFAULT '[]', status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN('pending','running','done','failed')), conversation_id TEXT, run_id TEXT, error TEXT, UNIQUE(goal_id,position)) STRICT;
PRAGMA user_version=2;", "
ALTER TABLE memories ADD COLUMN files TEXT NOT NULL DEFAULT '[]';
ALTER TABLE memories ADD COLUMN revision TEXT;
ALTER TABLE memories ADD COLUMN superseded_by TEXT;
CREATE TABLE memory_pairs(a TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE, b TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE, PRIMARY KEY(a,b)) STRICT;
CREATE TABLE imports(source TEXT NOT NULL, external_id TEXT NOT NULL, digest TEXT NOT NULL, conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE, file TEXT NOT NULL, redacted INTEGER NOT NULL, created_ms INTEGER NOT NULL, PRIMARY KEY(source,external_id,digest)) STRICT;
CREATE INDEX imports_conversation ON imports(conversation_id);
PRAGMA user_version=3;", "
CREATE TABLE checks(project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE, every INTEGER NOT NULL DEFAULT 0, online INTEGER NOT NULL DEFAULT 0, max_lines INTEGER NOT NULL DEFAULT 800, next_ms INTEGER, checked_ms INTEGER, files INTEGER NOT NULL DEFAULT 0, findings TEXT NOT NULL DEFAULT '[]', ignored TEXT NOT NULL DEFAULT '[]', error TEXT, online_error TEXT) STRICT;
CREATE TABLE app_lock(id INTEGER PRIMARY KEY CHECK(id=1), passcode TEXT NOT NULL, recovery TEXT NOT NULL, minutes INTEGER NOT NULL, failures INTEGER NOT NULL, until_ms INTEGER NOT NULL) STRICT;
PRAGMA user_version=4;", "
CREATE TABLE service_actions(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id), kind TEXT NOT NULL, subject TEXT NOT NULL, title TEXT NOT NULL, detail TEXT NOT NULL, sha256 TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('pending','running','done','failed','rejected','expired','unknown')), allowed_by TEXT NOT NULL DEFAULT '', result TEXT NOT NULL DEFAULT '{}', error TEXT, created_ms INTEGER NOT NULL, decided_ms INTEGER, ended_ms INTEGER) STRICT;
CREATE INDEX service_actions_project ON service_actions(project_id,created_ms);
CREATE TABLE service_grants(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id), kind TEXT NOT NULL, scope TEXT NOT NULL, uses INTEGER NOT NULL, used INTEGER NOT NULL DEFAULT 0, until_ms INTEGER NOT NULL, revoked INTEGER NOT NULL DEFAULT 0, created_ms INTEGER NOT NULL) STRICT;
CREATE TABLE service_links(project_id TEXT NOT NULL REFERENCES projects(id), service TEXT NOT NULL, local_key TEXT NOT NULL, external_id TEXT NOT NULL, data TEXT NOT NULL, synced_ms INTEGER NOT NULL, PRIMARY KEY(project_id,service,local_key), UNIQUE(project_id,service,external_id)) STRICT;
CREATE TABLE service_targets(id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id), provider TEXT NOT NULL, resource TEXT NOT NULL, name TEXT NOT NULL, environment TEXT NOT NULL CHECK(environment IN('development','staging','production')), branch TEXT NOT NULL DEFAULT '', automatic INTEGER NOT NULL DEFAULT 0, created_ms INTEGER NOT NULL, UNIQUE(provider,resource)) STRICT;
CREATE TABLE releases(id TEXT PRIMARY KEY, target_id TEXT NOT NULL REFERENCES service_targets(id) ON DELETE CASCADE, action_id TEXT REFERENCES service_actions(id), external_id TEXT NOT NULL, revision TEXT NOT NULL, settings TEXT NOT NULL DEFAULT '{}', status TEXT NOT NULL CHECK(status IN('building','live','failed','replaced','rolled_back')), health TEXT NOT NULL DEFAULT 'unknown' CHECK(health IN('unknown','healthy','unhealthy')), cause TEXT NOT NULL DEFAULT '{}', created_ms INTEGER NOT NULL) STRICT;
CREATE INDEX releases_target ON releases(target_id,created_ms);
CREATE TABLE emails(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id), conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL, recipients TEXT NOT NULL, subject TEXT NOT NULL, body TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN('draft','sent')), created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL, sent_ms INTEGER) STRICT;
CREATE TABLE deliveries(project_id TEXT PRIMARY KEY REFERENCES projects(id), next_number INTEGER NOT NULL DEFAULT 1, requirements TEXT NOT NULL DEFAULT '[]', evidence TEXT NOT NULL DEFAULT '{}', accepted TEXT, updated_ms INTEGER NOT NULL) STRICT;
CREATE TABLE simulated(service TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY(service,id)) STRICT;
PRAGMA user_version=5;", "
CREATE TABLE project_data(project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE, kind TEXT NOT NULL, data TEXT NOT NULL, updated_ms INTEGER NOT NULL, PRIMARY KEY(project_id,kind)) STRICT;
CREATE TABLE records(id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id) ON DELETE CASCADE, conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL, kind TEXT NOT NULL, name TEXT NOT NULL, state TEXT NOT NULL DEFAULT '', data TEXT NOT NULL, created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL) STRICT;
CREATE INDEX records_kind ON records(kind,project_id,updated_ms);
CREATE TABLE audit(seq INTEGER PRIMARY KEY, ms INTEGER NOT NULL, kind TEXT NOT NULL, subject TEXT NOT NULL, detail TEXT NOT NULL, previous TEXT NOT NULL, sha256 TEXT NOT NULL) STRICT;
CREATE TRIGGER audit_no_change BEFORE UPDATE ON audit BEGIN SELECT RAISE(ABORT,'audit'); END;
CREATE TRIGGER audit_no_delete BEFORE DELETE ON audit BEGIN SELECT RAISE(ABORT,'audit'); END;
CREATE TABLE triggers(id TEXT PRIMARY KEY, name TEXT NOT NULL, prompt TEXT NOT NULL, mode TEXT NOT NULL CHECK(mode IN('ask','plan','review')), project_id TEXT REFERENCES projects(id), kind TEXT NOT NULL CHECK(kind IN('calendar','event')), rule TEXT NOT NULL, catch_up INTEGER NOT NULL DEFAULT 1, enabled INTEGER NOT NULL DEFAULT 1, next_ms INTEGER, last_ms INTEGER, seen TEXT NOT NULL DEFAULT '', conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL, created_ms INTEGER NOT NULL) STRICT;
PRAGMA user_version=6;", "
CREATE TABLE email_files(id TEXT PRIMARY KEY, email_id TEXT NOT NULL REFERENCES emails(id) ON DELETE CASCADE, name TEXT NOT NULL, size INTEGER NOT NULL, sha256 TEXT NOT NULL, level TEXT NOT NULL, data BLOB NOT NULL, created_ms INTEGER NOT NULL) STRICT;
CREATE INDEX email_files_email ON email_files(email_id);
PRAGMA user_version=7;"];
pub(crate) const VERSION: i64 = 1 + UPGRADES.len() as i64;

/// The schema of an empty database of one version, used to vet a backup.
pub(crate) fn shape(db: &Connection) -> R<Vec<Value>> { rows(db, "SELECT type,name,sql FROM sqlite_schema WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND name<>'bundle' ORDER BY type,name", &[]) }
pub(crate) fn blank(version: i64) -> R<Connection> {
    let db = Connection::open_in_memory().map_err(db_err)?;
    fill(&db, version)?;
    Ok(db)
}
/// Creates the tables of one version in an empty database.
pub(crate) fn fill(db: &Connection, version: i64) -> R<()> {
    db.execute_batch(SCHEMA).map_err(db_err)?;
    for script in &UPGRADES[..version as usize - 1] { db.execute_batch(script).map_err(db_err)? }
    Ok(())
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis().min(i64::MAX as u128) as i64).unwrap_or(0)
}
pub(crate) fn id() -> String { Uuid::new_v4().to_string() }
pub(crate) fn db_err(e: rusqlite::Error) -> &'static str {
    match e.sqlite_error_code() { Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase) => "ASSISTANT_STORE_DAMAGED", _ => "ASSISTANT_STORE_FAILED" }
}

pub(crate) fn open(path: &Path) -> R<Connection> {
    let mut db = super::vault::connect(path)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(db_err)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;").map_err(db_err)?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db_err)?;
    if version > VERSION { return Err("ASSISTANT_STORE_NEWER_VERSION") }
    let check: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(db_err)?;
    if check != "ok" { return Err("ASSISTANT_STORE_DAMAGED") }
    if version < VERSION {
        if version > 0 {
            // Keep the data as the previous version wrote it.
            let old = path.with_extension(format!("v{version}.sqlite"));
            if !old.exists() { db.execute("VACUUM INTO ?1", [old.to_string_lossy()]).map_err(db_err)?; }
        }
        let t = db.transaction().map_err(db_err)?;
        if version == 0 { t.execute_batch(SCHEMA).map_err(db_err)? }
        for script in &UPGRADES[version.max(1) as usize - 1..] { t.execute_batch(script).map_err(db_err)? }
        t.commit().map_err(db_err)?;
    }
    recover(&mut db)?;
    Ok(db)
}

/// Work that was in flight when the process ended has an unknown outcome.
/// It is reported as interrupted and never replayed automatically.
fn recover(db: &mut Connection) -> R<()> {
    let now = now_ms();
    let t = db.transaction().map_err(db_err)?;
    // A text for a cloud AI may have arrived, so nothing goes on with it by itself.
    t.execute("UPDATE messages SET status='failed',error='CLOUD_UNSURE' WHERE status='streaming' AND id IN(SELECT message_id FROM runs WHERE route LIKE 'cloud:%')", []).map_err(db_err)?;
    t.execute("UPDATE runs SET status='failed',error='CLOUD_UNSURE',ended_ms=?1 WHERE ended_ms IS NULL AND route LIKE 'cloud:%'", [now]).map_err(db_err)?;
    t.execute("UPDATE records SET state='failed',data=json_set(data,'$.error','CLOUD_UNSURE') WHERE kind IN('cloud_chat','cloud_review','cloud_handover') AND state='sending'", []).map_err(db_err)?;
    t.execute("UPDATE messages SET status='interrupted',error='INTERRUPTED' WHERE status='streaming'", []).map_err(db_err)?;
    t.execute("UPDATE activities SET status='interrupted',ended_ms=?1 WHERE status IN('running','waiting')", [now]).map_err(db_err)?;
    t.execute("UPDATE approvals SET status='expired',decided_ms=?1 WHERE status='pending'", [now]).map_err(db_err)?;
    let n = t.execute("UPDATE runs SET status='interrupted',error='INTERRUPTED',ended_ms=?1 WHERE ended_ms IS NULL", [now]).map_err(db_err)?;
    // A step whose run was never recorded cannot be known to have started.
    t.execute("UPDATE goal_steps SET status='failed',error='INTERRUPTED' WHERE status='running' AND run_id IS NULL", []).map_err(db_err)?;
    // A change outside DAKZO may or may not have arrived; it is never repeated by itself.
    t.execute("UPDATE service_actions SET status='unknown',error='INTERRUPTED',ended_ms=?1 WHERE status='running'", [now]).map_err(db_err)?;
    if n > 0 {
        t.execute("INSERT INTO notifications(severity,title,body,created_ms) VALUES('warning','Interrupted work',?1,?2)",
            params![format!("{n} task(s) were still running when DAKZO closed. Their recorded activity is kept; use Continue to go on from there."), now]).map_err(db_err)?;
    }
    t.commit().map_err(db_err)
}

/// Rows as JSON objects keyed by column name.
pub(crate) fn rows(db: &Connection, sql: &str, args: &[&dyn ToSql]) -> R<Vec<Value>> {
    let mut statement = db.prepare_cached(sql).map_err(db_err)?;
    let names: Vec<String> = statement.column_names().iter().map(|s| s.to_string()).collect();
    let mut found = statement.query(args).map_err(db_err)?;
    let mut out = Vec::new();
    while let Some(row) = found.next().map_err(db_err)? {
        let mut map = Map::new();
        for (i, name) in names.iter().enumerate() {
            let value = match row.get_ref(i).map_err(db_err)? {
                ValueRef::Null | ValueRef::Blob(_) => Value::Null,
                ValueRef::Integer(n) => n.into(),
                ValueRef::Real(n) => n.into(),
                ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned().into(),
            };
            map.insert(name.clone(), value);
        }
        out.push(Value::Object(map));
    }
    Ok(out)
}
pub(crate) fn row(db: &Connection, sql: &str, args: &[&dyn ToSql]) -> R<Value> {
    rows(db, sql, args)?.into_iter().next().ok_or("NOT_FOUND")
}
pub(crate) fn exec(db: &Connection, sql: &str, args: &[&dyn ToSql]) -> R<usize> {
    db.prepare_cached(sql).and_then(|mut s| s.execute(args)).map_err(db_err)
}
pub(crate) fn one(db: &Connection, sql: &str, args: &[&dyn ToSql]) -> R<()> {
    if exec(db, sql, args)? == 1 { Ok(()) } else { Err("NOT_FOUND") }
}

const COLUMNS: &str = "SELECT c.id,c.project_id,c.title,c.pinned,c.archived,c.mode,c.model,c.updated_ms,
        (SELECT status FROM runs r WHERE r.conversation_id=c.id ORDER BY r.created_ms DESC,r.rowid DESC LIMIT 1) AS run_status,
        (SELECT substr(json_extract(value,'$.text'),1,300) FROM settings WHERE key='summary:'||c.id) AS summary FROM conversations c";
pub(crate) fn by_ids(db: &Connection, ids: &[String]) -> R<Vec<Value>> {
    ids.iter().filter_map(|id| rows(db, &format!("{COLUMNS} WHERE c.id=?1"), &[id]).map(|mut r| r.pop()).transpose()).collect()
}
pub(crate) fn conversations(db: &Connection, query: &str) -> R<Vec<Value>> {
    let query = query.trim();
    if query.is_empty() {
        return rows(db, &format!("{COLUMNS} WHERE c.archived=0 ORDER BY c.pinned DESC,c.updated_ms DESC LIMIT 1000"), &[]);
    }
    let like = format!("%{}%", query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    rows(db, &format!("{COLUMNS} WHERE c.title LIKE ?1 ESCAPE '\\' OR summary LIKE ?1 ESCAPE '\\' OR EXISTS(SELECT 1 FROM messages m WHERE m.conversation_id=c.id AND m.content LIKE ?1 ESCAPE '\\') ORDER BY c.title LIKE ?1 ESCAPE '\\' DESC,c.updated_ms DESC LIMIT 200"), &[&like])
}

pub(crate) fn new_conversation(db: &Connection, project: Option<&str>, mode: &str, model: &str) -> R<String> {
    let id = id();
    let now = now_ms();
    exec(db, "INSERT INTO conversations(id,project_id,title,mode,model,created_ms,updated_ms) VALUES(?1,?2,'New chat',?3,?4,?5,?5)", &[&id, &project, &mode, &model, &now])?;
    Ok(id)
}

/// Active branch, oldest first, each with its sibling ids for the switcher.
pub(crate) fn branch(db: &Connection, conversation: &str, leaf: Option<&str>) -> R<Vec<Value>> {
    let leaf: Option<String> = match leaf {
        Some(v) => Some(v.into()),
        None => db.query_row("SELECT leaf_id FROM conversations WHERE id=?1", [conversation], |r| r.get(0)).optional().map_err(db_err)?.ok_or("NOT_FOUND")?,
    };
    let mut all = rows(db, "WITH RECURSIVE path(id,depth) AS (SELECT id,0 FROM messages WHERE id=?2 AND conversation_id=?1
        UNION ALL SELECT m.parent_id,p.depth+1 FROM path p JOIN messages m ON m.id=p.id WHERE m.parent_id IS NOT NULL)
        SELECT m.id,m.parent_id,m.role,m.content,m.status,m.error,m.steering,m.created_ms FROM path p JOIN messages m ON m.id=p.id ORDER BY p.depth DESC", &[&conversation, &leaf])?;
    for message in &mut all {
        let parent = message["parent_id"].as_str().map(str::to_owned);
        let role = message["role"].as_str().unwrap_or("").to_owned();
        let siblings = rows(db, "SELECT id FROM messages WHERE conversation_id=?1 AND parent_id IS ?2 AND role=?3 ORDER BY created_ms,rowid", &[&conversation, &parent, &role])?;
        message["siblings"] = siblings.into_iter().map(|v| v["id"].clone()).collect();
        let key = message["id"].as_str().unwrap_or("").to_owned();
        message["attachments"] = rows(db, "SELECT id,name,mime,kind,size FROM attachments WHERE message_id=?1 ORDER BY rowid", &[&key])?.into();
        message["steering"] = message["steering"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!([]));
    }
    Ok(all)
}

/// Newest leaf below a message, used when switching to a sibling branch.
pub(crate) fn deepest(db: &Connection, message: &str) -> R<String> {
    db.query_row("WITH RECURSIVE tree(id,created_ms,depth) AS (SELECT id,created_ms,0 FROM messages WHERE id=?1
        UNION ALL SELECT m.id,m.created_ms,t.depth+1 FROM messages m JOIN tree t ON m.parent_id=t.id)
        SELECT t.id FROM tree t WHERE NOT EXISTS(SELECT 1 FROM messages c WHERE c.parent_id=t.id) ORDER BY t.created_ms DESC,t.depth DESC LIMIT 1", [message], |r| r.get(0)).optional().map_err(db_err)?.ok_or("NOT_FOUND")
}

pub(crate) fn runs(db: &Connection, conversation: &str) -> R<Vec<Value>> {
    let mut all = rows(db, "SELECT * FROM runs WHERE conversation_id=?1 ORDER BY created_ms,rowid", &[&conversation])?;
    for run in &mut all {
        let id = run["id"].as_str().unwrap_or("").to_owned();
        run["activities"] = rows(db, "SELECT * FROM activities WHERE run_id=?1 ORDER BY id", &[&id])?.into();
        run["approvals"] = rows(db, "SELECT * FROM approvals WHERE run_id=?1 ORDER BY created_ms,rowid", &[&id])?.into_iter().map(parse_detail).collect();
        run["edits"] = rows(db, "SELECT id,path,diff,state,created_ms FROM edits WHERE run_id=?1 ORDER BY created_ms,rowid", &[&id])?.into();
        run["proof"] = super::proof::of(run["activities"].as_array().map(Vec::as_slice).unwrap_or_default(), run["edits"].as_array().map(Vec::as_slice).unwrap_or_default());
        run["artifacts"] = rows(db, "SELECT id,name,version,mime,size FROM artifacts WHERE run_id=?1 ORDER BY created_ms,rowid", &[&id])?.into();
    }
    Ok(all)
}
pub(crate) fn parse_detail(mut value: Value) -> Value {
    value["detail"] = value["detail"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
    value
}

pub(crate) fn setting(db: &Connection, key: &str) -> Option<String> {
    db.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional().ok().flatten()
}
pub(crate) fn notify(db: &Connection, severity: &str, title: &str, body: &str, conversation: Option<&str>) -> R<()> {
    exec(db, "INSERT INTO notifications(severity,title,body,conversation_id,created_ms) VALUES(?1,?2,?3,?4,?5)", &[&severity, &title, &body, &conversation, &now_ms()]).map(|_| ())
}

/// Next local-time occurrence strictly after `after`, using SQLite's local
/// timezone rules so daylight-saving changes keep the wall-clock time.
pub(crate) fn next_run(db: &Connection, kind: &str, at: Option<i64>, minutes: i64, weekday: i64, after: i64) -> R<Option<i64>> {
    match kind {
        "once" => Ok(at.filter(|t| *t > after)),
        "interval" => {
            if !(15..=43_200).contains(&minutes) { return Err("SCHEDULE_REJECTED") }
            Ok(Some(after + minutes * 60_000))
        }
        "daily" | "weekly" => {
            if !(0..1440).contains(&minutes) || !(0..7).contains(&weekday) { return Err("SCHEDULE_REJECTED") }
            for day in 0..=8 {
                let (seconds, dow): (i64, i64) = db.query_row(
                    "SELECT CAST(strftime('%s',d,'utc') AS INTEGER),CAST(strftime('%w',d) AS INTEGER) FROM (SELECT datetime(?1/1000,'unixepoch','localtime','start of day','+'||?2||' days','+'||?3||' minutes') AS d)",
                    params![after, day, minutes], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?;
                if seconds * 1000 > after && (kind == "daily" || dow == weekday) { return Ok(Some(seconds * 1000)) }
            }
            Err("SCHEDULE_REJECTED")
        }
        _ => Err("SCHEDULE_REJECTED"),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn memory() -> Connection {
        let mut db = blank(VERSION).unwrap();
        recover(&mut db).unwrap();
        db
    }
    fn message(db: &Connection, c: &str, parent: Option<&str>, role: &str, text: &str, at: i64) -> String {
        let m = id();
        exec(db, "INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES(?1,?2,?3,?4,?5,'done',?6)", &[&m, &c, &parent, &role, &text, &at]).unwrap();
        exec(db, "UPDATE conversations SET leaf_id=?2 WHERE id=?1", &[&c, &m]).unwrap();
        m
    }
    #[test]
    fn edited_messages_create_switchable_branches() {
        let db = memory();
        let c = new_conversation(&db, None, "auto", "").unwrap();
        let u1 = message(&db, &c, None, "user", "first", 1);
        let a1 = message(&db, &c, Some(&u1), "assistant", "answer", 2);
        let u2 = message(&db, &c, None, "user", "edited", 3);
        let now = branch(&db, &c, None).unwrap();
        assert_eq!(now.len(), 1);
        assert_eq!(now[0]["siblings"], json!([u1, u2]));
        assert_eq!(deepest(&db, &u1).unwrap(), a1);
        assert_eq!(branch(&db, &c, Some(&a1)).unwrap()[1]["content"], "answer");
    }
    #[test]
    fn search_covers_message_text_and_treats_wildcards_literally() {
        let db = memory();
        let c = new_conversation(&db, None, "ask", "").unwrap();
        message(&db, &c, None, "user", "كيف حالك 100% sure", 1);
        assert_eq!(conversations(&db, "حالك").unwrap().len(), 1);
        assert_eq!(conversations(&db, "100%").unwrap().len(), 1);
        assert_eq!(conversations(&db, "1_0").unwrap().len(), 0);
    }
    #[test]
    fn restart_marks_unfinished_work_interrupted_and_expires_approvals() {
        let path = std::env::temp_dir().join(format!("dakzo-assistant-{}.sqlite", id()));
        {
            let db = open(&path).unwrap();
            let c = new_conversation(&db, None, "execute", "").unwrap();
            let m = message(&db, &c, None, "assistant", "partial", 1);
            exec(&db, "UPDATE messages SET status='streaming' WHERE id=?1", &[&m]).unwrap();
            exec(&db, "INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms) VALUES('r',?1,?2,'execute','m','waiting_approval',1)", &[&c, &m]).unwrap();
            exec(&db, "INSERT INTO approvals(id,run_id,conversation_id,kind,title,risk,detail,action_sha256,status,created_ms) VALUES('a','r',?1,'edit','t','low','{}','x','pending',1)", &[&c]).unwrap();
        }
        let db = open(&path).unwrap();
        let get = |sql: &str| db.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(get("SELECT status FROM runs"), "interrupted");
        assert_eq!(get("SELECT status FROM approvals"), "expired");
        assert_eq!(get("SELECT status||content FROM messages"), "interruptedpartial");
        assert_eq!(rows(&db, "SELECT * FROM notifications", &[]).unwrap().len(), 1);
        drop(db);
        for s in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{s}", path.display())); }
    }
    #[test]
    fn an_older_store_is_upgraded_and_its_original_kept() {
        let dir = std::env::temp_dir().join(format!("dakzo-upgrade-{}", id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("assistant.sqlite");
        {
            let old = Connection::open(&path).unwrap();
            old.execute_batch(SCHEMA).unwrap();
            new_conversation(&old, None, "ask", "").unwrap();
        }
        let db = open(&path).unwrap();
        assert_eq!(shape(&db).unwrap(), shape(&blank(VERSION).unwrap()).unwrap());
        assert_eq!(conversations(&db, "").unwrap().len(), 1);
        assert_eq!(conversations(&Connection::open(dir.join("assistant.v1.sqlite")).unwrap(), "").unwrap().len(), 1);
        drop(db);
        assert!(open(&path).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn schedules_move_strictly_forward() {
        let db = memory();
        let now = now_ms();
        let day = next_run(&db, "daily", None, 9 * 60, 0, now).unwrap().unwrap();
        assert!(day > now && day - now <= 25 * 3_600_000);
        assert!(next_run(&db, "daily", None, 9 * 60, 0, day).unwrap().unwrap() > day);
        let week = next_run(&db, "weekly", None, 0, 3, now).unwrap().unwrap();
        assert!(week > now && week - now <= 8 * 86_400_000);
        assert_eq!(next_run(&db, "once", Some(now - 1), 0, 0, now).unwrap(), None);
        assert!(next_run(&db, "interval", None, 1, 0, now).is_err());
    }
}
