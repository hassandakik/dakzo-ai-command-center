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
            _=>dev.observe_journal(None),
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

#[tauri::command]
fn controller_startup_status(state: tauri::State<'_, Controller>) -> StartupStatus {
    state.startup.clone()
}

#[tauri::command]
fn dashboard_snapshot(state: tauri::State<'_, Controller>) -> Result<controller::Snapshot, Error> {
    match state.call(Request::DashboardSnapshot {})? {
        Reply::Snapshot { snapshot } => Ok(snapshot),
        _ => Err(error()),
    }
}

#[tauri::command]
fn task_list(state: tauri::State<'_, Controller>) -> Result<Vec<Task>, Error> {
    match state.call(Request::List {})? {
        Reply::Tasks { tasks } => Ok(tasks),
        _ => Err(error()),
    }
}
#[tauri::command]
fn task_submit(
    state: tauri::State<'_, Controller>,
    request: SubmitRequest,
) -> Result<String, Error> {
    if request.api_version != 1 {
        return Err(error());
    }
    match state.call(Request::Submit {
        key: request.idempotency_key,
    })? {
        Reply::Submitted { id } => Ok(id),
        _ => Err(error()),
    }
}

#[tauri::command]
fn supervisor_status(state: tauri::State<'_, Controller>) -> Result<supervisor::Status, Error> {
    match state.call(Request::Status {})? {
        Reply::Supervisor { status } => Ok(status),
        _ => Err(error()),
    }
}
#[tauri::command]
async fn supervisor_stop(
    state: tauri::State<'_, Controller>,
    development: tauri::State<'_, development::DevelopmentController>,
) -> Result<supervisor::Status, Error> {
    stop_native(&state, &development)
}
fn stop_native(state: &Controller, development: &development::DevelopmentController) -> Result<supervisor::Status, Error> {
    development.emergency_signal();
    let incident=Uuid::new_v4().to_string();
    let persisted = development.persist_incident(&incident);
    let mut client = state.client.try_lock().map_err(|_| controller_error())?;
    let reply = client.as_mut().ok_or_else(controller_error)?
        .call(Request::StopIncident{incident}).map_err(|_| controller_error())?;
    persisted.map_err(|_| controller_error())?;
    match reply {
        Reply::Supervisor { status } => Ok(status),
        _ => Err(error()),
    }
}

