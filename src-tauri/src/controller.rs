//! Private inherited pipes for the synthetic-only preview.
//! Versioned, session-bound and sequenced transport over inherited pipes.
//! Same-user process separation is NOT authentication or an OS sandbox.
use super::{init,list,submit,Task,supervisor,integration,dashboard,model_lab,repository_review,repository_live,real_source_review,patch_dashboard};
use rusqlite::Connection;
use crate::security11a::{self, Action as SecAction, Call as SecCall, Family as SecFamily, Scope as SecScope, Gate as SecGate, Outcome as SecOutcome};
use serde::{Deserialize,Serialize};
use std::{io::{self,Read,Write},path::Path,process::{Child,ChildStdin,ChildStdout,Stdio},sync::mpsc,thread,time::{Duration,Instant}};

const MAX_FRAME:usize=128*1024;
const DEADLINE:Duration=Duration::from_secs(15);
const PROTOCOL:u32=10;
const fn release_app_data_dir()->&'static str{"com.dakzo.autonomous"}
pub(crate) const APP_DATA_DIR:&str=if cfg!(debug_assertions){"dakzo-development-data-v1"}else{release_app_data_dir()};
#[derive(Debug,Serialize,Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
// Zero-argument operations use empty struct variants for strict field validation.
pub(crate) enum Request { DashboardSnapshot{}, List{}, Submit{key:String}, Status{}, Stop{}, StopIncident{incident:String}, IntegrationHistory{}, DashboardStatus{}, DashboardStart{run_id:String,generation:i64}, ModelStatus{}, ModelStart{run_id:String,generation:i64}, RepositoryStatus{}, RepositoryLiveStatus{}, RepositoryLiveStart{run_id:String,generation:i64}, RealSourceStatus{}, PatchStatus{}, PatchAction{run_id:String,approval_sha256:String,generation:i64,action:patch_dashboard::Action} }
#[derive(Debug,Serialize,Deserialize)]
#[serde(tag="result",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum Reply { Snapshot{snapshot:Snapshot}, Ready{}, StartupFailed{code:StartupFailure}, Tasks{tasks:Vec<Task>}, Submitted{id:String}, Supervisor{status:supervisor::Status}, IntegrationHistory{runs:Vec<integration::LabResult>}, Dashboard{view:Option<dashboard::View>}, Model{view:Option<model_lab::View>}, Repository{view:Option<repository_review::View>}, RepositoryLive{view:Option<repository_live::View>}, RealSource{view:Option<real_source_review::View>}, Patch{view:Option<patch_dashboard::View>}, Rejected{} }

#[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub(crate) enum StartupFailure {
    DataDirectoryUnavailable,
    DataPathRejected,
    EnvironmentRejected,
    ProcessLaunchFailed,
    PipeSetupFailed,
    HandshakeFailed,
    HandshakeTimeout,
    ControllerBusy,
    DatabaseOpenFailed,
    DatabaseInitializationFailed,
    RecoveryValidationFailed,
    StartupConfigurationRejected,
    ReviewInitializationFailed,
    DashboardInitializationFailed,
    ModelInitializationFailed,
}
impl StartupFailure {
    pub(crate) fn message(self)->&'static str { match self {
        Self::DataDirectoryUnavailable=>"The isolated application data directory is unavailable.",
        Self::DataPathRejected=>"The controller rejected the application data location.",
        Self::EnvironmentRejected=>"The controller launch environment was rejected by the security policy.",
        Self::ProcessLaunchFailed=>"The controller process could not be launched.",
        Self::PipeSetupFailed=>"Private controller communication could not be established.",
        Self::HandshakeFailed=>"The controller startup handshake was rejected or interrupted.",
        Self::HandshakeTimeout=>"The controller did not complete its startup handshake in time.",
        Self::ControllerBusy=>"Another controller holds the application data guard.",
        Self::DatabaseOpenFailed=>"The isolated controller database could not be opened.",
        Self::DatabaseInitializationFailed=>"The isolated controller database did not pass initialization validation.",
        Self::RecoveryValidationFailed=>"Controller recovery validation failed; execution remains locked.",
        Self::StartupConfigurationRejected=>"The controller startup configuration was rejected.",
        Self::ReviewInitializationFailed=>"A read-only review component could not be initialized.",
        Self::DashboardInitializationFailed=>"A dashboard component could not be initialized.",
        Self::ModelInitializationFailed=>"A local model component could not be initialized.",
    }}
}
#[derive(Clone,Debug,Serialize)]
pub(crate) struct StartupStatus { #[serde(skip_serializing_if="Option::is_none")] pub stop_state:Option<&'static str>, pub available:bool, pub code:Option<StartupFailure>, pub message:&'static str }
impl StartupStatus {
    pub(crate) fn ready()->Self {Self{stop_state:None,available:true,code:None,message:"Controller startup completed."}}
    pub(crate) fn failed(code:StartupFailure)->Self {Self{stop_state:Some("RECOVERY_BLOCKED"),available:false,code:Some(code),message:code.message()}}
}

// One current read-only projection; no cached grant, no effect payload.
#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    pub supervisor: supervisor::Status,
    pub dashboard_available: bool,
    pub dashboard: Option<dashboard::View>,
    pub model: Option<model_lab::View>,
    pub repository: Option<repository_review::View>,
    pub live: Option<repository_live::View>,
    pub real_source: Option<real_source_review::View>,
    pub patch: Option<patch_dashboard::View>,
}
impl Snapshot {
    fn close_authority(&mut self) {
        if let Some(v)=self.dashboard.as_mut(){v.can_start=false;}
        if let Some(v)=self.model.as_mut(){v.can_start=false;}
        if let Some(v)=self.live.as_mut(){v.can_start=false;}
        if let Some(v)=self.patch.as_mut(){v.can_apply=false;v.can_validate=false;v.can_rollback=false;v.authorization_closed=true;}
    }
}
fn bounded_snapshot(snapshot: Snapshot)->Reply {
    // Leave room for the unchanged version/session/sequence envelope. Reject
    // oversized projections rather than disconnecting on write_frame.
    match serde_json::to_vec(&snapshot){
        Ok(bytes) if bytes.len()<=MAX_FRAME-1024=>Reply::Snapshot{snapshot},
        _=>Reply::Rejected{},
    }
}

// No secrets or user-provided commands cross the UI boundary.
#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Hello { protocol:u32, session:String }
#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame<T> { protocol:u32, session:String, sequence:u64, payload:T }

struct Session { id:String, next:u64 }
impl Session {
    fn from_hello(hello:Hello)->io::Result<Self>{
        let parsed=uuid::Uuid::parse_str(&hello.session).map_err(|_|invalid())?;
        if hello.protocol!=PROTOCOL||parsed.get_version_num()!=4||parsed.get_variant()!=uuid::Variant::RFC4122||parsed.to_string()!=hello.session{return Err(invalid())}
        Ok(Self{id:hello.session,next:1})
    }
    fn new()->Self{Self{id:uuid::Uuid::new_v4().to_string(),next:1}}
    fn hello(&self)->Hello{Hello{protocol:PROTOCOL,session:self.id.clone()}}
    fn frame<T>(&self,sequence:u64,payload:T)->Frame<T>{Frame{protocol:PROTOCOL,session:self.id.clone(),sequence,payload}}
    fn check<T>(&self,frame:&Frame<T>,sequence:u64)->io::Result<()>{
        if frame.protocol!=PROTOCOL||frame.session!=self.id||frame.sequence!=sequence{return Err(invalid())}
        Ok(())
    }
    fn allocate(&mut self)->io::Result<u64>{
        let sequence=self.next;
        self.next=sequence.checked_add(1).ok_or_else(invalid)?;
        Ok(sequence)
    }
    fn accept<T>(&mut self,frame:Frame<T>)->io::Result<(u64,T)>{
        self.check(&frame,self.next)?;
        let sequence=self.allocate()?;
        Ok((sequence,frame.payload))
    }
}

fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"invalid controller frame")}
fn failed()->io::Error {io::Error::new(io::ErrorKind::Other,"controller unavailable")}
fn write_frame<T:Serialize>(w:&mut impl Write,v:&T)->io::Result<()>{
    let bytes=serde_json::to_vec(v).map_err(|_|invalid())?;
    if bytes.is_empty()||bytes.len()>MAX_FRAME{return Err(invalid())}
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(&bytes)?;w.flush()
}
fn read_frame<T:serde::de::DeserializeOwned>(r:&mut impl Read)->io::Result<T>{
    let mut header=[0u8;4];
    // EOF before a frame is a clean disconnect. EOF inside a frame is malformed.
    r.read_exact(&mut header[..1])?;r.read_exact(&mut header[1..]).map_err(|_|invalid())?;
    let len=u32::from_le_bytes(header) as usize;
    if len==0||len>MAX_FRAME{return Err(invalid())}
    let mut bytes=vec![0;len];r.read_exact(&mut bytes).map_err(|_|invalid())?;
    serde_json::from_slice(&bytes).map_err(|_|invalid())
}
pub(crate) fn serve(path:&Path)->io::Result<()>{
    let mut input=io::stdin().lock();let mut output=io::stdout().lock();
    // No database access before protocol negotiation. This is session binding,
    // not proof of the caller's Windows identity.
    let session=Session::from_hello(read_frame(&mut input)?)?;
    macro_rules! startup {
        ($value:expr,$code:expr) => { match $value {Ok(v)=>v,Err(_)=>{
            let _=write_frame(&mut output,&session.frame(0,Reply::StartupFailed{code:$code}));return Err(failed())
        }}};
    }
    startup!(validate_path(path),StartupFailure::DataPathRejected);
    let _guard=startup!(supervisor::acquire(&path.with_extension("controller-lock.sqlite")),StartupFailure::ControllerBusy);
    let mut db=startup!(Connection::open(path),StartupFailure::DatabaseOpenFailed);
    startup!(init(&mut db),StartupFailure::DatabaseInitializationFailed);
    startup!(supervisor::recover_startup(&mut db),StartupFailure::RecoveryValidationFailed);
    // Never activate two independently authorized labs in one session.
    let activations=["DAKZO_DASHBOARD_RUN","DAKZO_MODEL_RUN","DAKZO_REPO_LAB_RUN","DAKZO_REPO_LIVE_RUN","DAKZO_REAL_REVIEW_RUN","DAKZO_PATCH_UI_RUN"];
    if activations.iter().filter(|k|std::env::var_os(**k).is_some()).count()>1{
        let _=write_frame(&mut output,&session.frame(0,Reply::StartupFailed{code:StartupFailure::StartupConfigurationRejected}));return Err(failed())
    }
    let real_source=startup!(real_source_review::open(path),StartupFailure::ReviewInitializationFailed);
    let mut patch=startup!(patch_dashboard::Lab::open(path),StartupFailure::DashboardInitializationFailed);
    let repository=startup!(repository_review::open(path),StartupFailure::ReviewInitializationFailed);
    let mut live=startup!(repository_live::Lab::open(path),StartupFailure::DashboardInitializationFailed);
    let mut lab=startup!(dashboard::Dashboard::open(path),StartupFailure::DashboardInitializationFailed);
    let mut model=startup!(model_lab::Lab::open(path),StartupFailure::ModelInitializationFailed);
    // A dedicated frame reader lets the controller poll the native host even
    // while the UI is idle. The controller remains the sole journal writer.
    drop(input);
    let (tx,rx)=mpsc::sync_channel(1);
    thread::spawn(move||{
        let mut input=io::stdin().lock();
        loop{
            let frame=read_frame::<Frame<Request>>(&mut input);
            let good=frame.is_ok();
            if tx.send(frame).is_err()||!good{break}
        }
    });
    let result=serve_live(path,&mut db,session,&mut output,&rx,&mut lab,&mut model,&repository,&mut live,&real_source,&mut patch);
    if let Some(p)=patch.as_mut(){p.shutdown()}
    if let Some(l)=live.as_mut(){l.shutdown()}
    if let Some(model)=model.as_mut(){model.shutdown()}
    if let Some(lab)=lab.as_mut(){lab.shutdown()}
    result
}

// Release supports only its fixed app-local database. Debug builds use a
// fixed directory beside the debug executable so installed data is untouched.
// Environment and path checks do not establish a same-user security boundary.
fn validate_path(path:&Path)->io::Result<()>{
    if !path.is_absolute()||path.file_name().and_then(|n|n.to_str())!=Some("synthetic-preview.sqlite"){return Err(invalid())}
    #[cfg(windows)] {
        use std::os::windows::fs::MetadataExt;
        let expected=if cfg!(debug_assertions){
            std::env::current_exe()?.parent().ok_or_else(invalid)?.join(APP_DATA_DIR)
        }else{
            let base=std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?);
            if !base.is_absolute(){return Err(invalid())}base.join(APP_DATA_DIR)
        };
        let parent=path.parent().ok_or_else(invalid)?;
        let meta=std::fs::symlink_metadata(parent)?;
        if !meta.is_dir()||meta.file_attributes()&0x400!=0||parent.canonicalize()?!=expected.canonicalize()?{return Err(invalid())}
        validate_sqlite_files(path)?;
    }
    Ok(())
}

// Check the fixed database and SQLite-managed sidecars before opening any
// connection. This rejects observed non-file/reparse entries; it does not
// establish a race-free boundary or detect all hardlinks/same-user tampering.
#[cfg(any(windows,test))]
fn validate_sqlite_files(path:&Path)->io::Result<()> {
    let lock=path.with_extension("controller-lock.sqlite");
    for base in [path,lock.as_path()] {
        for suffix in ["","-wal","-shm","-journal"] {
            let mut name=base.as_os_str().to_os_string();name.push(suffix);
            match std::fs::symlink_metadata(std::path::PathBuf::from(name)) {
                Ok(meta) if meta.is_file()&&!meta.file_type().is_symlink()=>{
                    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return Err(invalid())}}
                },
                Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
                _=>return Err(invalid())
            }
        }
    }
    Ok(())
}

