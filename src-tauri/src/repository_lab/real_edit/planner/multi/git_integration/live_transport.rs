use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

const REPOSITORY_ID: u64 = 1_473_234_613;
const SLUG: &str = "Hassan-Merhi/dakzo-integration-sandbox";
const CREDENTIAL_PATH: &str = "Hassan-Merhi/dakzo-integration-sandbox.git";
const MAX_RESPONSE: usize = 64 * 1024;
const MOCK_SCOPE: &str = "phase10d-local-mock-v3";
const JOURNAL_DIR: &str = "phase10d-mock-operation-journal-v3";

fn hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn plain_dir(path: &Path) -> Result<(), &'static str> {
    let m = fs::symlink_metadata(path).map_err(|_| "directory unavailable")?;
    if !m.is_dir() || m.file_type().is_symlink() { return Err("non-plain directory"); }
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 { return Err("reparse directory rejected"); }
    }
    Ok(())
}

fn ensure_dir(path: &Path) -> Result<(), &'static str> {
    match fs::create_dir(path) {
        Ok(()) => {},
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {},
        Err(_) => return Err("directory creation failed"),
    }
    plain_dir(path)
}

// Use the Windows known-folder API, not a caller-provided path or an
// overridable LOCALAPPDATA environment value. This is a cooperative local
// lab journal, not a protected cross-user security boundary.
#[cfg(windows)]
fn local_app_data() -> Result<PathBuf, &'static str> {
    use std::{ffi::{c_void, OsString}, os::windows::ffi::OsStringExt, ptr};
    #[repr(C)]
    struct Guid { a: u32, b: u16, c: u16, d: [u8; 8] }
    const LOCAL: Guid = Guid { a: 0xf1b32785, b: 0x6fba, c: 0x4fcf, d: [0x9d,0x55,0x7b,0x8e,0x7f,0x15,0x70,0x91] };
    #[link(name = "shell32")]
    extern "system" { fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: *mut c_void, path: *mut *mut u16) -> i32; }
    #[link(name = "ole32")]
    extern "system" { fn CoTaskMemFree(p: *mut c_void); }
    let mut p: *mut u16 = ptr::null_mut();
    unsafe {
        let hr = SHGetKnownFolderPath(&LOCAL, 0, ptr::null_mut(), &mut p);
        if hr < 0 || p.is_null() {
            if !p.is_null() { CoTaskMemFree(p.cast()); }
            return Err("Windows local app-data unavailable");
        }
        let mut n = 0usize;
        while n < 32768 && *p.add(n) != 0 { n += 1; }
        let result = if n == 0 || n == 32768 { Err("invalid known-folder path") }
            else { Ok(PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(p, n)))) };
        CoTaskMemFree(p.cast());
        result
    }
}

#[cfg(not(windows))]
fn local_app_data() -> Result<PathBuf, &'static str> { Err("owner qualification requires Windows") }

fn trusted_journal() -> Result<PathBuf, &'static str> {
    let local = local_app_data()?;
    plain_dir(&local)?;
    let app = local.join("com.dakzo.foundationpreview");
    ensure_dir(&app)?;
    let journal = app.join(JOURNAL_DIR);
    ensure_dir(&journal)?;
    Ok(journal)
}


#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    pub method: String,
    pub path: String,
    pub body: String,
    pub expected_status: u16,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Response {
    pub status: u16,
    pub body: String,
    pub timed_out: bool,
    pub transmitted: bool,
}

pub(super) trait Transport {
    fn send(&mut self, request: &Request) -> Result<Response, &'static str>;
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SharedPlan {
    pub scope: String,
    pub repository_id: u64,
    pub slug: String,
    pub branch: String,
    pub commit: String,
    pub tree: String,
    pub fixture_sha256: String,
    pub diff_sha256: String,
    pub body_sha256: String,
    pub hook_sha256: String,
    pub approval_sha256: String,
}

// All Git calls here are local read-only object inspection. No remote lookup,
// credential access, hook execution or external diff/text conversion.
fn git_bytes(repo: &Path, args: &[&str]) -> Result<Vec<u8>, &'static str> {
    plain_dir(repo)?;
    let mut command=Command::new("git");command.current_dir(repo).env_clear();
    for key in ["PATH","Path","PATHEXT","SystemRoot","WINDIR"]{if let Some(value)=std::env::var_os(key){command.env(key,value);}}
    let output = command.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .env("GIT_TERMINAL_PROMPT", "0").env("GIT_NO_LAZY_FETCH", "1").env("GIT_PAGER","cat")
        .args(["--no-replace-objects", "-c", "core.fsmonitor=false", "-c", "core.autocrlf=false", "-c", "core.longpaths=true"])
        .args(args).output().map_err(|_| "Git verification unavailable")?;
    if !output.status.success() || output.stdout.len() > MAX_RESPONSE { return Err("Git verification failed"); }
    Ok(output.stdout)
}

