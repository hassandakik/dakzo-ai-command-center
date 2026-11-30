#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;
use uuid::Uuid;

const MIGRATION: &str = include_str!("../migrations/0001_foundation.sql");
const PROJECT: &str = "synthetic-preview";
const MANIFEST: &str = "fixture-v1:alpha.txt,beta.txt,gamma.txt";
const BLOCKER: &str = "IMPLEMENTATION_AND_CONTAINMENT_GATES_OPEN";
fn hash(s: &str) -> String { format!("{:x}", Sha256::digest(s.as_bytes())) }
fn now(c: &Connection) -> rusqlite::Result<String> { c.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0)) }
fn init(c: &mut Connection) -> rusqlite::Result<()> {
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA busy_timeout=5000;")?;
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v == 0 {
        let n: i64 = c.query_row("SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'", [], |r| r.get(0))?;
        if n != 0 { return Err(rusqlite::Error::InvalidQuery); }
        let result = (|| {
            c.execute_batch(MIGRATION)?;
            c.execute("INSERT INTO schema_migrations VALUES(1,'0001_foundation',?1,?2)", params![now(c)?,hash(MIGRATION)])?;
            c.execute_batch("COMMIT")
        })();
        if result.is_err() { let _ = c.execute_batch("ROLLBACK"); }
        result?;
    } else if v != 1 { return Err(rusqlite::Error::InvalidQuery); }
    let digest: String = c.query_row("SELECT migration_sha256 FROM schema_migrations WHERE version=1", [], |r| r.get(0))?;
    if digest != hash(MIGRATION) { return Err(rusqlite::Error::InvalidQuery); }
    let integrity: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if integrity != "ok" || c.query_row("SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)", [], |r| r.get::<_,i64>(0))? != 0 { return Err(rusqlite::Error::InvalidQuery); }
    let t = c.transaction()?;
    t.execute("UPDATE supervisor_state SET stop_latched=1, boot_id=?1, automation_state='UNCERTAIN' WHERE singleton=1", [Uuid::new_v4().to_string()])?;
    t.execute("INSERT OR IGNORE INTO projects VALUES(?1,'Synthetic preview','synthetic://fixed-fixture',NULL,'SYNTHETIC','ACTIVE',1)", [PROJECT])?;
    t.execute("INSERT OR IGNORE INTO policies VALUES(?1,1,?2,'preview-only',?3,NULL)", params![PROJECT,hash(BLOCKER),now(&t)?])?;
    t.execute("INSERT OR IGNORE INTO objectives VALUES(?1,'preview','Synthetic file count')", [PROJECT])?;
    t.execute("INSERT OR IGNORE INTO plans VALUES(?1,'preview','preview',1,?2)", params![PROJECT,hash(MANIFEST)])?;
    t.commit()?;
    ensure_recent_task_index(c)
}
// Additive index only, after the existing stop-latch transaction commits.
// Leave the accepted schema migration, version and task semantics unchanged.
const RECENT_TASK_INDEX: &str = "CREATE INDEX tasks_recent_11d ON tasks(project_id,created_utc DESC,id DESC)";
const RECENT_TASK_SQL: &str = "SELECT id,state,blocker_code,state_version FROM tasks WHERE project_id=?1 ORDER BY created_utc DESC,id DESC LIMIT 100";
fn ensure_recent_task_index(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch("CREATE INDEX IF NOT EXISTS tasks_recent_11d ON tasks(project_id,created_utc DESC,id DESC)")?;
    let sql: String = c.query_row("SELECT sql FROM sqlite_master WHERE type='index' AND name='tasks_recent_11d' AND tbl_name='tasks'", [], |r| r.get(0))?;
    if sql != RECENT_TASK_INDEX { return Err(rusqlite::Error::InvalidQuery); }
    Ok(())
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Task { id: String, state: String, blocker: Option<String>, version: i64 }
fn list(c: &Connection) -> rusqlite::Result<Vec<Task>> {
    let mut s = c.prepare_cached(RECENT_TASK_SQL)?;
    let rows = s.query_map([PROJECT], |r| Ok(Task{id:r.get(0)?,state:r.get(1)?,blocker:r.get(2)?,version:r.get(3)?}))?;
    rows.collect()
}
fn submit(c: &mut Connection, key: &str) -> rusqlite::Result<String> {
    if Uuid::parse_str(key).map(|u| u.to_string()!=key).unwrap_or(true) { return Err(rusqlite::Error::InvalidQuery); }
    let t = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let digest = hash(MANIFEST);
    let previous: Option<(String,String)> = t.query_row("SELECT task_id,request_hash FROM task_submissions WHERE project_id=?1 AND actor='preview-ui' AND idempotency_key=?2",params![PROJECT,key],|r| Ok((r.get(0)?,r.get(1)?))).optional()?;
    if let Some((id,old)) = previous { if old != digest {return Err(rusqlite::Error::InvalidQuery)} t.commit()?; return Ok(id); }
    let id = Uuid::new_v4().to_string(); let ts = now(&t)?;
    t.execute("INSERT INTO tasks(project_id,id,plan_id,plan_revision,kind,state,created_utc,updated_utc,max_attempts,max_runtime_ms) VALUES(?1,?2,'preview',1,'SYNTHETIC_FILE_COUNT','CREATED',?3,?3,1,1000)",params![PROJECT,id,ts])?;
    t.execute("UPDATE tasks SET state='PLANNING',state_version=1 WHERE project_id=?1 AND id=?2 AND state='CREATED'",params![PROJECT,id])?;
    t.execute("UPDATE tasks SET state='BLOCKED',state_version=2,blocker_code=?3 WHERE project_id=?1 AND id=?2 AND state='PLANNING'",params![PROJECT,id,BLOCKER])?;
    t.execute("INSERT INTO task_submissions VALUES(?1,'preview-ui',?2,?3,?4)",params![PROJECT,key,digest,id])?;
    t.commit()?; Ok(id)
}
mod controller;
mod security11a;
#[cfg(test)]
mod security11b;
mod supervisor;
#[cfg(test)]
mod performance11d;
mod integration;
mod dashboard;
mod model_http;
mod model_lab;
mod repository_review;
mod repository_live;
mod real_source_review;
mod patch_dashboard;
#[cfg(any(test,all(windows,debug_assertions)))]
#[cfg_attr(not(test),allow(dead_code,unused_imports))]
mod repository_lab;
use controller::{Client, Request, Reply};
use std::sync::Mutex;

struct Controller(Mutex<Client>);
#[derive(Deserialize)] #[serde(deny_unknown_fields)]
struct SubmitRequest { api_version: u32, idempotency_key: String }
#[derive(Serialize)] struct Error { code: &'static str }
fn error() -> Error { Error{code:"PREVIEW_REQUEST_REJECTED"} }

#[tauri::command]
fn dashboard_snapshot(state: tauri::State<'_,Controller>) -> Result<controller::Snapshot,Error> {
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::DashboardSnapshot{}).map_err(|_|error())? {
        Reply::Snapshot{snapshot}=>Ok(snapshot), _=>Err(error())
    }
}