fn dispatch(path:&Path,db:&mut Connection,request:Request,lab:&mut Option<dashboard::Dashboard>,model:&mut Option<model_lab::Lab>,repository:&Option<repository_review::View>,live:&mut Option<repository_live::Lab>,real_source:&Option<real_source_review::View>,patch:&mut Option<patch_dashboard::Lab>)->Reply{
    match request{
        Request::DashboardSnapshot{}=>{
            let status=match supervisor::status(db){Ok(s)=>s,Err(_)=>return Reply::Rejected{}};
            let (dashboard_available,dashboard)=match lab.as_ref(){
                Some(l)=>match l.view(){Ok(v)=>(true,Some(v)),Err(_)=>(false,None)},
                None=>(true,None),
            };
            bounded_snapshot(Snapshot{supervisor:status,dashboard_available,dashboard,
                model:model.as_ref().map(|m|m.view()),repository:repository.clone(),
                live:live.as_ref().map(|l|l.view()),real_source:real_source.clone(),patch:patch.as_ref().map(|p|p.view())})
        },
        Request::IntegrationHistory{}=>integration::history(path).map(|runs|Reply::IntegrationHistory{runs}).unwrap_or(Reply::Rejected{}),
        Request::Status{}=>supervisor::status(db).map(|status|Reply::Supervisor{status}).unwrap_or(Reply::Rejected{}),
        Request::Stop{} | Request::StopIncident{..}=>{
            // Cancel the local request immediately, without claiming server-side compute stopped.
            if let Some(p)=patch.as_mut(){p.cancel()}
            if let Some(l)=live.as_mut(){l.cancel()}
            if let Some(model)=model.as_mut(){model.cancel()}
            // Stop the lab worker regardless of the main journal's availability.
            let lab_ok=lab.as_mut().map(|l|l.stop().is_ok()).unwrap_or(true);
            let main=match request {
                Request::StopIncident{incident} if uuid::Uuid::parse_str(&incident).is_ok()=>supervisor::stop_incident(db,&incident),
                _=>supervisor::emergency_stop(db),
            };
            match main{Ok(status) if lab_ok=>Reply::Supervisor{status},_=>Reply::Rejected{}}
        },
        Request::List{}=>list(db).map(|tasks|Reply::Tasks{tasks}).unwrap_or(Reply::Rejected{}),
        Request::Submit{key}=>submit(db,&key).map(|id|Reply::Submitted{id}).unwrap_or(Reply::Rejected{}),
        Request::DashboardStatus{}=>match lab.as_ref(){
            Some(l)=>l.view().map(|view|Reply::Dashboard{view:Some(view)}).unwrap_or(Reply::Rejected{}),
            None=>Reply::Dashboard{view:None}
        },
        Request::RepositoryStatus{}=>Reply::Repository{view:repository.clone()},
        Request::RealSourceStatus{}=>Reply::RealSource{view:real_source.clone()},
        Request::PatchStatus{}=>Reply::Patch{view:patch.as_ref().map(|p|p.view())},
        Request::PatchAction{run_id,approval_sha256,generation,action}=>{
            if real_source.is_some()||repository.is_some()||lab.is_some()||model.is_some()||live.is_some()||
                !supervisor::status(db).map(|s|s.stop_state=="STARTUP_DENY"&&s.stop_latched&&!s.dispatch_allowed&&s.stop_generation==generation).unwrap_or(false){
                return Reply::Rejected{}
            }
            match patch.as_mut(){
                Some(p)=>match p.start(&run_id,&approval_sha256,action){Ok(())=>Reply::Patch{view:Some(p.view())},Err(_)=>Reply::Rejected{}},
                None=>Reply::Rejected{}
            }
        },
        Request::RepositoryLiveStatus{}=>Reply::RepositoryLive{view:live.as_ref().map(|l|l.view())},
        Request::RepositoryLiveStart{run_id,generation}=>{
            if patch.is_some()||real_source.is_some()||repository.is_some()||lab.is_some()||model.is_some()||
                !supervisor::status(db).map(|s|s.stop_state=="STARTUP_DENY"&&s.stop_latched&&!s.dispatch_allowed&&s.stop_generation==generation).unwrap_or(false){
                return Reply::Rejected{}
            }
            match live.as_mut(){
                Some(l)=>match l.start(&run_id){Ok(())=>Reply::RepositoryLive{view:Some(l.view())},Err(_)=>Reply::Rejected{}},
                None=>Reply::Rejected{}
            }
        },
        Request::ModelStatus{}=>Reply::Model{view:model.as_ref().map(|m|m.view())},
        Request::ModelStart{run_id,generation}=>{
            // Stop latch remains SET: inference is a separate, inert synthetic
            // evaluation. No model result can authorize any worker execution.
            if patch.is_some()||real_source.is_some()||live.is_some()||repository.is_some()||lab.is_some()||!supervisor::status(db).map(|s|s.stop_state=="STARTUP_DENY"&&s.stop_latched&&!s.dispatch_allowed&&s.stop_generation==generation).unwrap_or(false){return Reply::Rejected{}}
            match model.as_mut(){
                Some(m)=>match m.start(&run_id){Ok(())=>Reply::Model{view:Some(m.view())},Err(_)=>Reply::Rejected{}},
                None=>Reply::Rejected{}
            }
        },
        Request::DashboardStart{run_id,generation}=>{
            // Main dispatch stays locked. Only a separately armed debug lab
            // can consume this request; no user path, executable, args or mode.
            if patch.is_some()||real_source.is_some()||live.is_some()||repository.is_some()||model.is_some()||!supervisor::status(db).map(|s|s.stop_state=="STARTUP_DENY"&&s.stop_latched&&!s.dispatch_allowed).unwrap_or(false){return Reply::Rejected{}}
            match lab.as_mut(){
                Some(l)=>match l.start(&run_id,generation){
                    Ok(())=>l.view().map(|view|Reply::Dashboard{view:Some(view)}).unwrap_or(Reply::Rejected{}),
                    Err(_)=>Reply::Rejected{}
                },
                None=>Reply::Rejected{}
            }
        }
    }
}
// Phase 11A: all wire-dispatched effects pass through this additional fence.
// A grant is created only from the already-opened, owner-armed lab, never from
// a request payload. The underlying lab checks are still required at dispatch.
fn effect_call(request:&Request)->Option<SecCall>{
    let (action,run,generation,approval)=match request{
        Request::DashboardStart{run_id,generation}=>(SecAction::DashboardStart,run_id,*generation,None),
        Request::ModelStart{run_id,generation}=>(SecAction::ModelStart,run_id,*generation,None),
        Request::RepositoryLiveStart{run_id,generation}=>(SecAction::RepositoryLiveStart,run_id,*generation,None),
        Request::PatchAction{run_id,generation,approval_sha256,action}=>{
            let action=match action{patch_dashboard::Action::Apply=>SecAction::PatchApply,patch_dashboard::Action::Validate=>SecAction::PatchValidate,patch_dashboard::Action::Rollback=>SecAction::PatchRollback};
            (action,run_id,*generation,Some(approval_sha256.clone()))
        },
        // These are fixed read-only/status operations, blocked task metadata,
        // and emergency stop. No new request or general dispatch is enabled.
        Request::DashboardSnapshot{}|Request::List{}|Request::Submit{..}|Request::Status{}|Request::Stop{}|Request::StopIncident{..}|
        Request::IntegrationHistory{}|Request::DashboardStatus{}|Request::ModelStatus{}|
        Request::RepositoryStatus{}|Request::RepositoryLiveStatus{}|Request::RealSourceStatus{}|Request::PatchStatus{}=>return None,
    };
    Some(SecCall{action,run_id:run.clone(),generation,approval})
}
fn stop_fence(db:&Connection)->Option<i64>{
    let status=supervisor::status(db).ok()?;
    if status.stop_state=="STARTUP_DENY"&&status.stop_latched&&!status.dispatch_allowed{Some(status.stop_generation)}else{None}
}
fn initial_scope(db:&Connection,lab:&Option<dashboard::Dashboard>,model:&Option<model_lab::Lab>,repository:&Option<repository_review::View>,live:&Option<repository_live::Lab>,real_source:&Option<real_source_review::View>,patch:&Option<patch_dashboard::Lab>)->Option<SecScope>{
    let stop_generation=stop_fence(db)?;
    if [lab.is_some(),model.is_some(),repository.is_some(),live.is_some(),real_source.is_some(),patch.is_some()].iter().filter(|v|**v).count()!=1{return None}
    let (family,run_id,generation,approval)=if let Some(l)=lab.as_ref(){
        let v=l.view().ok()?;if v.review_only||!v.can_start||v.stop_generation!=0{return None}
        (SecFamily::Dashboard,v.run_id,0,None)
    }else if let Some(l)=model.as_ref(){
        let v=l.view();if v.review_only||!v.can_start{return None}
        (SecFamily::Model,v.run_id,stop_generation,None)
    }else if let Some(l)=live.as_ref(){
        let v=l.view();if v.review_only||!v.can_start{return None}
        (SecFamily::RepositoryLive,v.run_id,stop_generation,None)
    }else if let Some(l)=patch.as_ref(){
        let v=l.view();if v.review_only||v.authorization_closed||!v.can_apply{return None}
        (SecFamily::Patch,v.run_id,stop_generation,Some(v.summary?.approval_sha256))
    }else{return None};
    Some(SecScope{family,run_id,generation,stop_generation,approval})
}
fn effect_ready(call:&SecCall,lab:&Option<dashboard::Dashboard>,model:&Option<model_lab::Lab>,live:&Option<repository_live::Lab>,patch:&Option<patch_dashboard::Lab>)->bool{
    match call.action{
        #[cfg(test)] SecAction::ContainmentWorkflow=>false, // never eligible over application IPC
        SecAction::DashboardStart=>lab.as_ref().and_then(|l|l.view().ok()).map_or(false,|v|!v.review_only&&v.can_start&&v.run_id==call.run_id&&v.stop_generation==call.generation),
        SecAction::ModelStart=>model.as_ref().map_or(false,|l|{let v=l.view();!v.review_only&&v.can_start&&v.run_id==call.run_id}),
        SecAction::RepositoryLiveStart=>live.as_ref().map_or(false,|l|{let v=l.view();!v.review_only&&v.can_start&&v.run_id==call.run_id}),
        SecAction::PatchApply|SecAction::PatchValidate|SecAction::PatchRollback=>patch.as_ref().map_or(false,|l|{
            let v=l.view();let ready=match call.action{SecAction::PatchApply=>v.can_apply,SecAction::PatchValidate=>v.can_validate,SecAction::PatchRollback=>v.can_rollback,_=>false};
            ready&&!v.review_only&&!v.authorization_closed&&v.run_id==call.run_id&&v.summary.as_ref().map(|s|s.approval_sha256.as_str())==call.approval.as_deref()
        }),
    }
}
fn restrict_view(mut reply:Reply,gate:&SecGate,db:&Connection)->Reply{
    if !gate.available(stop_fence(db),Instant::now()){
        match &mut reply{
            Reply::Snapshot{snapshot}=>snapshot.close_authority(),
            Reply::Dashboard{view:Some(v)}=>v.can_start=false,
            Reply::Model{view:Some(v)}=>v.can_start=false,
            Reply::RepositoryLive{view:Some(v)}=>v.can_start=false,
            Reply::Patch{view:Some(v)}=>{v.can_apply=false;v.can_validate=false;v.can_rollback=false;v.authorization_closed=true;},
            _=>{},
        }
    }
    reply
}
fn dispatch_guarded(path:&Path,db:&mut Connection,request:Request,gate:&mut SecGate,session_id:&str,lab:&mut Option<dashboard::Dashboard>,model:&mut Option<model_lab::Lab>,repository:&Option<repository_review::View>,live:&mut Option<repository_live::Lab>,real_source:&Option<real_source_review::View>,patch:&mut Option<patch_dashboard::Lab>)->Reply{
    if matches!(&request,Request::Stop{}|Request::StopIncident{..}){gate.revoke();return dispatch(path,db,request,lab,model,repository,live,real_source,patch)}
    if (effect_call(&request).is_some() || matches!(&request,Request::Submit{..}))
        && (stop_fence(db).is_none() || path.parent().map(|dir|crate::development::stop_marker_present(&dir.join("development-runs"))).unwrap_or(true)) {
        gate.revoke();
        return Reply::Rejected{}
    }
    let Some(call)=effect_call(&request) else{let reply=dispatch(path,db,request,lab,model,repository,live,real_source,patch);return restrict_view(reply,gate,db)};
    // Recheck the live supervisor fence and the specific stage immediately
    // before reserving. A missing/inconsistent lab cannot consume a grant.
    let ready=effect_ready(&call,lab,model,live,patch);
    let pending=match gate.begin(&call,session_id,stop_fence(db),ready,Instant::now()){
        Ok(p)=>p,Err(_)=>return Reply::Rejected{}
    };
    let reply=dispatch(path,db,request,lab,model,repository,live,real_source,patch);
    let outcome=if matches!(&reply,Reply::Rejected{}){SecOutcome::DispatchRejectedOrUncertain}else{SecOutcome::DispatchReturned};
    // This receipt records dispatch return, NOT successful execution. If the
    // receipt cannot be persisted, cancel/revoke and never publish success.
    if gate.finish(pending,outcome).is_err(){
        gate.revoke();
        let incident=uuid::Uuid::new_v4().to_string();
        if let Some(dir)=path.parent(){
            let _=crate::development::DevelopmentController::write_incident(&dir.join("development-runs"),&incident);
        }
        let _=dispatch(path,db,Request::StopIncident{incident},lab,model,repository,live,real_source,patch);return Reply::Rejected{}
    }
    restrict_view(reply,gate,db)
}