pub(super) fn local_diff(repo: &Path, commit: &str) -> Result<Vec<u8>, &'static str> {
    if !hex(commit, 40) { return Err("invalid commit identity"); }
    git_bytes(repo, &["diff-tree", "--root", "--patch", "--no-color", "--no-ext-diff", "--no-textconv", commit, "--", "fixture.txt"])
}

impl SharedPlan {
    pub(super) fn new(repo: &Path, commit: String, tree: String, diff: &[u8], body: &[u8], hook: &[u8]) -> Result<Self, &'static str> {
        if !hex(&commit,40) || !hex(&tree,40) || body.is_empty() || body.len()>16384 || hook.is_empty() || hook.len()>4096 {
            return Err("shared plan input rejected");
        }
        std::str::from_utf8(body).map_err(|_| "PR body encoding")?;
        plain_dir(&repo.join(".git"))?;
        if !git_bytes(repo,&["remote"])?.is_empty() { return Err("only a standalone repository without remotes is allowed"); }
        let top = String::from_utf8(git_bytes(repo,&["rev-parse","--show-toplevel"])?) .map_err(|_| "repository path encoding")?;
        if fs::canonicalize(top.trim()).map_err(|_|"repository path invalid")? != fs::canonicalize(repo).map_err(|_|"repository path invalid")? {
            return Err("repository root mismatch");
        }
        git_bytes(repo, &["cat-file", "-e", &format!("{commit}^{{commit}}")])?;
        git_bytes(repo, &["cat-file", "-e", &format!("{tree}^{{tree}}")])?;
        let actual_tree=String::from_utf8(git_bytes(repo,&["rev-parse",&format!("{commit}^{{tree}}")])?).map_err(|_|"tree encoding")?;
        if actual_tree.trim()!=tree { return Err("commit tree mismatch"); }
        let fixture=git_bytes(repo,&["show",&format!("{commit}:fixture.txt")])?;
        if fixture!=b"DAKZO Phase 10D benign fixture\n" { return Err("fixture bytes rejected"); }
        if git_bytes(repo,&["diff-tree","--root","--no-commit-id","--name-status","-r",&commit])?!=b"A\tfixture.txt\n" { return Err("changed paths rejected"); }
        let actual_diff=local_diff(repo,&commit)?;
        if actual_diff!=diff || diff.is_empty() { return Err("diff bytes rejected"); }
        let branch=format!("dakzo/phase10d-{}", &commit[..12]);
        let mut plan=Self{scope:MOCK_SCOPE.into(),repository_id:REPOSITORY_ID,slug:SLUG.into(),branch,commit,tree,
            fixture_sha256:digest(&fixture),diff_sha256:digest(diff),body_sha256:digest(body),hook_sha256:digest(hook),approval_sha256:String::new()};
        plan.approval_sha256=digest(&serde_json::to_vec(&plan).map_err(|_|"shared plan serialization")?);
        Ok(plan)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ChangedFile { filename: String, status: String, diff: String }

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SharedReadback {
    repository_id:u64, branch:String, commit:String, tree:String, fixture:String,
    changed_files:Vec<ChangedFile>, pr_base:String, pr_head:String, draft:bool, merged:bool,
}

// The mock protocol returns full raw Git diff bytes, not GitHub's differently
// formatted/truncated REST `patch` field. A claimed digest is never evidence.
fn verify_files(files: &[ChangedFile], expected_sha256: &str) -> Result<(), &'static str> {
    if !hex(expected_sha256,64) || files.len()!=1 || files[0].filename!="fixture.txt" || files[0].status!="added" ||
        files[0].diff.is_empty() || digest(files[0].diff.as_bytes())!=expected_sha256 {
        return Err("returned changed-file content or diff mismatch");
    }
    Ok(())
}

fn pr_request(plan:&SharedPlan,body:&[u8])->Result<Request,&'static str>{
    Ok(Request{method:"POST".into(),path:format!("/repositories/{}/pulls",plan.repository_id),body:String::from_utf8(body.to_vec()).map_err(|_|"PR body encoding")?,expected_status:201})
}
fn readback_request(plan:&SharedPlan)->Request{
    Request{method:"GET".into(),path:format!("/repositories/{}/dakzo-readback/{}",plan.repository_id,plan.branch),body:String::new(),expected_status:200}
}

