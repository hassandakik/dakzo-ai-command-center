//! Phase 11A candidate: additional authorization fence for the application IPC
//! dispatcher. Existing owner-armed lab checks remain authoritative. No new
//! action, path, shell, model prompt, remote or credential is accepted here.
//! Same-user launch configuration is not strong authentication. The journal is
//! durable and hash-linked, not tamper-proof against a same-user administrator.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::{self, Read, Write}, path::{Path, PathBuf}, time::{Duration, Instant}};

const TTL: Duration = Duration::from_secs(900);
const MAX_RECORD: u64 = 8192;
const MAX_FILES: usize = 512;
const JOURNAL: &str = "security-11a-audit-v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action { DashboardStart, ModelStart, RepositoryLiveStart, PatchApply, PatchValidate, PatchRollback, #[cfg(test)] ContainmentWorkflow }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family { Dashboard, Model, RepositoryLive, Patch, #[cfg(test)] Containment }
impl Action {
    fn family(self) -> Family { match self {
        Self::DashboardStart => Family::Dashboard, Self::ModelStart => Family::Model,
        Self::RepositoryLiveStart => Family::RepositoryLive,
        Self::PatchApply | Self::PatchValidate | Self::PatchRollback => Family::Patch,
        #[cfg(test)] Self::ContainmentWorkflow => Family::Containment,
    } }
    fn name(self) -> &'static str { match self {
        Self::DashboardStart => "dashboard-start", Self::ModelStart => "model-start",
        Self::RepositoryLiveStart => "repository-live-start", Self::PatchApply => "patch-apply",
        Self::PatchValidate => "patch-validate", Self::PatchRollback => "patch-rollback",
        #[cfg(test)] Self::ContainmentWorkflow => "containment-workflow",
    } }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Call { pub action: Action, pub run_id: String, pub generation: i64, pub approval: Option<String> }
