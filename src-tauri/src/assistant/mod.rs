//! Chat-first assistant: the everyday interface to DAKZO.
//! The WebView sends one validated request type. Every run needs a currently
//! verified controller journal and no emergency stop, checked continuously.
mod browser;
mod chat_http;
mod checks;
mod delivery;
mod onboard;
mod stacks;
mod suites;
mod proposals;
mod updates;
mod warm;
mod whole;
#[cfg(test)]
mod registries;
#[cfg(test)]
mod trials;
mod resident;
mod pace;
mod solutions;
pub(crate) mod worker;
mod turns;
mod lessons;
mod outside;
mod moving;
mod renew;
mod scan;
mod space;
mod amend;
mod audit;
mod merging;
mod cleanup;
mod ci;
mod workspaces;
mod scaffold;
mod docs;
mod classify;
mod broker;
mod proof;
mod triage;
mod gate;
mod ledger;
mod watchdog;
mod standing;
mod packages;
mod fixer;
mod report;
mod maps;
mod milestones;
mod monitor;
mod bench;
mod routes;
mod spoken;
mod research;
mod modules;
mod triggers;
mod criteria;
mod attempts;
mod asking;
mod structure;
mod feature;
mod findings;
mod pulls;
mod council;
mod permissions;
mod calendar;
mod office;
mod browsing;
mod sharing;
mod cloud;
mod apple;
mod gmail;
mod inbox;
mod remarks;
mod real;
mod online;
mod advice;
mod cloudcode;
mod photo;
mod cloudchat;
pub(crate) mod guardian;
mod hub;
mod downloads;
mod better;
mod urgent;
mod similar;
mod assume;
mod scope;
mod staging;
mod policy;
mod postgres;
pub(crate) mod roles;
mod improve;
mod builder;
mod accounts;
mod voice;
mod placing;
mod joint;
mod crates;
mod pypi;
mod systems;
mod twins;
mod within;
mod flow;
mod schema;
mod fresh;
mod past;
mod picked;
mod privacy;
mod processes;
mod ends;
mod doing;
mod missing;
mod rights;
mod tried;
mod tryout;
mod links;
mod migrations;
mod answers;
mod submodules;
mod progress;
mod reach;
mod claims;
mod lookup;
mod yielding;
mod aliases;
mod shapes;
mod together;
mod desk;
mod desktop;
mod earlier;
mod looks;
mod sheets;
mod standards;
mod work;
mod digest;
mod documents;
mod enclosed;
mod engine;
mod feeds;
mod files;
mod goals;
mod imports;
mod kit;
mod knowledge;
pub(crate) mod lock;
mod meaning;
mod heat;
mod conflicts;
mod handover;
mod migrate;
mod rescue;
mod vault;
mod resume;
mod review;
mod sealed;
mod services;
mod issues;
mod hosted;
mod hosting;
mod keeping;
mod keys;
mod native;
mod mail;
mod practice;
mod releases;
mod rollback;
mod routing;
mod rules;
mod unused;
mod recall;
mod redact;
mod store;
mod tuning;
#[cfg(test)]
mod tests;
mod phone;
mod tracked;
mod upkeep;
mod web;

use base64::Engine as _;
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, net::SocketAddrV4, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, MutexGuard}, time::Duration};
use store::R;

const MAX_ATTACHMENT: usize = 20 * 1024 * 1024;

/// The existing isolated development engine, seen from a chat task.
pub(crate) trait Coder: Send + Sync {
    fn prepare(&self, root: &Path) -> Result<Value, String>;
    fn start(&self, token: &str, objective: &str, model: &str) -> Result<Value, String>;
    fn status(&self) -> Value;
    fn cancel(&self);
    fn pause(&self);
    fn resume(&self);
    /// Takes back a finished result so that it can no longer be exported.
    fn withdraw(&self, run_id: &str) -> Result<(), String>;
    /// Runs these commands on a copy in the verified sandbox, or nothing at all.
    fn sandbox(&self, root: &Path, commands: &[Vec<String>], cancel: &Arc<AtomicBool>) -> Result<Value, String>;
}

#[derive(Default)]
pub(crate) struct RunControl {
    /// Text streamed so far; the database copy may be a second older.
    pub live: Mutex<String>,
    conversation: String,
    cancel: AtomicBool,
    pause: AtomicBool,
    redirect: AtomicBool,
    allow_edits: AtomicBool,
    /// The owner let it change a folder that another chat is changing.
    share: AtomicBool,
    /// Nobody is waiting for it: a schedule or a roadmap started it.
    background: AtomicBool,
    /// The unfinished run this one continues.
    resume: Option<String>,
    queued: Mutex<Vec<String>>,
}
type Fence = Box<dyn Fn() -> Result<(), &'static str> + Send + Sync>;
pub(crate) struct Inner {
    dir: PathBuf,
    store: Mutex<Result<Connection, &'static str>>,
    fence: Fence,
    emit: Box<dyn Fn(Value) + Send + Sync>,
    coder: Option<Arc<dyn Coder>>,
    endpoint: SocketAddrV4,
    slots: Mutex<usize>,
    line: Mutex<Vec<urgent::Waiting>>,
    /// One roadmap pass at a time, so a step can never be started twice.
    advancing: Mutex<()>,
    /// Held while a text is on its way to a cloud AI.
    sending: Mutex<()>,
    /// Texts that are with a cloud AI now, and which of them asked for a pause.
    lanes: Mutex<online::Lanes>,
    /// Held while a project is being checked.
    checking: Mutex<()>,
    locked: std::sync::atomic::AtomicBool,
    /// Texts are being read for the search by meaning.
    reading: std::sync::atomic::AtomicBool,
    /// Whether this computer is being kept from sleeping right now.
    awake: std::sync::atomic::AtomicBool,
    load: Mutex<upkeep::Load>,
    heat: Mutex<heat::Heat>,
    disk: Mutex<keeping::Disk>,
    /// A chat is being summarised without being asked, and the ones that failed.
    /// Tasks that the last end of DAKZO interrupted and that may go on by themselves.
    /// Ends of tasks that could not be written yet, as on a full disk.
    unsaved: Mutex<Vec<ends::Ending>>,
    cut_off: Mutex<Vec<String>>,
    summing: std::sync::atomic::AtomicBool,
    /// A model is being loaded ahead of the next message.
    warming: std::sync::atomic::AtomicBool,
    /// Models DAKZO asked Ollama to load since it started.
    ours: Mutex<std::collections::HashSet<String>>,
    #[cfg(test)]
    pretend: Mutex<upkeep::Machine>,
    /// Free space for models in tests, so that they do not depend on this computer's disk.
    #[cfg(test)]
    pretend_room: Mutex<u64>,
    unsummed: Mutex<std::collections::HashSet<String>>,
    held: releases::Held,
    /// Which task changes which folder now.
    turns: Mutex<Vec<turns::Turn>>,
    #[cfg(test)]
    pretend_desk: Mutex<Option<Arc<dyn desk::Desk>>>,
    /// The separate browser profile is in use.
    browsing: std::sync::atomic::AtomicBool,
    /// The comparison of models that is running, if any.
    bench: Mutex<Option<bench::Progress>>,
    /// How public pages are read; tests put their own pages here.
    reader: Mutex<web::Reader>,
    /// How the list of public models is read; tests put their own answers here.
    registry: Mutex<fn(&str) -> R<Vec<u8>>>,
    active: Mutex<HashMap<String, Arc<RunControl>>>,
}
pub(crate) struct Db<'a>(MutexGuard<'a, Result<Connection, &'static str>>);
impl std::ops::Deref for Db<'_> {
    type Target = Connection;
    // Construction in `Inner::db` guarantees an open store.
    fn deref(&self) -> &Connection { self.0.as_ref().expect("open store") }
}
impl Inner {
    fn db(&self) -> R<Db<'_>> {
        let guard = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(code) = &*guard { return Err(code) }
        Ok(Db(guard))
    }
    fn finish_run(&self, id: &str) {
        self.end_turn(id);
        let left = { let mut a = self.active.lock().unwrap_or_else(|e| e.into_inner()); a.remove(id); a.len() };
        (self.emit)(json!({"type":"activity","active":left}));
    }
    fn save_artifact(&self, conversation: &str, run: Option<&str>, name: &str, bytes: &[u8]) -> R<Value> {
        let name = file_name(name)?;
        if bytes.len() > MAX_ATTACHMENT { return Err("FILE_TOO_LARGE") }
        let sha = files::sha(bytes);
        let dir = self.dir.join("artifacts");
        // The same content again is the same version, not another copy.
        if let Some(last) = store::rows(&*self.db()?, "SELECT * FROM artifacts WHERE conversation_id=?1 AND name=?2 ORDER BY version DESC LIMIT 1", &[&conversation, &name])?.pop().filter(|a| a["sha256"] == sha.as_str() && a["id"].as_str().is_some_and(|id| dir.join(id).is_file())) { return Ok(last) }
        let id = store::id();
        std::fs::create_dir_all(&dir).and_then(|_| vault::write(&dir.join(&id), bytes)).map_err(|_| "ARTIFACT_WRITE_FAILED")?;
        let db = self.db()?;
        let version: i64 = db.query_row("SELECT COALESCE(MAX(version),0)+1 FROM artifacts WHERE conversation_id=?1 AND name=?2", [conversation, &name], |r| r.get(0)).map_err(store::db_err)?;
        store::exec(&db, "INSERT INTO artifacts(id,conversation_id,project_id,run_id,name,version,mime,size,sha256,created_ms) SELECT ?1,?2,(SELECT project_id FROM conversations WHERE id=?2),?3,?4,?5,?6,?7,?8,?9",
            &[&id, &conversation, &run, &name, &version, &mime(&name), &(bytes.len() as i64), &sha, &store::now_ms()])?;
        store::row(&db, "SELECT * FROM artifacts WHERE id=?1", &[&id])
    }
    /// Project files a memory depends on and the revision they were read at.
    /// Call it without holding the database.
    fn memory_links(&self, project: Option<&str>, content: &str, named: &[String]) -> R<(String, Option<String>)> {
        let Some(project) = project else { return if named.iter().all(|f| f.trim().is_empty()) { Ok(("[]".into(), None)) } else { Err("MEMORY_NEEDS_PROJECT") } };
        let path: String = self.db()?.query_row("SELECT path FROM projects WHERE id=?1", [project], |r| r.get(0)).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
        // A memory can be saved while its project folder is away, without links.
        let root = match files::root(&path) { Ok(r) => r, Err(_) if named.is_empty() => return Ok(("[]".into(), None)), Err(code) => return Err(code) };
        Ok((knowledge::link(&root, content, named)?.to_string(), knowledge::revision(&root)))
    }
    #[allow(clippy::too_many_arguments)]
    fn add_memory(&self, db: &Connection, project: Option<&str>, kind: &str, content: &str, source: &str, status: &str, links: &(String, Option<String>)) -> R<String> {
        let content = redact::redact(content.trim());
        if content.is_empty() || content.len() > 2000 { return Err("MEMORY_REJECTED") }
        let kind = if kind.is_empty() { "fact" } else { kind };
        if !["preference", "fact", "rule", "lesson", "solution"].contains(&kind) { return Err("MEMORY_REJECTED") }
        if let Some(old) = db.query_row("SELECT id FROM memories WHERE project_id IS ?1 AND content=?2", rusqlite::params![project, content], |r| r.get::<_, String>(0)).optional().map_err(store::db_err)? {
            // Adding it yourself approves a suggestion and brings back one set aside.
            if status == "approved" { store::one(db, "UPDATE memories SET status='approved',superseded_by=NULL,kind=?2,files=?3,revision=?4,updated_ms=?5 WHERE id=?1", &[&old, &kind, &links.0, &links.1, &store::now_ms()])? }
            return Ok(old);
        }
        let id = store::id();
        store::exec(db, "INSERT INTO memories(id,project_id,kind,content,source,status,created_ms,updated_ms,files,revision) VALUES(?1,?2,?3,?4,?5,?6,?7,?7,?8,?9)", &[&id, &project, &kind, &content, &source, &status, &store::now_ms(), &links.0, &links.1])?;
        Ok(id)
    }
}