// A local transport with explicit ordered simulated actions. Readback carries
// actual fixture and diff bytes read from local Git objects. It cannot send a
// network request. "transmitted" describes the simulated action only.
pub(super) struct FixtureTransport { plan: SharedPlan, readback: SharedReadback, body: Vec<u8>, stage: usize }
impl FixtureTransport {
    pub(super) fn new(repo:&Path,plan:&SharedPlan,body:&[u8])->Result<Self,&'static str>{
        let fixture=String::from_utf8(git_bytes(repo,&["show",&format!("{}:fixture.txt",plan.commit)])?).map_err(|_|"fixture encoding")?;
        let diff=String::from_utf8(local_diff(repo,&plan.commit)?).map_err(|_|"diff encoding")?;
        let tree=String::from_utf8(git_bytes(repo,&["rev-parse",&format!("{}^{{tree}}",plan.commit)])?).map_err(|_|"tree encoding")?;
        let readback=SharedReadback{repository_id:REPOSITORY_ID,branch:plan.branch.clone(),commit:plan.commit.clone(),tree:tree.trim().into(),fixture,
            changed_files:vec![ChangedFile{filename:"fixture.txt".into(),status:"added".into(),diff}],pr_base:"main".into(),pr_head:plan.branch.clone(),draft:true,merged:false};
        Ok(Self{plan:plan.clone(),readback,body:body.to_vec(),stage:0})
    }
}
impl Transport for FixtureTransport {
    fn send(&mut self, request:&Request)->Result<Response,&'static str>{
        let expected=match self.stage { 0=>branch_request(&self.plan.branch,&self.plan.commit)?,1=>pr_request(&self.plan,&self.body)?,2=>readback_request(&self.plan),_=>return Err("mock operation already finished") };
        if request!=&expected {return Err("mock request/order mismatch")}
        self.stage+=1;
        if self.stage==3 {
            return Ok(Response{status:200,body:serde_json::to_string(&self.readback).map_err(|_|"mock readback encoding")?,timed_out:false,transmitted:false});
        }
        Ok(Response{status:201,body:"{}".into(),timed_out:false,transmitted:true})
    }
}

fn write_new_bytes(path:&Path,bytes:&[u8])->Result<(),&'static str>{
    let mut file=OpenOptions::new().write(true).create_new(true).open(path).map_err(|_|"durable record already exists or unavailable")?;
    file.write_all(bytes).map_err(|_|"durable record write failed")?;
    file.sync_all().map_err(|_|"durable record sync failed")?;
    Ok(())
}
fn write_evidence(root:&Path,name:&str,bytes:&[u8])->Result<(),&'static str>{
    write_new_bytes(&root.join(name),bytes)?;
    write_new_bytes(&root.join(format!("{name}.sha256")),format!("{}\n",digest(bytes)).as_bytes())
}