#[derive(Clone, Debug)]
pub(crate) struct Scope { pub family: Family, pub run_id: String, pub generation: i64, pub stop_generation: i64, pub approval: Option<String> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Denial { NoGrant, Revoked, Expired, WrongSession, WrongScope, StaleStop, NotReady, ReplayOrAuditUnavailable }

fn rejected() -> io::Error { io::Error::new(io::ErrorKind::InvalidData,"security authorization or audit rejected") }
fn hex(s: &str, n: usize) -> bool { s.len()==n && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) }
fn run_ok(s: &str) -> bool { hex(s,32) && uuid::Uuid::parse_str(s).map(|u|u.get_version_num()==4 && u.get_variant()==uuid::Variant::RFC4122).unwrap_or(false) }
fn session_ok(s: &str) -> bool { uuid::Uuid::parse_str(s).map(|u|u.get_version_num()==4 && u.get_variant()==uuid::Variant::RFC4122 && u.to_string()==s).unwrap_or(false) }
fn sha(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
impl Call {
    fn valid(&self) -> bool { run_ok(&self.run_id) && self.generation>=0 && match self.action.family() {
        Family::Patch => self.approval.as_ref().map(|s|hex(s,64)).unwrap_or(false),
        #[cfg(test)] Family::Containment => self.approval.as_ref().map(|s|hex(s,64)).unwrap_or(false),
        _ => self.approval.is_none(),
    } }
    fn key(&self) -> String { format!("{}-{}",self.run_id,self.action.name()) }
}
impl Scope {
    fn valid(&self) -> bool { run_ok(&self.run_id) && self.generation>=0 && self.stop_generation>=0 && match self.family {
        Family::Patch => self.approval.as_ref().map(|s|hex(s,64)).unwrap_or(false),
        #[cfg(test)] Family::Containment => self.approval.as_ref().map(|s|hex(s,64)).unwrap_or(false),
        _ => self.approval.is_none(),
    } }
}

// Only exact, existing controller startup variables are carried across the
// child boundary. No PATH, tokens, proxy configuration or generic DAKZO prefix.
// These are launch inputs from the local owner, not an authentication factor.
// The data root is never environment-selected; main/controller pin it by build mode.
const ENV: &[&str] = &[
    "SYSTEMROOT", "WINDIR", "LOCALAPPDATA", "TEMP", "TMP",
    "DAKZO_DASHBOARD_RUN", "DAKZO_DASHBOARD_MODE", "DAKZO_DASHBOARD_COMMIT", "DAKZO_DASHBOARD_SOURCE_SHA256", "DAKZO_DASHBOARD_HELPER_SHA256",
    "DAKZO_MODEL_RUN", "DAKZO_MODEL_MODE", "DAKZO_MODEL_NAME", "DAKZO_MODEL_DIGEST", "DAKZO_MODEL_COMMIT",
    "DAKZO_REPO_LAB_RUN", "DAKZO_REPO_LAB_MODE",
    "DAKZO_REPO_LIVE_RUN", "DAKZO_REPO_LIVE_MODE", "DAKZO_REPO_LIVE_PRIOR", "DAKZO_REPO_LIVE_COMMIT",
    "DAKZO_REAL_REVIEW_RUN", "DAKZO_PATCH_UI_RUN", "DAKZO_PATCH_UI_MODE", "DAKZO_PATCH_UI_COMMIT", "DAKZO_PATCH_UI_PYTHON",
];
fn env_class(name: &str) -> io::Result<bool> {
    let name=name.to_ascii_uppercase();
    if ENV.contains(&name.as_str()) { Ok(true) }
    else if name.starts_with("DAKZO_") { Err(rejected()) }
    else { Ok(false) }
}
pub(crate) fn restrict_environment(cmd: &mut std::process::Command) -> io::Result<()> {
    let mut approved=BTreeMap::new();
    for (k,v) in std::env::vars_os() {
        let Some(s)=k.to_str() else { continue };
        if env_class(s)? {
            if approved.insert(s.to_ascii_uppercase(),v).is_some() {return Err(rejected())}
        }
    }
    cmd.env_clear();
    for (k,v) in approved { cmd.env(k,v); }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent { schema: u32, session: String, call: Call, stop_generation: i64, elapsed_ms: u64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome { DispatchReturned, DispatchRejectedOrUncertain }
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt { schema: u32, intent_sha256: String, outcome: Outcome }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> { body: T, sha256: String }
fn encoded<T: Serialize>(body: &T) -> io::Result<Vec<u8>> { serde_json::to_vec(body).map_err(|_|rejected()) }
fn plain(path: &Path, dir: bool) -> io::Result<()> {
    let m=fs::symlink_metadata(path)?;
    if m.file_type().is_symlink() || (if dir {!m.is_dir()} else {!m.is_file()}) {return Err(rejected())}
    #[cfg(windows)] { use std::os::windows::fs::MetadataExt; if m.file_attributes()&0x400!=0 {return Err(rejected())} }
    Ok(())
}
fn load<T: Serialize + serde::de::DeserializeOwned>(p: &Path) -> io::Result<Envelope<T>> {
    plain(p,false)?;
    let mut bytes=Vec::new(); fs::File::open(p)?.take(MAX_RECORD+1).read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64>MAX_RECORD {return Err(rejected())}
    let record:Envelope<T>=serde_json::from_slice(&bytes).map_err(|_|rejected())?;
    if sha(&encoded(&record.body)?)!=record.sha256 || encoded(&record)?!=bytes {return Err(rejected())}
    Ok(record)
}
fn save<T: Serialize + serde::de::DeserializeOwned>(p: &Path, body: T) -> io::Result<Envelope<T>> {
    let digest=sha(&encoded(&body)?); let record=Envelope{body,sha256:digest}; let bytes=encoded(&record)?;
    if bytes.len() as u64>MAX_RECORD {return Err(rejected())}
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(p)?;
    f.write_all(&bytes)?; f.sync_all()?; drop(f);
    let actual=load::<T>(p)?;
    if encoded(&actual)?!=bytes {return Err(rejected())}
    Ok(actual)
}
type JournalHistory = BTreeMap<String,(String,String)>;
struct Journal { root: PathBuf }
impl Journal {
    fn open(parent: &Path) -> io::Result<Self> {
        plain(parent,true)?;
        let root=parent.join(JOURNAL);
        match fs::create_dir(&root) {Ok(())=>{},Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(e)}
        plain(&root,true)?;
        let j=Self{root}; j.verify()?; Ok(j)
    }
    // Reopen every pair before a new reservation. Missing receipts, unknown
    // files, malformed records or an exhausted journal block new effects.
    fn verify(&self) -> io::Result<usize> { Ok(self.snapshot()?.len()*2) }
    fn snapshot(&self) -> io::Result<JournalHistory> {
        plain(&self.root,true)?;
        let mut pairs:BTreeMap<String,(bool,bool)>=BTreeMap::new(); let mut count=0;
        for entry in fs::read_dir(&self.root)? {
            let e=entry?; count+=1; if count>MAX_FILES {return Err(rejected())}
            plain(&e.path(),false)?;
            let name=e.file_name().into_string().map_err(|_|rejected())?;
            let (key,intent)=if let Some(k)=name.strip_suffix(".intent.json") {(k,true)} else if let Some(k)=name.strip_suffix(".receipt.json") {(k,false)} else {return Err(rejected())};
            let pair=pairs.entry(key.to_owned()).or_default();
            if intent {if pair.0{return Err(rejected())} pair.0=true;} else {if pair.1{return Err(rejected())} pair.1=true;}
        }
        let mut history=JournalHistory::new();
        for (key,(i,r)) in &pairs {
            if !*i || !*r {return Err(rejected())}
            let intent=load::<Intent>(&self.root.join(format!("{key}.intent.json")))?;
            let receipt=load::<Receipt>(&self.root.join(format!("{key}.receipt.json")))?;
            if intent.body.schema!=1 || !session_ok(&intent.body.session) || !intent.body.call.valid() || intent.body.call.key().as_str()!=key.as_str() || intent.body.stop_generation<0 || intent.body.elapsed_ms>=TTL.as_millis() as u64 || receipt.body.schema!=1 || receipt.body.intent_sha256!=intent.sha256 {return Err(rejected())}
            history.insert(key.clone(),(intent.sha256,receipt.sha256));
        }
        Ok(history)
    }
    fn reserve(&self, intent: Intent) -> io::Result<Pending> {
        if self.verify()? > MAX_FILES-2 {return Err(rejected())}
        let key=intent.call.key();
        let p=self.root.join(format!("{key}.intent.json"));
        let rec=save(&p,intent)?; // exclusive persistent claim; no replay even after restart
        Ok(Pending{key,sha256:rec.sha256})
    }
    fn finish(&self, pending: Pending, outcome: Outcome) -> io::Result<()> {
        let intent=load::<Intent>(&self.root.join(format!("{}.intent.json",pending.key)))?;
        if intent.sha256!=pending.sha256 || intent.body.call.key()!=pending.key {return Err(rejected())}
        save(&self.root.join(format!("{}.receipt.json",pending.key)),Receipt{schema:1,intent_sha256:pending.sha256,outcome})?;
        self.verify()?; Ok(())
    }
}
pub(crate) struct Pending { key: String, sha256: String }
pub(crate) struct Gate { session: String, scope: Option<Scope>, issued: Instant, revoked: bool, journal: Option<Journal>, history: JournalHistory, active: Option<(String,String)> }
impl Gate {
    pub(crate) fn new(session: &str, scope: Option<Scope>, parent: Option<&Path>, issued: Instant) -> Self {
        let scope=scope.filter(|s|s.valid() && session_ok(session));
        let opened=if scope.is_some(){parent.and_then(|p|{
            let journal=Journal::open(p).ok()?;
            let history=journal.snapshot().ok()?;
            Some((journal,history))
        })}else{None};
        let (journal,history)=match opened{Some((j,h))=>(Some(j),h),None=>(None,JournalHistory::new())};
        Self{session:session.to_owned(),scope,issued,revoked:false,journal,history,active:None}
    }
    pub(crate) fn revoke(&mut self) { self.revoked=true; }
    // Display eligibility is advisory; begin() still reopens the journal and
    // checks the exact scope and stage before every effect.
    pub(crate) fn available(&self, stop_generation: Option<i64>, now: Instant) -> bool {
        !self.revoked && self.active.is_none() && self.journal.is_some() && self.scope.as_ref().map_or(false, |s|stop_generation==Some(s.stop_generation)) && now.checked_duration_since(self.issued).map_or(false, |elapsed|elapsed<TTL)
    }
    fn check(&self, call: &Call, session: &str, stop_generation: Option<i64>, ready: bool, now: Instant) -> Result<u64,Denial> {
        if self.revoked {return Err(Denial::Revoked)}
        let scope=self.scope.as_ref().ok_or(Denial::NoGrant)?;
        if session!=self.session {return Err(Denial::WrongSession)}
        let elapsed=now.checked_duration_since(self.issued).ok_or(Denial::Expired)?;
        if elapsed>=TTL {return Err(Denial::Expired)}
        if !call.valid() || call.action.family()!=scope.family || call.run_id!=scope.run_id || call.generation!=scope.generation || call.approval!=scope.approval {return Err(Denial::WrongScope)}
        if stop_generation!=Some(scope.stop_generation) {return Err(Denial::StaleStop)}
        if !ready {return Err(Denial::NotReady)}
        Ok(elapsed.as_millis() as u64)
    }
    pub(crate) fn begin(&mut self, call: &Call, session: &str, stop_generation: Option<i64>, ready: bool, now: Instant) -> Result<Pending,Denial> {
        let elapsed_ms=self.check(call,session,stop_generation,ready,now)?;
        let stop_generation=stop_generation.ok_or(Denial::StaleStop)?;
        let intent=Intent{schema:1,session:self.session.clone(),call:call.clone(),stop_generation,elapsed_ms};
        // Phase 11E: pin every completed pair observed by this live gate. A
        // self-consistent but shortened/replaced journal is not a valid history.
        // This is a session-local continuity check, not same-user authentication
        // or a durable external anchor across complete journal deletion/restart.
        let result=(||->io::Result<Pending>{
            let j=self.journal.as_ref().ok_or_else(rejected)?;
            if self.active.is_some() || j.snapshot()?!=self.history || self.history.contains_key(&call.key()){return Err(rejected())}
            j.reserve(intent)
        })();
        match result {
            Ok(p)=>{self.active=Some((p.key.clone(),p.sha256.clone()));Ok(p)},
            Err(_)=>{self.revoke();Err(Denial::ReplayOrAuditUnavailable)}
        }
    }
    pub(crate) fn finish(&mut self, pending: Pending, outcome: Outcome) -> io::Result<()> {
        let result=(||->io::Result<()> {
            let j=self.journal.as_ref().ok_or_else(rejected)?;
            let key=pending.key.clone();let intent_sha=pending.sha256.clone();
            if self.active.as_ref()!=Some(&(key.clone(),intent_sha.clone())) {return Err(rejected())}
            let receipt=Receipt{schema:1,intent_sha256:intent_sha.clone(),outcome};
            let mut expected=self.history.clone();
            if expected.insert(key,(intent_sha,sha(&encoded(&receipt)?))).is_some(){return Err(rejected())}
            // Persist the actual dispatch outcome even if the later continuity
            // check fails. Never turn an uncertain effect into a success.
            j.finish(pending,outcome)?;
            if j.snapshot()?!=expected{return Err(rejected())}
            self.history=expected;self.active=None;
            Ok(())
        })();
        if result.is_err(){self.revoke()}
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture { fn new()->Self {let p=std::env::temp_dir().join(format!("dakzo-11a-test-{}",uuid::Uuid::new_v4()));fs::create_dir(&p).unwrap();Self(p)} }
    impl Drop for Fixture {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn sid()->String {uuid::Uuid::new_v4().to_string()}
    fn call()->Call {Call{action:Action::PatchApply,run_id:uuid::Uuid::new_v4().simple().to_string(),generation:7,approval:Some("a".repeat(64))}}
    fn scope(c:&Call)->Scope {Scope{family:c.action.family(),run_id:c.run_id.clone(),generation:c.generation,stop_generation:7,approval:c.approval.clone()}}
    #[test] fn no_grant_denies_even_with_ready_flag(){let t=Instant::now();let s=sid();let mut g=Gate::new(&s,None,None,t);assert!(matches!(g.begin(&call(),&s,Some(7),true,t),Err(Denial::NoGrant)));}
    #[test] fn exact_scope_and_session_and_stop_generation(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        assert!(matches!(g.begin(&c,&sid(),Some(7),true,t),Err(Denial::WrongSession)));assert!(matches!(g.begin(&c,&s,Some(8),true,t),Err(Denial::StaleStop)));assert!(matches!(g.begin(&c,&s,None,true,t),Err(Denial::StaleStop)));assert!(matches!(g.begin(&c,&s,Some(7),false,t),Err(Denial::NotReady)));
        for bad in [Call{run_id:call().run_id,..c.clone()},Call{generation:8,..c.clone()},Call{approval:Some("b".repeat(64)),..c.clone()},Call{action:Action::ModelStart,approval:None,..c.clone()},Call{run_id:"../outside".into(),..c.clone()}]{assert!(matches!(g.begin(&bad,&s,Some(7),true,t),Err(Denial::WrongScope)));}
        assert_eq!(fs::read_dir(f.0.join(JOURNAL)).unwrap().count(),0);let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();}
    #[test] fn expiry_is_monotonic_and_exact(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);assert!(matches!(g.begin(&c,&s,Some(7),true,t+TTL),Err(Denial::Expired)));assert!(matches!(g.begin(&c,&s,Some(7),true,t+TTL+Duration::from_secs(1)),Err(Denial::Expired)));assert!(g.begin(&c,&s,Some(7),true,t+TTL-Duration::from_millis(1)).is_ok());}
    #[test] fn stop_revokes_unconsumed_permission(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);g.revoke();assert!(matches!(g.begin(&c,&s,Some(7),true,t),Err(Denial::Revoked)));}
    #[test] fn durable_intent_and_result_bind_and_reopen(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);let p=g.begin(&c,&s,Some(7),true,t).unwrap();let root=f.0.join(JOURNAL);assert!(root.join(format!("{}.intent.json",c.key())).is_file());assert!(!root.join(format!("{}.receipt.json",c.key())).exists());g.finish(p,Outcome::DispatchRejectedOrUncertain).unwrap();assert_eq!(Journal::open(&f.0).unwrap().verify().unwrap(),2);}
    #[test] fn duplicate_action_rejected_across_sessions(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();drop(g);let s2=sid();let mut g=Gate::new(&s2,Some(scope(&c)),Some(&f.0),t);assert!(matches!(g.begin(&c,&s2,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));assert_eq!(Journal::open(&f.0).unwrap().verify().unwrap(),2);}
    #[test] fn patch_stages_are_separate_claims_and_require_current_readiness(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);let v=Call{action:Action::PatchValidate,..c.clone()};assert!(matches!(g.begin(&v,&s,Some(7),false,t),Err(Denial::NotReady)));for a in [c,v,Call{action:Action::PatchRollback,..call_with_scope(&g)}]{let p=g.begin(&a,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();}assert_eq!(Journal::open(&f.0).unwrap().verify().unwrap(),6);}
    fn call_with_scope(g:&Gate)->Call{let b=g.scope.as_ref().unwrap();Call{action:Action::PatchApply,run_id:b.run_id.clone(),generation:b.generation,approval:b.approval.clone()}}
    #[test] fn interrupted_intent_blocks_new_effects(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);let _p=g.begin(&c,&s,Some(7),true,t).unwrap();drop(g);assert!(Journal::open(&f.0).is_err());let c2=call();let mut g2=Gate::new(&s,Some(scope(&c2)),Some(&f.0),t);assert!(matches!(g2.begin(&c2,&s,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));}
    #[test] fn corrupt_receipt_blocks_new_effects(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();fs::write(f.0.join(JOURNAL).join(format!("{}.receipt.json",c.key())),b"{}").unwrap();assert!(Journal::open(&f.0).is_err());}
    #[test] fn missing_journal_or_unexpected_file_fails_closed(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),None,t);assert!(matches!(g.begin(&c,&s,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));let j=Journal::open(&f.0).unwrap();fs::write(j.root.join("unknown"),b"x").unwrap();assert!(Journal::open(&f.0).is_err());}
    #[test] fn failed_receipt_write_revokes_gate(){let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);let p=g.begin(&c,&s,Some(7),true,t).unwrap();fs::write(f.0.join(JOURNAL).join(format!("{}.receipt.json",c.key())),b"occupied").unwrap();assert!(g.finish(p,Outcome::DispatchReturned).is_err());assert!(matches!(g.begin(&c,&s,Some(7),true,t),Err(Denial::Revoked)));}
    #[test] fn env_is_exact_allowlist_not_generic_secret_filter(){for n in ["SystemRoot","TEMP","DAKZO_PATCH_UI_RUN","dakzo_model_digest"]{assert_eq!(env_class(n).unwrap(),true);}for n in ["PATH","GITHUB_TOKEN","GH_TOKEN","OPENAI_API_KEY","HTTPS_PROXY","AWS_SECRET_ACCESS_KEY","SSH_AUTH_SOCK","CARGO_HOME","RUSTC_WRAPPER"]{assert_eq!(env_class(n).unwrap(),false);}for n in ["DAKZO_SECRET","DAKZO_MODEL_TOKEN","DAKZO_GIT_REMOTE"]{assert!(env_class(n).is_err());}}
    #[test] fn all_start_families_require_the_exact_bound_family(){
        let f=Fixture::new();let t=Instant::now();let s=sid();
        for action in [Action::DashboardStart,Action::ModelStart,Action::RepositoryLiveStart]{
            let c=Call{action,run_id:uuid::Uuid::new_v4().simple().to_string(),generation:7,approval:None};
            let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
            let bad=Call{action:Action::PatchApply,approval:Some("a".repeat(64)),..c.clone()};
            assert!(matches!(g.begin(&bad,&s,Some(7),true,t),Err(Denial::WrongScope)));
            let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();
        }
        assert_eq!(Journal::open(&f.0).unwrap().verify().unwrap(),6);
    }
    #[test] fn correctly_rehashed_receipt_cannot_rebind_intent(){
        let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();
        let path=f.0.join(JOURNAL).join(format!("{}.receipt.json",c.key()));
        let body=Receipt{schema:1,intent_sha256:"0".repeat(64),outcome:Outcome::DispatchReturned};
        let record=Envelope{sha256:sha(&encoded(&body).unwrap()),body};fs::write(path,encoded(&record).unwrap()).unwrap();
        assert!(Journal::open(&f.0).is_err());
    }
    // Phase 11E adversarial fixtures: only files inside Fixture are modified.
    fn phase11e_pair(root:&Path,c:&Call)->(PathBuf,PathBuf){
        let root=root.join(JOURNAL);(root.join(format!("{}.intent.json",c.key())),root.join(format!("{}.receipt.json",c.key())))
    }
    #[test] fn phase11e_deleted_completed_pair_cannot_replay_live(){
        let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();let (i,r)=phase11e_pair(&f.0,&c);fs::remove_file(i).unwrap();fs::remove_file(r).unwrap();
        assert_eq!(Journal::open(&f.0).unwrap().verify().unwrap(),0);
        assert!(matches!(g.begin(&c,&s,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));assert!(!g.available(Some(7),t));
        assert_eq!(fs::read_dir(f.0.join(JOURNAL)).unwrap().count(),0);
    }
    #[test] fn phase11e_deleted_history_blocks_different_stage(){
        let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();let (i,r)=phase11e_pair(&f.0,&c);fs::remove_file(i).unwrap();fs::remove_file(r).unwrap();
        let next=Call{action:Action::PatchValidate,..c};assert!(matches!(g.begin(&next,&s,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));
        assert_eq!(fs::read_dir(f.0.join(JOURNAL)).unwrap().count(),0);
    }
    #[test] fn phase11e_rehashed_receipt_replacement_blocks_next_stage(){
        let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();let (_,r)=phase11e_pair(&f.0,&c);
        let old=load::<Receipt>(&r).unwrap();let body=Receipt{outcome:Outcome::DispatchRejectedOrUncertain,..old.body};let record=Envelope{sha256:sha(&encoded(&body).unwrap()),body};fs::write(r,encoded(&record).unwrap()).unwrap();
        assert_eq!(Journal::open(&f.0).unwrap().verify().unwrap(),2);let next=Call{action:Action::PatchValidate,..c};assert!(matches!(g.begin(&next,&s,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));
    }
    #[test] fn phase11e_deleted_pending_intent_cannot_be_reserved_again(){
        let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();let (i,_)=phase11e_pair(&f.0,&c);fs::remove_file(i).unwrap();
        assert!(matches!(g.begin(&c,&s,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));assert!(g.finish(p,Outcome::DispatchReturned).is_err());assert!(!g.available(Some(7),t));
    }
    #[test] fn phase11e_deletion_during_dispatch_blocks_success_publication(){
        let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();let next=Call{action:Action::PatchValidate,..c.clone()};let p=g.begin(&next,&s,Some(7),true,t).unwrap();
        let (i,r)=phase11e_pair(&f.0,&c);fs::remove_file(i).unwrap();fs::remove_file(r).unwrap();assert!(g.finish(p,Outcome::DispatchReturned).is_err());assert!(!g.available(Some(7),t));
        let (_,receipt)=phase11e_pair(&f.0,&next);assert_eq!(load::<Receipt>(&receipt).unwrap().body.outcome,Outcome::DispatchReturned);
    }
    #[test] fn phase11e_opened_history_is_pinned_for_new_run(){
        let f=Fixture::new();let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&f.0),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();g.finish(p,Outcome::DispatchReturned).unwrap();drop(g);
        let next=call();let s2=sid();let mut g2=Gate::new(&s2,Some(scope(&next)),Some(&f.0),t);let (i,r)=phase11e_pair(&f.0,&c);fs::remove_file(i).unwrap();fs::remove_file(r).unwrap();
        assert!(matches!(g2.begin(&next,&s2,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));assert!(!g2.available(Some(7),t));
    }
    // Retain inspectable synthetic journal bytes. This test is never selected
    // by ordinary regression and never dispatches real work or a model call.
    #[test]
    #[ignore = "explicit owner-run Phase 11A evidence fixture only"]
    fn owner_qualification_retains_synthetic_journal(){
        let run=std::env::var("DAKZO_PHASE11A_RUN").unwrap();assert!(run_ok(&run));
        let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());assert!(local.is_absolute());
        let app=local.join("com.dakzo.foundationpreview");let base=app.join("phase11a-security-lab");let evidence=base.join(&run);
        for p in [&local,&app,&base,&evidence]{plain(p,true).unwrap();}
        let completed=evidence.join("audit-completed");let interrupted=evidence.join("audit-interrupted");
        fs::create_dir(&completed).unwrap();fs::create_dir(&interrupted).unwrap();
        let c=call();let s=sid();let t=Instant::now();let mut g=Gate::new(&s,Some(scope(&c)),Some(&completed),t);
        let p=g.begin(&c,&s,Some(7),true,t).unwrap();assert!(completed.join(JOURNAL).join(format!("{}.intent.json",c.key())).is_file());
        println!("phase11a_intent_persisted_before_synthetic_dispatch=1");
        g.finish(p,Outcome::DispatchReturned).unwrap();drop(g);
        let s2=sid();let mut g=Gate::new(&s2,Some(scope(&c)),Some(&completed),t);
        assert!(matches!(g.begin(&c,&s2,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));
        assert_eq!(Journal::open(&completed).unwrap().verify().unwrap(),2);
        println!("phase11a_reopened_journal_pair_verified=1");println!("phase11a_restart_replay_denied=1");
        let c2=call();let mut g=Gate::new(&s,Some(scope(&c2)),Some(&interrupted),t);let _pending=g.begin(&c2,&s,Some(7),true,t).unwrap();drop(g);
        assert!(Journal::open(&interrupted).is_err());let mut reopened=Gate::new(&s2,Some(scope(&c2)),Some(&interrupted),t);
        assert!(matches!(reopened.begin(&c2,&s2,Some(7),true,t),Err(Denial::ReplayOrAuditUnavailable)));
        println!("phase11a_interrupted_intent_blocks_restart=1");
        println!("phase11a_synthetic_journal_fixture_verified=1");
    }

}