fn serve_live(path:&Path,db:&mut Connection,mut session:Session,output:&mut impl Write,rx:&mpsc::Receiver<io::Result<Frame<Request>>>,lab:&mut Option<dashboard::Dashboard>,model:&mut Option<model_lab::Lab>,repository:&Option<repository_review::View>,live:&mut Option<repository_live::Lab>,real_source:&Option<real_source_review::View>,patch:&mut Option<patch_dashboard::Lab>)->io::Result<()>{
    let scope=initial_scope(db,lab,model,repository,live,real_source,patch);
    let mut gate=SecGate::new(&session.id,scope,path.parent(),Instant::now());
    write_frame(output,&session.frame(0,Reply::Ready{}))?;
    let stop_dir=path.parent().ok_or_else(invalid)?.join("development-runs");
    let mut marker_handled=false;
    loop{
        if !marker_handled && crate::development::stop_marker_present(&stop_dir) {
            gate.revoke();
            marker_handled=matches!(dispatch(path,db,Request::StopIncident{incident:crate::development::marker_id(&stop_dir)},lab,model,repository,live,real_source,patch),Reply::Supervisor{..});
        }
        // Give an incoming stop request priority over periodic reconciliation.
        let frame=match rx.recv_timeout(Duration::from_millis(50)){
            Ok(Ok(frame))=>frame,
            Ok(Err(e)) if e.kind()==io::ErrorKind::UnexpectedEof=>return Ok(()),
            Ok(Err(e))=>return Err(e),
            Err(mpsc::RecvTimeoutError::Disconnected)=>return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout)=>{if let Some(l)=lab.as_mut(){l.poll()}if let Some(m)=model.as_mut(){m.poll()}if let Some(l)=live.as_mut(){l.poll()}if let Some(p)=patch.as_mut(){p.poll()}continue}
        };
        let (sequence,request)=session.accept(frame)?;
        if !matches!(&request,Request::Stop{}|Request::StopIncident{..}){if let Some(l)=lab.as_mut(){l.poll()}if let Some(m)=model.as_mut(){m.poll()}if let Some(l)=live.as_mut(){l.poll()}if let Some(p)=patch.as_mut(){p.poll()}}
        let reply=dispatch_guarded(path,db,request,&mut gate,&session.id,lab,model,repository,live,real_source,patch);
        write_frame(output,&session.frame(sequence,reply))?;
    }
}
#[cfg(test)]
fn serve_session(path:&Path,db:&mut Connection,mut session:Session,input:&mut impl Read,output:&mut impl Write)->io::Result<()>{
    let mut gate=SecGate::new(&session.id,None,None,Instant::now());
    write_frame(output,&session.frame(0,Reply::Ready{}))?;
    loop{
        let frame:Frame<Request>=match read_frame(input){
            Ok(v)=>v,Err(e) if e.kind()==io::ErrorKind::UnexpectedEof=>return Ok(()),Err(e)=>return Err(e)
        };
        let (sequence,request)=session.accept(frame)?;
        let reply=dispatch_guarded(path,db,request,&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&None,&mut None);
        write_frame(output,&session.frame(sequence,reply))?;
    }
}
pub(crate) struct Client {
    child:Child,
    tx:Option<mpsc::SyncSender<Request>>,
    rx:mpsc::Receiver<io::Result<Reply>>,
    broken:bool,
}
fn pump(mut input:ChildStdin,mut output:ChildStdout,requests:mpsc::Receiver<Request>,replies:mpsc::Sender<io::Result<Reply>>){
    let mut session=Session::new();
    let hello=write_frame(&mut input,&session.hello()).and_then(|_|{
        let frame:Frame<Reply>=read_frame(&mut output)?;
        session.check(&frame,0)?;
        if !matches!(&frame.payload,Reply::Ready{}|Reply::StartupFailed{..}){return Err(invalid())}
        Ok(frame.payload)
    });
    let good=hello.is_ok();
    if replies.send(hello).is_err()||!good{return}
    while let Ok(request)=requests.recv(){
        let reply=(||{
            let sequence=session.allocate()?;
            write_frame(&mut input,&session.frame(sequence,request))?;
            let frame:Frame<Reply>=read_frame(&mut output)?;
            session.check(&frame,sequence)?;
            if matches!(&frame.payload,Reply::Ready{}){return Err(invalid())}
            Ok(frame.payload)
        })();
        let good=reply.is_ok();
        if replies.send(reply).is_err()||!good{return}
    }
}
impl Client {
    pub(crate) fn start(path:&Path)->Result<Self,StartupFailure>{
        validate_path(path).map_err(|_|StartupFailure::DataPathRejected)?;
        let mut cmd=crate::background_command(std::env::current_exe().map_err(|_|StartupFailure::ProcessLaunchFailed)?);
        cmd.arg("--synthetic-controller").arg(path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        security11a::restrict_environment(&mut cmd).map_err(|_|StartupFailure::EnvironmentRejected)?;
        let mut child=cmd.spawn().map_err(|_|StartupFailure::ProcessLaunchFailed)?;
        let (Some(input),Some(output))=(child.stdin.take(),child.stdout.take()) else {
            let _=child.kill();let _=child.wait();return Err(StartupFailure::PipeSetupFailed)
        };
        let (tx,requests)=mpsc::sync_channel(1);
        let (replies,rx)=mpsc::channel();
        thread::spawn(move||pump(input,output,requests,replies));
        let mut client=Self{child,tx:Some(tx),rx,broken:false};
        match client.rx.recv_timeout(DEADLINE){
            Ok(Ok(Reply::Ready{}))=>Ok(client),
            Ok(Ok(Reply::StartupFailed{code}))=>{client.stop();Err(code)},
            Err(mpsc::RecvTimeoutError::Timeout)=>{client.stop();Err(StartupFailure::HandshakeTimeout)},
            _=>{client.stop();Err(StartupFailure::HandshakeFailed)},
        }
    }
    fn receive(&mut self)->io::Result<Reply>{
        match self.rx.recv_timeout(DEADLINE){Ok(Ok(v))=>Ok(v),_=>{self.stop();Err(failed())}}
    }
    pub(crate) fn call(&mut self,request:Request)->io::Result<Reply>{
        if self.broken{return Err(failed())}
        if self.tx.as_ref().ok_or_else(failed)?.try_send(request).is_err(){self.stop();return Err(failed())}
        self.receive()
    }
    fn stop(&mut self){
        self.broken=true;self.tx.take();let _=self.child.kill();let _=self.child.wait();
    }
}
impl Drop for Client {
    fn drop(&mut self){
        // Clean UI close requests EOF so the controller can stop and journal
        // the lab. A crashed UI or hard-killed controller still closes pipes.
        self.tx.take();
        let until=Instant::now()+Duration::from_secs(4);
        while Instant::now()<until{
            match self.child.try_wait(){Ok(Some(_))=>return,Ok(None)=>thread::sleep(Duration::from_millis(25)),Err(_)=>break}
        }
        self.stop();
    }
}

#[cfg(test)]
pub(crate) fn phase11d_measure_poll(db:&mut Connection)->serde_json::Value {
    // Actual framed session parser/dispatcher, in memory; not Windows IPC latency.
    fn measure(db:&mut Connection,batch:bool)->(usize,usize,usize,Vec<u64>) {
        let mut all_requests=0;let mut all_replies=0;let mut all_bytes=0;let mut times=Vec::new();
        for _ in 0..100 {
            let client=Session::new();let server=Session::from_hello(client.hello()).unwrap();
            let requests=if batch{vec![Request::DashboardSnapshot{}]}else{vec![Request::DashboardStatus{},Request::ModelStatus{},Request::RepositoryStatus{},Request::RepositoryLiveStatus{},Request::RealSourceStatus{},Request::PatchStatus{}]};
            let count=requests.len();let mut wire=Vec::new();
            for (i,request) in requests.into_iter().enumerate(){write_frame(&mut wire,&client.frame((i+1) as u64,request)).unwrap();}
            let start=Instant::now();let mut output=Vec::new();serve_session(Path::new("unused"),db,server,&mut wire.as_slice(),&mut output).unwrap();
            times.push(start.elapsed().as_micros() as u64);
            let mut input=output.as_slice();let ready=read_frame::<Frame<Reply>>(&mut input).unwrap();assert!(matches!(ready.payload,Reply::Ready{}));
            let ready_bytes=output.len()-input.len();all_bytes+=wire.len()+output.len()-ready_bytes;
            for i in 1..=count {let f=read_frame::<Frame<Reply>>(&mut input).unwrap();client.check(&f,i as u64).unwrap();
                if batch {assert!(matches!(f.payload,Reply::Snapshot{snapshot} if snapshot.supervisor.stop_latched&&!snapshot.supervisor.dispatch_allowed&&snapshot.dashboard_available&&snapshot.dashboard.is_none()&&snapshot.model.is_none()&&snapshot.repository.is_none()&&snapshot.live.is_none()&&snapshot.real_source.is_none()&&snapshot.patch.is_none()));}
                else {assert!(match (i,f.payload){(1,Reply::Dashboard{view:None})|(2,Reply::Model{view:None})|(3,Reply::Repository{view:None})|(4,Reply::RepositoryLive{view:None})|(5,Reply::RealSource{view:None})|(6,Reply::Patch{view:None})=>true,_=>false});}
                all_replies+=1;
            }
            assert!(input.is_empty());all_requests+=count;
        }
        (all_requests,all_replies,all_bytes,times)
    }
    let (br,bp,bb,bt)=measure(db,false);let (ar,ap,ab,at)=measure(db,true);
    assert_eq!((br,bp,ar,ap),(600,600,100,100));assert!(ab<bb);
    serde_json::json!({"cycles":100,"baseline_requests":br,"baseline_replies":bp,"batch_requests":ar,"batch_replies":ap,"baseline_bytes":bb,"batch_bytes":ab,"baseline_us":bt,"batch_us":at})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn phase11e_handshake_rejects_non_rfc_variant(){
        let valid="12345678-1234-4234-8234-123456789abc";
        assert!(Session::from_hello(Hello{protocol:PROTOCOL,session:valid.into()}).is_ok());
        for bad in ["12345678-1234-4234-0234-123456789abc","12345678-1234-4234-c234-123456789abc","12345678-1234-4234-e234-123456789abc"]{
            assert!(Session::from_hello(Hello{protocol:PROTOCOL,session:bad.into()}).is_err());
        }
    }
    #[test]fn startup_failure_frame_is_strict_and_sanitized(){
        let value=serde_json::json!({"result":"startup_failed","code":"recovery_validation_failed"});
        let reply:Reply=serde_json::from_value(value.clone()).unwrap();
        assert!(matches!(reply,Reply::StartupFailed{code:StartupFailure::RecoveryValidationFailed}));
        assert_eq!(serde_json::to_value(Reply::StartupFailed{code:StartupFailure::RecoveryValidationFailed}).unwrap(),value);
        let mut extra=value;extra["detail"]=serde_json::json!("C:\\private\\database.sqlite");
        assert!(serde_json::from_value::<Reply>(extra).is_err());
        for code in [StartupFailure::DataDirectoryUnavailable,StartupFailure::DataPathRejected,StartupFailure::EnvironmentRejected,
            StartupFailure::ProcessLaunchFailed,StartupFailure::PipeSetupFailed,StartupFailure::HandshakeFailed,
            StartupFailure::HandshakeTimeout,StartupFailure::ControllerBusy,StartupFailure::DatabaseOpenFailed,
            StartupFailure::DatabaseInitializationFailed,StartupFailure::RecoveryValidationFailed,
            StartupFailure::StartupConfigurationRejected,StartupFailure::ReviewInitializationFailed,
            StartupFailure::DashboardInitializationFailed,StartupFailure::ModelInitializationFailed]{
            let message=code.message();assert!(!message.is_empty()&&!message.contains('\\')&&!message.contains(':'));
        }
    }
    #[test]fn debug_data_directory_is_not_the_installed_directory(){
        if cfg!(debug_assertions){assert_eq!(APP_DATA_DIR,"dakzo-development-data-v1");}
        assert_ne!("dakzo-development-data-v1","com.dakzo.foundationpreview");
    }
    #[test]fn release_data_directory_matches_the_installed_identifier(){
        assert_eq!(release_app_data_dir(),"com.dakzo.autonomous");
        assert_ne!(release_app_data_dir(),"com.dakzo.foundationpreview");
    }
    #[test]fn phase11e_sqlite_sidecars_reject_nonfiles(){
        let root=std::env::temp_dir().join(format!("dakzo-11e-sidecars-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&root).unwrap();
        let path=root.join("synthetic-preview.sqlite");let lock=path.with_extension("controller-lock.sqlite");
        assert!(validate_sqlite_files(&path).is_ok());
        for base in [&path,&lock]{for suffix in ["","-wal","-shm","-journal"]{
            let mut name=base.as_os_str().to_os_string();name.push(suffix);let entry=std::path::PathBuf::from(name);
            std::fs::create_dir(&entry).unwrap();assert!(validate_sqlite_files(&path).is_err());std::fs::remove_dir(&entry).unwrap();
            std::fs::write(&entry,b"fixed test marker").unwrap();assert!(validate_sqlite_files(&path).is_ok());std::fs::remove_file(&entry).unwrap();
        }}
        std::fs::remove_dir(root).unwrap();
    }
    #[test]fn phase11d_snapshot_strict_and_read_only(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        assert!(effect_call(&Request::DashboardSnapshot{}).is_none());
        for field in ["path","action","approval","run_id","generation","command","extra"]{
            let mut v=serde_json::json!({"op":"dashboard_snapshot"});v[field]=serde_json::json!("x");assert!(serde_json::from_value::<Request>(v).is_err());
        }
        let before:i64=db.query_row("SELECT total_changes()",[],|r|r.get(0)).unwrap();let m=phase11d_measure_poll(&mut db);assert_eq!(m["batch_requests"],100);assert_eq!(db.query_row("SELECT total_changes()",[],|r|r.get::<_,i64>(0)).unwrap(),before);
        assert!(list(&db).unwrap().is_empty());assert_eq!(supervisor::status(&db).unwrap().stop_generation,0);
    }
    #[test]fn phase11d_snapshot_matches_legacy_review(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let session=Session::new();let mut gate=SecGate::new(&session.id,None,None,Instant::now());
        let review=Some(real_source_review::View{run_id:uuid::Uuid::new_v4().simple().to_string(),status:"UNCERTAIN".into(),review_only:true,evidence_sha256:None,summary:None,error:Some("REAL_SOURCE_EVIDENCE_REJECTED".into())});
        let legacy=dispatch_guarded(Path::new("unused"),&mut db,Request::RealSourceStatus{},&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&review,&mut None);
        let batch=dispatch_guarded(Path::new("unused"),&mut db,Request::DashboardSnapshot{},&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&review,&mut None);
        let Reply::Snapshot{snapshot}=batch else {panic!("snapshot missing")};
        assert_eq!(serde_json::to_value(legacy).unwrap()["view"],serde_json::to_value(&snapshot.real_source).unwrap());
        assert!(snapshot.supervisor.stop_latched&&snapshot.dashboard_available&&snapshot.dashboard.is_none());
        let stopped=dispatch_guarded(Path::new("unused"),&mut db,Request::Stop{},&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&review,&mut None);
        assert!(matches!(stopped,Reply::Supervisor{status} if status.stop_generation==1&&status.stop_latched));
        let batch=dispatch_guarded(Path::new("unused"),&mut db,Request::DashboardSnapshot{},&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&review,&mut None);
        assert!(matches!(batch,Reply::Snapshot{snapshot} if snapshot.supervisor.stop_generation==1&&snapshot.supervisor.stop_latched));
    }
    #[test]fn phase11d_snapshot_closes_authority_and_bounds_frame(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let snapshot=Snapshot{supervisor:supervisor::status(&db).unwrap(),dashboard_available:true,
            dashboard:Some(dashboard::View{run_id:"fixed".into(),mode:"count".into(),review_only:false,can_start:true,task_id:None,task_state:"BLOCKED".into(),operation_state:None,worker_state:"IDLE".into(),host_pid:None,worker_pid:None,stop_latched:true,stop_generation:0,active_leases:0,unresolved_operations:0,termination_confirmed:false,stop_confirmed:false,stop_latency_ms:None,termination_reason:None,file_count:None,evidence_sha256:None,evidence_verified:false,error:None}),
            model:Some(model_lab::View{run_id:"fixed".into(),model:"fixed".into(),model_digest:"fixed".into(),mode:"fixed".into(),review_only:false,can_start:true,status:"READY".into(),phase:"IDLE".into(),current_case:0,total_cases:4,completed_cases:0,passed_cases:0,elapsed_ms:0,case_budget_seconds:1,run_budget_seconds:1,server_version:None,model_info:None,cases:Vec::new(),cancellation_requested:false,cancelled_while_waiting_for_generation:false,client_request_ended:false,provider_compute_stopped_verified:false,evidence_verified:false,evidence_sha256:None,error:None}),
            repository:None,real_source:None,
            live:Some(repository_live::View{run_id:"fixed".into(),source_run_id:"fixed".into(),prior_run_id:"fixed".into(),model:"fixed".into(),model_digest:"fixed".into(),review_only:false,can_start:true,status:"READY".into(),phase:"IDLE".into(),requests_sent:0,total_requests:1,elapsed_ms:0,run_seconds:1,request_seconds:1,context_tokens:1,output_tokens:1,ai_status:None,ai_checks:None,deterministic_checks:None,risk_result:None,recommendations:Vec::new(),cancellation_requested:false,cancelled_in_flight:false,client_request_ended:false,provider_compute_stopped_verified:false,source_snapshot_unchanged:None,evidence_sha256:None,evidence_verified:false,error:None}),
            patch:Some(patch_dashboard::View{run_id:"fixed".into(),status:"READY".into(),review_only:false,authorization_closed:false,can_apply:true,can_validate:true,can_rollback:true,summary:None,error:None})};
        let session=Session::new();let gate=SecGate::new(&session.id,None,None,Instant::now());
        let reply=restrict_view(bounded_snapshot(snapshot),&gate,&db);
        let Reply::Snapshot{snapshot:mut closed}=reply else {panic!("snapshot missing")};
        assert!(!closed.dashboard.as_ref().unwrap().can_start&&!closed.model.as_ref().unwrap().can_start&&!closed.live.as_ref().unwrap().can_start);
        let p=closed.patch.as_ref().unwrap();assert!(p.authorization_closed&&!p.can_apply&&!p.can_validate&&!p.can_rollback);
        closed.patch.as_mut().unwrap().error=Some("x".repeat(MAX_FRAME));assert!(matches!(bounded_snapshot(closed),Reply::Rejected{}));
    }
    #[test]fn round_trip(){let mut bytes=Vec::new();write_frame(&mut bytes,&Request::List{}).unwrap();assert!(matches!(read_frame::<Request>(&mut bytes.as_slice()).unwrap(),Request::List{}));}
    #[test]fn oversized(){assert!(read_frame::<Request>(&mut ((MAX_FRAME+1) as u32).to_le_bytes().as_slice()).is_err());}
    #[test]fn dashboard_not_armed_by_ipc(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::DashboardStart{run_id:uuid::Uuid::new_v4().simple().to_string(),generation:0},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Rejected{}));
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::DashboardStatus{},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Dashboard{view:None}));
        assert!(supervisor::status(&db).unwrap().stop_latched);assert!(list(&db).unwrap().is_empty());
        assert!(serde_json::from_str::<Request>(r#"{"op":"dashboard_start","run_id":"x","generation":0,"command":"cmd.exe"}"#).is_err());
    }
    #[test]fn model_not_armed_by_ipc_and_no_arbitrary_prompt(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::ModelStart{run_id:uuid::Uuid::new_v4().simple().to_string(),generation:0},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Rejected{}));
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::ModelStatus{},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Model{view:None}));
        assert!(supervisor::status(&db).unwrap().stop_latched&&list(&db).unwrap().is_empty());
        for field in ["prompt","url","model","command","path"]{
            let mut obj=serde_json::json!({"op":"model_start","run_id":"x","generation":0});
            obj[field]=serde_json::json!("untrusted");
            assert!(serde_json::from_value::<Request>(obj).is_err());
        }
    }
    #[test]fn repository_status_has_no_activation_or_arbitrary_input(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::RepositoryStatus{},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Repository{view:None}));
        for extra in ["path","run_id","prompt","command","model"]{
            let mut v=serde_json::json!({"op":"repository_status"});v[extra]=serde_json::json!("untrusted");
            assert!(serde_json::from_value::<Request>(v).is_err());
        }
        assert!(serde_json::from_str::<Request>(r#"{"op":"repository_start","run_id":"x"}"#).is_err());
        assert!(supervisor::status(&db).unwrap().stop_latched);
        assert!(list(&db).unwrap().is_empty());
    }
    #[test]fn empty_variants_reject_extra_fields_and_keep_wire_shape(){
        // Internally tagged unit variants can ignore additional map fields
        // even with deny_unknown_fields. Empty struct variants are strict.
        for op in ["dashboard_snapshot","list","status","stop","integration_history","dashboard_status","model_status","repository_status","repository_live_status","real_source_status","patch_status"]{
            let valid=serde_json::json!({"op":op});
            let request:Request=serde_json::from_value(valid.clone()).unwrap();
            assert_eq!(serde_json::to_value(&request).unwrap(),valid);
            assert!(serde_json::from_str::<Request>(&valid.to_string()).is_ok());
            for extra in ["path","run_id","prompt","command","model","generation"]{
                let mut bad=valid.clone();
                bad[extra]=serde_json::json!("untrusted");
                assert!(serde_json::from_value::<Request>(bad.clone()).is_err(),"{op} accepted {extra}");
                assert!(serde_json::from_str::<Request>(&bad.to_string()).is_err(),"{op} accepted {extra} on wire");
            }
        }
        for result in ["ready","rejected"]{
            let valid=serde_json::json!({"result":result});
            let reply:Reply=serde_json::from_value(valid.clone()).unwrap();
            assert_eq!(serde_json::to_value(&reply).unwrap(),valid);
            let mut bad=valid;bad["unexpected"]=serde_json::json!(true);
            assert!(serde_json::from_value::<Reply>(bad.clone()).is_err());
            assert!(serde_json::from_str::<Reply>(&bad.to_string()).is_err());
        }
    }
    #[test]fn repository_live_not_armed_by_ipc_and_strict_input(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let run_id=uuid::Uuid::new_v4().simple().to_string();
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::RepositoryLiveStart{run_id:run_id.clone(),generation:0},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Rejected{}));
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::RepositoryLiveStatus{},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::RepositoryLive{view:None}));
        for extra in ["path","prompt","command","model","source_run_id","mode"]{
            let mut v=serde_json::json!({"op":"repository_live_start","run_id":run_id,"generation":0});
            v[extra]=serde_json::json!("untrusted");assert!(serde_json::from_value::<Request>(v).is_err());
        }
        assert!(supervisor::status(&db).unwrap().stop_latched);assert!(list(&db).unwrap().is_empty());
    }
    #[test]fn real_source_review_status_only_and_no_activation_by_ipc(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::RealSourceStatus{},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::RealSource{view:None}));
        for op in ["real_source_start","real_source_apply","real_source_open","real_source_scan"]{
            assert!(serde_json::from_value::<Request>(serde_json::json!({"op":op})).is_err());
        }
        for field in ["path","run_id","prompt","command","generation","source"]{
            let mut v=serde_json::json!({"op":"real_source_status"});v[field]=serde_json::json!("untrusted");
            assert!(serde_json::from_value::<Request>(v).is_err());
        }
        let v=real_source_review::View{run_id:uuid::Uuid::new_v4().simple().to_string(),
            status:"UNCERTAIN".into(),review_only:true,evidence_sha256:None,summary:None,error:Some("REAL_SOURCE_EVIDENCE_REJECTED".into())};
        let view=Some(v.clone());
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::RealSourceStatus{},&mut None,&mut None,&None,&mut None,&view,&mut None),Reply::RealSource{view:Some(r)} if r==v));
        assert!(supervisor::status(&db).unwrap().stop_latched&&list(&db).unwrap().is_empty());
    }
    #[test]fn patch_actions_require_owner_armed_session_and_strict_inputs(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::PatchStatus{},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Patch{view:None}));
        for action in [patch_dashboard::Action::Apply,patch_dashboard::Action::Validate,patch_dashboard::Action::Rollback]{
            assert!(matches!(dispatch(Path::new("unused"),&mut db,Request::PatchAction{run_id:uuid::Uuid::new_v4().simple().to_string(),
                approval_sha256:"a".repeat(64),generation:0,action},&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Rejected{}));
        }
        let valid=serde_json::json!({"op":"patch_action","run_id":"x","approval_sha256":"x","generation":0,"action":"apply"});
        assert!(serde_json::from_value::<Request>(valid.clone()).is_ok());
        for field in ["path","command","python","code","diff","target"]{
            let mut v=valid.clone();v[field]=serde_json::json!("untrusted");assert!(serde_json::from_value::<Request>(v).is_err());
        }
        let mut v=valid;v["action"]=serde_json::json!("execute");assert!(serde_json::from_value::<Request>(v).is_err());
        assert!(supervisor::status(&db).unwrap().stop_latched&&list(&db).unwrap().is_empty());
    }
    #[test]fn phase11a_wire_effects_denied_without_grant_stop_and_read_available(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let client=Session::new();let server=Session::from_hello(client.hello()).unwrap();
        let run=uuid::Uuid::new_v4().simple().to_string();let mut wire=Vec::new();
        let mut requests=vec![Request::DashboardStart{run_id:run.clone(),generation:0},Request::ModelStart{run_id:run.clone(),generation:0},Request::RepositoryLiveStart{run_id:run.clone(),generation:0}];
        for action in [patch_dashboard::Action::Apply,patch_dashboard::Action::Validate,patch_dashboard::Action::Rollback]{requests.push(Request::PatchAction{run_id:run.clone(),generation:0,approval_sha256:"a".repeat(64),action});}
        requests.push(Request::Stop{});requests.push(Request::List{});
        for (i,request) in requests.into_iter().enumerate(){write_frame(&mut wire,&client.frame((i+1) as u64,request)).unwrap();}
        let mut output=Vec::new();serve_session(Path::new("unused"),&mut db,server,&mut wire.as_slice(),&mut output).unwrap();let mut input=output.as_slice();
        assert!(matches!(read_frame::<Frame<Reply>>(&mut input).unwrap().payload,Reply::Ready{}));
        for i in 1..=6{let f=read_frame::<Frame<Reply>>(&mut input).unwrap();client.check(&f,i).unwrap();assert!(matches!(f.payload,Reply::Rejected{}));}
        assert!(matches!(read_frame::<Frame<Reply>>(&mut input).unwrap().payload,Reply::Supervisor{..}));
        assert!(matches!(read_frame::<Frame<Reply>>(&mut input).unwrap().payload,Reply::Tasks{tasks} if tasks.is_empty()));assert!(input.is_empty());
        let status=supervisor::status(&db).unwrap();assert!(status.stop_latched&&!status.dispatch_allowed);assert_eq!(status.stop_generation,1);
    }
    #[test]
    fn independent_stop_marker_denies_broker_submission() {
        let root=std::env::temp_dir().join(format!("dakzo-stop-{}",uuid::Uuid::new_v4()));
        let dir=root.join("development-runs");
        std::fs::create_dir_all(&dir).unwrap();
        let marker=dir.join("emergency-stop.latch");
        std::fs::File::create_new(&marker).unwrap();
        let mut db=Connection::open_in_memory().unwrap();
        init(&mut db).unwrap();
        let session=Session::new();
        let mut gate=SecGate::new(&session.id,None,None,Instant::now());
        let reply=dispatch_guarded(&root.join("synthetic-preview.sqlite"),&mut db,Request::Submit{key:uuid::Uuid::new_v4().to_string()},&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&None,&mut None);
        assert!(matches!(reply,Reply::Rejected{}));
        assert!(list(&db).unwrap().is_empty());
        std::fs::remove_file(marker).unwrap();
        std::fs::remove_dir(dir).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]fn phase11a_stop_not_dependent_on_audit_or_grant(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();let session=Session::new();
        let mut gate=SecGate::new(&session.id,None,None,Instant::now());gate.revoke();
        assert!(matches!(dispatch_guarded(Path::new("unused"),&mut db,Request::Stop{},&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Supervisor{..}));
        assert_eq!(supervisor::status(&db).unwrap().stop_generation,1);
    }
    #[test]fn phase11a_blocked_metadata_stays_blocked_under_new_dispatcher(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();let session=Session::new();let mut gate=SecGate::new(&session.id,None,None,Instant::now());
        assert!(matches!(dispatch_guarded(Path::new("unused"),&mut db,Request::Submit{key:uuid::Uuid::new_v4().to_string()},&mut gate,&session.id,&mut None,&mut None,&None,&mut None,&None,&mut None),Reply::Submitted{..}));
        let tasks=list(&db).unwrap();assert_eq!(tasks.len(),1);assert_eq!(tasks[0].state,"BLOCKED");assert!(!supervisor::status(&db).unwrap().dispatch_allowed);
    }
    #[test]fn unknown_command(){assert!(serde_json::from_str::<Request>(r#"{"op":"execute"}"#).is_err());}
    #[test]fn extra_field(){assert!(serde_json::from_str::<Request>(r#"{"op":"submit","key":"x","path":"C:/"}"#).is_err());}
    #[test]fn truncated(){
        assert_eq!(read_frame::<Request>(&mut [4,0,0,0,123].as_slice()).unwrap_err().kind(),io::ErrorKind::InvalidData);
        assert_eq!(read_frame::<Request>(&mut [4].as_slice()).unwrap_err().kind(),io::ErrorKind::InvalidData);
        assert_eq!(read_frame::<Request>(&mut [].as_slice()).unwrap_err().kind(),io::ErrorKind::UnexpectedEof);
    }
    #[test]fn handshake_rejects_wrong_version_and_bad_session(){
        let s=Session::new();
        assert!(Session::from_hello(Hello{protocol:PROTOCOL+1,session:s.id.clone()}).is_err());
        assert!(Session::from_hello(Hello{protocol:PROTOCOL,session:"invalid".into()}).is_err());
        assert!(Session::from_hello(s.hello()).is_ok());
    }
    #[test]fn session_rejects_replay_skip_and_foreign_session(){
        let mut s=Session::new();let foreign=Session::new();
        assert!(s.accept(foreign.frame(1,Request::Stop{})).is_err());
        let skip=s.frame(2,Request::Stop{});assert!(s.accept(skip).is_err());
        let first=s.frame(1,Request::List{});assert!(s.accept(first).is_ok());
        let replay=s.frame(1,Request::Stop{});assert!(s.accept(replay).is_err());
        let mut wrong=s.frame(2,Request::Stop{});wrong.protocol+=1;assert!(s.accept(wrong).is_err());
        let next=s.frame(2,Request::Status{});assert!(s.accept(next).is_ok());
    }
    #[test]fn reply_must_match_request(){
        let s=Session::new();let foreign=Session::new();
        assert!(s.check(&s.frame(1,Reply::Rejected{}),1).is_ok());
        assert!(s.check(&s.frame(1,Reply::Rejected{}),2).is_err());
        assert!(s.check(&foreign.frame(1,Reply::Rejected{}),1).is_err());
    }
    #[test]fn replay_cannot_repeat_stop_in_server(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let client=Session::new();let server=Session::from_hello(client.hello()).unwrap();
        let mut wire=Vec::new();
        write_frame(&mut wire,&client.frame(1,Request::Stop{})).unwrap();
        write_frame(&mut wire,&client.frame(1,Request::Stop{})).unwrap();
        let mut out=Vec::new();
        assert!(serve_session(Path::new("unused"),&mut db,server,&mut wire.as_slice(),&mut out).is_err());
        let mut reader=out.as_slice();
        let ready:Frame<Reply>=read_frame(&mut reader).unwrap();
        client.check(&ready,0).unwrap();assert!(matches!(ready.payload,Reply::Ready{}));
        let stopped:Frame<Reply>=read_frame(&mut reader).unwrap();
        client.check(&stopped,1).unwrap();assert!(matches!(stopped.payload,Reply::Supervisor{..}));
        assert!(reader.is_empty());
        assert_eq!(supervisor::status(&db).unwrap().stop_generation,1);
    }
    #[test]fn server_rejects_foreign_submit_without_mutation(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let server=Session::new();let foreign=Session::new();let mut wire=Vec::new();
        write_frame(&mut wire,&foreign.frame(1,Request::Submit{key:uuid::Uuid::new_v4().to_string()})).unwrap();
        assert!(serve_session(Path::new("unused"),&mut db,server,&mut wire.as_slice(),&mut Vec::new()).is_err());
        assert!(list(&db).unwrap().is_empty());
    }
}
