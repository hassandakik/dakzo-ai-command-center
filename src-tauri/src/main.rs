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
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn now(c: &Connection) -> rusqlite::Result<String> {
    c.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| {
        r.get(0)
    })
}
fn init(c: &mut Connection) -> rusqlite::Result<()> {
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA busy_timeout=5000;")?;
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if v == 0 {
        let n: i64 = c.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
            [],
            |r| r.get(0),
        )?;
        if n != 0 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let result = (|| {
            c.execute_batch(MIGRATION)?;
            c.execute(
                "INSERT INTO schema_migrations VALUES(1,'0001_foundation',?1,?2)",
                params![now(c)?, hash(MIGRATION)],
            )?;
            c.execute_batch("COMMIT")
        })();
        if result.is_err() {
            let _ = c.execute_batch("ROLLBACK");
        }
        result?;
    } else if v != 1 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let digest: String = c.query_row(
        "SELECT migration_sha256 FROM schema_migrations WHERE version=1",
        [],
        |r| r.get(0),
    )?;
    if digest != hash(MIGRATION) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let integrity: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if integrity != "ok"
        || c.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
            [],
            |r| r.get::<_, i64>(0),
        )? != 0
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let t = c.transaction()?;
    t.execute("UPDATE supervisor_state SET stop_latched=1, boot_id=?1, automation_state='UNCERTAIN' WHERE singleton=1", [Uuid::new_v4().to_string()])?;
    t.execute("INSERT OR IGNORE INTO projects VALUES(?1,'Synthetic preview','synthetic://fixed-fixture',NULL,'SYNTHETIC','ACTIVE',1)", [PROJECT])?;
    t.execute(
        "INSERT OR IGNORE INTO policies VALUES(?1,1,?2,'preview-only',?3,NULL)",
        params![PROJECT, hash(BLOCKER), now(&t)?],
    )?;
    t.execute(
        "INSERT OR IGNORE INTO objectives VALUES(?1,'preview','Synthetic file count')",
        [PROJECT],
    )?;
    t.execute(
        "INSERT OR IGNORE INTO plans VALUES(?1,'preview','preview',1,?2)",
        params![PROJECT, hash(MANIFEST)],
    )?;
    t.commit()?;
    ensure_recent_task_index(c)
}
// Additive index only, after the existing stop-latch transaction commits.
// Leave the accepted schema migration, version and task semantics unchanged.
const RECENT_TASK_INDEX: &str =
    "CREATE INDEX tasks_recent_11d ON tasks(project_id,created_utc DESC,id DESC)";
const RECENT_TASK_SQL: &str = "SELECT id,state,blocker_code,state_version FROM tasks WHERE project_id=?1 ORDER BY created_utc DESC,id DESC LIMIT 100";
fn ensure_recent_task_index(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE INDEX IF NOT EXISTS tasks_recent_11d ON tasks(project_id,created_utc DESC,id DESC)",
    )?;
    let sql: String = c.query_row("SELECT sql FROM sqlite_master WHERE type='index' AND name='tasks_recent_11d' AND tbl_name='tasks'", [], |r| r.get(0))?;
    if sql != RECENT_TASK_INDEX {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Task {
    id: String,
    state: String,
    blocker: Option<String>,
    version: i64,
}
fn list(c: &Connection) -> rusqlite::Result<Vec<Task>> {
    let mut s = c.prepare_cached(RECENT_TASK_SQL)?;
    let rows = s.query_map([PROJECT], |r| {
        Ok(Task {
            id: r.get(0)?,
            state: r.get(1)?,
            blocker: r.get(2)?,
            version: r.get(3)?,
        })
    })?;
    rows.collect()
}
fn submit(c: &mut Connection, key: &str) -> rusqlite::Result<String> {
    if Uuid::parse_str(key)
        .map(|u| u.to_string() != key)
        .unwrap_or(true)
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let t = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let digest = hash(MANIFEST);
    let previous: Option<(String,String)> = t.query_row("SELECT task_id,request_hash FROM task_submissions WHERE project_id=?1 AND actor='preview-ui' AND idempotency_key=?2",params![PROJECT,key],|r| Ok((r.get(0)?,r.get(1)?))).optional()?;
    if let Some((id, old)) = previous {
        if old != digest {
            return Err(rusqlite::Error::InvalidQuery);
        }
        t.commit()?;
        return Ok(id);
    }
    let id = Uuid::new_v4().to_string();
    let ts = now(&t)?;
    t.execute("INSERT INTO tasks(project_id,id,plan_id,plan_revision,kind,state,created_utc,updated_utc,max_attempts,max_runtime_ms) VALUES(?1,?2,'preview',1,'SYNTHETIC_FILE_COUNT','CREATED',?3,?3,1,1000)",params![PROJECT,id,ts])?;
    t.execute("UPDATE tasks SET state='PLANNING',state_version=1 WHERE project_id=?1 AND id=?2 AND state='CREATED'",params![PROJECT,id])?;
    t.execute("UPDATE tasks SET state='BLOCKED',state_version=2,blocker_code=?3 WHERE project_id=?1 AND id=?2 AND state='PLANNING'",params![PROJECT,id,BLOCKER])?;
    t.execute(
        "INSERT INTO task_submissions VALUES(?1,'preview-ui',?2,?3,?4)",
        params![PROJECT, key, digest, id],
    )?;
    t.commit()?;
    Ok(id)
}
mod assistant;
mod controller;
mod dashboard;
mod development;
mod integration;
mod model_http;
mod model_lab;
mod patch_dashboard;
#[cfg(test)]
mod performance11d;
mod real_source_review;
#[cfg(any(test, all(windows, debug_assertions)))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
mod repository_lab;
mod repository_live;
mod repository_review;
mod security11a;
#[cfg(test)]
mod security11b;
mod supervisor;
use controller::{Client, Reply, Request, StartupFailure, StartupStatus};
use std::sync::Mutex;

#[cfg(windows)]
const fn background_process_creation_flags()->u32{0x08000000}
#[cfg(not(windows))]
const fn background_process_creation_flags()->u32{0}
fn background_command(program:impl AsRef<std::ffi::OsStr>)->std::process::Command{
    let mut command=std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(background_process_creation_flags());
    }
    command
}