// The owner binary always uses the OS-known controller journal. The inner
// function accepts a root solely to let regression tests isolate their state.
pub(super) fn orchestrate_shared<T:Transport>(repo:&Path,evidence:&Path,plan:&SharedPlan,approval:&str,body:&[u8],hook:&[u8],transport:&mut T)->Result<&'static str,&'static str>{
    verify_approval(repo,plan,approval,body,hook)?;
    let trusted=trusted_journal()?;
    orchestrate_at(repo,&trusted,evidence,plan,approval,body,hook,transport)
}
fn verify_approval(repo:&Path,plan:&SharedPlan,approval:&str,body:&[u8],hook:&[u8])->Result<(),&'static str>{
    if approval!=plan.approval_sha256 || !hex(approval,64) { return Err("shared approval rejected"); }
    let diff=local_diff(repo,&plan.commit)?;
    let expected=SharedPlan::new(repo,plan.commit.clone(),plan.tree.clone(),&diff,body,hook)?;
    if &expected!=plan { return Err("shared approval rejected"); }
    Ok(())
}
fn orchestrate_at<T:Transport>(repo:&Path,trusted:&Path,evidence:&Path,plan:&SharedPlan,approval:&str,body:&[u8],hook:&[u8],transport:&mut T)->Result<&'static str,&'static str>{
    verify_approval(repo,plan,approval,body,hook)?;
    plain_dir(trusted)?;
    let operation=&plan.approval_sha256;
    let consumed=trusted.join(format!("{operation}.consumed.json"));
    // The create-new is the atomic reservation; a partial or empty record is
    // also permanently blocking. Never delete it, even on any later error.
    // Sync before transport. This proves process-level no-replay, not power-loss
    // durability or defense against a hostile same-user deleting the journal.
    let record=serde_json::json!({"schema":2,"scope":MOCK_SCOPE,"operation_key":operation,"state":"reserved_no_replay","approval_sha256":approval,"external_transmission":false});
    let record_bytes=serde_json::to_vec(&record).map_err(|_|"reservation serialization")?;
    write_new_bytes(&consumed,&record_bytes).map_err(|_|"trusted operation already reserved or journal unavailable")?;
    // Even an invalid/unavailable output directory after reservation cannot
    // rearm this operation. The journal location is independent of the output.
    ensure_dir(evidence)?;
    if fs::read_dir(evidence).map_err(|_|"evidence directory unavailable")?.next().is_some(){return Err("evidence directory must be empty")}
    write_evidence(evidence,"approved-plan.json",&serde_json::to_vec_pretty(plan).map_err(|_|"plan serialization")?)?;
    write_evidence(evidence,"operation-reservation.json",&record_bytes)?;
    execute(evidence,operation,"push_new_branch",&branch_request(&plan.branch,&plan.commit)?,transport)?;
    execute(evidence,operation,"create_pull_request",&pr_request(plan,body)?,transport)?;
    let response=transport.send(&readback_request(plan))?;
    if response.status!=200 || response.timed_out || response.transmitted || response.body.len()>MAX_RESPONSE {return Err("independent readback unavailable")}
    let read:SharedReadback=serde_json::from_str(&response.body).map_err(|_|"independent readback invalid")?;
    if read.repository_id!=plan.repository_id||read.branch!=plan.branch||read.commit!=plan.commit||read.tree!=plan.tree||
        digest(read.fixture.as_bytes())!=plan.fixture_sha256||read.pr_base!="main"||read.pr_head!=plan.branch||!read.draft||read.merged{return Err("independent readback mismatch")}
    verify_files(&read.changed_files,&plan.diff_sha256)?;
    write_evidence(evidence,"mock-readback.json",response.body.as_bytes())?;
    let receipt=serde_json::json!({"schema":2,"scope":MOCK_SCOPE,"status":"LOCAL_MOCK_VERIFIED","operation_key":operation,
        "reservation_sha256":digest(&record_bytes),"readback_sha256":digest(response.body.as_bytes()),"diff_sha256":plan.diff_sha256,"network_started":false,"external_transmission":false});
    let receipt_bytes=serde_json::to_vec_pretty(&receipt).map_err(|_|"receipt serialization")?;
    write_evidence(evidence,"qualification-receipt.json",&receipt_bytes)?;
    write_new_bytes(&trusted.join(format!("{operation}.verified.json")),&receipt_bytes)?;
    Ok("LOCAL_MOCK_VERIFIED")
}

#[derive(PartialEq, Eq)]
pub(super) struct Credential {
    username: String,
    password: String,
}

impl Drop for Credential {
    fn drop(&mut self) {
        self.password.clear();
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journal {
    pub schema: u32,
    pub repository_id: u64,
    pub approval_sha256: String,
    pub action: String,
    pub request_sha256: String,
    pub state: String,
    pub response_sha256: Option<String>,
}

pub(super) struct OperationLock {
    path: PathBuf,
    _file: File,
}

impl Drop for OperationLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(super) fn acquire(root: &Path) -> Result<OperationLock, &'static str> {
    let path = root.join("live-github.lock");
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| "live GitHub operation already locked")?;
    Ok(OperationLock { path, _file: file })
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn durable_create(path: &Path, value: &Journal) -> Result<(), &'static str> {
    let bytes = serde_json::to_vec(value).map_err(|_| "journal serialization failed")?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| "journal already exists")?;
    file.write_all(&bytes).map_err(|_| "journal write failed")?;
    file.sync_all().map_err(|_| "journal sync failed")?;
    let name=path.file_name().and_then(|n| n.to_str()).ok_or("journal filename invalid")?;
    write_new_bytes(&path.with_file_name(format!("{name}.sha256")),format!("{}\n",digest(&bytes)).as_bytes())?;
    Ok(())
}

pub(super) fn prepare(
    root: &Path,
    approval_sha256: &str,
    action: &str,
    request: &Request,
) -> Result<PathBuf, &'static str> {
    if approval_sha256.len() != 64
        || !["push_new_branch", "create_pull_request"].contains(&action)
        || request.path.contains("..")
        || request.body.len() > MAX_RESPONSE
    {
        return Err("live request rejected");
    }
    let request_bytes = serde_json::to_vec(request).map_err(|_| "request serialization failed")?;
    let path = root.join(format!("{action}-prepared.json"));
    durable_create(
        &path,
        &Journal {
            schema: 1,
            repository_id: REPOSITORY_ID,
            approval_sha256: approval_sha256.into(),
            action: action.into(),
            request_sha256: digest(&request_bytes),
            state: "prepared".into(),
            response_sha256: None,
        },
    )?;
    Ok(path)
}

