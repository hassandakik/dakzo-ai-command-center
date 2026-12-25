mod autonomous;
#[cfg(test)]
mod autonomous_tests;
mod checkpoint;
mod intelligence;
mod isolation;
mod path_security;
mod profile;
mod provider;
mod sequential;
mod workspace;
/// Narrow shared helpers for the assistant, so both paths apply one denylist.
pub(crate) mod project_access {
    use std::path::Path;
    pub(crate) use super::{
        intelligence::secret_name,
        path_security::is_redirect,
        provider::{local_origin, parse_models},
        workspace::ignored_dir,
    };
    /// Fixed Git executable resolution, but with the owner's own Git identity
    /// and credential helper. Callers disable hooks, pagers and monitors.
    pub(crate) fn git_command(root: &Path) -> Result<std::process::Command, &'static str> {
        super::checkpoint::owner_git(root).map_err(|error| error.code())
    }
    pub(crate) fn summary(root: &Path) -> Result<super::intelligence::RepositorySummary, &'static str> {
        super::intelligence::scan(root).map(|index| index.summary()).map_err(|error| error.code())
    }
}
pub(crate) use provider::InstalledModel;

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const AUTHORIZATION_TTL: Duration = Duration::from_secs(10 * 60);
const PROVIDER_REQUEST_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const WORKFLOW_TIMEOUT: Duration = Duration::from_secs(autonomous::DEFAULT_PROJECT_BUDGET_SECONDS);

fn verification_attempt_timeout(test: &workspace::TestSpec) -> Duration {
    match test.profile {
        profile::VerificationProfile::Node => Duration::from_secs(90),
        profile::VerificationProfile::TypeScript | profile::VerificationProfile::ReactVite | profile::VerificationProfile::Python => {
            Duration::from_secs(5 * 60)
        }
        profile::VerificationProfile::Cargo => Duration::from_secs(15 * 60),
        profile::VerificationProfile::Tauri => Duration::from_secs(20 * 60),
        profile::VerificationProfile::Unsupported => Duration::from_secs(1),
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct DevelopmentError {
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<String>,
}
impl DevelopmentError {
    fn new(code: &'static str) -> Self {
        Self {
            code,
            diagnostic: None,
        }
    }
    fn workspace(error: workspace::WorkspaceError) -> Self {
        Self {
            code: error.code(),
            diagnostic: error.diagnostic().map(str::to_owned),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Preparation {
    pub authorization_token: String,
    pub canonical_path: String,
    pub test_label: String,
    pub expires_unix_ms: u64,
    pub repository: intelligence::RepositorySummary,
    pub profile: profile::VerificationProfile,
    pub image_reference: String,
    pub commands: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct DevelopmentView {
    pub status: String,
    pub phase: String,
    pub progress: u8,
    pub project_path: Option<String>,
    pub run_id: Option<String>,
    pub recovery_of: Option<String>,
    pub workspace_path: Option<String>,
    pub objective: Option<String>,
    pub model: Option<String>,
    pub plan: Option<provider::PlanResponse>,
    pub changed_files: Vec<String>,
    pub test_attempts: u8,
    pub logs: Vec<String>,
    pub report: Option<String>,
    pub error: Option<String>,
    pub baseline_checkpoint: Option<String>,
    pub candidate_checkpoint: Option<String>,
    pub rollback_available: bool,
    pub diff: Option<String>,
    pub evidence: Option<CompletionEvidence>,
    pub repository: Option<intelligence::RepositorySummary>,
    pub context: Option<intelligence::ContextSelection>,
    pub current_task: Option<String>,
    pub task_index: usize,
    pub task_total: usize,
    pub current_role: Option<autonomous::AiRole>,
    pub task_queue: Vec<autonomous::DurableTask>,
    pub batch_index: usize,
    pub batch_total: usize,
    pub inference: Vec<autonomous::InferenceRecord>,
    pub blockers: Vec<String>,
    pub budget: Option<autonomous::BudgetSnapshot>,
    pub selected_model: Option<String>,
    pub completed_task_count: usize,
    pub approved: bool,
    pub approval_sha256: Option<String>,
    pub export_path: Option<String>,
}
impl Default for DevelopmentView {
    fn default() -> Self {
        Self {
            status: "IDLE".into(),
            phase: "Awaiting project authorization".into(),
            progress: 0,
            project_path: None,
            run_id: None,
            recovery_of: None,
            workspace_path: None,
            objective: None,
            model: None,
            plan: None,
            changed_files: Vec::new(),
            test_attempts: 0,
            logs: Vec::new(),
            report: None,
            error: None,
            baseline_checkpoint: None,
            candidate_checkpoint: None,
            rollback_available: false,
            diff: None,
            evidence: None,
            repository: None,
            context: None,
            current_task: None,
            task_index: 0,
            task_total: 0,
            current_role: None,
            task_queue: Vec::new(),
            batch_index: 0,
            batch_total: 0,
            inference: Vec::new(),
            blockers: Vec::new(),
            budget: None,
            selected_model: None,
            completed_task_count: 0,
            approved: false,
            approval_sha256: None,
            export_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CompletionEvidence {
    pub baseline: workspace::TestEvidence,
    pub candidate: workspace::TestEvidence,
    pub baseline_isolation: isolation::IsolationEvidence,
    pub candidate_isolation: isolation::IsolationEvidence,
    pub tests_immutable: bool,
    pub source_manifest_verified: bool,
    pub baseline_checkpoint: String,
    pub candidate_checkpoint: String,
    pub diff_sha256: String,
    pub rollback_verified: bool,
}

#[derive(Clone)]
struct Authorization {
    token: String,
    canonical_path: String,
    test: workspace::TestSpec,
    source_manifest_sha256: String,
    repository: intelligence::RepositorySummary,
    expires_unix_ms: u64,
}
struct State {
    authorization: Option<Authorization>,
    pending_preparation: Option<Uuid>,
    view: DevelopmentView,
    active_cancel: Option<Arc<AtomicBool>>,
    active_pause: Option<Arc<AtomicBool>>,
    active_paused: Option<Arc<AtomicBool>>,
    active_run: Option<String>,
    active_started: Option<Instant>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActiveRun {
    schema: u32,
    run_id: String,
    project_path: String,
    workspace_path: String,
    objective: String,
    model: String,
    #[serde(default)]
    fallback_models: Vec<String>,
    #[serde(default)]
    allow_model_escalation: bool,
    #[serde(default)]
    project_budget_seconds: Option<u64>,
    #[serde(default)]
    source_manifest: String,
    #[serde(default)]
    test_manifest: String,
    recovery_of: Option<String>,
}

#[derive(Debug, Clone)]
struct FailedInference {
    kind: String,
    attempt: provider::InferenceAttempt,
}
type FailedInferenceSink = Mutex<Vec<FailedInference>>;
type ProviderFn = Arc<
    dyn Fn(
            &str,
            &str,
            &AtomicBool,
            &FailedInferenceSink,
        ) -> Result<provider::Generation, &'static str>
        + Send
        + Sync,
>;
#[cfg(test)]
type TestProviderFn =
    Arc<dyn Fn(&str, &str, &AtomicBool) -> Result<String, &'static str> + Send + Sync>;
#[cfg(test)]
type TestRoutedProviderFn = Arc<
    dyn Fn(&str, &str, &str, &AtomicBool) -> Result<provider::Generation, &'static str>
        + Send
        + Sync,
>;
type VerifierFn = Arc<
    dyn Fn(
            &Path,
            &Path,
            &workspace::TestSpec,
            &Path,
            &Arc<AtomicBool>,
            Duration,
            u8,
        ) -> Result<workspace::TestResult, workspace::WorkspaceError>
        + Send
        + Sync,
>;
type IsolationRunnerFn = Arc<
    dyn Fn(
            &Path,
            &Path,
            &isolation::Staged,
            &workspace::TestSpec,
            &Path,
            &Arc<AtomicBool>,
            Duration,
            u8,
        ) -> Result<workspace::TestResult, workspace::WorkspaceError>
        + Send
        + Sync,
>;
type IsolationStageFn = Arc<
    dyn Fn(
            &Path,
            &workspace::TestSpec,
            &AtomicBool,
        ) -> Result<isolation::Staged, workspace::WorkspaceError>
        + Send
        + Sync,
>;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StartRequest {
    pub api_version: u32,
    pub authorization_token: String,
    pub objective: String,
    pub model: String,
    #[serde(default)]
    pub fallback_models: Vec<String>,
    #[serde(default)]
    pub allow_model_escalation: bool,
    #[serde(default)]
    pub project_budget_seconds: Option<u64>,
    #[serde(default)]
    pub recovery_run_id: Option<String>,
}

pub(crate) fn stop_marker_present(base: &Path) -> bool {
    match fs::symlink_metadata(base.join("emergency-stop.latch")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        _ => true,
    }
}

pub(crate) fn marker_id(base:&Path)->String {
    let path=base.join("emergency-stop.latch");
    let valid=(|| {
        let metadata=fs::symlink_metadata(&path).ok()?;
        if !metadata.is_file() || metadata.len()>512 {return None}
        let value:serde_json::Value=serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        if value["schema"]!=1 {return None}
        Some(Uuid::parse_str(value["incident"].as_str()?).ok()?.to_string())
    })();
    valid.unwrap_or_else(||Uuid::nil().to_string())
}

// One linearization point for local stop and publication. The filesystem
// check observes other processes but is not an interprocess atomic fence.
#[derive(Default)]
struct CommitGate(std::sync::atomic::AtomicU8);
struct Admission<'a>(&'a CommitGate);
impl Drop for Admission<'_> {
    fn drop(&mut self) { self.0.0.fetch_and(!2,Ordering::AcqRel); }
}
impl CommitGate {
    fn stop(&self)->u8 { self.0.fetch_or(1,Ordering::AcqRel) }
    // The controller-loss bit shares the publication CAS. It cannot turn a
    // lost heartbeat into an emergency incident, or be cleared by a late poll.
    fn disconnect(&self) { self.0.fetch_or(4, Ordering::AcqRel); }
    fn disconnected(&self)->bool { self.0.load(Ordering::Acquire) & 4 != 0 }
    fn stopped(&self)->bool { self.0.load(Ordering::Acquire)&1!=0 }
    fn admit(&self,base:&Path)->Result<Admission<'_>,DevelopmentError> {
        if stop_marker_present(base) { self.stop(); }
        self.0.compare_exchange(0,2,Ordering::AcqRel,Ordering::Acquire)
            .map(|_|Admission(self)).map_err(|bits|DevelopmentError::new(
                if bits&1!=0 {"EMERGENCY_STOP_LATCHED"}else if bits&4!=0 {"CONTROLLER_LOST"}else{"COMMIT_IN_PROGRESS"}))
    }
    fn failure(&self,code:&'static str)->DevelopmentError {
        DevelopmentError::new(if self.stopped() {"ADMITTED_BEFORE_STOP_OUTCOME_UNCERTAIN"}
            else if self.disconnected() {"ADMITTED_BEFORE_CONTROLLER_LOSS_OUTCOME_UNCERTAIN"}
            else {code})
    }
    fn report(&self,view:&mut DevelopmentView) {
        if self.stopped() { view.logs.push("Operation admitted before emergency stop. Verify its recorded outcome.".into()); }
        else if self.disconnected() {
            view.logs.push("Controller lost after admission. Verify the recorded outcome.".into());
        }
    }
}

struct MarkerWatch(Option<std::sync::mpsc::Sender<()>>,Option<std::thread::JoinHandle<()>>);
impl MarkerWatch {
    fn start(base:PathBuf,gate:Arc<CommitGate>,cancel:Arc<AtomicBool>)->Result<Self,DevelopmentError>{
        let (end,rx)=std::sync::mpsc::channel();
        let worker=std::thread::Builder::new().name("dakzo-stop-watch".into()).spawn(move||{
            loop {
                if gate.stopped() || stop_marker_present(&base) {
                    gate.stop();
                    cancel.store(true,Ordering::Release);
                    break;
                }
                if !matches!(rx.recv_timeout(Duration::from_millis(75)),Err(std::sync::mpsc::RecvTimeoutError::Timeout)){break}
            }
        }).map_err(|_|DevelopmentError::new("STOP_WATCH_UNAVAILABLE"))?;
        Ok(Self(Some(end),Some(worker)))
    }
}
impl Drop for MarkerWatch {
    fn drop(&mut self){
        drop(self.0.take());
        if let Some(worker)=self.1.take(){let _=worker.join();}
    }
}

pub(crate) struct DevelopmentController {
    recovery: Arc<std::sync::atomic::AtomicU8>,
    generation: std::sync::atomic::AtomicI64,
    verified: AtomicBool,
    gate: Arc<CommitGate>,
    // No workflow, filesystem or controller IPC runs while this slot is held.
    stop_slot: Mutex<Option<std::sync::Weak<AtomicBool>>>,
    base_dir: PathBuf,
    state: Arc<Mutex<State>>,
}
impl DevelopmentController {
    #[cfg(test)]
    pub(crate) fn new(base_dir:PathBuf)->Self {
        let dev=Self::pending(base_dir);
        dev.recovery.store(1,Ordering::Release);
        dev.verified.store(true,Ordering::Release);
        dev
    }
    // Both local records can be deleted by a same-user process. This is
    // recovery redundancy, not protected custody or a rearm mechanism.
    pub(crate) fn observe_journal(&self,status:Option<&crate::supervisor::Status>){
        if let Some(s)=status {
            if s.stop_state=="EMERGENCY_STOPPED" {
                self.emergency_signal();
                if let Some(id)=&s.incident {
                    if !stop_marker_present(&self.base_dir){let _=self.persist_incident(id);}
                }
            }
        }
        let ready = status.is_some_and(|s| {
            s.stop_state == "STARTUP_DENY" && s.incident.is_none() && s.stop_latched
                && !s.dispatch_allowed && s.active_leases == 0 && s.unresolved_operations == 0
                && s.stop_generation >= 0
                && self.generation.fetch_max(s.stop_generation, Ordering::AcqRel) <= s.stop_generation
        });
        if !ready {
            // Pending startup without proof stays blocked. Losing proof after
            // verification also revokes publication and cancels the current job.
            if self.verified.load(Ordering::Acquire) && !self.gate.stopped() {
                self.controller_lost();
            }
            self.verified.store(false, Ordering::Release);
        } else if !self.gate.disconnected() && !self.gate.stopped() {
            self.verified.store(true, Ordering::Release);
        }
    }
    pub(crate) fn pending(base_dir: PathBuf) -> Self {
        let view = reconcile_persisted(&base_dir).unwrap_or_default();
        Self {
            recovery: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            generation: std::sync::atomic::AtomicI64::new(-1),
            verified: AtomicBool::new(false),
            gate: Arc::new(CommitGate(std::sync::atomic::AtomicU8::new(u8::from(!base_dir.as_os_str().is_empty() && stop_marker_present(&base_dir))))),
            stop_slot: Mutex::new(None),
            base_dir,
            state: Arc::new(Mutex::new(State {
                authorization: None,
                pending_preparation: None,
                view,
                active_cancel: None,
                active_pause: None,
                active_paused: None,
                active_run: None,
                active_started: None,
            })),
        }
    }
    pub(crate) fn desktop_lock(&self)->Option<rusqlite::Connection>{
        if self.base_dir.as_os_str().is_empty(){return None}
        fs::create_dir_all(&self.base_dir).ok()?;
        crate::supervisor::acquire(&self.base_dir.join("development-lock.sqlite")).ok()
    }
    pub(crate) fn controller_lost(&self){
        self.gate.disconnect();
        self.verified.store(false,Ordering::Release);
        let slot=self.stop_slot.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(cancel)=slot.as_ref().and_then(std::sync::Weak::upgrade){
            cancel.store(true,Ordering::Release);
        }
    }
    pub(crate) fn recover_containers(&self) {
        if self.base_dir.as_os_str().is_empty() {return}
        let result=isolation::recover_owned(&self.base_dir);
        if let Ok(ids)=&result {
            if let Ok(mut state)=self.state.lock(){
                for id in ids {state.view.logs.push(id.clone());}
            }
        }
        if let Err(e)=&result {
            if let Ok(mut state)=self.state.lock(){
                state.view.logs.push(format!("Recovery failed {} {}",e.code(),e.diagnostic().unwrap_or("")));
            }
        }
        self.recovery.store(if result.is_ok(){1}else{2},Ordering::Release);
    }
    fn check_stop(&self) -> Result<(), DevelopmentError> {
        self.check_journal()?;
        match self.recovery.load(Ordering::Acquire) {
            1=>Ok(()),
            0=>Err(DevelopmentError::new("CONTAINER_RECOVERY_PENDING")),
            _=>Err(DevelopmentError::new("CONTAINER_RECOVERY_FAILED")),
        }
    }
    /// Stop latch and verified controller journal, required by every AI run.
    /// Container recovery additionally gates work that can start a container.
    pub(crate) fn ai_admitted(&self) -> Result<(), &'static str> {
        self.check_journal().map_err(|error| error.code)
    }
    fn check_journal(&self) -> Result<(), DevelopmentError> {
        if self.gate.stopped() || (!self.base_dir.as_os_str().is_empty() && stop_marker_present(&self.base_dir)) {
            self.emergency_signal();
            return Err(DevelopmentError::new("EMERGENCY_STOP_LATCHED"));
        }
        if self.gate.disconnected(){return Err(DevelopmentError::new("CONTROLLER_LOST"))}
        if self.base_dir.as_os_str().is_empty() || !self.verified.load(Ordering::Acquire) {
            return Err(DevelopmentError::new("RECOVERY_BLOCKED"));
        }
        Ok(())
    }
    fn register_stop(&self, cancel: &Arc<AtomicBool>) -> Result<(), DevelopmentError> {
        let mut slot = self.stop_slot.lock().unwrap_or_else(|e| e.into_inner());
        if self.gate.stopped() {
            return Err(DevelopmentError::new("EMERGENCY_STOP_LATCHED"));
        }
        if self.gate.disconnected() {
            return Err(DevelopmentError::new("CONTROLLER_LOST"));
        }
        *slot = Some(Arc::downgrade(cancel));
        Ok(())
    }
    pub(crate) fn emergency_signal(&self) {
        self.gate.stop();
        let slot = self.stop_slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cancel) = slot.as_ref().and_then(std::sync::Weak::upgrade) {
            cancel.store(true, Ordering::Release);
        }
    }
    pub(crate) fn saved_incident(&self,id:&str)->bool{
        !self.base_dir.as_os_str().is_empty() && marker_id(&self.base_dir)==id
    }
    pub(crate) fn persist_stop(&self) -> std::io::Result<()> {
        self.persist_incident(&Uuid::new_v4().to_string())
    }
    pub(crate) fn persist_incident(&self,id:&str)->std::io::Result<()> {
        Self::write_incident(&self.base_dir,id)
    }
    pub(crate) fn write_incident(base:&Path,id:&str)->std::io::Result<()> {
        use std::io::Write;
        if base.as_os_str().is_empty(){return Err(std::io::ErrorKind::InvalidInput.into())}
        fs::create_dir_all(base)?;
        let path=base.join("emergency-stop.latch");
        // Publish complete bytes without ever overwriting the first incident.
        let temp=base.join(format!(".incident-{}",Uuid::new_v4()));
        let mut file=fs::OpenOptions::new().create_new(true).write(true).open(&temp)?;
        let result=(|| {
            let time=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
            file.write_all(serde_json::json!({"schema":1,"incident":id,"unix_seconds":time}).to_string().as_bytes())?;
            file.sync_all()?;
            drop(file);
            match fs::hard_link(&temp,&path) {
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists && fs::symlink_metadata(&path)?.is_file()=>Ok(()),
                Ok(())=>Ok(()),
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>Err(e),
                Err(_)=>{
                    let bytes=fs::read(&temp)?;
                    let mut fallback=fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
                    fallback.write_all(&bytes)?;
                    fallback.sync_all()
                },
            }
        })();
        let _=fs::remove_file(temp);
        result
    }
    /// Runs commands of a technology adapter in the verified sandbox, or not
    /// at all. The same admission, stop signal, single job and copy of the
    /// project apply as for a coding run; the project itself is only read.
    pub(crate) fn run_adapter(&self, project: &Path, commands: &[Vec<String>], cancel: &Arc<AtomicBool>) -> Result<isolation::AdapterRun, DevelopmentError> {
        self.check_stop()?;
        let run_id = Uuid::new_v4().to_string();
        let before = {
            let mut state = self.state.lock().map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
            if state.active_cancel.is_some() {
                return Err(DevelopmentError::new("DEVELOPMENT_ALREADY_RUNNING"));
            }
            self.register_stop(cancel)?;
            state.authorization = None;
            state.pending_preparation = None;
            state.active_cancel = Some(cancel.clone());
            state.active_run = Some(run_id.clone());
            state.view.clone()
        };
        let run_root = self.base_dir.join(&run_id);
        let result = (|| {
            let _watch = MarkerWatch::start(self.base_dir.clone(), self.gate.clone(), cancel.clone())?;
            isolation::bind_recovery(self.recovery.clone());
            let seen = workspace::inspect_for(project, commands).map_err(DevelopmentError::workspace)?;
            fs::create_dir_all(&run_root).map_err(|_| DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))?;
            // The sandbox is verified before anything of the project is copied.
            let staged = isolation::stage_for_spec(&run_root, &seen.test, cancel).map_err(DevelopmentError::workspace)?;
            let work = run_root.join("workspace");
            workspace::copy_for(Path::new(&seen.canonical_path), &work, &seen.test).map_err(DevelopmentError::workspace)?;
            self.check_stop()?;
            isolation::run_adapter(&run_root, &work, &staged, &seen.test, commands, cancel).map_err(DevelopmentError::workspace)
        })();
        // Only this folder, made above. It holds a copy and no approved result.
        let _ = fs::remove_dir_all(&run_root);
        if let Ok(mut state) = self.state.lock() {
            if state.active_run.as_deref() == Some(run_id.as_str()) {
                state.active_cancel = None;
                state.active_run = None;
                state.view = before;
            }
        }
        result
    }
    pub(crate) fn prepare(&self, project_path: String) -> Result<Preparation, DevelopmentError> {
        self.prepare_with_inspection(project_path, workspace::inspect_project)
    }

    fn prepare_with_inspection(
        &self,
        project_path: String,
        inspect: impl FnOnce(&Path) -> Result<workspace::Inspection, workspace::WorkspaceError>,
    ) -> Result<Preparation, DevelopmentError> {
        self.check_stop()?;
        if project_path.len() > 1024 || project_path.trim() != project_path {
            return Err(DevelopmentError::new("PROJECT_PATH_REJECTED"));
        }
        let preparation_id = Uuid::new_v4();
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
            if state.active_cancel.is_some() {
                return Err(DevelopmentError::new("DEVELOPMENT_ALREADY_RUNNING"));
            }
            // A later preparation, cancellation or launch invalidates this inspection.
            state.authorization = None;
            state.pending_preparation = Some(preparation_id);
        }
        let inspection = match inspect(Path::new(&project_path)) {
            Ok(value) => value,
            Err(error) => {
                let mut state = self.state.lock()
                    .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
                if state.pending_preparation != Some(preparation_id) {
                    return Err(DevelopmentError::new("PREPARATION_INVALIDATED"));
                }
                state.pending_preparation = None;
                return Err(DevelopmentError::new(error.code()));
            }
        };
        let expires_unix_ms = SystemTime::now()
            .checked_add(AUTHORIZATION_TTL)
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .ok_or_else(|| DevelopmentError::new("CLOCK_UNAVAILABLE"))?;
        let token = Uuid::new_v4().to_string();
        let prepared = Preparation {
            authorization_token: token.clone(),
            canonical_path: inspection.canonical_path.clone(),
            test_label: inspection.test.label.clone(),
            expires_unix_ms,
            repository: inspection.repository.clone(),
            profile: inspection.test.profile,
            image_reference: inspection.test.image_reference.clone(),
            commands: inspection.test.commands.clone(),
        };
        let mut state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some() {
            return Err(DevelopmentError::new("DEVELOPMENT_ALREADY_RUNNING"));
        }
        if state.pending_preparation != Some(preparation_id) {
            return Err(DevelopmentError::new("PREPARATION_INVALIDATED"));
        }
        state.pending_preparation = None;
        self.check_stop()?;
        state.authorization = Some(Authorization {
            token,
            canonical_path: inspection.canonical_path.clone(),
            test: inspection.test,
            source_manifest_sha256: inspection.source_manifest_sha256,
            repository: inspection.repository.clone(),
            expires_unix_ms,
        });
        if state.view.status == "INTERRUPTED"
            || state.view.error.as_deref() == Some("INTERRUPTED_RUN_RECOVERED")
        {
            state.view.status = "INTERRUPTED".into();
            state.view.phase =
                "Interrupted run retained; manifests revalidated for renewed authorization".into();
            state.view.project_path = Some(inspection.canonical_path);
        } else if matches!(state.view.status.as_str(), "FAILED" | "CANCELLED") {
            state.view.phase="Terminal run retained; manifests revalidated for explicitly authorized checkpoint continuation".into();
            state.view.project_path = Some(inspection.canonical_path);
            state.view.repository = Some(inspection.repository);
        } else {
            state.view = DevelopmentView {
                status: "READY".into(),
                phase: "Project prepared; explicit authorization required".into(),
                project_path: Some(inspection.canonical_path),
                repository: Some(inspection.repository),
                ..DevelopmentView::default()
            };
        }
        Ok(prepared)
    }
    pub(crate) fn status(&self) -> DevelopmentView {
        let blocked=self.check_stop().err();
        self.state
            .lock()
            .map(|state| {
                let mut view = state.view.clone();
                if let (Some(reason),None)=(&blocked,&state.active_cancel) {
                    // Overlay the lock without replacing retained terminal evidence.
                    view.status = "BLOCKED".into();
                    view.phase = "Emergency stop latched. Restart requires protected authorization.".into();
                    if reason.code=="RECOVERY_BLOCKED" {view.phase="Controller journal unverified. Development blocked.".into();}
                    match reason.code {
                        "CONTROLLER_LOST"=>view.phase="Controller lost. Restart required.".into(),
                        "CONTAINER_RECOVERY_PENDING"=>view.phase="Container recovery pending".into(),
                        "CONTAINER_RECOVERY_FAILED"=>view.phase="Cannot verify container cleanup. Check WSL and Podman.".into(),
                        _=>{}
                    }
                    view.error = Some(reason.code.into());
                    view.rollback_available = false;
                }
                if let (Some(started), Some(budget)) = (state.active_started, view.budget.as_mut())
                {
                    budget.elapsed_ms = budget
                        .elapsed_ms
                        .max(started.elapsed().as_millis().min(u64::MAX as u128) as u64)
                        .min(budget.authorized_ms);
                    budget.remaining_ms = budget.authorized_ms.saturating_sub(budget.elapsed_ms);
                }
                view
            })
            .unwrap_or_else(|_| DevelopmentView {
                status: "FAILED".into(),
                phase: "State unavailable".into(),
                error: Some("DEVELOPMENT_STATE_UNAVAILABLE".into()),
                ..DevelopmentView::default()
            })
    }
    pub(crate) fn models(&self) -> Result<Vec<provider::InstalledModel>, DevelopmentError> {
        provider::discover_models(&AtomicBool::new(false)).map_err(DevelopmentError::new)
    }
    fn require_qualified_profile(&self) -> Result<(), DevelopmentError> {
        let state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        let test = &state
            .authorization
            .as_ref()
            .ok_or_else(|| DevelopmentError::new("AUTHORIZATION_REQUIRED"))?
            .test;
        let descriptor = profile::descriptor(test.profile);
        if test.profile != profile::VerificationProfile::Unsupported
            && test.image_reference == descriptor.image_reference
            && test.commands
                == descriptor
                    .commands
                    .iter()
                    .map(|command| {
                        command
                            .iter()
                            .map(|value| (*value).to_owned())
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
        {
            return Ok(());
        }
        Err(DevelopmentError{code:"VERIFICATION_PROFILE_NOT_QUALIFIED",diagnostic:Some("The repository profile is unsupported or its fixed command/image policy no longer matches the authorized preparation. No image pull, dependency download, network access, or Windows-host execution was attempted.".into())})
    }
    #[cfg(test)]
    fn authorization_matches(&self, token: &str, path: &str) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(u64::MAX);
        self.state
            .lock()
            .ok()
            .and_then(|state| state.authorization.clone())
            .is_some_and(|auth| {
                auth.token == token && auth.canonical_path == path && now <= auth.expires_unix_ms
            })
    }
    fn launch(
        &self,
        request: StartRequest,
        recovery: bool,
        project_budget: Duration,
        provider_fn: ProviderFn,
        verifier: VerifierFn,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.launch_with_clock(request, recovery, project_budget, provider_fn, verifier, || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis().min(u64::MAX as u128) as u64)
                .unwrap_or(u64::MAX)
        })
    }
    fn launch_with_clock(
        &self,
        request: StartRequest,
        recovery: bool,
        project_budget: Duration,
        provider_fn: ProviderFn,
        verifier: VerifierFn,
        clock: impl Fn() -> u64,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.check_stop()?;
        if request.api_version != 1
            || request.objective.trim().len() < 3
            || request.objective.len() > 2_000
            || request.model.is_empty()
            || request.model.len() > 64
            || !request
                .model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
        {
            return Err(DevelopmentError::new("DEVELOPMENT_REQUEST_REJECTED"));
        }
        if self.base_dir.as_os_str().is_empty()
            || autonomous::ExecutionBudget::new(project_budget.as_secs()).is_err()
        {
            return Err(DevelopmentError::new("PROJECT_BUDGET_REJECTED"));
        }
        if !recovery && request.recovery_run_id.is_some() {
            return Err(DevelopmentError::new("DEVELOPMENT_REQUEST_REJECTED"));
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some() {
            return Err(DevelopmentError::new("DEVELOPMENT_ALREADY_RUNNING"));
        }
        let explicitly_selected = request
            .recovery_run_id
            .as_deref()
            .map(|id| {
                selected_recovery_view(&self.base_dir, id)
                    .ok_or_else(|| DevelopmentError::new("RECOVERY_RUN_NOT_AVAILABLE"))
            })
            .transpose()?;
        if recovery
            && explicitly_selected.is_none()
            && !matches!(
                state.view.status.as_str(),
                "FAILED" | "CANCELLED" | "INTERRUPTED"
            )
        {
            return Err(DevelopmentError::new("RECOVERY_NOT_AVAILABLE"));
        }
        if !recovery && state.view.status != "READY" {
            return Err(DevelopmentError::new("DEVELOPMENT_NOT_READY"));
        }
        // Sample after lock acquisition and any retained recovery lookup.
        let now = clock();
        let auth = state
            .authorization
            .clone()
            .filter(|auth| auth.token == request.authorization_token && now <= auth.expires_unix_ms)
            .ok_or_else(|| DevelopmentError::new("AUTHORIZATION_REJECTED"))?;
        let current = workspace::inspect_project(Path::new(&auth.canonical_path))
            .map_err(|e| DevelopmentError::new(e.code()))?;
        if current.test != auth.test
            || current.source_manifest_sha256 != auth.source_manifest_sha256
        {
            return Err(DevelopmentError::new("AUTHORIZED_PROJECT_CHANGED"));
        }
        let retained = explicitly_selected.as_ref().unwrap_or(&state.view);
        let interrupted_continuation =
            recovery && explicitly_selected.is_none() && retained.status == "INTERRUPTED";
        let failed_continuation =
            recovery && retained.status == "FAILED" && retained.run_id.is_some();
        let continuation = interrupted_continuation || failed_continuation;
        let previous_run = retained.run_id.clone();
        let policy = autonomous::ModelPolicy::new(
            &request.model,
            request.fallback_models.clone(),
            request.allow_model_escalation,
            1,
            2,
        )
        .map_err(DevelopmentError::new)?;
        let initial_selected_model = if continuation {
            policy
                .restored_model(&retained.inference)
                .map_err(DevelopmentError::new)?
                .to_owned()
        } else {
            request.model.clone()
        };
        let run_id = if interrupted_continuation {
            previous_run
                .clone()
                .unwrap_or_else(|| Uuid::new_v4().to_string())
        } else {
            Uuid::new_v4().to_string()
        };
        let recovery_of = if interrupted_continuation {
            state.view.recovery_of.clone()
        } else if recovery {
            previous_run.clone()
        } else {
            None
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let work = self.base_dir.join(&run_id).join("workspace");
        let starting = DevelopmentView {
            status: if continuation {
                "RECOVERING"
            } else {
                "COPYING"
            }
            .into(),
            phase: if continuation {
                "Validating durable checkpoints before continuation"
            } else {
                "Creating disposable workspace"
            }
            .into(),
            progress: if continuation { state.view.progress } else { 5 },
            project_path: Some(auth.canonical_path.clone()),
            run_id: Some(run_id.clone()),
            recovery_of: recovery_of.clone(),
            workspace_path: Some(work.to_string_lossy().into_owned()),
            objective: Some(request.objective.clone()),
            model: Some(request.model.clone()),
            plan: None,
            changed_files: Vec::new(),
            test_attempts: 0,
            logs: vec![if recovery {
                "Recovery authorized; creating a fresh isolated workspace.".into()
            } else {
                "Execution authorized; creating an isolated workspace.".into()
            }],
            report: None,
            error: None,
            baseline_checkpoint: retained
                .baseline_checkpoint
                .clone()
                .filter(|_| continuation),
            candidate_checkpoint: None,
            rollback_available: false,
            diff: None,
            evidence: None,
            repository: Some(auth.repository.clone()),
            context: retained.context.clone().filter(|_| continuation),
            current_task: None,
            task_index: 0,
            task_total: if continuation { retained.task_total } else { 0 },
            current_role: None,
            task_queue: if continuation {
                retained.task_queue.clone()
            } else {
                Vec::new()
            },
            batch_index: 0,
            batch_total: if continuation {
                retained.batch_total
            } else {
                0
            },
            inference: if continuation {
                retained.inference.clone()
            } else {
                Vec::new()
            },
            blockers: Vec::new(),
            budget: autonomous::ExecutionBudget::new(project_budget.as_secs())
                .ok()
                .map(|value| value.snapshot()),
            selected_model: Some(initial_selected_model),
            completed_task_count: if continuation {
                retained.completed_task_count
            } else {
                0
            },
            approved: false,
            approval_sha256: None,
            export_path: None,
        };
        // Reinspection and preparation of the view may outlive the grant.
        // Reject before writing any run journal or starting a worker.
        if clock() > auth.expires_unix_ms {
            state.authorization = None;
            return Err(DevelopmentError::new("AUTHORIZATION_REJECTED"));
        }
        self.check_stop()?;
        self.register_stop(&cancel)?;
        let watch=MarkerWatch::start(self.base_dir.clone(),self.gate.clone(),cancel.clone())?;
        self.check_stop()?;
        let run_root = self.base_dir.join(&run_id);
        if interrupted_continuation {
            let active: ActiveRun = fs::read(run_root.join("active-run.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .ok_or_else(|| DevelopmentError::new("RECOVERY_STATE_REJECTED"))?;
            if active.schema != 1
                || active.run_id != run_id
                || active.project_path != auth.canonical_path
                || active.workspace_path != work.to_string_lossy()
                || active.objective != request.objective
                || active.model != request.model
                || active.fallback_models != request.fallback_models
                || active.allow_model_escalation != request.allow_model_escalation
                || (!active.source_manifest.is_empty()
                    && active.source_manifest != auth.source_manifest_sha256)
                || (!active.test_manifest.is_empty()
                    && active.test_manifest != autonomous::test_manifest_id(&auth.test.files))
            {
                return Err(DevelopmentError::new("RECOVERY_IDENTITY_REJECTED"));
            }
        } else {
            fs::create_dir_all(&run_root)
                .map_err(|_| DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))?;
            if failed_continuation {
                let previous = previous_run
                    .as_deref()
                    .ok_or_else(|| DevelopmentError::new("RECOVERY_STATE_REJECTED"))?;
                seed_failed_continuation(&self.base_dir, previous, &run_id, &auth, &request)
                    .map_err(DevelopmentError::workspace)?;
            }
            let active = ActiveRun {
                schema: 1,
                run_id: run_id.clone(),
                project_path: auth.canonical_path.clone(),
                workspace_path: work.to_string_lossy().into_owned(),
                objective: request.objective.clone(),
                model: request.model.clone(),
                fallback_models: request.fallback_models.clone(),
                allow_model_escalation: request.allow_model_escalation,
                project_budget_seconds: request.project_budget_seconds,
                source_manifest: auth.source_manifest_sha256.clone(),
                test_manifest: autonomous::test_manifest_id(&auth.test.files),
                recovery_of: recovery_of.clone(),
            };
            let active_bytes = serde_json::to_vec_pretty(&active)
                .map_err(|_| DevelopmentError::new("STATE_PERSIST_FAILED"))?;
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(run_root.join("active-run.json"))
                .and_then(|mut file| {
                    use std::io::Write;
                    file.write_all(&active_bytes)?;
                    file.sync_all()
                })
                .map_err(|_| DevelopmentError::new("STATE_PERSIST_FAILED"))?;
        }
        self.check_stop()?;
        // Consume once while holding the same lock that reserves the active run.
        // A failed spawn or cancelled run requires a fresh preparation.
        state.authorization = None;
        state.pending_preparation = None;
        state.active_cancel = Some(cancel.clone());
        state.active_pause = Some(pause.clone());
        state.active_paused = Some(paused.clone());
        state.active_run = Some(run_id.clone());
        state.active_started = Some(Instant::now());
        state.view = starting.clone();
        drop(state);
        let shared = self.state.clone();
        let source = PathBuf::from(auth.canonical_path);
        let runs = self.base_dir.clone();
        let objective = request.objective;
        let model = request.model;
        let test = auth.test;
        let source_manifest_sha256 = auth.source_manifest_sha256;
        let gate=self.gate.clone();
        let recovery_flag=self.recovery.clone();
        let thread_run_id = run_id.clone();
        let spawn=std::thread::Builder::new().name("dakzo-development-worker".into()).spawn(move||{
            let _watch=watch;
            isolation::bind_recovery(recovery_flag);
            let update_shared=shared.clone();let update_run=thread_run_id.clone();let provider_cancel=cancel.clone();let update_pause=pause.clone();let update_paused=paused.clone();let terminal_cancel=cancel.clone();let update_cancel=terminal_cancel.clone();
            let failed_inference=Arc::new(FailedInferenceSink::new(Vec::new()));let provider_failed_inference=failed_inference.clone();let mut admission=None;
            let mut terminal=run_workflow(&mut ||{
                admission=gate.admit(&runs).ok();
                admission.is_some()
            },&source,&runs,&objective,&model,test,&source_manifest_sha256,thread_run_id.clone(),recovery_of,continuation,project_budget,cancel,pause,paused,
                move|kind,prompt|provider_fn(kind,prompt,&provider_cancel,&provider_failed_inference),move|run_root,work,test,probe,cancel,timeout,sequence|verifier(run_root,work,test,probe,cancel,timeout,sequence),move|view|{
                    if matches!(view.status.as_str(),"COMPLETED"|"FAILED"|"CANCELLED"){return}
                    if let Ok(mut state)=update_shared.lock(){if state.active_run.as_deref()==Some(update_run.as_str()){
                        state.view=view.clone();
                        if update_cancel.load(Ordering::Acquire){state.view.status="CANCELLING".into();state.view.phase="Cancellation requested".into();}
                        else if update_pause.load(Ordering::Acquire){state.view.status=if update_paused.load(Ordering::Acquire){"PAUSED"}else{"PAUSING"}.into();state.view.phase=if update_paused.load(Ordering::Acquire){"Paused at a verified orchestration boundary"}else{"Pause requested; finishing the current bounded operation"}.into();}
                    }}
                });
            if let Ok(mut failures)=failed_inference.lock(){for failure in failures.drain(..){let role=if failure.kind=="plan"{autonomous::AiRole::Architect}else if failure.kind=="review"{autonomous::AiRole::Reviewer}else{autonomous::AiRole::Developer};let attempt=failure.attempt;terminal.current_role=Some(role);terminal.selected_model=Some(attempt.model.clone());terminal.inference.push(autonomous::InferenceRecord{role,model:attempt.model,duration_ms:attempt.duration_ms,tokens:attempt.tokens,tokens_per_second:attempt.tokens_per_second,outcome:attempt.outcome});}}
            let run_root=runs.join(&thread_run_id);let terminal_path=run_root.join("terminal-state.json");
            if let Ok(mut state)=shared.lock(){if state.active_run.as_deref()==terminal.run_id.as_deref(){
                if admission.is_none() {
                    apply_cancellation_priority(&mut terminal,gate.stopped()||terminal_cancel.load(Ordering::Acquire)||state.view.status=="CANCELLING");
                } else {
                    terminal.logs.push("Completion admitted before final persistence.".into());
                    gate.report(&mut terminal);
                }
                let saved=persist_terminal_project_state(&run_root,&terminal).is_ok();
                if terminal.status!="INTERRUPTED"{let persisted=serde_json::to_vec_pretty(&serde_json::json!({"schema":1,"run_id":thread_run_id,"status":terminal.status,"phase":terminal.phase,"error":terminal.error,"progress":terminal.progress,"current_role":terminal.current_role,"selected_model":terminal.selected_model,"inference":terminal.inference}))
                    .ok().and_then(|bytes|fs::OpenOptions::new().create_new(true).write(true).open(&terminal_path).ok().and_then(|mut file|{use std::io::Write;file.write_all(&bytes).ok()?;file.sync_all().ok()?;Some(())})).is_some();
                if saved && persisted && terminal.error.as_deref()!=Some("REPORT_WRITE_FAILED"){let _=fs::remove_file(runs.join(&thread_run_id).join("active-run.json"));}else{terminal.status="FAILED".into();terminal.phase="Terminal state could not be persisted; run retained for recovery".into();terminal.error=Some("STATE_PERSIST_FAILED".into());terminal.report=None;terminal.evidence=None;terminal.rollback_available=false;}}
                if let (Some(started),Some(budget))=(state.active_started,terminal.budget.as_mut()){budget.elapsed_ms=budget.elapsed_ms.max(started.elapsed().as_millis().min(u64::MAX as u128) as u64).min(budget.authorized_ms);budget.remaining_ms=budget.authorized_ms.saturating_sub(budget.elapsed_ms);}state.view=terminal;state.active_cancel=None;state.active_pause=None;state.active_paused=None;state.active_run=None;state.active_started=None;
            }}
        });
        if spawn.is_err() {
            let mut state = self
                .state
                .lock()
                .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
            state.active_cancel = None;
            state.active_pause = None;
            state.active_paused = None;
            state.active_run = None;
            state.active_started = None;
            state.view.status = "FAILED".into();
            state.view.error = Some("WORKER_START_FAILED".into());
            return Err(DevelopmentError::new("WORKER_START_FAILED"));
        }
        Ok(starting)
    }
    pub(crate) fn start(&self, request: StartRequest) -> Result<DevelopmentView, DevelopmentError> {
        self.check_stop()?;
        self.require_qualified_profile()?;
        let project_budget = Duration::from_secs(
            request
                .project_budget_seconds
                .unwrap_or(autonomous::DEFAULT_PROJECT_BUDGET_SECONDS),
        );
        let budget = Arc::new(Mutex::new(
            autonomous::ExecutionBudget::new(project_budget.as_secs())
                .map_err(DevelopmentError::new)?,
        ));
        if request.recovery_run_id.is_some() {
            return Err(DevelopmentError::new("DEVELOPMENT_REQUEST_REJECTED"));
        }
        let started = Instant::now();
        let planning_deadline = started + project_budget.min(Duration::from_secs(15 * 60));
        let run_deadline = started + project_budget;
        let installed = provider::discover_models(&AtomicBool::new(false))
            .map_err(DevelopmentError::new)?
            .into_iter()
            .map(|item| item.name)
            .collect::<std::collections::BTreeSet<_>>();
        let policy = autonomous::ModelPolicy::new(
            &request.model,
            request.fallback_models.clone(),
            request.allow_model_escalation,
            1,
            2,
        )
        .map_err(DevelopmentError::new)?;
        let router = Arc::new(Mutex::new(
            autonomous::ModelRouter::new(policy, &installed).map_err(DevelopmentError::new)?,
        ));
        self.launch(
            request,
            false,
            project_budget,
            Arc::new(move |kind, prompt, cancel, failed| {
                routed_generate(
                    &router,
                    &budget,
                    kind,
                    prompt,
                    cancel,
                    if kind == "plan" {
                        planning_deadline
                    } else {
                        run_deadline
                    },
                    Some(failed),
                )
            }),
            production_verifier(),
        )
    }
    pub(crate) fn recover(
        &self,
        request: StartRequest,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.check_stop()?;
        self.require_qualified_profile()?;
        let project_budget = Duration::from_secs(
            request
                .project_budget_seconds
                .unwrap_or(autonomous::DEFAULT_PROJECT_BUDGET_SECONDS),
        );
        let budget = Arc::new(Mutex::new(
            autonomous::ExecutionBudget::new(project_budget.as_secs())
                .map_err(DevelopmentError::new)?,
        ));
        if request.recovery_run_id.as_deref().is_some_and(|id|
            Uuid::parse_str(id).ok().map(|value| value.to_string()).as_deref() != Some(id)
        ) {
            return Err(DevelopmentError::new("RECOVERY_RUN_NOT_AVAILABLE"));
        }
        let run_deadline = Instant::now() + project_budget;
        let installed = provider::discover_models(&AtomicBool::new(false))
            .map_err(DevelopmentError::new)?
            .into_iter()
            .map(|item| item.name)
            .collect::<std::collections::BTreeSet<_>>();
        let policy = autonomous::ModelPolicy::new(
            &request.model,
            request.fallback_models.clone(),
            request.allow_model_escalation,
            1,
            2,
        )
        .map_err(DevelopmentError::new)?;
        let recovery_id = request.recovery_run_id.clone().or_else(|| {
            self.state
                .lock()
                .ok()
                .and_then(|state| state.view.run_id.clone())
        });
        if recovery_id.as_deref().is_some_and(|id|
            Uuid::parse_str(id).ok().map(|value| value.to_string()).as_deref() != Some(id)
        ) {
            return Err(DevelopmentError::new("RECOVERY_RUN_NOT_AVAILABLE"));
        }
        let history = recovery_id
            .as_deref()
            .and_then(|id| {
                autonomous::DurableStore::open(&self.base_dir.join(id).join("project-state"))
                    .ok()?
                    .load()
                    .ok()
                    .map(|project| project.inference)
            })
            .unwrap_or_default();
        let mut restored_router =
            autonomous::ModelRouter::new(policy, &installed).map_err(DevelopmentError::new)?;
        restored_router
            .restore_from_history(&history)
            .map_err(DevelopmentError::new)?;
        let router = Arc::new(Mutex::new(restored_router));
        self.launch(
            request,
            true,
            project_budget,
            Arc::new(move |kind, prompt, cancel, failed| {
                routed_generate(
                    &router,
                    &budget,
                    kind,
                    prompt,
                    cancel,
                    run_deadline,
                    Some(failed),
                )
            }),
            production_verifier(),
        )
    }
    #[cfg(test)]
    fn start_with(
        &self,
        request: StartRequest,
        provider: TestProviderFn,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.launch(
            request,
            false,
            WORKFLOW_TIMEOUT,
            Arc::new(move |kind, prompt, cancel, _| {
                provider(kind, prompt, cancel).map(provider::Generation::synthetic)
            }),
            test_verifier(),
        )
    }
    #[cfg(test)]
    fn recover_with(
        &self,
        request: StartRequest,
        provider: TestProviderFn,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.launch(
            request,
            true,
            WORKFLOW_TIMEOUT,
            Arc::new(move |kind, prompt, cancel, _| {
                provider(kind, prompt, cancel).map(provider::Generation::synthetic)
            }),
            test_verifier(),
        )
    }
    #[cfg(test)]
    fn start_with_verifier(
        &self,
        request: StartRequest,
        provider: TestProviderFn,
        verifier: VerifierFn,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.launch(
            request,
            false,
            WORKFLOW_TIMEOUT,
            Arc::new(move |kind, prompt, cancel, _| {
                provider(kind, prompt, cancel).map(provider::Generation::synthetic)
            }),
            verifier,
        )
    }
    #[cfg(test)]
    fn recover_with_verifier(
        &self,
        request: StartRequest,
        provider: TestProviderFn,
        verifier: VerifierFn,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.launch(
            request,
            true,
            WORKFLOW_TIMEOUT,
            Arc::new(move |kind, prompt, cancel, _| {
                provider(kind, prompt, cancel).map(provider::Generation::synthetic)
            }),
            verifier,
        )
    }
    #[cfg(test)]
    fn start_routed_with(
        &self,
        request: StartRequest,
        installed: std::collections::BTreeSet<String>,
        provider: TestRoutedProviderFn,
    ) -> Result<DevelopmentView, DevelopmentError> {
        let policy = autonomous::ModelPolicy::new(
            &request.model,
            request.fallback_models.clone(),
            request.allow_model_escalation,
            1,
            2,
        )
        .map_err(DevelopmentError::new)?;
        let router = Arc::new(Mutex::new(
            autonomous::ModelRouter::new(policy, &installed).map_err(DevelopmentError::new)?,
        ));
        let deadline = Instant::now() + WORKFLOW_TIMEOUT;
        self.launch(
            request,
            false,
            WORKFLOW_TIMEOUT,
            Arc::new(move |kind, prompt, cancel, failed| {
                routed_generate_with(
                    &router,
                    None,
                    kind,
                    prompt,
                    cancel,
                    deadline,
                    Some(failed),
                    |model, attempt_prompt, _| provider(model, kind, attempt_prompt, cancel),
                )
            }),
            test_verifier(),
        )
    }
    pub(crate) fn cancel(&self) -> DevelopmentView {
        let mut state = match self.state.lock() {
            Ok(v) => v,
            Err(_) => {
                return DevelopmentView {
                    status: "FAILED".into(),
                    error: Some("DEVELOPMENT_STATE_UNAVAILABLE".into()),
                    ..DevelopmentView::default()
                }
            }
        };
        state.authorization = None;
        state.pending_preparation = None;
        if let Some(cancel) = &state.active_cancel {
            cancel.store(true, Ordering::Release);
            if let Some(pause) = &state.active_pause {
                pause.store(false, Ordering::Release)
            }
            state.view.status = "CANCELLING".into();
            state.view.phase = "Cancellation requested".into();
            state
                .view
                .logs
                .push("Cancellation requested by owner.".into());
        }
        state.view.clone()
    }
    pub(crate) fn pause(&self) -> Result<DevelopmentView, DevelopmentError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        let pause = state
            .active_pause
            .clone()
            .ok_or_else(|| DevelopmentError::new("PAUSE_NOT_AVAILABLE"))?;
        if state
            .active_cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Acquire))
        {
            return Err(DevelopmentError::new("PAUSE_NOT_AVAILABLE"));
        }
        pause.store(true, Ordering::Release);
        state.view.status = "PAUSING".into();
        state.view.phase = "Pause requested; finishing the current bounded operation".into();
        state.view.logs.push(
            "Pause requested; acknowledgement waits for a verified orchestration boundary.".into(),
        );
        Ok(state.view.clone())
    }
    pub(crate) fn resume(&self) -> Result<DevelopmentView, DevelopmentError> {
        self.check_stop()?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state
            .active_cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Acquire))
        {
            return Err(DevelopmentError::new("RESUME_CANCELLED"));
        }
        let acknowledged = state
            .active_paused
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire));
        let pause = state
            .active_pause
            .clone()
            .filter(|flag| {
                flag.load(Ordering::Acquire) && acknowledged && state.view.status == "PAUSED"
            })
            .ok_or_else(|| DevelopmentError::new("RESUME_NOT_AVAILABLE"))?;
        pause.store(false, Ordering::Release);
        state.view.phase = "Resume requested; workspace evidence is being revalidated".into();
        state.view.logs.push(
            "Resume requested; cancellation still has priority until revalidation completes."
                .into(),
        );
        Ok(state.view.clone())
    }
    pub(crate) fn create_demo(&self) -> Result<String, DevelopmentError> {
        self.check_stop()?;
        let parent = self
            .base_dir
            .parent()
            .filter(|_| !self.base_dir.as_os_str().is_empty())
            .ok_or_else(|| DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))?;
        fs::create_dir_all(parent)
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))?;
        let root = parent.join(format!("development-demo-{}", Uuid::new_v4()));
        fs::create_dir(&root).map_err(|_| DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        fs::write(
            root.join("package.json"),
            b"{\"type\":\"module\",\"scripts\":{\"test\":\"node --test\"}}\n",
        )
        .map_err(|_| DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        fs::write(
            root.join("calculator.js"),
            b"export function answer(){return 41}\n",
        )
        .map_err(|_| DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        fs::write(root.join("calculator.test.js"),b"import test from 'node:test';import assert from 'node:assert/strict';import {answer} from './calculator.js';test('answer is 42',()=>assert.equal(answer(),42));\n").map_err(|_|DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        Ok(root.to_string_lossy().into_owned())
    }
    pub(crate) fn rollback(&self, run_id: String) -> Result<DevelopmentView, DevelopmentError> {
        self.check_stop()?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some()
            || state.view.status != "COMPLETED"
            || state.view.run_id.as_deref() != Some(run_id.as_str())
            || !state.view.rollback_available
        {
            return Err(DevelopmentError::new("ROLLBACK_NOT_AVAILABLE"));
        }
        let baseline = state
            .view
            .baseline_checkpoint
            .clone()
            .ok_or_else(|| DevelopmentError::new("ROLLBACK_NOT_AVAILABLE"))?;
        let root = self.base_dir.join(&run_id);
        let work = root.join("workspace");
        let points = checkpoint::Checkpoints {
            store: root.join("checkpoint.git"),
            baseline,
        };
        self.check_stop()?;
        let _permit=self.gate.admit(&self.base_dir)?;
        points.rollback(&work).map_err(|e|self.gate.failure(e.code()))?;
        self.gate.report(&mut state.view);
        state.view.status = "ROLLED_BACK".into();
        state.view.phase = "Workspace restored to verified baseline".into();
        state.view.rollback_available = false;
        if let Some(evidence) = state.view.evidence.as_mut() {
            evidence.rollback_verified = true;
        }
        state.view.logs.push(
            "Rollback verified: workspace matches the baseline checkpoint with no untracked files."
                .into(),
        );
        Ok(state.view.clone())
    }
    pub(crate) fn approve(&self, run_id: &str) -> Result<DevelopmentView, DevelopmentError> {
        self.check_stop()?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some()
            || state.view.status != "COMPLETED"
            || state.view.run_id.as_deref() != Some(run_id)
        {
            return Err(DevelopmentError::new("APPROVAL_NOT_AVAILABLE"));
        }
        let evidence = state
            .view
            .evidence
            .as_ref()
            .ok_or_else(|| DevelopmentError::new("APPROVAL_EVIDENCE_REJECTED"))?;
        if !evidence.tests_immutable
            || !evidence.source_manifest_verified
            || !green_test_evidence(&evidence.candidate)
        {
            return Err(DevelopmentError::new("APPROVAL_EVIDENCE_REJECTED"));
        }
        let root = self.base_dir.join(run_id);
        let work = root.join("workspace");
        let points =
            checkpoint::Checkpoints::open(&work, &root).map_err(DevelopmentError::workspace)?;
        let candidate = points
            .evidence(&work, &evidence.candidate_checkpoint)
            .map_err(|_| DevelopmentError::new("APPROVAL_EVIDENCE_REJECTED"))?;
        let diff = state
            .view
            .diff
            .as_deref()
            .ok_or_else(|| DevelopmentError::new("APPROVAL_EVIDENCE_REJECTED"))?;
        use sha2::{Digest, Sha256};
        if candidate.diff != diff || candidate.diff_sha256 != evidence.diff_sha256 {
            return Err(DevelopmentError::new("APPROVAL_EVIDENCE_REJECTED"));
        }
        let value = serde_json::json!({"schema":1,"run_id":run_id,"candidate_checkpoint":evidence.candidate_checkpoint,"diff_sha256":evidence.diff_sha256,"decision":"APPROVED_FOR_EXPORT"});
        let bytes = serde_json::to_vec_pretty(&value)
            .map_err(|_| DevelopmentError::new("APPROVAL_WRITE_FAILED"))?;
        let approval_path = root.join("owner-approval.json");
        self.check_stop()?;
        let _permit=self.gate.admit(&self.base_dir)?;
        if approval_path.exists() {
            if fs::read(&approval_path).ok().as_deref() != Some(bytes.as_slice()) {
                return Err(DevelopmentError::new("APPROVAL_EVIDENCE_REJECTED"));
            }
        } else {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&approval_path)
                .and_then(|mut file| {
                    use std::io::Write;
                    file.write_all(&bytes)?;
                    file.sync_all()
                })
                .map_err(|_| self.gate.failure("APPROVAL_WRITE_FAILED"))?;
        }
        self.gate.report(&mut state.view);
        state.view.approved = true;
        state.view.approval_sha256 = Some(format!("{:x}", Sha256::digest(&bytes)));
        state.view.phase = "Verified changes explicitly approved for export".into();
        state.view.logs.push(
            "Owner approval persisted against the verified candidate checkpoint and diff digest."
                .into(),
        );
        Ok(state.view.clone())
    }
    pub(crate) fn export(
        &self,
        run_id: &str,
        destination: String,
    ) -> Result<DevelopmentView, DevelopmentError> {
        self.check_stop()?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some()
            || state.view.status != "COMPLETED"
            || state.view.run_id.as_deref() != Some(run_id)
        {
            return Err(DevelopmentError::new("EXPORT_NOT_AVAILABLE"));
        }
        if !state.view.approved || state.view.approval_sha256.is_none() {
            return Err(DevelopmentError::new("EXPORT_NOT_APPROVED"));
        }
        let evidence = state
            .view
            .evidence
            .clone()
            .ok_or_else(|| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        let expected_approval = state
            .view
            .approval_sha256
            .clone()
            .ok_or_else(|| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        let root = self.base_dir.join(run_id);
        let source = root.join("workspace");
        let points = checkpoint::Checkpoints::open(&source, &root)
            .map_err(|_| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        let candidate = points
            .evidence(&source, &evidence.candidate_checkpoint)
            .map_err(|_| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        if candidate.diff_sha256 != evidence.diff_sha256 {
            return Err(DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"));
        }
        let approval_path = root.join("owner-approval.json");
        let approval_meta = fs::symlink_metadata(&approval_path)
            .map_err(|_| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        if !approval_meta.is_file()
            || approval_meta.file_type().is_symlink()
            || approval_meta.len() > 16 * 1024
        {
            return Err(DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"));
        }
        let approval_bytes = fs::read(&approval_path)
            .map_err(|_| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        use sha2::{Digest, Sha256};
        if format!("{:x}", Sha256::digest(&approval_bytes)) != expected_approval {
            return Err(DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"));
        }
        let approval: serde_json::Value = serde_json::from_slice(&approval_bytes)
            .map_err(|_| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        if approval.get("schema").and_then(serde_json::Value::as_u64) != Some(1)
            || approval.get("run_id").and_then(serde_json::Value::as_str) != Some(run_id)
            || approval
                .get("candidate_checkpoint")
                .and_then(serde_json::Value::as_str)
                != Some(evidence.candidate_checkpoint.as_str())
            || approval
                .get("diff_sha256")
                .and_then(serde_json::Value::as_str)
                != Some(evidence.diff_sha256.as_str())
            || approval.get("decision").and_then(serde_json::Value::as_str)
                != Some("APPROVED_FOR_EXPORT")
        {
            return Err(DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"));
        }
        if destination.trim() != destination || destination.len() > 1024 {
            return Err(DevelopmentError::new("EXPORT_PATH_REJECTED"));
        }
        let target = PathBuf::from(&destination);
        if !target.is_absolute() {
            return Err(DevelopmentError::new("EXPORT_PATH_REJECTED"));
        }
        if target.exists() {
            return Err(DevelopmentError::new("EXPORT_DESTINATION_EXISTS"));
        }
        let parent = target
            .parent()
            .ok_or_else(|| DevelopmentError::new("EXPORT_PATH_REJECTED"))?;
        let canonical_parent = fs::canonicalize(parent)
            .map_err(|_| DevelopmentError::new("EXPORT_PARENT_UNAVAILABLE"))?;
        if let Some(project) = state
            .view
            .project_path
            .as_deref()
            .and_then(|path| fs::canonicalize(path).ok())
        {
            if canonical_parent.starts_with(project) {
                return Err(DevelopmentError::new("EXPORT_PATH_REJECTED"));
            }
        }
        let source_manifest = workspace::verification_manifest(&source)
            .map_err(|_| DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"))?;
        let staging = canonical_parent.join(format!(".dakzo-export-{}", Uuid::new_v4()));
        if let Err(error) = workspace::copy_project(&source, &staging) {
            let _ = fs::remove_dir_all(&staging);
            return Err(DevelopmentError::workspace(error));
        }
        if points
            .evidence(&source, &evidence.candidate_checkpoint)
            .is_err()
            || workspace::verification_manifest(&source).ok().as_deref()
                != Some(source_manifest.as_str())
            || workspace::verification_manifest(&staging).ok().as_deref()
                != Some(source_manifest.as_str())
        {
            let _ = fs::remove_dir_all(&staging);
            return Err(DevelopmentError::new("EXPORT_EVIDENCE_REJECTED"));
        }
        let _permit=self.check_stop().and_then(|_|self.gate.admit(&self.base_dir))
            .map_err(|e|{let _=fs::remove_dir_all(&staging);e})?;
        if target.exists() || fs::rename(&staging, &target).is_err() {
            let _ = fs::remove_dir_all(&staging);
            return Err(self.gate.failure("EXPORT_PUBLISH_FAILED"));
        }
        self.gate.report(&mut state.view);
        state.view.export_path = Some(target.to_string_lossy().into_owned());
        state.view.phase = "Approved project exported without overwriting existing files".into();
        state.view.logs.push(format!(
            "Approved project exported to {}.",
            target.to_string_lossy()
        ));
        Ok(state.view.clone())
    }
}

fn copy_retained_tree(source: &Path, destination: &Path) -> Result<(), &'static str> {
    let source_meta = fs::symlink_metadata(source).map_err(|_| "RECOVERY_STATE_REJECTED")?;
    if !source_meta.is_dir() || source_meta.file_type().is_symlink() || destination.exists() {
        return Err("RECOVERY_STATE_REJECTED");
    }
    fs::create_dir_all(destination).map_err(|_| "DEVELOPMENT_STORAGE_UNAVAILABLE")?;
    let mut pending = vec![(source.to_path_buf(), destination.to_path_buf())];
    let mut files = 0usize;
    let mut bytes = 0u64;
    while let Some((from, to)) = pending.pop() {
        for entry in fs::read_dir(&from).map_err(|_| "RECOVERY_STATE_REJECTED")? {
            let entry = entry.map_err(|_| "RECOVERY_STATE_REJECTED")?;
            let meta = fs::symlink_metadata(entry.path()).map_err(|_| "RECOVERY_STATE_REJECTED")?;
            if meta.file_type().is_symlink() {
                return Err("RECOVERY_STATE_REJECTED");
            }
            let target = to.join(entry.file_name());
            if meta.is_dir() {
                fs::create_dir(&target).map_err(|_| "DEVELOPMENT_STORAGE_UNAVAILABLE")?;
                pending.push((entry.path(), target));
            } else if meta.is_file() {
                files = files.saturating_add(1);
                bytes = bytes.saturating_add(meta.len());
                if files > 20_000 || bytes > 512 * 1024 * 1024 {
                    return Err("RECOVERY_STATE_REJECTED");
                }
                fs::copy(entry.path(), target).map_err(|_| "DEVELOPMENT_STORAGE_UNAVAILABLE")?;
            } else {
                return Err("RECOVERY_STATE_REJECTED");
            }
        }
    }
    Ok(())
}

fn recovery_error(code: &'static str) -> workspace::WorkspaceError {
    workspace::WorkspaceError::new(code)
}
fn last_durable_checkpoint(
    checkpoints: &checkpoint::Checkpoints,
    work: &Path,
    project: &autonomous::DurableProject,
) -> Result<String, workspace::WorkspaceError> {
    project
        .verify_checkpoint_identity(&checkpoints.baseline)
        .map_err(recovery_error)?;
    let mut commits = Vec::new();
    for task in &project.tasks {
        match (task.checkpoint.as_deref(), task.evidence.as_deref()) {
            (Some(commit), Some(evidence)) if !evidence.is_empty() => {
                commits.push(commit.to_owned())
            }
            (None, None) => {
                if matches!(
                    task.status,
                    autonomous::TaskStatus::Completed | autonomous::TaskStatus::Checkpointed
                ) {
                    return Err(recovery_error("DURABLE_CHECKPOINT_MISSING"));
                }
            }
            _ => return Err(recovery_error("DURABLE_CHECKPOINT_EVIDENCE_INVALID")),
        }
    }
    checkpoints.newest_verified(work, &commits)
}

fn seed_failed_continuation(
    base: &Path,
    previous_id: &str,
    new_id: &str,
    authorization: &Authorization,
    request: &StartRequest,
) -> Result<(), workspace::WorkspaceError> {
    if Uuid::parse_str(previous_id)
        .ok()
        .map(|value| value.to_string())
        != Some(previous_id.to_owned())
        || Uuid::parse_str(new_id).ok().map(|value| value.to_string()) != Some(new_id.to_owned())
    {
        return Err(recovery_error("RECOVERY_STATE_REJECTED"));
    }
    let previous_root = base.join(previous_id);
    let new_root = base.join(new_id);
    let terminal: serde_json::Value = serde_json::from_slice(
        &fs::read(previous_root.join("terminal-state.json"))
            .map_err(|_| recovery_error("RECOVERY_STATE_REJECTED"))?,
    )
    .map_err(|_| recovery_error("RECOVERY_STATE_REJECTED"))?;
    if terminal.get("run_id").and_then(serde_json::Value::as_str) != Some(previous_id)
        || terminal.get("status").and_then(serde_json::Value::as_str) != Some("FAILED")
        || previous_root.join("active-run.json").exists()
    {
        return Err(recovery_error("RECOVERY_STATE_REJECTED"));
    }
    let previous_store = autonomous::DurableStore::open(&previous_root.join("project-state"))
        .map_err(recovery_error)?;
    let mut project = previous_store.load().map_err(recovery_error)?;
    if project.id != previous_id
        || project.status != autonomous::ProjectStatus::Failed
        || project.objective != request.objective
        || project.source_path != authorization.canonical_path
        || project.source_manifest != authorization.source_manifest_sha256
        || project.test_manifest != autonomous::test_manifest_id(&authorization.test.files)
        || project.primary_model != request.model
        || project.fallback_models != request.fallback_models
        || project.escalation_authorized != request.allow_model_escalation
    {
        return Err(recovery_error("RECOVERY_IDENTITY_REJECTED"));
    }
    copy_retained_tree(
        &previous_root.join("workspace"),
        &new_root.join("workspace"),
    )
    .map_err(recovery_error)?;
    copy_retained_tree(
        &previous_root.join("checkpoint.git"),
        &new_root.join("checkpoint.git"),
    )
    .map_err(recovery_error)?;
    let work = new_root.join("workspace");
    let checkpoints = checkpoint::Checkpoints::open(&work, &new_root)?;
    let selected = last_durable_checkpoint(&checkpoints, &work, &project)?;
    checkpoints.restore(&work, &selected)?;
    if !workspace::verify_test_files(&work, &authorization.test.files)
        .map_err(|_| recovery_error("TEST_MANIFEST_CHANGED"))?
    {
        return Err(recovery_error("TEST_MANIFEST_CHANGED"));
    }
    let review_rejected = terminal.get("error").and_then(serde_json::Value::as_str)
        == Some("REVIEW_DEFECTS_IDENTIFIED");
    if review_rejected && project.reviews.is_empty() {
        let test_evidence = project
            .tasks
            .iter()
            .rev()
            .filter_map(|task| task.evidence.clone())
            .find(|value| value.contains("failed=0"))
            .unwrap_or_default();
        project.reviews.push(autonomous::ReviewRecord{summary:"The original reviewer rejected this candidate, but its response was not retained by the earlier engine.".into(),approved:false,defects:Vec::new(),candidate_checkpoint:selected.clone(),test_evidence,context_complete:false,resolution:"FINDINGS_NOT_RETAINED_IN_ORIGINAL_RUN".into()});
        project.blockers.push("Original reviewer findings were not retained; they remain unconfirmed and must be re-evaluated with complete context.".into());
    }
    project.id = new_id.into();
    project.sequence = 0;
    project.status = autonomous::ProjectStatus::Interrupted;
    project.active_task = None;
    project.final_evidence_valid = false;
    project.final_evidence_digest = None;
    project.blockers.push(format!(
        "Authorized continuation of failed run {previous_id}"
    ));
    for task in &mut project.tasks {
        if matches!(
            task.status,
            autonomous::TaskStatus::Failed
                | autonomous::TaskStatus::Blocked
                | autonomous::TaskStatus::Cancelled
                | autonomous::TaskStatus::Interrupted
                | autonomous::TaskStatus::Implementing
                | autonomous::TaskStatus::Testing
                | autonomous::TaskStatus::Repairing
                | autonomous::TaskStatus::Reviewing
        ) {
            task.status = autonomous::TaskStatus::Interrupted;
            task.max_attempts = task.attempts.saturating_add(2);
            task.failures.push(autonomous::FailureRecord{attempt:task.attempts,code:"AUTHORIZED_CHECKPOINT_CONTINUATION".into(),evidence:format!("Seeded from last durably verified checkpoint {selected}; original terminal history retained; two bounded task-specific attempts authorized")});
        }
    }
    let completed_batches = (1..=project
        .tasks
        .iter()
        .filter_map(|task| task.batch)
        .max()
        .unwrap_or(0))
        .take_while(|batch| {
            project
                .tasks
                .iter()
                .filter(|task| task.batch == Some(*batch))
                .all(|task| {
                    matches!(
                        task.status,
                        autonomous::TaskStatus::Completed | autonomous::TaskStatus::Checkpointed
                    )
                })
        })
        .count();
    project.completed_batches = completed_batches.min(u16::MAX as usize) as u16;
    autonomous::DurableStore::create(&new_root.join("project-state"), project)
        .map_err(recovery_error)?;
    Ok(())
}

fn selected_recovery_view(base: &Path, id: &str) -> Option<DevelopmentView> {
    if Uuid::parse_str(id).ok().map(|value| value.to_string()) != Some(id.to_owned()) {
        return None;
    }
    let root = base.join(id);
    if root.join("active-run.json").exists() {
        return None;
    }
    let terminal: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("terminal-state.json")).ok()?).ok()?;
    if terminal.get("run_id")?.as_str() != Some(id)
        || terminal.get("status")?.as_str() != Some("FAILED")
    {
        return None;
    }
    let project = autonomous::DurableStore::open(&root.join("project-state"))
        .ok()?
        .load()
        .ok()?;
    if project.id != id || project.status != autonomous::ProjectStatus::Failed {
        return None;
    }
    Some(terminal_project_view(&root, project))
}

fn reconcile_persisted(base: &Path) -> Option<DevelopmentView> {
    let entries = fs::read_dir(base).ok()?;
    let mut found: Vec<(SystemTime, DevelopmentView)> = Vec::new();
    for entry in entries.flatten() {
        let meta = fs::symlink_metadata(entry.path()).ok()?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            continue;
        }
        let marker = entry.path().join("active-run.json");
        let marker_meta = match fs::symlink_metadata(&marker) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !marker_meta.is_file()
            || marker_meta.file_type().is_symlink()
            || marker_meta.len() > 16 * 1024
        {
            continue;
        }
        let record: ActiveRun = match fs::read(&marker)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        {
            Some(v) => v,
            None => continue,
        };
        if record.schema != 1
            || Uuid::parse_str(&record.run_id).ok().map(|v| v.to_string())
                != Some(record.run_id.clone())
            || entry.file_name() != record.run_id.as_str()
        {
            continue;
        }
        let expected = entry
            .path()
            .join("workspace")
            .to_string_lossy()
            .into_owned();
        if record.workspace_path != expected {
            continue;
        }
        let durable = autonomous::DurableStore::open(&entry.path().join("project-state"))
            .and_then(|store| store.load())
            .ok();
        found.push((marker_meta.modified().unwrap_or(UNIX_EPOCH),DevelopmentView{status:"INTERRUPTED".into(),phase:"Interrupted run recovered; uncertain effects will not be replayed".into(),progress:durable_progress(durable.as_ref()),project_path:Some(record.project_path),run_id:Some(record.run_id),
            recovery_of:record.recovery_of,workspace_path:Some(record.workspace_path),objective:Some(record.objective),model:Some(record.model),logs:vec!["A durable active-run marker was found at startup. Job handles were closed by process exit; completion is not assumed. Prepare the project again to authorize a fresh recovery run.".into()],
            error:Some("INTERRUPTED_RUN_RECOVERED".into()),current_role:durable.as_ref().and_then(|project|project.current_role),task_total:durable.as_ref().map(|project|project.tasks.len()).unwrap_or(0),task_queue:durable.as_ref().map(|project|project.tasks.clone()).unwrap_or_default(),batch_index:durable.as_ref().map(|project|project.completed_batches as usize).unwrap_or(0),batch_total:durable.as_ref().map(durable_batch_total).unwrap_or(0),inference:durable.as_ref().map(|project|project.inference.clone()).unwrap_or_default(),blockers:durable.map(|project|project.blockers).unwrap_or_default(),..DevelopmentView::default()}));
    }
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.flatten() {
            let path = entry.path();
            let meta = match fs::symlink_metadata(&path) {
                Ok(value) if value.is_dir() && !value.file_type().is_symlink() => value,
                _ => continue,
            };
            if path.join("active-run.json").exists() {
                continue;
            }
            let store = match autonomous::DurableStore::open(&path.join("project-state")) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let project = match store.load() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if !matches!(
                project.status,
                autonomous::ProjectStatus::Completed
                    | autonomous::ProjectStatus::Failed
                    | autonomous::ProjectStatus::Cancelled
            ) {
                continue;
            }
            let modified = latest_transition_modified(&path.join("project-state"))
                .unwrap_or_else(|| meta.modified().unwrap_or(UNIX_EPOCH));
            found.push((modified, terminal_project_view(&path, project)));
        }
    }
    found
        .into_iter()
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, view)| view)
}

fn durable_batch_total(project: &autonomous::DurableProject) -> usize {
    project
        .tasks
        .iter()
        .filter_map(|task| task.batch)
        .max()
        .unwrap_or(0) as usize
}
fn restored_execution_tasks(
    project: &autonomous::DurableProject,
) -> Vec<sequential::ExecutionTask> {
    let target_by_id = project
        .tasks
        .iter()
        .map(|task| (task.id.clone(), task.target.clone()))
        .collect::<std::collections::HashMap<_, _>>();
    project
        .tasks
        .iter()
        .map(|task| {
            let prerequisites = task
                .dependencies
                .iter()
                .filter_map(|dependency| target_by_id.get(dependency).cloned())
                .collect::<Vec<_>>();
            let dependencies = if task.references.is_empty() {
                prerequisites.clone()
            } else {
                task.references.clone()
            };
            sequential::ExecutionTask {
                id: task.id.clone(),
                title: task.title.clone(),
                target: task.target.clone(),
                dependencies,
                prerequisites,
            }
        })
        .collect()
}
fn durable_progress(project: Option<&autonomous::DurableProject>) -> u8 {
    project
        .map(|value| {
            if value.tasks.is_empty() {
                0
            } else {
                ((value
                    .tasks
                    .iter()
                    .filter(|task| task.status == autonomous::TaskStatus::Completed)
                    .count()
                    * 100)
                    / value.tasks.len()) as u8
            }
        })
        .unwrap_or(0)
}
fn latest_transition_modified(root: &Path) -> Option<SystemTime> {
    fs::read_dir(root.join("transitions"))
        .ok()?
        .flatten()
        .filter_map(|entry| entry.metadata().ok()?.modified().ok())
        .max()
}

fn persist_terminal_project_state(run_root: &Path, view: &DevelopmentView) -> Result<(),()> {
    let desired = match view.status.as_str() {
        "FAILED" => Some(autonomous::ProjectStatus::Failed),
        "CANCELLED" => Some(autonomous::ProjectStatus::Cancelled),
        "INTERRUPTED" => Some(autonomous::ProjectStatus::Interrupted),
        _ => None,
    };
    let Some(desired) = desired else { return Ok(()) };
    if !run_root.join("project-state").try_exists().map_err(|_|())? {return Ok(())}
    let Ok(store) = autonomous::DurableStore::open(&run_root.join("project-state")) else {
        return Err(());
    };
    let Ok(project) = store.load() else { return Err(()) };
    if matches!(
        project.status,
        autonomous::ProjectStatus::Failed | autonomous::ProjectStatus::Cancelled
    ) || (project.status == autonomous::ProjectStatus::Completed
        && desired != autonomous::ProjectStatus::Cancelled)
    {
        return Ok(());
    }
    let error = view.error.clone();
    let inference = view.inference.clone();
    store.transition(project.sequence,|state|{state.status=desired;state.active_task=None;state.inference=inference;if desired==autonomous::ProjectStatus::Cancelled{state.final_evidence_valid=false;state.final_evidence_digest=None;state.blockers.push("Owner cancellation won the terminal-state decision; any earlier completion artifact is retained only as invalid historical evidence.".into());}if let Some(error)=error{state.blockers.push(error);}for task in &mut state.tasks{if matches!(task.status,autonomous::TaskStatus::Implementing|autonomous::TaskStatus::Testing|autonomous::TaskStatus::Reviewing|autonomous::TaskStatus::Repairing){task.status=if desired==autonomous::ProjectStatus::Cancelled{autonomous::TaskStatus::Cancelled}else if desired==autonomous::ProjectStatus::Interrupted{autonomous::TaskStatus::Interrupted}else{autonomous::TaskStatus::Failed};}}}).map(|_|()).map_err(|_|())
}

fn terminal_project_view(run_root: &Path, project: autonomous::DurableProject) -> DevelopmentView {
    let workspace = run_root.join("workspace");
    let progress = durable_progress(Some(&project));
    let batch_total = durable_batch_total(&project);
    let mut status = match project.status {
        autonomous::ProjectStatus::Completed => "COMPLETED",
        autonomous::ProjectStatus::Cancelled => "CANCELLED",
        _ => "FAILED",
    }
    .to_owned();
    if status=="COMPLETED" {
        let path=run_root.join("terminal-state.json");
        match fs::read(path) {
            Ok(bytes)=>match serde_json::from_slice::<serde_json::Value>(&bytes).ok().and_then(|v|v["status"].as_str().map(str::to_owned)).as_deref(){
                Some("CANCELLED")=>status="CANCELLED".into(),
                Some("COMPLETED")=>{},
                _=>status="FAILED".into(),
            },
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
            Err(_)=>status="FAILED".into(),
        }
    }
    let mut phase = match status.as_str() {
        "COMPLETED" => "Verified project restored from durable state",
        "CANCELLED" => "Cancelled project restored from durable state",
        _ => "Failed project restored from durable state",
    }
    .to_owned();
    let mut error = None;
    let mut report = None;
    let mut changed_files = Vec::new();
    let mut baseline_checkpoint = None;
    let mut candidate_checkpoint = None;
    let mut rollback_available = false;
    let mut evidence = None;
    let mut diff = None;
    let mut approved = false;
    let mut approval_sha256 = None;
    if status == "COMPLETED" {
        let report_path = run_root.join("completion-report.json");
        let valid = fs::symlink_metadata(&report_path)
            .ok()
            .filter(|meta| {
                meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= 2 * 1024 * 1024
            })
            .and_then(|_| fs::read(&report_path).ok())
            .and_then(|bytes| {
                use sha2::{Digest, Sha256};
                let digest = format!("{:x}", Sha256::digest(&bytes));
                if !project.final_evidence_valid
                    || project.final_evidence_digest.as_deref() != Some(digest.as_str())
                {
                    return None;
                }
                let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                if value.get("status")?.as_str() != Some("COMPLETED")
                    || value.get("run_id")?.as_str() != Some(project.id.as_str())
                    || value.get("source_project")?.as_str() != Some(project.source_path.as_str())
                {
                    return None;
                }
                Some(value)
            });
        if let Some(value) = valid {
            let restored = value
                .get("verification")
                .cloned()
                .and_then(|item| serde_json::from_value::<CompletionEvidence>(item).ok())
                .and_then(|item| {
                    if value
                        .get("baseline_checkpoint")
                        .and_then(serde_json::Value::as_str)
                        != Some(item.baseline_checkpoint.as_str())
                        || value
                            .get("candidate_checkpoint")
                            .and_then(serde_json::Value::as_str)
                            != Some(item.candidate_checkpoint.as_str())
                        || value.get("diff_sha256").and_then(serde_json::Value::as_str)
                            != Some(item.diff_sha256.as_str())
                        || !item.tests_immutable
                        || !item.source_manifest_verified
                        || !green_test_evidence(&item.candidate)
                    {
                        return None;
                    }
                    let points = checkpoint::Checkpoints::open(&workspace, run_root).ok()?;
                    if points.baseline != item.baseline_checkpoint {
                        return None;
                    }
                    let candidate = points
                        .evidence(&workspace, &item.candidate_checkpoint)
                        .ok()?;
                    if candidate.diff_sha256 != item.diff_sha256 {
                        return None;
                    }
                    Some((item, candidate))
                });
            if let Some((restored_evidence, candidate)) = restored {
                report = value
                    .get("summary")
                    .and_then(|item| item.as_str())
                    .map(str::to_owned);
                changed_files = value
                    .get("changed_files")
                    .and_then(|item| item.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                baseline_checkpoint = Some(restored_evidence.baseline_checkpoint.clone());
                candidate_checkpoint = Some(restored_evidence.candidate_checkpoint.clone());
                rollback_available = true;
                diff = Some(candidate.diff);
                evidence = Some(restored_evidence.clone());
                let approval_path = run_root.join("owner-approval.json");
                if let Ok(meta) = fs::symlink_metadata(&approval_path) {
                    if meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= 16 * 1024 {
                        if let Ok(bytes) = fs::read(&approval_path) {
                            use sha2::{Digest, Sha256};
                            let record: Option<serde_json::Value> =
                                serde_json::from_slice(&bytes).ok();
                            approved = record.as_ref().is_some_and(|record| {
                                record.get("schema").and_then(serde_json::Value::as_u64) == Some(1)
                                    && record.get("run_id").and_then(serde_json::Value::as_str)
                                        == Some(project.id.as_str())
                                    && record
                                        .get("candidate_checkpoint")
                                        .and_then(serde_json::Value::as_str)
                                        == Some(restored_evidence.candidate_checkpoint.as_str())
                                    && record
                                        .get("diff_sha256")
                                        .and_then(serde_json::Value::as_str)
                                        == Some(restored_evidence.diff_sha256.as_str())
                                    && record.get("decision").and_then(serde_json::Value::as_str)
                                        == Some("APPROVED_FOR_EXPORT")
                            });
                            if approved {
                                approval_sha256 = Some(format!("{:x}", Sha256::digest(&bytes)));
                            }
                        }
                    }
                }
            } else {
                status = "FAILED".into();
                phase = "Stored completion evidence was rejected".into();
                error = Some("FINAL_EVIDENCE_REJECTED".into());
                report = None;
            }
        } else {
            status = "FAILED".into();
            phase = "Stored completion evidence was rejected".into();
            error = Some("FINAL_EVIDENCE_REJECTED".into());
            report = None;
        }
    }
    DevelopmentView {
        status,
        phase,
        progress: if error.is_none() && project.status == autonomous::ProjectStatus::Completed {
            100
        } else {
            progress
        },
        project_path: Some(project.source_path.clone()),
        run_id: Some(project.id.clone()),
        workspace_path: Some(workspace.to_string_lossy().into_owned()),
        objective: Some(project.objective.clone()),
        model: Some(project.primary_model.clone()),
        changed_files,
        report,
        error,
        baseline_checkpoint,
        candidate_checkpoint,
        rollback_available,
        diff,
        evidence,
        approved,
        approval_sha256,
        current_role: project.current_role,
        task_queue: project.tasks.clone(),
        batch_total,
        blockers: project.blockers.clone(),
        logs: vec![
            "Project queue and terminal evidence were restored from the append-only journal."
                .into(),
        ],
        ..DevelopmentView::default()
    }
}

fn production_verifier_with(
    runner: IsolationRunnerFn,
    stage_backend: IsolationStageFn,
) -> VerifierFn {
    let staged = Mutex::new(None::<(PathBuf, isolation::Staged)>);
    Arc::new(
        move |run_root, work, test, probe, cancel, timeout, sequence| {
            let mut guard = staged
                .lock()
                .map_err(|_| workspace::WorkspaceError::new("ISOLATION_SETUP_FAILED"))?;
            if guard.is_none() {
                *guard = Some((
                    run_root.to_path_buf(),
                    stage_backend(run_root, test, cancel)?,
                ));
            }
            let (staged_root, staged) = guard
                .as_ref()
                .ok_or_else(|| workspace::WorkspaceError::new("ISOLATION_SETUP_FAILED"))?;
            if staged_root != run_root {
                return Err(workspace::WorkspaceError::new("ISOLATION_RUN_MISMATCH"));
            }
            runner(
                run_root, work, staged, test, probe, cancel, timeout, sequence,
            )
        },
    )
}
fn production_verifier_with_runner(runner: IsolationRunnerFn) -> VerifierFn {
    production_verifier_with(runner, Arc::new(isolation::stage_for_spec))
}
fn production_verifier() -> VerifierFn {
    production_verifier_with_runner(Arc::new(
        |run_root, work, staged, test, probe, cancel, timeout, sequence| {
            isolation::run_profile_test(
                run_root, work, staged, test, probe, cancel, timeout, sequence,
            )
        },
    ))
}
#[cfg(test)]
fn test_verifier() -> VerifierFn {
    Arc::new(|_, work, test, _, cancel, timeout, _| {
        workspace::run_test(work, test, cancel, Instant::now() + timeout)
    })
}

fn verify_unchanged<V>(
    verify: &mut V,
    run_root: &Path,
    work: &Path,
    test: &workspace::TestSpec,
    probe: &Path,
    cancel: &Arc<AtomicBool>,
    timeout: Duration,
    sequence: u8,
) -> Result<workspace::TestResult, workspace::WorkspaceError>
where
    V: FnMut(
        &Path,
        &Path,
        &workspace::TestSpec,
        &Path,
        &Arc<AtomicBool>,
        Duration,
        u8,
    ) -> Result<workspace::TestResult, workspace::WorkspaceError>,
{
    let before = workspace::verification_manifest(work)?;
    let result = verify(run_root, work, test, probe, cancel, timeout, sequence)?;
    if !workspace::verify_test_files(work, &test.files)? {
        return Err(workspace::WorkspaceError::new("TEST_MANIFEST_CHANGED"));
    }
    if workspace::verification_manifest(work)? != before {
        return Err(workspace::WorkspaceError::new(
            "WORKSPACE_CHANGED_DURING_VERIFICATION",
        ));
    }
    Ok(result)
}

fn publish<F: FnMut(&DevelopmentView)>(
    view: &mut DevelopmentView,
    status: &str,
    phase: &str,
    progress: u8,
    on_update: &mut F,
) {
    view.status = status.into();
    view.phase = phase.into();
    view.progress = progress;
    on_update(view)
}
fn log<F: FnMut(&DevelopmentView)>(
    view: &mut DevelopmentView,
    message: impl Into<String>,
    on_update: &mut F,
) {
    let mut line = message.into().replace('\0', "");
    if line.len() > 4_000 {
        line.truncate(4_000)
    }
    view.completed_task_count = view
        .task_queue
        .iter()
        .filter(|task| task.status == autonomous::TaskStatus::Completed)
        .count();
    view.logs.push(line);
    if view.logs.len() > 200 {
        view.logs.drain(..view.logs.len() - 200);
    }
    on_update(view)
}
fn cancelled<F: FnMut(&DevelopmentView)>(
    view: &mut DevelopmentView,
    cancel: &AtomicBool,
    on_update: &mut F,
) -> bool {
    if !cancel.load(Ordering::Acquire) {
        return false;
    }
    publish(
        view,
        "CANCELLED",
        "Cancelled; no success report published",
        view.progress,
        on_update,
    );
    log(
        view,
        "Cancellation observed. The disposable workspace is retained for inspection.",
        on_update,
    );
    true
}
fn safe_pause_boundary<F: FnMut(&DevelopmentView)>(
    view: &mut DevelopmentView,
    source: &Path,
    source_manifest: &str,
    work: &Path,
    test: &workspace::TestSpec,
    pause: &AtomicBool,
    paused: &AtomicBool,
    cancel: &AtomicBool,
    on_update: &mut F,
) -> Result<(), &'static str> {
    if !pause.load(Ordering::Acquire) {
        return Ok(());
    }
    let workspace_manifest =
        workspace::verification_manifest(work).map_err(|error| error.code())?;
    if !workspace::verify_test_files(work, &test.files).map_err(|error| error.code())? {
        return Err("TEST_MANIFEST_CHANGED");
    }
    if !workspace::verify_source_manifest(source, source_manifest).map_err(|error| error.code())? {
        return Err("ORIGINAL_PROJECT_CHANGED");
    }
    paused.store(true, Ordering::Release);
    publish(
        view,
        "PAUSED",
        "Paused at a verified orchestration boundary",
        view.progress,
        on_update,
    );
    while pause.load(Ordering::Acquire) && !cancel.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(25));
    }
    paused.store(false, Ordering::Release);
    if cancel.load(Ordering::Acquire) {
        return Err("CANCELLED");
    }
    if workspace::verification_manifest(work).map_err(|error| error.code())? != workspace_manifest {
        return Err("PAUSED_WORKSPACE_CHANGED");
    }
    if !workspace::verify_test_files(work, &test.files).map_err(|error| error.code())? {
        return Err("TEST_MANIFEST_CHANGED");
    }
    if !workspace::verify_source_manifest(source, source_manifest).map_err(|error| error.code())? {
        return Err("ORIGINAL_PROJECT_CHANGED");
    }
    log(view,"Resume evidence revalidated: source identity, immutable tests, and workspace contents are unchanged.",on_update);
    Ok(())
}
fn failed<F: FnMut(&DevelopmentView)>(
    view: &mut DevelopmentView,
    code: &str,
    on_update: &mut F,
) -> DevelopmentView {
    view.error = Some(code.into());
    if code.ends_with("BUDGET_EXHAUSTED") || code == "PROJECT_BUDGET_EXHAUSTED" {
        publish(
            view,
            "INTERRUPTED",
            "Authorized execution budget exhausted; last verified checkpoint retained",
            view.progress,
            on_update,
        );
        log(view,format!("Execution budget stopped safely: {code}. Renew authorization to continue without replaying completed tasks."),on_update)
    } else {
        publish(
            view,
            "FAILED",
            "Workflow stopped safely",
            view.progress,
            on_update,
        );
        log(view, format!("Workflow failed closed: {code}"), on_update)
    }
    view.clone()
}
fn failed_workspace<F: FnMut(&DevelopmentView)>(
    view: &mut DevelopmentView,
    error: &workspace::WorkspaceError,
    on_update: &mut F,
) -> DevelopmentView {
    if let Some(diagnostic) = error.diagnostic() {
        log(view, diagnostic, on_update)
    }
    failed(view, error.code(), on_update)
}
fn test_excerpt(output: &str) -> String {
    let chars: Vec<char> = output.chars().collect();
    chars[chars.len().saturating_sub(4_000)..].iter().collect()
}
#[cfg(test)]
fn compact(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}
#[cfg(test)]
fn prompt_excerpt(output: &str) -> String {
    let chars: Vec<char> = output.chars().collect();
    chars[chars.len().saturating_sub(800)..].iter().collect()
}
#[cfg(test)]
fn compact_plan(plan: &provider::PlanResponse) -> String {
    let mut value = compact(&plan.summary, 600);
    for task in &plan.tasks {
        let line = format!(
            "\n- {} [{}]",
            compact(&task.title, 80),
            task.files
                .iter()
                .chain(&task.create_files)
                .take(3)
                .map(|path| compact(path, 80))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if value.len() + line.len() > 1_200 {
            break;
        }
        value.push_str(&line)
    }
    value
}
fn prompt_context_budget(model: &str, fixed_bytes: usize) -> usize {
    intelligence::context_budget(model)
        .min((6 * 1024usize).saturating_sub(fixed_bytes.saturating_add(1_024)))
        .max(1)
}
fn bounded_paths(paths: &[String], max_items: usize, max_json_bytes: usize) -> Vec<String> {
    let mut selected = Vec::new();
    for path in paths.iter().take(max_items) {
        let mut candidate = selected.clone();
        candidate.push(path.clone());
        if serde_json::to_vec(&candidate)
            .map(|bytes| bytes.len() > max_json_bytes)
            .unwrap_or(true)
        {
            break;
        }
        selected = candidate;
    }
    selected
}
fn bounded_planning_targets(
    repository: &intelligence::RepositoryIndex,
    protected: &std::collections::HashSet<String>,
    preferred: &[String],
) -> Vec<String> {
    let eligible = sequential::eligible_source_paths(repository, protected);
    let eligible_keys = eligible
        .iter()
        .map(|path| path.to_ascii_lowercase())
        .collect::<std::collections::HashSet<_>>();
    let mut ordered = preferred
        .iter()
        .filter(|path| eligible_keys.contains(&path.to_ascii_lowercase()))
        .cloned()
        .collect::<Vec<_>>();
    if ordered.is_empty() {
        ordered.extend(eligible.into_iter().take(3));
    }
    let mut seen = std::collections::HashSet::new();
    ordered.retain(|path| seen.insert(path.to_ascii_lowercase()));
    bounded_paths(&ordered, 24, 1_024)
}
fn objective_explicit_existing_target(
    repository: &intelligence::RepositoryIndex,
    protected: &std::collections::HashSet<String>,
    objective: &str,
) -> Option<String> {
    fn is_path_byte(byte: u8) -> bool {
        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'/' | b'\\')
    }
    let objective = objective.to_ascii_lowercase();
    let objective_bytes = objective.as_bytes();
    let mut matches = sequential::eligible_source_paths(repository, protected)
        .into_iter()
        .filter(|path| {
            let needle = path.to_ascii_lowercase();
            objective.match_indices(&needle).any(|(start, _)| {
                let end = start + needle.len();
                (start == 0 || !is_path_byte(objective_bytes[start - 1]))
                    && (end == objective_bytes.len() || !is_path_byte(objective_bytes[end]))
            })
        })
        .collect::<Vec<_>>();
    matches.sort();
    matches.dedup();
    (matches.len() == 1).then(|| matches.remove(0))
}
fn bounded_provider_deadline(now: Instant, run_deadline: Instant) -> Instant {
    (now + PROVIDER_REQUEST_TIMEOUT).min(run_deadline)
}
fn response_feedback(
    kind: &str,
    prompt: &str,
    generation: &provider::Generation,
) -> Option<String> {
    if kind == "plan" {
        return provider::parse_plan(&generation.response)
            .err()
            .map(|error| format!("invalid:{}",error.code()));
    }
    if kind == "review" {
        return provider::parse_review(&generation.response)
            .err()
            .map(|code| format!("invalid:{code}"));
    }
    if !matches!(kind, "implement" | "repair") {
        return None;
    }
    let edits = match provider::parse_edits(&generation.response) {
        Ok(value) => value,
        Err(error) => return Some(format!("invalid:{}",error.code())),
    };
    let start_marker = "COMPLETE CURRENT UTF-8 CONTENT OF AUTHORIZED TARGET\n--- BEGIN ";
    let end_marker = "\n--- END ";
    let current = prompt
        .split_once(start_marker)
        .and_then(|(_, tail)| tail.split_once('\n'))
        .and_then(|(_, body)| body.split_once(end_marker))
        .map(|(body, _)| body);
    if edits.changes.len() == 1
        && current.is_some_and(|body| edits.changes[0].legacy_content() == Some(body))
    {
        Some("ineffective".into())
    } else {
        None
    }
}
fn failure_kind(outcome:&str)->&'static str{
    if outcome.starts_with("invalid:"){"invalid"}else if outcome=="ineffective"{"ineffective"}else{"invalid"}
}
fn correction_prompt(original:&str,kind:&str,outcome:&str)->String{
    let label=kind.to_ascii_uppercase();
    let instruction=format!("\n\n{label} CORRECTION REQUIRED\nValidation code: {}\nReturn a completely new response that satisfies the original JSON schema and constraints. Do not repeat or discuss the invalid response.",outcome.strip_prefix("invalid:").unwrap_or(outcome));
    let available=provider::MAX_PROMPT.saturating_sub(instruction.len());
    if original.len()<=available{return format!("{original}{instruction}")}
    const GAP:&str="\n...[bounded context elided for correction retry]...\n";
    let content_budget=available.saturating_sub(GAP.len());
    let prefix_budget=content_budget/2;
    let suffix_budget=content_budget-prefix_budget;
    let mut prefix_end=prefix_budget.min(original.len());
    while !original.is_char_boundary(prefix_end){prefix_end-=1}
    let mut suffix_start=original.len().saturating_sub(suffix_budget);
    while suffix_start<original.len()&&!original.is_char_boundary(suffix_start){suffix_start+=1}
    format!("{}{}{}{}",&original[..prefix_end],GAP,&original[suffix_start..],instruction)
}
fn inference_scope(kind: &str, prompt: &str) -> String {
    let target = prompt
        .split_once("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\n")
        .and_then(|(_, tail)| tail.lines().next())
        .unwrap_or(kind);
    format!("{kind}:{target}")
}
fn retain_failed_inference(
    sink: Option<&FailedInferenceSink>,
    kind: &str,
    attempts: &[provider::InferenceAttempt],
) {
    if let Some(sink) = sink {
        if let Ok(mut retained) = sink.lock() {
            retained.extend(attempts.iter().cloned().map(|attempt| FailedInference {
                kind: kind.into(),
                attempt,
            }));
        }
    }
}
fn routed_generate_with<G>(
    router: &Mutex<autonomous::ModelRouter>,
    execution_budget: Option<&Mutex<autonomous::ExecutionBudget>>,
    kind: &str,
    prompt: &str,
    cancel: &AtomicBool,
    run_deadline: Instant,
    failed_sink: Option<&FailedInferenceSink>,
    mut generate: G,
) -> Result<provider::Generation, &'static str>
where
    G: FnMut(&str, &str, Instant) -> Result<provider::Generation, &'static str>,
{
    if kind == "feedback-ineffective" {
        let mut route = router.lock().map_err(|_| "MODEL_ROUTER_UNAVAILABLE")?;
        route.record_scoped_failure(
            &format!("feedback:{prompt}"),
            prompt,
            0,
            0.0,
            "ineffective",
        )?;
        return Ok(provider::Generation {
            model: prompt.into(),
            response: "{}".into(),
            metrics: provider::InferenceMetrics {
                duration_ms: 0,
                token_count: 0,
                tokens_per_second: 0.0,
                termination_reason: "ineffective-test-feedback".into(),
            },
            truncated: false,
            prior: Vec::new(),
        });
    }
    if kind == "feedback-invalid" {
        let mut route = router.lock().map_err(|_| "MODEL_ROUTER_UNAVAILABLE")?;
        route.record_scoped_failure("planning-feedback", prompt, 0, 0.0, "invalid")?;
        let selected = route.current().to_owned();
        return Ok(provider::Generation {
            model: selected,
            response: "{}".into(),
            metrics: provider::InferenceMetrics {
                duration_ms: 0,
                token_count: 0,
                tokens_per_second: 0.0,
                termination_reason: "semantic-plan-feedback".into(),
            },
            truncated: false,
            prior: Vec::new(),
        });
    }
    let mut prior = Vec::new();
    let scope = inference_scope(kind, prompt);
    let mut attempt_prompt=prompt.to_owned();
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err("CANCELLED");
        }
        let (selected, mut budget) = {
            let route = router.lock().map_err(|_| "MODEL_ROUTER_UNAVAILABLE")?;
            (route.current().to_owned(), route.deadline(kind))
        };
        let phase = if matches!(kind, "plan") {
            autonomous::BudgetPhase::Planning
        } else if kind == "review" {
            autonomous::BudgetPhase::Verification
        } else {
            autonomous::BudgetPhase::Implementation
        };
        if let Some(execution) = execution_budget {
            budget = execution
                .lock()
                .map_err(|_| "BUDGET_STATE_UNAVAILABLE")?
                .request_allowance(phase, budget)?;
        }
        let now = Instant::now();
        if now >= run_deadline {
            return Err("PROJECT_BUDGET_EXHAUSTED");
        }
        let deadline = bounded_provider_deadline(now, run_deadline).min(now + budget);
        match generate(&selected, &attempt_prompt, deadline) {
            Ok(mut generation) => {
                if let Some(execution) = execution_budget {
                    let mut execution = execution.lock().map_err(|_| "BUDGET_STATE_UNAVAILABLE")?;
                    execution
                        .charge(phase, Duration::from_millis(generation.metrics.duration_ms))?;
                    execution.observe_inference(
                        phase,
                        generation.metrics.duration_ms,
                        generation.metrics.token_count,
                        generation.metrics.tokens_per_second,
                    );
                }
                if generation.model != selected {
                    return Err("MODEL_IDENTITY_REJECTED");
                }
                router
                    .lock()
                    .map_err(|_| "MODEL_ROUTER_UNAVAILABLE")?
                    .observe_success(
                        &selected,
                        generation.metrics.duration_ms,
                        generation.metrics.token_count,
                        generation.metrics.tokens_per_second,
                    )?;
                if let Some(feedback) = response_feedback(kind, &attempt_prompt, &generation) {
                    prior.push(provider::InferenceAttempt {
                        model: selected.clone(),
                        duration_ms: generation.metrics.duration_ms,
                        tokens: generation.metrics.token_count,
                        tokens_per_second: generation.metrics.tokens_per_second,
                        outcome: feedback.clone(),
                    });
                    let mut route = router.lock().map_err(|_| "MODEL_ROUTER_UNAVAILABLE")?;
                    let result = route.record_scoped_failure(
                        &scope,
                        &selected,
                        generation.metrics.duration_ms,
                        generation.metrics.tokens_per_second,
                        failure_kind(&feedback),
                    );
                    if let Err(code) = result {
                        retain_failed_inference(failed_sink, kind, &prior);
                        return Err(code);
                    }
                    if route.can_retry_scope(&scope) {
                        if feedback.starts_with("invalid:"){
                            attempt_prompt=correction_prompt(prompt,kind,&feedback);
                        }
                        continue;
                    }
                    retain_failed_inference(failed_sink, kind, &prior);
                    return Err("MODEL_RECOVERY_EXHAUSTED");
                }
                generation.prior = prior;
                return Ok(generation);
            }
            Err(error) if error == "TIMEOUT" => {
                let elapsed = Instant::now()
                    .saturating_duration_since(now)
                    .as_millis()
                    .min(u64::MAX as u128) as u64;
                if let Some(execution) = execution_budget {
                    execution
                        .lock()
                        .map_err(|_| "BUDGET_STATE_UNAVAILABLE")?
                        .charge(phase, Duration::from_millis(elapsed))?;
                }
                prior.push(provider::InferenceAttempt {
                    model: selected.clone(),
                    duration_ms: elapsed,
                    tokens: 0,
                    tokens_per_second: 0.0,
                    outcome: "timeout".into(),
                });
                let mut route = router.lock().map_err(|_| "MODEL_ROUTER_UNAVAILABLE")?;
                if let Err(code) =
                    route.record_scoped_failure(&scope, &selected, elapsed, 0.0, "timeout")
                {
                    retain_failed_inference(failed_sink, kind, &prior);
                    return Err(code);
                }
                if route.can_retry_scope(&scope) {
                    continue;
                }
                retain_failed_inference(failed_sink, kind, &prior);
                return Err("MODEL_RECOVERY_EXHAUSTED");
            }
            Err(error) => return Err(error),
        }
    }
}
fn routed_generate(
    router: &Mutex<autonomous::ModelRouter>,
    budget: &Mutex<autonomous::ExecutionBudget>,
    kind: &str,
    prompt: &str,
    cancel: &AtomicBool,
    run_deadline: Instant,
    failed_sink: Option<&FailedInferenceSink>,
) -> Result<provider::Generation, &'static str> {
    routed_generate_with(
        router,
        Some(budget),
        kind,
        prompt,
        cancel,
        run_deadline,
        failed_sink,
        |selected, attempt_prompt, deadline| provider::generate(selected, kind, attempt_prompt, cancel, deadline),
    )
}
fn provider_failure(kind: &str, error: &'static str) -> &'static str {
    match (kind, error) {
        ("plan", "TIMEOUT") => "PLANNING_TIMEOUT",
        ("implement", "TIMEOUT") => "IMPLEMENTATION_TIMEOUT",
        ("repair", "TIMEOUT") => "REPAIR_TIMEOUT",
        ("diagnose", "TIMEOUT") => "DIAGNOSIS_TIMEOUT",
        _ => error,
    }
}
fn log_inference<F: FnMut(&DevelopmentView)>(
    view: &mut DevelopmentView,
    kind: &str,
    generation: &provider::Generation,
    on_update: &mut F,
) {
    let role = if kind.starts_with("planning") {
        autonomous::AiRole::Architect
    } else if kind.starts_with("review") {
        autonomous::AiRole::Reviewer
    } else {
        autonomous::AiRole::Developer
    };
    for attempt in &generation.prior {
        view.inference.push(autonomous::InferenceRecord {
            role,
            model: attempt.model.clone(),
            duration_ms: attempt.duration_ms,
            tokens: attempt.tokens,
            tokens_per_second: attempt.tokens_per_second,
            outcome: attempt.outcome.clone(),
        });
    }
    view.current_role = Some(role);
    view.selected_model = Some(generation.model.clone());
    view.inference.push(autonomous::InferenceRecord {
        role,
        model: generation.model.clone(),
        duration_ms: generation.metrics.duration_ms,
        tokens: generation.metrics.token_count,
        tokens_per_second: generation.metrics.tokens_per_second,
        outcome: generation.metrics.termination_reason.clone(),
    });
    let charged = generation
        .prior
        .iter()
        .map(|attempt| attempt.duration_ms)
        .sum::<u64>()
        .saturating_add(generation.metrics.duration_ms);
    if let Some(budget) = view.budget.as_mut() {
        budget.elapsed_ms = budget
            .elapsed_ms
            .saturating_add(charged)
            .min(budget.authorized_ms);
        budget.remaining_ms = budget.authorized_ms.saturating_sub(budget.elapsed_ms);
        if role == autonomous::AiRole::Architect {
            budget.planning_used_ms = budget.planning_used_ms.saturating_add(charged);
            budget.planning_remaining_ms = budget.planning_remaining_ms.saturating_sub(charged)
        } else if role == autonomous::AiRole::Reviewer {
            budget.verification_used_ms = budget.verification_used_ms.saturating_add(charged);
            budget.verification_remaining_ms =
                budget.verification_remaining_ms.saturating_sub(charged)
        } else {
            budget.implementation_used_ms = budget.implementation_used_ms.saturating_add(charged);
            budget.implementation_remaining_ms =
                budget.implementation_remaining_ms.saturating_sub(charged)
        }
    }
    log(view,format!("Inference {kind}: model={}; duration={} ms; tokens={}; speed={:.2} tokens/sec; termination={}",generation.model,generation.metrics.duration_ms,generation.metrics.token_count,generation.metrics.tokens_per_second,generation.metrics.termination_reason),on_update)
}
fn parse_edits_with_correction<P, V, U>(
    kind: &str,
    prompt: &str,
    initial: &provider::Generation,
    view: &mut DevelopmentView,
    provider_call: &mut P,
    validate: &mut V,
    on_update: &mut U,
) -> Result<provider::EditResponse, &'static str>
where
    P: FnMut(&str, &str) -> Result<provider::Generation, &'static str>,
    V: FnMut(&provider::EditResponse) -> Result<(), workspace::WorkspaceError>,
    U: FnMut(&DevelopmentView),
{
    let (first_code, first_diagnostic) = match provider::parse_edits(&initial.response) {
        Ok(edits) => match validate(&edits) {
            Ok(()) => return Ok(edits),
            Err(error) => (error.code(), error.code().to_owned()),
        },
        Err(error) => (error.code(), error.diagnostic()),
    };
    log(view,format!("Edit response validation failed: {first_diagnostic}. Requesting one bounded automatic correction."),on_update);
    let correction_prompt=format!("{prompt}\n\nRESPONSE CORRECTION\nThe previous response failed validation: {first_code}. {} Generate the full response again. Follow the required JSON shape exactly; do not explain the correction and do not reproduce the invalid response.",provider::correction_instruction(first_code));
    let corrected =
        provider_call(kind, &correction_prompt).map_err(|error| provider_failure(kind, error))?;
    log_inference(view, &format!("{kind} correction"), &corrected, on_update);
    if corrected.truncated {
        return Err(match kind {
            "repair" => "REPAIR_CORRECTION_TRUNCATED",
            _ => "IMPLEMENTATION_CORRECTION_TRUNCATED",
        });
    }
    let edits = provider::parse_edits(&corrected.response).map_err(|error| {
        log(
            view,
            format!(
                "Corrected edit response validation failed: {}.",
                error.diagnostic()
            ),
            on_update,
        );
        error.failure_code(kind)
    })?;
    // It chose the line and gave it back as it was. That line is named, once.
    let unchanged = match (first_code, validate(&edits), edits.changes.first()) {
        ("REPLACEMENT_IS_A_FRAGMENT", Err(error), Some(provider::FileChange::Targeted(provider::TargetedChange::ReplaceExact { exact, .. })))
            if error.code() == "NO_OP_REPLACEMENT" =>
        {
            Some(exact.trim().to_owned())
        }
        _ => None,
    };
    let edits = match unchanged {
        None => edits,
        Some(line) => {
            log(view, "Corrected edit response changed nothing: NO_OP_REPLACEMENT. Requesting one last correction of the chosen line.", on_update);
            let last_prompt = format!("{correction_prompt}\n\nThe previous correction chose this line and gave it back unchanged: {line}\nThe tests above still fail because of the wrong value. In replacement write the line so that it gives the expected value; every parameter of the function has its purpose. Or choose the other line that is wrong.");
            let last = provider_call(kind, &last_prompt).map_err(|error| provider_failure(kind, error))?;
            log_inference(view, &format!("{kind} last correction"), &last, on_update);
            if last.truncated { return Err("NO_OP_REPLACEMENT") }
            provider::parse_edits(&last.response).map_err(|error| error.failure_code(kind))?
        }
    };
    validate(&edits).map_err(|error| {
        log(
            view,
            format!(
                "Corrected edit response security validation failed: {}.",
                error.code()
            ),
            on_update,
        );
        error.code()
    })?;
    Ok(edits)
}

fn actual_changed_files(
    work: &Path,
    tasks: &[sequential::ExecutionTask],
    baseline: &std::collections::HashMap<String, Vec<u8>>,
) -> Result<Vec<String>, &'static str> {
    let mut changed = Vec::new();
    for task in tasks {
        let current = match fs::read(work.join(&task.target)) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err("WORKSPACE_READ_FAILED"),
        };
        if match (baseline.get(&task.target), current.as_ref()) {
            (None, None) => false,
            (Some(before), Some(after)) => before != after,
            _ => true,
        } {
            changed.push(task.target.clone())
        }
    }
    Ok(changed)
}

struct ValidatedPlan {
    plan: provider::PlanResponse,
    tasks: Vec<sequential::ExecutionTask>,
    durable_tasks: Vec<autonomous::DurableTask>,
    scheduler: autonomous::Scheduler,
    batches: Vec<Vec<String>>,
}
#[derive(Debug)]
struct PlanFailure {
    code: &'static str,
    evidence: String,
}
fn compact_plan_evidence(value: &str) -> String {
    value.chars().take(800).collect()
}
fn validate_expanded_plan(
    response: &str,
    repository: &intelligence::RepositoryIndex,
    protected: &std::collections::HashSet<String>,
) -> Result<ValidatedPlan, PlanFailure> {
    let authorized = sequential::eligible_source_paths(repository, protected)
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    let authorized_new_roots = sequential::authorized_new_source_roots(repository)
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    validate_expanded_plan_in_scope(
        response,
        repository,
        protected,
        &authorized,
        &authorized_new_roots,
    )
}
fn validate_expanded_plan_in_scope(
    response: &str,
    repository: &intelligence::RepositoryIndex,
    protected: &std::collections::HashSet<String>,
    authorized: &std::collections::HashSet<String>,
    authorized_new_roots: &std::collections::HashSet<String>,
) -> Result<ValidatedPlan, PlanFailure> {
    let plan = provider::parse_plan(response).map_err(|error| PlanFailure {
        code: error.code(),
        evidence: error.code().into(),
    })?;
    for path in plan.tasks.iter().flat_map(|task| &task.files) {
        let key = path.to_ascii_lowercase();
        if protected.contains(&key) {
            return Err(PlanFailure {
                code: "PLAN_TARGET_PROTECTED",
                evidence: format!("protected target: {path}"),
            });
        }
        if !authorized.contains(path) {
            return Err(PlanFailure {
                code: "PLAN_TARGET_NOT_AUTHORIZED",
                evidence: format!(
                    "existing target must exactly match an indexed path in the bounded planning authorization: {path}"
                ),
            });
        }
    }
    for path in plan.tasks.iter().flat_map(|task| &task.create_files) {
        if let Err(code) =
            sequential::validate_new_source_target(repository, path, authorized_new_roots)
        {
            let evidence = if code == "PLAN_CREATE_TARGET_EXISTS" {
                let indexed = repository
                    .files
                    .iter()
                    .find(|file| file.path.eq_ignore_ascii_case(path))
                    .map(|file| file.path.as_str())
                    .unwrap_or("unknown");
                format!(
                    "create_files target already exists in the repository index: requested={path}; indexed={indexed}; put the exact indexed path in files"
                )
            } else {
                let mut roots = authorized_new_roots.iter().cloned().collect::<Vec<_>>();
                roots.sort();
                let roots = serde_json::to_string(&roots).unwrap_or_else(|_| "[]".into());
                format!(
                    "create_files target is not authorized as a new source file: requested={path}; authorized_new_source_roots={roots}"
                )
            };
            return Err(PlanFailure { code, evidence });
        }
    }
    let tasks =
        sequential::execution_tasks(&plan, repository, protected).map_err(|code| PlanFailure {
            code,
            evidence: compact_plan_evidence(&if code == "PLAN_DEPENDENCY_CONFLICT" {
                sequential::dependency_conflict_evidence(&plan, repository)
                    .unwrap_or_else(|| code.into())
            } else {
                code.into()
            }),
        })?;
    let target_ids = tasks
        .iter()
        .map(|task| (task.target.to_ascii_lowercase(), task.id.clone()))
        .collect::<std::collections::HashMap<_, _>>();
    let durable_tasks = tasks
        .iter()
        .enumerate()
        .map(|(index, task)| {
            let prerequisites = task
                .prerequisites
                .iter()
                .filter_map(|path| {
                    target_ids
                        .get(&path.to_ascii_lowercase())
                        .map(String::as_str)
                })
                .collect::<Vec<_>>();
            let mut durable = autonomous::DurableTask::queued(
                &task.id,
                &task.title,
                &task.target,
                prerequisites,
                (tasks.len() - index).min(u16::MAX as usize) as u16,
            );
            durable.references = task.dependencies.clone();
            durable
        })
        .collect::<Vec<_>>();
    let edge_evidence = || {
        compact_plan_evidence(&format!(
            "expanded queue edges: {}",
            durable_tasks
                .iter()
                .map(|task| format!("{}<-{}", task.id, task.dependencies.join("+")))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    };
    let scheduler = autonomous::Scheduler::new(&durable_tasks).map_err(|code| PlanFailure {
        code,
        evidence: edge_evidence(),
    })?;
    let batches = scheduler.batches().map_err(|code| PlanFailure {
        code,
        evidence: edge_evidence(),
    })?;
    Ok(ValidatedPlan {
        plan,
        tasks,
        durable_tasks,
        scheduler,
        batches,
    })
}

fn transition_project<F: FnOnce(&mut autonomous::DurableProject)>(
    store: &autonomous::DurableStore,
    project: &mut autonomous::DurableProject,
    change: F,
) -> Result<(), &'static str> {
    *project = store.transition(project.sequence, change)?;
    Ok(())
}
fn persist_inference(
    store: &autonomous::DurableStore,
    project: &mut autonomous::DurableProject,
    history: &[autonomous::InferenceRecord],
) -> Result<(), &'static str> {
    if project.inference == history {
        return Ok(());
    }
    let persisted = history.to_vec();
    transition_project(store, project, |state| state.inference = persisted)
}

fn durable_evidence(result: &workspace::TestResult) -> String {
    format!(
        "tests={};passed={};failed={};exit={}",
        result.evidence.tests,
        result.evidence.passed,
        result.evidence.failed,
        result.evidence.exit_code
    )
}
fn candidate_evidence_covers_baseline(
    baseline: &workspace::TestEvidence,
    candidate: &workspace::TestEvidence,
) -> bool {
    green_test_evidence(candidate)
        && candidate.tests >= baseline.tests
        && candidate.passed >= baseline.tests
}

fn green_test_evidence(evidence: &workspace::TestEvidence) -> bool {
    evidence.tests > 0
        && evidence.passed > 0
        && evidence.failed == 0
        && evidence.passed.checked_add(evidence.skipped) == Some(evidence.tests)
        && evidence.todo == 0
        && evidence.cancelled == 0
        && evidence.exit_code == 0
}

fn bounded_utf8(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_owned();
    }
    let mut end = max_bytes.min(value.len());
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1
    }
    value[..end].to_owned()
}

struct ReviewContext {
    prompt: String,
    complete: bool,
    scope: String,
    diff_chunk: String,
}
fn review_context(
    objective: &str,
    changed_files: &[String],
    diff: &str,
    work: &Path,
    test: &workspace::TestSpec,
    result: &workspace::TestResult,
) -> ReviewContext {
    let mut complete = objective.len() <= 800;
    let mut test_context = String::new();
    for file in &test.files {
        let Ok(content) = fs::read_to_string(work.join(&file.path)) else {
            complete = false;
            continue;
        };
        let rendered = format!("FILE {}\n{}\n", file.path, content);
        let remaining = 1_600usize.saturating_sub(test_context.len());
        if rendered.len() > remaining {
            complete = false
        }
        test_context.push_str(&bounded_utf8(&rendered, remaining));
    }
    let changed = changed_files.join(", ");
    if changed.len() > 500 {
        complete = false
    }
    let fixed=format!("OWNER OBJECTIVE\n{}\n\nVERIFIED CHANGED FILES\n{}\n\nAUTHORITATIVE IMMUTABLE TEST CONTEXT\n{}\nDETERMINISTIC EVIDENCE\ntests={};passed={};failed={};skipped={};todo={};exit={}\nContainment, immutable-test hashes, original-source manifest, cleanup, and Git checkpoint readback were independently verified. These facts cannot be overridden by review. A finding that contradicts them is an unsupported claim. Report a defect only with concrete source or objective evidence; otherwise approve the verified candidate.\n\nBOUNDED GIT DIFF\n",
        bounded_utf8(objective,800),bounded_utf8(&changed,500),test_context,result.evidence.tests,result.evidence.passed,result.evidence.failed,result.evidence.skipped,result.evidence.todo,result.evidence.exit_code);
    let remaining = (6 * 1024usize).saturating_sub(fixed.len());
    if diff.len() > remaining {
        complete = false
    }
    ReviewContext {
        prompt: format!("{fixed}{}", bounded_utf8(diff, remaining)),
        complete,
        scope: changed_files.join(", "),
        diff_chunk: bounded_utf8(diff, remaining),
    }
}
#[cfg(test)]
fn review_prompt(
    objective: &str,
    changed_files: &[String],
    diff: &str,
    work: &Path,
    test: &workspace::TestSpec,
    result: &workspace::TestResult,
) -> String {
    review_context(objective, changed_files, diff, work, test, result).prompt
}

fn review_contexts(
    objective: &str,
    changed_files: &[String],
    diff: &str,
    test: &workspace::TestSpec,
    result: &workspace::TestResult,
) -> Result<Vec<ReviewContext>, &'static str> {
    if changed_files.is_empty() || objective.len() > 2_000 {
        return Err("REVIEW_COVERAGE_INCOMPLETE");
    }
    let mut starts = Vec::new();
    for (offset, _) in diff.match_indices("diff --git ") {
        starts.push(offset)
    }
    starts.push(diff.len());
    let mut sections = std::collections::HashMap::new();
    for pair in starts.windows(2) {
        let section = &diff[pair[0]..pair[1]];
        if let Some(file) = changed_files.iter().find(|file| {
            section.lines().next().is_some_and(|header| {
                header.contains(&format!("a/{file}")) && header.contains(&format!("b/{file}"))
            })
        }) {
            if sections.insert(file.clone(), section).is_some() {
                return Err("REVIEW_COVERAGE_INCOMPLETE");
            }
        }
    }
    let manifest = autonomous::test_manifest_id(&test.files);
    let mut contexts = Vec::new();
    for file in changed_files {
        let section = *sections.get(file).ok_or("REVIEW_COVERAGE_INCOMPLETE")?;
        let mut chunks = Vec::new();
        let mut start = 0;
        while start < section.len() {
            let mut end = (start + 2_600).min(section.len());
            while end > start && !section.is_char_boundary(end) {
                end -= 1
            }
            if end == start {
                return Err("REVIEW_COVERAGE_INCOMPLETE");
            }
            chunks.push(&section[start..end]);
            start = end
        }
        let total = chunks.len();
        for (index, chunk) in chunks.into_iter().enumerate() {
            let prompt=format!("OWNER OBJECTIVE (COMPLETE)\n{objective}\n\nREVIEW COVERAGE\nfile={file}; chunk={}/{}; changed_files_total={}\nEvery changed file and every byte range receives an independent bounded review. Do not assume omitted diff bytes were reviewed here.\n\nAUTHORITATIVE VERIFICATION\ntest_manifest_sha256={manifest}; immutable_test_files={}; tests={}; passed={}; failed={}; skipped={}; exit={}\nNetwork isolation, read-only original source and tests, verified image identity, resource limits, cleanup, and checkpoint readback are deterministic evidence. Linux verification does not establish Windows-specific behavior.\n\nCOMPLETE DIFF CHUNK FOR THIS COVERAGE UNIT\n{}",index+1,total,changed_files.len(),test.files.len(),result.evidence.tests,result.evidence.passed,result.evidence.failed,result.evidence.skipped,result.evidence.exit_code,chunk);
            if prompt.len() > 6 * 1024 {
                return Err("REVIEW_COVERAGE_INCOMPLETE");
            }
            contexts.push(ReviewContext {
                prompt,
                complete: true,
                scope: file.clone(),
                diff_chunk: chunk.to_owned(),
            });
        }
    }
    Ok(contexts)
}

fn apply_cancellation_priority(view: &mut DevelopmentView, cancelled: bool) {
    if !cancelled {
        return;
    }
    view.status = "CANCELLED".into();
    view.phase = "Cancelled; no success report published".into();
    view.report = None;
    view.evidence = None;
    view.rollback_available = false;
    view.candidate_checkpoint = None;
    view.diff = None;
    view.error = None;
}

fn persist_review_rejection(
    store: &autonomous::DurableStore,
    project: &mut autonomous::DurableProject,
    review: &provider::ReviewResponse,
    candidate_checkpoint: &str,
    test_evidence: &str,
    context_complete: bool,
) -> Result<Vec<String>, &'static str> {
    let blockers = if review.defects.is_empty() {
        vec!["Reviewer did not approve the verified diff and supplied no concrete finding.".into()]
    } else {
        review.defects.clone()
    };
    let retained = blockers.clone();
    let record = autonomous::ReviewRecord {
        summary: review.summary.clone(),
        approved: review.approved,
        defects: review.defects.clone(),
        candidate_checkpoint: candidate_checkpoint.into(),
        test_evidence: test_evidence.into(),
        context_complete,
        resolution: "PENDING_EVIDENCE_CONFIRMATION".into(),
    };
    transition_project(store, project, |state| {
        state.status = autonomous::ProjectStatus::Blocked;
        state.current_role = Some(autonomous::AiRole::Reviewer);
        state.active_task = None;
        state.blockers = retained;
        state.reviews.push(record);
    })?;
    Ok(blockers)
}

fn persist_incomplete_review(
    store: &autonomous::DurableStore,
    project: &mut autonomous::DurableProject,
    review: &provider::ReviewResponse,
    candidate_checkpoint: &str,
    test_evidence: &str,
) -> Result<Vec<String>, &'static str> {
    let blocker="Reviewer approval was not accepted because the bounded review context was incomplete; concrete prior findings remain unresolved.".to_owned();
    let record = autonomous::ReviewRecord {
        summary: review.summary.clone(),
        approved: review.approved,
        defects: review.defects.clone(),
        candidate_checkpoint: candidate_checkpoint.into(),
        test_evidence: test_evidence.into(),
        context_complete: false,
        resolution: "INCOMPLETE_CONTEXT_REQUIRES_REVIEW".into(),
    };
    transition_project(store, project, |state| {
        state.status = autonomous::ProjectStatus::Blocked;
        state.current_role = Some(autonomous::AiRole::Reviewer);
        state.active_task = None;
        if !state.blockers.contains(&blocker) {
            state.blockers.push(blocker.clone())
        }
        state.reviews.push(record);
    })?;
    Ok(project.blockers.clone())
}

fn record_review_approval(
    project: &mut autonomous::DurableProject,
    review: &provider::ReviewResponse,
    candidate_checkpoint: &str,
    test_evidence: &str,
    context_complete: bool,
) {
    if context_complete {
        for prior in &mut project.reviews {
            if prior.resolution == "PENDING_EVIDENCE_CONFIRMATION" {
                prior.resolution =
                    "UNCONFIRMED_AFTER_COMPLETE_CONTEXT_AND_FOCUSED_REGRESSION".into();
            }
        }
    }
    project.reviews.push(autonomous::ReviewRecord {
        summary: review.summary.clone(),
        approved: review.approved,
        defects: review.defects.clone(),
        candidate_checkpoint: candidate_checkpoint.into(),
        test_evidence: test_evidence.into(),
        context_complete,
        resolution: if context_complete {
            "APPROVED_WITH_AUTHORITATIVE_EVIDENCE"
        } else {
            "INCOMPLETE_CONTEXT_REQUIRES_REVIEW"
        }
        .into(),
    });
}

#[allow(clippy::too_many_arguments)]
fn resume_workflow<P, V, U>(
    admit: &mut dyn FnMut()->bool,
    source: &Path,
    runs: &Path,
    objective: &str,
    model: &str,
    test: workspace::TestSpec,
    source_manifest_sha256: &str,
    run_id: String,
    recovery_of: Option<String>,
    project_budget: Duration,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    mut provider_call: P,
    mut verify: V,
    mut on_update: U,
) -> DevelopmentView
where
    P: FnMut(&str, &str) -> Result<provider::Generation, &'static str>,
    V: FnMut(
        &Path,
        &Path,
        &workspace::TestSpec,
        &Path,
        &Arc<AtomicBool>,
        Duration,
        u8,
    ) -> Result<workspace::TestResult, workspace::WorkspaceError>,
    U: FnMut(&DevelopmentView),
{
    let run_root = runs.join(&run_id);
    let work = run_root.join("workspace");
    let mut view = DevelopmentView {
        status: "RECOVERING".into(),
        phase: "Validating durable checkpoints before continuation".into(),
        progress: 5,
        project_path: Some(source.to_string_lossy().into_owned()),
        run_id: Some(run_id.clone()),
        recovery_of,
        workspace_path: Some(work.to_string_lossy().into_owned()),
        objective: Some(objective.into()),
        model: Some(model.into()),
        budget: autonomous::ExecutionBudget::new(project_budget.as_secs())
            .ok()
            .map(|value| value.snapshot()),
        selected_model: Some(model.into()),
        ..DevelopmentView::default()
    };
    on_update(&view);
    let durable_store = match autonomous::DurableStore::open(&run_root.join("project-state")) {
        Ok(value) => value,
        Err(code) => return failed(&mut view, code, &mut on_update),
    };
    let mut durable_project = match durable_store.load() {
        Ok(value) => value,
        Err(code) => return failed(&mut view, code, &mut on_update),
    };
    let test_manifest = autonomous::test_manifest_id(&test.files);
    if durable_project.id != run_id
        || durable_project.objective != objective
        || durable_project.source_path != source.to_string_lossy()
        || durable_project.source_manifest != source_manifest_sha256
        || durable_project.test_manifest != test_manifest
        || durable_project.primary_model != model
    {
        return failed(&mut view, "RECOVERY_IDENTITY_REJECTED", &mut on_update);
    }
    let policy = match autonomous::ModelPolicy::new(
        model,
        durable_project.fallback_models.clone(),
        durable_project.escalation_authorized,
        1,
        2,
    ) {
        Ok(value) => value,
        Err(code) => return failed(&mut view, code, &mut on_update),
    };
    view.selected_model = match policy.restored_model(&durable_project.inference) {
        Ok(value) => Some(value.to_owned()),
        Err(code) => return failed(&mut view, code, &mut on_update),
    };
    if !workspace::verify_source_manifest(source, source_manifest_sha256).unwrap_or(false) {
        return failed(&mut view, "ORIGINAL_PROJECT_CHANGED", &mut on_update);
    }
    let checkpoints = match checkpoint::Checkpoints::open(&work, &run_root) {
        Ok(value) => value,
        Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
    };
    let selected_checkpoint = match last_durable_checkpoint(&checkpoints, &work, &durable_project) {
        Ok(value) => value,
        Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
    };
    if let Err(error) = checkpoints.restore(&work, &selected_checkpoint) {
        return failed_workspace(&mut view, &error, &mut on_update);
    }
    if !workspace::verify_test_files(&work, &test.files).unwrap_or(false) {
        return failed(&mut view, "TEST_MANIFEST_CHANGED", &mut on_update);
    }
    let repository = match intelligence::scan(&work) {
        Ok(value) => value,
        Err(error) => return failed(&mut view, error.code(), &mut on_update),
    };
    view.repository = Some(repository.summary());
    view.baseline_checkpoint = Some(checkpoints.baseline.clone());
    view.task_total = durable_project.tasks.len();
    view.task_queue = durable_project.tasks.clone();
    view.batch_total = durable_batch_total(&durable_project);
    view.inference = durable_project.inference.clone();
    let tasks = restored_execution_tasks(&durable_project);
    let protected = test
        .files
        .iter()
        .map(|file| file.path.to_ascii_lowercase())
        .collect::<std::collections::HashSet<_>>();
    let source_probe = source.join(&test.source_probe);
    let run_deadline = Instant::now() + project_budget;
    if let Err(error) = checkpoints.restore(&work, &checkpoints.baseline) {
        return failed_workspace(&mut view, &error, &mut on_update);
    }
    let mut baseline_sources = std::collections::HashMap::new();
    for task in &tasks {
        match fs::read(work.join(&task.target)) {
            Ok(bytes) => {
                baseline_sources.insert(task.target.clone(), bytes);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                if let Err(error) = checkpoints.restore(&work, &selected_checkpoint) {
                    return failed_workspace(&mut view, &error, &mut on_update);
                }
                return failed(&mut view, "WORKSPACE_READ_FAILED", &mut on_update);
            }
        }
    }
    publish(
        &mut view,
        "BASELINE_TEST",
        "Revalidating immutable baseline after restart",
        10,
        &mut on_update,
    );
    let baseline_result = verify_unchanged(
        &mut verify,
        &run_root,
        &work,
        &test,
        &source_probe,
        &cancel,
        verification_attempt_timeout(&test),
        240,
    );
    let baseline = match baseline_result {
        Ok(value) => value,
        Err(error) => {
            if let Err(restore) = checkpoints.restore(&work, &selected_checkpoint) {
                return failed_workspace(&mut view, &restore, &mut on_update);
            }
            return failed(&mut view, error.code(), &mut on_update);
        }
    };
    if baseline.cancelled {
        cancel.store(true, Ordering::Release)
    }
    if cancel.load(Ordering::Acquire) {
        if let Err(error) = checkpoints.restore(&work, &selected_checkpoint) {
            return failed_workspace(&mut view, &error, &mut on_update);
        }
        let _ = cancelled(&mut view, &cancel, &mut on_update);
        return view;
    }
    if baseline.timed_out || baseline.passed || baseline.evidence.failed == 0 {
        if let Err(error) = checkpoints.restore(&work, &selected_checkpoint) {
            return failed_workspace(&mut view, &error, &mut on_update);
        }
        return failed(&mut view, "RECOVERY_BASELINE_REJECTED", &mut on_update);
    }
    if let Err(error) = checkpoints.restore(&work, &selected_checkpoint) {
        return failed_workspace(&mut view, &error, &mut on_update);
    }
    let mut candidate = match verify_unchanged(
        &mut verify,
        &run_root,
        &work,
        &test,
        &source_probe,
        &cancel,
        verification_attempt_timeout(&test),
        241,
    ) {
        Ok(value) => value,
        Err(error) => return failed(&mut view, error.code(), &mut on_update),
    };
    let mut observation = sequential::observe(&candidate);
    view.test_attempts = 2;
    if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
        project.status = autonomous::ProjectStatus::Ready;
        project.active_task = None;
        for task in &mut project.tasks {
            if matches!(
                task.status,
                autonomous::TaskStatus::Implementing
                    | autonomous::TaskStatus::Testing
                    | autonomous::TaskStatus::Reviewing
                    | autonomous::TaskStatus::Repairing
            ) {
                task.status = autonomous::TaskStatus::Interrupted;
                task.failures.push(autonomous::FailureRecord{attempt:task.attempts,code:"INTERRUPTED_OPERATION_DISCARDED".into(),evidence:"Workspace restored to the last verified Git checkpoint; uncertain operation was not replayed".into()});
            }
        }
    }) {
        return failed(&mut view, code, &mut on_update);
    }
    let scheduler = match autonomous::Scheduler::new(&durable_project.tasks) {
        Ok(value) => value,
        Err(code) => return failed(&mut view, code, &mut on_update),
    };
    let mut replan_round = 0u8;
    let mut retry_feedback = std::collections::HashMap::<String, String>::new();
    loop {
        let batch = match scheduler.next_batch(&durable_project.tasks) {
            Ok(value) => value,
            Err(code) => return failed(&mut view, code, &mut on_update),
        };
        if batch.is_empty() {
            let retryable = durable_project.tasks.iter().any(|task| {
                task.status == autonomous::TaskStatus::Blocked && task.attempts < task.max_attempts
            });
            if retryable && replan_round == 0 {
                replan_round = 1;
                if let Err(code) =
                    transition_project(&durable_store, &mut durable_project, |project| {
                        for task in &mut project.tasks {
                            if task.status == autonomous::TaskStatus::Blocked
                                && task.attempts < task.max_attempts
                            {
                                task.status = autonomous::TaskStatus::Ready;
                            }
                        }
                    })
                {
                    return failed(&mut view, code, &mut on_update);
                }
                continue;
            }
            break;
        }
        view.batch_index += 1;
        for id in batch {
            if cancelled(&mut view, &cancel, &mut on_update) {
                return view;
            }
            if let Err(code) = safe_pause_boundary(
                &mut view,
                source,
                source_manifest_sha256,
                &work,
                &test,
                &pause,
                &paused,
                &cancel,
                &mut on_update,
            ) {
                if code == "CANCELLED" && cancelled(&mut view, &cancel, &mut on_update) {
                    return view;
                }
                return failed(&mut view, code, &mut on_update);
            }
            let Some(index) = tasks.iter().position(|task| task.id == id) else {
                return failed(&mut view, "TASK_QUEUE_CHANGED", &mut on_update);
            };
            let task = &tasks[index];
            let request_kind = if durable_project
                .tasks
                .iter()
                .find(|record| record.id == id)
                .is_some_and(|record| record.attempts > 0)
            {
                "repair"
            } else {
                "implement"
            };
            if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
                project.status = autonomous::ProjectStatus::Implementing;
                project.active_task = Some(id.clone());
                if let Some(record) = project.tasks.iter_mut().find(|record| record.id == id) {
                    record.status = autonomous::TaskStatus::Implementing;
                    record.attempts = record.attempts.saturating_add(1);
                }
            }) {
                return failed(&mut view, code, &mut on_update);
            }
            view.task_queue = durable_project.tasks.clone();
            view.current_task = Some(task.title.clone());
            view.task_index = index + 1;
            publish(
                &mut view,
                "IMPLEMENTING",
                &format!(
                    "Continuing unfinished task {} of {}: {}",
                    index + 1,
                    tasks.len(),
                    task.title
                ),
                40,
                &mut on_update,
            );
            let pre = match checkpoints.task(&work, "resume-boundary") {
                Ok(value) => value,
                Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
            };
            let current_bytes = match fs::read(work.join(&task.target)) {
                Ok(value) => value,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(_) => return failed(&mut view, "WORKSPACE_READ_FAILED", &mut on_update),
            };
            let current = match String::from_utf8(current_bytes.clone()) {
                Ok(value) => value,
                Err(_) => return failed(&mut view, "WORKSPACE_UTF8_REJECTED", &mut on_update),
            };
            let references = match sequential::read_references(&work, &task.dependencies) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            let symbols = repository
                .files
                .iter()
                .find(|file| file.path == task.target)
                .map(|file| file.symbols.clone())
                .unwrap_or_default();
            let assertions = match sequential::applicable_assertions(&work, &test.files, &symbols) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            let diagnostics =
                sequential::relevant_diagnostics(&assertions, &observation, &candidate);
            let base_prompt = match if request_kind == "repair" {
                sequential::recovery_task_prompt(
                    objective,
                    task,
                    &current,
                    &references,
                    &assertions,
                    &diagnostics,
                )
            } else {
                sequential::task_prompt(
                    objective,
                    task,
                    index + 1,
                    tasks.len(),
                    &current,
                    &references,
                    &assertions,
                    &diagnostics,
                )
            } {
                Ok(value) => value,
                Err(code) => return failed(&mut view, code, &mut on_update),
            };
            let evidence_prompt = match retry_feedback.get(&id) {
                Some(output) => match sequential::retry_feedback_prompt(&base_prompt, output) {
                    Ok(value) => value,
                    Err(code) => return failed(&mut view, code, &mut on_update),
                },
                None => base_prompt,
            };
            let (mut prompt, mut diagnosis_model) =
                if request_kind == "repair" && !diagnostics.is_empty() {
                    let diagnosis_generation = match provider_call("diagnose", &evidence_prompt) {
                        Ok(value) => value,
                        Err(error) => {
                            return failed(
                                &mut view,
                                provider_failure("diagnose", error),
                                &mut on_update,
                            )
                        }
                    };
                    log_inference(
                        &mut view,
                        &format!("diagnosis task {}", index + 1),
                        &diagnosis_generation,
                        &mut on_update,
                    );
                    let diagnosis = match provider::parse_review(&diagnosis_generation.response) {
                        Ok(value) => format!("{} {}", value.summary, value.defects.join(" ")),
                        Err(code) => return failed(&mut view, code, &mut on_update),
                    };
                    let diagnosed =
                        match sequential::diagnosis_context_prompt(&evidence_prompt, &diagnosis) {
                            Ok(value) => value,
                            Err(code) => return failed(&mut view, code, &mut on_update),
                        };
                    (diagnosed, Some(diagnosis_generation.model))
                } else {
                    (evidence_prompt.clone(), None)
                };
            let mut generation = match provider_call(request_kind, &prompt) {
                Ok(value) => value,
                Err(error) => {
                    return failed(
                        &mut view,
                        provider_failure(request_kind, error),
                        &mut on_update,
                    )
                }
            };
            log_inference(
                &mut view,
                &format!("recovery task {}", index + 1),
                &generation,
                &mut on_update,
            );
            if request_kind == "repair"
                && diagnosis_model
                    .as_deref()
                    .is_some_and(|diagnosed| diagnosed != generation.model)
            {
                log(&mut view,format!("Recovery model changed to {}; regenerating root-cause diagnosis before accepting a repair.",generation.model),&mut on_update);
                let refreshed = match provider_call("diagnose", &evidence_prompt) {
                    Ok(value) => value,
                    Err(error) => {
                        return failed(
                            &mut view,
                            provider_failure("diagnose", error),
                            &mut on_update,
                        )
                    }
                };
                log_inference(
                    &mut view,
                    &format!("refreshed diagnosis task {}", index + 1),
                    &refreshed,
                    &mut on_update,
                );
                let diagnosis = match provider::parse_review(&refreshed.response) {
                    Ok(value) => format!("{} {}", value.summary, value.defects.join(" ")),
                    Err(code) => return failed(&mut view, code, &mut on_update),
                };
                prompt = match sequential::diagnosis_context_prompt(&evidence_prompt, &diagnosis) {
                    Ok(value) => value,
                    Err(code) => return failed(&mut view, code, &mut on_update),
                };
                diagnosis_model = Some(refreshed.model);
                generation = match provider_call(request_kind, &prompt) {
                    Ok(value) => value,
                    Err(error) => {
                        return failed(
                            &mut view,
                            provider_failure(request_kind, error),
                            &mut on_update,
                        )
                    }
                };
                log_inference(
                    &mut view,
                    &format!("recovery task {} after refreshed diagnosis", index + 1),
                    &generation,
                    &mut on_update,
                );
                if diagnosis_model.as_deref() != Some(generation.model.as_str()) {
                    return failed(&mut view, "MODEL_DIAGNOSIS_MISMATCH", &mut on_update);
                }
            }
            let mut validate = |edits: &provider::EditResponse| {
                sequential::validate_task_edit(
                    &work,
                    &task.target,
                    &current_bytes,
                    edits,
                    &protected,
                )
            };
            let edits = match parse_edits_with_correction(
                request_kind,
                &prompt,
                &generation,
                &mut view,
                &mut provider_call,
                &mut validate,
                &mut on_update,
            ) {
                Ok(value) => value,
                Err(code) => return failed(&mut view, code, &mut on_update),
            };
            if let Err(code) =
                persist_inference(&durable_store, &mut durable_project, &view.inference)
            {
                return failed(&mut view, code, &mut on_update);
            }
            if let Err(error) =
                workspace::apply_changes_protected(&work, &edits.changes, &protected)
            {
                return failed(&mut view, error.code(), &mut on_update);
            }
            view.test_attempts = view.test_attempts.saturating_add(1);
            let tested = match verify_unchanged(
                &mut verify,
                &run_root,
                &work,
                &test,
                &source_probe,
                &cancel,
                run_deadline
                    .saturating_duration_since(Instant::now())
                    .min(verification_attempt_timeout(&test)),
                view.test_attempts,
            ) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            let tested_observation = sequential::observe(&tested);
            let improved = tested_observation.passed > observation.passed;
            if tested.cancelled || cancelled(&mut view, &cancel, &mut on_update) {
                return view;
            }
            if tested.timed_out {
                return failed(&mut view, "CANDIDATE_TEST_TIMEOUT", &mut on_update);
            }
            if !tested.passed && !improved && generation.model != "synthetic" {
                view.inference.push(autonomous::InferenceRecord {
                    role: autonomous::AiRole::Tester,
                    model: generation.model.clone(),
                    duration_ms: 0,
                    tokens: 0,
                    tokens_per_second: 0.0,
                    outcome: "ineffective-test-result".into(),
                });
                if let Err(code) = provider_call("feedback-ineffective", &generation.model) {
                    return failed(&mut view, code, &mut on_update);
                }
            }
            let retry_required = !tested.passed && !improved;
            if sequential::regressed(&observation, &tested_observation) || retry_required {
                retry_feedback.insert(id.clone(), tested.output.clone());
                if let Err(error) = checkpoints.restore(&work, &pre) {
                    return failed_workspace(&mut view, &error, &mut on_update);
                }
                view.test_attempts = view.test_attempts.saturating_add(1);
                let rollback_timeout = run_deadline
                    .saturating_duration_since(Instant::now())
                    .min(verification_attempt_timeout(&test));
                let recovered = match verify_unchanged(
                    &mut verify,
                    &run_root,
                    &work,
                    &test,
                    &source_probe,
                    &cancel,
                    rollback_timeout,
                    view.test_attempts,
                ) {
                    Ok(value) => value,
                    Err(error) => return failed(&mut view, error.code(), &mut on_update),
                };
                let recovered_observation = sequential::observe(&recovered);
                if recovered.cancelled || cancelled(&mut view, &cancel, &mut on_update) {
                    return view;
                }
                if recovered.timed_out
                    || recovered.evidence.tests != candidate.evidence.tests
                    || recovered.evidence.passed != candidate.evidence.passed
                    || recovered.evidence.failed != candidate.evidence.failed
                    || sequential::regressed(&observation, &recovered_observation)
                {
                    return failed(&mut view, "CHECKPOINT_RECOVERY_FAILED", &mut on_update);
                }
                candidate = recovered;
                observation = recovered_observation;
                let failure_code = if retry_required {
                    "RECOVERY_INEFFECTIVE_ROLLED_BACK"
                } else {
                    "RECOVERY_REGRESSION_ROLLED_BACK"
                };
                let failure_evidence = format!(
                    "{};rollback=independently-verified",
                    durable_evidence(&tested)
                );
                if let Err(code) =
                    transition_project(&durable_store, &mut durable_project, |project| {
                        project.status = autonomous::ProjectStatus::Blocked;
                        project.active_task = None;
                        if let Some(record) =
                            project.tasks.iter_mut().find(|record| record.id == id)
                        {
                            record.status = autonomous::TaskStatus::Blocked;
                            record.failures.push(autonomous::FailureRecord {
                                attempt: record.attempts,
                                code: failure_code.into(),
                                evidence: failure_evidence,
                            });
                        }
                    })
                {
                    return failed(&mut view, code, &mut on_update);
                }
                log(&mut view,format!("Recovery attempt for task {} failed independent tests; its verified checkpoint was restored and independently retested.",index+1),&mut on_update)
            } else {
                candidate = tested;
                observation = tested_observation;
                let checkpoint = match checkpoints.task(&work, &id) {
                    Ok(value) => value,
                    Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
                };
                let evidence = durable_evidence(&candidate);
                let scoped = improved
                    || (!assertions.is_empty()
                        && assertions
                            .iter()
                            .all(|assertion| observation.passing_names.contains(&assertion.test)));
                if let Err(code) =
                    transition_project(&durable_store, &mut durable_project, |project| {
                        project.status = autonomous::ProjectStatus::Ready;
                        project.active_task = None;
                        project.inference = view.inference.clone();
                        if let Some(record) =
                            project.tasks.iter_mut().find(|record| record.id == id)
                        {
                            record.status = if scoped {
                                autonomous::TaskStatus::Completed
                            } else {
                                autonomous::TaskStatus::Checkpointed
                            };
                            record.checkpoint = Some(checkpoint);
                            record.evidence = Some(evidence);
                            record.outcome = Some(
                                if scoped {
                                    "Task-scoped immutable assertions verified after restart"
                                } else {
                                    "Regression-free intermediate checkpoint after restart"
                                }
                                .into(),
                            );
                        }
                    })
                {
                    return failed(&mut view, code, &mut on_update);
                }
            }
            view.task_queue = durable_project.tasks.clone();
            view.changed_files = match actual_changed_files(&work, &tasks, &baseline_sources) {
                Ok(value) => value,
                Err(code) => return failed(&mut view, code, &mut on_update),
            };
        }
        if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
            project.completed_batches = project.completed_batches.saturating_add(1)
        }) {
            return failed(&mut view, code, &mut on_update);
        }
    }
    if !candidate.passed {
        return failed(&mut view, "TESTS_FAILED_AFTER_RECOVERY", &mut on_update);
    }
    let final_observation = sequential::observe(&candidate);
    let mut scoped = Vec::new();
    for record in &durable_project.tasks {
        if record.status != autonomous::TaskStatus::Checkpointed {
            continue;
        }
        let task = tasks.iter().find(|task| task.id == record.id).unwrap();
        let symbols = repository
            .files
            .iter()
            .find(|file| file.path == task.target)
            .map(|file| file.symbols.clone())
            .unwrap_or_default();
        let assertions = match sequential::applicable_assertions(&work, &test.files, &symbols) {
            Ok(value) => value,
            Err(error) => return failed(&mut view, error.code(), &mut on_update),
        };
        if !assertions.is_empty()
            && (final_observation.passing_names.is_empty()
                || assertions
                    .iter()
                    .all(|assertion| final_observation.passing_names.contains(&assertion.test)))
        {
            scoped.push(record.id.clone());
        }
    }
    if !scoped.is_empty() {
        if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
            for record in &mut project.tasks {
                if scoped.contains(&record.id) {
                    record.status = autonomous::TaskStatus::Completed;
                    record.outcome = Some(
                        "Task-scoped immutable assertions verified at recovered final checkpoint"
                            .into(),
                    );
                }
            }
        }) {
            return failed(&mut view, code, &mut on_update);
        }
    }
    if let Err(code) = autonomous::validate_final_evidence(
        &durable_project,
        source_manifest_sha256,
        &test_manifest,
        true,
    ) {
        return failed(&mut view, code, &mut on_update);
    }
    if !workspace::verify_test_files(&work, &test.files).unwrap_or(false)
        || !workspace::verify_source_manifest(source, source_manifest_sha256).unwrap_or(false)
    {
        return failed(&mut view, "RECOVERY_EVIDENCE_REJECTED", &mut on_update);
    }
    let before_review = match workspace::verification_manifest(&work) {
        Ok(value) => value,
        Err(error) => return failed(&mut view, error.code(), &mut on_update),
    };
    let candidate_checkpoint = match checkpoints.candidate(&work) {
        Ok(value) => value,
        Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
    };
    view.candidate_checkpoint = Some(candidate_checkpoint.commit.clone());
    view.diff = Some(candidate_checkpoint.diff.clone());
    view.rollback_available = true;
    let mut approved_reviews = Vec::new();
    if tasks.len() > autonomous::MAX_BATCH_FILES {
        let contexts = match review_contexts(
            objective,
            &view.changed_files,
            &candidate_checkpoint.diff,
            &test,
            &candidate,
        ) {
            Ok(value) => value,
            Err(code) => return failed(&mut view, code, &mut on_update),
        };
        let coverage_total = contexts.len();
        for (coverage_index, context) in contexts.into_iter().enumerate() {
            let generation = match provider_call("review", &context.prompt) {
                Ok(value) => value,
                Err(error) => {
                    return failed(&mut view, provider_failure("review", error), &mut on_update)
                }
            };
            log_inference(
                &mut view,
                &format!(
                    "recovery review coverage {}/{} {}",
                    coverage_index + 1,
                    coverage_total,
                    context.scope
                ),
                &generation,
                &mut on_update,
            );
            if let Err(code) =
                persist_inference(&durable_store, &mut durable_project, &view.inference)
            {
                return failed(&mut view, code, &mut on_update);
            }
            let mut review = match provider::parse_review(&generation.response) {
                Ok(value) => value,
                Err(code) => return failed(&mut view, code, &mut on_update),
            };
            review.summary = format!(
                "coverage {}/{} [{}]: {}",
                coverage_index + 1,
                coverage_total,
                context.scope,
                review.summary
            );
            if !review.approved || !review.defects.is_empty() {
                let evidence = durable_evidence(&candidate);
                let blockers = match persist_review_rejection(
                    &durable_store,
                    &mut durable_project,
                    &review,
                    &candidate_checkpoint.commit,
                    &evidence,
                    context.complete,
                ) {
                    Ok(value) => value,
                    Err(code) => return failed(&mut view, code, &mut on_update),
                };
                view.blockers = blockers;
                view.task_queue = durable_project.tasks.clone();
                return failed(&mut view, "REVIEW_DEFECTS_IDENTIFIED", &mut on_update);
            }
            approved_reviews.push((review, true));
        }
    }
    if workspace::verification_manifest(&work).ok().as_deref() != Some(before_review.as_str())
        || !workspace::verify_test_files(&work, &test.files).unwrap_or(false)
    {
        return failed(&mut view, "WORKSPACE_CHANGED_DURING_REVIEW", &mut on_update);
    }
    if !approved_reviews.is_empty() {
        let evidence = durable_evidence(&candidate);
        if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
            for (review, complete) in &approved_reviews {
                record_review_approval(
                    project,
                    review,
                    &candidate_checkpoint.commit,
                    &evidence,
                    *complete,
                )
            }
            project.status = autonomous::ProjectStatus::Reviewing;
            project.current_role = Some(autonomous::AiRole::Reviewer);
            project.active_task = None;
        }) {
            return failed(&mut view, code, &mut on_update);
        }
    }
    let source_verified =
        workspace::verify_source_manifest(source, source_manifest_sha256).unwrap_or(false);
    let report=format!("Restart continuation verified {} immutable tests and resumed {} unfinished task(s) without regenerating completed checkpoints. Run: {}.",candidate.evidence.tests,durable_project.tasks.iter().filter(|task|task.attempts>1).count(),run_id);
    let completion = CompletionEvidence {
        baseline: baseline.evidence.clone(),
        candidate: candidate.evidence.clone(),
        baseline_isolation: baseline.isolation.clone(),
        candidate_isolation: candidate.isolation.clone(),
        tests_immutable: true,
        source_manifest_verified: source_verified,
        baseline_checkpoint: checkpoints.baseline.clone(),
        candidate_checkpoint: candidate_checkpoint.commit.clone(),
        diff_sha256: candidate_checkpoint.diff_sha256.clone(),
        rollback_verified: false,
    };
    if cancel.load(Ordering::Acquire) || !admit() {
        apply_cancellation_priority(&mut view,true);
        return view;
    }
    let report_value = serde_json::json!({"schema":1,"run_id":run_id,"objective":objective,"model":model,"status":"COMPLETED","source_project":source,"workspace":work,"changed_files":view.changed_files,"baseline_checkpoint":checkpoints.baseline,"candidate_checkpoint":candidate_checkpoint.commit,"diff_sha256":candidate_checkpoint.diff_sha256,"verification":completion,"reviews":durable_project.reviews,"summary":report});
    let bytes = match serde_json::to_vec_pretty(&report_value) {
        Ok(value) => value,
        Err(_) => return failed(&mut view, "REPORT_WRITE_FAILED", &mut on_update),
    };
    if fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(run_root.join("completion-report.json"))
        .and_then(|mut file| {
            use std::io::Write;
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .is_err()
    {
        return failed(&mut view, "REPORT_WRITE_FAILED", &mut on_update);
    }
    use sha2::{Digest, Sha256};
    let digest = format!("{:x}", Sha256::digest(&bytes));
    if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
        project.status = autonomous::ProjectStatus::Completed;
        project.final_evidence_valid = true;
        project.final_evidence_digest = Some(digest);
        project.inference = view.inference.clone();
        project.blockers.clear();
    }) {
        return failed(&mut view, code, &mut on_update);
    }
    view.task_queue = durable_project.tasks.clone();
    view.blockers = durable_project.blockers.clone();
    view.candidate_checkpoint = Some(candidate_checkpoint.commit);
    view.diff = Some(candidate_checkpoint.diff);
    view.rollback_available = true;
    view.evidence = Some(completion);
    view.report = Some(report);
    publish(
        &mut view,
        "COMPLETED",
        "Restart continuation independently verified",
        100,
        &mut on_update,
    );
    view
}

fn run_workflow<P, V, U>(
    admit: &mut dyn FnMut()->bool,
    source: &Path,
    runs: &Path,
    objective: &str,
    model: &str,
    test: workspace::TestSpec,
    source_manifest_sha256: &str,
    run_id: String,
    recovery_of: Option<String>,
    continuation: bool,
    project_budget: Duration,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    mut provider_call: P,
    mut verify: V,
    mut on_update: U,
) -> DevelopmentView
where
    P: FnMut(&str, &str) -> Result<provider::Generation, &'static str>,
    V: FnMut(
        &Path,
        &Path,
        &workspace::TestSpec,
        &Path,
        &Arc<AtomicBool>,
        Duration,
        u8,
    ) -> Result<workspace::TestResult, workspace::WorkspaceError>,
    U: FnMut(&DevelopmentView),
{
    if continuation {
        return resume_workflow(admit,
            source,
            runs,
            objective,
            model,
            test,
            source_manifest_sha256,
            run_id,
            recovery_of,
            project_budget,
            cancel,
            pause,
            paused,
            provider_call,
            verify,
            on_update,
        );
    }
    let run_root = runs.join(&run_id);
    let work = run_root.join("workspace");
    let mut view = DevelopmentView {
        status: "COPYING".into(),
        phase: "Creating disposable workspace".into(),
        progress: 5,
        project_path: Some(source.to_string_lossy().into_owned()),
        run_id: Some(run_id.clone()),
        recovery_of,
        workspace_path: Some(work.to_string_lossy().into_owned()),
        objective: Some(objective.into()),
        model: Some(model.into()),
        plan: None,
        changed_files: Vec::new(),
        test_attempts: 0,
        logs: Vec::new(),
        report: None,
        error: None,
        baseline_checkpoint: None,
        candidate_checkpoint: None,
        rollback_available: false,
        diff: None,
        evidence: None,
        repository: None,
        context: None,
        current_task: None,
        task_index: 0,
        task_total: 0,
        current_role: None,
        task_queue: Vec::new(),
        batch_index: 0,
        batch_total: 0,
        inference: Vec::new(),
        blockers: Vec::new(),
        budget: autonomous::ExecutionBudget::new(project_budget.as_secs())
            .ok()
            .map(|value| value.snapshot()),
        selected_model: Some(model.into()),
        completed_task_count: 0,
        approved: false,
        approval_sha256: None,
        export_path: None,
    };
    on_update(&view);
    if cancelled(&mut view, &cancel, &mut on_update) {
        return view;
    }
    if objective.trim().len() < 3 || objective.len() > 2_000 {
        return failed(&mut view, "OBJECTIVE_REJECTED", &mut on_update);
    }
    let copied = match workspace::copy_project(source, &work) {
        Ok(v) => v,
        Err(e) => return failed(&mut view, e.code(), &mut on_update),
    };
    log(
        &mut view,
        format!(
            "Created disposable workspace with {} files ({} bytes).",
            copied.files, copied.bytes
        ),
        &mut on_update,
    );
    let repository = match intelligence::scan(&work) {
        Ok(value) => value,
        Err(e) => return failed(&mut view, e.code(), &mut on_update),
    };
    view.repository = Some(repository.summary());
    log(
        &mut view,
        format!(
            "Indexed {} source files across {} detected language(s).",
            repository.total_files,
            repository.languages.len()
        ),
        &mut on_update,
    );
    if cancelled(&mut view, &cancel, &mut on_update) {
        return view;
    }
    let run_deadline = Instant::now() + project_budget;
    let checkpoints = match checkpoint::Checkpoints::create(&work, &run_root) {
        Ok(v) => v,
        Err(e) => return failed_workspace(&mut view, &e, &mut on_update),
    };
    view.baseline_checkpoint = Some(checkpoints.baseline.clone());
    log(
        &mut view,
        format!(
            "Created local baseline checkpoint {}.",
            checkpoints.baseline
        ),
        &mut on_update,
    );
    let source_probe = source.join(&test.source_probe);
    publish(
        &mut view,
        "BASELINE_TEST",
        "Running baseline tests",
        15,
        &mut on_update,
    );
    let baseline_timeout = run_deadline
        .saturating_duration_since(Instant::now())
        .min(verification_attempt_timeout(&test));
    let baseline = match verify_unchanged(
        &mut verify,
        &run_root,
        &work,
        &test,
        &source_probe,
        &cancel,
        baseline_timeout,
        0,
    ) {
        Ok(v) => v,
        Err(e) => {
            if cancelled(&mut view, &cancel, &mut on_update) {
                return view;
            }
            return failed_workspace(&mut view, &e, &mut on_update);
        }
    };
    if baseline.cancelled || cancelled(&mut view, &cancel, &mut on_update) {
        return view;
    }
    if baseline.timed_out {
        return failed(&mut view, "BASELINE_TEST_TIMEOUT", &mut on_update);
    }
    if baseline.passed || baseline.evidence.failed == 0 {
        return failed(&mut view, "BASELINE_NOT_RED", &mut on_update);
    }
    log(&mut view,format!("Independent baseline verified red: {} test(s), {} expected failure(s), no skips/todos.",baseline.evidence.tests,baseline.evidence.failed),&mut on_update);
    log(&mut view, test_excerpt(&baseline.output), &mut on_update);
    if let Err(code) = safe_pause_boundary(
        &mut view,
        source,
        source_manifest_sha256,
        &work,
        &test,
        &pause,
        &paused,
        &cancel,
        &mut on_update,
    ) {
        if code == "CANCELLED" && cancelled(&mut view, &cancel, &mut on_update) {
            return view;
        }
        return failed(&mut view, code, &mut on_update);
    }
    let protected = test
        .files
        .iter()
        .map(|file| file.path.to_ascii_lowercase())
        .collect::<std::collections::HashSet<_>>();
    let explicit_existing_target =
        objective_explicit_existing_target(&repository, &protected, objective);
    let ranked_targets = intelligence::ranked_planning_paths(&repository, objective, 64);
    let eligible_paths = explicit_existing_target
        .as_ref()
        .map(|path| vec![path.clone()])
        .unwrap_or_else(|| bounded_planning_targets(&repository, &protected, &ranked_targets));
    let new_source_roots = if explicit_existing_target.is_some() {
        Vec::new()
    } else {
        bounded_paths(
            &sequential::authorized_new_source_roots(&repository),
            12,
            512,
        )
    };
    if eligible_paths.is_empty() && new_source_roots.is_empty() {
        return failed(&mut view, "PLAN_NO_ELIGIBLE_SOURCE_PATHS", &mut on_update);
    }
    let immutable_tests = bounded_paths(
        &test
            .files
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>(),
        16,
        768,
    );
    let read_only_references = bounded_paths(
        &sequential::read_only_reference_paths(&repository, &protected),
        16,
        768,
    );
    let eligible_json = match serde_json::to_string(&eligible_paths) {
        Ok(value) => value,
        Err(_) => {
            return failed(
                &mut view,
                "PLAN_ALLOWLIST_SERIALIZATION_FAILED",
                &mut on_update,
            )
        }
    };
    let tests_json = match serde_json::to_string(&immutable_tests) {
        Ok(value) => value,
        Err(_) => {
            return failed(
                &mut view,
                "PLAN_ALLOWLIST_SERIALIZATION_FAILED",
                &mut on_update,
            )
        }
    };
    let references_json = match serde_json::to_string(&read_only_references) {
        Ok(value) => value,
        Err(_) => {
            return failed(
                &mut view,
                "PLAN_ALLOWLIST_SERIALIZATION_FAILED",
                &mut on_update,
            )
        }
    };
    let roots_json = match serde_json::to_string(&new_source_roots) {
        Ok(value) => value,
        Err(_) => {
            return failed(
                &mut view,
                "PLAN_ALLOWLIST_SERIALIZATION_FAILED",
                &mut on_update,
            )
        }
    };
    let authorization_mode = if explicit_existing_target.is_some() {
        "EDIT_EXISTING_ONLY"
    } else {
        "EDIT_EXISTING_OR_CREATE_AUTHORIZED_NEW_SOURCE"
    };
    let planning_constraints=format!("PLANNING AUTHORIZATION MODE\n{authorization_mode}\nELIGIBLE EDITABLE SOURCE PATHS (JSON)\n{eligible_json}\nAUTHORIZED NEW SOURCE ROOTS (JSON)\n{roots_json}\nPLANNING FIELD CONTRACT\nfiles contains only edits to existing files and every value must exactly match an eligible indexed path. create_files contains only genuinely absent files directly below an authorized new source root. When the authorization mode is EDIT_EXISTING_ONLY, create_files must be []. Never put an existing path in create_files. Never infer or authorize another path.\nIMMUTABLE TEST PATHS (JSON; NEVER TARGET)\n{tests_json}\nIMMUTABLE TEST PATH COUNT (LIST IS A BOUNDED SAMPLE; ALL TESTS ARE PROTECTED LOCALLY)\n{}\nREAD-ONLY REFERENCE PATHS (JSON; NEVER TARGET)\n{references_json}\nREFERENCE LIST IS A BOUNDED SAMPLE; ALL REFERENCES ARE PROTECTED LOCALLY.",test.files.len());
    let mut planned = None;
    let maximum_context = prompt_context_budget(
        model,
        objective.len() + test.label.len() + planning_constraints.len() + 256,
    );
    for budget in [maximum_context, 3_600, 2_800, 2_000, 1_200, 600, 1] {
        let selection = intelligence::select_context(
            &repository,
            objective,
            &eligible_paths,
            model,
            budget.min(maximum_context),
        );
        let context = match intelligence::render_context(&work, &repository, &selection) {
            Ok(value) => value,
            Err(error) => return failed(&mut view, error.code(), &mut on_update),
        };
        let prompt = format!(
            "OBJECTIVE\n{objective}\nTEST\n{}\n{planning_constraints}\nCONTEXT (READ-ONLY; AUTHORITATIVE INVENTORY RETAINED LOCALLY)\n{context}",
            test.label
        );
        if provider::request_wire_size(model, "plan", &prompt).is_ok() {
            planned = Some((selection, prompt));
            break;
        }
    }
    let Some((planning_selection, plan_prompt)) = planned else {
        return failed(&mut view, "PLAN_PROMPT_BUDGET", &mut on_update);
    };
    view.context = Some(planning_selection.clone());
    on_update(&view);
    publish(
        &mut view,
        "PLANNING",
        "AI is creating a task plan",
        30,
        &mut on_update,
    );
    let plan_generation = match provider_call("plan", &plan_prompt) {
        Ok(v) => v,
        Err(e) => {
            if cancelled(&mut view, &cancel, &mut on_update) {
                return view;
            }
            return failed(&mut view, provider_failure("plan", e), &mut on_update);
        }
    };
    log_inference(&mut view, "planning", &plan_generation, &mut on_update);
    if plan_generation.truncated {
        return failed(&mut view, "PLANNING_GENERATION_TRUNCATED", &mut on_update);
    }
    let authorized_targets = eligible_paths
        .iter()
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    let authorized_new_roots = new_source_roots
        .iter()
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    let validated = match validate_expanded_plan_in_scope(
        &plan_generation.response,
        &repository,
        &protected,
        &authorized_targets,
        &authorized_new_roots,
    ) {
        Ok(value) => value,
        Err(reason) => {
            log(&mut view,format!("Plan validation rejected the complete response: {}. Requesting one bounded automatic correction.",reason.code),&mut on_update);
            let correction_prompt=format!("OBJECTIVE\n{objective}\n{planning_constraints}\n\nPLAN CORRECTION\nThe previous complete plan was rejected for exactly this reason: {}.\nExact rejection evidence: {}.\nReturn a complete replacement plan under the identical machine-readable authorization and field contract above. Preserve all required implementation work, target only eligible paths, use each path once, use non-empty tasks, and make every dependency name an earlier task id. Repository import prerequisites are authoritative; do not reverse them. Never target immutable tests or read-only references. Output only the required JSON.",reason.code,reason.evidence);
            let corrected = match provider_call("plan", &correction_prompt) {
                Ok(value) => value,
                Err(error) => {
                    if cancelled(&mut view, &cancel, &mut on_update) {
                        return view;
                    }
                    return failed(&mut view, provider_failure("plan", error), &mut on_update);
                }
            };
            log_inference(&mut view, "planning correction", &corrected, &mut on_update);
            if corrected.truncated {
                return failed(&mut view, "PLANNING_CORRECTION_TRUNCATED", &mut on_update);
            }
            match validate_expanded_plan_in_scope(
                &corrected.response,
                &repository,
                &protected,
                &authorized_targets,
                &authorized_new_roots,
            ) {
                Ok(value) => value,
                Err(corrected_failure) => {
                    log(&mut view,format!("Corrected complete plan was rejected: {}. No implementation was authorized on model {}.",corrected_failure.code,corrected.model),&mut on_update);
                    if corrected.model == "synthetic" {
                        return failed(&mut view, corrected_failure.code, &mut on_update);
                    }
                    let recovery = match provider_call("feedback-invalid", &corrected.model) {
                        Ok(value) => value,
                        Err(_) => return failed(&mut view, corrected_failure.code, &mut on_update),
                    };
                    if recovery.model == corrected.model {
                        return failed(&mut view, corrected_failure.code, &mut on_update);
                    }
                    log(&mut view,format!("Semantic planning recovery escalated from {} to authorized fallback {}.",corrected.model,recovery.model),&mut on_update);
                    let fallback_prompt=format!("OBJECTIVE\n{objective}\n{planning_constraints}\n\nAUTHORIZED MODEL FALLBACK RECOVERY\nTwo complete plans from the previous model failed semantic validation. Latest reason: {}.\nExact rejection evidence: {}.\nReturn one complete replacement plan under the identical machine-readable authorization and field contract above. Its fully expanded repository and model dependency graph must be acyclic. Preserve every required source change; do not target tests or omit prerequisites. Output only the required JSON.",corrected_failure.code,corrected_failure.evidence);
                    let fallback = match provider_call("plan", &fallback_prompt) {
                        Ok(value) => value,
                        Err(error) => {
                            return failed(
                                &mut view,
                                provider_failure("plan", error),
                                &mut on_update,
                            )
                        }
                    };
                    log_inference(&mut view, "planning fallback", &fallback, &mut on_update);
                    if fallback.truncated {
                        return failed(&mut view, "PLANNING_FALLBACK_TRUNCATED", &mut on_update);
                    }
                    match validate_expanded_plan_in_scope(
                        &fallback.response,
                        &repository,
                        &protected,
                        &authorized_targets,
                        &authorized_new_roots,
                    ) {
                        Ok(value) => value,
                        Err(failure) => {
                            log(&mut view,format!("Fallback complete plan was rejected before acceptance: {}; {}.",failure.code,failure.evidence),&mut on_update);
                            return failed(&mut view, failure.code, &mut on_update);
                        }
                    }
                }
            }
        }
    };
    let plan = validated.plan;
    let tasks = validated.tasks;
    let mut durable_tasks = validated.durable_tasks;
    let scheduler = validated.scheduler;
    let batches = validated.batches;
    log(
        &mut view,
        format!(
            "Plan accepted with {} task(s) after complete validation: {}",
            plan.tasks.len(),
            plan.summary
        ),
        &mut on_update,
    );
    view.plan = Some(plan.clone());
    on_update(&view);
    if cancelled(&mut view, &cancel, &mut on_update) {
        return view;
    }
    let task_positions = autonomous::task_map(&durable_tasks);
    for (batch_index, batch) in batches.iter().enumerate() {
        for id in batch {
            if let Some(index) = task_positions.get(id) {
                durable_tasks[*index].batch = Some(batch_index as u16 + 1);
                durable_tasks[*index].status = autonomous::TaskStatus::Ready;
            }
        }
    }
    let mut durable_project = autonomous::DurableProject::new(
        &run_id,
        objective,
        source_manifest_sha256,
        &autonomous::test_manifest_id(&test.files),
        model,
        durable_tasks,
    );
    durable_project.source_path = source.to_string_lossy().into_owned();
    durable_project.status = autonomous::ProjectStatus::Ready;
    durable_project.current_role = Some(autonomous::AiRole::Architect);
    durable_project.inference = view.inference.clone();
    if let Err(code) = durable_project.bind_checkpoint_identity(checkpoints.baseline.clone()) {
        return failed(&mut view, code, &mut on_update);
    }
    if let Ok(active) = fs::read(run_root.join("active-run.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ActiveRun>(&bytes).ok())
        .ok_or(())
    {
        if active.run_id == run_id && active.model == model {
            durable_project.fallback_models = active.fallback_models;
            durable_project.escalation_authorized = active.allow_model_escalation;
        }
    }
    let durable_store = match autonomous::DurableStore::create(
        &run_root.join("project-state"),
        durable_project.clone(),
    ) {
        Ok(value) => value,
        Err(code) => return failed(&mut view, code, &mut on_update),
    };
    view.task_total = tasks.len();
    view.task_queue = durable_project.tasks.clone();
    view.batch_total = batches.len();
    view.current_role = Some(autonomous::AiRole::Architect);
    on_update(&view);
    log(&mut view,format!("Persistent queue created with {} task(s) in {} bounded batch(es); each edit remains one file.",tasks.len(),batches.len()),&mut on_update);
    let mut baseline_sources = std::collections::HashMap::new();
    for task in &tasks {
        match fs::read(work.join(&task.target)) {
            Ok(bytes) => {
                baseline_sources.insert(task.target.clone(), bytes);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return failed(&mut view, "WORKSPACE_READ_FAILED", &mut on_update),
        }
    }
    let mut candidate = baseline.clone();
    let mut observation = sequential::observe(&baseline);
    let mut taken_back = std::collections::HashMap::<String, String>::new();
    let mut repair_diagnostics =
        std::collections::HashMap::<String, Vec<sequential::FailureDiagnostic>>::new();
    let mut repaired_tasks = std::collections::HashSet::new();
    let mut dispatch_batch = 0usize;
    let mut replan_rounds = 0u8;
    loop {
        let dispatch = match scheduler.next_batch(&durable_project.tasks) {
            Ok(value) => value,
            Err(code) => return failed(&mut view, code, &mut on_update),
        };
        if dispatch.is_empty() {
            let retryable = durable_project.tasks.iter().any(|task| {
                task.status == autonomous::TaskStatus::Blocked && task.attempts < task.max_attempts
            });
            if retryable && replan_rounds < 1 {
                replan_rounds += 1;
                log(&mut view,"Replanning unresolved dependency work from the last verified checkpoints (bounded round 1 of 1).",&mut on_update);
                if let Err(code) =
                    transition_project(&durable_store, &mut durable_project, |project| {
                        project.status = autonomous::ProjectStatus::Ready;
                        project.active_task = None;
                        for task in &mut project.tasks {
                            if task.status == autonomous::TaskStatus::Blocked
                                && task.attempts < task.max_attempts
                            {
                                task.status = autonomous::TaskStatus::Ready;
                                task.outcome = Some(
                                    "Bounded dependency replan from verified checkpoint".into(),
                                );
                            }
                        }
                    })
                {
                    return failed(&mut view, code, &mut on_update);
                }
                view.task_queue = durable_project.tasks.clone();
                continue;
            }
            break;
        }
        dispatch_batch += 1;
        view.batch_index = dispatch_batch;
        log(
            &mut view,
            format!(
                "Starting scheduler-selected dependency-ready batch {} ({} task(s)).",
                dispatch_batch,
                dispatch.len()
            ),
            &mut on_update,
        );
        for task_id in dispatch {
            let Some(index) = tasks.iter().position(|task| task.id == task_id) else {
                return failed(&mut view, "TASK_QUEUE_CHANGED", &mut on_update);
            };
            let task = &tasks[index];
            if cancelled(&mut view, &cancel, &mut on_update) {
                return view;
            }
            if let Err(code) = safe_pause_boundary(
                &mut view,
                source,
                source_manifest_sha256,
                &work,
                &test,
                &pause,
                &paused,
                &cancel,
                &mut on_update,
            ) {
                if code == "CANCELLED" && cancelled(&mut view, &cancel, &mut on_update) {
                    return view;
                }
                return failed(&mut view, code, &mut on_update);
            }
            let batch_index = dispatch_batch;
            view.current_role = Some(autonomous::AiRole::Developer);
            if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
                project.status = autonomous::ProjectStatus::Implementing;
                project.current_role = Some(autonomous::AiRole::Developer);
                project.active_task = Some(task.id.clone());
                if let Some(record) = project.tasks.iter_mut().find(|item| item.id == task.id) {
                    record.status = autonomous::TaskStatus::Implementing;
                    record.attempts = record.attempts.saturating_add(1);
                }
            }) {
                return failed(&mut view, code, &mut on_update);
            }
            view.task_queue = durable_project.tasks.clone();
            view.current_task = Some(task.title.clone());
            view.task_index = index + 1;
            let progress = 40 + ((index * 35 / tasks.len().max(1)) as u8);
            publish(
                &mut view,
                "IMPLEMENTING",
                &format!(
                    "Batch {batch_index}, task {} of {}: {}",
                    index + 1,
                    tasks.len(),
                    task.title
                ),
                progress,
                &mut on_update,
            );
            let pre_task_checkpoint = match checkpoints.task(&work, "pre-task") {
                Ok(value) => value,
                Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
            };
            let current_bytes = match fs::read(work.join(&task.target)) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(_) => return failed(&mut view, "WORKSPACE_READ_FAILED", &mut on_update),
            };
            let current = match String::from_utf8(current_bytes.clone()) {
                Ok(value) => value,
                Err(_) => return failed(&mut view, "WORKSPACE_UTF8_REJECTED", &mut on_update),
            };
            let references = match sequential::read_references(&work, &task.dependencies) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            let symbols = repository
                .files
                .iter()
                .find(|file| file.path == task.target)
                .map(|file| file.symbols.clone())
                .unwrap_or_default();
            let assertions = match sequential::applicable_assertions(&work, &test.files, &symbols) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            let diagnostics = repair_diagnostics.remove(&task.id).unwrap_or_else(|| {
                sequential::relevant_diagnostics(&assertions, &observation, &candidate)
            });
            let prompt = match sequential::task_prompt(
                objective,
                task,
                index + 1,
                tasks.len(),
                &current,
                &references,
                &assertions,
                &diagnostics,
            ) {
                Ok(value) => value,
                Err(code) => return failed(&mut view, code, &mut on_update),
            };
            let prompt = match taken_back.get(&task.id) {
                Some(note) => sequential::taken_back_prompt(&prompt, note),
                None => prompt,
            };
            let generation = match provider_call("implement", &prompt) {
                Ok(value) => value,
                Err(error) => {
                    if cancelled(&mut view, &cancel, &mut on_update) {
                        return view;
                    }
                    return failed(
                        &mut view,
                        provider_failure("implement", error),
                        &mut on_update,
                    );
                }
            };
            log_inference(
                &mut view,
                &format!("implementation task {}", index + 1),
                &generation,
                &mut on_update,
            );
            if generation.truncated {
                return failed(
                    &mut view,
                    "IMPLEMENTATION_GENERATION_TRUNCATED",
                    &mut on_update,
                );
            }
            let mut validate = |edits: &provider::EditResponse| {
                sequential::validate_task_edit(
                    &work,
                    &task.target,
                    &current_bytes,
                    edits,
                    &protected,
                )
            };
            let edits = match parse_edits_with_correction(
                "implement",
                &prompt,
                &generation,
                &mut view,
                &mut provider_call,
                &mut validate,
                &mut on_update,
            ) {
                Ok(value) => value,
                Err(error) => {
                    if cancelled(&mut view, &cancel, &mut on_update) {
                        return view;
                    }
                    return failed(&mut view, error, &mut on_update);
                }
            };
            if let Err(code) =
                persist_inference(&durable_store, &mut durable_project, &view.inference)
            {
                return failed(&mut view, code, &mut on_update);
            }
            if let Err(error) =
                workspace::apply_changes_protected(&work, &edits.changes, &protected)
            {
                return failed(&mut view, error.code(), &mut on_update);
            }
            view.changed_files = match actual_changed_files(&work, &tasks, &baseline_sources) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error, &mut on_update),
            };
            log(
                &mut view,
                format!(
                    "Task {} of {} applied to {}: {}",
                    index + 1,
                    tasks.len(),
                    task.target,
                    edits.summary
                ),
                &mut on_update,
            );
            view.current_role = Some(autonomous::AiRole::Tester);
            if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
                project.status = autonomous::ProjectStatus::Testing;
                project.current_role = Some(autonomous::AiRole::Tester);
                if let Some(record) = project.tasks.iter_mut().find(|item| item.id == task.id) {
                    record.status = autonomous::TaskStatus::Testing;
                }
            }) {
                return failed(&mut view, code, &mut on_update);
            }
            view.task_queue = durable_project.tasks.clone();
            publish(
                &mut view,
                "TESTING",
                &format!("Checkpoint testing task {} of {}", index + 1, tasks.len()),
                progress.saturating_add(5),
                &mut on_update,
            );
            view.test_attempts = view.test_attempts.saturating_add(1);
            on_update(&view);
            let timeout = run_deadline
                .saturating_duration_since(Instant::now())
                .min(verification_attempt_timeout(&test));
            let tested = match verify_unchanged(
                &mut verify,
                &run_root,
                &work,
                &test,
                &source_probe,
                &cancel,
                timeout,
                view.test_attempts,
            ) {
                Ok(value) => value,
                Err(error) => {
                    if cancelled(&mut view, &cancel, &mut on_update) {
                        return view;
                    }
                    return failed(&mut view, error.code(), &mut on_update);
                }
            };
            if tested.cancelled || cancelled(&mut view, &cancel, &mut on_update) {
                return view;
            }
            if tested.timed_out {
                return failed(&mut view, "CANDIDATE_TEST_TIMEOUT", &mut on_update);
            }
            let tested_observation = sequential::observe(&tested);
            let improved = tested_observation.passed > observation.passed;
            if !tested.passed && !improved && generation.model != "synthetic" {
                view.inference.push(autonomous::InferenceRecord {
                    role: autonomous::AiRole::Tester,
                    model: generation.model.clone(),
                    duration_ms: 0,
                    tokens: 0,
                    tokens_per_second: 0.0,
                    outcome: "ineffective-test-result".into(),
                });
                if let Err(code) = provider_call("feedback-ineffective", &generation.model) {
                    return failed(&mut view, code, &mut on_update);
                }
            }
            if let Err(code) =
                persist_inference(&durable_store, &mut durable_project, &view.inference)
            {
                return failed(&mut view, code, &mut on_update);
            }
            if sequential::regressed(&observation, &tested_observation) {
                log(&mut view,format!("Task {} regressed passing behavior; restoring its pre-task checkpoint before a bounded retry.",index+1),&mut on_update);
                let changed = fs::read_to_string(work.join(&task.target)).unwrap_or_default();
                taken_back.insert(task.id.clone(), sequential::taken_back_note(&current, &changed, &tested_observation.failures));
                if let Err(error) = checkpoints.restore(&work, &pre_task_checkpoint) {
                    return failed_workspace(&mut view, &error, &mut on_update);
                }
                repair_diagnostics.insert(task.id.clone(), tested_observation.failures.clone());
                view.changed_files = match actual_changed_files(&work, &tasks, &baseline_sources) {
                    Ok(value) => value,
                    Err(error) => return failed(&mut view, error, &mut on_update),
                };
                view.test_attempts = view.test_attempts.saturating_add(1);
                let recovery_timeout = run_deadline
                    .saturating_duration_since(Instant::now())
                    .min(verification_attempt_timeout(&test));
                let recovered = match verify_unchanged(
                    &mut verify,
                    &run_root,
                    &work,
                    &test,
                    &source_probe,
                    &cancel,
                    recovery_timeout,
                    view.test_attempts,
                ) {
                    Ok(value) => value,
                    Err(error) => return failed(&mut view, error.code(), &mut on_update),
                };
                let recovered_observation = sequential::observe(&recovered);
                if recovered.timed_out
                    || sequential::regressed(&observation, &recovered_observation)
                {
                    return failed(&mut view, "CHECKPOINT_RECOVERY_FAILED", &mut on_update);
                }
                candidate = recovered;
                if let Err(code) =
                    transition_project(&durable_store, &mut durable_project, |project| {
                        project.status = autonomous::ProjectStatus::Blocked;
                        project.current_role = Some(autonomous::AiRole::Developer);
                        project.active_task = None;
                        if let Some(record) =
                            project.tasks.iter_mut().find(|item| item.id == task.id)
                        {
                            record.status = autonomous::TaskStatus::Blocked;
                            record.outcome =
                                Some("Regression rolled back; dependents remain blocked".into());
                            record.failures.push(autonomous::FailureRecord {
                                attempt: record.attempts,
                                code: "REGRESSION_ROLLED_BACK".into(),
                                evidence: durable_evidence(&tested),
                            });
                        }
                    })
                {
                    return failed(&mut view, code, &mut on_update);
                }
            } else {
                candidate = tested;
                observation = tested_observation;
                let scoped_complete = improved
                    || (!assertions.is_empty()
                        && assertions
                            .iter()
                            .all(|assertion| observation.passing_names.contains(&assertion.test)));
                let _ = fs::remove_dir_all(work.join(".dakzo-test-temp"));
                let task_checkpoint = match checkpoints.task(&work, &task.id) {
                    Ok(value) => value,
                    Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
                };
                let evidence = durable_evidence(&candidate);
                if let Err(code) = transition_project(
                    &durable_store,
                    &mut durable_project,
                    |project| {
                        project.status = autonomous::ProjectStatus::Ready;
                        project.current_role = Some(autonomous::AiRole::Tester);
                        project.active_task = None;
                        if let Some(record) =
                            project.tasks.iter_mut().find(|item| item.id == task.id)
                        {
                            record.status = if scoped_complete {
                                autonomous::TaskStatus::Completed
                            } else {
                                autonomous::TaskStatus::Checkpointed
                            };
                            record.checkpoint = Some(task_checkpoint);
                            record.evidence = Some(evidence);
                            record.outcome=Some(if scoped_complete{"Task-scoped immutable assertions verified"}else{"Regression-free intermediate checkpoint; task completion pending scoped evidence"}.into());
                        }
                    },
                ) {
                    return failed(&mut view, code, &mut on_update);
                }
            }
            view.task_queue = durable_project.tasks.clone();
        }
        if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
            project.completed_batches = project.completed_batches.saturating_add(1);
        }) {
            return failed(&mut view, code, &mut on_update);
        }
        view.task_queue = durable_project.tasks.clone();
        log(&mut view,format!("Scheduler batch {dispatch_batch} published with durable task checkpoints; continuing automatically."),&mut on_update);
    }
    let mut repaired = false;
    if !candidate.passed {
        log(
            &mut view,
            "Diagnosing failed candidate tests with compact structured diagnostics.",
            &mut on_update,
        );
        log(&mut view,"Sequential implementation left unresolved tests; starting bounded task-specific retries.",&mut on_update);
        for (index, task) in tasks.iter().enumerate() {
            if candidate.passed {
                break;
            }
            if repaired_tasks.contains(&task.id) || cancelled(&mut view, &cancel, &mut on_update) {
                if cancel.load(Ordering::Acquire) {
                    return view;
                }
                continue;
            }
            let symbols = repository
                .files
                .iter()
                .find(|file| file.path == task.target)
                .map(|file| file.symbols.clone())
                .unwrap_or_default();
            let assertions = match sequential::applicable_assertions(&work, &test.files, &symbols) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            let current_observation = sequential::observe(&candidate);
            let assertion_names = assertions
                .iter()
                .map(|item| item.test.as_str())
                .collect::<std::collections::HashSet<_>>();
            let mut diagnostics = repair_diagnostics.remove(&task.id).unwrap_or_else(|| {
                current_observation
                    .failures
                    .iter()
                    .filter(|failure| assertion_names.contains(failure.test.as_str()))
                    .cloned()
                    .collect()
            });
            if diagnostics.is_empty()
                && current_observation.failures.is_empty()
                && index + 1 == tasks.len()
            {
                diagnostics.push(sequential::FailureDiagnostic{test:"immutable suite remains red".into(),expected:format!("{} passing tests",candidate.evidence.tests),actual:format!("{} passing tests",candidate.evidence.passed),details:"Structured assertion details were unavailable; retrying the final dependency task.".into()})
            }
            if diagnostics.is_empty() {
                continue;
            }
            repaired_tasks.insert(task.id.clone());
            repaired = true;
            view.current_task = Some(task.title.clone());
            view.task_index = index + 1;
            if let Some(record) = durable_project.tasks.iter().find(|item| item.id == task.id) {
                if record.attempts >= record.max_attempts {
                    return failed(&mut view, "TASK_RETRY_BUDGET_EXHAUSTED", &mut on_update);
                }
            }
            if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
                project.status = autonomous::ProjectStatus::Repairing;
                project.current_role = Some(autonomous::AiRole::Developer);
                project.active_task = Some(task.id.clone());
                if let Some(record) = project.tasks.iter_mut().find(|item| item.id == task.id) {
                    record.status = autonomous::TaskStatus::Repairing;
                    record.attempts = record.attempts.saturating_add(1);
                }
            }) {
                return failed(&mut view, code, &mut on_update);
            }
            view.task_queue = durable_project.tasks.clone();
            view.current_role = Some(autonomous::AiRole::Developer);
            publish(
                &mut view,
                "REPAIRING",
                &format!(
                    "Retrying task {} of {}: {}",
                    index + 1,
                    tasks.len(),
                    task.title
                ),
                82 + ((index * 10 / tasks.len().max(1)) as u8),
                &mut on_update,
            );
            let pre_repair_checkpoint = match checkpoints.task(&work, "pre-repair") {
                Ok(value) => value,
                Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
            };
            let current_bytes = match fs::read(work.join(&task.target)) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(_) => return failed(&mut view, "WORKSPACE_READ_FAILED", &mut on_update),
            };
            let current = match String::from_utf8(current_bytes.clone()) {
                Ok(value) => value,
                Err(_) => return failed(&mut view, "WORKSPACE_UTF8_REJECTED", &mut on_update),
            };
            let references = match sequential::read_references(&work, &task.dependencies) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            let prompt = match sequential::task_prompt(
                objective,
                task,
                index + 1,
                tasks.len(),
                &current,
                &references,
                &assertions,
                &diagnostics,
            ) {
                Ok(value) => value,
                Err(code) => return failed(&mut view, code, &mut on_update),
            };
            let prompt = match taken_back.get(&task.id) {
                Some(note) => sequential::taken_back_prompt(&prompt, note),
                None => prompt,
            };
            let generation = match provider_call("repair", &prompt) {
                Ok(value) => value,
                Err(error) => {
                    return failed(&mut view, provider_failure("repair", error), &mut on_update)
                }
            };
            log_inference(
                &mut view,
                &format!("repair task {}", index + 1),
                &generation,
                &mut on_update,
            );
            if generation.truncated {
                return failed(&mut view, "REPAIR_GENERATION_TRUNCATED", &mut on_update);
            }
            let mut validate = |edits: &provider::EditResponse| {
                sequential::validate_task_edit(
                    &work,
                    &task.target,
                    &current_bytes,
                    edits,
                    &protected,
                )
            };
            let edits = match parse_edits_with_correction(
                "repair",
                &prompt,
                &generation,
                &mut view,
                &mut provider_call,
                &mut validate,
                &mut on_update,
            ) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error, &mut on_update),
            };
            if let Err(code) =
                persist_inference(&durable_store, &mut durable_project, &view.inference)
            {
                return failed(&mut view, code, &mut on_update);
            }
            if let Err(error) =
                workspace::apply_changes_protected(&work, &edits.changes, &protected)
            {
                return failed(&mut view, error.code(), &mut on_update);
            }
            view.changed_files = match actual_changed_files(&work, &tasks, &baseline_sources) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error, &mut on_update),
            };
            publish(
                &mut view,
                "VERIFYING",
                &format!("Testing retry for task {} of {}", index + 1, tasks.len()),
                94,
                &mut on_update,
            );
            view.test_attempts = view.test_attempts.saturating_add(1);
            on_update(&view);
            let timeout = run_deadline
                .saturating_duration_since(Instant::now())
                .min(verification_attempt_timeout(&test));
            let tested = match verify_unchanged(
                &mut verify,
                &run_root,
                &work,
                &test,
                &source_probe,
                &cancel,
                timeout,
                view.test_attempts,
            ) {
                Ok(value) => value,
                Err(error) => return failed(&mut view, error.code(), &mut on_update),
            };
            if tested.cancelled || cancelled(&mut view, &cancel, &mut on_update) {
                return view;
            }
            if tested.timed_out {
                return failed(&mut view, "REPAIR_TEST_TIMEOUT", &mut on_update);
            }
            let tested_observation = sequential::observe(&tested);
            if sequential::regressed(&observation, &tested_observation) {
                if let Err(error) = checkpoints.restore(&work, &pre_repair_checkpoint) {
                    return failed_workspace(&mut view, &error, &mut on_update);
                }
                view.changed_files = match actual_changed_files(&work, &tasks, &baseline_sources) {
                    Ok(value) => value,
                    Err(error) => return failed(&mut view, error, &mut on_update),
                };
                view.test_attempts = view.test_attempts.saturating_add(1);
                let recovery_timeout = run_deadline
                    .saturating_duration_since(Instant::now())
                    .min(verification_attempt_timeout(&test));
                let recovered = match verify_unchanged(
                    &mut verify,
                    &run_root,
                    &work,
                    &test,
                    &source_probe,
                    &cancel,
                    recovery_timeout,
                    view.test_attempts,
                ) {
                    Ok(value) => value,
                    Err(error) => return failed(&mut view, error.code(), &mut on_update),
                };
                let recovered_observation = sequential::observe(&recovered);
                if recovered.cancelled || cancelled(&mut view, &cancel, &mut on_update) {
                    return view;
                }
                if recovered.timed_out
                    || sequential::regressed(&observation, &recovered_observation)
                {
                    return failed(&mut view, "CHECKPOINT_RECOVERY_FAILED", &mut on_update);
                }
                candidate = recovered;
                observation = recovered_observation;
                let evidence = durable_evidence(&tested);
                if let Err(code) =
                    transition_project(&durable_store, &mut durable_project, |project| {
                        project.status = autonomous::ProjectStatus::Blocked;
                        project
                            .blockers
                            .push(format!("{} exhausted regression-free repair", task.id));
                        if let Some(record) =
                            project.tasks.iter_mut().find(|item| item.id == task.id)
                        {
                            record.status = autonomous::TaskStatus::Blocked;
                            record.failures.push(autonomous::FailureRecord {
                                attempt: record.attempts,
                                code: "REPAIR_REGRESSION_ROLLED_BACK".into(),
                                evidence,
                            });
                        }
                    })
                {
                    return failed(&mut view, code, &mut on_update);
                }
                log(&mut view,format!("Retry for task {} regressed passing behavior; its checkpoint was restored and reverified.",index+1),&mut on_update);
            } else {
                candidate = tested;
                observation = tested_observation;
                let _ = fs::remove_dir_all(work.join(".dakzo-test-temp"));
                let task_checkpoint = match checkpoints.task(&work, &task.id) {
                    Ok(value) => value,
                    Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
                };
                let evidence = durable_evidence(&candidate);
                if let Err(code) =
                    transition_project(&durable_store, &mut durable_project, |project| {
                        project.status = autonomous::ProjectStatus::Ready;
                        project.active_task = None;
                        if let Some(record) =
                            project.tasks.iter_mut().find(|item| item.id == task.id)
                        {
                            record.status = autonomous::TaskStatus::Completed;
                            record.checkpoint = Some(task_checkpoint);
                            record.evidence = Some(evidence);
                            record.outcome = Some("Repair verified without regression".into());
                        }
                    })
                {
                    return failed(&mut view, code, &mut on_update);
                }
                log(
                    &mut view,
                    format!(
                        "Applied bounded retry for task {}: {}",
                        index + 1,
                        edits.summary
                    ),
                    &mut on_update,
                );
            }
            view.task_queue = durable_project.tasks.clone();
        }
    }
    if !candidate.passed {
        log(&mut view, test_excerpt(&candidate.output), &mut on_update);
        return failed(&mut view, "TESTS_FAILED_AFTER_REPAIR", &mut on_update);
    }
    if !candidate_evidence_covers_baseline(&baseline.evidence, &candidate.evidence) {
        return failed(&mut view, "TEST_EVIDENCE_MISMATCH", &mut on_update);
    }
    let final_observation = sequential::observe(&candidate);
    let mut scoped_completed = Vec::new();
    for record in &durable_project.tasks {
        if record.status != autonomous::TaskStatus::Checkpointed {
            continue;
        }
        let Some(task) = tasks.iter().find(|task| task.id == record.id) else {
            return failed(&mut view, "TASK_QUEUE_CHANGED", &mut on_update);
        };
        let symbols = repository
            .files
            .iter()
            .find(|file| file.path == task.target)
            .map(|file| file.symbols.clone())
            .unwrap_or_default();
        let assertions = match sequential::applicable_assertions(&work, &test.files, &symbols) {
            Ok(value) => value,
            Err(error) => return failed(&mut view, error.code(), &mut on_update),
        };
        if !assertions.is_empty()
            && (final_observation.passing_names.is_empty()
                || assertions
                    .iter()
                    .all(|assertion| final_observation.passing_names.contains(&assertion.test)))
        {
            scoped_completed.push(record.id.clone());
        }
    }
    if !scoped_completed.is_empty() {
        if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
            for record in &mut project.tasks {
                if scoped_completed.contains(&record.id) {
                    record.status = autonomous::TaskStatus::Completed;
                    record.outcome = Some(
                        "Task-scoped immutable assertions verified at final checkpoint".into(),
                    );
                }
            }
        }) {
            return failed(&mut view, code, &mut on_update);
        }
        view.task_queue = durable_project.tasks.clone();
    }
    if let Err(code) = safe_pause_boundary(
        &mut view,
        source,
        source_manifest_sha256,
        &work,
        &test,
        &pause,
        &paused,
        &cancel,
        &mut on_update,
    ) {
        if code == "CANCELLED" && cancelled(&mut view, &cancel, &mut on_update) {
            return view;
        }
        return failed(&mut view, code, &mut on_update);
    }
    view.current_role = Some(autonomous::AiRole::Reviewer);
    publish(
        &mut view,
        "REVIEWING",
        "Reviewer is inspecting verified diffs and security evidence",
        97,
        &mut on_update,
    );
    if !workspace::verify_test_files(&work, &test.files).unwrap_or(false) {
        return failed(&mut view, "TEST_MANIFEST_CHANGED", &mut on_update);
    }
    let source_verified =
        workspace::verify_source_manifest(source, source_manifest_sha256).unwrap_or(false);
    if !source_verified {
        return failed(&mut view, "ORIGINAL_PROJECT_CHANGED", &mut on_update);
    }
    let mut verified_candidate_manifest = match workspace::verification_manifest(&work) {
        Ok(value) => value,
        Err(e) => return failed(&mut view, e.code(), &mut on_update),
    };
    let _ = fs::remove_dir_all(work.join(".dakzo-test-temp"));
    let mut candidate_checkpoint = match checkpoints.candidate(&work) {
        Ok(v) => v,
        Err(e) => return failed_workspace(&mut view, &e, &mut on_update),
    };
    if workspace::verification_manifest(&work).ok().as_deref()
        != Some(verified_candidate_manifest.as_str())
    {
        return failed(
            &mut view,
            "WORKSPACE_CHANGED_DURING_CHECKPOINT",
            &mut on_update,
        );
    }
    view.candidate_checkpoint = Some(candidate_checkpoint.commit.clone());
    view.diff = Some(candidate_checkpoint.diff.clone());
    view.rollback_available = true;
    let mut approved_reviews = Vec::new();
    if tasks.len() > autonomous::MAX_BATCH_FILES {
        let mut review_repair_used = false;
        'coverage: loop {
            approved_reviews.clear();
            let contexts = match review_contexts(
                objective,
                &view.changed_files,
                &candidate_checkpoint.diff,
                &test,
                &candidate,
            ) {
                Ok(value) => value,
                Err(code) => return failed(&mut view, code, &mut on_update),
            };
            let coverage_total = contexts.len();
            for (coverage_index, context) in contexts.into_iter().enumerate() {
                let generation = match provider_call("review", &context.prompt) {
                    Ok(value) => value,
                    Err(error) => {
                        return failed(&mut view, provider_failure("review", error), &mut on_update)
                    }
                };
                log_inference(
                    &mut view,
                    &format!(
                        "review coverage {}/{} {}",
                        coverage_index + 1,
                        coverage_total,
                        context.scope
                    ),
                    &generation,
                    &mut on_update,
                );
                if let Err(code) =
                    persist_inference(&durable_store, &mut durable_project, &view.inference)
                {
                    return failed(&mut view, code, &mut on_update);
                }
                let mut review = match provider::parse_review(&generation.response) {
                    Ok(value) => value,
                    Err(code) => return failed(&mut view, code, &mut on_update),
                };
                review.summary = format!(
                    "coverage {}/{} [{}]: {}",
                    coverage_index + 1,
                    coverage_total,
                    context.scope,
                    review.summary
                );
                log(
                    &mut view,
                    format!("Reviewer outcome: {}", review.summary),
                    &mut on_update,
                );
                if !review.approved || !review.defects.is_empty() {
                    let evidence = durable_evidence(&candidate);
                    let blockers = match persist_review_rejection(
                        &durable_store,
                        &mut durable_project,
                        &review,
                        &candidate_checkpoint.commit,
                        &evidence,
                        context.complete,
                    ) {
                        Ok(value) => value,
                        Err(code) => return failed(&mut view, code, &mut on_update),
                    };
                    view.blockers = blockers;
                    view.task_queue = durable_project.tasks.clone();
                    if review_repair_used {
                        return failed(&mut view, "REVIEW_DEFECTS_IDENTIFIED", &mut on_update);
                    }
                    let Some(task) = tasks.iter().find(|task| task.target == context.scope) else {
                        return failed(
                            &mut view,
                            "REVIEW_DEFECT_TARGET_UNRESOLVED",
                            &mut on_update,
                        );
                    };
                    let current_bytes = match fs::read(work.join(&task.target)) {
                        Ok(value) => value,
                        Err(_) => {
                            return failed(&mut view, "WORKSPACE_READ_FAILED", &mut on_update)
                        }
                    };
                    let current = match String::from_utf8(current_bytes.clone()) {
                        Ok(value) => value,
                        Err(_) => {
                            return failed(&mut view, "WORKSPACE_UTF8_REJECTED", &mut on_update)
                        }
                    };
                    let references = match sequential::read_references(&work, &task.dependencies) {
                        Ok(value) => value,
                        Err(error) => return failed(&mut view, error.code(), &mut on_update),
                    };
                    let review_objective = format!(
                        "{}\nConfirmed independent review finding for {}: {}",
                        objective,
                        task.target,
                        bounded_utf8(&review.defects.join("; "), 600)
                    );
                    let repair_prompt = match sequential::task_prompt(
                        &review_objective,
                        task,
                        1,
                        1,
                        &current,
                        &references,
                        &[],
                        &[],
                    ) {
                        Ok(value) => value,
                        Err(code) => return failed(&mut view, code, &mut on_update),
                    };
                    let repair_generation = match provider_call("repair", &repair_prompt) {
                        Ok(value) => value,
                        Err(error) => {
                            return failed(
                                &mut view,
                                provider_failure("repair", error),
                                &mut on_update,
                            )
                        }
                    };
                    log_inference(
                        &mut view,
                        "review finding targeted repair",
                        &repair_generation,
                        &mut on_update,
                    );
                    let mut validate = |edits: &provider::EditResponse| {
                        sequential::validate_task_edit(
                            &work,
                            &task.target,
                            &current_bytes,
                            edits,
                            &protected,
                        )
                    };
                    let edits = match parse_edits_with_correction(
                        "repair",
                        &repair_prompt,
                        &repair_generation,
                        &mut view,
                        &mut provider_call,
                        &mut validate,
                        &mut on_update,
                    ) {
                        Ok(value) => value,
                        Err(code) => return failed(&mut view, code, &mut on_update),
                    };
                    if let Err(error) =
                        workspace::apply_changes_protected(&work, &edits.changes, &protected)
                    {
                        return failed(&mut view, error.code(), &mut on_update);
                    }
                    view.test_attempts = view.test_attempts.saturating_add(1);
                    let tested = match verify_unchanged(
                        &mut verify,
                        &run_root,
                        &work,
                        &test,
                        &source_probe,
                        &cancel,
                        run_deadline
                            .saturating_duration_since(Instant::now())
                            .min(verification_attempt_timeout(&test)),
                        view.test_attempts,
                    ) {
                        Ok(value) => value,
                        Err(error) => return failed(&mut view, error.code(), &mut on_update),
                    };
                    if !tested.passed {
                        return failed(&mut view, "REVIEW_REPAIR_TESTS_FAILED", &mut on_update);
                    }
                    candidate = tested;
                    let _ = fs::remove_dir_all(work.join(".dakzo-test-temp"));
                    verified_candidate_manifest = match workspace::verification_manifest(&work) {
                        Ok(value) => value,
                        Err(error) => return failed(&mut view, error.code(), &mut on_update),
                    };
                    candidate_checkpoint = match checkpoints.candidate(&work) {
                        Ok(value) => value,
                        Err(error) => return failed_workspace(&mut view, &error, &mut on_update),
                    };
                    view.candidate_checkpoint = Some(candidate_checkpoint.commit.clone());
                    view.diff = Some(candidate_checkpoint.diff.clone());
                    view.changed_files =
                        match actual_changed_files(&work, &tasks, &baseline_sources) {
                            Ok(value) => value,
                            Err(code) => return failed(&mut view, code, &mut on_update),
                        };
                    review_repair_used = true;
                    continue 'coverage;
                }
                approved_reviews.push((review, true));
            }
            if review_repair_used {
                repaired = true
            }
            break 'coverage;
        }
    }
    if workspace::verification_manifest(&work).ok().as_deref()
        != Some(verified_candidate_manifest.as_str())
        || !workspace::verify_test_files(&work, &test.files).unwrap_or(false)
        || checkpoints.head(&work).ok().as_deref() != Some(candidate_checkpoint.commit.as_str())
    {
        return failed(&mut view, "CANDIDATE_CHANGED_DURING_REVIEW", &mut on_update);
    }
    if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
        for (review, complete) in &approved_reviews {
            record_review_approval(
                project,
                review,
                &candidate_checkpoint.commit,
                &durable_evidence(&candidate),
                *complete,
            )
        }
        project.status = autonomous::ProjectStatus::Reviewing;
        project.current_role = Some(autonomous::AiRole::Reviewer);
        project.active_task = None;
    }) {
        return failed(&mut view, code, &mut on_update);
    }
    let current_test_manifest = autonomous::test_manifest_id(&test.files);
    if let Err(code) = autonomous::validate_final_evidence(
        &durable_project,
        source_manifest_sha256,
        &current_test_manifest,
        true,
    ) {
        return failed(&mut view, code, &mut on_update);
    }
    view.candidate_checkpoint = Some(candidate_checkpoint.commit.clone());
    view.diff = Some(candidate_checkpoint.diff.clone());
    view.rollback_available = true;
    let report=format!("Independently verified {} immutable test(s): baseline red ({} failed), candidate green ({} passed){}; rootless Podman/WSL 2 containment and cleanup evidence verified independently for baseline and candidate; original project manifest unchanged; local checkpoints {} -> {}. {} file(s) changed by actual content diff: {}. Run: {}.",
        candidate.evidence.tests,baseline.evidence.failed,candidate.evidence.passed,if repaired{" after bounded task-specific repair attempts"}else{""},checkpoints.baseline,candidate_checkpoint.commit,view.changed_files.len(),view.changed_files.join(", "),run_id);
    let completion = CompletionEvidence {
        baseline: baseline.evidence.clone(),
        candidate: candidate.evidence.clone(),
        baseline_isolation: baseline.isolation.clone(),
        candidate_isolation: candidate.isolation.clone(),
        tests_immutable: true,
        source_manifest_verified: source_verified,
        baseline_checkpoint: checkpoints.baseline.clone(),
        candidate_checkpoint: candidate_checkpoint.commit.clone(),
        diff_sha256: candidate_checkpoint.diff_sha256.clone(),
        rollback_verified: false,
    };
    if fs::create_dir_all(&run_root).is_err() {
        return failed(&mut view, "REPORT_WRITE_FAILED", &mut on_update);
    }
    if cancel.load(Ordering::Acquire) || !admit() {
        apply_cancellation_priority(&mut view,true);
        return view;
    }
    let report_value = serde_json::json!({"schema":1,"run_id":run_id,"objective":objective,"model":model,"status":"COMPLETED","source_project":source,
        "workspace":work,"plan":plan,"execution_tasks":tasks,"changed_files":view.changed_files,"test_attempts":view.test_attempts,"source_untouched":source_verified,
        "baseline_checkpoint":checkpoints.baseline,"candidate_checkpoint":candidate_checkpoint.commit,"diff_sha256":candidate_checkpoint.diff_sha256,
        "verification":completion,"reviews":durable_project.reviews,"summary":report});
    let bytes = match serde_json::to_vec_pretty(&report_value) {
        Ok(v) => v,
        Err(_) => return failed(&mut view, "REPORT_WRITE_FAILED", &mut on_update),
    };
    let report_path = run_root.join("completion-report.json");
    if fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&report_path)
        .and_then(|mut file| {
            use std::io::Write;
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .is_err()
    {
        return failed(&mut view, "REPORT_WRITE_FAILED", &mut on_update);
    }
    use sha2::{Digest, Sha256};
    let report_digest = format!("{:x}", Sha256::digest(&bytes));
    if let Err(code) = transition_project(&durable_store, &mut durable_project, |project| {
        project.status = autonomous::ProjectStatus::Completed;
        project.final_evidence_valid = true;
        project.final_evidence_digest = Some(report_digest);
        project.blockers.clear();
    }) {
        return failed(&mut view, code, &mut on_update);
    }
    view.task_queue = durable_project.tasks.clone();
    view.blockers = durable_project.blockers.clone();
    view.evidence = Some(completion);
    view.report = Some(report);
    publish(
        &mut view,
        "COMPLETED",
        "Implementation independently verified",
        100,
        &mut on_update,
    );
    log(
        &mut view,
        "Completion evidence persisted; original project manifest was independently rechecked.",
        &mut on_update,
    );
    view
}

#[cfg(test)]
fn run_workflow_for_test<P>(
    source: &Path,
    runs: &Path,
    objective: &str,
    model: &str,
    cancel: Arc<AtomicBool>,
    provider: P,
) -> DevelopmentView
where
    P: FnMut(&str, &str) -> Result<String, &'static str>,
{
    workflow_with_admission(&mut ||true,source,runs,objective,model,cancel,provider)
}
#[cfg(test)]
fn workflow_with_admission<P>(admit:&mut dyn FnMut()->bool,
    source: &Path,
    runs: &Path,
    objective: &str,
    model: &str,
    cancel: Arc<AtomicBool>,
    provider: P,
) -> DevelopmentView
where
    P: FnMut(&str, &str) -> Result<String, &'static str>,
{
    let inspection = workspace::inspect_project(source).unwrap();
    let mut provider = provider;
    run_workflow(admit,
        source,
        runs,
        objective,
        model,
        inspection.test,
        &inspection.source_manifest_sha256,
        Uuid::new_v4().to_string(),
        None,
        false,
        WORKFLOW_TIMEOUT,
        cancel,
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
        move |kind, prompt| provider(kind, prompt).map(provider::Generation::synthetic),
        |_, work, test, _, cancel, timeout, _| {
            workspace::run_test(work, test, cancel, Instant::now() + timeout)
        },
        |_| {},
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn stop_persists_while_32_controller_calls_are_blocked(){
        let t=Temp::new();
        let root=t.path().join("runs");
        let dev=Arc::new(DevelopmentController::new(root.clone()));
        let cancel=Arc::new(AtomicBool::new(false));
        dev.register_stop(&cancel).unwrap();
        let controller=Arc::new(crate::Controller{
            client:std::sync::Mutex::new(None),startup:crate::StartupStatus::ready()
        });
        let held=controller.client.lock().unwrap();
        let (tx,rx)=std::sync::mpsc::channel();
        let mut workers=Vec::new();
        for _ in 0..32 {
            let c=controller.clone();
            let ready=tx.clone();
            workers.push(std::thread::spawn(move||{
                assert!(c.client.try_lock().is_err());
                ready.send(()).unwrap();
                let _=c.call(crate::Request::Status{});
            }));
        }
        for _ in 0..32 {rx.recv_timeout(Duration::from_secs(10)).unwrap();}
        let c=controller.clone();
        let run=dev.clone();
        let id=Uuid::new_v4().to_string();
        let expected=id.clone();
        let start=Instant::now();
        let writer=std::thread::Builder::new().name("dakzo-stop".into()).spawn(move||{
            crate::attempt_stop(&c,&run,&id).0
        }).unwrap();
        while (!cancel.load(Ordering::Acquire)||super::marker_id(&root)!=expected)
            && start.elapsed()<Duration::from_secs(3){
            std::thread::sleep(Duration::from_millis(1));
        }
        let observed=cancel.load(Ordering::Acquire)&&super::marker_id(&root)==expected;
        drop(held);
        assert!(writer.join().unwrap());
        for worker in workers {worker.join().unwrap();}
        assert!(observed);
    }

    #[test]
    fn controller_loss_fences_admission_and_preserves_stop_priority() {
        let t = Temp::new();
        let dev = DevelopmentController::new(t.path().to_owned());
        let permit = dev.gate.admit(t.path()).unwrap();
        dev.controller_lost();
        assert_eq!(dev.gate.failure("FAILED").code, "ADMITTED_BEFORE_CONTROLLER_LOSS_OUTCOME_UNCERTAIN");
        drop(permit);
        assert_eq!(dev.gate.admit(t.path()).err().unwrap().code, "CONTROLLER_LOST");
        assert!(dev.register_stop(&Arc::new(AtomicBool::new(false))).is_err());
        assert!(!super::stop_marker_present(t.path()));
        dev.emergency_signal();
        assert_eq!(dev.gate.admit(t.path()).err().unwrap().code, "EMERGENCY_STOP_LATCHED");
    }

    #[test]
    fn stale_journal_cancels_and_late_poll_cannot_restore_admission() {
        for case in 0..4 {
            let t = Temp::new();
            let dev = DevelopmentController::new(t.path().to_owned());
            let mut db = rusqlite::Connection::open_in_memory().unwrap();
            crate::init(&mut db).unwrap();
            let mut good = crate::supervisor::status(&db).unwrap();
            good.stop_generation = 7;
            dev.observe_journal(Some(&good));
            let cancel = Arc::new(AtomicBool::new(false));
            dev.register_stop(&cancel).unwrap();
            let mut bad = crate::supervisor::status(&db).unwrap();
            bad.stop_generation = 7;
            match case {
                0 => bad.stop_generation = 6,
                1 => bad.unresolved_operations = 1,
                2 => bad.dispatch_allowed = true,
                _ => {}
            }
            dev.observe_journal(if case == 3 { None } else { Some(&bad) });
            dev.observe_journal(Some(&good));
            assert!(cancel.load(Ordering::Acquire));
            assert_eq!(dev.check_stop().unwrap_err().code, "CONTROLLER_LOST");
            assert!(dev.gate.admit(t.path()).is_err());
        }
    }

    #[test]
    fn lost_controller_cancels_without_emergency_and_requires_restart(){
        let t=Temp::new();
        let dev=DevelopmentController::new(t.path().to_owned());
        let cancel=Arc::new(AtomicBool::new(false));
        dev.register_stop(&cancel).unwrap();
        let _lock=dev.desktop_lock().unwrap();
        assert!(dev.desktop_lock().is_none());
        drop(_lock);
        let _reacquired=dev.desktop_lock().expect("desktop reservation released");
        dev.controller_lost();
        assert!(cancel.load(Ordering::Acquire));
        assert!(!super::stop_marker_present(t.path()));
        assert_eq!(dev.check_stop().unwrap_err().code,"CONTROLLER_LOST");
    }

    #[test]
    fn malformed_or_empty_marker_survives_replay() {
        for bytes in [b"".as_slice(),b"{broken".as_slice()] {
            let t=Temp::new();
            let marker=t.path().join("emergency-stop.latch");
            fs::write(&marker,bytes).unwrap();
            let mut db=rusqlite::Connection::open_in_memory().unwrap();
            crate::init(&mut db).unwrap();
            for _ in 0..10 {
                let dev=DevelopmentController::new(t.path().to_owned());
                assert!(dev.check_stop().is_err());
                dev.persist_stop().unwrap();
                assert_eq!(fs::read(&marker).unwrap(),bytes);
                assert_eq!(crate::supervisor::stop_incident(&mut db,&super::marker_id(t.path())).unwrap().stop_generation,1);
            }
        }
    }
    #[test]
    fn missing_controller_never_grants_development() {
        let t=Temp::new();
        let dev=DevelopmentController::pending(t.path().to_owned());
        dev.observe_journal(None);
        assert_eq!(dev.status().error.as_deref(),Some("RECOVERY_BLOCKED"));
        assert_eq!(dev.prepare("unused".into()).unwrap_err().code,"RECOVERY_BLOCKED");
        fs::write(t.path().join("emergency-stop.latch"),b"").unwrap();
        assert_eq!(dev.status().error.as_deref(),Some("EMERGENCY_STOP_LATCHED"));
    }

    #[test]
    fn journal_restores_lost_or_unwritten_marker() {
        for lost in [true,false] {
            let t=Temp::new();
            let base=t.path().join("runs");
            let mut db=rusqlite::Connection::open_in_memory().unwrap();
            crate::init(&mut db).unwrap();
            let dev=DevelopmentController::pending(base.clone());
            assert!(dev.prepare("unused".into()).is_err());
            let id=Uuid::new_v4().to_string();
            if lost {
                dev.persist_incident(&id).unwrap();
                fs::remove_file(base.join("emergency-stop.latch")).unwrap();
            }
            crate::supervisor::stop_incident(&mut db,&id).unwrap();
            let reopened=DevelopmentController::pending(base.clone());
            reopened.observe_journal(Some(&crate::supervisor::recover_startup(&mut db).unwrap()));
            assert_eq!(super::marker_id(&base),id);
            assert_eq!(reopened.prepare("unused".into()).unwrap_err().code,"EMERGENCY_STOP_LATCHED");
        }
    }

    fn probe_start(t:&Temp)->(DevelopmentController,PathBuf,Arc<AtomicBool>,std::sync::mpsc::Receiver<()>,Arc<AtomicBool>){
        let source=t.path().join("source");node_fixture(&source,42);
        let runs=t.path().join("runs");
        let c=DevelopmentController::new(runs.clone());
        let p=c.prepare(source.to_string_lossy().into_owned()).unwrap();
        let request=StartRequest{api_version:1,authorization_token:p.authorization_token,objective:"Make answer return 42".into(),model:"synthetic:3b".into(),fallback_models:Vec::new(),allow_model_escalation:false,project_budget_seconds:None,recovery_run_id:None};
        let (tx,rx)=std::sync::mpsc::sync_channel(1);let release=Arc::new(AtomicBool::new(false));let r=release.clone();let saw=Arc::new(AtomicBool::new(false));let s2=saw.clone();let calls=AtomicUsize::new(0);
        c.start_with(request,Arc::new(move|_,_,cancel|{let call=calls.fetch_add(1,Ordering::SeqCst);
            if call==1{let _=tx.send(());while !r.load(Ordering::Acquire){if cancel.load(Ordering::Acquire){s2.store(true,Ordering::Release);return Err("CANCELLED")}std::thread::sleep(Duration::from_millis(5));}}
            Ok(match call{0=>r#"{"summary":"fix","tasks":[{"id":"app","title":"fix","files":["app.js"],"dependencies":[] }]}"#.into(),
              1=>r#"{"summary":"fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),_=>panic!("extra")})})).unwrap();
        (c,runs,release,rx,saw)
    }

    #[test]
    fn outside_marker_cancels_without_status_lock() {
        for poll in [false,true] {
            for _ in 0..20 {
                let t=Temp::new();
                let (c,runs,release,rx,saw)=probe_start(&t);
                rx.recv_timeout(Duration::from_secs(10)).unwrap();
                let start=Instant::now();
                fs::write(runs.join("emergency-stop.latch"),b"").unwrap();
                while !saw.load(Ordering::Acquire) && start.elapsed()<Duration::from_millis(500) {
                    if poll {let _=c.status();}
                    std::thread::sleep(Duration::from_millis(2));
                }
                release.store(true,Ordering::Release);
                assert!(saw.load(Ordering::Acquire)&&start.elapsed()<Duration::from_millis(500));
                while c.state.lock().unwrap().active_run.is_some() {
                    assert!(start.elapsed()<Duration::from_secs(20));
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert_eq!(c.state.lock().unwrap().view.status,"CANCELLED");
            }
        }
    }

    #[test]
    fn probe_stop_during_export(){
        let t=Temp::new();let runs=t.path().join("runs");let run_id=Uuid::new_v4().to_string();let run_root=runs.join(&run_id);let work=run_root.join("workspace");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("package.json"),"{\"type\":\"module\"}\n").unwrap();fs::write(work.join("app.js"),"export const answer = 41;\n").unwrap();fs::write(work.join("app.test.js"),"test('answer',()=>{});\n").unwrap();
        for i in 0..600{fs::write(work.join(format!("m{i}.js")),format!("export const v={i};\n")).unwrap();}
        let points=checkpoint::Checkpoints::create(&work,&run_root).unwrap();fs::write(work.join("app.js"),"export const answer = 42;\n").unwrap();
        let candidate=points.candidate(&work).unwrap();let c=DevelopmentController::new(runs.clone());
        {let mut state=c.state.lock().unwrap();state.view=super::DevelopmentView{status:"COMPLETED".into(),phase:"verified".into(),run_id:Some(run_id.clone()),workspace_path:Some(work.to_string_lossy().into_owned()),project_path:Some(t.path().join("source").to_string_lossy().into_owned()),candidate_checkpoint:Some(candidate.commit.clone()),diff:Some(candidate.diff.clone()),
          evidence:Some(super::CompletionEvidence{baseline:verified_result(false).evidence,candidate:workspace::TestEvidence{tests:1,passed:1,failed:0,skipped:0,todo:0,cancelled:0,exit_code:0},baseline_isolation:verified_result(false).isolation,candidate_isolation:verified_result(true).isolation,tests_immutable:true,source_manifest_verified:true,baseline_checkpoint:points.baseline.clone(),candidate_checkpoint:candidate.commit.clone(),diff_sha256:candidate.diff_sha256.clone(),rollback_verified:false}),..super::DevelopmentView::default()};}
        c.approve(&run_id).unwrap();
        let export=t.path().join("exported");let base=t.path().to_path_buf();let c=Arc::new(c);let c2=c.clone();let r2=run_id.clone();let e2=export.clone();
        let worker=std::thread::spawn(move||c2.export(&r2,e2.to_string_lossy().into_owned()).map(|_|()).map_err(|e|e.code));
        // Deterministic trigger: act when the staging directory first appears.
        let d=Instant::now()+Duration::from_secs(20);
        loop{if fs::read_dir(&base).unwrap().flatten().any(|e|e.file_name().to_string_lossy().starts_with(".dakzo-export-")){break}assert!(Instant::now()<d);std::thread::yield_now();}
        c.emergency_signal();c.persist_stop().unwrap();let target_at_stop=export.exists();
        let r=worker.join().unwrap();
        assert!(!target_at_stop && !export.exists());
        assert_eq!(r.unwrap_err(),"EMERGENCY_STOP_LATCHED");
    }

    #[test]
    fn admission_and_stop_have_one_order() {
        let temp=Temp::new();
        for _ in 0..1000 {
            let gate=Arc::new(super::CommitGate::default());
            std::thread::scope(|s| {
                let g=gate.clone();
                let barrier=Arc::new(std::sync::Barrier::new(2));
                let b=barrier.clone();
                let stop=s.spawn(move||{b.wait();g.stop()});
                barrier.wait();
                let permit=gate.admit(temp.path());
                let previous=stop.join().unwrap();
                assert_eq!(permit.is_ok(),previous & 2 != 0);
                drop(permit);
                assert!(gate.admit(temp.path()).is_err());
            });
        }
    }

    use super::{
        autonomous, checkpoint, isolation, profile, provider, workspace, DevelopmentController,
        StartRequest,
    };
    use std::{
        fs,
        path::{Path, PathBuf},
        process::Command,
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Arc,
        },
        time::{Duration, Instant},
    };
    use uuid::Uuid;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("dakzo-development-test-{}", Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn detects_only_fixed_manifest_based_test_commands() {
        let t = Temp::new();
        fs::write(
            t.path().join("package.json"),
            r#"{"scripts":{"test":"node --test"}}"#,
        )
        .unwrap();
        fs::write(
            t.path().join("sample.test.js"),
            "import test from 'node:test';test('real',()=>{});\n",
        )
        .unwrap();
        let spec = workspace::inspect_project(t.path()).unwrap().test;
        assert_eq!(spec.label, "Node test runner - 1 immutable test file(s)");
        assert_eq!(spec.files.len(), 1);
        assert_eq!(spec.files[0].path, "sample.test.js");
        fs::remove_file(t.path().join("package.json")).unwrap();
        fs::write(t.path().join("not-a-project.txt"), "x").unwrap();
        assert_eq!(
            workspace::inspect_project(t.path()).unwrap_err().code(),
            "NO_AUTHORIZED_ISOLATION"
        );
    }

    #[test]
    fn inspection_selects_language_build_profiles_and_immutable_acceptance_sources() {
        let rust = Temp::new();
        fs::create_dir_all(rust.path().join("src")).unwrap();
        fs::create_dir_all(rust.path().join("tests")).unwrap();
        fs::write(
            rust.path().join("Cargo.toml"),
            "[package]\nname='demo'\nversion='0.1.0'\n",
        )
        .unwrap();
        fs::write(
            rust.path().join("Cargo.lock"),
            "# This file is automatically @generated by Cargo.\nversion = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            rust.path().join("src/lib.rs"),
            "pub fn answer() -> u8 { 41 }\n",
        )
        .unwrap();
        fs::write(
            rust.path().join("tests/answer.rs"),
            "#[test]\nfn answer_is_42(){ assert_eq!(demo::answer(),42); }\n",
        )
        .unwrap();
        let cargo = workspace::inspect_project(rust.path()).unwrap().test;
        assert_eq!(cargo.profile, profile::VerificationProfile::Cargo);
        assert_eq!(cargo.image_reference, "localhost/dakzo/rust-build:1");
        assert_eq!(
            cargo.commands[0],
            vec![
                "cargo",
                "test",
                "--locked",
                "--offline",
                "--no-run",
                "--message-format=json"
            ]
        );
        assert_eq!(
            cargo
                .files
                .iter()
                .map(|file| file.path.as_str())
                .collect::<Vec<_>>(),
            vec!["tests/answer.rs"]
        );

        let tauri = Temp::new();
        fs::create_dir_all(tauri.path().join("src")).unwrap();
        fs::create_dir_all(tauri.path().join("src-tauri/src")).unwrap();
        fs::create_dir_all(tauri.path().join("src-tauri/tests")).unwrap();
        fs::write(
            tauri.path().join("package.json"),
            r#"{"name":"desktop","version":"0.1.0","dependencies":{"@tauri-apps/api":"^2"},"devDependencies":{"vite":"^6"}}"#,
        )
        .unwrap();
        fs::write(
            tauri.path().join("package-lock.json"),
            r#"{"name":"desktop","version":"0.1.0","lockfileVersion":3,"requires":true,"packages":{"":{"name":"desktop","version":"0.1.0","dependencies":{"@tauri-apps/api":"^2"},"devDependencies":{"vite":"^6"}}}}"#,
        )
        .unwrap();
        fs::write(
            tauri.path().join("src/main.tsx"),
            "export function App(){return <main/>}\n",
        )
        .unwrap();
        fs::write(
            tauri.path().join("src-tauri/Cargo.toml"),
            "[package]\nname='desktop'\nversion='0.1.0'\n",
        )
        .unwrap();
        fs::write(
            tauri.path().join("src-tauri/Cargo.lock"),
            "# This file is automatically @generated by Cargo.\nversion = 4\n\n[[package]]\nname = \"desktop\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(tauri.path().join("src-tauri/tauri.conf.json"), "{}\n").unwrap();
        fs::write(tauri.path().join("src-tauri/src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(
            tauri.path().join("src-tauri/tests/startup.rs"),
            "#[test]\nfn starts(){}\n",
        )
        .unwrap();
        let mixed = workspace::inspect_project(tauri.path()).unwrap().test;
        assert_eq!(mixed.profile, profile::VerificationProfile::Tauri);
        assert_eq!(mixed.image_reference, "localhost/dakzo/tauri-build:1");
        assert_eq!(mixed.commands.len(), 5);
    }

    #[test]
    fn inspection_rejects_missing_or_invalid_build_inputs_before_dependency_tools_run() {
        let typescript = Temp::new();
        fs::create_dir_all(typescript.path().join("src")).unwrap();
        fs::write(
            typescript.path().join("package.json"),
            r#"{"name":"demo","version":"0.1.0","scripts":{"build":"tsc","test":"node --test"},"dependencies":{"left-pad":"^1.3.0"}}"#,
        )
        .unwrap();
        fs::write(
            typescript.path().join("src/app.ts"),
            "export const answer: number = 42;\n",
        )
        .unwrap();
        fs::write(
            typescript.path().join("app.test.ts"),
            "import test from 'node:test'; test('answer',()=>{});\n",
        )
        .unwrap();
        let missing = workspace::inspect_project(typescript.path()).unwrap_err();
        assert_eq!(missing.code(), "BUILD_INPUT_MISSING");
        assert!(missing.diagnostic().is_some_and(
            |value| value.contains("package-lock.json") && value.contains("source-inspection")
        ));
        fs::write(
            typescript.path().join("package-lock.json"),
            r#"{"name":"demo","version":"0.1.0","lockfileVersion":3,"packages":{"":{"name":"demo","version":"0.1.0"}}}"#,
        )
        .unwrap();
        let inconsistent = workspace::inspect_project(typescript.path()).unwrap_err();
        assert_eq!(inconsistent.code(), "BUILD_INPUT_INVALID");
        assert!(inconsistent.diagnostic().is_some_and(|value| {
            value.contains("package-lock.json") && value.contains("package-lock-consistency")
        }));

        let cargo = Temp::new();
        fs::create_dir_all(cargo.path().join("src")).unwrap();
        fs::create_dir_all(cargo.path().join("tests")).unwrap();
        fs::write(
            cargo.path().join("Cargo.toml"),
            "[package]\nthis is not valid toml\n",
        )
        .unwrap();
        fs::write(
            cargo.path().join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fs::write(
            cargo.path().join("src/lib.rs"),
            "pub fn answer() -> u8 { 42 }\n",
        )
        .unwrap();
        fs::write(
            cargo.path().join("tests/answer.rs"),
            "#[test]\nfn answer_is_42(){}\n",
        )
        .unwrap();
        let invalid_manifest = workspace::inspect_project(cargo.path()).unwrap_err();
        assert_eq!(invalid_manifest.code(), "BUILD_INPUT_INVALID");
        assert!(invalid_manifest.diagnostic().is_some_and(
            |value| value.contains("Cargo.toml") && value.contains("source-inspection")
        ));
        fs::write(
            cargo.path().join("Cargo.toml"),
            "[package]\nname='demo'\nversion='0.1.0'\n",
        )
        .unwrap();
        fs::write(cargo.path().join("Cargo.lock"), "not a Cargo lockfile\n").unwrap();
        let invalid = workspace::inspect_project(cargo.path()).unwrap_err();
        assert_eq!(invalid.code(), "BUILD_INPUT_INVALID");
        assert!(invalid.diagnostic().is_some_and(
            |value| value.contains("Cargo.lock") && value.contains("source-inspection")
        ));
    }

    #[test]
    fn disposable_copy_preserves_exact_npm_and_cargo_manifests_and_lockfiles() {
        let t = Temp::new();
        let source = t.path().join("source");
        let dest = t.path().join("dest");
        fs::create_dir_all(source.join("src")).unwrap();
        fs::create_dir_all(source.join("src-tauri/src")).unwrap();
        fs::create_dir_all(source.join("tests")).unwrap();
        let inputs = [
            (
                "package.json",
                br#"{"name":"desktop","version":"0.1.0","scripts":{"build":"vite build","test":"node --test"},"dependencies":{"@tauri-apps/api":"^2"},"devDependencies":{"vite":"^6"}}"#.as_slice(),
            ),
            (
                "package-lock.json",
                br#"{"name":"desktop","version":"0.1.0","lockfileVersion":3,"requires":true,"packages":{"":{"name":"desktop","version":"0.1.0","dependencies":{"@tauri-apps/api":"^2"},"devDependencies":{"vite":"^6"}}}}"#.as_slice(),
            ),
            (
                "src-tauri/Cargo.toml",
                b"[package]\nname='desktop'\nversion='0.1.0'\n".as_slice(),
            ),
            (
                "src-tauri/Cargo.lock",
                b"# This file is automatically @generated by Cargo.\nversion = 4\n\n[[package]]\nname = \"desktop\"\nversion = \"0.1.0\"\n".as_slice(),
            ),
        ];
        for (relative, bytes) in inputs {
            let target = source.join(relative);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, bytes).unwrap();
        }
        fs::write(source.join("src/app.ts"), "export const answer = 42;\n").unwrap();
        fs::write(
            source.join("tests/app.test.ts"),
            "import test from 'node:test'; test('answer',()=>{});\n",
        )
        .unwrap();
        fs::write(source.join("src-tauri/src/main.rs"), "fn main() {}\n").unwrap();
        fs::create_dir_all(source.join("src-tauri/icons")).unwrap();
        let icon = b"\0binary-icon\xFF";
        fs::write(source.join("src-tauri/icons/icon.ico"), icon).unwrap();
        fs::write(
            source.join("src-tauri/tauri.conf.json"),
            r#"{"bundle":{"icon":["icons/icon.ico"]}}"#,
        )
        .unwrap();

        workspace::copy_project(&source, &dest).unwrap();

        for (relative, bytes) in inputs {
            assert_eq!(fs::read(dest.join(relative)).unwrap(), bytes, "{relative}");
        }
        assert_eq!(
            fs::read(dest.join("src-tauri/icons/icon.ico")).unwrap(),
            icon
        );
    }

    #[test]
    fn build_input_hash_verification_rejects_a_changed_lockfile_before_staging() {
        let t = Temp::new();
        fs::create_dir_all(t.path().join("src")).unwrap();
        fs::write(
            t.path().join("package.json"),
            r#"{"name":"demo","version":"0.1.0"}"#,
        )
        .unwrap();
        fs::write(
            t.path().join("package-lock.json"),
            r#"{"name":"demo","version":"0.1.0","lockfileVersion":3,"packages":{"":{"name":"demo","version":"0.1.0"}}}"#,
        )
        .unwrap();
        fs::write(t.path().join("src/app.ts"), "export const answer = 42;\n").unwrap();
        let expected = workspace::validated_build_inputs(
            t.path(),
            profile::VerificationProfile::TypeScript,
            "controller-workspace",
        )
        .unwrap();
        fs::write(
            t.path().join("package-lock.json"),
            r#"{"version":"0.1.0","name":"demo","lockfileVersion":3,"packages":{"":{"name":"demo","version":"0.1.0"}}}"#,
        )
        .unwrap();

        let failure = workspace::verify_build_inputs(
            t.path(),
            profile::VerificationProfile::TypeScript,
            &expected,
            "linux-staging-source",
        )
        .unwrap_err();
        assert_eq!(failure.code(), "BUILD_INPUT_CHANGED");
        assert!(failure.diagnostic().is_some_and(|value| {
            value.contains("package-lock.json")
                && value.contains("linux-staging-source")
                && value.contains("sha256")
        }));
    }

    #[test]
    fn disposable_copy_excludes_secrets_dependencies_and_symlinks() {
        let t = Temp::new();
        let source = t.path().join("source");
        let dest = t.path().join("dest");
        fs::create_dir_all(source.join("src")).unwrap();
        fs::create_dir_all(source.join("node_modules/pkg")).unwrap();
        fs::write(
            source.join("package.json"),
            r#"{"scripts":{"test":"node --test"}}"#,
        )
        .unwrap();
        fs::write(source.join("src/app.js"), "export const answer=41;\n").unwrap();
        fs::write(source.join(".env"), "TOKEN=secret\n").unwrap();
        fs::write(source.join("private.pem"), "secret\n").unwrap();
        fs::write(source.join("node_modules/pkg/index.js"), "dependency\n").unwrap();
        #[cfg(unix)]
        let link_created =
            std::os::unix::fs::symlink(source.join("src/app.js"), source.join("src/link.js"))
                .is_ok();
        #[cfg(windows)]
        let link_created = std::os::windows::fs::symlink_file(
            source.join("src/app.js"),
            source.join("src/link.js"),
        )
        .is_ok();
        let summary = workspace::copy_project(&source, &dest).unwrap();
        assert!(dest.join("package.json").is_file());
        assert!(dest.join("src/app.js").is_file());
        assert!(!dest.join(".env").exists());
        assert!(!dest.join("private.pem").exists());
        assert!(!dest.join("node_modules").exists());
        if link_created {
            assert!(!dest.join("src/link.js").exists())
        }
        assert_eq!(summary.files, 2);
        assert!(summary.bytes > 0);
    }

    #[test]
    fn disposable_copy_rejects_excessive_directory_depth() {
        let t = Temp::new();
        let source = t.path().join("source");
        fs::create_dir_all(&source).unwrap();
        fs::write(
            source.join("package.json"),
            r#"{"scripts":{"test":"node --test"}}"#,
        )
        .unwrap();
        fs::write(
            source.join("sample.test.js"),
            "import test from 'node:test';test('real',()=>{});\n",
        )
        .unwrap();
        let mut nested = source.clone();
        for _ in 0..40 {
            nested = nested.join("level");
            fs::create_dir(&nested).unwrap();
        }
        assert_eq!(
            workspace::copy_project(&source, &t.path().join("dest"))
                .unwrap_err()
                .code(),
            "PROJECT_COPY_LIMIT"
        );
    }

    #[test]
    fn model_changes_cannot_escape_the_disposable_workspace() {
        let t = Temp::new();
        fs::create_dir_all(t.path().join("src")).unwrap();
        let good = provider::FileChange::create("src/app.js", "export const answer=42;\n");
        workspace::apply_changes(t.path(), &[good]).unwrap();
        assert_eq!(
            fs::read_to_string(t.path().join("src/app.js")).unwrap(),
            "export const answer=42;\n"
        );
        for path in [
            "../outside.txt",
            "/absolute.txt",
            "src/../../outside.txt",
            "C:/outside.txt",
            "app.js:helper.js",
            "CON.js",
        ] {
            let bad = provider::FileChange::create(path, "bad");
            assert_eq!(
                workspace::apply_changes(t.path(), &[bad])
                    .unwrap_err()
                    .code(),
                "UNSAFE_MODEL_PATH"
            );
        }
    }

    #[test]
    fn invalid_change_batch_is_rejected_before_any_file_is_written() {
        let t = Temp::new();
        fs::create_dir(t.path().join("src")).unwrap();
        let changes = vec![
            provider::FileChange::create("src/good.js", "export const good=true;\n"),
            provider::FileChange::create("../outside.js", "bad\n"),
        ];
        assert_eq!(
            workspace::apply_changes(t.path(), &changes)
                .unwrap_err()
                .code(),
            "UNSAFE_MODEL_PATH"
        );
        assert!(!t.path().join("src/good.js").exists());
        assert!(!t.path().join("../outside.js").exists());
    }

    #[test]
    fn changed_files_are_derived_from_content_diffs_not_requested_replacements() {
        let t = Temp::new();
        let root = t.path().join("project");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("same.js"), "export const value = 1;\n").unwrap();
        let changes = vec![provider::FileChange::legacy(
            "same.js",
            "export const value = 1;\n",
        )];
        assert!(workspace::apply_changes(&root, &changes)
            .unwrap()
            .is_empty());
        assert_eq!(
            fs::read_to_string(root.join("same.js")).unwrap(),
            "export const value = 1;\n"
        );
    }

    #[test]
    fn provider_json_is_strict_typed_and_bounded() {
        let plan = provider::parse_plan(
            r#"{"summary":"Add coverage","tasks":[{"title":"Implement","files":["src/app.js"]}]}"#,
        )
        .unwrap();
        assert_eq!(plan.tasks.len(), 1);
        assert_eq!(plan.tasks[0].title, "Implement");
        assert!(provider::parse_plan(r#"{"summary":"x","tasks":[],"command":"rm -rf"}"#).is_err());
        let edits = provider::parse_edits(
            r#"```json
{"summary":"Implemented","changes":[{"path":"src/app.js","content":"ok"}]}
```"#,
        )
        .unwrap();
        assert_eq!(edits.changes.len(), 1);
        assert_eq!(
            provider::parse_edits(
                r#"{"summary":"x","changes":[{"path":"a","content":"x","mode":"exec"}]}"#
            )
            .unwrap_err()
            .code(),
            "UNEXPECTED_CHANGE_FIELD"
        );
        assert_eq!(
            provider::parse_edits(r#"{"summary":"x","changes":[{"path":"a"}]}"#)
                .unwrap_err()
                .code(),
            "CONTENT_MISSING"
        );
        assert_eq!(
            provider::parse_edits("{not json").unwrap_err().diagnostic(),
            "INVALID_JSON at line 1, column 2"
        );
        assert_eq!(
            provider::parse_edits(&"x".repeat(300_000))
                .unwrap_err()
                .code(),
            "RESPONSE_TOO_LARGE"
        );
    }

    #[test]
    fn invalid_budget_and_recovery_identity_fail_before_provider_preflight() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        let request = StartRequest {
            api_version: 1, authorization_token: prepared.authorization_token.clone(),
            objective: "Keep the existing answer".into(), model: "qwen2.5-coder:3b".into(),
            fallback_models: Vec::new(), allow_model_escalation: false,
            project_budget_seconds: None, recovery_run_id: None,
        };
        for seconds in [0, u64::MAX] {
            let mut bad = request.clone();
            bad.project_budget_seconds = Some(seconds);
            assert_eq!(controller.start(bad.clone()).unwrap_err().code, "PROJECT_BUDGET_REJECTED");
            assert_eq!(controller.recover(bad).unwrap_err().code, "PROJECT_BUDGET_REJECTED");
        }
        for id in ["../outside", "not-a-run", "00000000-0000-0000-0000-00000000000A"] {
            let mut bad = request.clone();
            bad.recovery_run_id = Some(id.into());
            assert_eq!(controller.start(bad.clone()).unwrap_err().code, "DEVELOPMENT_REQUEST_REJECTED");
            assert_eq!(controller.recover(bad).unwrap_err().code, "RECOVERY_RUN_NOT_AVAILABLE");
        }
        assert!(controller.authorization_matches(&prepared.authorization_token, &prepared.canonical_path));
    }

    #[test]
    fn preparation_binds_expiring_authorization_to_canonical_project() {
        let t = Temp::new();
        let source = t.path().join("source");
        fs::create_dir_all(&source).unwrap();
        fs::write(
            source.join("package.json"),
            r#"{"scripts":{"test":"node --test"}}"#,
        )
        .unwrap();
        fs::write(
            source.join("sample.test.js"),
            "import test from 'node:test';test('real',()=>{});\n",
        )
        .unwrap();
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(
            prepared.canonical_path,
            fs::canonicalize(&source).unwrap().to_string_lossy()
        );
        assert_eq!(
            prepared.test_label,
            "Node test runner - 1 immutable test file(s)"
        );
        assert!(controller
            .authorization_matches(&prepared.authorization_token, &prepared.canonical_path));
        assert!(!controller.authorization_matches("wrong-token", &prepared.canonical_path));
        assert!(!controller.authorization_matches(
            &prepared.authorization_token,
            t.path().to_string_lossy().as_ref()
        ));
        let view = controller.status();
        assert_eq!(view.status, "READY");
        assert_eq!(
            view.project_path.as_deref(),
            Some(prepared.canonical_path.as_str())
        );
    }

    fn node_fixture(root: &Path, expected: i32) {
        fs::create_dir_all(root).unwrap();
        fs::write(
            root.join("package.json"),
            r#"{"type":"module","scripts":{"test":"node --test"}}"#,
        )
        .unwrap();
        fs::write(root.join("app.js"), "export function answer(){return 41}\n").unwrap();
        fs::write(root.join("app.test.js"),format!("import test from 'node:test';import assert from 'node:assert/strict';import {{answer}} from './app.js';test('answer',()=>assert.equal(answer(),{expected}));\n")).unwrap();
    }

    /// Here there is no WSL with the verified Podman, so the refusal is real.
    #[cfg(not(windows))]
    #[test]
    fn adapter_commands_run_nothing_without_the_verified_sandbox() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let marker = t.path().join("it-ran");
        fs::write(source.join("mark.test.js"), format!("require('fs').writeFileSync({:?}, 'x')", marker)).unwrap();
        let runs = t.path().join("runs");
        let command = [vec!["node".to_owned(), "--test".to_owned()]];
        let cancel = || Arc::new(AtomicBool::new(false));
        let pending = DevelopmentController::pending(t.path().join("other"));
        assert_eq!(pending.run_adapter(&source, &command, &cancel()).unwrap_err().code, "RECOVERY_BLOCKED");
        let controller = DevelopmentController::new(runs.clone());
        let refused = controller.run_adapter(&source, &command, &cancel()).unwrap_err().code;
        assert!(refused.contains("WSL") || refused.contains("PODMAN"), "{refused}");
        assert!(!marker.exists());
        assert!(controller.state.lock().unwrap().active_cancel.is_none(), "the next run is free to begin");
        assert!(!fs::read_dir(&runs).unwrap().flatten().any(|e| e.path().is_dir()), "no copy is left");
        controller.emergency_signal();
        assert_eq!(controller.run_adapter(&source, &command, &cancel()).unwrap_err().code, "EMERGENCY_STOP_LATCHED");
    }
    #[test]
    fn cancellation_revokes_an_unconsumed_preparation() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        controller.cancel();
        assert!(!controller.authorization_matches(&prepared.authorization_token, &prepared.canonical_path));
        let renewed = controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        assert_ne!(renewed.authorization_token, prepared.authorization_token);
        assert!(controller.authorization_matches(&renewed.authorization_token, &renewed.canonical_path));
    }

    #[test]
    fn cancellation_during_inspection_cannot_restore_authorization() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let path = source.to_string_lossy().into_owned();
        let prior = controller.prepare(path.clone()).unwrap();
        let rejected = controller.prepare_with_inspection(path.clone(), |path| {
            assert!(!controller.authorization_matches(&prior.authorization_token, &prior.canonical_path));
            let inspected = workspace::inspect_project(path)?;
            controller.cancel();
            Ok(inspected)
        }).unwrap_err();
        assert_eq!(rejected.code, "PREPARATION_INVALIDATED");
        assert!(controller.state.lock().unwrap().authorization.is_none());
        assert!(!controller.authorization_matches(&prior.authorization_token, &prior.canonical_path));
        let fresh = controller.prepare(path).unwrap();
        assert!(controller.authorization_matches(&fresh.authorization_token, &fresh.canonical_path));
    }

    #[test]
    fn failed_replacement_inspection_revokes_prior_authorization() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let path = source.to_string_lossy().into_owned();
        let prior = controller.prepare(path.clone()).unwrap();
        let rejected = controller.prepare_with_inspection(path.clone(), |_| {
            assert!(!controller.authorization_matches(&prior.authorization_token, &prior.canonical_path));
            Err(workspace::WorkspaceError::new("TEST_FIXTURE_STOP"))
        }).unwrap_err();
        assert_eq!(rejected.code, "TEST_FIXTURE_STOP");
        let state = controller.state.lock().unwrap();
        assert!(state.authorization.is_none());
        assert!(state.pending_preparation.is_none());
        drop(state);
        let fresh = controller.prepare(path).unwrap();
        assert!(controller.authorization_matches(&fresh.authorization_token, &fresh.canonical_path));
    }

    #[test]
    fn older_inspection_cannot_replace_newer_preparation() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let path = source.to_string_lossy().into_owned();
        let mut newer = None;
        let rejected = controller.prepare_with_inspection(path.clone(), |source| {
            let inspected = workspace::inspect_project(source)?;
            newer = Some(controller.prepare(path.clone()).unwrap());
            Ok(inspected)
        }).unwrap_err();
        assert_eq!(rejected.code, "PREPARATION_INVALIDATED");
        let newer = newer.unwrap();
        assert!(controller.authorization_matches(&newer.authorization_token, &newer.canonical_path));
    }

    #[test]
    fn launch_rechecks_expiry_before_persisting_or_spawning() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let runs = t.path().join("runs");
        let controller = DevelopmentController::new(runs.clone());
        let prepared = controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        let request = StartRequest {
            api_version: 1, authorization_token: prepared.authorization_token.clone(),
            objective: "Keep the existing answer".into(), model: "qwen2.5-coder:3b".into(),
            fallback_models: Vec::new(), allow_model_escalation: false,
            project_budget_seconds: None, recovery_run_id: None,
        };
        let reads = std::cell::Cell::new(0);
        let deadline = prepared.expires_unix_ms;
        let result = controller.launch_with_clock(
            request, false, super::WORKFLOW_TIMEOUT,
            Arc::new(|_, _, _, _| panic!("expired authorization must not invoke provider")),
            Arc::new(|_, _, _, _, _, _, _| panic!("expired authorization must not invoke verifier")),
            || {
                let prior = reads.get();
                reads.set(prior + 1);
                if prior == 0 { deadline } else { deadline + 1 }
            },
        );
        assert_eq!(result.unwrap_err().code, "AUTHORIZATION_REJECTED");
        assert_eq!(reads.get(), 2);
        let state = controller.state.lock().unwrap();
        assert!(state.authorization.is_none());
        assert!(state.active_cancel.is_none());
        assert!(!runs.exists() || fs::read_dir(&runs).unwrap().next().is_none());
    }

    #[test]
    fn launch_consumes_authorization_and_failed_recovery_rejects_replay() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        let request = StartRequest {
            api_version: 1, authorization_token: prepared.authorization_token.clone(),
            objective: "Keep the existing answer".into(), model: "qwen2.5-coder:3b".into(),
            fallback_models: Vec::new(), allow_model_escalation: false,
            project_budget_seconds: None, recovery_run_id: None,
        };
        controller.start_with_verifier(request.clone(),
            Arc::new(|_,_,_| panic!("no inference after failed verification")),
            Arc::new(|_,_,_,_,_,_,_| Err(workspace::WorkspaceError::new("TEST_FIXTURE_STOP")))).unwrap();
        let consumed = !controller.authorization_matches(&prepared.authorization_token, &prepared.canonical_path);
        let deadline = Instant::now() + Duration::from_secs(10);
        while controller.state.lock().unwrap().active_cancel.is_some() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(consumed, "launch token remained reusable");
        assert_eq!(controller.recover_with(request, Arc::new(|_,_,_| panic!("replay must not infer"))).unwrap_err().code,
            "AUTHORIZATION_REJECTED");
    }

    fn verified_result(passed: bool) -> workspace::TestResult {
        workspace::TestResult {
            passed,
            cancelled: false,
            timed_out: false,
            output: if passed {
                "passed".into()
            } else {
                "failed".into()
            },
            evidence: workspace::TestEvidence {
                tests: 1,
                passed: u32::from(passed),
                failed: u32::from(!passed),
                skipped: 0,
                todo: 0,
                cancelled: 0,
                exit_code: u32::from(!passed),
            },
            isolation: isolation::IsolationEvidence {
                mechanism: "test fixture".into(),
                wsl_distribution: "Ubuntu-24.04".into(),
                linux_user: "dakzo".into(),
                podman_version: "podman version 4.9.3".into(),
                rootless: true,
                image_reference: "docker.io/library/node:24-bookworm-slim".into(),
                image_id: "sha256:fixture".into(),
                image_digest: "docker.io/library/node@sha256:fixture".into(),
                node_version: "v24.23.0".into(),
                project_staged_in_linux: true,
                project_read_only: true,
                tests_read_only: true,
                writable_tmpfs: true,
                network_disabled: true,
                capabilities_dropped: true,
                no_new_privileges: true,
                environment_sanitized: true,
                memory_limit_bytes: 268435456,
                cpu_limit_nanos: 1000000000,
                pids_limit: 64,
                container_cleanup_verified: true,
                linux_stage_cleanup_verified: true,
            },
        }
    }

    #[test]
    fn production_backend_identity_is_resolved_once_for_baseline_candidate_and_repair() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let inspection = workspace::inspect_project(&source).unwrap();
        let run = t.path().join("run");
        let work = run.join("workspace");
        workspace::copy_project(&source, &work).unwrap();
        let sequences = Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = sequences.clone();
        let stages = Arc::new(AtomicUsize::new(0));
        let stage_calls = stages.clone();
        let verifier = super::production_verifier_with(
            Arc::new(move |_, _, _, _, _, _, _, sequence| {
                observed.lock().unwrap().push(sequence);
                Ok(verified_result(sequence == 2))
            }),
            Arc::new(move |_, _, _| {
                stage_calls.fetch_add(1, Ordering::SeqCst);
                Ok(isolation::staged_fixture())
            }),
        );
        for sequence in 0..=2 {
            verifier(
                &run,
                &work,
                &inspection.test,
                &source.join("package.json"),
                &Arc::new(AtomicBool::new(false)),
                Duration::from_secs(1),
                sequence,
            )
            .unwrap();
        }
        assert_eq!(*sequences.lock().unwrap(), vec![0, 1, 2]);
        assert_eq!(stages.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn protected_tests_changed_during_execution_fail_before_model_calls() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let inspection = workspace::inspect_project(&source).unwrap();
        let calls = AtomicUsize::new(0);
        let run_id = Uuid::new_v4().to_string();
        let view = super::run_workflow(&mut ||true,
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "local",
            inspection.test,
            &inspection.source_manifest_sha256,
            run_id,
            None,
            false,
            super::WORKFLOW_TIMEOUT,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            |_, _| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into())
            },
            |_, work, _, _, _, _, sequence| {
                assert_eq!(sequence, 0);
                fs::write(
                    work.join("app.test.js"),
                    "import test from 'node:test';test.skip('weakened',()=>{});\n",
                )
                .unwrap();
                Ok(verified_result(false))
            },
            |_| {},
        );
        assert_eq!(view.status, "FAILED");
        assert_eq!(view.error.as_deref(), Some("TEST_MANIFEST_CHANGED"));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(view.report.is_none());
    }

    #[test]
    fn completion_rejects_candidate_bytes_changed_during_verification() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let inspection = workspace::inspect_project(&source).unwrap();
        let calls = AtomicUsize::new(0);
        let run_id = Uuid::new_v4().to_string();
        let view = super::run_workflow(&mut ||true,
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "local",
            inspection.test,
            &inspection.source_manifest_sha256,
            run_id,
            None,
            false,
            super::WORKFLOW_TIMEOUT,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            |_, _| {
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")})
            },
            |_, work, _, _, _, _, sequence| {
                if sequence == 1 {
                    fs::write(work.join("app.js"), "export function answer(){return 0}\n").unwrap();
                    Ok(verified_result(true))
                } else {
                    Ok(verified_result(false))
                }
            },
            |_| {},
        );
        assert_eq!(view.status, "FAILED");
        assert_eq!(
            view.error.as_deref(),
            Some("WORKSPACE_CHANGED_DURING_VERIFICATION")
        );
        assert!(view.candidate_checkpoint.is_none());
        assert!(view.evidence.is_none());
        assert!(view.report.is_none());
    }

    #[test]
    fn model_authored_temp_dependency_is_rejected_before_candidate_testing() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "local",
            Arc::new(AtomicBool::new(false)),
            |_, _| {
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
            0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
            1|2=>r#"{"summary":"Use a temporary dependency","changes":[{"path":"app.js","content":"export {answer} from './.dakzo-test-temp/answer.js'\n"},{"path":".dakzo-test-temp/answer.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("only one correction is allowed")
        })
            },
        );
        assert_eq!(view.status, "FAILED");
        assert_eq!(view.error.as_deref(), Some("RESERVED_WORKSPACE_PATH"));
        assert_eq!(view.test_attempts, 0);
        assert_eq!(
            fs::read_to_string(Path::new(view.workspace_path.as_deref().unwrap()).join("app.js"))
                .unwrap(),
            "export function answer(){return 41}\n"
        );
    }

    #[test]
    fn denied_completion_never_writes_report() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let cancel = Arc::new(AtomicBool::new(false));
        let view = super::workflow_with_admission(&mut ||false,
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "qwen2.5-coder:1.5b",
            cancel,
            |_, _| {
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Return the expected answer","tasks":[{"title":"Fix answer","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Fixed answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")
            })
            },
        );
        assert_eq!(view.status,"CANCELLED");
        assert!(!t.path().join("runs").join(view.run_id.unwrap()).join("completion-report.json").exists());
    }
    #[test]
    fn workflow_plans_edits_tests_and_reports_without_touching_source() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let cancel = Arc::new(AtomicBool::new(false));
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "qwen2.5-coder:1.5b",
            cancel,
            |_, _| {
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Return the expected answer","tasks":[{"title":"Fix answer","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Fixed answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")
            })
            },
        );
        assert_eq!(view.status, "COMPLETED");
        assert_eq!(view.progress, 100);
        assert_eq!(view.test_attempts, 1);
        assert_eq!(view.changed_files, vec!["app.js"]);
        assert!(view.report.as_deref().unwrap().contains("candidate green"));
        assert_eq!(
            fs::read_to_string(source.join("app.js")).unwrap(),
            "export function answer(){return 41}\n"
        );
        let workspace = Path::new(view.workspace_path.as_deref().unwrap());
        assert_eq!(
            fs::read_to_string(workspace.join("app.js")).unwrap(),
            "export function answer(){return 42}\n"
        );
        assert!(view
            .logs
            .iter()
            .any(|line| line.contains("baseline verified red")));
        let run = t.path().join("runs").join(view.run_id.as_deref().unwrap());
        let candidate = view.candidate_checkpoint.as_deref().unwrap();
        let committed = Command::new(checkpoint::git_executable())
            .arg(format!(
                "--git-dir={}",
                run.join("checkpoint.git").to_string_lossy()
            ))
            .args(["show", &format!("{candidate}:app.js")])
            .output()
            .unwrap();
        assert!(committed.status.success());
        assert_eq!(committed.stdout, b"export function answer(){return 42}\n");
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(run.join("completion-report.json")).unwrap()).unwrap();
        assert_eq!(
            report
                .pointer("/verification/candidate_checkpoint")
                .and_then(|v| v.as_str()),
            Some(candidate)
        );
        assert_eq!(
            report
                .pointer("/verification/diff_sha256")
                .and_then(|v| v.as_str()),
            view.evidence.as_ref().map(|e| e.diff_sha256.as_str())
        );
    }

    #[test]
    fn invalid_edit_response_gets_one_correction_before_any_change_is_applied() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "qwen2.5-coder:3b",
            Arc::new(AtomicBool::new(false)),
            |kind, prompt| {
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Incomplete batch","changes":[{"path":"app.js","content":"export function answer(){return 0}\n"},{"path":"other.js"}]}"#.into(),
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("CONTENT_MISSING"));r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("only one correction is allowed")
            })
            },
        );
        assert_eq!(view.status, "COMPLETED");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert!(view
            .logs
            .iter()
            .any(|line| line.contains("CONTENT_MISSING") && line.contains("automatic correction")));
        let workspace = Path::new(view.workspace_path.as_deref().unwrap());
        assert_eq!(
            fs::read_to_string(workspace.join("app.js")).unwrap(),
            "export function answer(){return 42}\n"
        );
        assert!(!workspace.join("other.js").exists());
    }

    #[test]
    fn a_line_given_back_unchanged_after_a_fragment_gets_one_last_try_and_no_more() {
        let answer = |exact: &str, new: &str| provider::Generation::synthetic(serde_json::json!({"summary":"x","changes":[{"operation":"replace_exact","path":"src/a.js","exact":exact,"replacement":new}]}).to_string());
        let run = |first: &'static str, later: [(&'static str, &'static str); 3]| {
            let (mut calls, mut asked) = (0, Vec::new());
            let mut checked = 0;
            let end = super::parse_edits_with_correction("implement", "PROMPT", &answer("a", "b"), &mut super::DevelopmentView::default(),
                &mut |_: &str, p: &str| { asked.push(p.to_owned()); calls += 1; Ok(answer(later[calls - 1].0, later[calls - 1].1)) },
                &mut |e: &provider::EditResponse| {
                    checked += 1;
                    if checked == 1 { return Err(workspace::WorkspaceError::new(first)) }
                    match &e.changes[0] { provider::FileChange::Targeted(provider::TargetedChange::ReplaceExact { exact, replacement, .. }) if exact == replacement => Err(workspace::WorkspaceError::new("NO_OP_REPLACEMENT")), _ => Ok(()) }
                }, &mut |_: &super::DevelopmentView| {});
            (end.map(|_| ()), asked)
        };
        let (end, asked) = run("REPLACEMENT_IS_A_FRAGMENT", [("  return p;", "  return p;"), ("  return p;", "  return p * q;"), ("", "")]);
        assert_eq!((end, asked.len()), (Ok(()), 2));
        assert!(asked[1].contains("gave it back unchanged: return p;") && asked[1].contains("failed validation: REPLACEMENT_IS_A_FRAGMENT"));
        // Not a third time, and not for any other mistake.
        let (end, asked) = run("REPLACEMENT_IS_A_FRAGMENT", [("  return p;", "  return p;"), ("  return p;", "  return p;"), ("a", "b")]);
        assert_eq!((end, asked.len()), (Err("NO_OP_REPLACEMENT"), 2));
        let (end, asked) = run("NO_OP_REPLACEMENT", [("  return p;", "  return p;"), ("a", "b"), ("a", "b")]);
        assert_eq!((end, asked.len()), (Err("NO_OP_REPLACEMENT"), 1));
    }

    #[test]
    fn initial_and_noop_correction_prompts_keep_concrete_checkpoint_failure_evidence() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let inspection = workspace::inspect_project(&source).unwrap();
        let provider_calls = AtomicUsize::new(0);
        let test_calls = AtomicUsize::new(0);
        let view = super::run_workflow(&mut ||true,
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "qwen2.5-coder:3b",
            inspection.test,
            &inspection.source_manifest_sha256,
            Uuid::new_v4().to_string(),
            None,
            false,
            super::WORKFLOW_TIMEOUT,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            |kind, prompt| {
                Ok(provider::Generation::synthetic(match provider_calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Fix answer","tasks":[{"id":"app","title":"Fix answer","files":["app.js"],"dependencies":[]}]}"#.into(),
                1=>{assert_eq!(kind,"implement");assert!(prompt.contains("\"expected\":\"42\"")&&prompt.contains("\"actual\":\"41\"")&&prompt.contains("assert.equal(answer(),42)")&&prompt.contains("export function answer(){return 41}")&&prompt.contains("READ-ONLY REFERENCE DEPENDENCIES"));r#"{"summary":"No change","changes":[{"path":"app.js","content":"export function answer(){return 41}\n"}]}"#.into()},
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("NO_OP_REPLACEMENT")&&prompt.contains("same concrete failing-test evidence")&&prompt.contains("\"expected\":\"42\"")&&prompt.contains("\"actual\":\"41\"")&&prompt.contains("assert.equal(answer(),42)"));r#"{"summary":"Fix answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("only one no-op correction is allowed") }))
            },
            |_, _, _, _, _, _, _| {
                let passed = test_calls.fetch_add(1, Ordering::SeqCst) > 0;
                let mut result = verified_result(passed);
                result.output = if passed {
                    serde_json::json!({"type":"test:pass","data":{"name":"answer"}}).to_string()
                } else {
                    serde_json::json!({"type":"test:fail","data":{"name":"answer","details":{"error":{"message":"Expected values to be strictly equal","expected":42,"actual":41,"operator":"strictEqual"}}}}).to_string()
                };
                Ok(result)
            },
            |_| {},
        );
        assert_eq!(view.status, "COMPLETED", "{:?}", view.error);
        assert_eq!(provider_calls.load(Ordering::SeqCst), 3);
        assert_eq!(view.test_attempts, 1);
    }

    #[test]
    fn a_second_invalid_edit_response_fails_with_specific_diagnostic_and_applies_nothing() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "qwen2.5-coder:3b",
            Arc::new(AtomicBool::new(false)),
            |_, _| {
                Ok(match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => {
                        r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into()
                    }
                    1 | 2 => r#"{"summary":"No files","changes":[]}"#.into(),
                    _ => panic!("only one correction is allowed"),
                })
            },
        );
        assert_eq!(view.status, "FAILED");
        assert_eq!(view.error.as_deref(), Some("EDIT_RESPONSE_CHANGES_EMPTY"));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(
            fs::read_to_string(Path::new(view.workspace_path.as_deref().unwrap()).join("app.js"))
                .unwrap(),
            "export function answer(){return 41}\n"
        );
        assert!(view.changed_files.is_empty());
        assert_eq!(view.test_attempts, 0);
    }

    #[test]
    fn immutable_test_target_gets_one_correction_before_any_change_is_applied() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "qwen2.5-coder:3b",
            Arc::new(AtomicBool::new(false)),
            |kind, prompt| {
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Wrong target","changes":[{"path":"app.test.js","content":"changed\n"}]}"#.into(),
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("TEST_MODIFICATION_REJECTED"));r#"{"summary":"Fixed source","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("only one correction is allowed")
            })
            },
        );
        assert_eq!(view.status, "COMPLETED");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert!(view
            .logs
            .iter()
            .any(|line| line.contains("TEST_MODIFICATION_REJECTED")
                && line.contains("automatic correction")));
    }

    #[test]
    fn protected_plan_target_gets_one_complete_correction_with_exact_allowlist() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Make answer return 42",
            "qwen2.5-coder:3b",
            Arc::new(AtomicBool::new(false)),
            |kind, prompt| {
                Ok(match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => {
                        assert_eq!(kind, "plan");
                        assert!(
                            prompt.contains("ELIGIBLE EDITABLE SOURCE PATHS (JSON)\n[\"app.js\"]")
                        );
                        assert!(prompt.contains(
                            "IMMUTABLE TEST PATHS (JSON; NEVER TARGET)\n[\"app.test.js\"]"
                        ));
                        assert!(prompt.contains(
                            "READ-ONLY REFERENCE PATHS (JSON; NEVER TARGET)\n[\"package.json\"]"
                        ));
                        r#"{"summary":"Wrong target","tasks":[{"id":"test","title":"Change expectation","files":["app.test.js"],"dependencies":[]}]}"#.into()
                    }
                    1 => {
                        assert_eq!(kind, "plan");
                        assert!(
                            prompt.contains(
                                "rejected for exactly this reason: PLAN_TARGET_PROTECTED"
                            ) && prompt.contains(
                                "Exact rejection evidence: protected target: app.test.js"
                            ) && prompt
                                .contains("ELIGIBLE EDITABLE SOURCE PATHS (JSON)\n[\"app.js\"]")
                        );
                        r#"{"summary":"Fix source","tasks":[{"id":"app","title":"Fix answer","files":["app.js"],"dependencies":[]}]}"#.into()
                    }
                    2 => {
                        assert_eq!(kind, "implement");
                        r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()
                    }
                    _ => panic!("only one plan correction and one implementation are allowed"),
                })
            },
        );
        assert_eq!(view.status, "COMPLETED");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(view.plan.as_ref().unwrap().tasks[0].files, vec!["app.js"]);
        assert!(view
            .logs
            .iter()
            .any(|line| line.contains("PLAN_TARGET_PROTECTED")
                && line.contains("automatic correction")));
    }

    #[test]
    fn planning_distinguishes_rejected_creation_existing_creation_and_exact_existing_paths() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let repository = super::intelligence::scan(&source).unwrap();
        let protected = std::collections::HashSet::from(["app.test.js".into()]);
        let authorized = std::collections::HashSet::from(["app.js".into()]);
        let authorized_new_roots = std::collections::HashSet::new();

        let rejected = match super::validate_expanded_plan_in_scope(
            r#"{"summary":"Unnecessary module","tasks":[{"id":"new","title":"Create helper","files":[],"create_files":["src/new.js"],"dependencies":[]}]}"#,
            &repository,
            &protected,
            &authorized,
            &authorized_new_roots,
        ) {
            Ok(_) => panic!("unauthorized creation was accepted"),
            Err(error) => error,
        };
        assert_eq!(rejected.code, "PLAN_CREATE_TARGET_REJECTED");
        assert_eq!(
            rejected.evidence,
            "create_files target is not authorized as a new source file: requested=src/new.js; authorized_new_source_roots=[]"
        );

        let exists = match super::validate_expanded_plan_in_scope(
            r#"{"summary":"Wrong field","tasks":[{"id":"app","title":"Edit app","files":[],"create_files":["app.js"],"dependencies":[]}]}"#,
            &repository,
            &protected,
            &authorized,
            &authorized_new_roots,
        ) {
            Ok(_) => panic!("existing path was accepted as a creation"),
            Err(error) => error,
        };
        assert_eq!(exists.code, "PLAN_CREATE_TARGET_EXISTS");
        assert_eq!(
            exists.evidence,
            "create_files target already exists in the repository index: requested=app.js; indexed=app.js; put the exact indexed path in files"
        );

        let wrong_case = match super::validate_expanded_plan_in_scope(
            r#"{"summary":"Wrong case","tasks":[{"id":"app","title":"Edit app","files":["APP.JS"],"create_files":[],"dependencies":[]}]}"#,
            &repository,
            &protected,
            &authorized,
            &authorized_new_roots,
        ) {
            Ok(_) => panic!("non-exact existing path was accepted"),
            Err(error) => error,
        };
        assert_eq!(wrong_case.code, "PLAN_TARGET_NOT_AUTHORIZED");
        assert!(wrong_case
            .evidence
            .contains("exactly match an indexed path"));
    }

    #[test]
    fn rejected_new_file_plan_correction_keeps_scope_and_reaches_existing_file_implementation() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "In app.js, correct the answer function and change no other file.",
            "qwen2.5-coder:7b",
            Arc::new(AtomicBool::new(false)),
            |kind, prompt| {
                Ok(match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => {
                        assert_eq!(kind, "plan");
                        assert!(prompt.contains(
                            "PLANNING AUTHORIZATION MODE\nEDIT_EXISTING_ONLY\nELIGIBLE EDITABLE SOURCE PATHS (JSON)\n[\"app.js\"]\nAUTHORIZED NEW SOURCE ROOTS (JSON)\n[]"
                        ));
                        assert!(prompt.contains("When the authorization mode is EDIT_EXISTING_ONLY, create_files must be []."));
                        r#"{"summary":"Create helper","tasks":[{"id":"helper","title":"Create helper","files":[],"create_files":["src/new.js"],"dependencies":[]}]}"#.into()
                    }
                    1 => {
                        assert_eq!(kind, "plan");
                        assert!(prompt.contains(
                            "rejected for exactly this reason: PLAN_CREATE_TARGET_REJECTED"
                        ));
                        assert!(prompt.contains(
                            "Exact rejection evidence: create_files target is not authorized as a new source file: requested=src/new.js; authorized_new_source_roots=[]"
                        ));
                        assert!(prompt.contains(
                            "PLANNING AUTHORIZATION MODE\nEDIT_EXISTING_ONLY\nELIGIBLE EDITABLE SOURCE PATHS (JSON)\n[\"app.js\"]\nAUTHORIZED NEW SOURCE ROOTS (JSON)\n[]"
                        ));
                        r#"{"summary":"Edit existing target","tasks":[{"id":"app","title":"Correct answer","files":["app.js"],"create_files":[],"dependencies":[]}]}"#.into()
                    }
                    2 => {
                        assert_eq!(kind, "implement");
                        assert!(
                            prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\napp.js")
                        );
                        r#"{"summary":"Corrected answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()
                    }
                    _ => {
                        panic!("expected one rejected plan, one correction, and one implementation")
                    }
                })
            },
        );
        assert_eq!(view.status, "COMPLETED", "{:?}", view.error);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(view.changed_files, vec!["app.js"]);
    }

    #[test]
    fn observed_create_plan_failures_recur_across_the_single_correction_request() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "In app.js, correct the answer function and change no other file.",
            "qwen2.5-coder:7b",
            Arc::new(AtomicBool::new(false)),
            |kind, prompt| {
                assert_eq!(kind, "plan");
                Ok(match calls.fetch_add(1, Ordering::SeqCst) {
                    0 => r#"{"summary":"Create helper","tasks":[{"id":"helper","title":"Create helper","files":[],"create_files":["src/new.js"],"dependencies":[]}]}"#.into(),
                    1 => {
                        assert!(prompt.contains(
                            "rejected for exactly this reason: PLAN_CREATE_TARGET_REJECTED"
                        ));
                        assert!(prompt.contains(
                            "PLANNING AUTHORIZATION MODE\nEDIT_EXISTING_ONLY\nELIGIBLE EDITABLE SOURCE PATHS (JSON)\n[\"app.js\"]\nAUTHORIZED NEW SOURCE ROOTS (JSON)\n[]"
                        ));
                        r#"{"summary":"Treat existing target as new","tasks":[{"id":"app","title":"Create app","files":[],"create_files":["app.js"],"dependencies":[]}]}"#.into()
                    }
                    _ => panic!("implementation must not be reached after two rejected plans"),
                })
            },
        );
        assert_eq!(view.status, "FAILED");
        assert_eq!(view.error.as_deref(), Some("PLAN_CREATE_TARGET_EXISTS"));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(view.changed_files.is_empty());
    }

    #[test]
    fn phase2_fixture_requires_three_source_changes_and_preserves_originals() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("phase2-node");
        let before = workspace::inspect_project(&source).unwrap();
        let original_manifest = before.source_manifest_sha256.clone();
        let original_tests = before.test.files.clone();
        let t = Temp::new();
        let calls = AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make catalog lookup case insensitive, calculate discounted quantity totals, and format order summaries as currency.","qwen2.5-coder:7b",Arc::new(AtomicBool::new(false)),|kind,prompt|{
            match calls.fetch_add(1,Ordering::SeqCst){
                0=>{assert_eq!(kind,"plan");assert!(prompt.contains("src/summary.js"));Ok(r#"{"summary":"Coordinate catalog, pricing, and summary behavior","tasks":[{"id":"catalog","title":"Normalize catalog lookup","files":["src/catalog.js"],"dependencies":[]},{"id":"pricing","title":"Calculate quantity totals","files":["src/pricing.js"],"dependencies":["catalog"]},{"id":"summary","title":"Format the integrated summary","files":["src/summary.js"],"dependencies":["pricing"]}]}"#.into())},
                1=>{assert_eq!(kind,"implement");assert!(prompt.contains("CURRENT TASK 1 OF 3")&&prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/catalog.js"));Ok(r#"{"summary":"Normalize lookup","changes":[{"path":"src/catalog.js","content":"const products = {\n  keyboard: { name: 'Keyboard', price: 80 }\n};\n\nexport function getProduct(id) {\n  return products[id.toLowerCase()];\n}\n"}]}"#.into())},
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("CURRENT TASK 2 OF 3")&&prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/pricing.js")&&prompt.contains("READ-ONLY FILE: src/catalog.js"));Ok(r#"{"summary":"Calculate totals","changes":[{"path":"src/pricing.js","content":"export function lineTotal(price, quantity, discount) {\n  return price * quantity * (1 - discount);\n}\n"}]}"#.into())},
                3=>{assert_eq!(kind,"implement");assert!(prompt.contains("CURRENT TASK 3 OF 3")&&prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/summary.js")&&prompt.contains("READ-ONLY FILE: src/pricing.js"));Ok(r#"{"summary":"Format summaries","changes":[{"path":"src/summary.js","content":"import { getProduct } from './catalog.js';\nimport { lineTotal } from './pricing.js';\n\nexport function summarizeOrder(productId, quantity, discount) {\n  const product = getProduct(productId);\n  const total = lineTotal(product.price, quantity, discount);\n  return `${product.name} — $${total.toFixed(2)}`;\n}\n"}]}"#.into())},
                _=>panic!("unexpected provider call")
            }
        });
        assert_eq!(view.status, "COMPLETED");
        assert_eq!(view.changed_files.len(), 3);
        assert_eq!(view.test_attempts, 3);
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        assert_eq!(
            (
                view.current_task.as_deref(),
                view.task_index,
                view.task_total
            ),
            (Some("Format the integrated summary"), 3, 3)
        );
        assert_eq!(
            view.changed_files,
            vec!["src/catalog.js", "src/pricing.js", "src/summary.js"]
        );
        let evidence = view.evidence.unwrap();
        assert!(
            evidence.baseline.failed > 0 && evidence.candidate.passed == evidence.candidate.tests
        );
        assert!(
            evidence.tests_immutable
                && evidence.source_manifest_verified
                && evidence.baseline_isolation.container_cleanup_verified
                && evidence.candidate_isolation.container_cleanup_verified
        );
        assert!(
            !evidence.baseline_checkpoint.is_empty()
                && !evidence.candidate_checkpoint.is_empty()
                && evidence.baseline_checkpoint != evidence.candidate_checkpoint
        );
        let report: serde_json::Value = serde_json::from_slice(
            &fs::read(
                t.path()
                    .join("runs")
                    .join(view.run_id.as_deref().unwrap())
                    .join("completion-report.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(report["execution_tasks"].as_array().map(Vec::len), Some(3));
        assert_eq!(
            report
                .pointer("/execution_tasks/1/target")
                .and_then(|value| value.as_str()),
            Some("src/pricing.js")
        );
        let after = workspace::inspect_project(&source).unwrap();
        assert_eq!(after.source_manifest_sha256, original_manifest);
        assert_eq!(after.test.files, original_tests);
    }

    #[test]
    fn failed_candidate_is_diagnosed_repaired_and_retested_once() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let calls = AtomicUsize::new(0);
        let cancel = Arc::new(AtomicBool::new(false));
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Keep behavior and improve the implementation",
            "qwen2.5-coder:1.5b",
            cancel,
            |kind, _| {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                Ok(match n{
                0=>r#"{"summary":"Preserve behavior","tasks":[{"title":"Refine answer","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Initial implementation","changes":[{"path":"app.js","content":"export function answer(){return 0}\n"}]}"#.into(),
                2=>{assert_eq!(kind,"repair");r#"{"summary":"Repaired regression","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("unexpected provider call")
            })
            },
        );
        assert_eq!(view.status, "COMPLETED");
        assert_eq!(view.test_attempts, 2);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert!(view
            .logs
            .iter()
            .any(|line| line.contains("Diagnosing failed candidate tests")));
        assert!(view.report.as_deref().unwrap().contains("repair attempt"));
    }

    #[test]
    fn regression_restores_task_checkpoint_before_task_specific_retry() {
        let t = Temp::new();
        let source = t.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("package.json"),
            "{\"type\":\"module\",\"scripts\":{\"test\":\"node --test\"}}\n",
        )
        .unwrap();
        fs::write(
            source.join("app.js"),
            "export function stable(){return 7}\nexport function answer(){return 41}\n",
        )
        .unwrap();
        fs::write(source.join("app.test.js"),"import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport {stable,answer} from './app.js';\ntest('stable behavior',()=>assert.equal(stable(),7));\ntest('answer behavior',()=>assert.equal(answer(),42));\n").unwrap();
        let inspection = workspace::inspect_project(&source).unwrap();
        let provider_calls = AtomicUsize::new(0);
        let test_calls = AtomicUsize::new(0);
        let event = |kind: &str, name: &str, expected: i32, actual: i32| {
            serde_json::json!({"type":kind,"data":{"name":name,"details":{"type":"test","error":{"message":"strict equality","expected":expected,"actual":actual,"operator":"strictEqual"}},"file":"/workspace/app.test.js","line":1}}).to_string()
        };
        let view = super::run_workflow(&mut ||true,
            &source,
            &t.path().join("runs"),
            "Fix answer while preserving stable behavior",
            "qwen2.5-coder:3b",
            inspection.test,
            &inspection.source_manifest_sha256,
            Uuid::new_v4().to_string(),
            None,
            false,
            super::WORKFLOW_TIMEOUT,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            |_, _| {
                Ok(provider::Generation::synthetic(match provider_calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Fix safely","tasks":[{"id":"app","title":"Fix answer","files":["app.js"],"dependencies":[]}] }"#.into(),
                1=>r#"{"summary":"Fix answer but regress stable","changes":[{"path":"app.js","content":"export function stable(){return 0}\nexport function answer(){return 42}\n"}]}"#.into(),
                2=>r#"{"summary":"Preserve both behaviors","changes":[{"path":"app.js","content":"export function stable(){return 7}\nexport function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call") }))
            },
            |_, _, _, _, _, _, _| {
                let call = test_calls.fetch_add(1, Ordering::SeqCst);
                let mut result = verified_result(call == 3);
                match call {
                    0 | 2 => {
                        result.passed = false;
                        result.evidence.tests = 2;
                        result.evidence.passed = 1;
                        result.evidence.failed = 1;
                        result.output = format!(
                            "{}\n{}",
                            event("test:pass", "stable behavior", 7, 7),
                            event("test:fail", "answer behavior", 42, 41)
                        );
                    }
                    1 => {
                        result.passed = false;
                        result.evidence.tests = 2;
                        result.evidence.passed = 1;
                        result.evidence.failed = 1;
                        result.output = format!(
                            "{}\n{}",
                            event("test:fail", "stable behavior", 7, 0),
                            event("test:pass", "answer behavior", 42, 42)
                        );
                    }
                    _ => {
                        result.evidence.tests = 2;
                        result.evidence.passed = 2;
                        result.evidence.failed = 0;
                        result.output = format!(
                            "{}\n{}",
                            event("test:pass", "stable behavior", 7, 7),
                            event("test:pass", "answer behavior", 42, 42)
                        );
                    }
                }
                Ok(result)
            },
            |_| {},
        );
        assert_eq!(view.status, "COMPLETED");
        assert_eq!(view.test_attempts, 3);
        assert_eq!(provider_calls.load(Ordering::SeqCst), 3);
        assert_eq!(test_calls.load(Ordering::SeqCst), 4);
        assert!(view
            .logs
            .iter()
            .any(|line| line.contains("restoring its pre-task checkpoint")));
        assert_eq!(
            fs::read_to_string(Path::new(view.workspace_path.as_deref().unwrap()).join("app.js"))
                .unwrap(),
            "export function stable(){return 7}\nexport function answer(){return 42}\n"
        );
    }

    #[test]
    fn workflow_compacts_every_provider_prompt_below_transport_limit() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        fs::write(source.join("large.js"), "x".repeat(20_000)).unwrap();
        let calls = AtomicUsize::new(0);
        let objective = "o".repeat(2_000);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            &objective,
            "qwen2.5-coder:1.5b",
            Arc::new(AtomicBool::new(false)),
            |_, prompt| {
                assert!(
                    prompt.len() <= 6 * 1024,
                    "prompt was {} bytes",
                    prompt.len()
                );
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>serde_json::json!({"summary":"s".repeat(1_000),"tasks":[{"id":"app","title":"t".repeat(190),"files":["app.js"],"dependencies":[]}]}).to_string(),
                1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")
            })
            },
        );
        assert_eq!(view.status, "COMPLETED");
    }

    #[test]
    fn planning_over_242_file_repository_uses_bounded_targets_and_fits_wire_schema() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        fs::create_dir_all(source.join("src")).unwrap();
        for index in 0..239 {
            fs::write(
                source.join(format!("src/unrelated-{index:03}.js")),
                format!("export const unrelated{index} = {index};\n"),
            )
            .unwrap();
        }
        let repository = super::intelligence::scan(&source).unwrap();
        let protected = std::collections::HashSet::from(["app.test.js".into()]);
        let authorized = std::collections::HashSet::from(["app.js".into()]);
        let authorized_new_roots = std::collections::HashSet::new();
        let rejected = match super::validate_expanded_plan_in_scope(
            r#"{"summary":"escape","tasks":[{"id":"escape","title":"escape","files":["src/unrelated-238.js"],"dependencies":[]}]}"#,
            &repository,
            &protected,
            &authorized,
            &authorized_new_roots,
        ) {
            Ok(_) => panic!("out-of-scope planning target was accepted"),
            Err(error) => error,
        };
        assert_eq!(rejected.code, "PLAN_TARGET_NOT_AUTHORIZED");
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Correct the answer function in app.js",
            "qwen2.5-coder:3b",
            Arc::new(AtomicBool::new(false)),
            |kind, prompt| {
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    assert_eq!(kind, "plan");
                    assert!(
                        provider::request_wire_size("qwen2.5-coder:3b", "plan", prompt).is_ok()
                    );
                    assert!(prompt.contains("ELIGIBLE EDITABLE SOURCE PATHS (JSON)\n[\"app.js\"]"));
                    assert!(!prompt.contains("src/unrelated-238.js"));
                    Ok(r#"{"summary":"Repair answer","tasks":[{"id":"answer","title":"Repair answer","files":["app.js"],"dependencies":[]}] }"#.into())
                } else {
                    Ok(r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into())
                }
            },
        );
        assert_eq!(view.status, "COMPLETED", "{:?}", view.error);
        assert!(view
            .repository
            .as_ref()
            .is_some_and(|index| index.total_files >= 242));
        assert!(view
            .context
            .as_ref()
            .is_some_and(|context| context.files.len() < 20));
    }

    #[test]
    fn baseline_permission_infrastructure_blocks_every_planning_call() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let inspection = workspace::inspect_project(&source).unwrap();
        let provider_calls = AtomicUsize::new(0);
        let view = super::run_workflow(&mut ||true,
            &source,
            &t.path().join("runs"),
            "Correct the answer",
            "qwen2.5-coder:3b",
            inspection.test,
            &inspection.source_manifest_sha256,
            Uuid::new_v4().to_string(),
            None,
            false,
            super::WORKFLOW_TIMEOUT,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            |_, _| {
                provider_calls.fetch_add(1, Ordering::SeqCst);
                Ok(provider::Generation::synthetic("{}".into()))
            },
            |_, _, _, _, _, _, _| {
                Err(workspace::WorkspaceError::with_diagnostic(
                    "VERIFICATION_PERMISSION_FAILED",
                    "EACCES /tmp/dakzo-build/workspace".into(),
                ))
            },
            |_| {},
        );
        assert_eq!(view.status, "FAILED");
        assert_eq!(
            view.error.as_deref(),
            Some("VERIFICATION_PERMISSION_FAILED")
        );
        assert_eq!(provider_calls.load(Ordering::SeqCst), 0);
        assert!(view.inference.is_empty());
    }

    #[test]
    fn successful_multi_profile_candidate_may_cover_more_tests_than_red_baseline() {
        let mut baseline = verified_result(false).evidence;
        baseline.tests = 84;
        baseline.passed = 83;
        baseline.failed = 1;
        baseline.exit_code = 1;
        let mut candidate = verified_result(true).evidence;
        candidate.tests = 469;
        candidate.passed = 469;
        assert!(super::candidate_evidence_covers_baseline(
            &baseline, &candidate
        ));
        candidate.tests = 83;
        candidate.passed = 83;
        assert!(!super::candidate_evidence_covers_baseline(
            &baseline, &candidate
        ));

        candidate.tests = 502;
        candidate.passed = 427;
        candidate.skipped = 75;
        assert!(super::candidate_evidence_covers_baseline(
            &baseline, &candidate
        ));
    }

    #[test]
    fn workflow_reserves_transport_space_around_relevant_context() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        fs::write(
            source.join("feature.js"),
            format!(
                "import {{answer}} from './app.js';\nexport const feature = '{}';\n",
                "x".repeat(4_400)
            ),
        )
        .unwrap();
        let objective = "feature ".repeat(250);
        let calls = AtomicUsize::new(0);
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            objective.trim(),
            "qwen2.5-coder:7b",
            Arc::new(AtomicBool::new(false)),
            |_, prompt| {
                assert!(
                    prompt.len() <= 6 * 1024,
                    "prompt was {} bytes",
                    prompt.len()
                );
                Ok(match calls.fetch_add(1,Ordering::SeqCst){0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),_=>panic!("unexpected provider call")})
            },
        );
        assert_eq!(view.status, "COMPLETED");
    }

    #[test]
    fn cancellation_prevents_provider_calls_and_success_publication() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let cancel = Arc::new(AtomicBool::new(true));
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Do work",
            "qwen2.5-coder:1.5b",
            cancel,
            |_, _| -> Result<String, &'static str> { panic!("provider must not run") },
        );
        assert_eq!(view.status, "CANCELLED");
        assert!(view.report.is_none());
        assert!(view.changed_files.is_empty());
    }

    #[test]
    fn controller_publishes_live_run_and_fresh_recovery_rules() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token.clone(),
            objective: "Make answer return 42".into(),
            model: "qwen2.5-coder:1.5b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        assert_eq!(
            controller
                .recover_with(request.clone(), Arc::new(|_, _, _| panic!("not called")))
                .unwrap_err()
                .code,
            "RECOVERY_NOT_AVAILABLE"
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let worker_calls = calls.clone();
        let started=controller.start_with(request.clone(),Arc::new(move|_,_,_|Ok(match worker_calls.fetch_add(1,Ordering::SeqCst){
            0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
            1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("unexpected call")
        }))).unwrap();
        assert_eq!(started.status, "COPYING");
        let first_run = started.run_id.clone().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let terminal = loop {
            let view = controller.status();
            if matches!(view.status.as_str(), "COMPLETED" | "FAILED" | "CANCELLED") {
                break view;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(terminal.status, "COMPLETED");
        assert_eq!(terminal.progress, 100);
        assert_eq!(
            controller
                .recover_with(
                    request,
                    Arc::new(|_, _, _| panic!("completed runs do not recover"))
                )
                .unwrap_err()
                .code,
            "RECOVERY_NOT_AVAILABLE"
        );
        assert_eq!(terminal.run_id.as_deref(), Some(first_run.as_str()));
    }

    #[test]
    fn production_controller_routes_invalid_primary_response_to_authorized_fallback() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let runs = t.path().join("runs");
        let controller = DevelopmentController::new(runs.clone());
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "Make answer return 42".into(),
            model: "small:3b".into(),
            fallback_models: vec!["strong:7b".into()],
            allow_model_escalation: true,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = calls.clone();
        controller.start_routed_with(request,std::collections::BTreeSet::from(["small:3b".into(),"strong:7b".into()]),Arc::new(move|model,kind,_,_|{observed.lock().unwrap().push((model.to_owned(),kind.to_owned()));let response=match (model,kind){
            ("small:3b","plan")=>"not json".into(),
            ("strong:7b","plan")=>r#"{"summary":"fix","tasks":[{"id":"app","title":"fix","files":["app.js"],"dependencies":[] }]}"#.into(),
            ("strong:7b","implement")=>r#"{"summary":"fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("unexpected routed provider call: {model} {kind}")
        };Ok(provider::Generation{model:model.into(),response,truncated:false,metrics:provider::InferenceMetrics{duration_ms:5,token_count:2,tokens_per_second:20.0,termination_reason:"stop".into()},prior:Vec::new()})})).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let terminal = loop {
            let view = controller.status();
            if matches!(view.status.as_str(), "COMPLETED" | "FAILED") {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(terminal.status, "COMPLETED", "{:?}", terminal.error);
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                ("small:3b".into(), "plan".into()),
                ("strong:7b".into(), "plan".into()),
                ("strong:7b".into(), "implement".into())
            ]
        );
        assert!(terminal
            .inference
            .iter()
            .any(|record| record.model == "small:3b" && record.outcome == "invalid:PLAN_RESPONSE_REJECTED"));
        assert!(terminal
            .inference
            .iter()
            .any(|record| record.model == "strong:7b"));
        let project = autonomous::DurableStore::open(
            &runs.join(terminal.run_id.unwrap()).join("project-state"),
        )
        .unwrap()
        .load()
        .unwrap();
        assert_eq!(project.fallback_models, vec!["strong:7b"]);
        assert!(project.escalation_authorized);
        assert!(project
            .inference
            .iter()
            .any(|record| record.model == "small:3b" && record.outcome == "invalid:PLAN_RESPONSE_REJECTED"));
    }

    #[test]
    fn production_controller_routes_ineffective_test_result_to_fallback_repair() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "Make answer return 42".into(),
            model: "small:3b".into(),
            fallback_models: vec!["strong:7b".into()],
            allow_model_escalation: true,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let calls = Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = calls.clone();
        controller.start_routed_with(request,std::collections::BTreeSet::from(["small:3b".into(),"strong:7b".into()]),Arc::new(move|model,kind,_,_|{observed.lock().unwrap().push((model.to_owned(),kind.to_owned()));let response=match (model,kind){
            ("small:3b","plan")=>r#"{"summary":"fix","tasks":[{"id":"app","title":"fix","files":["app.js"],"dependencies":[] }]}"#.into(),
            ("small:3b","implement")=>r#"{"summary":"ineffective","changes":[{"path":"app.js","content":"export function answer(){return 40}\n"}]}"#.into(),
            ("strong:7b","repair")=>r#"{"summary":"fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("unexpected routed provider call: {model} {kind}")};Ok(provider::Generation{model:model.into(),response,truncated:false,metrics:provider::InferenceMetrics{duration_ms:5,token_count:2,tokens_per_second:20.0,termination_reason:"stop".into()},prior:Vec::new()})})).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let terminal = loop {
            let view = controller.status();
            if matches!(view.status.as_str(), "COMPLETED" | "FAILED") {
                break view;
            }
            assert!(Instant::now() < deadline,
                "controller polling deadline: status={} phase={} error={:?} logs={:?}",
                view.status, view.phase, view.error, view.logs);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(terminal.status, "COMPLETED", "{:?}", terminal.error);
        assert_eq!(
            *calls.lock().unwrap(),
            vec![
                ("small:3b".into(), "plan".into()),
                ("small:3b".into(), "implement".into()),
                ("strong:7b".into(), "repair".into())
            ]
        );
        assert!(terminal.inference.iter().any(
            |record| record.model == "small:3b" && record.outcome == "ineffective-test-result"
        ));
    }

    #[test]
    fn controller_cancel_interrupts_provider_and_never_reports_completion() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "Keep answer stable".into(),
            model: "qwen2.5-coder:1.5b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
        controller
            .start_with(
                request.clone(),
                Arc::new(move |_, _, cancel| {
                    let _ = entered_tx.send(());
                    while !cancel.load(Ordering::Acquire) {
                        std::thread::sleep(std::time::Duration::from_millis(5))
                    }
                    Err("CANCELLED")
                }),
            )
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("controller provider dispatch barrier was not reached");
        assert_eq!(
            controller
                .prepare(source.to_string_lossy().into_owned())
                .unwrap_err()
                .code,
            "DEVELOPMENT_ALREADY_RUNNING"
        );
        assert_eq!(controller.cancel().status, "CANCELLING");
        let terminal = loop {
            let view = controller.status();
            if view.status == "CANCELLED" {
                break view;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(terminal.report.is_none());
        assert_ne!(terminal.progress, 100);
        let cancelled_run = terminal.run_id.clone().unwrap();
        assert_eq!(controller.recover_with(request.clone(), Arc::new(|_,_,_| panic!("replayed token"))).unwrap_err().code,
            "AUTHORIZATION_REJECTED");
        let renewed = controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        let mut request = request;
        request.authorization_token = renewed.authorization_token;
        let calls = Arc::new(AtomicUsize::new(0));
        let recovery_calls = calls.clone();
        let recovered=controller.recover_with(request,Arc::new(move|_,_,_|Ok(match recovery_calls.fetch_add(1,Ordering::SeqCst){
            0=>r#"{"summary":"Recover","tasks":[{"title":"Preserve answer","files":["app.js"]}]}"#.into(),
            1=>r#"{"summary":"Preserved","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("unexpected recovery call")
        }))).unwrap();
        assert_ne!(recovered.run_id.as_deref(), Some(cancelled_run.as_str()));
        assert_eq!(
            recovered.recovery_of.as_deref(),
            Some(cancelled_run.as_str())
        );
        let recovered_terminal = loop {
            let view = controller.status();
            if view.status == "COMPLETED" {
                break view;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(
            recovered_terminal.recovery_of.as_deref(),
            Some(cancelled_run.as_str())
        );
    }

    #[test]
    fn controller_acknowledges_pause_only_at_verified_boundary_and_cancel_wins_resume() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let controller = DevelopmentController::new(t.path().join("runs"));
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "Make answer return 42".into(),
            model: "synthetic:3b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
        let release = Arc::new(AtomicBool::new(false));
        let worker_release = release.clone();
        let calls = AtomicUsize::new(0);
        controller.start_with(request,Arc::new(move|_,_,_|{let call=calls.fetch_add(1,Ordering::SeqCst);if call==1{let _=entered_tx.send(());while !worker_release.load(Ordering::Acquire){std::thread::sleep(Duration::from_millis(5));}}Ok(match call{
            0=>r#"{"summary":"fix","tasks":[{"id":"app","title":"fix","files":["app.js"],"dependencies":[] }]}"#.into(),
            1=>r#"{"summary":"fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("unexpected provider call")
        })})).unwrap();
        entered_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("implementation provider barrier was not reached");
        assert_eq!(controller.pause().unwrap().status, "PAUSING");
        assert_eq!(
            controller.resume().unwrap_err().code,
            "RESUME_NOT_AVAILABLE"
        );
        release.store(true, Ordering::Release);
        let deadline = Instant::now() + Duration::from_secs(10);
        while controller.status().status != "PAUSED" {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(controller.cancel().status, "CANCELLING");
        assert_eq!(controller.resume().unwrap_err().code, "RESUME_CANCELLED");
        while controller.status().status != "CANCELLED" {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn independent_stop_reaches_process_under_state_contention() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 41);
        fs::write(source.join("slow.test.js"),"import test from 'node:test';test('slow',async()=>{await new Promise(resolve=>setTimeout(resolve,60000))});\n").unwrap();
        let spec = workspace::inspect_project(&source).unwrap().test;
        let cancel = Arc::new(AtomicBool::new(false));
        let controller = DevelopmentController::new(t.path().join("runs"));
        controller.register_stop(&cancel).unwrap();
        let worker_cancel = cancel.clone();
        let worker_source = source.clone();
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(0);
        let started = Instant::now();
        let worker = std::thread::spawn(move || {
            workspace::run_test_observed(
                &worker_source,
                &spec,
                &worker_cancel,
                Instant::now() + Duration::from_secs(10),
                Some(started_tx),
            )
            .unwrap()
        });
        started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("test process did not reach the deterministic spawn barrier");
        let guard = controller.state.lock().unwrap();
        controller.emergency_signal();
        assert!(cancel.load(Ordering::Acquire));
        drop(guard);
        let result = worker.join().unwrap();
        assert!(result.cancelled);
        assert!(!result.passed);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn restart_denies_stale_controller_and_preserves_recovery_evidence() {
        let t = Temp::new();
        let root = t.path().join("runs");
        let stale = DevelopmentController::new(root.clone());
        let owner = DevelopmentController::new(root.clone());
        owner.emergency_signal();
        owner.persist_stop().unwrap();
        let evidence = root.join("retained-test-evidence");
        fs::write(&evidence,b"unchanged").unwrap();
        for controller in [stale, DevelopmentController::new(root)] {
            assert_eq!(controller.status().status, "BLOCKED");
            assert_eq!(controller.resume().unwrap_err().code,"EMERGENCY_STOP_LATCHED");
            assert_eq!(controller.create_demo().unwrap_err().code,"EMERGENCY_STOP_LATCHED");
            assert_eq!(controller.prepare("ignored".into()).unwrap_err().code,"EMERGENCY_STOP_LATCHED");
            assert_eq!(fs::read(&evidence).unwrap(),b"unchanged");
        }
    }

    #[test]
    fn independent_stop_survives_reopen_and_denies_fresh_launch() {
        let t = Temp::new();
        let root = t.path().join("runs");
        let c = DevelopmentController::new(root.clone());
        c.emergency_signal();
        c.persist_stop().unwrap();
        c.persist_stop().unwrap();
        let reopened = DevelopmentController::new(root);
        assert_eq!(reopened.prepare("unused".into()).unwrap_err().code, "EMERGENCY_STOP_LATCHED");
        assert!(reopened.register_stop(&Arc::new(AtomicBool::new(false))).is_err());
    }

    #[test]
    fn cancellation_terminates_a_real_active_test_process() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 41);
        fs::write(source.join("slow.test.js"),"import test from 'node:test';test('slow',async()=>{await new Promise(resolve=>setTimeout(resolve,60000))});\n").unwrap();
        let spec = workspace::inspect_project(&source).unwrap().test;
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let worker_source = source.clone();
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(0);
        let started = Instant::now();
        let worker = std::thread::spawn(move || {
            workspace::run_test_observed(
                &worker_source,
                &spec,
                &worker_cancel,
                Instant::now() + Duration::from_secs(10),
                Some(started_tx),
            )
            .unwrap()
        });
        started_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("test process did not reach the deterministic spawn barrier");
        cancel.store(true, Ordering::Release);
        let result = worker.join().unwrap();
        assert!(result.cancelled);
        assert!(!result.passed);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn bundled_demo_is_a_supported_source_project() {
        let t = Temp::new();
        let controller = DevelopmentController::new(t.path().join("runs"));
        let path = controller.create_demo().unwrap();
        let inspected = workspace::inspect_project(Path::new(&path)).unwrap();
        assert_eq!(
            inspected.test.label,
            "Node test runner - 1 immutable test file(s)"
        );
        assert!(Path::new(&path).join("calculator.test.js").is_file());
    }

    #[test]
    fn provider_deadline_never_exceeds_run_deadline() {
        let now = Instant::now();
        let run = now + Duration::from_secs(30);
        assert_eq!(super::bounded_provider_deadline(now, run), run);
        let long_run = now + Duration::from_secs(600);
        assert_eq!(
            super::bounded_provider_deadline(now, long_run),
            now + Duration::from_secs(300)
        );
    }

    #[test]
    fn provider_timeouts_identify_the_active_phase() {
        assert_eq!(
            super::provider_failure("plan", "TIMEOUT"),
            "PLANNING_TIMEOUT"
        );
        assert_eq!(
            super::provider_failure("implement", "TIMEOUT"),
            "IMPLEMENTATION_TIMEOUT"
        );
        assert_eq!(
            super::provider_failure("repair", "TIMEOUT"),
            "REPAIR_TIMEOUT"
        );
        assert_eq!(
            super::provider_failure("plan", "TRANSPORT_ERROR"),
            "TRANSPORT_ERROR"
        );
    }

    #[test]
    fn production_router_retries_invalid_output_on_authorized_fallback() {
        let installed =
            std::collections::BTreeSet::from(["small:3b".to_string(), "strong:7b".to_string()]);
        let policy =
            autonomous::ModelPolicy::new("small:3b", vec!["strong:7b".into()], true, 1, 2).unwrap();
        let router =
            std::sync::Mutex::new(autonomous::ModelRouter::new(policy, &installed).unwrap());
        let seen = std::sync::Mutex::new(Vec::new());
        let generation=super::routed_generate_with(&router,None,"plan","prompt",&AtomicBool::new(false),Instant::now()+Duration::from_secs(30),None,|model,_prompt,_deadline|{
            seen.lock().unwrap().push(model.to_owned());
            Ok(provider::Generation{model:model.into(),response:if model=="small:3b"{"not json".into()}else{r#"{"summary":"ok","tasks":[{"id":"a","title":"a","files":["a.js"],"dependencies":[]}]}"#.into()},truncated:false,metrics:provider::InferenceMetrics{duration_ms:10,token_count:1,tokens_per_second:10.0,termination_reason:"stop".into()},prior:Vec::new()})
        }).unwrap();
        assert_eq!(generation.model, "strong:7b");
        assert_eq!(*seen.lock().unwrap(), vec!["small:3b", "strong:7b"]);
    }

    #[test]
    fn production_router_retries_invalid_plan_with_validation_specific_prompt() {
        let installed=std::collections::BTreeSet::from(["small:3b".to_string()]);
        let policy=autonomous::ModelPolicy::new("small:3b",Vec::new(),false,1,2).unwrap();
        let router=std::sync::Mutex::new(autonomous::ModelRouter::new(policy,&installed).unwrap());
        let prompts=std::sync::Mutex::new(Vec::new());
        let calls=AtomicUsize::new(0);
        let generation=super::routed_generate_with(
            &router,None,"plan","ORIGINAL PROMPT",&AtomicBool::new(false),
            Instant::now()+Duration::from_secs(30),None,
            |model,prompt,_deadline|{
                prompts.lock().unwrap().push(prompt.to_owned());
                Ok(provider::Generation{
                    model:model.into(),
                    response:if calls.fetch_add(1,Ordering::SeqCst)==0{"not json".into()}else{r#"{"summary":"ok","tasks":[{"id":"a","title":"a","files":["a.js"],"dependencies":[]}]}"#.into()},
                    truncated:false,
                    metrics:provider::InferenceMetrics{duration_ms:10,token_count:1,tokens_per_second:10.0,termination_reason:"stop".into()},
                    prior:Vec::new(),
                })
            },
        ).unwrap();
        assert_eq!(generation.model,"small:3b");
        assert_eq!(generation.prior[0].outcome,"invalid:PLAN_RESPONSE_REJECTED");
        let prompts=prompts.lock().unwrap();
        assert_eq!(prompts[0],"ORIGINAL PROMPT");
        assert!(prompts[1].contains("PLAN CORRECTION"));
        assert!(prompts[1].contains("PLAN_RESPONSE_REJECTED"));
        assert!(!prompts[1].contains("not json"));
    }

    #[test]
    fn correction_prompt_stays_within_provider_budget_on_utf8_boundaries() {
        let prompt="é".repeat(4_000);
        let corrected=super::correction_prompt(&prompt,"plan","invalid:PLAN_RESPONSE_REJECTED");
        assert!(corrected.len()<=6*1024);
        assert!(corrected.is_char_boundary(corrected.len()));
        assert!(corrected.contains("PLAN_RESPONSE_REJECTED"));
        assert!(corrected.contains("PLAN CORRECTION"));
    }

    #[test]
    fn semantic_plan_failures_receive_evidence_then_use_authorized_fallback() {
        let t = Temp::new();
        let source = t.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("package.json"),
            "{\"type\":\"module\",\"scripts\":{\"test\":\"node --test\"}}\n",
        )
        .unwrap();
        fs::write(source.join("a.js"), "export const a = 0;\n").unwrap();
        fs::write(
            source.join("b.js"),
            "import { a } from './a.js';\nexport function answer(){ return a; }\n",
        )
        .unwrap();
        fs::write(source.join("answer.test.js"),"import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport { answer } from './b.js';\ntest('answer',()=>assert.equal(answer(),3));\n").unwrap();
        let runs = t.path().join("runs");
        let controller = DevelopmentController::new(runs);
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "Repair both modules".into(),
            model: "small:3b".into(),
            fallback_models: vec!["strong:7b".into()],
            allow_model_escalation: true,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let observed = Arc::new(std::sync::Mutex::new(Vec::<(String, String, String)>::new()));
        let captured = observed.clone();
        controller.start_routed_with(request,std::collections::BTreeSet::from(["small:3b".into(),"strong:7b".into()]),Arc::new(move|model,kind,prompt,_|{
            captured.lock().unwrap().push((model.to_owned(),kind.to_owned(),prompt.to_owned()));
            let response=match (model,kind){
                ("small:3b","plan") if !prompt.contains("PLAN CORRECTION")=>r#"{"summary":"duplicate","tasks":[{"id":"one","title":"one","files":["a.js"],"dependencies":[]},{"id":"two","title":"two","files":["a.js"],"dependencies":["one"]}]}"#.into(),
                ("small:3b","plan")=>r#"{"summary":"cycle","tasks":[{"id":"b","title":"b","files":["b.js"],"dependencies":[]},{"id":"a","title":"a","files":["a.js"],"dependencies":["b"]}]}"#.into(),
                ("strong:7b","plan")=>{assert!(prompt.contains("PLAN_DEPENDENCY_CONFLICT")&&prompt.contains("b.js")&&prompt.contains("a.js"));r#"{"summary":"valid","tasks":[{"id":"a","title":"a","files":["a.js"],"dependencies":[]},{"id":"b","title":"b","files":["b.js"],"dependencies":["a"]}]}"#.into()},
                ("strong:7b","implement") if prompt.contains("ONLY AUTHORIZED PATH)\na.js")=>r#"{"summary":"a","changes":[{"path":"a.js","content":"export const a = 1;\n"}]}"#.into(),
                ("strong:7b","implement")=>r#"{"summary":"b","changes":[{"path":"b.js","content":"import { a } from './a.js';\nexport function answer(){ return a + 2; }\n"}]}"#.into(),
                _=>panic!("unexpected routed call {model} {kind}")
            };
            Ok(provider::Generation{model:model.into(),response,truncated:false,metrics:provider::InferenceMetrics{duration_ms:5,token_count:2,tokens_per_second:20.0,termination_reason:"stop".into()},prior:Vec::new()})
        })).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let terminal = loop {
            let view = controller.status();
            if matches!(view.status.as_str(), "COMPLETED" | "FAILED") {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            terminal.status, "COMPLETED",
            "error={:?} logs={:?}",
            terminal.error, terminal.logs
        );
        let observed = observed.lock().unwrap();
        assert_eq!(
            observed
                .iter()
                .map(|(model, kind, _)| (model.as_str(), kind.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("small:3b", "plan"),
                ("small:3b", "plan"),
                ("strong:7b", "plan"),
                ("strong:7b", "implement"),
                ("strong:7b", "implement")
            ]
        );
        assert!(
            terminal
                .logs
                .iter()
                .any(|line| line.contains("PLAN_TARGET_DUPLICATE"))
                && terminal
                    .logs
                    .iter()
                    .any(|line| line.contains("PLAN_DEPENDENCY_CONFLICT"))
        );
    }

    #[test]
    fn fully_expanded_mixed_dependency_cycle_is_rejected_before_queue_creation() {
        let t = Temp::new();
        let source = t.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("x.js"),
            "import { z } from './z.js';\nexport const x = z;\n",
        )
        .unwrap();
        fs::write(source.join("y.js"), "export const y = 1;\n").unwrap();
        fs::write(source.join("z.js"), "export const z = 1;\n").unwrap();
        let repository = super::intelligence::scan(&source).unwrap();
        let protected = std::collections::HashSet::new();
        let response = r#"{"summary":"mixed cycle","tasks":[{"id":"x","title":"x","files":["x.js"],"dependencies":[]},{"id":"y","title":"y","files":["y.js"],"dependencies":["x"]},{"id":"z","title":"z","files":["z.js"],"dependencies":["y"]}]}"#;
        let failure = match super::validate_expanded_plan(response, &repository, &protected) {
            Ok(_) => panic!("expanded cycle was accepted"),
            Err(failure) => failure,
        };
        assert_eq!(failure.code, "TASK_DEPENDENCY_CYCLE");
        assert!(
            failure.evidence.contains("x<-z")
                && failure.evidence.contains("y<-x")
                && failure.evidence.contains("z<-y")
        );
        assert!(failure.evidence.chars().count() <= 800);
        assert!(!source.join("project-state").exists());
    }

    #[test]
    fn durable_recovery_preserves_references_separately_from_cycle_safe_prerequisites() {
        let t = Temp::new();
        let source = t.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("a.js"),
            "import { b } from './b.js';\nexport const a = b;\n",
        )
        .unwrap();
        fs::write(
            source.join("b.js"),
            "import { a } from './a.js';\nexport const b = a;\n",
        )
        .unwrap();
        let repository = super::intelligence::scan(&source).unwrap();
        let protected = std::collections::HashSet::new();
        let response = r#"{"summary":"source cycle","tasks":[{"id":"a","title":"a","files":["a.js"],"dependencies":[]},{"id":"b","title":"b","files":["b.js"],"dependencies":["a"]}]}"#;
        let validated = super::validate_expanded_plan(response, &repository, &protected).unwrap();
        assert!(validated
            .durable_tasks
            .iter()
            .all(|task| task.dependencies.is_empty()));
        assert!(validated
            .durable_tasks
            .iter()
            .any(|task| !task.references.is_empty()));
        let project = autonomous::DurableProject::new(
            "run",
            "repair",
            "source",
            "tests",
            "local",
            validated.durable_tasks,
        );
        let restored = super::restored_execution_tasks(&project);
        assert!(restored.iter().all(|task| task.prerequisites.is_empty()));
        assert!(restored.iter().any(|task| !task.dependencies.is_empty()));
    }

    #[test]
    fn planning_conflict_evidence_is_bounded() {
        assert_eq!(
            super::compact_plan_evidence(&"x".repeat(900))
                .chars()
                .count(),
            800
        );
    }

    #[test]
    fn rejected_review_persists_exact_findings_without_discarding_verified_tasks() {
        let t = Temp::new();
        let root = t.path().join("project-state");
        let mut task = autonomous::DurableTask::queued("task-1", "verified task", "app.js", [], 1);
        task.status = autonomous::TaskStatus::Completed;
        task.checkpoint = Some("a".repeat(40));
        task.evidence = Some("tests=7;passed=7;failed=0;exit=0".into());
        let mut project = autonomous::DurableProject::new(
            "run",
            "objective",
            "source",
            "tests",
            "local",
            vec![task],
        );
        project.status = autonomous::ProjectStatus::Ready;
        let store = autonomous::DurableStore::create(&root, project.clone()).unwrap();
        let review = provider::ReviewResponse {
            summary: "The diff may use the wrong shipping basis".into(),
            approved: false,
            defects: vec!["shippingFee receives subtotal instead of netTotal".into()],
        };
        let blockers = super::persist_review_rejection(
            &store,
            &mut project,
            &review,
            &"b".repeat(40),
            "tests=7;passed=7;failed=0;exit=0",
            true,
        )
        .unwrap();
        assert_eq!(blockers, review.defects);
        let retained = store.load().unwrap();
        assert_eq!(retained.tasks[0].status, autonomous::TaskStatus::Completed);
        assert_eq!(
            retained.tasks[0].checkpoint.as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let record = retained.reviews.last().unwrap();
        assert_eq!(record.summary, review.summary);
        assert_eq!(record.defects, review.defects);
        assert_eq!(record.candidate_checkpoint, "b".repeat(40));
        assert_eq!(record.test_evidence, "tests=7;passed=7;failed=0;exit=0");
        assert!(record.context_complete);
        assert_eq!(record.resolution, "PENDING_EVIDENCE_CONFIRMATION");
    }

    #[test]
    fn complete_approval_marks_prior_review_claims_unconfirmed_and_retains_history() {
        let mut project = autonomous::DurableProject::new(
            "run",
            "objective",
            "source",
            "tests",
            "local",
            vec![autonomous::DurableTask::queued(
                "task-1",
                "task",
                "app.js",
                [],
                1,
            )],
        );
        project.reviews.push(autonomous::ReviewRecord {
            summary: "prior rejection".into(),
            approved: false,
            defects: vec!["unsupported claim".into()],
            candidate_checkpoint: "a".repeat(40),
            test_evidence: "tests=7;passed=7;failed=0;exit=0".into(),
            context_complete: false,
            resolution: "PENDING_EVIDENCE_CONFIRMATION".into(),
        });
        let approval = provider::ReviewResponse {
            summary: "Complete evidence confirms the candidate".into(),
            approved: true,
            defects: Vec::new(),
        };
        super::record_review_approval(
            &mut project,
            &approval,
            &"a".repeat(40),
            "tests=7;passed=7;failed=0;exit=0",
            true,
        );
        assert_eq!(project.reviews.len(), 2);
        assert_eq!(
            project.reviews[0].resolution,
            "UNCONFIRMED_AFTER_COMPLETE_CONTEXT_AND_FOCUSED_REGRESSION"
        );
        assert_eq!(
            project.reviews[1].resolution,
            "APPROVED_WITH_AUTHORITATIVE_EVIDENCE"
        );
    }

    #[test]
    fn incomplete_approval_preserves_prior_findings_and_blocks_completion() {
        let t = Temp::new();
        let mut project =
            autonomous::DurableProject::new("run", "objective", "source", "tests", "local", vec![]);
        project.reviews.push(autonomous::ReviewRecord {
            summary: "concrete finding".into(),
            approved: false,
            defects: vec!["unsafe branch remains".into()],
            candidate_checkpoint: "a".repeat(40),
            test_evidence: "tests=1;passed=1;failed=0;exit=0".into(),
            context_complete: true,
            resolution: "PENDING_EVIDENCE_CONFIRMATION".into(),
        });
        project.blockers.push("unsafe branch remains".into());
        let store =
            autonomous::DurableStore::create(&t.path().join("project-state"), project.clone())
                .unwrap();
        let approval = provider::ReviewResponse {
            summary: "truncated approval".into(),
            approved: true,
            defects: Vec::new(),
        };
        let blockers = super::persist_incomplete_review(
            &store,
            &mut project,
            &approval,
            &"b".repeat(40),
            "tests=1;passed=1;failed=0;exit=0",
        )
        .unwrap();
        assert!(blockers
            .iter()
            .any(|value| value == "unsafe branch remains"));
        assert!(blockers
            .iter()
            .any(|value| value.contains("context was incomplete")));
        assert_eq!(project.status, autonomous::ProjectStatus::Blocked);
        assert_eq!(
            project.reviews[0].resolution,
            "PENDING_EVIDENCE_CONFIRMATION"
        );
        assert_eq!(
            project.reviews[1].resolution,
            "INCOMPLETE_CONTEXT_REQUIRES_REVIEW"
        );
    }

    #[test]
    fn recovery_review_prompt_contains_authoritative_test_context_and_is_bounded() {
        let t = Temp::new();
        let work = t.path().join("work");
        fs::create_dir(&work).unwrap();
        fs::write(
            work.join("order.test.js"),
            "test('shipping uses the accepted threshold',()=>assert.equal(orderTotal(),108));\n",
        )
        .unwrap();
        let test = workspace::TestSpec {
            label: "Node test runner".into(),
            files: vec![workspace::TestFile {
                path: "order.test.js".into(),
                bytes: 75,
                sha256: "digest".into(),
            }],
            source_probe: "package.json".into(),
            profile: profile::VerificationProfile::Node,
            image_reference: "docker.io/library/node:24-bookworm-slim".into(),
            commands: vec![vec!["node".into(), "--test".into()]],
        };
        let evidence = verified_result(true);
        let prompt = super::review_prompt(
            "compose the total",
            &["total.js".into()],
            &"diff --git a/total.js b/total.js\n+shippingFee(subtotal)\n".repeat(80),
            &work,
            &test,
            &evidence,
        );
        assert!(prompt.contains("shipping uses the accepted threshold"));
        assert!(prompt.contains("passed=1") && prompt.contains("failed=0"));
        assert!(
            prompt.contains("unsupported claim")
                && prompt.contains("concrete source or objective evidence")
        );
        assert!(
            prompt.len() <= 6 * 1024,
            "prompt was {} bytes",
            prompt.len()
        );
    }

    #[test]
    fn review_context_reports_incomplete_when_objective_tests_or_diff_are_truncated() {
        let t = Temp::new();
        let work = t.path().join("work");
        fs::create_dir(&work).unwrap();
        fs::write(
            work.join("order.test.js"),
            "test('complete review',()=>assert.equal(1,1));\n",
        )
        .unwrap();
        let test = workspace::TestSpec {
            label: "Node test runner".into(),
            files: vec![workspace::TestFile {
                path: "order.test.js".into(),
                bytes: 48,
                sha256: "digest".into(),
            }],
            source_probe: "package.json".into(),
            profile: profile::VerificationProfile::Node,
            image_reference: "docker.io/library/node:24-bookworm-slim".into(),
            commands: vec![vec!["node".into(), "--test".into()]],
        };
        let evidence = verified_result(true);
        let complete = super::review_context(
            "small objective",
            &["total.js".into()],
            "diff --git a/total.js b/total.js\n+ok\n",
            &work,
            &test,
            &evidence,
        );
        assert!(complete.complete);
        assert!(complete.prompt.contains("complete review"));
        let truncated = super::review_context(
            &"objective".repeat(300),
            &["total.js".into()],
            &"+large diff\n".repeat(2_000),
            &work,
            &test,
            &evidence,
        );
        assert!(!truncated.complete);
        assert!(truncated.prompt.len() <= 6 * 1024);
    }

    #[test]
    fn scalable_review_partitions_large_diffs_with_complete_per_file_coverage() {
        let t = Temp::new();
        let work = t.path().join("work");
        fs::create_dir(&work).unwrap();
        fs::write(
            work.join("acceptance.test.js"),
            "test('all modules',()=>{});\n",
        )
        .unwrap();
        let test = workspace::TestSpec {
            label: "test".into(),
            files: vec![workspace::TestFile {
                path: "acceptance.test.js".into(),
                bytes: 31,
                sha256: "a".repeat(64),
            }],
            source_probe: "package.json".into(),
            profile: profile::VerificationProfile::Node,
            image_reference: "docker.io/library/node:24-bookworm-slim".into(),
            commands: vec![vec!["node".into(), "--test".into()]],
        };
        let diff = format!(
            "diff --git a/src/a.js b/src/a.js\n{}diff --git a/src/b.js b/src/b.js\n{}",
            "+a\n".repeat(2_000),
            "+b\n".repeat(2_000)
        );
        let result = verified_result(true);
        let contexts = super::review_contexts(
            "repair both modules",
            &["src/a.js".into(), "src/b.js".into()],
            &diff,
            &test,
            &result,
        )
        .unwrap();
        assert!(contexts.len() >= 4);
        assert!(contexts
            .iter()
            .all(|context| context.complete && context.prompt.len() <= 6 * 1024));
        assert!(
            contexts.iter().any(|context| context.scope == "src/a.js")
                && contexts.iter().any(|context| context.scope == "src/b.js")
        );
        let rebuilt_a = contexts
            .iter()
            .filter(|context| context.scope == "src/a.js")
            .map(|context| context.diff_chunk.as_str())
            .collect::<String>();
        assert_eq!(
            rebuilt_a,
            format!("diff --git a/src/a.js b/src/a.js\n{}", "+a\n".repeat(2_000))
        );
    }

    #[test]
    fn cancellation_priority_revokes_a_completed_terminal_view() {
        let mut view = super::DevelopmentView {
            status: "COMPLETED".into(),
            phase: "done".into(),
            report: Some("success".into()),
            rollback_available: true,
            ..super::DevelopmentView::default()
        };
        super::apply_cancellation_priority(&mut view, true);
        assert_eq!(view.status, "CANCELLED");
        assert_eq!(view.phase, "Cancelled; no success report published");
        assert!(view.report.is_none());
        assert!(view.evidence.is_none());
        assert!(!view.rollback_available);
    }

    #[test]
    fn cancellation_priority_replaces_durable_completion_and_invalidates_its_evidence() {
        let t = Temp::new();
        let root = t.path().join("run");
        let mut project =
            autonomous::DurableProject::new("run", "objective", "source", "tests", "local", vec![]);
        project.status = autonomous::ProjectStatus::Completed;
        project.final_evidence_valid = true;
        project.final_evidence_digest = Some("digest".into());
        let store = autonomous::DurableStore::create(&root.join("project-state"), project).unwrap();
        let view = super::DevelopmentView {
            status: "CANCELLED".into(),
            run_id: Some("run".into()),
            ..super::DevelopmentView::default()
        };
        super::persist_terminal_project_state(&root, &view);
        let restored = store.load().unwrap();
        assert_eq!(restored.status, autonomous::ProjectStatus::Cancelled);
        assert!(!restored.final_evidence_valid);
        assert!(restored.final_evidence_digest.is_none());
        assert!(restored
            .blockers
            .iter()
            .any(|value| value.contains("cancellation won")));
    }

    #[test]
    fn verified_completion_requires_explicit_approval_before_non_overwriting_export() {
        let t = Temp::new();
        let runs = t.path().join("runs");
        let run_id = Uuid::new_v4().to_string();
        let run_root = runs.join(&run_id);
        let work = run_root.join("workspace");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("package.json"), "{\"type\":\"module\"}\n").unwrap();
        fs::write(work.join("app.js"), "export const answer = 41;\n").unwrap();
        fs::write(work.join("app.test.js"), "test('answer',()=>{});\n").unwrap();
        let points = checkpoint::Checkpoints::create(&work, &run_root).unwrap();
        fs::write(work.join("app.js"), "export const answer = 42;\n").unwrap();
        let candidate = points.candidate(&work).unwrap();
        let controller = DevelopmentController::new(runs.clone());
        {
            let mut state = controller.state.lock().unwrap();
            state.view = super::DevelopmentView {
                status: "COMPLETED".into(),
                phase: "verified".into(),
                run_id: Some(run_id.clone()),
                workspace_path: Some(work.to_string_lossy().into_owned()),
                project_path: Some(t.path().join("source").to_string_lossy().into_owned()),
                candidate_checkpoint: Some(candidate.commit.clone()),
                diff: Some(candidate.diff.clone()),
                evidence: Some(super::CompletionEvidence {
                    baseline: verified_result(false).evidence,
                    candidate: workspace::TestEvidence {
                        tests: 2,
                        passed: 1,
                        failed: 0,
                        skipped: 1,
                        todo: 0,
                        cancelled: 0,
                        exit_code: 0,
                    },
                    baseline_isolation: verified_result(false).isolation,
                    candidate_isolation: verified_result(true).isolation,
                    tests_immutable: true,
                    source_manifest_verified: true,
                    baseline_checkpoint: points.baseline.clone(),
                    candidate_checkpoint: candidate.commit.clone(),
                    diff_sha256: candidate.diff_sha256.clone(),
                    rollback_verified: false,
                }),
                ..super::DevelopmentView::default()
            };
        }
        let export = t.path().join("exported");
        assert_eq!(
            controller
                .export(&run_id, export.to_string_lossy().into_owned())
                .unwrap_err()
                .code,
            "EXPORT_NOT_APPROVED"
        );
        fs::write(
            work.join("unreviewed.txt"),
            "not part of the verified candidate\n",
        )
        .unwrap();
        assert_eq!(
            controller.approve(&run_id).unwrap_err().code,
            "APPROVAL_EVIDENCE_REJECTED"
        );
        points.restore(&work, &candidate.commit).unwrap();
        let approved = controller.approve(&run_id).unwrap();
        assert!(approved.approved);
        assert!(approved.approval_sha256.is_some());
        fs::write(work.join("app.js"), "export const answer = 9000;\n").unwrap();
        assert_eq!(
            controller
                .export(&run_id, export.to_string_lossy().into_owned())
                .unwrap_err()
                .code,
            "EXPORT_EVIDENCE_REJECTED"
        );
        points.restore(&work, &candidate.commit).unwrap();
        let exported = controller
            .export(&run_id, export.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(
            exported.export_path.as_deref(),
            Some(export.to_string_lossy().as_ref())
        );
        assert_eq!(
            fs::read_to_string(export.join("app.js")).unwrap(),
            "export const answer = 42;\n"
        );
        assert_eq!(
            controller
                .export(&run_id, export.to_string_lossy().into_owned())
                .unwrap_err()
                .code,
            "EXPORT_DESTINATION_EXISTS"
        );
    }

    #[test]
    fn completed_evidence_and_owner_approval_survive_controller_restart() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let runs = t.path().join("runs");
        let calls = AtomicUsize::new(0);
        let completed = super::run_workflow_for_test(
            &source,
            &runs,
            "Make answer return 42",
            "synthetic",
            Arc::new(AtomicBool::new(false)),
            |kind, _| {
                Ok(match (calls.fetch_add(1,Ordering::SeqCst),kind){(0,"plan")=>r#"{"summary":"fix","tasks":[{"id":"app","title":"fix","files":["app.js"],"dependencies":[]}]}"#.into(),(1,"implement")=>r#"{"summary":"fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),other=>panic!("unexpected provider call: {other:?}")})
            },
        );
        assert_eq!(completed.status, "COMPLETED", "{:?}", completed.error);
        let run_id = completed.run_id.unwrap();
        let controller = DevelopmentController::new(runs.clone());
        let restored = controller.status();
        assert_eq!(restored.status, "COMPLETED");
        assert!(restored.evidence.is_some());
        assert!(restored.diff.is_some());
        assert!(!restored.approved);
        controller.approve(&run_id).unwrap();
        drop(controller);
        let controller = DevelopmentController::new(runs);
        let restored = controller.status();
        assert!(restored.approved);
        assert!(restored.approval_sha256.is_some());
        let export = t.path().join("restored-export");
        controller
            .export(&run_id, export.to_string_lossy().into_owned())
            .unwrap();
        assert!(export.join("app.js").is_file());
    }

    #[test]
    fn production_router_retries_timeout_on_authorized_fallback() {
        let installed =
            std::collections::BTreeSet::from(["small:3b".to_string(), "strong:7b".to_string()]);
        let policy =
            autonomous::ModelPolicy::new("small:3b", vec!["strong:7b".into()], true, 1, 2).unwrap();
        let router =
            std::sync::Mutex::new(autonomous::ModelRouter::new(policy, &installed).unwrap());
        let calls = AtomicUsize::new(0);
        let generation = super::routed_generate_with(
            &router,
            None,
            "review",
            "prompt",
            &AtomicBool::new(false),
            Instant::now() + Duration::from_secs(30),
            None,
            |model, _prompt, _| {
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Err("TIMEOUT");
                }
                Ok(provider::Generation {
                    model: model.into(),
                    response: r#"{"summary":"ok","approved":true,"defects":[]}"#.into(),
                    truncated: false,
                    metrics: provider::InferenceMetrics {
                        duration_ms: 5,
                        token_count: 1,
                        tokens_per_second: 10.0,
                        termination_reason: "stop".into(),
                    },
                    prior: Vec::new(),
                })
            },
        )
        .unwrap();
        assert_eq!(generation.model, "strong:7b");
        assert_eq!(generation.prior.len(), 1);
        assert_eq!(generation.prior[0].outcome, "timeout");
    }

    #[test]
    fn inference_log_contains_metrics_but_not_generated_source() {
        let secret = "export const privateSource = true;";
        let generation = provider::Generation {
            model: "local:test".into(),
            response: secret.into(),
            truncated: false,
            metrics: provider::InferenceMetrics {
                duration_ms: 12_345,
                token_count: 77,
                tokens_per_second: 6.24,
                termination_reason: "stop".into(),
            },
            prior: Vec::new(),
        };
        let mut view = super::DevelopmentView::default();
        super::log_inference(&mut view, "planning", &generation, &mut |_| {});
        let line = view.logs.last().unwrap();
        assert!(
            line.contains("duration=12345 ms")
                && line.contains("tokens=77")
                && line.contains("speed=6.24 tokens/sec")
                && line.contains("termination=stop")
        );
        assert!(!line.contains(secret));
    }

    /// "Build" and "Test in the sandbox", in a real container.
    #[test]
    #[ignore = "requires the owner-context Ubuntu-24.04 rootless Podman runtime"]
    fn podman_runtime_runs_adapter_commands_and_stops_them() {
        let t = Temp::new();
        let (good, bad, slow) = (t.path().join("good"), t.path().join("bad"), t.path().join("slow"));
        node_fixture(&good, 41);
        node_fixture(&bad, 42);
        node_fixture(&slow, 41);
        // It writes into its copy, tries the network, and looks for the owner's files.
        fs::write(good.join("app.test.js"), "import test from 'node:test';import assert from 'node:assert/strict';import fs from 'node:fs';import net from 'node:net';test('answer',async()=>{assert.throws(()=>fs.writeFileSync('app.js','x'));assert.equal(fs.existsSync('/home/dakzo'),false);assert.equal(process.getuid()===0,false);const e=await new Promise(r=>net.connect(80,'1.1.1.1').on('error',r).on('connect',()=>r(null)));assert.ok(e)});\n").unwrap();
        fs::write(slow.join("app.test.js"), "import test from 'node:test';test('waits',()=>new Promise(r=>setTimeout(r,60000)));\n").unwrap();
        let base = t.path().join("runs");
        super::isolation::recover_owned(&base).unwrap();
        let coder = super::DevelopmentController::new(base);
        let command = [vec!["npm".to_owned(), "test".to_owned()]];
        let go = |p: &Path, cancel: &Arc<AtomicBool>| coder.run_adapter(p, &command, cancel);
        let ok = go(&good, &Arc::new(AtomicBool::new(false))).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(ok.exit_code == 0 && ok.output.contains("answer"), "{}", ok.output);
        let no = go(&bad, &Arc::new(AtomicBool::new(false))).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(no.exit_code != 0 && no.output.contains("failing tests"), "{}", no.output);
        let cancel = Arc::new(AtomicBool::new(false));
        let began = Instant::now();
        let end = std::thread::scope(|s| {
            s.spawn(|| { std::thread::sleep(Duration::from_secs(25)); cancel.store(true, Ordering::Release) });
            go(&slow, &cancel)
        });
        assert!(end.is_err() && began.elapsed() < Duration::from_secs(55), "{:?}", began.elapsed());
        assert_eq!(super::isolation::recover_owned(&t.path().join("runs")).unwrap(), Vec::<String>::new());
        assert_eq!(fs::read_to_string(good.join("app.js")).unwrap(), "export function answer(){return 41}\n");
    }

    /// Python in its own image, behind the same walls.
    #[test]
    #[ignore = "requires the owner-context Ubuntu-24.04 rootless Podman runtime with localhost/dakzo/python-build:1"]
    fn podman_runtime_runs_python_behind_the_same_walls() {
        let t = Temp::new();
        let (good, bad) = (t.path().join("good"), t.path().join("bad"));
        for (at, n) in [(&good, 41), (&bad, 42)] {
            fs::create_dir_all(at.join("tests")).unwrap();
            fs::create_dir_all(at.join("app")).unwrap();
            fs::write(at.join("requirements.txt"), "# none\n").unwrap();
            fs::write(at.join("app/__init__.py"), "def answer():\n    return 41\n").unwrap();
            fs::write(at.join("tests/__init__.py"), "").unwrap();
            fs::write(at.join("tests/test_app.py"), format!("import os\nimport socket\nimport unittest\n\nfrom app import answer\n\n\nclass App(unittest.TestCase):\n    def test_answer(self):\n        self.assertEqual(answer(), {n})\n\n    def test_walls(self):\n        self.assertEqual(os.getuid(), 1000)\n        self.assertFalse(os.path.exists('/home/dakzo'))\n        with self.assertRaises(OSError):\n            open('/workspace/app/__init__.py', 'w')\n        with self.assertRaises(OSError):\n            socket.create_connection(('1.1.1.1', 80), 3)\n")).unwrap();
        }
        let base = t.path().join("runs");
        super::isolation::recover_owned(&base).unwrap();
        let coder = super::DevelopmentController::new(base);
        let go = |p: &Path, words: &str| coder.run_adapter(p, &[words.split(' ').map(str::to_owned).collect()], &Arc::new(AtomicBool::new(false))).unwrap_or_else(|e| panic!("{e:?}"));
        let ok = go(&good, "python -m pytest");
        assert!(ok.exit_code == 0 && ok.output.contains("tests/test_app.py::App::test_walls PASSED") && ok.image == "localhost/dakzo/python-build:1", "{}", ok.output);
        let no = go(&bad, "python -m unittest tests/test_app.py");
        assert!(no.exit_code == 1 && no.output.contains("AssertionError: 41 != 42") && no.output.contains("failures=1"), "{}", no.output);
        assert_eq!(super::isolation::recover_owned(&t.path().join("runs")).unwrap(), Vec::<String>::new());
    }

    #[test]
    #[ignore = "requires the owner-context Ubuntu-24.04 rootless Podman runtime"]
    fn podman_runtime_completes_complete_red_to_green_workflow() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let inspection = workspace::inspect_project(&source).unwrap();
        let runs = t.path().join("runs");
        let run_id = Uuid::new_v4().to_string();
        let calls = AtomicUsize::new(0);
        let verifier = super::production_verifier();
        // Like the controller at its start: it registers this installation and
        // clears what an earlier one left behind.
        super::isolation::recover_owned(&runs).unwrap();
        let view = super::run_workflow(&mut ||true,
            &source,
            &runs,
            "Make answer return 42",
            "qwen2.5-coder:1.5b",
            inspection.test,
            &inspection.source_manifest_sha256,
            run_id.clone(),
            None,
            false,
            super::WORKFLOW_TIMEOUT,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            |_, _| {
                Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Return the expected answer","tasks":[{"title":"Fix answer","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Fixed answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")
            })
            },
            move |run_root, work, test, probe, cancel, timeout, sequence| {
                verifier(run_root, work, test, probe, cancel, timeout, sequence)
            },
            |_| {},
        );
        assert_eq!(view.status, "COMPLETED", "{:?}", view.error);
        let evidence = view.evidence.unwrap();
        assert_eq!(evidence.baseline.failed, 1);
        assert_eq!(evidence.candidate.passed, 1);
        assert!(evidence.tests_immutable && evidence.source_manifest_verified);
        for isolation in [&evidence.baseline_isolation, &evidence.candidate_isolation] {
            assert_eq!(isolation.mechanism, "Rootless Podman in WSL 2");
            assert!(
                isolation.rootless
                    && isolation.project_staged_in_linux
                    && isolation.project_read_only
                    && isolation.tests_read_only
            );
            assert!(
                isolation.writable_tmpfs
                    && isolation.network_disabled
                    && isolation.capabilities_dropped
                    && isolation.no_new_privileges
                    && isolation.environment_sanitized
            );
            assert_eq!(isolation.memory_limit_bytes, 268435456);
            assert_eq!(isolation.cpu_limit_nanos, 2_000_000_000);
            assert_eq!(isolation.pids_limit, 64);
            assert!(isolation.container_cleanup_verified && isolation.linux_stage_cleanup_verified);
            assert_eq!(isolation.node_version, "v24.23.0");
        }
        let evidence_root = runs.join(&run_id).join("execution-evidence");
        for file in [
            "podman-backend.json",
            "test-0.inspect.json",
            "test-0.stdout",
            "test-0.stderr",
            "test-0.preflight.json",
            "test-0.containment.json",
            "test-1.inspect.json",
            "test-1.stdout",
            "test-1.stderr",
            "test-1.preflight.json",
            "test-1.containment.json",
        ] {
            assert!(evidence_root.join(file).is_file(), "missing {file}");
        }
        assert_eq!(
            fs::read_to_string(source.join("app.js")).unwrap(),
            "export function answer(){return 41}\n"
        );
    }

    #[test]
    #[ignore = "requires installed qwen2.5-coder:3b (or DAKZO_OWNER_ACCEPTANCE_MODEL=qwen2.5-coder:7b), real Ollama, and owner-context production Podman"]
    fn owner_qwen3b_sequential_phase2_in_production_podman() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("phase2-node");
        let model = std::env::var("DAKZO_OWNER_ACCEPTANCE_MODEL")
            .unwrap_or_else(|_| "qwen2.5-coder:3b".into());
        assert!(
            matches!(model.as_str(), "qwen2.5-coder:3b" | "qwen2.5-coder:7b"),
            "owner acceptance model must be the default 3b or stronger installed 7b model"
        );
        let request_timeout = if model == "qwen2.5-coder:7b" {
            Duration::from_secs(300)
        } else {
            Duration::from_secs(180)
        };
        let inspection = workspace::inspect_project(&source).unwrap();
        let original_manifest = inspection.source_manifest_sha256.clone();
        let t = Temp::new();
        let cancel = Arc::new(AtomicBool::new(false));
        let provider_cancel = cancel.clone();
        let deadline = Instant::now() + super::WORKFLOW_TIMEOUT;
        let generation_model = model.clone();
        provider::ensure_model_available(&model, &cancel).unwrap();
        super::isolation::recover_owned(&t.path().join("runs")).unwrap();
        let verifier = super::production_verifier();
        let view=super::run_workflow(&mut ||true,&source,&t.path().join("runs"),"Make catalog lookup case insensitive, calculate discounted quantity totals, and format order summaries as currency.",&model,inspection.test,&inspection.source_manifest_sha256,Uuid::new_v4().to_string(),None,false,super::WORKFLOW_TIMEOUT,cancel,Arc::new(AtomicBool::new(false)),Arc::new(AtomicBool::new(false)),
            // Word about an answer that did not help goes to the choice of models, which
            // this test does not have; it is no question to the model.
            move|kind,prompt|if kind.starts_with("feedback-"){Ok(provider::Generation::synthetic("{}".into()))}else{provider::generate(&generation_model,kind,prompt,&provider_cancel,(Instant::now()+request_timeout).min(deadline))},
            move|run_root,work,test,probe,cancel,timeout,sequence|verifier(run_root,work,test,probe,cancel,timeout,sequence),|view|println!("status={} progress={} task={}/{} phase={}",view.status,view.progress,view.task_index,view.task_total,view.phase));
        assert_eq!(
            view.status, "COMPLETED",
            "error={:?} logs={:?}",
            view.error, view.logs
        );
        assert_eq!(
            view.changed_files,
            vec!["src/catalog.js", "src/pricing.js", "src/summary.js"]
        );
        assert_eq!(view.task_total, 3);
        let evidence = view.evidence.unwrap();
        assert_eq!(evidence.candidate.passed, 3);
        assert_eq!(evidence.candidate.failed, 0);
        assert!(
            evidence.candidate_isolation.rootless
                && evidence.candidate_isolation.container_cleanup_verified
                && evidence.candidate_isolation.linux_stage_cleanup_verified
        );
        assert!(workspace::verify_source_manifest(&source, &original_manifest).unwrap());
    }

    #[test]
    fn phase3_fixture_executes_dependency_batches_and_persists_every_task_checkpoint() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("phase3-node");
        let inspection = workspace::inspect_project(&source).unwrap();
        let original_manifest = inspection.source_manifest_sha256.clone();
        let t = Temp::new();
        let calls = AtomicUsize::new(0);
        let responses=vec![
            r#"{"summary":"Implement order pipeline","tasks":[{"id":"core","title":"Correct core calculations","files":["src/normalize.js","src/subtotal.js","src/discount.js","src/tax.js","src/shipping.js"],"dependencies":[]},{"id":"total","title":"Compose total","files":["src/total.js"],"dependencies":["core"]},{"id":"receipt","title":"Format receipt","files":["src/receipt.js"],"dependencies":["total"]}]}"#.to_string(),
            serde_json::json!({"summary":"Normalize SKU","changes":[{"path":"src/normalize.js","content":"export function normalizeSku(value) {\n  return value.trim().toUpperCase();\n}\n"}]}).to_string(),
            serde_json::json!({"summary":"Use quantity","changes":[{"path":"src/subtotal.js","content":"export function lineSubtotal(price, quantity) {\n  return price * quantity;\n}\n"}]}).to_string(),
            serde_json::json!({"summary":"Gold discount","changes":[{"path":"src/discount.js","content":"export function discountRate(customerTier) {\n  return customerTier === 'gold' ? 0.1 : 0;\n}\n"}]}).to_string(),
            serde_json::json!({"summary":"EU tax","changes":[{"path":"src/tax.js","content":"export function taxRate(region) {\n  return region === 'EU' ? 0.2 : 0;\n}\n"}]}).to_string(),
            serde_json::json!({"summary":"Threshold shipping","changes":[{"path":"src/shipping.js","content":"export function shippingFee(netTotal) {\n  return netTotal >= 100 ? 0 : 10;\n}\n"}]}).to_string(),
            serde_json::json!({"summary":"Compose total","changes":[{"path":"src/total.js","content":"import { lineSubtotal } from './subtotal.js';\nimport { discountRate } from './discount.js';\nimport { taxRate } from './tax.js';\nimport { shippingFee } from './shipping.js';\n\nexport function orderTotal(price, quantity, customerTier, region) {\n  const subtotal = lineSubtotal(price, quantity);\n  const discounted = subtotal * (1 - discountRate(customerTier));\n  const taxed = discounted * (1 + taxRate(region));\n  return taxed + shippingFee(subtotal);\n}\n"}]}).to_string(),
            serde_json::json!({"summary":"Format receipt","changes":[{"path":"src/receipt.js","content":"import { normalizeSku } from './normalize.js';\nimport { orderTotal } from './total.js';\n\nexport function formatReceipt(sku, price, quantity, customerTier, region) {\n  return `${normalizeSku(sku)}: $${orderTotal(price, quantity, customerTier, region).toFixed(2)}`;\n}\n"}]}).to_string(),
            r#"{"summary":"The seven-file diff matches the objective and verified tests","approved":true,"defects":[]}"#.to_string(),
            r#"{"summary":"The seven-file diff matches the objective and verified tests","approved":true,"defects":[]}"#.to_string(),
            r#"{"summary":"The seven-file diff matches the objective and verified tests","approved":true,"defects":[]}"#.to_string(),
            r#"{"summary":"The seven-file diff matches the objective and verified tests","approved":true,"defects":[]}"#.to_string(),
            r#"{"summary":"The seven-file diff matches the objective and verified tests","approved":true,"defects":[]}"#.to_string(),
            r#"{"summary":"The seven-file diff matches the objective and verified tests","approved":true,"defects":[]}"#.to_string(),
            r#"{"summary":"The seven-file diff matches the objective and verified tests","approved":true,"defects":[]}"#.to_string(),
        ];
        let view = super::run_workflow_for_test(
            &source,
            &t.path().join("runs"),
            "Implement the complete order pipeline",
            "synthetic",
            Arc::new(AtomicBool::new(false)),
            |_, _| Ok(responses[calls.fetch_add(1, Ordering::SeqCst)].clone()),
        );
        assert_eq!(view.status, "COMPLETED", "{:?}", view.error);
        assert_eq!(view.task_total, 7);
        assert_eq!(view.batch_total, 3);
        assert_eq!(view.changed_files.len(), 7);
        assert_eq!(calls.load(Ordering::SeqCst), 15);
        assert_eq!(
            view.task_queue
                .iter()
                .filter(|task| task.batch == Some(1))
                .count(),
            5
        );
        assert_eq!(
            view.task_queue
                .iter()
                .filter(|task| task.batch == Some(2))
                .count(),
            1
        );
        assert_eq!(
            view.task_queue
                .iter()
                .filter(|task| task.batch == Some(3))
                .count(),
            1
        );
        assert!(view
            .task_queue
            .iter()
            .all(|task| task.status == autonomous::TaskStatus::Completed
                && task.checkpoint.is_some()
                && task.evidence.is_some()));
        assert!(workspace::verify_source_manifest(&source, &original_manifest).unwrap());
    }

    #[test]
    #[ignore = "requires an owner-prepared disposable DAKZO copy, real local Ollama, and production rootless Podman profiles"]
    fn owner_phase4_self_development_in_production_controller() {
        let source = PathBuf::from(
            std::env::var("DAKZO_PHASE4_SELF_DEV_SOURCE")
                .expect("owner harness must provide the disposable DAKZO source copy"),
        );
        let evidence_root = PathBuf::from(
            std::env::var("DAKZO_PHASE4_SELF_DEV_RUNS")
                .expect("owner harness must provide a persistent evidence directory"),
        );
        let model = std::env::var("DAKZO_OWNER_ACCEPTANCE_MODEL")
            .unwrap_or_else(|_| "qwen2.5-coder:3b".into());
        let budget_seconds = std::env::var("DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(autonomous::DEFAULT_PROJECT_BUDGET_SECONDS);
        fs::create_dir_all(&evidence_root).unwrap();
        let inspection = workspace::inspect_project(&source).unwrap();
        let original_manifest = inspection.source_manifest_sha256.clone();
        assert_eq!(inspection.test.profile, profile::VerificationProfile::Tauri);
        assert_eq!(inspection.test.commands.len(), 5);

        let controller = DevelopmentController::new(evidence_root.clone());
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "In src/development.ts, implement and export verificationPlatformNotice(profile: string): string. Return exactly 'Linux verification does not verify Windows-specific Rust/Tauri behavior.' for TAURI and CARGO (case-insensitive), and return an empty string for other profiles. Make the smallest targeted source edit required by the immutable acceptance test; do not change tests, manifests, configuration, build scripts, or dependencies.".into(),
            model: model.clone(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: Some(budget_seconds),
            recovery_run_id: None,
        };
        controller.start(request).unwrap();
        let deadline = Instant::now() + Duration::from_secs(budget_seconds + 5 * 60);
        let mut last = String::new();
        let view = loop {
            let view = controller.status();
            let status = format!(
                "{}:{}:{}:{}",
                view.status, view.progress, view.task_index, view.phase
            );
            if status != last {
                println!(
                    "phase4-selfdev status={} progress={} task={}/{} phase={}",
                    view.status, view.progress, view.task_index, view.task_total, view.phase
                );
                last = status;
            }
            if matches!(
                view.status.as_str(),
                "COMPLETED" | "FAILED" | "CANCELLED" | "INTERRUPTED"
            ) {
                break view;
            }
            assert!(
                Instant::now() < deadline,
                "self-development exceeded its finite project budget and shutdown margin"
            );
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            view.status,
            "COMPLETED",
            "error={:?}\n{}",
            view.error,
            view.logs.join("\n")
        );
        assert_eq!(view.changed_files, vec!["src/development.ts"]);
        assert!(view.evidence.as_ref().is_some_and(|evidence| {
            evidence.tests_immutable
                && evidence.source_manifest_verified
                && evidence.candidate.failed == 0
                && evidence.candidate.exit_code == 0
                && evidence.candidate_isolation.network_disabled
                && evidence.candidate_isolation.project_read_only
        }));
        let workspace = PathBuf::from(view.workspace_path.as_deref().unwrap());
        let generated = fs::read_to_string(workspace.join("src/development.ts")).unwrap();
        assert!(generated.contains("verificationPlatformNotice"));
        assert!(workspace::verify_source_manifest(&source, &original_manifest).unwrap());
        let run_id = view.run_id.clone().unwrap();
        let approved = controller.approve(&run_id).unwrap();
        assert!(approved.approved && approved.approval_sha256.is_some());
        drop(controller);
        let restarted = DevelopmentController::new(evidence_root.clone());
        let restored = restarted.status();
        assert_eq!(restored.status, "COMPLETED");
        assert!(restored.approved && restored.approval_sha256.is_some());
        let export = evidence_root.join("approved-export");
        let exported = restarted
            .export(&run_id, export.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(
            exported.export_path.as_deref(),
            Some(export.to_string_lossy().as_ref())
        );
        assert!(fs::read_to_string(export.join("src/development.ts"))
            .unwrap()
            .contains("verificationPlatformNotice"));
        println!(
            "phase4-selfdev completed, approved, restored, and exported run={} workspace={} export={}",
            run_id,
            workspace.display(),
            export.display()
        );
    }

    #[test]
    #[ignore = "requires real local Ollama and owner-context production rootless Podman"]
    fn owner_phase3_multibatch_in_production_podman() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("phase3-node");
        let model = std::env::var("DAKZO_OWNER_ACCEPTANCE_MODEL")
            .unwrap_or_else(|_| "qwen2.5-coder:3b".into());
        let inspection = workspace::inspect_project(&source).unwrap();
        let original_manifest = inspection.source_manifest_sha256.clone();
        assert_eq!(
            inspection
                .repository
                .files
                .iter()
                .filter(|file| file.path.starts_with("src/"))
                .count(),
            7
        );
        let fallback = std::env::var("DAKZO_OWNER_ACCEPTANCE_FALLBACK_MODEL")
            .ok()
            .filter(|value| value != &model);
        let budget_seconds = std::env::var("DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(autonomous::DEFAULT_PROJECT_BUDGET_SECONDS);
        let evidence_root = PathBuf::from(
            std::env::var("DAKZO_OWNER_ACCEPTANCE_RUNS")
                .expect("owner harness must provide a persistent evidence directory"),
        );
        fs::create_dir_all(&evidence_root).unwrap();
        let controller = DevelopmentController::new(evidence_root);
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request=StartRequest{api_version:1,authorization_token:prepared.authorization_token,objective:"Implement the complete order pipeline: normalize SKUs, calculate quantity subtotal, customer discount, regional tax and threshold shipping, compose the final order total, and format the receipt exactly as required by the immutable acceptance tests.".into(),model:model.clone(),fallback_models:fallback.clone().into_iter().collect(),allow_model_escalation:fallback.is_some(),project_budget_seconds:Some(budget_seconds),recovery_run_id:None};
        controller.start(request).unwrap();
        let deadline = Instant::now() + Duration::from_secs(budget_seconds + 5 * 60);
        let mut last_status = None;
        let mut emitted_logs = 0usize;
        let view = loop {
            let view = controller.status();
            let status = (
                view.status.clone(),
                view.current_role,
                view.batch_index,
                view.batch_total,
                view.task_index,
                view.task_total,
                view.progress,
                view.phase.clone(),
            );
            if last_status.as_ref() != Some(&status) {
                let budget = view.budget.as_ref();
                println!("status={} model={} role={:?} batch={}/{} tasks={}/{} elapsed={:.1}s remaining={:.1}s progress={} phase={}",view.status,view.selected_model.as_deref().unwrap_or(&model),view.current_role,view.batch_index,view.batch_total,view.completed_task_count,view.task_total,budget.map_or(0.0,|value|value.elapsed_ms as f64/1000.0),budget.map_or(0.0,|value|value.remaining_ms as f64/1000.0),view.progress,view.phase);
                last_status = Some(status)
            }
            for event in view.logs.iter().skip(emitted_logs).filter(|line| {
                line.starts_with("Inference ")
                    || line.contains("rejected")
                    || line.contains("correction")
                    || line.contains("fallback")
                    || line.contains("Plan accepted")
            }) {
                println!("event={event}")
            }
            emitted_logs = view.logs.len();
            if matches!(
                view.status.as_str(),
                "COMPLETED" | "FAILED" | "CANCELLED" | "INTERRUPTED"
            ) {
                break view;
            }
            assert!(Instant::now()<deadline,"production controller exceeded the authorized project budget plus the finite shutdown margin");
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            view.status,
            "COMPLETED",
            "error={:?}\n{}",
            view.error,
            view.logs.join("\n")
        );
        assert_eq!(
            view.changed_files.len(),
            7,
            "live acceptance must verify all seven source files"
        );
        assert!(view.batch_total > 1);
        assert!(view
            .task_queue
            .iter()
            .all(|task| task.status == autonomous::TaskStatus::Completed
                && task.checkpoint.is_some()
                && task.evidence.is_some()));
        assert!(view
            .evidence
            .as_ref()
            .is_some_and(|evidence| evidence.tests_immutable
                && evidence.source_manifest_verified
                && evidence.candidate.tests == 7
                && evidence.candidate.passed == 7
                && evidence.candidate.failed == 0));
        assert!(
            workspace::verify_source_manifest(&source, &original_manifest).unwrap(),
            "original fixture changed during live acceptance"
        );
    }

    #[test]
    #[ignore = "requires a retained failed Phase 3 run, real local Ollama, and owner-context production rootless Podman"]
    fn owner_phase3_continue_failed_in_production_podman() {
        let retained_id = std::env::var("DAKZO_OWNER_CONTINUATION_RUN")
            .expect("owner harness must identify the retained failed run");
        assert!(Uuid::parse_str(&retained_id).is_ok());
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("phase3-node");
        let inspection = workspace::inspect_project(&source).unwrap();
        let original_manifest = inspection.source_manifest_sha256.clone();
        let model = std::env::var("DAKZO_OWNER_ACCEPTANCE_MODEL")
            .unwrap_or_else(|_| "qwen2.5-coder:3b".into());
        let fallback = std::env::var("DAKZO_OWNER_ACCEPTANCE_FALLBACK_MODEL")
            .ok()
            .filter(|value| value != &model);
        let budget_seconds = std::env::var("DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(autonomous::DEFAULT_PROJECT_BUDGET_SECONDS);
        let evidence_root = PathBuf::from(
            std::env::var("DAKZO_OWNER_ACCEPTANCE_RUNS")
                .expect("owner harness must provide the retained evidence directory"),
        );
        let retained_root = evidence_root.join(&retained_id);
        let terminal_before = fs::read(retained_root.join("terminal-state.json")).unwrap();
        let transitions_before = fs::read_dir(retained_root.join("project-state/transitions"))
            .unwrap()
            .count();
        let controller = DevelopmentController::new(evidence_root);
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request=StartRequest{api_version:1,authorization_token:prepared.authorization_token,objective:"Implement the complete order pipeline: normalize SKUs, calculate quantity subtotal, customer discount, regional tax and threshold shipping, compose the final order total, and format the receipt exactly as required by the immutable acceptance tests.".into(),model:model.clone(),fallback_models:fallback.clone().into_iter().collect(),allow_model_escalation:fallback.is_some(),project_budget_seconds:Some(budget_seconds),recovery_run_id:Some(retained_id.clone())};
        let started = controller.recover(request).unwrap();
        assert_ne!(started.run_id.as_deref(), Some(retained_id.as_str()));
        assert_eq!(started.recovery_of.as_deref(), Some(retained_id.as_str()));
        let deadline = Instant::now() + Duration::from_secs(budget_seconds + 5 * 60);
        let mut last_status = None;
        let view = loop {
            let view = controller.status();
            let status = (
                view.status.clone(),
                view.current_role,
                view.completed_task_count,
                view.task_index,
                view.phase.clone(),
            );
            if last_status.as_ref() != Some(&status) {
                let checkpointed = view
                    .task_queue
                    .iter()
                    .filter(|task| task.status == autonomous::TaskStatus::Checkpointed)
                    .count();
                println!("status={} model={} role={:?} completed={} checkpointed={} total={} elapsed={:.1}s phase={}",view.status,view.selected_model.as_deref().unwrap_or(&model),view.current_role,view.completed_task_count,checkpointed,view.task_total,view.budget.as_ref().map_or(0.0,|value|value.elapsed_ms as f64/1000.0),view.phase);
                last_status = Some(status)
            }
            if matches!(
                view.status.as_str(),
                "COMPLETED" | "FAILED" | "CANCELLED" | "INTERRUPTED"
            ) {
                break view;
            }
            assert!(
                Instant::now() < deadline,
                "checkpoint continuation exceeded its finite authorization"
            );
            std::thread::sleep(Duration::from_millis(250));
        };
        assert_eq!(
            view.status,
            "COMPLETED",
            "error={:?}\n{}",
            view.error,
            view.logs.join("\n")
        );
        assert!(view
            .evidence
            .as_ref()
            .is_some_and(|evidence| evidence.candidate.tests == 7
                && evidence.candidate.passed == 7
                && evidence.candidate.failed == 0
                && evidence.tests_immutable
                && evidence.source_manifest_verified));
        assert!(view
            .task_queue
            .iter()
            .all(|task| task.status == autonomous::TaskStatus::Completed));
        assert_eq!(
            fs::read(retained_root.join("terminal-state.json")).unwrap(),
            terminal_before
        );
        assert_eq!(
            fs::read_dir(retained_root.join("project-state/transitions"))
                .unwrap()
                .count(),
            transitions_before
        );
        assert!(workspace::verify_source_manifest(&source, &original_manifest).unwrap());
    }

    #[test]
    #[ignore = "requires the retained Phase 3 evidence; performs deterministic checkpoint preflight only"]
    fn owner_phase3_recovery_preflight_without_inference() {
        let retained_id = std::env::var("DAKZO_OWNER_CONTINUATION_RUN").expect("retained run id");
        let evidence_root = PathBuf::from(
            std::env::var("DAKZO_OWNER_ACCEPTANCE_RUNS").expect("retained evidence root"),
        );
        let retained_root = evidence_root.join(&retained_id);
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("phase3-node");
        let inspection = workspace::inspect_project(&source).unwrap();
        let temp = Temp::new();
        let copied = temp.path().join("runs").join(&retained_id);
        fs::create_dir_all(copied.parent().unwrap()).unwrap();
        super::copy_retained_tree(&retained_root, &copied).unwrap();
        let model = std::env::var("DAKZO_OWNER_ACCEPTANCE_MODEL")
            .unwrap_or_else(|_| "qwen2.5-coder:3b".into());
        let fallback = std::env::var("DAKZO_OWNER_ACCEPTANCE_FALLBACK_MODEL")
            .ok()
            .filter(|value| value != &model);
        let authorization = super::Authorization {
            token: "preflight".into(),
            canonical_path: inspection.canonical_path.clone(),
            test: inspection.test.clone(),
            source_manifest_sha256: inspection.source_manifest_sha256.clone(),
            repository: inspection.repository,
            expires_unix_ms: u64::MAX,
        };
        let new_id = Uuid::new_v4().to_string();
        let request=StartRequest{api_version:1,authorization_token:"preflight".into(),objective:"Implement the complete order pipeline: normalize SKUs, calculate quantity subtotal, customer discount, regional tax and threshold shipping, compose the final order total, and format the receipt exactly as required by the immutable acceptance tests.".into(),model,fallback_models:fallback.clone().into_iter().collect(),allow_model_escalation:fallback.is_some(),project_budget_seconds:Some(3600),recovery_run_id:Some(retained_id.clone())};
        fs::create_dir(temp.path().join("runs").join(&new_id)).unwrap();
        super::seed_failed_continuation(
            &temp.path().join("runs"),
            &retained_id,
            &new_id,
            &authorization,
            &request,
        )
        .unwrap();
        let seeded = temp.path().join("runs").join(&new_id);
        let project = autonomous::DurableStore::open(&seeded.join("project-state"))
            .unwrap()
            .load()
            .unwrap();
        let checkpoints =
            checkpoint::Checkpoints::open(&seeded.join("workspace"), &seeded).unwrap();
        let selected =
            super::last_durable_checkpoint(&checkpoints, &seeded.join("workspace"), &project)
                .unwrap();
        assert_eq!(
            checkpoints.head(&seeded.join("workspace")).unwrap(),
            selected
        );
        assert!(
            workspace::verify_test_files(&seeded.join("workspace"), &inspection.test.files)
                .unwrap()
        );
        assert_eq!(
            project
                .tasks
                .iter()
                .filter(|task| task.checkpoint.is_some())
                .count(),
            7
        );
        println!("RECOVERY_PREFLIGHT_OK selected_checkpoint={selected} retained_run={retained_id}");
    }

    #[test]
    #[ignore = "requires a retained failed Phase 3 run and real local Ollama; uses local Node only when production WSL/Podman is unavailable"]
    fn owner_phase3_reproduces_retained_repair_with_local_model() {
        let retained_id = std::env::var("DAKZO_OWNER_CONTINUATION_RUN").expect("retained run id");
        let evidence_root = PathBuf::from(
            std::env::var("DAKZO_OWNER_ACCEPTANCE_RUNS").expect("retained evidence root"),
        );
        let retained_root = evidence_root.join(retained_id);
        let store = autonomous::DurableStore::open(&retained_root.join("project-state")).unwrap();
        let project = store.load().unwrap();
        assert_eq!(project.status, autonomous::ProjectStatus::Failed);
        let t = Temp::new();
        let work = t.path().join("workspace");
        workspace::copy_project(&retained_root.join("workspace"), &work).unwrap();
        let inspection = workspace::inspect_project(&work).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let before = workspace::run_test(
            &work,
            &inspection.test,
            &cancel,
            Instant::now() + Duration::from_secs(90),
        )
        .unwrap();
        assert!(!before.passed);
        assert!(
            before.output.contains("tests 7")
                && before.output.contains("pass 5")
                && before.output.contains("fail 2"),
            "{}",
            before.output
        );
        let mut diagnostic_result = before.clone();
        diagnostic_result.output =
            fs::read_to_string(retained_root.join("execution-evidence/test-7.stdout")).unwrap();
        let observation = super::sequential::observe(&diagnostic_result);
        let tasks = super::restored_execution_tasks(&project);
        let task = tasks
            .iter()
            .find(|task| {
                project.tasks.iter().any(|record| {
                    record.id == task.id && record.status == autonomous::TaskStatus::Failed
                })
            })
            .expect("failed repair task");
        let repository = super::intelligence::scan(&work).unwrap();
        let symbols = repository
            .files
            .iter()
            .find(|file| file.path == task.target)
            .unwrap()
            .symbols
            .clone();
        let assertions =
            super::sequential::applicable_assertions(&work, &inspection.test.files, &symbols)
                .unwrap();
        let diagnostics =
            super::sequential::relevant_diagnostics(&assertions, &observation, &diagnostic_result);
        assert!(diagnostics.iter().any(|item| item.test
            == "order total composes subtotal discount tax and shipping"
            && item.expected == "108"
            && item.actual == "110"));
        let current_bytes = fs::read(work.join(&task.target)).unwrap();
        let current = String::from_utf8(current_bytes.clone()).unwrap();
        let references = super::sequential::read_references(&work, &task.dependencies).unwrap();
        let prompt = super::sequential::recovery_task_prompt(
            &project.objective,
            task,
            &current,
            &references,
            &assertions,
            &diagnostics,
        )
        .unwrap();
        println!(
            "repair_prompt_bytes={} references={} diagnostics={}",
            prompt.len(),
            references.len(),
            diagnostics.len()
        );
        let model = std::env::var("DAKZO_OWNER_ACCEPTANCE_FALLBACK_MODEL")
            .or_else(|_| std::env::var("DAKZO_OWNER_ACCEPTANCE_MODEL"))
            .unwrap();
        provider::ensure_model_available(&model, &cancel).unwrap();
        let protected = inspection
            .test
            .files
            .iter()
            .map(|file| file.path.to_ascii_lowercase())
            .collect();
        let diagnosis_generation = provider::generate(
            &model,
            "diagnose",
            &prompt,
            &cancel,
            Instant::now() + Duration::from_secs(240),
        )
        .unwrap();
        let diagnosis = provider::parse_review(&diagnosis_generation.response).unwrap();
        let diagnosis_text = format!("{} {}", diagnosis.summary, diagnosis.defects.join(" "));
        println!(
            "diagnosis_model={} duration_ms={} tokens={} diagnosis={}",
            diagnosis_generation.model,
            diagnosis_generation.metrics.duration_ms,
            diagnosis_generation.metrics.token_count,
            diagnosis_text
        );
        let mut request_prompt =
            super::sequential::diagnosis_context_prompt(&prompt, &diagnosis_text).unwrap();
        let mut verified = None;
        for attempt in 1..=3 {
            let generation = provider::generate(
                &model,
                "repair",
                &request_prompt,
                &cancel,
                Instant::now() + Duration::from_secs(270),
            )
            .unwrap();
            println!(
                "repair_attempt={} model={} duration_ms={} tokens={} speed={:.3} outcome={}",
                attempt,
                generation.model,
                generation.metrics.duration_ms,
                generation.metrics.token_count,
                generation.metrics.tokens_per_second,
                generation.metrics.termination_reason
            );
            assert!(!generation.truncated);
            let edits = match provider::parse_edits(&generation.response) {
                Ok(value) => value,
                Err(error) => {
                    request_prompt=format!("{request_prompt}\n\nRESPONSE CORRECTION\nThe previous response failed validation: {}. {} Generate the full response again.",error.code(),provider::correction_instruction(error.code()));
                    continue;
                }
            };
            println!("generated_change_attempt_{attempt}: {:?}", edits.changes[0]);
            if let Err(error) = super::sequential::validate_task_edit(
                &work,
                &task.target,
                &current_bytes,
                &edits,
                &protected,
            ) {
                request_prompt=format!("{request_prompt}\n\nRESPONSE CORRECTION\nThe previous response failed validation: {}. {} Generate the full response again.",error.code(),provider::correction_instruction(error.code()));
                continue;
            }
            workspace::apply_changes_protected(&work, &edits.changes, &protected).unwrap();
            let after = workspace::run_test(
                &work,
                &inspection.test,
                &cancel,
                Instant::now() + Duration::from_secs(90),
            )
            .unwrap();
            if after.passed {
                verified = Some((edits, after));
                break;
            }
            println!("failed_test_output_attempt_{attempt}:\n{}", after.output);
            fs::write(work.join(&task.target), &current_bytes).unwrap();
            request_prompt =
                super::sequential::retry_feedback_prompt(&request_prompt, &after.output).unwrap();
        }
        let (edits, after) = verified.expect("bounded AI repair attempts must independently pass");
        assert!(
            after.output.contains("tests 7")
                && after.output.contains("pass 7")
                && after.output.contains("fail 0"),
            "{}",
            after.output
        );
        assert!(workspace::verify_test_files(&work, &inspection.test.files).unwrap());
        println!(
            "repair_summary={} verified_target={} candidate_passed=7",
            edits.summary, task.target
        );
    }

    #[test]
    fn immutable_tests_and_checkpoint_rollback_are_enforced() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let inspection = workspace::inspect_project(&source).unwrap();
        let run = t.path().join("run");
        let work = run.join("workspace");
        workspace::copy_project(&source, &work).unwrap();
        let points = checkpoint::Checkpoints::create(&work, &run).unwrap();
        let protected = inspection
            .test
            .files
            .iter()
            .map(|f| f.path.to_ascii_lowercase())
            .collect();
        let weakened = provider::FileChange::legacy(
            "app.test.js",
            "import test from 'node:test';test.skip('disabled',()=>{});\n",
        );
        assert_eq!(
            workspace::apply_changes_protected(&work, &[weakened], &protected)
                .unwrap_err()
                .code(),
            "TEST_MODIFICATION_REJECTED"
        );
        workspace::apply_changes(
            &work,
            &[provider::FileChange::legacy(
                "app.js",
                "export function answer(){return 42}\n",
            )],
        )
        .unwrap();
        let candidate = points.candidate(&work).unwrap();
        assert_ne!(candidate.commit, points.baseline);
        assert!(!candidate.diff.is_empty());
        points.rollback(&work).unwrap();
        assert_eq!(
            fs::read_to_string(work.join("app.js")).unwrap(),
            "export function answer(){return 41}\n"
        );
    }

    #[cfg(windows)]
    #[test]
    fn checkpoint_accepts_desktop_canonical_extended_length_paths() {
        let t = Temp::new();
        let run = t
            .path()
            .join("development-runs")
            .join("00000000-0000-0000-0000-000000000000");
        let work = run.join("workspace");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("app.js"), "export function answer(){return 41}\n").unwrap();
        let canonical_run = fs::canonicalize(&run).unwrap();
        let canonical_work = fs::canonicalize(&work).unwrap();
        assert!(canonical_run.to_string_lossy().starts_with(r"\\?\"));
        let points = checkpoint::Checkpoints::create(&canonical_work, &canonical_run).unwrap();
        fs::write(
            canonical_work.join("app.js"),
            "export function answer(){return 42}\n",
        )
        .unwrap();
        let candidate = points.candidate(&canonical_work).unwrap();
        assert_ne!(candidate.commit, points.baseline);
        points.rollback(&canonical_work).unwrap();
        assert_eq!(
            fs::read_to_string(canonical_work.join("app.js")).unwrap(),
            "export function answer(){return 41}\n"
        );
    }

    #[test]
    fn failed_git_diagnostic_is_retained_in_application_logs() {
        let mut view = super::DevelopmentView::default();
        let error = workspace::WorkspaceError::with_diagnostic(
            "GIT_CHECKPOINT_FAILED",
            "Git diagnostic: command=git add; exit=128; stderr=fatal: synthetic".into(),
        );
        let terminal = super::failed_workspace(&mut view, &error, &mut |_| {});
        assert_eq!(terminal.error.as_deref(), Some("GIT_CHECKPOINT_FAILED"));
        assert!(terminal.logs.iter().any(
            |line| line == "Git diagnostic: command=git add; exit=128; stderr=fatal: synthetic"
        ));
    }

    #[test]
    fn checkpointed_tasks_are_not_reported_as_fully_completed() {
        let mut completed = autonomous::DurableTask::queued("done", "done", "done.js", [], 2);
        completed.status = autonomous::TaskStatus::Completed;
        let mut checkpointed =
            autonomous::DurableTask::queued("pending", "pending", "pending.js", [], 1);
        checkpointed.status = autonomous::TaskStatus::Checkpointed;
        let mut view = super::DevelopmentView {
            task_queue: vec![completed, checkpointed],
            ..super::DevelopmentView::default()
        };
        super::log(&mut view, "refresh counters", &mut |_| {});
        assert_eq!(view.completed_task_count, 1);
    }

    #[test]
    fn terminal_elapsed_time_does_not_move_backward_after_provider_failure() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let runs = t.path().join("runs");
        let controller = DevelopmentController::new(runs);
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "repair answer".into(),
            model: "synthetic:3b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        controller
            .start_with(
                request,
                Arc::new(|_, _, _| {
                    std::thread::sleep(Duration::from_millis(200));
                    Err("SYNTHETIC_PROVIDER_FAILURE")
                }),
            )
            .unwrap();
        std::thread::sleep(Duration::from_millis(120));
        let active_elapsed = controller.status().budget.unwrap().elapsed_ms;
        assert!(active_elapsed >= 100);
        let deadline = Instant::now() + Duration::from_secs(5);
        let terminal = loop {
            let view = controller.status();
            if view.status == "FAILED" {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(terminal.budget.unwrap().elapsed_ms >= active_elapsed);
    }

    #[test]
    fn exhausted_repair_timeouts_are_persisted_without_a_successful_generation() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let runs = t.path().join("runs");
        let controller = DevelopmentController::new(runs.clone());
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "repair answer".into(),
            model: "strong:7b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let routed_calls = calls.clone();
        let started=controller.start_routed_with(request,std::collections::BTreeSet::from(["strong:7b".to_string()]),Arc::new(move|model,kind,_,_|{
            routed_calls.fetch_add(1,Ordering::SeqCst);
            if kind=="repair"{return Err("TIMEOUT")}
            let response=if kind=="plan"{r#"{"summary":"one task","tasks":[{"id":"answer","title":"answer","files":["app.js"],"dependencies":[]}]}"#}else{r#"{"summary":"still wrong","changes":[{"path":"app.js","content":"export function answer(){return 40}\n"}]}"#};
            Ok(provider::Generation{model:model.into(),response:response.into(),truncated:false,metrics:provider::InferenceMetrics{duration_ms:5,token_count:2,tokens_per_second:20.0,termination_reason:"stop".into()},prior:Vec::new()})
        })).unwrap();
        let run_id = started.run_id.unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let terminal = loop {
            let view = controller.status();
            if view.status == "FAILED" {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(terminal.error.as_deref(), Some("MODEL_RECOVERY_EXHAUSTED"));
        let project = autonomous::DurableStore::open(&runs.join(run_id).join("project-state"))
            .unwrap()
            .load()
            .unwrap();
        let timeouts = project
            .inference
            .iter()
            .filter(|attempt| attempt.outcome == "timeout" && attempt.model == "strong:7b")
            .count();
        assert_eq!(
            timeouts, 2,
            "each task repair has exactly two durable inference attempts"
        );
    }

    #[test]
    fn early_planning_failure_persists_sanitized_inference_diagnostics() {
        let t=Temp::new();
        let source=t.path().join("source");
        node_fixture(&source,42);
        let runs=t.path().join("runs");
        let controller=DevelopmentController::new(runs.clone());
        let prepared=controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        let request=StartRequest{
            api_version:1,
            authorization_token:prepared.authorization_token,
            objective:"repair answer".into(),
            model:"small:3b".into(),
            fallback_models:Vec::new(),
            allow_model_escalation:false,
            project_budget_seconds:None,
            recovery_run_id:None,
        };
        let started=controller.start_routed_with(
            request,
            std::collections::BTreeSet::from(["small:3b".to_string()]),
            Arc::new(|model,kind,_,_|{
                assert_eq!(kind,"plan");
                Ok(provider::Generation{
                    model:model.into(),
                    response:"SECRET RAW RESPONSE".into(),
                    truncated:false,
                    metrics:provider::InferenceMetrics{duration_ms:5,token_count:2,tokens_per_second:20.0,termination_reason:"stop".into()},
                    prior:Vec::new(),
                })
            }),
        ).unwrap();
        let run_id=started.run_id.unwrap();
        let deadline=Instant::now()+Duration::from_secs(5);
        loop{
            if controller.status().status=="FAILED"{break}
            assert!(Instant::now()<deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        let bytes=fs::read(runs.join(run_id).join("terminal-state.json")).unwrap();
        let text=String::from_utf8(bytes.clone()).unwrap();
        assert!(!text.contains("SECRET RAW RESPONSE"));
        let terminal:serde_json::Value=serde_json::from_slice(&bytes).unwrap();
        assert_eq!(terminal["error"],"MODEL_RECOVERY_EXHAUSTED");
        assert_eq!(terminal["selected_model"],"small:3b");
        assert_eq!(terminal["current_role"],"Architect");
        assert_eq!(terminal["inference"].as_array().unwrap().len(),2);
        assert_eq!(terminal["inference"][0]["outcome"],"invalid:PLAN_RESPONSE_REJECTED");
    }

    #[test]
    fn authorized_failed_run_continuation_uses_validated_checkpoints_without_replaying_planning() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let runs = t.path().join("runs");
        let controller = DevelopmentController::new(runs.clone());
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let mut request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "repair answer".into(),
            model: "synthetic:3b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let initial_calls = Arc::new(AtomicUsize::new(0));
        let calls = initial_calls.clone();
        controller.start_with(request.clone(),Arc::new(move|kind,_,_|match calls.fetch_add(1,Ordering::SeqCst){
            0=>{assert_eq!(kind,"plan");Ok(r#"{"summary":"one task","tasks":[{"id":"answer","title":"answer","files":["app.js"],"dependencies":[]}] }"#.into())},
            1=>{assert_eq!(kind,"implement");Ok(r#"{"summary":"wrong","changes":[{"path":"app.js","content":"export function answer(){return 40}\n"}]}"#.into())},
            2=>{assert_eq!(kind,"repair");Err("SYNTHETIC_REPAIR_FAILURE")},
            _=>panic!("unexpected initial call")
        })).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let failed = loop {
            let view = controller.status();
            if view.status == "FAILED" {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        let failed_run = failed.run_id.unwrap();
        let failed_root = runs.join(&failed_run);
        let terminal_before = fs::read(failed_root.join("terminal-state.json")).unwrap();
        let transitions_before = fs::read_dir(failed_root.join("project-state/transitions"))
            .unwrap()
            .count();
        drop(controller);
        let controller = DevelopmentController::new(runs.clone());
        assert_eq!(
            controller.status().run_id.as_deref(),
            Some(failed_run.as_str())
        );
        let renewed = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(controller.status().status, "FAILED");
        request.authorization_token = renewed.authorization_token;
        let recovery_kinds = Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = recovery_kinds.clone();
        let recovery_attempt = Arc::new(AtomicUsize::new(0));
        let attempt = recovery_attempt.clone();
        let started=controller.recover_with(request,Arc::new(move|kind,prompt,_|{observed.lock().unwrap().push(kind.to_owned());if kind=="diagnose"{return Ok(r#"{"summary":"The current expression preserves the failing value","approved":false,"defects":["Change the executable expression identified by the assertion trace"]}"#.into())}if kind!="repair"{return Err("FULL_REPLAY_REJECTED")}match attempt.fetch_add(1,Ordering::SeqCst){0=>{assert!(prompt.contains("MODEL ROOT-CAUSE DIAGNOSIS"));Ok(r#"{"summary":"invalid duplicate","changes":[{"path":"app.js","content":"export function answer(){return 41}\nexport function answer(){return 42}\n"}]}"#.into())},1=>{assert!(prompt.contains("PREVIOUS CONTINUATION ATTEMPT FAILED"));Ok(r#"{"summary":"fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into())},_=>panic!("continuation exceeded its task-specific allowance")}})).unwrap();
        let continuation_run = started.run_id.clone().unwrap();
        assert_ne!(continuation_run, failed_run);
        assert_eq!(started.recovery_of.as_deref(), Some(failed_run.as_str()));
        let continuation_deadline = Instant::now() + Duration::from_secs(30);
        let resumed = loop {
            let view = controller.status();
            if matches!(view.status.as_str(), "COMPLETED" | "FAILED") {
                break view;
            }
            assert!(Instant::now() < continuation_deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            resumed.status, "COMPLETED",
            "error={:?} logs={:?}",
            resumed.error, resumed.logs
        );
        assert_eq!(
            *recovery_kinds.lock().unwrap(),
            vec!["diagnose", "repair", "diagnose", "repair"]
        );
        assert!(resumed
            .budget
            .as_ref()
            .is_some_and(|budget| budget.elapsed_ms > 0));
        assert_eq!(
            fs::read(failed_root.join("terminal-state.json")).unwrap(),
            terminal_before
        );
        assert_eq!(
            fs::read_dir(failed_root.join("project-state/transitions"))
                .unwrap()
                .count(),
            transitions_before
        );
    }

    #[test]
    fn failed_recovery_baseline_restores_durable_candidate_and_explicit_original_can_retry() {
        let t = Temp::new();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let runs = t.path().join("runs");
        let controller = DevelopmentController::new(runs.clone());
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let mut request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "repair answer".into(),
            model: "synthetic:3b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        controller.start_with_verifier(request.clone(),Arc::new(|kind,_,_|match kind{
            "plan"=>Ok(r#"{"summary":"one task","tasks":[{"id":"answer","title":"answer","files":["app.js"],"dependencies":[]}]}"#.into()),
            "implement"=>Ok(r#"{"summary":"retained candidate","changes":[{"path":"app.js","content":"export function answer(){return 40}\n"}]}"#.into()),
            "repair"=>Err("SYNTHETIC_REPAIR_FAILURE"),_=>panic!("unexpected initial inference {kind}")
        }),Arc::new(|_,_,_,_,_,_,_|Ok(verified_result(false)))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let original = loop {
            let view = controller.status();
            if view.status == "FAILED" {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        let original_id = original.run_id.unwrap();
        let original_root = runs.join(&original_id);
        let original_terminal = fs::read(original_root.join("terminal-state.json")).unwrap();
        let original_transitions = fs::read_dir(original_root.join("project-state/transitions"))
            .unwrap()
            .count();
        drop(controller);

        let controller = DevelopmentController::new(runs.clone());
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        request.authorization_token = prepared.authorization_token;
        request.recovery_run_id = Some(original_id.clone());
        let inference_calls = Arc::new(AtomicUsize::new(0));
        let observed = inference_calls.clone();
        let started = controller
            .recover_with_verifier(
                request.clone(),
                Arc::new(move |_, _, _| {
                    observed.fetch_add(1, Ordering::SeqCst);
                    Err("INFERENCE_MUST_NOT_RUN")
                }),
                Arc::new(|_, _, _, _, _, _, sequence| {
                    if sequence == 240 {
                        Err(workspace::WorkspaceError::new("WSL2_NOT_VERIFIED"))
                    } else {
                        Ok(verified_result(false))
                    }
                }),
            )
            .unwrap();
        let failed_recovery_id = started.run_id.unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let failed_recovery = loop {
            let view = controller.status();
            if view.status == "FAILED" {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(failed_recovery.error.as_deref(), Some("WSL2_NOT_VERIFIED"));
        assert_eq!(inference_calls.load(Ordering::SeqCst), 0);
        let failed_root = runs.join(&failed_recovery_id);
        assert!(!failed_root.join("active-run.json").exists());
        let failed_project = autonomous::DurableStore::open(&failed_root.join("project-state"))
            .unwrap()
            .load()
            .unwrap();
        let failed_points =
            checkpoint::Checkpoints::open(&failed_root.join("workspace"), &failed_root).unwrap();
        let selected = super::last_durable_checkpoint(
            &failed_points,
            &failed_root.join("workspace"),
            &failed_project,
        )
        .unwrap();
        assert_eq!(
            failed_points.head(&failed_root.join("workspace")).unwrap(),
            selected,
            "baseline failure must restore the durable candidate"
        );
        let failed_terminal = fs::read(failed_root.join("terminal-state.json")).unwrap();
        drop(controller);

        let controller = DevelopmentController::new(runs.clone());
        assert_eq!(
            controller.status().run_id.as_deref(),
            Some(failed_recovery_id.as_str()),
            "newer failed recovery remains retained"
        );
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        request.authorization_token = prepared.authorization_token;
        request.recovery_run_id = Some(original_id.clone());
        let kinds = Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = kinds.clone();
        controller.recover_with_verifier(request,Arc::new(move|kind,_,_|{observed.lock().unwrap().push(kind.to_owned());match kind{"diagnose"=>Ok(r#"{"summary":"wrong return","approved":false,"defects":["return 42"]}"#.into()),"repair"=>Ok(r#"{"summary":"fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()),_=>Err("FULL_REPLAY_REJECTED")}}),Arc::new(|_,_,_,_,_,_,sequence|Ok(verified_result(sequence==3)))).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let recovered = loop {
            let view = controller.status();
            if matches!(view.status.as_str(), "COMPLETED" | "FAILED") {
                break view;
            }
            assert!(Instant::now() < deadline,
                "recovery polling deadline: status={} phase={} error={:?} logs={:?}",
                view.status, view.phase, view.error, view.logs);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            recovered.status, "COMPLETED",
            "error={:?} logs={:?}",
            recovered.error, recovered.logs
        );
        assert_eq!(*kinds.lock().unwrap(), vec!["diagnose", "repair"]);
        assert_eq!(
            fs::read(&original_root.join("terminal-state.json")).unwrap(),
            original_terminal
        );
        assert_eq!(
            fs::read_dir(original_root.join("project-state/transitions"))
                .unwrap()
                .count(),
            original_transitions
        );
        assert_eq!(
            fs::read(failed_root.join("terminal-state.json")).unwrap(),
            failed_terminal
        );
    }

    #[test]
    fn startup_recovers_durable_interrupted_run_without_replay() {
        let t = Temp::new();
        let runs = t.path().join("runs");
        let run_id = Uuid::new_v4().to_string();
        let root = runs.join(&run_id);
        let work = root.join("workspace");
        fs::create_dir_all(&work).unwrap();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let record = serde_json::json!({"schema":1,"run_id":run_id,"project_path":source,"workspace_path":work,"objective":"repair","model":"local","recovery_of":null});
        fs::write(
            root.join("active-run.json"),
            serde_json::to_vec_pretty(&record).unwrap(),
        )
        .unwrap();
        let controller = DevelopmentController::new(runs);
        let interrupted = controller.status();
        assert_eq!(interrupted.status, "INTERRUPTED");
        assert_eq!(
            interrupted.error.as_deref(),
            Some("INTERRUPTED_RUN_RECOVERED")
        );
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        assert_eq!(controller.status().status, "INTERRUPTED");
        assert!(controller
            .authorization_matches(&prepared.authorization_token, &prepared.canonical_path));
    }

    #[test]
    fn checkpoint_continuation_skips_verified_task_after_restart() {
        let t = Temp::new();
        let source = t.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(
            source.join("package.json"),
            "{\"type\":\"module\",\"scripts\":{\"test\":\"node --test\"}}\n",
        )
        .unwrap();
        fs::write(source.join("a.js"), "export const a=0;\n").unwrap();
        fs::write(
            source.join("b.js"),
            "import {a} from './a.js';export const b=0;\n",
        )
        .unwrap();
        fs::write(source.join("order.test.js"),"import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport {a} from './a.js';\nimport {b} from './b.js';\ntest('a',()=>{\n assert.equal(a,1);\n});\ntest('b',()=>{\n assert.equal(b,2);\n});\n").unwrap();
        let inspection = workspace::inspect_project(&source).unwrap();
        let source = PathBuf::from(inspection.canonical_path.clone());
        let runs = t.path().join("runs");
        let run_id = Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        let update_cancel = cancel.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let first_calls = calls.clone();
        let first = super::run_workflow(&mut ||true,
            &source,
            &runs,
            "repair both modules",
            "synthetic:3b",
            inspection.test.clone(),
            &inspection.source_manifest_sha256,
            run_id.clone(),
            None,
            false,
            super::WORKFLOW_TIMEOUT,
            cancel,
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
            move |_, _| {
                Ok(provider::Generation::synthetic(match first_calls.fetch_add(1,Ordering::SeqCst){
            0=>r#"{"summary":"two tasks","tasks":[{"id":"a","title":"a","files":["a.js"],"dependencies":[]},{"id":"b","title":"b","files":["b.js"],"dependencies":["a"]}]}"#.into(),
            1=>r#"{"summary":"a","changes":[{"path":"a.js","content":"export const a=1;\n"}]}"#.into(),
            _=>panic!("restart must happen before task b")
        }))
            },
            |_, work, test, _, cancel, timeout, _| {
                workspace::run_test(work, test, cancel, Instant::now() + timeout)
            },
            move |view| {
                if view.task_queue.iter().any(|task| {
                    task.id == "a"
                        && matches!(
                            task.status,
                            autonomous::TaskStatus::Completed
                                | autonomous::TaskStatus::Checkpointed
                        )
                }) {
                    update_cancel.store(true, Ordering::Release);
                }
            },
        );
        assert_eq!(first.status, "CANCELLED");
        let checkpoint = first
            .task_queue
            .iter()
            .find(|task| task.id == "a")
            .unwrap()
            .checkpoint
            .clone()
            .unwrap();
        let active = super::ActiveRun {
            schema: 1,
            run_id: run_id.clone(),
            project_path: source.to_string_lossy().into_owned(),
            workspace_path: runs
                .join(&run_id)
                .join("workspace")
                .to_string_lossy()
                .into_owned(),
            objective: "repair both modules".into(),
            model: "synthetic:3b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            source_manifest: inspection.source_manifest_sha256.clone(),
            test_manifest: autonomous::test_manifest_id(&inspection.test.files),
            recovery_of: None,
        };
        fs::write(
            runs.join(&run_id).join("active-run.json"),
            serde_json::to_vec_pretty(&active).unwrap(),
        )
        .unwrap();
        let controller = DevelopmentController::new(runs.clone());
        assert_eq!(controller.status().status, "INTERRUPTED");
        let prepared = controller
            .prepare(source.to_string_lossy().into_owned())
            .unwrap();
        let request = StartRequest {
            api_version: 1,
            authorization_token: prepared.authorization_token,
            objective: "repair both modules".into(),
            model: "synthetic:3b".into(),
            fallback_models: Vec::new(),
            allow_model_escalation: false,
            project_budget_seconds: None,
            recovery_run_id: None,
        };
        let resume_calls = calls.clone();
        let started=controller.recover_with(request,Arc::new(move|_,_,_|{resume_calls.fetch_add(1,Ordering::SeqCst);Ok(r#"{"summary":"b","changes":[{"path":"b.js","content":"import {a} from './a.js';export const b=2;\n"}]}"#.into())})).unwrap();
        assert_eq!(started.run_id.as_deref(), Some(run_id.as_str()));
        let deadline = Instant::now() + Duration::from_secs(15);
        let resumed = loop {
            let view = controller.status();
            if matches!(view.status.as_str(), "COMPLETED" | "FAILED") {
                break view;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            resumed.status, "COMPLETED",
            "error={:?} tasks={:?}",
            resumed.error, resumed.task_queue
        );
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(
            resumed
                .task_queue
                .iter()
                .find(|task| task.id == "a")
                .unwrap()
                .checkpoint
                .as_deref(),
            Some(checkpoint.as_str())
        );
    }

    #[test]
    fn startup_restores_only_digest_bound_completed_evidence() {
        use sha2::{Digest, Sha256};
        let t = Temp::new();
        let runs = t.path().join("runs");
        let run_id = Uuid::new_v4().to_string();
        let root = runs.join(&run_id);
        let work = root.join("workspace");
        node_fixture(&work, 42);
        let points = checkpoint::Checkpoints::create(&work, &root).unwrap();
        fs::write(work.join("app.js"), "export function answer(){return 42}\n").unwrap();
        let candidate = points.candidate(&work).unwrap();
        let source = t.path().join("source");
        node_fixture(&source, 42);
        let source_path = source.to_string_lossy().into_owned();
        let mut task = autonomous::DurableTask::queued("task-1", "repair", "app.js", [], 1);
        task.status = autonomous::TaskStatus::Completed;
        task.batch = Some(1);
        task.checkpoint = Some(candidate.commit.clone());
        task.evidence = Some("tests=1;passed=1;failed=0;exit=0".into());
        let mut project = autonomous::DurableProject::new(
            &run_id,
            "repair",
            "source-manifest",
            "test-manifest",
            "local",
            vec![task],
        );
        project.source_path = source_path.clone();
        project.status = autonomous::ProjectStatus::Reviewing;
        project
            .bind_checkpoint_identity(points.baseline.clone())
            .unwrap();
        let store = autonomous::DurableStore::create(&root.join("project-state"), project).unwrap();
        let baseline = verified_result(false);
        let mut verified = verified_result(true);
        verified.evidence.tests = 2;
        verified.evidence.skipped = 1;
        let verification = super::CompletionEvidence {
            baseline: baseline.evidence,
            candidate: verified.evidence,
            baseline_isolation: baseline.isolation,
            candidate_isolation: verified.isolation,
            tests_immutable: true,
            source_manifest_verified: true,
            baseline_checkpoint: points.baseline.clone(),
            candidate_checkpoint: candidate.commit.clone(),
            diff_sha256: candidate.diff_sha256.clone(),
            rollback_verified: false,
        };
        let report = serde_json::json!({"schema":1,"run_id":run_id,"status":"COMPLETED","source_project":source_path,"summary":"verified","changed_files":["app.js"],"baseline_checkpoint":points.baseline,"candidate_checkpoint":candidate.commit,"diff_sha256":candidate.diff_sha256,"verification":verification});
        let bytes = serde_json::to_vec_pretty(&report).unwrap();
        fs::write(root.join("completion-report.json"), &bytes).unwrap();
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let latest = store.load().unwrap();
        store
            .transition(latest.sequence, |value| {
                value.status = autonomous::ProjectStatus::Completed;
                value.final_evidence_valid = true;
                value.final_evidence_digest = Some(digest);
            })
            .unwrap();
        let restored = DevelopmentController::new(runs.clone()).status();
        assert_eq!(restored.status, "COMPLETED");
        assert_eq!(restored.progress, 100);
        assert_eq!(restored.report.as_deref(), Some("verified"));
        assert_eq!(restored.changed_files, vec!["app.js"]);
        fs::write(root.join("completion-report.json"), b"{}").unwrap();
        let rejected = DevelopmentController::new(runs).status();
        assert_eq!(rejected.status, "FAILED");
        assert_eq!(rejected.error.as_deref(), Some("FINAL_EVIDENCE_REJECTED"));
        assert!(rejected.report.is_none());
    }
}