fn file_name(name: &str) -> R<String> {
    let name: String = name.rsplit(['/', '\\']).next().unwrap_or("").chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).take(120).collect();
    let name = name.trim().trim_end_matches(['.', ' ']).to_owned();
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT"));
    if name.is_empty() || device { Err("FILE_NAME_REJECTED") } else { Ok(name) }
}
fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "md" => "text/markdown", "html" => "text/html", "csv" => "text/csv", "json" => "application/json", "svg" => "image/svg+xml",
        "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif", "webp" => "image/webp", "pdf" => "application/pdf", "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "text/plain",
    }
}
fn sniff(bytes: &[u8]) -> (&'static str, Option<&'static str>) {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") { ("image", Some("image/png")) }
    else if bytes.starts_with(b"\xff\xd8\xff") { ("image", Some("image/jpeg")) }
    else if bytes.starts_with(b"GIF8") { ("image", Some("image/gif")) }
    else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" { ("image", Some("image/webp")) }
    else if !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok() { ("text", None) }
    else { ("other", None) }
}
/// Show ordinary drive paths instead of Windows verbatim (`\\?\C:\`) paths.
fn plain(path: &Path) -> String {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") { Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.into(), _ => text.into_owned() }
}
fn auto_title(text: &str) -> String {
    let line = text.lines().map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', ' '])).find(|l| !l.is_empty()).unwrap_or("New chat");
    let line = redact::redact(line);
    if line.chars().count() <= 60 { return line }
    let cut: String = line.chars().take(60).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head))
}