pub(super) fn terminal(
    root: &Path,
    prepared: &Journal,
    response: &Response,
    expected_status: u16,
) -> Result<PathBuf, &'static str> {
    let state = if response.timed_out || (response.transmitted && response.status == 0) {
        "unknown"
    } else if response.status == expected_status && response.transmitted {
        "completed"
    } else if (400..600).contains(&response.status) {
        "failed"
    } else {
        "unknown"
    };
    let bytes = serde_json::to_vec(response).map_err(|_| "response serialization failed")?;
    if bytes.len() > MAX_RESPONSE {
        return Err("response too large");
    }
    let path = root.join(format!("{}-{state}.json", prepared.action));
    durable_create(
        &path,
        &Journal {
            state: state.into(),
            response_sha256: Some(digest(&bytes)),
            ..prepared.clone()
        },
    )?;
    Ok(path)
}

pub(super) fn reconcile(root: &Path, action: &str) -> Result<&'static str, &'static str> {
    if root.join(format!("{action}-unknown.json")).exists() {
        return Ok("readback_required");
    }
    if root.join(format!("{action}-completed.json")).exists() {
        return Ok("complete_no_replay");
    }
    if root.join(format!("{action}-prepared.json")).exists() {
        return Ok("readback_required");
    }
    Ok("not_started")
}

pub(super) fn credential_query() -> String {
    format!("protocol=https\nhost=github.com\npath={CREDENTIAL_PATH}\nusername=Hassan-Merhi\n\n")
}

pub(super) fn parse_credential(output: &str) -> Result<Credential, &'static str> {
    let mut protocol = None;
    let mut host = None;
    let mut path = None;
    let mut username = None;
    let mut password = None;
    for line in output.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key {
            "protocol" => protocol = Some(value),
            "host" => host = Some(value),
            "path" => path = Some(value),
            "username" => username = Some(value),
            "password" => password = Some(value),
            _ => return Err("unexpected credential field"),
        }
    }
    if protocol != Some("https")
        || host != Some("github.com")
        || path != Some(CREDENTIAL_PATH)
        || username != Some("Hassan-Merhi")
        || password.is_none_or(str::is_empty)
    {
        return Err("repository-scoped credential missing or mismatched");
    }
    Ok(Credential { username: username.unwrap().into(), password: password.unwrap().into() })
}

pub(super) fn execute<T: Transport>(
    root: &Path,
    approval_sha256: &str,
    action: &str,
    request: &Request,
    transport: &mut T,
) -> Result<&'static str, &'static str> {
    let _lock = acquire(root)?;
    if reconcile(root, action)? != "not_started" {
        return Err("live action requires readback; replay forbidden");
    }
    let prepared_path = prepare(root, approval_sha256, action, request)?;
    let prepared: Journal = serde_json::from_slice(
        &fs::read(prepared_path).map_err(|_| "prepared journal read failed")?,
    )
    .map_err(|_| "prepared journal invalid")?;
    let response = match transport.send(request) {
        Ok(response) => response,
        Err(_) => Response { status: 0, body: String::new(), timed_out: false, transmitted: true },
    };
    let terminal_path = terminal(root, &prepared, &response, request.expected_status)?;
    let terminal: Journal = serde_json::from_slice(
        &fs::read(terminal_path).map_err(|_| "terminal journal read failed")?,
    )
    .map_err(|_| "terminal journal invalid")?;
    match terminal.state.as_str() {
        "completed" => Ok("completed_requires_readback"),
        "failed" => Err("live action failed"),
        _ => Err("live action outcome unknown; readback required"),
    }
}

pub(super) fn branch_read_request(branch: &str) -> Result<Request, &'static str> {
    if !branch.strip_prefix("dakzo/phase10d-").is_some_and(|tail| hex(tail,12)) {
        return Err("branch read rejected");
    }
    Ok(Request {
        method: "GET".into(),
        path: format!("/repositories/{REPOSITORY_ID}/git/ref/heads/{branch}"),
        body: String::new(),
        expected_status: 404,
    })
}