#[tauri::command]
fn integration_history(
    state: tauri::State<'_, Controller>,
) -> Result<Vec<integration::LabResult>, Error> {
    match state.call(Request::IntegrationHistory {})? {
        Reply::IntegrationHistory { runs } => Ok(runs),
        _ => Err(error()),
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DashboardRequest {
    api_version: u32,
    run_id: String,
    generation: i64,
}
#[tauri::command]
fn dashboard_status(state: tauri::State<'_, Controller>) -> Result<Option<dashboard::View>, Error> {
    match state.call(Request::DashboardStatus {})? {
        Reply::Dashboard { view } => Ok(view),
        _ => Err(error()),
    }
}
#[tauri::command]
fn dashboard_start(
    state: tauri::State<'_, Controller>,
    request: DashboardRequest,
) -> Result<dashboard::View, Error> {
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
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelRequest {
    api_version: u32,
    run_id: String,
    generation: i64,
}
#[tauri::command]
fn model_status(state: tauri::State<'_, Controller>) -> Result<Option<model_lab::View>, Error> {
    match state.call(Request::ModelStatus {})? {
        Reply::Model { view } => Ok(view),
        _ => Err(error()),
    }
}
#[tauri::command]
fn model_start(
    state: tauri::State<'_, Controller>,
    request: ModelRequest,
) -> Result<model_lab::View, Error> {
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
}
#[tauri::command]
fn repository_status(
    state: tauri::State<'_, Controller>,
) -> Result<Option<repository_review::View>, Error> {
    match state.call(Request::RepositoryStatus {})? {
        Reply::Repository { view } => Ok(view),
        _ => Err(error()),
    }
}
#[tauri::command]
fn repository_live_status(
    state: tauri::State<'_, Controller>,
) -> Result<Option<repository_live::View>, Error> {
    match state.call(Request::RepositoryLiveStatus {})? {
        Reply::RepositoryLive { view } => Ok(view),
        _ => Err(error()),
    }
}
#[tauri::command]
fn repository_live_start(
    state: tauri::State<'_, Controller>,
    request: ModelRequest,
) -> Result<repository_live::View, Error> {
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
}
#[tauri::command]
fn real_source_status(
    state: tauri::State<'_, Controller>,
) -> Result<Option<real_source_review::View>, Error> {
    match state.call(Request::RealSourceStatus {})? {
        Reply::RealSource { view } => Ok(view),
        _ => Err(error()),
    }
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
fn patch_status(
    state: tauri::State<'_, Controller>,
) -> Result<Option<patch_dashboard::View>, Error> {
    match state.call(Request::PatchStatus {})? {
        Reply::Patch { view } => Ok(view),
        _ => Err(error()),
    }
}
#[tauri::command]
fn patch_action(
    state: tauri::State<'_, Controller>,
    request: PatchRequest,
) -> Result<patch_dashboard::View, Error> {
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
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentPrepareRequest {
    api_version: u32,
    project_path: String,
}
#[tauri::command]
fn development_prepare(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
    request: DevelopmentPrepareRequest,
) -> Result<development::Preparation, development::DevelopmentError> {
    controller.verify(&state);
    if request.api_version != 1 {
        return Err(development::DevelopmentError {
            code: "DEVELOPMENT_REQUEST_REJECTED",
            diagnostic: None,
        });
    }
    state.prepare(request.project_path)
}
#[tauri::command]
fn development_status(
    state: tauri::State<'_, development::DevelopmentController>,
) -> development::DevelopmentView {
    state.status()
}
#[tauri::command]
fn development_models(
    state: tauri::State<'_, development::DevelopmentController>,
) -> Result<Vec<development::InstalledModel>, development::DevelopmentError> {
    state.models()
}
#[tauri::command]
fn development_start(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
    request: development::StartRequest,
) -> Result<development::DevelopmentView, development::DevelopmentError> {
    controller.verify(&state);
    state.start(request)
}
#[tauri::command]
fn development_recover(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
    request: development::StartRequest,
) -> Result<development::DevelopmentView, development::DevelopmentError> {
    controller.verify(&state);
    state.recover(request)
}
#[tauri::command]
async fn development_cancel(
    state: tauri::State<'_, development::DevelopmentController>,
) -> Result<development::DevelopmentView, Error> {
    Ok(state.cancel())
}
#[tauri::command]
fn development_pause(
    state: tauri::State<'_, development::DevelopmentController>,
) -> Result<development::DevelopmentView, development::DevelopmentError> {
    state.pause()
}
#[tauri::command]
fn development_resume(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
) -> Result<development::DevelopmentView, development::DevelopmentError> {
    controller.verify(&state);
    state.resume()
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentRollbackRequest {
    api_version: u32,
    run_id: String,
}
#[tauri::command]
fn development_rollback(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
    request: DevelopmentRollbackRequest,
) -> Result<development::DevelopmentView, development::DevelopmentError> {
    controller.verify(&state);
    if request.api_version != 1 {
        return Err(development::DevelopmentError {
            code: "DEVELOPMENT_REQUEST_REJECTED",
            diagnostic: None,
        });
    }
    state.rollback(request.run_id)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentApprovalRequest {
    api_version: u32,
    run_id: String,
}
#[tauri::command]
fn development_approve(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
    request: DevelopmentApprovalRequest,
) -> Result<development::DevelopmentView, development::DevelopmentError> {
    controller.verify(&state);
    if request.api_version != 1 {
        return Err(development::DevelopmentError {
            code: "DEVELOPMENT_REQUEST_REJECTED",
            diagnostic: None,
        });
    }
    state.approve(&request.run_id)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DevelopmentExportRequest {
    api_version: u32,
    run_id: String,
    destination: String,
}
#[tauri::command]
fn development_export(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
    request: DevelopmentExportRequest,
) -> Result<development::DevelopmentView, development::DevelopmentError> {
    controller.verify(&state);
    if request.api_version != 1 {
        return Err(development::DevelopmentError {
            code: "DEVELOPMENT_REQUEST_REJECTED",
            diagnostic: None,
        });
    }
    state.export(&request.run_id, request.destination)
}
#[tauri::command]
fn development_create_demo(
    controller:tauri::State<'_,Controller>,
    state: tauri::State<'_, development::DevelopmentController>,
) -> Result<String, development::DevelopmentError> {
    controller.verify(&state);
    state.create_demo()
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
    tauri::Builder::default()
        .setup(|app| {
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
            let dev=development::DevelopmentController::pending(development_dir);
            app.state::<Controller>().verify(&dev);
            app.manage(dev);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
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
        ])
        .run(context)
        .expect("Preview startup failed");
}
#[cfg(test)]
mod tests {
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
        assert_eq!(background_process_creation_flags(), 0x08000000);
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