const SETTINGS: &[(&str, usize)] = &[("theme", 10), ("accent", 10), ("language", 4), ("home", 20), ("default_model", 64), ("default_mode", 10), ("max_parallel", 1), ("attempts", 1), ("limit_minutes", 4), ("limit_tokens", 9), ("context_tokens", 6), ("close_to_tray", 1), ("work_closed", 1), ("cpu_cap", 3), ("web", 1), ("second_review", 1), ("auto_backup", 1), ("chat_days", 3), ("file_days", 3), ("keep_minutes", 2), ("behind", 1), ("earlier", 1), ("cpu_budget", 8), ("reserve_gb", 2), ("night", 1), ("night_from", 5), ("night_to", 5), ("backup_mb", 6), ("space_gb", 5), ("battery_floor", 3), ("power_profile", 10), ("step_aside", 1), ("warm", 1), ("go_on", 1), ("guardian", 1), ("meaning", 1), ("auto_summary", 1), ("heat_limit", 3), ("quiet_from", 5), ("quiet_to", 5), ("spoken", 1), ("onboarded", 1), ("daily_summary", 5), ("instructions", 8000), ("quiet", 1), ("advanced", 1), ("dashboard", 200), ("dashboards", 4000), ("modules_off", 200), ("view", 10), ("shortcuts", 1000)];

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    Bootstrap {},
    Status {},
    Conversations { query: String },
    RelatedChats { query: String },
    Meaning {},
    Conversation { id: String },
    UpdateConversation { id: String, title: Option<String>, pinned: Option<bool>, archived: Option<bool>, project_id: Option<String> },
    DeleteConversation { id: String },
    ForkConversation { id: String, message_id: String },
    SelectBranch { conversation_id: String, message_id: String },
    ExportConversation { id: String },
    Send { conversation_id: Option<String>, project_id: Option<String>, text: String, mode: String, model: String, attachments: Vec<String>, edit_of: Option<String>, again: Option<bool>, #[serde(default)] criteria: Vec<criteria::Criterion> },
    Retry { message_id: String, mode: String, model: String },
    ContinueRun { run_id: String },
    Instruct { run_id: String, text: String, redirect: bool },
    Control { run_id: String, action: Action },
    CancelAll {},
    Decide { approval_id: String, approve: bool, note: String, allow_edits: bool, #[serde(default)] without_review: bool },
    UndoEdit { edit_id: String },
    UndoRun { run_id: String },
    Feedback { run_id: String, value: i64 },
    Upload { name: String, data: String },
    Attachment { id: String },
    Projects {},
    AddProject { path: String, name: Option<String> },
    UpdateProject { id: String, name: Option<String>, instructions: Option<String>, archived: Option<bool> },
    ProjectInfo { id: String },
    ProjectFiles { id: String, path: String },
    ProjectFile { id: String, path: String },
    Browse { path: Option<String> },
    OpenLink { url: String },
    Notice { text: String },
    Tasks {},
    Artifacts {},
    Artifact { id: String },
    ExportArtifact { id: String },
    DeleteArtifact { id: String },
    Memories {},
    SaveMemory { id: Option<String>, project_id: Option<String>, kind: String, content: String, #[serde(default)] files: Vec<String>, #[serde(default)] more: Option<lessons::More> },
    ResolveMemory { keep: String, other: String, both: bool },
    RestoreMemory { id: String },
    DeleteMemory { id: String },
    Schedules {},
    SaveSchedule { id: Option<String>, name: String, prompt: String, mode: String, project_id: Option<String>, kind: String, at_ms: Option<i64>, minutes: i64, weekday: i64, catch_up: bool, enabled: bool },
    DeleteSchedule { id: String },
    Notifications {},
    ReadNotifications {},
    SaveSetting { key: String, value: String },
    Usage {},
    Prompts {},
    SavePrompt { id: Option<String>, name: String, content: String },
    DeletePrompt { id: String },
    PromptVersions { id: String },
    Goals {},
    SaveGoal { id: Option<String>, project_id: Option<String>, title: String, objective: String, steps: Vec<goals::Step> },
    GoalAction { id: String, action: String },
    RetryStep { id: String },
    DeleteGoal { id: String },
    GoalUrgency { id: String, priority: i64, due_ms: Option<i64>, retries: Option<u32> },
    GoalProposal { id: String, proposal: String, accept: bool },
    Backups {},
    CreateBackup {},
    ExportBackup { name: String, #[serde(default)] password: Option<String> },
    DeleteBackup { name: String },
    Warm { #[serde(default)] model: String },
    Worker { #[serde(default)] check: bool },
    Rights {},
    SetUpWsl {},
    Resident {},
    Unload { model: String },
    OldFiles { days: i64 },
    OutsideState {},
    OutsideOn { dir: String, password: String },
    OutsideOff {},
    OutsideNow {},
    RescueState {},
    VaultState {},
    VaultCode {},
    VaultOn { code: String },
    VaultOff {},
    VaultGoOn {},
    VaultOpen { code: String },
    VaultLeave {},
    Rescue { how: String, #[serde(default)] name: String },
    RestoreBackup { place: String, name: String, #[serde(default)] password: String, #[serde(default)] delete_again: bool },
    OldChats { days: i64 },
    Storage {},
    Space {},
    DeleteModel { name: String },
    CloseFinished {},
    Renewals {},
    Renew { place: String, name: String, sha256: String, back: bool },
    Moved {},
    Relocate { id: String, path: String, sure: bool },
    PackProject { id: String, password: String, anyway: bool },
    UnpackProject { name: String, password: String, into: String, id: Option<String> },
    Summarise { id: String },
    SupportReport {},
    Autostart { on: bool },
    Health {},
    ImportFiles {},
    ImportPreview { name: String },
    ImportChats { name: String, keys: Vec<String>, project_id: Option<String> },
    DaySummary { day: Option<String> },
    LockState {},
    Lock {},
    Unlock { secret: String },
    SetLock { current: String, passcode: Option<String> },
    LockAfter { minutes: i64 },
    ProjectCheck { id: String },
    RunCheck { id: String },
    SaveCheck { id: String, every: i64, online: bool, max_lines: i64 },
    IgnoreFinding { id: String, key: String, on: bool },
    ProjectRules { id: String },
    Tuning { run: bool },
    DecideTuning { id: String, accept: bool },
    ForgetWord { word: String },
    Handover { id: String, #[serde(default)] confidential: bool },
    CheckHandover { id: String, text: String },
    RuleTests { id: String },
    SaveRules { id: String, rules: Vec<rules::Rule> },
    Services { request: services::Request },
    Work { request: work::Request },
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action { Pause, Resume, Cancel }

#[derive(Clone)]
pub(crate) struct Assistant { inner: Arc<Inner> }
impl Assistant {
    pub(crate) fn new(dir: PathBuf, fence: Fence, emit: Box<dyn Fn(Value) + Send + Sync>, coder: Option<Arc<dyn Coder>>) -> Self {
        // Tests must never reach an Ollama that really runs here, with the owner's models.
        let to = if cfg!(test) { SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 9) } else { chat_http::ENDPOINT };
        Self::at(dir, fence, emit, coder, to)
    }
    fn at(dir: PathBuf, fence: Fence, emit: Box<dyn Fn(Value) + Send + Sync>, coder: Option<Arc<dyn Coder>>, endpoint: SocketAddrV4) -> Self {
        let opened = if dir.as_os_str().is_empty() { Err("ASSISTANT_STORE_FAILED") } else {
            std::fs::create_dir_all(&dir).map_err(|_| "ASSISTANT_STORE_FAILED").and_then(|_| store::open(&dir.join("assistant.sqlite")))
        };
        // Left over only if DAKZO was ended during a browser test.
        if !dir.as_os_str().is_empty() { let _ = std::fs::remove_dir_all(dir.join("browser")); }
        let a = Self { inner: Arc::new(Inner { dir, store: Mutex::new(opened), fence, emit, coder, endpoint, slots: Mutex::new(0), line: Default::default(), ours: Default::default(), #[cfg(test)] pretend: Default::default(), #[cfg(test)] pretend_desk: Mutex::default(), #[cfg(test)] pretend_room: Mutex::new(500 << 30), advancing: Mutex::new(()), sending: Default::default(), lanes: Default::default(), checking: Mutex::new(()), locked: Default::default(), reading: Default::default(), disk: Default::default(), cut_off: Mutex::default(), unsaved: Mutex::default(), summing: Default::default(), warming: Default::default(), unsummed: Default::default(), awake: Default::default(), load: Mutex::default(), heat: Mutex::default(), held: Mutex::default(), turns: Mutex::default(), browsing: Default::default(), bench: Mutex::default(), reader: Mutex::new(web::read), registry: Mutex::new(web::registry), active: Mutex::default() }) };
        a.lock_at_start();
        a.note_cut_off();
        a.settle_after_start();
        a.sweep();
        a.after_renewal();
        a
    }
    /// Emergency and shutdown path: no database, filesystem or IPC work.
    pub(crate) fn cancel_all(&self) -> usize {
        let active = self.inner.active.lock().unwrap_or_else(|e| e.into_inner());
        for run in active.values() { run.cancel.store(true, Ordering::Release) }
        active.len()
    }
    pub(crate) fn close_to_tray(&self) -> bool { self.inner.db().ok().and_then(|db| store::setting(&db, "close_to_tray")).as_deref() == Some("1") }
    pub(crate) fn language(&self) -> String { self.inner.db().ok().and_then(|db| store::setting(&db, "language")).unwrap_or_default() }
    pub(crate) fn start_scheduler(&self) {
        let weak = Arc::downgrade(&self.inner);
        let _ = std::thread::Builder::new().name("dakzo-scheduler".into()).spawn(move || for second in 1u64.. {
            if second == 1 { if let Some(inner) = weak.upgrade() { let a = Assistant { inner }; a.nobody_waits(); a.vault_at_start(); a.told_after_crash() } }
            std::thread::sleep(Duration::from_secs(1));
            let Some(inner) = weak.upgrade() else { return };
            let a = Assistant { inner };
            if second % 5 == 0 { a.watch_guardian(); a.watch_machine(); a.write_ends(); let _ = a.watch_clock(store::now_ms()); }
            if second % 15 == 0 { a.watch_heat(); let _ = a.go_on_after_restart(); }
            if second % 60 == 0 { let _ = a.watch_releases(); a.work_tick(); let _ = a.watch_space(store::now_ms()); }
            if second % 60 == 1 { a.watch_disk() }
            if second % 60 == 40 { a.watch_memory() }
            if second % 20 == 7 { a.tell_phone() }
            if second % 60 == 20 && worker::gave_up() { if let Ok(db) = a.inner.db() { let _ = store::notify(&db, "error", "The document reader stopped working", "WORKER_STOPPED", None); } }
            if second % 60 == 30 { a.watch_meaning(second / 60) }
            if second % 60 == 50 { a.watch_real() }
            if second > 20 && second % 5 == 3 { a.close_after_work(store::now_ms()) }
            if second % 60 == 45 { a.watch_summaries(store::now_ms()) }
            if second % 5 == 0 { let _ = a.tick(store::now_ms()); }
            else if (a.inner.fence)().is_ok() { let _ = a.defer_background().and_then(|wait| a.advance_goals(wait.is_none() && !modules::off(&*a.inner.db()?, "roadmaps"))); }
        });
    }
    /// Starts due schedules. A schedule is advanced before its run starts, so a
    /// crash can miss a run but can never start the same occurrence twice.
    fn tick(&self, now: i64) -> R<usize> {
        if let Err(code) = self.backup_if_due(now) {
            let db = self.inner.db()?;
            // One reminder a day, not one per tick.
            if !db.query_row("SELECT EXISTS(SELECT 1 FROM notifications WHERE title='Automatic backup failed' AND created_ms>?1)", [now - 86_400_000], |r| r.get(0)).map_err(store::db_err)? { store::notify(&db, "error", "Automatic backup failed", code, None)? }
        }
        self.outside_later(now);
        let _ = self.summary_if_due(now);
        let _ = self.remind_events(now);
        let _ = self.watch_night(now);
        if (self.inner.fence)().is_err() { return Ok(0) }
        let waiting = self.defer_background()?.is_some();
        let mut started = self.advance_goals(!waiting && !modules::off(&*self.inner.db()?, "roadmaps"))?;
        if waiting { return Ok(started) }
        let _ = self.check_if_due(now);
        let _ = self.tune_if_due(now);
        let _ = self.tidy(now);
        let _ = self.tidy_files(now);
        // What falls due while this part is off is made up for once or skipped later.
        if modules::off(&*self.inner.db()?, "schedules") { return Ok(started) }
        let due = store::rows(&*self.inner.db()?, "SELECT * FROM schedules WHERE enabled=1 AND next_ms<=?1 ORDER BY next_ms LIMIT 10", &[&now])?;
        for s in due {
            let id = s["id"].as_str().unwrap_or("").to_owned();
            let kind = s["kind"].as_str().unwrap_or("").to_owned();
            let late = now - s["next_ms"].as_i64().unwrap_or(now) > 10 * 60_000;
            let next = store::next_run(&*self.inner.db()?, &kind, None, s["minutes"].as_i64().unwrap_or(0), s["weekday"].as_i64().unwrap_or(0), now)?;
            store::one(&*self.inner.db()?, "UPDATE schedules SET next_ms=?2,last_ms=?3,enabled=CASE WHEN ?2 IS NULL THEN 0 ELSE enabled END WHERE id=?1", &[&id, &next, &now])?;
            let name = s["name"].as_str().unwrap_or("Schedule").to_owned();
            if late && s["catch_up"] == 0 {
                store::notify(&*self.inner.db()?, "warning", "Scheduled task skipped", &format!("{name} was due while DAKZO was closed."), None)?;
                continue;
            }
            let text = |k: &str| s[k].as_str().map(str::to_owned);
            let mode = text("mode").unwrap_or_default();
            let conversation = match text("conversation_id") {
                Some(c) => c,
                None => {
                    let db = self.inner.db()?;
                    let c = store::new_conversation(&db, text("project_id").as_deref(), &mode, "")?;
                    store::exec(&db, "UPDATE conversations SET title=?2,title_auto=0 WHERE id=?1", &[&c, &name])?;
                    store::exec(&db, "UPDATE schedules SET conversation_id=?2 WHERE id=?1", &[&id, &c])?;
                    c
                }
            };
            // The same work twice at once helps nobody; the next time it is due it runs again.
            if self.not_running_yet(Some(&conversation), None, &text("prompt").unwrap_or_default()).is_err() {
                store::notify(&*self.inner.db()?, "info", "Scheduled task skipped, the same task is already running", &name, Some(&conversation))?;
                continue;
            }
            match self.send(Some(conversation.clone()), None, &text("prompt").unwrap_or_default(), &mode, "", &[], None) {
                Ok(v) => { self.in_background(&v); started += 1 }
                Err(code) => store::notify(&*self.inner.db()?, "error", "Scheduled task did not start", &format!("{name}: {code}"), Some(&conversation))?,
            }
        }
        Ok(started + self.trigger_tick(now)?)
    }

    fn launch(&self, conversation: &str, parent: &str, mode: &str, model: &str, resume: Option<String>, active: &mut HashMap<String, Arc<RunControl>>) -> R<Value> {
        watchdog::held(&*self.inner.db()?, conversation)?;
        let (message, run) = (store::id(), store::id());
        let now = store::now_ms();
        {
            let db = self.inner.db()?;
            let t = db.unchecked_transaction().map_err(store::db_err)?;
            store::exec(&t, "INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES(?1,?2,?3,'assistant','','streaming',?4)", &[&message, &conversation, &parent, &now])?;
            store::exec(&t, "INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms) VALUES(?1,?2,?3,?4,?5,'queued',?6)", &[&run, &conversation, &message, &mode, &model, &now])?;
            store::exec(&t, "UPDATE conversations SET leaf_id=?2,updated_ms=?3,mode=?4,model=?5 WHERE id=?1", &[&conversation, &message, &now, &mode, &model])?;
            t.commit().map_err(store::db_err)?;
        }
        let control = Arc::new(RunControl { conversation: conversation.into(), resume, ..Default::default() });
        active.insert(run.clone(), control.clone());
        let work = engine::Run::new(self.inner.clone(), control, run.clone(), conversation.into(), message.clone());
        if std::thread::Builder::new().name("dakzo-assistant".into()).spawn(move || work.execute()).is_err() {
            active.remove(&run);
            let db = self.inner.db()?;
            store::exec(&db, "UPDATE messages SET status='failed',error='WORKER_START_FAILED' WHERE id=?1", &[&message])?;
            store::exec(&db, "UPDATE runs SET status='failed',error='WORKER_START_FAILED',ended_ms=?2 WHERE id=?1", &[&run, &now])?;
            return Err("WORKER_START_FAILED");
        }
        Ok(json!({"conversation_id":conversation,"run_id":run,"message_id":message}))
    }

    /// Whether another chat of the same project already works on the same
    /// request. The owner may still start it again.
    fn not_running_yet(&self, conversation: Option<&str>, project: Option<&str>, text: &str) -> R<()> {
        let plain = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
        let wanted = plain(text);
        // Short messages such as "go on" say nothing about the task.
        if wanted.len() < 3 { return Ok(()) }
        let db = self.inner.db()?;
        let project: Option<String> = match conversation {
            Some(c) => db.query_row("SELECT project_id FROM conversations WHERE id=?1", [c], |r| r.get(0)).optional().map_err(store::db_err)?.flatten(),
            None => project.filter(|p| !p.is_empty()).map(str::to_owned),
        };
        let busy = store::rows(&db, "SELECT m.content FROM runs r JOIN conversations c ON c.id=r.conversation_id JOIN messages a ON a.id=r.message_id JOIN messages m ON m.id=a.parent_id WHERE r.ended_ms IS NULL AND c.project_id IS ?1 AND c.id IS NOT ?2", &[&project, &conversation])?;
        if busy.iter().any(|m| m["content"].as_str().is_some_and(|t| plain(t) == wanted)) { Err("SAME_TASK_RUNNING") } else { Ok(()) }
    }
    #[allow(clippy::too_many_arguments)]
    fn send(&self, conversation: Option<String>, project: Option<String>, text: &str, mode: &str, model: &str, attachments: &[String], edit_of: Option<String>) -> R<Value> {
        (self.inner.fence)()?;
        valid_mode(mode)?;
        if let Some(c) = &conversation { watchdog::held(&*self.inner.db()?, c)? }
        let text = text.trim();
        if text.is_empty() && attachments.is_empty() { return Err("MESSAGE_EMPTY") }
        if text.len() > 200_000 || attachments.len() > 10 || model.len() > 64 { return Err("MESSAGE_TOO_LARGE") }
        let project = if conversation.is_none() { self.own_workspace(project, mode, text)? } else { project };
        let mut active = self.inner.active.lock().unwrap_or_else(|e| e.into_inner());
        if conversation.as_ref().is_some_and(|c| active.values().any(|r| &r.conversation == c)) { return Err("CONVERSATION_BUSY") }
        let (conversation, message) = self.enter(conversation, project, text, mode, model, attachments, edit_of)?;
        self.launch(&conversation, &message, mode, model, None, &mut active)
    }
    /// Writes a message of the owner into its chat, or into a new one.
    #[allow(clippy::too_many_arguments)]
    fn enter(&self, conversation: Option<String>, project: Option<String>, text: &str, mode: &str, model: &str, attachments: &[String], edit_of: Option<String>) -> R<(String, String)> {
        let db = self.inner.db()?;
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        let conversation = match conversation { Some(c) => c, None => store::new_conversation(&t, project.as_deref(), mode, model)? };
        let (leaf, untitled): (Option<String>, bool) = t.query_row("SELECT leaf_id,title_auto=1 AND leaf_id IS NULL FROM conversations WHERE id=?1", [&conversation], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
        let parent = match &edit_of {
            Some(m) => t.query_row("SELECT parent_id FROM messages WHERE id=?1 AND conversation_id=?2 AND role='user'", [m, &conversation], |r| r.get(0)).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?,
            None => leaf,
        };
        let message = store::id();
        store::exec(&t, "INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES(?1,?2,?3,'user',?4,'done',?5)", &[&message, &conversation, &parent, &text, &store::now_ms()])?;
        for a in attachments { store::one(&t, "UPDATE attachments SET message_id=?2,conversation_id=?3 WHERE id=?1 AND message_id IS NULL", &[a, &message, &conversation])? }
        if let Some(old) = &edit_of {
            for a in store::rows(&t, "SELECT id FROM attachments WHERE message_id=?1", &[old])? {
                let (from, to) = (a["id"].as_str().unwrap_or("").to_owned(), store::id());
                let dir = self.inner.dir.join("attachments");
                std::fs::copy(dir.join(&from), dir.join(&to)).map_err(|_| "ATTACHMENT_UNAVAILABLE")?;
                store::exec(&t, "INSERT INTO attachments SELECT ?2,conversation_id,?3,name,mime,kind,size,sha256,created_ms FROM attachments WHERE id=?1", &[&from, &to, &message])?;
            }
        }
        if untitled { store::exec(&t, "UPDATE conversations SET title=?2 WHERE id=?1", &[&conversation, &auto_title(if text.is_empty() { "Attachment" } else { text })])?; }
        t.commit().map_err(store::db_err)?;
        Ok((conversation, message))
    }

    /// A folder that may become a project: never DAKZO's own data.
    fn usable_root(&self, path: &str) -> R<PathBuf> {
        let (root, dir) = (files::root(path)?, &self.inner.dir);
        if root.starts_with(dir) || std::fs::canonicalize(dir).is_ok_and(|d| root.starts_with(&d) || d.starts_with(&root)) { return Err("PROJECT_PATH_REJECTED") }
        // The folder that holds the running program is not a project; folders in it may be.
        if std::env::current_exe().ok().and_then(|e| std::fs::canonicalize(e.parent()?).ok()).is_some_and(|d| root == d) { return Err("PROJECT_PATH_REJECTED") }
        Ok(root)
    }
    fn project_root(&self, id: &str) -> R<PathBuf> {
        let path: String = self.inner.db()?.query_row("SELECT path FROM projects WHERE id=?1", [id], |r| r.get(0)).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
        let root = files::root(&path)?;
        tryout::recall(&*self.inner.db()?, id, &root)?;
        Ok(root)
    }
    /// Lets a task that nobody waits for step aside while it runs.
    fn in_background(&self, sent: &Value) { if let Ok(c) = self.control(sent["run_id"].as_str().unwrap_or("")) { c.background.store(true, Ordering::Release) } }
    fn control(&self, run: &str) -> R<Arc<RunControl>> { self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).get(run).cloned().ok_or("TASK_NOT_RUNNING") }
    fn idle(&self, conversation: &str) -> R<()> {
        if self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).values().any(|r| r.conversation == conversation) { Err("CONVERSATION_BUSY") } else { Ok(()) }
    }

    fn serve(&self, request: Request) -> R<Value> {
        use Request as Q;
        let inner = &self.inner;
        modules::gate(self, &request)?;
        match request {
            Q::Bootstrap {} => {
                let db = inner.db()?;
                let settings: serde_json::Map<_, _> = store::rows(&db, &format!("SELECT key,value FROM settings WHERE {}", keeping::INTERNAL), &[])?.into_iter().filter_map(|r| Some((r["key"].as_str()?.to_owned(), r["value"].clone()))).collect();
                Ok(json!({"settings":settings,"conversations":store::conversations(&db, "")?,"projects":projects(&db)?,"unread":unread(&db)?,"blocked":(inner.fence)().err()}))
            }
            Q::Status {} => {
                let active: Vec<String> = inner.active.lock().unwrap_or_else(|e| e.into_inner()).values().map(|r| r.conversation.clone()).collect();
                Ok(json!({"blocked":(inner.fence)().err(),"active":active,"unread":unread(&*inner.db()?)?,"quiet":upkeep::quiet(&*inner.db()?),"waiting":self.defer_background()?}))
            }
            Q::RelatedChats { query } => self.related_chats(&query),
            Q::Meaning {} => self.meaning_state(),
            Q::Conversations { query } => Ok(store::conversations(&*inner.db()?, &query)?.into()),
            Q::Conversation { id } => {
                let db = inner.db()?;
                let mut c = store::row(&db, "SELECT * FROM conversations WHERE id=?1", &[&id])?;
                let mut messages = store::branch(&db, &id, None)?;
                c["runs"] = cloudchat::noted(&db, &id, store::runs(&db, &id)?)?.into();
                c["imported"] = imports::origin(&db, &id)?.into();
                c["summary"] = recall::of(&db, &id)?;
                drop(db);
                let live = inner.active.lock().unwrap_or_else(|e| e.into_inner()).values().find(|r| r.conversation == id).cloned();
                if let (Some(run), Some(m)) = (live, messages.last_mut().filter(|m| m["status"] == "streaming")) {
                    let text = run.live.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    if text.len() > m["content"].as_str().map_or(0, str::len) { m["content"] = text.into() }
                }
                c["messages"] = messages.into();
                let verdict = inner.verdict(&id)?;
                if let Some(last) = c["runs"].as_array_mut().and_then(|r| r.last_mut()) { last["verdict"] = verdict }
                c["criteria"] = criteria::set(&*inner.db()?, &id)?;
                Ok(c)
            }
            Q::UpdateConversation { id, title, pinned, archived, project_id } => {
                let db = inner.db()?;
                if let Some(t) = title {
                    let t = t.trim();
                    if t.is_empty() || t.len() > 400 { return Err("TITLE_REJECTED") }
                    store::one(&db, "UPDATE conversations SET title=?2,title_auto=0 WHERE id=?1", &[&id, &t])?;
                }
                if let Some(v) = pinned { store::one(&db, "UPDATE conversations SET pinned=?2 WHERE id=?1", &[&id, &v])? }
                if let Some(v) = archived { store::one(&db, "UPDATE conversations SET archived=?2 WHERE id=?1", &[&id, &v])? }
                if let Some(v) = project_id { store::one(&db, "UPDATE conversations SET project_id=?2 WHERE id=?1", &[&id, &(!v.is_empty()).then_some(v)])? }
                Ok(Value::Null)
            }
            Q::DeleteConversation { id } => {
                self.delete_conversation(&id)?;
                criteria::tidy(&*inner.db()?)?;
                Ok(Value::Null)
            }
            Q::ForkConversation { id, message_id } => {
                let db = inner.db()?;
                let path = store::branch(&db, &id, Some(&message_id))?;
                if path.is_empty() { return Err("NOT_FOUND") }
                let t = db.unchecked_transaction().map_err(store::db_err)?;
                let new = store::id();
                store::exec(&t, "INSERT INTO conversations(id,project_id,title,title_auto,mode,model,created_ms,updated_ms) SELECT ?2,project_id,title||' (branch)',0,mode,model,?3,?3 FROM conversations WHERE id=?1", &[&id, &new, &store::now_ms()])?;
                let mut parent: Option<String> = None;
                for m in path {
                    let (old, next) = (m["id"].as_str().unwrap_or("").to_owned(), store::id());
                    store::exec(&t, "INSERT INTO messages SELECT ?2,?3,?4,role,content,CASE status WHEN 'streaming' THEN 'interrupted' ELSE status END,error,steering,created_ms FROM messages WHERE id=?1", &[&old, &next, &new, &parent])?;
                    for a in m["attachments"].as_array().into_iter().flatten() {
                        let (from, to) = (a["id"].as_str().unwrap_or("").to_owned(), store::id());
                        let dir = inner.dir.join("attachments");
                        std::fs::copy(dir.join(&from), dir.join(&to)).map_err(|_| "ATTACHMENT_UNAVAILABLE")?;
                        store::exec(&t, "INSERT INTO attachments SELECT ?2,?3,?4,name,mime,kind,size,sha256,created_ms FROM attachments WHERE id=?1", &[&from, &to, &new, &next])?;
                    }
                    parent = Some(next);
                }
                store::exec(&t, "UPDATE conversations SET leaf_id=?2 WHERE id=?1", &[&new, &parent])?;
                if broker::careful(&t, &id)? { broker::mark(&t, &new)? }
                t.commit().map_err(store::db_err)?;
                Ok(json!({"conversation_id":new}))
            }
            Q::SelectBranch { conversation_id, message_id } => {
                self.idle(&conversation_id)?;
                let db = inner.db()?;
                let leaf = store::deepest(&db, &message_id)?;
                store::one(&db, "UPDATE conversations SET leaf_id=?2 WHERE id=?1 AND EXISTS(SELECT 1 FROM messages WHERE id=?2 AND conversation_id=?1)", &[&conversation_id, &leaf])?;
                Ok(Value::Null)
            }
            Q::ExportConversation { id } => {
                let (title, text) = {
                    let db = inner.db()?;
                    let title: String = db.query_row("SELECT title FROM conversations WHERE id=?1", [&id], |r| r.get(0)).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
                    let mut text = format!("# {title}\n");
                    for m in store::branch(&db, &id, None)? { text.push_str(&format!("\n## {}\n\n{}\n", if m["role"] == "user" { "You" } else { "DAKZO" }, m["content"].as_str().unwrap_or(""))) }
                    (title, text)
                };
                inner.save_artifact(&id, None, &format!("{}.md", title.replace(['/', '\\'], "-")), text.as_bytes())
            }
            Q::Send { conversation_id, project_id, text, mode, model, attachments, edit_of, again, criteria } => {
                if again != Some(true) && attachments.is_empty() && edit_of.is_none() { self.not_running_yet(conversation_id.as_deref(), project_id.as_deref(), &text)? }
                // Written down before the work begins.
                let conversation_id = if criteria.is_empty() { conversation_id } else if text.trim().is_empty() && attachments.is_empty() { return Err("MESSAGE_EMPTY") } else { Some(self.chat_with(conversation_id, project_id.as_deref(), &mode, &model, &text, criteria)?) };
                self.send(conversation_id, project_id, &text, &mode, &model, &attachments, edit_of)
            }
            Q::Retry { message_id, mode, model } => {
                (inner.fence)()?;
                valid_mode(&mode)?;
                let mut active = inner.active.lock().unwrap_or_else(|e| e.into_inner());
                let (conversation, parent): (String, Option<String>) = inner.db()?.query_row("SELECT conversation_id,parent_id FROM messages WHERE id=?1 AND role='assistant'", [&message_id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
                // An imported chat can begin with an answer that has no question.
                let parent = parent.ok_or("NOT_FOUND")?;
                if active.values().any(|r| r.conversation == conversation) { return Err("CONVERSATION_BUSY") }
                self.launch(&conversation, &parent, &mode, &model, None, &mut active)
            }
            // A text for a cloud AI is approved each time, so nothing goes on with it.
            Q::ContinueRun { run_id } => { if cloudchat::is_cloud(&*inner.db()?, &run_id)? { return Err("CLOUD_ASK_AGAIN") } self.continue_run(run_id) }
            Q::Instruct { run_id, text, redirect } => {
                let text = text.trim();
                if text.is_empty() || text.len() > 20_000 { return Err("MESSAGE_EMPTY") }
                let control = self.control(&run_id)?;
                {
                    let db = inner.db()?;
                    let user: String = db.query_row("SELECT m.parent_id FROM runs r JOIN messages m ON m.id=r.message_id WHERE r.id=?1", [&run_id], |r| r.get(0)).map_err(store::db_err)?;
                    store::one(&db, "UPDATE messages SET steering=json_insert(steering,'$[#]',?2) WHERE id=?1", &[&user, &text])?;
                }
                control.queued.lock().unwrap_or_else(|e| e.into_inner()).push(text.into());
                if redirect { control.redirect.store(true, Ordering::Release) }
                (inner.emit)(json!({"type":"changed","conversation_id":control.conversation}));
                Ok(Value::Null)
            }
            Q::Control { run_id, action } => {
                let control = self.control(&run_id)?;
                match action {
                    Action::Cancel => control.cancel.store(true, Ordering::Release),
                    Action::Resume => {
                        control.pause.store(false, Ordering::Release);
                        // The owner wants it now, whatever else the computer does.
                        control.background.store(false, Ordering::Release);
                        control.share.store(true, Ordering::Release);
                    }
                    Action::Pause => {
                        control.pause.store(true, Ordering::Release);
                        store::exec(&*inner.db()?, "UPDATE runs SET status='pausing' WHERE id=?1 AND status='running'", &[&run_id])?;
                    }
                }
                if matches!(action, Action::Resume) { store::exec(&*inner.db()?, "UPDATE runs SET status='running' WHERE id=?1 AND status='pausing'", &[&run_id])?; }
                (inner.emit)(json!({"type":"changed","conversation_id":control.conversation}));
                Ok(Value::Null)
            }
            Q::CancelAll {} => Ok(json!({"requested":self.cancel_all()})),
            Q::Decide { approval_id, approve, note, allow_edits, without_review } => {
                if approve { (inner.fence)()? }
                if note.len() > 2000 { return Err("MESSAGE_TOO_LARGE") }
                let db = inner.db()?;
                let (run, kind): (String, String) = db.query_row("SELECT run_id,kind FROM approvals WHERE id=?1", [&approval_id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
                if approve && kind == "commit" { gate::commit(&db, &approval_id, without_review)? }
                let control = self.control(&run)?;
                if approve && allow_edits && kind == "edit" { control.allow_edits.store(true, Ordering::Release) }
                store::one(&db, "UPDATE approvals SET status=?2,note=?3,decided_ms=?4 WHERE id=?1 AND status='pending'", &[&approval_id, &if approve { "approved" } else { "rejected" }, &note.trim(), &store::now_ms()]).map_err(|_| "APPROVAL_NOT_PENDING")?;
                Ok(Value::Null)
            }
            Q::UndoEdit { edit_id } => {
                (inner.fence)()?;
                let db = inner.db()?;
                let e = store::row(&db, "SELECT e.*,p.path AS root,r.conversation_id FROM edits e JOIN projects p ON p.id=e.project_id JOIN runs r ON r.id=e.run_id WHERE e.id=?1 AND e.state='applied'", &[&edit_id])?;
                let get = |k: &str| e[k].as_str().unwrap_or("").to_owned();
                let root = files::root(&get("root"))?;
                let path = get("path");
                if e["before_sha256"].is_null() {
                    if files::sha(&files::read_bytes(&root, &path)?) != get("after_sha256") { return Err("FILE_CHANGED_SINCE_EDIT") }
                    std::fs::remove_file(files::resolve(&root, &path)?).map_err(|_| "FILE_WRITE_FAILED")?;
                } else {
                    let bytes = vault::read(&inner.dir.join("backups").join(&edit_id)).map_err(|_| "BACKUP_UNAVAILABLE")?;
                    if files::sha(&bytes) != get("before_sha256") { return Err("BACKUP_UNAVAILABLE") }
                    files::write_checked(&root, &path, Some(&get("after_sha256")), &bytes).map_err(|c| if c == "FILE_CHANGED_SINCE_APPROVAL" { "FILE_CHANGED_SINCE_EDIT" } else { c })?;
                }
                store::one(&db, "UPDATE edits SET state='undone' WHERE id=?1", &[&edit_id])?;
                Ok(Value::Null)
            }
            Q::UndoRun { run_id } => {
                // Newest first, so several edits of one file come off in order.
                let all = store::rows(&*inner.db()?, "SELECT id FROM edits WHERE run_id=?1 AND state='applied' ORDER BY created_ms DESC,rowid DESC", &[&run_id])?;
                if all.is_empty() { return Err("NOT_FOUND") }
                let mut undone = 0;
                for e in &all { match self.serve(Request::UndoEdit { edit_id: e["id"].as_str().unwrap_or("").into() }) { Ok(_) => undone += 1, Err(code) if undone == 0 => return Err(code), Err(code) => return Ok(json!({"undone":undone,"left":all.len() - undone,"error":code})) } }
                Ok(json!({"undone":undone,"left":0,"error":null}))
            }
            Q::Feedback { run_id, value } => { store::one(&*inner.db()?, "UPDATE runs SET feedback=?2 WHERE id=?1", &[&run_id, &value.clamp(-1, 1)])?; Ok(Value::Null) }
            Q::Upload { name, data } => {
                let name = file_name(&name)?;
                if data.len() > MAX_ATTACHMENT / 3 * 4 + 8 { return Err("FILE_TOO_LARGE") }
                let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "ATTACHMENT_REJECTED")?;
                if bytes.is_empty() { return Err("ATTACHMENT_EMPTY") }
                let (kind, found) = sniff(&bytes);
                let id = store::id();
                let dir = inner.dir.join("attachments");
                std::fs::create_dir_all(&dir).and_then(|_| vault::write(&dir.join(&id), &bytes)).map_err(|_| "ATTACHMENT_WRITE_FAILED")?;
                let db = inner.db()?;
                store::exec(&db, "INSERT INTO attachments(id,name,mime,kind,size,sha256,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7)", &[&id, &name, &found.unwrap_or(if kind == "text" { "text/plain" } else { "application/octet-stream" }), &kind, &(bytes.len() as i64), &files::sha(&bytes), &store::now_ms()])?;
                store::row(&db, "SELECT id,name,mime,kind,size FROM attachments WHERE id=?1", &[&id])
            }
            Q::Attachment { id } => { let row = store::row(&*inner.db()?, "SELECT * FROM attachments WHERE id=?1", &[&id])?; preview(row, &inner.dir.join("attachments").join(uuid(&id)?)) }
            Q::Projects {} => Ok(projects(&*inner.db()?)?.into()),
            Q::AddProject { path, name } => {
                let root = self.usable_root(&path)?;
                let shown = plain(&root);
                let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| root.file_name().map_or(shown.clone(), |n| n.to_string_lossy().into_owned()));
                let db = inner.db()?;
                store::exec(&db, "INSERT INTO projects(id,name,path,created_ms) VALUES(?1,?2,?3,?4) ON CONFLICT(path) DO UPDATE SET archived=0", &[&store::id(), &name.trim(), &shown, &store::now_ms()])?;
                store::row(&db, "SELECT * FROM projects WHERE path=?1", &[&shown])
            }
            Q::UpdateProject { id, name, instructions, archived } => {
                let db = inner.db()?;
                if let Some(v) = name { if v.trim().is_empty() || v.len() > 200 { return Err("TITLE_REJECTED") } store::one(&db, "UPDATE projects SET name=?2 WHERE id=?1", &[&id, &v.trim()])? }
                if let Some(v) = instructions { if v.len() > 8000 { return Err("MESSAGE_TOO_LARGE") } store::one(&db, "UPDATE projects SET instructions=?2 WHERE id=?1", &[&id, &v])? }
                if let Some(v) = archived { store::one(&db, "UPDATE projects SET archived=?2 WHERE id=?1", &[&id, &v])? }
                Ok(Value::Null)
            }
            Q::ProjectFiles { id, path } => {
                let (files, more) = files::list(&self.project_root(&id)?, &path, &|| false)?;
                Ok(json!({"files":files,"more":more}))
            }
            Q::ProjectFile { id, path } => Ok(json!({"path":path,"text":redact::redact(&files::read_text(&self.project_root(&id)?, &path)?)})),
            Q::ProjectInfo { id } => {
                let root = self.project_root(&id)?;
                let profile = crate::development::project_access::summary(&root);
                let git = |args: &[&str]| files::git(&root, args, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text);
                let is_git = root.join(".git").exists();
                Ok(json!({"profile":profile.as_ref().ok(),"profile_error":profile.as_ref().err(),"git":is_git.then(|| json!({"branch":git(&["branch","--show-current"]),"head":git(&["log","-1","--format=%h %s"]),"remote":git(&["remote","get-url","origin"]),"changes":git(&["status","--short"]).map(|t| t.lines().count())}))}))
            }
            Q::OpenLink { url } => open_link(&url),
            Q::Notice { text } => { (inner.emit)(json!({"type":"notice","text":text.chars().take(200).collect::<String>()})); Ok(Value::Null) }
            Q::Browse { path } => browse(path.as_deref()),
            Q::Tasks {} => {
                let mut all = store::rows(&*inner.db()?, "SELECT r.*,c.title,(SELECT title FROM activities a WHERE a.run_id=r.id ORDER BY id DESC LIMIT 1) AS latest FROM runs r JOIN conversations c ON c.id=r.conversation_id ORDER BY r.ended_ms IS NOT NULL,r.created_ms DESC LIMIT 100", &[])?;
                // A finished answer is not a finished task.
                let mut seen: HashMap<String, Value> = HashMap::new();
                for r in &mut all {
                    let c = r["conversation_id"].as_str().unwrap_or("").to_owned();
                    if r["status"] != "completed" || seen.contains_key(&c) { continue }
                    let v = inner.verdict(&c)?;
                    r["verdict"] = v["state"].clone();
                    seen.insert(c, v);
                }
                Ok(all.into())
            }
            Q::Artifacts {} => Ok(store::rows(&*inner.db()?, "SELECT a.*,c.title AS conversation,p.name AS project FROM artifacts a LEFT JOIN conversations c ON c.id=a.conversation_id LEFT JOIN projects p ON p.id=a.project_id ORDER BY a.created_ms DESC LIMIT 500", &[])?.into()),
            Q::Artifact { id } => { let row = store::row(&*inner.db()?, "SELECT * FROM artifacts WHERE id=?1", &[&id])?; preview(row, &inner.dir.join("artifacts").join(uuid(&id)?)) }
            Q::ExportArtifact { id } => {
                let row = store::row(&*inner.db()?, "SELECT * FROM artifacts WHERE id=?1", &[&id])?;
                let bytes = vault::read(&inner.dir.join("artifacts").join(uuid(&id)?)).map_err(|_| "ARTIFACT_UNAVAILABLE")?;
                if row["sha256"].as_str() != Some(files::sha(&bytes).as_str()) { return Err("ARTIFACT_UNAVAILABLE") }
                upkeep::to_downloads(row["name"].as_str().unwrap_or(""), |mut f| std::io::Write::write_all(&mut f, &bytes))
            }
            Q::DeleteArtifact { id } => { store::one(&*inner.db()?, "DELETE FROM artifacts WHERE id=?1", &[&id])?; let _ = std::fs::remove_file(inner.dir.join("artifacts").join(uuid(&id)?)); Ok(Value::Null) }
            Q::Memories {} => {
                let mut all = knowledge::review(inner, None)?;
                { let db = inner.db()?; for m in &mut all { let v = keeping::versions(&db, &format!("memory:{}", m["id"].as_str().unwrap_or(""))); m["versions"] = json!(v); } }
                all.extend(store::rows(&*inner.db()?, "SELECT m.*,p.name AS project FROM memories m LEFT JOIN projects p ON p.id=m.project_id WHERE m.superseded_by IS NOT NULL ORDER BY m.updated_ms DESC", &[])?.into_iter().map(|mut m| { for k in ["files", "stale", "conflicts", "versions"] { m[k] = json!([]) } m }));
                Ok(all.into())
            }
            Q::SaveMemory { id, project_id, kind, content, mut files, more } => {
                // Left out by a caller that does not know the details: they stay.
                let more = { let db = inner.db()?; match more { Some(m) => m, None => id.as_deref().map(|id| lessons::of(&json!({"more":lessons::load(&db, id)}))).unwrap_or_default() }.checked(&db, &kind)? };
                files.extend(more.tests.iter().cloned());
                let links = inner.memory_links(project_id.as_deref(), &content, &files)?;
                let db = inner.db()?;
                let Some(id) = id else {
                    let id = inner.add_memory(&db, project_id.as_deref(), &kind, &content, "Added by you", "approved", &links)?;
                    lessons::save(&db, &id, &more, None)?;
                    return Ok(json!({"id":id}));
                };
                let content = redact::redact(content.trim());
                if content.is_empty() || content.len() > 2000 || !["preference", "fact", "rule", "lesson", "solution"].contains(&kind.as_str()) { return Err("MEMORY_REJECTED") }
                let known = lessons::load(&db, &id);
                let changed = lessons::of(&json!({"more":known})) != more;
                if let Some(mut old) = store::rows(&db, "SELECT kind,content,source,updated_ms FROM memories WHERE id=?1 AND (content<>?2 OR kind<>?3 OR ?4)", &[&id, &content, &kind, &changed])?.pop() { old["more"] = known; keeping::remember(&db, &format!("memory:{id}"), old)? }
                // New wording must be compared with the others again.
                store::exec(&db, "DELETE FROM memory_pairs WHERE (a=?1 OR b=?1) AND EXISTS(SELECT 1 FROM memories WHERE id=?1 AND (content<>?2 OR ?3))", &[&id, &content, &changed])?;
                store::one(&db, "UPDATE memories SET project_id=?2,kind=?3,content=?4,status='approved',superseded_by=NULL,files=?5,revision=?6,updated_ms=?7 WHERE id=?1", &[&id, &project_id, &kind, &content, &links.0, &links.1, &store::now_ms()])?;
                lessons::save(&db, &id, &more, None)?;
                Ok(json!({"id":id}))
            }
            Q::ResolveMemory { keep, other, both } => { knowledge::resolve(&*inner.db()?, &keep, &other, both)?; Ok(Value::Null) }
            Q::RestoreMemory { id } => { store::one(&*inner.db()?, "UPDATE memories SET superseded_by=NULL WHERE id=?1", &[&id])?; Ok(Value::Null) }
            Q::DeleteMemory { id } => { keeping::forget_memory(&*inner.db()?, &id)?; inner.forget_meaning("memory", Some(&id)); Ok(Value::Null) }
            Q::Schedules {} => Ok(store::rows(&*inner.db()?, "SELECT s.*,p.name AS project FROM schedules s LEFT JOIN projects p ON p.id=s.project_id ORDER BY s.enabled DESC,s.next_ms", &[])?.into()),
            Q::SaveSchedule { id, name, prompt, mode, project_id, kind, at_ms, minutes, weekday, catch_up, enabled } => {
                if name.trim().is_empty() || name.len() > 200 || prompt.trim().is_empty() || prompt.len() > 20_000 || !["ask", "plan", "review"].contains(&mode.as_str()) { return Err("SCHEDULE_REJECTED") }
                let db = inner.db()?;
                let now = store::now_ms();
                let next = store::next_run(&db, &kind, at_ms, minutes, weekday, now)?;
                if enabled && next.is_none() { return Err("SCHEDULE_IN_PAST") }
                let next = next.filter(|_| enabled);
                let id = id.unwrap_or_else(store::id);
                store::exec(&db, "INSERT INTO schedules(id,name,prompt,mode,project_id,kind,at_ms,minutes,weekday,catch_up,enabled,next_ms,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
                    ON CONFLICT(id) DO UPDATE SET name=?2,prompt=?3,mode=?4,project_id=?5,kind=?6,at_ms=?7,minutes=?8,weekday=?9,catch_up=?10,enabled=?11,next_ms=?12", &[&id, &name.trim(), &prompt.trim(), &mode, &project_id, &kind, &at_ms, &minutes, &weekday, &catch_up, &enabled, &next, &now])?;
                Ok(json!({"id":id,"next_ms":next}))
            }
            Q::DeleteSchedule { id } => { store::one(&*inner.db()?, "DELETE FROM schedules WHERE id=?1", &[&id])?; Ok(Value::Null) }
            Q::Notifications {} => Ok(store::rows(&*inner.db()?, "SELECT * FROM notifications ORDER BY id DESC LIMIT 200", &[])?.into()),
            Q::ReadNotifications {} => { store::exec(&*inner.db()?, "UPDATE notifications SET read=1 WHERE read=0", &[])?; Ok(Value::Null) }
            Q::SaveSetting { key, value } => {
                let (_, max) = SETTINGS.iter().find(|(k, _)| *k == key).ok_or("SETTING_REJECTED")?;
                if value.len() > *max { return Err("SETTING_REJECTED") }
                modules::valid(&key, &value)?;
                // The switch for web pages is a permission and is recorded as one.
                if key == "web" { return self.set_permission("web", None, value == "1") }
                store::exec(&*inner.db()?, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key, &value])?;
                if ["behind", "cpu_cap", "night", "night_from", "night_to"].contains(&key.as_str()) { let _ = inner.step_back(); }
                if key == "meaning" { if value == "0" { self.clear_meaning()? } else { self.start_meaning(true, true) } }
                Ok(Value::Null)
            }
            Q::Usage {} => Ok(store::rows(&*inner.db()?, "SELECT model,mode,COUNT(*) AS runs,SUM(status='completed') AS completed,SUM(status='failed') AS failed,SUM(input_tokens) AS input_tokens,SUM(output_tokens) AS output_tokens,SUM(feedback) AS feedback,SUM(COALESCE(ended_ms-started_ms,0)) AS busy_ms FROM runs WHERE model<>'' GROUP BY model,mode ORDER BY runs DESC", &[])?.into()),
            Q::Prompts {} => Ok(store::rows(&*inner.db()?, "SELECT * FROM prompts ORDER BY name COLLATE NOCASE", &[])?.into()),
            Q::SavePrompt { id, name, content } => {
                if name.trim().is_empty() || name.len() > 200 || content.trim().is_empty() || content.len() > 20_000 { return Err("PROMPT_REJECTED") }
                let id = id.unwrap_or_else(store::id);
                let db = inner.db()?;
                if let Some(old) = store::rows(&db, "SELECT name,content,updated_ms FROM prompts WHERE id=?1", &[&id])?.pop().filter(|o| o["name"] != name.trim() || o["content"] != content.trim()) {
                    keeping::remember(&db, &format!("prompt:{id}"), old)?;
                }
                store::exec(&db, "INSERT INTO prompts VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET name=?2,content=?3,updated_ms=?4", &[&id, &name.trim(), &content.trim(), &store::now_ms()])?;
                Ok(json!({"id":id}))
            }
            Q::DeletePrompt { id } => {
                let db = inner.db()?;
                store::one(&db, "DELETE FROM prompts WHERE id=?1", &[&id])?;
                store::exec(&db, "DELETE FROM settings WHERE key=?1", &[&format!("prompt:{id}")])?;
                store::exec(&db, "DELETE FROM records WHERE id=?1", &[&format!("better-{id}")])?;
                Ok(Value::Null)
            }
            Q::PromptVersions { id } => Ok(keeping::versions(&*inner.db()?, &format!("prompt:{id}")).into()),
            Q::Goals {} => goals::list(&*inner.db()?),
            Q::SaveGoal { id, project_id, title, objective, steps } => Ok(json!({"id":inner.with_roadmaps(|db| goals::save(db, id, project_id.as_deref(), &title, &objective, &steps))?})),
            Q::GoalAction { id, action } => {
                if action == "start" { (inner.fence)()? }
                goals::set_status(&*inner.db()?, &id, &action)?;
                if action == "start" && self.defer_background()?.is_none() { self.advance_goals(true)?; }
                Ok(Value::Null)
            }
            Q::RetryStep { id } => { (inner.fence)()?; inner.with_roadmaps(|db| goals::retry(db, &id))?; Ok(Value::Null) }
            Q::DeleteGoal { id } => {
                // Its chats stay in History; a running roadmap is paused first.
                inner.with_roadmaps(|db| goals::delete(db, &id))?;
                Ok(Value::Null)
            }
            Q::GoalUrgency { id, priority, due_ms, retries } => { inner.with_roadmaps(|db| goals::urgency(db, &id, priority, due_ms, retries))?; Ok(Value::Null) }
            Q::GoalProposal { id, proposal, accept } => { inner.with_roadmaps(|db| goals::decide(db, &id, &proposal, accept))?; Ok(Value::Null) }
            Q::Backups {} => Ok(self.backups()?.into()),
            Q::CreateBackup {} => self.backup("manual"),
            Q::ExportBackup { name, password } => self.export_backup(&name, password.as_deref()),
            Q::DeleteBackup { name } => self.delete_backup(&name),
            Q::Warm { model } => self.warm(&model),
            Q::Worker { check } => worker::look(check),
            Q::Rights {} => Ok(self.rights()),
            Q::SetUpWsl {} => self.set_up_wsl(),
            Q::Resident {} => self.resident(),
            Q::Unload { model } => self.unload(&model),
            Q::OldFiles { days } => self.old_files(days),
            Q::OutsideState {} => self.outside_state(),
            Q::OutsideOn { dir, password } => self.outside_on(&dir, &password),
            Q::OutsideOff {} => self.outside_off(),
            Q::OutsideNow {} => { self.outside_copy(store::now_ms(), true)?; self.outside_state() }
            Q::VaultState {} => self.vault_state(),
            Q::VaultCode {} => self.vault_code(),
            Q::VaultOn { code } => self.vault_on(&code),
            Q::VaultOff {} => self.vault_off(),
            Q::VaultGoOn {} => self.vault_go_on().and_then(|()| self.vault_state()),
            Q::VaultOpen { code } => self.vault_open(&code),
            Q::VaultLeave {} => self.vault_leave(),
            Q::RescueState {} => self.rescue_state(),
            Q::Rescue { how, name } => self.rescue(&how, &name),
            Q::RestoreBackup { place, name, password, delete_again } => { let done = self.restore(&place, &name, &password, delete_again)?; self.tell_missing(); Ok(done) }
            Q::Storage {} => self.storage(),
            Q::Space {} => self.space(),
            Q::DeleteModel { name } => self.delete_model(&name),
            Q::CloseFinished {} => self.close_finished(),
            Q::Renewals {} => self.renewals(),
            Q::Renew { place, name, sha256, back } => self.renew(&place, &name, &sha256, back),
            Q::Moved {} => self.moved(),
            Q::Relocate { id, path, sure } => self.relocate(&id, &path, sure),
            Q::PackProject { id, password, anyway } => self.pack_project(&id, &password, anyway),
            Q::UnpackProject { name, password, into, id } => self.unpack_project(&name, &password, &into, id.as_deref()),
            Q::Summarise { id } => self.summarise(&id),
            Q::OldChats { days } => self.old_chats(days),
            Q::SupportReport {} => self.report(),
            Q::ImportFiles {} => self.import_files(),
            Q::ImportPreview { name } => self.import_preview(&name),
            Q::ImportChats { name, keys, project_id } => self.import_chats(&name, &keys, project_id.as_deref()),
            Q::DaySummary { day } => digest::day(&*inner.db()?, day.as_deref(), store::now_ms()),
            Q::LockState {} => self.lock_state(),
            Q::Lock {} => self.lock(),
            Q::Unlock { secret } => self.unlock(&secret),
            Q::SetLock { current, passcode } => self.set_lock(&current, passcode.as_deref()),
            Q::LockAfter { minutes } => self.lock_after(minutes),
            Q::ProjectCheck { id } => self.check_state(&id),
            Q::RunCheck { id } => self.check(&id, false, &web::service),
            Q::SaveCheck { id, every, online, max_lines } => self.save_check(&id, every, online, max_lines),
            Q::IgnoreFinding { id, key, on } => self.ignore_finding(&id, &key, on),
            Q::ProjectRules { id } => Ok(json!(rules::of(&*inner.db()?, &id)?)),
            Q::Tuning { run } => self.tuning(run),
            Q::DecideTuning { id, accept } => self.decide_tuning(&id, accept),
            Q::ForgetWord { word } => self.forget_word(&word),
            Q::Handover { id, confidential } => self.handover(&id, confidential),
            Q::CheckHandover { id, text } => self.check_handover(&id, &text),
            Q::RuleTests { id } => self.rule_tests(&id),
            Q::SaveRules { id, rules } => self.save_rules(&id, rules),
            Q::Services { request } => self.services(request),
            Q::Work { request } => self.work(request),
            Q::Autostart { on } => upkeep::set_autostart(on),
            Q::Health {} => {
                // Models that cannot answer are no choice for a chat.
                let models = inner.models().map(|mut m| { m.retain(|m| !meaning::reads_only(&m.name)); m });
                let git = files::git(&std::env::temp_dir(), &["--version"], false, &|| false);
                Ok(json!({
                    "execution": (inner.fence)().err(),
                    "ollama": models.as_ref().err(),
                    "models": models.unwrap_or_default(),
                    "browser": browser::find().map(|(name, _)| name),
                    "git": git.ok().filter(|o| o.ok).map(|o| o.text),
                    "store": inner.db().err(),
                    "sandbox": inner.coder.as_ref().map(|c| c.status()).map(|v| json!({"status":v["status"],"phase":v["phase"],"error":v["error"]})),
                    "pace": self.pace(),
                    "active": inner.active.lock().unwrap_or_else(|e| e.into_inner()).len(),
                    "version": env!("CARGO_PKG_VERSION"), "platform": std::env::consts::OS,
                    "machine": self.vitals(), "autostart": upkeep::autostart(), "temperature": inner.heat.lock().unwrap_or_else(|e| e.into_inner()).json(), "awake": upkeep::CAN_STAY_AWAKE.then(|| inner.awake.load(Ordering::Acquire)),
                }))
            }
        }
    }
}

fn valid_mode(mode: &str) -> R<()> { if ["auto", "ask", "plan", "execute", "review"].contains(&mode) { Ok(()) } else { Err("MODE_REJECTED") } }
fn uuid(id: &str) -> R<String> { uuid::Uuid::parse_str(id).map(|u| u.to_string()).map_err(|_| "NOT_FOUND") }
fn projects(db: &Connection) -> R<Vec<Value>> { store::rows(db, "SELECT * FROM projects WHERE archived=0 ORDER BY name COLLATE NOCASE", &[]) }
fn unread(db: &Connection) -> R<i64> { db.query_row("SELECT count(*) FROM notifications WHERE read=0", [], |r| r.get(0)).map_err(store::db_err) }
fn home() -> Option<PathBuf> { std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute()) }
fn preview(row: Value, path: &Path) -> R<Value> {
    let bytes = vault::read(path).map_err(|_| "ATTACHMENT_UNAVAILABLE")?;
    if row["sha256"].as_str() != Some(files::sha(&bytes).as_str()) { return Err("ATTACHMENT_UNAVAILABLE") }
    look(row, bytes)
}
/// Adds what a file shows: its picture or its text.
fn look(mut row: Value, bytes: Vec<u8>) -> R<Value> {
    match sniff(&bytes) {
        ("image", Some(kind)) => row["data_url"] = format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)).into(),
        ("text", _) => row["text"] = files::clip(&String::from_utf8_lossy(&bytes), 200_000).into(),
        _ if documents::readable(row["name"].as_str().unwrap_or("")) => if let Ok(text) = documents::text(row["name"].as_str().unwrap_or(""), bytes) { row["text"] = files::clip(&text, 200_000).into() },
        _ => {}
    }
    Ok(row)
}
/// Opens a link the owner clicked and confirmed. The address is one process
/// argument, never a shell command line.
fn open_link(url: &str) -> R<Value> {
    let parsed = tauri::Url::parse(url).map_err(|_| "LINK_REJECTED")?;
    if !matches!(parsed.scheme(), "https" | "http") || !parsed.username().is_empty() || parsed.password().is_some() || url.len() > 2000 { return Err("LINK_REJECTED") }
    let opener = if cfg!(windows) { "explorer.exe" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(opener).arg(parsed.as_str()).spawn().map_err(|_| "LINK_OPEN_FAILED")?;
    Ok(Value::Null)
}
fn browse(path: Option<&str>) -> R<Value> {
    let mut roots: Vec<String> = Vec::new();
    #[cfg(windows)]
    for letter in b'A'..=b'Z' { let drive = format!("{}:\\", letter as char); if Path::new(&drive).exists() { roots.push(drive) } }
    #[cfg(not(windows))]
    roots.push("/".into());
    if let Some(h) = home() { roots.insert(0, plain(&h)) }
    let start = match path { Some(p) => PathBuf::from(p), None => home().ok_or("FOLDER_UNAVAILABLE")? };
    if !start.is_absolute() { return Err("FOLDER_UNAVAILABLE") }
    let here = std::fs::canonicalize(start).map_err(|_| "FOLDER_UNAVAILABLE")?;
    let mut dirs: Vec<Value> = std::fs::read_dir(&here).map_err(|_| "FOLDER_UNAVAILABLE")?.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with(['.', '$']))
        .take(2000).map(|e| json!({"name":e.file_name().to_string_lossy(),"path":plain(&e.path()),"git":e.path().join(".git").exists()})).collect();
    dirs.sort_by_key(|d| (d["git"] != true, d["name"].as_str().unwrap_or("").to_lowercase()));
    Ok(json!({"path":plain(&here),"parent":here.parent().map(plain),"git":here.join(".git").exists(),"dirs":dirs,"roots":roots}))
}