pub(super) fn branch_request(branch: &str, commit: &str) -> Result<Request, &'static str> {
    if !branch.strip_prefix("dakzo/phase10d-").is_some_and(|tail| hex(tail,12)) || !hex(commit,40) {
        return Err("branch request rejected");
    }
    Ok(Request {
        method: "POST".into(),
        path: format!("/repositories/{REPOSITORY_ID}/git/refs"),
        body: serde_json::json!({"ref":format!("refs/heads/{branch}"),"sha":commit}).to_string(),
        expected_status: 201,
    })
}

pub(super) fn push_refspec(
    branch: &str,
    commit: &str,
    advertised_destination: Option<&str>,
) -> Result<Vec<String>, &'static str> {
    if !branch.strip_prefix("dakzo/phase10d-").is_some_and(|tail| hex(tail,12)) || !hex(commit,40) {
        return Err("push rejected");
    }
    if advertised_destination.is_some() {
        return Err("destination ref already advertised; expected zero rejected");
    }
    Ok(vec![
        "push".into(),
        "--porcelain".into(),
        "--".into(),
        format!("https://github.com/{SLUG}.git"),
        format!("{commit}:refs/heads/{branch}"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn root() -> PathBuf {
        let path = std::env::temp_dir().join(format!("dakzo-live-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        path
    }

    struct MockTransport(Response);
    impl Transport for MockTransport {
        fn send(&mut self, _request: &Request) -> Result<Response, &'static str> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn credential_and_requests_are_exact_and_never_force() {
        let query = credential_query();
        assert!(query.contains(CREDENTIAL_PATH));
        assert!(!query.contains("password="));
        assert!(parse_credential("protocol=https\nhost=github.com\nusername=Hassan-Merhi\npassword=x\n").is_err());
        assert!(parse_credential(&format!("protocol=https\nhost=github.com\npath={CREDENTIAL_PATH}\nusername=Hassan-Merhi\npassword=x\n")).is_ok());
        let request = branch_request("dakzo/phase10d-e355ebf11ebd", &"a".repeat(40)).unwrap();
        assert_eq!(request.path, "/repositories/1473234613/git/refs");
        let mut transport = MockTransport(Response { status: 201, body: "{}".into(), timed_out: false, transmitted: true });
        assert_eq!(transport.send(&request).unwrap().status, 201);
        let args = push_refspec("dakzo/phase10d-e355ebf11ebd", &"a".repeat(40), None).unwrap();
        assert!(!args.iter().any(|a| a.contains("force") || a.contains("main")));
        assert_eq!(args.last().unwrap(), &format!("{}:refs/heads/dakzo/phase10d-e355ebf11ebd", "a".repeat(40)));
        assert_eq!(branch_read_request("dakzo/phase10d-e355ebf11ebd").unwrap().expected_status, 404);
        assert!(push_refspec("dakzo/phase10d-e355ebf11ebd", &"a".repeat(40), Some(&"b".repeat(40))).is_err());
    }

    #[test]
    fn durable_prepare_unknown_and_restart_reconcile_never_retry() {
        let root = root();
        let _lock = acquire(&root).unwrap();
        assert!(acquire(&root).is_err());
        let request = branch_request("dakzo/phase10d-e355ebf11ebd", &"a".repeat(40)).unwrap();
        let path = prepare(&root, &"b".repeat(64), "push_new_branch", &request).unwrap();
        let prepared: Journal = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        terminal(&root, &prepared, &Response { status: 0, body: String::new(), timed_out: true, transmitted: true }, 201).unwrap();
        assert_eq!(reconcile(&root, "push_new_branch").unwrap(), "readback_required");
        assert!(prepare(&root, &"b".repeat(64), "push_new_branch", &request).is_err());
    }

    #[test]
    fn complete_entrypoint_persists_terminal_and_refuses_duplicate() {
        let root = root();
        let request = branch_request("dakzo/phase10d-e355ebf11ebd", &"a".repeat(40)).unwrap();
        let mut transport = MockTransport(Response { status: 201, body: "{}".into(), timed_out: false, transmitted: true });
        assert_eq!(execute(&root, &"b".repeat(64), "push_new_branch", &request, &mut transport).unwrap(), "completed_requires_readback");
        assert!(execute(&root, &"b".repeat(64), "push_new_branch", &request, &mut transport).is_err());
        assert_eq!(reconcile(&root, "push_new_branch").unwrap(), "complete_no_replay");
    }

    #[test]
    fn response_limits_auth_permission_and_changed_files_fail_closed() {
        let root = root();
        let request = branch_request("dakzo/phase10d-e355ebf11ebd", &"a".repeat(40)).unwrap();
        let path = prepare(&root, &"b".repeat(64), "push_new_branch", &request).unwrap();
        let prepared: Journal = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        for status in [401, 403, 404, 422] {
            let response = Response { status, body: "{}".into(), timed_out: false, transmitted: true };
            let terminal_path = terminal(&root, &Journal { action: format!("action-{status}"), ..prepared.clone() }, &response, 201).unwrap();
            let report: Journal = serde_json::from_slice(&fs::read(terminal_path).unwrap()).unwrap();
            assert_eq!(report.state, "failed");
        }
        let good=ChangedFile{filename:"fixture.txt".into(),status:"added".into(),diff:"actual mock diff".into()};
        let hash=digest(good.diff.as_bytes());
        assert!(verify_files(&[],&hash).is_err());
        assert!(verify_files(&[ChangedFile{filename:"other.txt".into(),..good.clone()}],&hash).is_err());
        assert!(verify_files(&[good.clone(),good.clone()],&hash).is_err());
        assert!(verify_files(&[ChangedFile{diff:"wrong".into(),..good.clone()}],&hash).is_err());
        assert!(verify_files(&[good],&hash).is_ok());
    }

    const BODY:&[u8]=b"Synthetic fixture only.\n";
    const HOOK:&[u8]=b"#!/bin/sh\nexit 0\n";
    fn fixture()->(PathBuf, SharedPlan){
        let repo=root(); let hooks=root();
        let git=|args:&[&str]|{
            let out=Command::new("git").current_dir(&repo)
                .args(["--no-replace-objects","-c","core.autocrlf=false","-c","core.fsmonitor=false","-c","commit.gpgsign=false"])
                .arg("-c").arg(format!("core.hooksPath={}",hooks.display())).args(args).output().unwrap();
            assert!(out.status.success(),"Git fixture preparation failed: {}",String::from_utf8_lossy(&out.stderr));out.stdout
        };
        git(&["init","-q"]);git(&["config","user.name","DAKZO fixture"]);git(&["config","user.email","fixture@invalid.local"]);
        fs::write(repo.join("fixture.txt"),b"DAKZO Phase 10D benign fixture\n").unwrap();
        git(&["add","fixture.txt"]);git(&["commit","-q","-m","fixture"]);
        let commit=String::from_utf8(git(&["rev-parse","HEAD"])).unwrap().trim().to_owned();
        let tree=String::from_utf8(git(&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let diff=local_diff(&repo,&commit).unwrap();
        let plan=SharedPlan::new(&repo,commit,tree,&diff,BODY,HOOK).unwrap();(repo,plan)
    }
    fn transport(repo:&Path,plan:&SharedPlan)->FixtureTransport{FixtureTransport::new(repo,plan,BODY).unwrap()}
    fn run<T:Transport>(repo:&Path,trusted:&Path,evidence:&Path,plan:&SharedPlan,transport:&mut T)->Result<&'static str,&'static str>{
        orchestrate_at(repo,trusted,evidence,plan,&plan.approval_sha256,BODY,HOOK,transport)
    }
    fn reserved(trusted:&Path,plan:&SharedPlan)->bool{trusted.join(format!("{}.consumed.json",plan.approval_sha256)).exists()}
    fn verified(trusted:&Path,plan:&SharedPlan)->bool{trusted.join(format!("{}.verified.json",plan.approval_sha256)).exists()}
    #[test]
    fn shared_orchestration_binds_real_inputs_trusted_consumption_and_full_readback(){
        let(repo,plan)=fixture();let trusted=root();let evidence=root();let mut t=transport(&repo,&plan);
        assert_eq!(run(&repo,&trusted,&evidence,&plan,&mut t).unwrap(),"LOCAL_MOCK_VERIFIED");
        assert_eq!(t.stage,3);assert!(reserved(&trusted,&plan));assert!(verified(&trusted,&plan));
        let receipt=fs::read(evidence.join("qualification-receipt.json")).unwrap();
        assert_eq!(fs::read_to_string(evidence.join("qualification-receipt.json.sha256")).unwrap().trim(),digest(&receipt));
        let mut again=transport(&repo,&plan);assert!(run(&repo,&trusted,&root(),&plan,&mut again).is_err());assert_eq!(again.stage,0);
    }
    #[test]
    fn stale_or_mutated_inputs_never_reserve_or_send(){
        let(repo,plan)=fixture();let trusted=root();let mut t=transport(&repo,&plan);
        assert!(orchestrate_at(&repo,&trusted,&root(),&plan,&"0".repeat(64),BODY,HOOK,&mut t).is_err());
        assert!(orchestrate_at(&repo,&trusted,&root(),&plan,&plan.approval_sha256,b"changed",HOOK,&mut t).is_err());
        assert!(orchestrate_at(&repo,&trusted,&root(),&plan,&plan.approval_sha256,BODY,b"changed",&mut t).is_err());
        let mut wrong=plan.clone();wrong.tree="f".repeat(40);assert!(run(&repo,&trusted,&root(),&wrong,&mut t).is_err());
        let mut wrong=plan.clone();wrong.diff_sha256="0".repeat(64);assert!(run(&repo,&trusted,&root(),&wrong,&mut t).is_err());
        assert_eq!(t.stage,0);assert_eq!(fs::read_dir(trusted).unwrap().count(),0);
    }
    struct Interrupted { inner:FixtureTransport, stage:usize, kind:u8, calls:usize, reservation:PathBuf }
    impl Transport for Interrupted {
        fn send(&mut self,r:&Request)->Result<Response,&'static str>{
            assert!(self.reservation.is_file(),"transport called before durable reservation");
            self.calls+=1;
            if self.inner.stage==self.stage {
                match self.kind { 0=>return Err("simulated connection interruption"),1=>return Ok(Response{status:0,body:String::new(),timed_out:true,transmitted:true}),2=>return Ok(Response{status:403,body:"{}".into(),timed_out:false,transmitted:true}),3=>return Ok(Response{status:200,body:"{}".into(),timed_out:false,transmitted:true}),_=>{} }
            }
            self.inner.send(r)
        }
    }
    #[test]
    fn uncertain_outcomes_and_partial_success_never_replay_to_new_output(){
        let(repo,plan)=fixture();
        for (stage,kind) in [(0,0),(0,1),(1,0),(1,2),(1,3),(2,0)] {
            let trusted=root();let evidence=root();let mut t=Interrupted{inner:transport(&repo,&plan),stage,kind,calls:0,reservation:trusted.join(format!("{}.consumed.json",plan.approval_sha256))};
            assert!(run(&repo,&trusted,&evidence,&plan,&mut t).is_err());assert_eq!(t.calls,stage+1);
            assert!(reserved(&trusted,&plan));assert!(!verified(&trusted,&plan));
            let mut again=transport(&repo,&plan);assert!(run(&repo,&trusted,&root(),&plan,&mut again).is_err());assert_eq!(again.stage,0);
        }
    }
    #[test]
    fn wrong_returned_bytes_fail_and_reservation_survives(){
        let(repo,plan)=fixture();
        for mutation in 0..4 {
            let trusted=root();let evidence=root();let mut t=transport(&repo,&plan);
            match mutation{0=>t.readback.fixture="changed".into(),1=>t.readback.changed_files[0].diff.push('!'),2=>{let other=t.readback.changed_files[0].clone();t.readback.changed_files.push(other);},_=>t.readback.changed_files[0].status="modified".into()}
            assert!(run(&repo,&trusted,&evidence,&plan,&mut t).is_err());assert_eq!(t.stage,3);
            assert!(reserved(&trusted,&plan));assert!(!verified(&trusted,&plan));assert!(!evidence.join("qualification-receipt.json").exists());
            let mut again=transport(&repo,&plan);assert!(run(&repo,&trusted,&root(),&plan,&mut again).is_err());assert_eq!(again.stage,0);
        }
    }
    #[test]
    fn interrupted_empty_reservation_is_not_rearmed(){
        let(repo,plan)=fixture();let trusted=root();fs::write(trusted.join(format!("{}.consumed.json",plan.approval_sha256)),b"").unwrap();
        let mut t=transport(&repo,&plan);assert!(run(&repo,&trusted,&root(),&plan,&mut t).is_err());assert_eq!(t.stage,0);
    }
    #[test]
    fn concurrent_submissions_have_one_reservation_and_one_transport(){
        use std::sync::{Arc,Barrier};
        let(repo,plan)=fixture();let trusted=root();let barrier=Arc::new(Barrier::new(2));
        let mut handles=Vec::new();
        for _ in 0..2 {let repo=repo.clone();let plan=plan.clone();let trusted=trusted.clone();let barrier=barrier.clone();
            handles.push(std::thread::spawn(move||{let mut t=transport(&repo,&plan);let evidence=root();barrier.wait();let result=run(&repo,&trusted,&evidence,&plan,&mut t);(result.is_ok(),t.stage)}));}
        let mut results:Vec<_>=handles.into_iter().map(|h|h.join().unwrap()).collect();results.sort();
        assert_eq!(results,vec![(false,0),(true,3)]);assert!(reserved(&trusted,&plan));assert!(verified(&trusted,&plan));
    }
}