struct Controller {
    client: Mutex<Option<Client>>,
    startup: StartupStatus,
}
impl Controller {
    fn verify(&self,dev:&development::DevelopmentController) {
        match self.call(Request::Status{}) {
            Ok(Reply::Supervisor{status})=>dev.observe_journal(Some(&status)),
            _=>dev.controller_lost(),
        }
    }
    fn call(&self, request: Request) -> Result<Reply, Error> {
        let mut client = self.client.lock().map_err(|_| error())?;
        client
            .as_mut()
            .ok_or_else(controller_error)?
            .call(request)
            .map_err(|_| controller_error())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitRequest {
    api_version: u32,
    idempotency_key: String,
}
#[derive(Serialize)]
struct Error {
    code: &'static str,
}
fn error() -> Error {
    Error {
        code: "PREVIEW_REQUEST_REJECTED",
    }
}
fn controller_error() -> Error {
    Error {
        code: "CONTROLLER_UNAVAILABLE",
    }
}

// Reserve before scheduling. Dropping the caller does not free a slot
// while its blocking work is still running.
struct CommandSlot(&'static std::sync::atomic::AtomicBool);
impl CommandSlot {
    fn take(flag:&'static std::sync::atomic::AtomicBool)->Option<Self>{
        use std::sync::atomic::Ordering;
        flag.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).ok().map(|_|Self(flag))
    }
}
impl Drop for CommandSlot {
    fn drop(&mut self){self.0.store(false,std::sync::atomic::Ordering::Release);}
}
static DEV_MUTATION:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
#[tauri::command]
fn controller_startup_status(state: tauri::State<'_, Controller>) -> StartupStatus {
    state.startup.clone()
}

#[tauri::command]
async fn dashboard_snapshot(app:tauri::AppHandle) -> Result<controller::Snapshot, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::DashboardSnapshot {})? {
            Reply::Snapshot { snapshot } => {
                app.state::<development::DevelopmentController>().observe_journal(Some(&snapshot.supervisor));
                Ok(snapshot)
            },
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}

#[tauri::command]
async fn task_list(app:tauri::AppHandle) -> Result<Vec<Task>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::List {})? {
            Reply::Tasks { tasks } => Ok(tasks),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn task_submit(app:tauri::AppHandle, request: SubmitRequest) -> Result<String, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        if request.api_version != 1 {
            return Err(error());
        }
        match state.call(Request::Submit {
            key: request.idempotency_key,
        })? {
            Reply::Submitted { id } => Ok(id),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}

#[tauri::command]
async fn supervisor_status(app:tauri::AppHandle) -> Result<supervisor::Status, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::Status {})? {
            Reply::Supervisor { status } => {
                app.state::<development::DevelopmentController>().observe_journal(Some(&status));
                Ok(status)
            },
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[derive(Serialize)]
struct StopReceipt { saved:&'static str, status:Option<supervisor::Status> }
#[tauri::command]
async fn supervisor_stop(app:tauri::AppHandle)->Result<StopReceipt,Error> {
    app.state::<development::DevelopmentController>().emergency_signal();
    app.state::<assistant::Assistant>().cancel_all();
    static STOP:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    static PENDING:Mutex<Option<String>>=Mutex::new(None);
    let permit=CommandSlot::take(&STOP).ok_or_else(controller_error)?;
    let (tx,mut rx)=tauri::async_runtime::channel(1);
    std::thread::Builder::new().name("dakzo-stop".into()).spawn(move||{
        let _permit=permit;
        let incident=PENDING.lock().unwrap_or_else(|e|e.into_inner())
            .get_or_insert_with(||Uuid::new_v4().to_string()).clone();
        let dev=app.state::<development::DevelopmentController>();
        let mut first=true;
        loop {
            let (marker,status)=attempt_stop(&app.state::<Controller>(),&dev,&incident);
            let acknowledged=status.is_some();
            let saved=match (marker,acknowledged){
                (true,true)=>"both",(true,false)=>"marker",(false,true)=>"journal",_=>"none"
            };
            if first {
                if tx.try_send(StopReceipt{saved,status}).is_ok() && acknowledged {
                    *PENDING.lock().unwrap_or_else(|e|e.into_inner())=None;
                }
                first=false;
            }
            if marker || acknowledged {break}
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }).map_err(|_|controller_error())?;
    rx.recv().await.ok_or_else(controller_error)
}
fn attempt_stop(state:&Controller,dev:&development::DevelopmentController,id:&str)->(bool,Option<supervisor::Status>){
    dev.emergency_signal();
    let marker=dev.persist_incident(id).is_ok() && dev.saved_incident(id);
    (marker,send_stop(state,id.to_owned()).ok())
}
#[cfg(test)]
fn stop_native(state:&Controller,development:&development::DevelopmentController)->Result<supervisor::Status,Error>{
    development.emergency_signal();
    let incident=Uuid::new_v4().to_string();
    attempt_stop(state,development,&incident).1.ok_or_else(controller_error)
}
fn send_stop(state:&Controller,incident:String)->Result<supervisor::Status,Error>{
    let deadline=std::time::Instant::now()+std::time::Duration::from_millis(850);
    let mut client=loop {
        match state.client.try_lock() {
            Ok(guard)=>break guard,
            Err(std::sync::TryLockError::WouldBlock) if std::time::Instant::now()<deadline =>
                std::thread::sleep(std::time::Duration::from_millis(5)),
            _=>return Err(controller_error()),
        }
    };
    let reply = client.as_mut().ok_or_else(controller_error)?
        .call(Request::StopIncident{incident}).map_err(|_| controller_error())?;
    match reply {
        Reply::Supervisor { status } => Ok(status),
        _ => Err(error()),
    }
}

#[tauri::command]
async fn integration_history(app:tauri::AppHandle) -> Result<Vec<integration::LabResult>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::IntegrationHistory {})? {
            Reply::IntegrationHistory { runs } => Ok(runs),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardRequest {
    api_version: u32,
    run_id: String,
    generation: i64,
}
#[tauri::command]
async fn dashboard_status(app:tauri::AppHandle) -> Result<Option<dashboard::View>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::DashboardStatus {})? {
            Reply::Dashboard { view } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn dashboard_start(app:tauri::AppHandle, request: DashboardRequest) -> Result<dashboard::View, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        if request.api_version != 1 {
            return Err(error());
        }
        match state.call(Request::DashboardStart {
            run_id: request.run_id,
            generation: request.generation,
        })? {
            Reply::Dashboard { view: Some(view) } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelRequest {
    api_version: u32,
    run_id: String,
    generation: i64,
}
#[tauri::command]
async fn model_status(app:tauri::AppHandle) -> Result<Option<model_lab::View>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::ModelStatus {})? {
            Reply::Model { view } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn model_start(app:tauri::AppHandle, request: ModelRequest) -> Result<model_lab::View, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        if request.api_version != 1 {
            return Err(error());
        }
        match state.call(Request::ModelStart {
            run_id: request.run_id,
            generation: request.generation,
        })? {
            Reply::Model { view: Some(view) } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn repository_status(app:tauri::AppHandle) -> Result<Option<repository_review::View>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::RepositoryStatus {})? {
            Reply::Repository { view } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn repository_live_status(app:tauri::AppHandle) -> Result<Option<repository_live::View>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::RepositoryLiveStatus {})? {
            Reply::RepositoryLive { view } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn repository_live_start(app:tauri::AppHandle, request: ModelRequest) -> Result<repository_live::View, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        if request.api_version != 1 {
            return Err(error());
        }
        match state.call(Request::RepositoryLiveStart {
            run_id: request.run_id,
            generation: request.generation,
        })? {
            Reply::RepositoryLive { view: Some(view) } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn real_source_status(app:tauri::AppHandle) -> Result<Option<real_source_review::View>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::RealSourceStatus {})? {
            Reply::RealSource { view } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatchRequest {
    api_version: u32,
    run_id: String,
    approval_sha256: String,
    generation: i64,
    action: patch_dashboard::Action,
}
#[tauri::command]
async fn patch_status(app:tauri::AppHandle) -> Result<Option<patch_dashboard::View>, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        match state.call(Request::PatchStatus {})? {
            Reply::Patch { view } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn patch_action(app:tauri::AppHandle, request: PatchRequest) -> Result<patch_dashboard::View, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<Controller>();
        if request.api_version != 1 {
            return Err(error());
        }
        match state.call(Request::PatchAction {
            run_id: request.run_id,
            approval_sha256: request.approval_sha256,
            generation: request.generation,
            action: request.action,
        })? {
            Reply::Patch { view: Some(view) } => Ok(view),
            _ => Err(error()),
        }
    }).await.map_err(|_|controller_error())?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentPrepareRequest {
    api_version: u32,
    project_path: String,
}
#[tauri::command]
async fn development_prepare(app:tauri::AppHandle, request: DevelopmentPrepareRequest) -> Result<development::Preparation, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        if request.api_version != 1 {
            return Err(development::DevelopmentError {
                code: "DEVELOPMENT_REQUEST_REJECTED",
                diagnostic: None,
            });
        }
        state.prepare(request.project_path)
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[tauri::command]
async fn development_status(app:tauri::AppHandle) -> Result<development::DevelopmentView, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<development::DevelopmentController>();
        Ok(state.status())
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn development_models(app:tauri::AppHandle) -> Result<Vec<development::InstalledModel>, development::DevelopmentError> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<development::DevelopmentController>();
        state.models()
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[tauri::command]
async fn development_start(app:tauri::AppHandle, request: development::StartRequest) -> Result<development::DevelopmentView, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        state.start(request)
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[tauri::command]
async fn development_recover(app:tauri::AppHandle, request: development::StartRequest) -> Result<development::DevelopmentView, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        state.recover(request)
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[tauri::command]
async fn development_cancel(app:tauri::AppHandle) -> Result<development::DevelopmentView, Error> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||controller_error())?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<development::DevelopmentController>();
        Ok(state.cancel())
    }).await.map_err(|_|controller_error())?
}
#[tauri::command]
async fn development_pause(app:tauri::AppHandle) -> Result<development::DevelopmentView, development::DevelopmentError> {
    static ACTIVE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let permit=CommandSlot::take(&ACTIVE).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let state=app.state::<development::DevelopmentController>();
        state.pause()
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[tauri::command]
async fn development_resume(app:tauri::AppHandle) -> Result<development::DevelopmentView, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        state.resume()
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentRollbackRequest {
    api_version: u32,
    run_id: String,
}
#[tauri::command]
async fn development_rollback(app:tauri::AppHandle, request: DevelopmentRollbackRequest) -> Result<development::DevelopmentView, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        if request.api_version != 1 {
            return Err(development::DevelopmentError {
                code: "DEVELOPMENT_REQUEST_REJECTED",
                diagnostic: None,
            });
        }
        state.rollback(request.run_id)
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentApprovalRequest {
    api_version: u32,
    run_id: String,
}
#[tauri::command]
async fn development_approve(app:tauri::AppHandle, request: DevelopmentApprovalRequest) -> Result<development::DevelopmentView, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        if request.api_version != 1 {
            return Err(development::DevelopmentError {
                code: "DEVELOPMENT_REQUEST_REJECTED",
                diagnostic: None,
            });
        }
        state.approve(&request.run_id)
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentExportRequest {
    api_version: u32,
    run_id: String,
    destination: String,
}
#[tauri::command]
async fn development_export(app:tauri::AppHandle, request: DevelopmentExportRequest) -> Result<development::DevelopmentView, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        if request.api_version != 1 {
            return Err(development::DevelopmentError {
                code: "DEVELOPMENT_REQUEST_REJECTED",
                diagnostic: None,
            });
        }
        state.export(&request.run_id, request.destination)
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[tauri::command]
async fn development_create_demo(app:tauri::AppHandle) -> Result<String, development::DevelopmentError> {
    let permit=CommandSlot::take(&DEV_MUTATION).ok_or_else(||development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?;
    tauri::async_runtime::spawn_blocking(move||{
        let _permit=permit;
        let controller=app.state::<Controller>();
        let state=app.state::<development::DevelopmentController>();
        controller.verify(&state);
        state.create_demo()
    }).await.map_err(|_|development::DevelopmentError {code:"DEVELOPMENT_BUSY",diagnostic:None})?
}
#[tauri::command]
async fn assistant(app:tauri::AppHandle, request: assistant::Request) -> Result<serde_json::Value, Error> {
    // The assistant serializes its own store and has a separate thread per run.
    let state=app.state::<assistant::Assistant>().inner().clone();
    tauri::async_runtime::spawn_blocking(move||state.request_as(&assistant::roles::Actor::owner(),request).map_err(|code|Error{code}))
        .await.map_err(|_|error())?
}
/// While the owner's lock is on, only status and stopping reach native code.
fn guarded(inner:impl Fn(tauri::ipc::Invoke<tauri::Wry>)->bool+Send+Sync+'static)->impl Fn(tauri::ipc::Invoke<tauri::Wry>)->bool+Send+Sync+'static {
    move|invoke|{
        let locked=invoke.message.webview().app_handle().try_state::<assistant::Assistant>().is_some_and(|a|a.locked());
        if locked&&!assistant::lock::OPEN_COMMANDS.contains(&invoke.message.command()){invoke.resolver.reject(Error{code:"APP_LOCKED"});return true}
        inner(invoke)
    }
}
/// Lets a chat task use the isolated engine through its public admission path.
struct EngineBridge(tauri::AppHandle);
impl EngineBridge {
    fn dev(&self)->tauri::State<'_,development::DevelopmentController>{self.0.state()}
    fn value(view:&impl Serialize)->serde_json::Value{serde_json::to_value(view).unwrap_or_default()}
    fn text(e:development::DevelopmentError)->String{e.diagnostic.map(|d|format!("{}: {d}",e.code)).unwrap_or_else(||e.code.into())}
}
impl assistant::Coder for EngineBridge {
    fn prepare(&self,root:&std::path::Path)->Result<serde_json::Value,String>{
        let _permit=CommandSlot::take(&DEV_MUTATION).ok_or("DEVELOPMENT_BUSY")?;
        self.0.state::<Controller>().verify(&self.dev());
        self.dev().prepare(root.to_string_lossy().into_owned()).map(|v|Self::value(&v)).map_err(Self::text)
    }
    fn start(&self,token:&str,objective:&str,model:&str)->Result<serde_json::Value,String>{
        let _permit=CommandSlot::take(&DEV_MUTATION).ok_or("DEVELOPMENT_BUSY")?;
        self.0.state::<Controller>().verify(&self.dev());
        self.dev().start(development::StartRequest{api_version:1,authorization_token:token.into(),objective:objective.into(),
            model:model.into(),fallback_models:Vec::new(),allow_model_escalation:false,project_budget_seconds:None,recovery_run_id:None})
            .map(|v|Self::value(&v)).map_err(Self::text)
    }
    fn status(&self)->serde_json::Value{Self::value(&self.dev().status())}
    fn sandbox(&self,root:&std::path::Path,commands:&[Vec<String>],cancel:&std::sync::Arc<std::sync::atomic::AtomicBool>)->Result<serde_json::Value,String>{
        // Held until the end: no other development action starts beside it.
        let _permit=CommandSlot::take(&DEV_MUTATION).ok_or("DEVELOPMENT_BUSY")?;
        self.0.state::<Controller>().verify(&self.dev());
        self.dev().run_adapter(root,commands,cancel).map(|v|Self::value(&v)).map_err(Self::text)
    }
    fn cancel(&self){self.dev().cancel();}
    fn pause(&self){let _=self.dev().pause();}
    fn resume(&self){let _=self.dev().resume();}
    fn withdraw(&self,run_id:&str)->Result<(),String>{
        let _permit=CommandSlot::take(&DEV_MUTATION).ok_or("DEVELOPMENT_BUSY")?;
        self.dev().rollback(run_id.into()).map(|_|()).map_err(Self::text)
    }
}
struct TrayReady;
/// Taskbar and tray signals for work the owner is not currently looking at.
fn background_signal(app:&tauri::AppHandle,event:&serde_json::Value){
    match event["type"].as_str() {
        // The installer of a new version is running. The answer still reaches the window.
        Some("leave")=>{assistant::guardian::LEAVING.store(true,std::sync::atomic::Ordering::Release);let app=app.clone();std::thread::spawn(move||{std::thread::sleep(std::time::Duration::from_millis(1200));app.exit(0)});},
        // Opened without a window for due work, which is done now.
        Some("rest")=>if app.get_webview_window("main").is_none(){app.exit(0)},
        Some("attention")=>if let Some(w)=app.get_webview_window("main"){
            if !w.is_focused().unwrap_or(true)&&!app.state::<assistant::Assistant>().quiet_now(){let _=w.request_user_attention(Some(tauri::UserAttentionType::Informational));}
        },
        // Windows shows these under the installed app's name; a failure only loses the pop-up.
        #[cfg(windows)]
        Some("notice")=>{
            use tauri_plugin_notification::NotificationExt;
            if !app.get_webview_window("main").is_some_and(|w|w.is_focused().unwrap_or(true))&&!app.state::<assistant::Assistant>().quiet_now(){let _=app.notification().builder().title("DAKZO").body(event["text"].as_str().unwrap_or_default()).show();}
        },
        Some("activity")=>if let Some(tray)=app.tray_by_id("dakzo"){
            let _=tray.set_tooltip(Some(match event["active"].as_u64(){Some(n) if n>0=>format!("DAKZO · {n} running"),_=>"DAKZO".into()}));
        },
        _=>{}
    }
}
/// What the window looks like, for a start without one.
struct Look(tauri::utils::config::WindowConfig);
fn show_main(app:&tauri::AppHandle){
    if let Some(w)=app.get_webview_window("main"){let _=w.show();let _=w.unminimize();let _=w.set_focus();return}
    // Windows waits forever for a window that is built inside an event of another.
    static BUILDING:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    let Some(permit)=CommandSlot::take(&BUILDING) else {return};
    let app=app.clone();
    std::thread::spawn(move||{
        let _permit=permit;
        let Some(look)=app.try_state::<Look>() else {return};
        match tauri::WebviewWindowBuilder::from_config(&app,&look.0).and_then(|w|w.build()) {
            Ok(w)=>{let _=w.set_focus();},
            Err(error)=>eprintln!("DAKZO window unavailable: {error}"),
        }
    });
}
/// The words of the tray menu in the language of the owner.
fn tray_words(language:&str)->[&'static str;4]{
    match language {
        "ar"=>["فتح DAKZO","إلغاء المهام الجارية","إيقاف الطوارئ","إنهاء DAKZO"],
        "fr"=>["Ouvrir DAKZO","Annuler les tâches en cours","Arrêt d’urgence","Quitter DAKZO"],
        _=>["Open DAKZO","Cancel running tasks","Emergency stop","Quit DAKZO"],
    }
}
fn build_tray(app:&tauri::App)->tauri::Result<()> {
    use tauri::{menu::{MenuBuilder,MenuItemBuilder},tray::{MouseButton,MouseButtonState,TrayIconBuilder,TrayIconEvent}};
    let words=tray_words(&app.state::<assistant::Assistant>().language());
    let open=MenuItemBuilder::with_id("open",words[0]).build(app)?;
    let cancel=MenuItemBuilder::with_id("cancel",words[1]).build(app)?;
    let stop=MenuItemBuilder::with_id("stop",words[2]).build(app)?;
    let quit=MenuItemBuilder::with_id("quit",words[3]).build(app)?;
    let menu=MenuBuilder::new(app).items(&[&open,&cancel]).separator().item(&stop).separator().item(&quit).build()?;
    let mut tray=TrayIconBuilder::with_id("dakzo").tooltip("DAKZO").menu(&menu).show_menu_on_left_click(false)
        .on_menu_event(|app,event|match event.id().as_ref(){
            "open"=>show_main(app),
            "cancel"=>{app.state::<assistant::Assistant>().cancel_all();app.state::<development::DevelopmentController>().cancel();},
            // The same stop as in the window: at once and without a question.
            "stop"=>{let app=app.clone();tauri::async_runtime::spawn(async move{let _=supervisor_stop(app).await;});},
            "quit"=>app.exit(0),
            _=>{}
        })
        .on_tray_icon_event(|tray,event|if let TrayIconEvent::Click{button:MouseButton::Left,button_state:MouseButtonState::Up,..}=event{show_main(tray.app_handle())});
    if let Some(icon)=app.default_window_icon(){tray=tray.icon(icon.clone());}
    tray.build(app)?;
    Ok(())
}
/// The official page of Microsoft; DAKZO does not install anything by itself.
#[cfg(windows)]
fn missing_webview() {
    use windows::{core::{w, HSTRING}, Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONWARNING, MB_YESNO}};
    let text = HSTRING::from("DAKZO needs Microsoft Edge WebView2 to show its window. It was not found on this computer. Open Microsoft's download page?\n\nيحتاج DAKZO إلى Microsoft Edge WebView2 لعرض نافذته، ولم يُعثر عليه. هل تريد فتح صفحة التنزيل من Microsoft؟\n\nDAKZO a besoin de Microsoft Edge WebView2 pour afficher sa fenêtre. Il est introuvable. Ouvrir la page de téléchargement de Microsoft ?");
    // SAFETY: both texts live until the message is closed.
    if unsafe { MessageBoxW(None, &text, w!("DAKZO"), MB_YESNO | MB_ICONWARNING) } == IDYES { let _ = std::process::Command::new("explorer.exe").arg("https://developer.microsoft.com/microsoft-edge/webview2/").spawn(); }
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).map(|a| a == "--synthetic-controller") == Some(true) {
        if args.len() != 3 {
            std::process::exit(2)
        }
        let result = controller::serve(std::path::Path::new(&args[2]));
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if args.get(1).is_some_and(|a| a == assistant::worker::ARGUMENT) { std::process::exit(assistant::worker::main()) }
    if args.get(1).is_some_and(|a| a == assistant::guardian::ARGUMENT) { std::process::exit(assistant::guardian::main(&args.iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>())) }
    // Without WebView2 there is no window that could explain why none opens.
    #[cfg(windows)]
    if tauri::webview_version().is_err() { missing_webview(); std::process::exit(1) }
    let mut context = tauri::generate_context!();
    #[cfg(debug_assertions)]
    {
        // Debug controller state, locks, journals and the WebView profile all
        // live outside the installed application's directory.
        context.config_mut().app.app_directories_override =
            Some(tauri::utils::config::AppDirectoriesOverride::Root(
                std::path::PathBuf::from(format!("./{}", controller::APP_DATA_DIR)),
            ));
    }
    // Work in the background needs no window; it is built when somebody opens it.
    let look=context.config().app.windows.first().cloned();
    let without=args.iter().any(|a|a=="--background")&&look.is_some();
    if without { context.config_mut().app.windows.clear(); }
    let builder=tauri::Builder::default();
    // A second start shows the running window instead of competing for its data.
    // Isolated builds have their own data and must not hand over to the installed app.
    #[cfg(all(windows, not(debug_assertions)))]
    let builder=builder.plugin(tauri_plugin_single_instance::init(|app,_,_|show_main(app)));
    #[cfg(windows)]
    let builder=builder.plugin(tauri_plugin_notification::init());
    builder
        .setup(move |app| {
            if let Some(look)=look { app.manage(Look(look)); }
            let started = (|| -> Result<Client, StartupFailure> {
                let dir = app
                    .path()
                    .app_local_data_dir()
                    .map_err(|_| StartupFailure::DataDirectoryUnavailable)?;
                std::fs::create_dir_all(&dir)
                    .map_err(|_| StartupFailure::DataDirectoryUnavailable)?;
                Client::start(&dir.join("synthetic-preview.sqlite"))
            })();
            let (client, startup) = match started {
                Ok(client) => (Some(client), StartupStatus::ready()),
                Err(code) => {
                    eprintln!(
                        "DAKZO controller startup failed [{code:?}]: {}",
                        code.message()
                    );
                    if let Some(window) = app.get_webview_window("main") {
                        let _ =
                            window.set_title(&format!("DAKZO | Controller unavailable ({code:?})"));
                    }
                    (None, StartupStatus::failed(code))
                }
            };
            #[cfg(debug_assertions)]
            {
                if let Ok(dir) = app.path().app_local_data_dir() {
                    let value = startup
                        .code
                        .map(|code| format!("unavailable:{code:?}\n"))
                        .unwrap_or_else(|| "ready\n".to_owned());
                    let _ = std::fs::write(dir.join("startup-status.txt"), value);
                }
            }
            let development_dir = app
                .path()
                .app_local_data_dir()
                .map(|path| path.join("development-runs"))
                .unwrap_or_default();
            app.manage(Controller {
                client: Mutex::new(client),
                startup,
            });
            let assistant_dir = app
                .path()
                .app_local_data_dir()
                .map(|path| path.join("assistant"))
                .unwrap_or_default();
            let dev=development::DevelopmentController::pending(development_dir);
            app.manage(dev);
            let (fence,events)=(app.handle().clone(),app.handle().clone());
            let assistant=assistant::Assistant::new(assistant_dir,
                Box::new(move||fence.state::<development::DevelopmentController>().ai_admitted()),
                Box::new(move|event|{use tauri::Emitter;background_signal(&events,&event);let _=events.emit("assistant",event);}),
                Some(std::sync::Arc::new(EngineBridge(app.handle().clone()))));
            assistant.start_scheduler();
            app.manage(assistant);
            // A missing tray must not stop the application from starting; the
            // window then closes normally instead of hiding.
            match build_tray(app) {
                Ok(())=>{
                    app.manage(TrayReady);
                },
                // Without a tray nobody could open the window later.
                Err(error)=>{eprintln!("DAKZO tray unavailable: {error}");if without&&!std::env::args().any(|a|a==assistant::guardian::DUE){show_main(app.handle())}},
            }
            if app.state::<Controller>().startup.available {
                let handle=app.handle().clone();
                std::thread::Builder::new().name("dakzo-controller-monitor".into()).spawn(move||{
                    let dev=handle.state::<development::DevelopmentController>();
                    let Some(lock)=dev.desktop_lock() else {dev.controller_lost();return};
                    // Retain the exclusive transaction even after a missed heartbeat.
                    handle.manage(std::sync::Mutex::new(lock));
                    let (tx,rx)=std::sync::mpsc::sync_channel(1);
                    let poll=handle.clone();
                    let started=std::thread::Builder::new().name("dakzo-journal-reader".into()).spawn(move||{
                        loop {
                            match poll.state::<Controller>().call(Request::Status{}) {
                                Ok(Reply::Supervisor{status})=>if tx.send(status).is_err(){return},
                                _=>return,
                            }
                            std::thread::sleep(std::time::Duration::from_millis(250));
                        }
                    });
                    if started.is_err(){dev.controller_lost();return}
                    let mut first=true;
                    while let Ok(status)=rx.recv_timeout(std::time::Duration::from_secs(3)){
                        dev.observe_journal(Some(&status));
                        if first {
                            first=false;
                            let cleanup=handle.clone();
                            tauri::async_runtime::spawn_blocking(move||{
                                cleanup.state::<development::DevelopmentController>().recover_containers();
                            });
                        }
                    }
                    dev.controller_lost();
                })?;
            }
            Ok(())
        })
        .on_window_event(|window,event|{
            // Only hide when the tray exists, so the window can be reopened.
            if let tauri::WindowEvent::CloseRequested{api,..}=event {
                if window.try_state::<TrayReady>().is_some() && window.state::<assistant::Assistant>().close_to_tray() {
                    api.prevent_close();
                    let _=window.hide();
                }
            }
        })
        .invoke_handler(guarded(tauri::generate_handler![
            assistant,
            controller_startup_status,
            dashboard_snapshot,
            task_list,
            task_submit,
            supervisor_status,
            supervisor_stop,
            integration_history,
            dashboard_status,
            dashboard_start,
            model_status,
            model_start,
            repository_status,
            repository_live_status,
            repository_live_start,
            real_source_status,
            patch_status,
            patch_action,
            development_prepare,
            development_status,
            development_models,
            development_start,
            development_recover,
            development_cancel,
            development_pause,
            development_resume,
            development_rollback,
            development_approve,
            development_export,
            development_create_demo
        ]))
        .build(context)
        .expect("Preview startup failed")
        .run(|app,event| if let tauri::RunEvent::Exit=event { let a=app.try_state::<assistant::Assistant>();assistant::guardian::goodbye(a.as_deref()) });
}
#[cfg(test)]
mod tests {
    #[test]
    fn polls_do_not_queue_and_drop_releases_slot(){
        static POLL:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
        let first=CommandSlot::take(&POLL).unwrap();
        assert!(CommandSlot::take(&POLL).is_none());
        drop(first);
        assert!(CommandSlot::take(&POLL).is_some());
    }
    use super::*;
    #[test]
    fn independent_stop_persists_even_when_client_is_busy() {
        let dir = std::env::temp_dir().join(format!("dakzo-stop-{}", Uuid::new_v4()));
        let dev = development::DevelopmentController::new(dir.clone());
        let state = Controller { client: Mutex::new(None), startup: StartupStatus::ready() };
        let guard = state.client.lock().unwrap();
        assert!(stop_native(&state, &dev).is_err());
        assert!(development::stop_marker_present(&dir));
        drop(guard);
        std::fs::remove_file(dir.join("emergency-stop.latch")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn installed_application_versions_are_aligned() {
        let tauri: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let package: serde_json::Value = serde_json::from_str(include_str!("../../package.json")).unwrap();
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.2.0");
        assert_eq!(tauri["version"], "0.2.0");
        assert_eq!(package["version"], "0.2.0");
        assert!(include_str!("../../src/main.tsx").contains("v0.2.0 · controlled development"));
    }
    #[test]
    fn windows_background_process_flag_is_create_no_window() {
        assert_eq!(background_process_creation_flags(), if cfg!(windows) {0x08000000} else {0});
    }
    #[test]
    fn duplicate_and_blocked() {
        let mut c = Connection::open_in_memory().unwrap();
        init(&mut c).unwrap();
        let key = Uuid::new_v4().to_string();
        let a = submit(&mut c, &key).unwrap();
        assert_eq!(a, submit(&mut c, &key).unwrap());
        let rows = list(&c).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, "BLOCKED");
        assert_eq!(rows[0].version, 2);
        assert!(submit(&mut c, "bad").is_err());
    }
    #[test]
    fn reopen_retains_task() {
        let path = std::env::temp_dir().join(format!("dakzo-test-{}.sqlite", Uuid::new_v4()));
        let id = {
            let mut c = Connection::open(&path).unwrap();
            init(&mut c).unwrap();
            submit(&mut c, &Uuid::new_v4().to_string()).unwrap()
        };
        {
            let mut c = Connection::open(&path).unwrap();
            init(&mut c).unwrap();
            assert_eq!(list(&c).unwrap()[0].id, id);
        }
        std::fs::remove_file(path).unwrap();
    }
}