#[tauri::command]
fn task_list(state: tauri::State<'_,Controller>) -> Result<Vec<Task>,Error> {
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::List{}).map_err(|_|error())? {
        Reply::Tasks{tasks}=>Ok(tasks), _=>Err(error())
    }
}
#[tauri::command]
fn task_submit(state: tauri::State<'_,Controller>, request: SubmitRequest) -> Result<String,Error> {
    if request.api_version!=1 {return Err(error())}
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::Submit{key:request.idempotency_key}).map_err(|_|error())? {
        Reply::Submitted{id}=>Ok(id), _=>Err(error())
    }
}

#[tauri::command]
fn supervisor_status(state: tauri::State<'_,Controller>) -> Result<supervisor::Status,Error> {
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::Status{}).map_err(|_|error())? {
        Reply::Supervisor{status}=>Ok(status), _=>Err(error())
    }
}
#[tauri::command]
fn supervisor_stop(state: tauri::State<'_,Controller>) -> Result<supervisor::Status,Error> {
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::Stop{}).map_err(|_|error())? {
        Reply::Supervisor{status}=>Ok(status), _=>Err(error())
    }
}

#[tauri::command]
fn integration_history(state: tauri::State<'_,Controller>) -> Result<Vec<integration::LabResult>,Error> {
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::IntegrationHistory{}).map_err(|_|error())? {
        Reply::IntegrationHistory{runs}=>Ok(runs), _=>Err(error())
    }
}
#[derive(Deserialize)] #[serde(deny_unknown_fields)]
struct DashboardRequest{api_version:u32,run_id:String,generation:i64}
#[tauri::command]
fn dashboard_status(state:tauri::State<'_,Controller>)->Result<Option<dashboard::View>,Error>{
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::DashboardStatus{}).map_err(|_|error())?{
        Reply::Dashboard{view}=>Ok(view),_=>Err(error())
    }
}
#[tauri::command]
fn dashboard_start(state:tauri::State<'_,Controller>,request:DashboardRequest)->Result<dashboard::View,Error>{
    if request.api_version!=1{return Err(error())}
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::DashboardStart{run_id:request.run_id,generation:request.generation}).map_err(|_|error())?{
        Reply::Dashboard{view:Some(view)}=>Ok(view),_=>Err(error())
    }
}
#[derive(Deserialize)] #[serde(deny_unknown_fields)]
struct ModelRequest{api_version:u32,run_id:String,generation:i64}
#[tauri::command]
fn model_status(state:tauri::State<'_,Controller>)->Result<Option<model_lab::View>,Error>{
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::ModelStatus{}).map_err(|_|error())?{
        Reply::Model{view}=>Ok(view),_=>Err(error())
    }
}
#[tauri::command]
fn model_start(state:tauri::State<'_,Controller>,request:ModelRequest)->Result<model_lab::View,Error>{
    if request.api_version!=1{return Err(error())}
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::ModelStart{run_id:request.run_id,generation:request.generation}).map_err(|_|error())?{
        Reply::Model{view:Some(view)}=>Ok(view),_=>Err(error())
    }
}
#[tauri::command]
fn repository_status(state:tauri::State<'_,Controller>)->Result<Option<repository_review::View>,Error>{
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::RepositoryStatus{}).map_err(|_|error())?{
        Reply::Repository{view}=>Ok(view),_=>Err(error())
    }
}
#[tauri::command]
fn repository_live_status(state:tauri::State<'_,Controller>)->Result<Option<repository_live::View>,Error>{
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::RepositoryLiveStatus{}).map_err(|_|error())?{
        Reply::RepositoryLive{view}=>Ok(view),_=>Err(error())
    }
}
#[tauri::command]
fn repository_live_start(state:tauri::State<'_,Controller>,request:ModelRequest)->Result<repository_live::View,Error>{
    if request.api_version!=1{return Err(error())}
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::RepositoryLiveStart{run_id:request.run_id,generation:request.generation}).map_err(|_|error())?{
        Reply::RepositoryLive{view:Some(view)}=>Ok(view),_=>Err(error())
    }
}
#[tauri::command]
fn real_source_status(state:tauri::State<'_,Controller>)->Result<Option<real_source_review::View>,Error>{
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::RealSourceStatus{}).map_err(|_|error())?{
        Reply::RealSource{view}=>Ok(view),_=>Err(error())
    }
}
#[derive(Deserialize)] #[serde(deny_unknown_fields)]
struct PatchRequest{api_version:u32,run_id:String,approval_sha256:String,generation:i64,action:patch_dashboard::Action}
#[tauri::command]
fn patch_status(state:tauri::State<'_,Controller>)->Result<Option<patch_dashboard::View>,Error>{
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::PatchStatus{}).map_err(|_|error())?{
        Reply::Patch{view}=>Ok(view),_=>Err(error())
    }
}
#[tauri::command]
fn patch_action(state:tauri::State<'_,Controller>,request:PatchRequest)->Result<patch_dashboard::View,Error>{
    if request.api_version!=1{return Err(error())}
    let mut client=state.0.lock().map_err(|_|error())?;
    match client.call(Request::PatchAction{run_id:request.run_id,approval_sha256:request.approval_sha256,
        generation:request.generation,action:request.action}).map_err(|_|error())?{
        Reply::Patch{view:Some(view)}=>Ok(view),_=>Err(error())
    }
}
fn main() {
    let args:Vec<_>=std::env::args_os().collect();
    if args.get(1).map(|a|a=="--synthetic-controller")==Some(true) {
        if args.len()!=3 {std::process::exit(2)}
        let result=controller::serve(std::path::Path::new(&args[2]));
        std::process::exit(if result.is_ok(){0}else{1});
    }
    // This separate packaging candidate has no debug GUI. The accepted 11E
    // checkout remains the owner-run lab source. Release embeds local assets.
    #[cfg(debug_assertions)]
    std::process::exit(2);
    #[cfg(not(debug_assertions))]
    {
        if args.len()!=1 || tauri::is_dev() || !controller::release11f_environment_clean() { std::process::exit(2); }
        let context=tauri::generate_context!();
        let config=context.config();
        if config.identifier!="com.dakzo.releasepreview11f" || config.app.windows.len()!=1 || config.app.windows[0].create || config.app.windows[0].label!="main" { std::process::exit(2); }
        tauri::Builder::default().setup(|app| {
            let dir=app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let client=Client::start(&dir.join("synthetic-preview.sqlite"))?;
            app.manage(Controller(Mutex::new(client)));
            tauri::WebviewWindowBuilder::from_config(app,&app.config().app.windows[0])?
                .on_navigation(controller::release11f_navigation_allowed)
                .on_new_window(|_,_|tauri::webview::NewWindowResponse::Deny)
                .build()?;
            Ok(())
        }).invoke_handler(tauri::generate_handler![dashboard_snapshot,task_list,task_submit,supervisor_status,supervisor_stop,integration_history])
          .run(context).expect("Locked preview startup failed");
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn duplicate_and_blocked() { let mut c=Connection::open_in_memory().unwrap(); init(&mut c).unwrap(); let key=Uuid::new_v4().to_string(); let a=submit(&mut c,&key).unwrap(); assert_eq!(a,submit(&mut c,&key).unwrap()); let rows=list(&c).unwrap(); assert_eq!(rows.len(),1); assert_eq!(rows[0].state,"BLOCKED"); assert_eq!(rows[0].version,2); assert!(submit(&mut c,"bad").is_err()); }
    #[test] fn reopen_retains_task() { let path=std::env::temp_dir().join(format!("dakzo-test-{}.sqlite",Uuid::new_v4())); let id={let mut c=Connection::open(&path).unwrap(); init(&mut c).unwrap(); submit(&mut c,&Uuid::new_v4().to_string()).unwrap()}; {let mut c=Connection::open(&path).unwrap(); init(&mut c).unwrap(); assert_eq!(list(&c).unwrap()[0].id,id);} std::fs::remove_file(path).unwrap(); }
}
