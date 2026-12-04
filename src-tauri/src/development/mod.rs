mod provider;
mod workspace;
mod isolation;
mod checkpoint;
mod intelligence;
mod sequential;
pub(crate) use provider::InstalledModel;

use serde::{Deserialize,Serialize};
use std::{fs,path::{Path,PathBuf},sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}},time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
use uuid::Uuid;

const AUTHORIZATION_TTL:Duration=Duration::from_secs(10*60);
const PROVIDER_REQUEST_TIMEOUT:Duration=Duration::from_secs(180);
const WORKFLOW_TIMEOUT:Duration=Duration::from_secs(10*60);

#[derive(Debug,Clone,Serialize)]
pub(crate) struct DevelopmentError{pub code:&'static str}
impl DevelopmentError{fn new(code:&'static str)->Self{Self{code}}}

#[derive(Debug,Clone,Serialize)]
pub(crate) struct Preparation{
    pub authorization_token:String,pub canonical_path:String,pub test_label:String,pub expires_unix_ms:u64,pub repository:intelligence::RepositorySummary
}

#[derive(Debug,Clone,Serialize)]
pub(crate) struct DevelopmentView{
    pub status:String,pub phase:String,pub progress:u8,pub project_path:Option<String>,pub run_id:Option<String>,
    pub recovery_of:Option<String>,pub workspace_path:Option<String>,pub objective:Option<String>,pub model:Option<String>,
    pub plan:Option<provider::PlanResponse>,pub changed_files:Vec<String>,pub test_attempts:u8,pub logs:Vec<String>,
    pub report:Option<String>,pub error:Option<String>,pub baseline_checkpoint:Option<String>,pub candidate_checkpoint:Option<String>,
    pub rollback_available:bool,pub diff:Option<String>,pub evidence:Option<CompletionEvidence>,pub repository:Option<intelligence::RepositorySummary>,
    pub context:Option<intelligence::ContextSelection>,pub current_task:Option<String>,pub task_index:usize,pub task_total:usize
}
impl Default for DevelopmentView{
    fn default()->Self{Self{status:"IDLE".into(),phase:"Awaiting project authorization".into(),progress:0,project_path:None,
        run_id:None,recovery_of:None,workspace_path:None,objective:None,model:None,plan:None,changed_files:Vec::new(),
        test_attempts:0,logs:Vec::new(),report:None,error:None,baseline_checkpoint:None,candidate_checkpoint:None,rollback_available:false,diff:None,evidence:None,repository:None,context:None,current_task:None,task_index:0,task_total:0}}
}

#[derive(Debug,Clone,Serialize)]
pub(crate) struct CompletionEvidence{
    pub baseline:workspace::TestEvidence,pub candidate:workspace::TestEvidence,
    pub baseline_isolation:isolation::IsolationEvidence,pub candidate_isolation:isolation::IsolationEvidence,
    pub tests_immutable:bool,pub source_manifest_verified:bool,pub baseline_checkpoint:String,pub candidate_checkpoint:String,
    pub diff_sha256:String,pub rollback_verified:bool
}

#[derive(Clone)]
struct Authorization{token:String,canonical_path:String,test:workspace::TestSpec,source_manifest_sha256:String,repository:intelligence::RepositorySummary,expires_unix_ms:u64}
struct State{authorization:Option<Authorization>,view:DevelopmentView,active_cancel:Option<Arc<AtomicBool>>,active_run:Option<String>}

#[derive(Serialize,Deserialize)]#[serde(deny_unknown_fields)]
struct ActiveRun{schema:u32,run_id:String,project_path:String,workspace_path:String,objective:String,model:String,recovery_of:Option<String>}

type ProviderFn=Arc<dyn Fn(&str,&str,&AtomicBool)->Result<provider::Generation,&'static str>+Send+Sync>;
#[cfg(test)]type TestProviderFn=Arc<dyn Fn(&str,&str,&AtomicBool)->Result<String,&'static str>+Send+Sync>;
type VerifierFn=Arc<dyn Fn(&Path,&Path,&workspace::TestSpec,&Path,&Arc<AtomicBool>,Duration,u8)->Result<workspace::TestResult,workspace::WorkspaceError>+Send+Sync>;
type IsolationRunnerFn=Arc<dyn Fn(&Path,&Path,&isolation::Staged,&[workspace::TestFile],&Path,&Arc<AtomicBool>,Duration,u8)->Result<workspace::TestResult,workspace::WorkspaceError>+Send+Sync>;
type IsolationStageFn=Arc<dyn Fn(&Path,&AtomicBool)->Result<isolation::Staged,workspace::WorkspaceError>+Send+Sync>;

#[derive(Debug,Clone,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StartRequest{pub api_version:u32,pub authorization_token:String,pub objective:String,pub model:String}

pub(crate) struct DevelopmentController{base_dir:PathBuf,state:Arc<Mutex<State>>}
impl DevelopmentController{
    pub(crate) fn new(base_dir:PathBuf)->Self{
        let view=reconcile_interrupted(&base_dir).unwrap_or_default();
        Self{base_dir,state:Arc::new(Mutex::new(State{authorization:None,view,active_cancel:None,active_run:None}))}
    }
    pub(crate) fn prepare(&self,project_path:String)->Result<Preparation,DevelopmentError>{
        if project_path.len()>1024||project_path.trim()!=project_path{return Err(DevelopmentError::new("PROJECT_PATH_REJECTED"))}
        if self.state.lock().map_err(|_|DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?.active_cancel.is_some(){return Err(DevelopmentError::new("DEVELOPMENT_ALREADY_RUNNING"))}
        let inspection=workspace::inspect_project(std::path::Path::new(&project_path)).map_err(|e|DevelopmentError::new(e.code()))?;
        let expires_unix_ms=SystemTime::now().checked_add(AUTHORIZATION_TTL).and_then(|t|t.duration_since(UNIX_EPOCH).ok())
            .map(|d|d.as_millis() as u64).ok_or_else(||DevelopmentError::new("CLOCK_UNAVAILABLE"))?;
        let token=Uuid::new_v4().to_string();
        let prepared=Preparation{authorization_token:token.clone(),canonical_path:inspection.canonical_path.clone(),test_label:inspection.test.label.clone(),expires_unix_ms,repository:inspection.repository.clone()};
        let mut state=self.state.lock().map_err(|_|DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some(){return Err(DevelopmentError::new("DEVELOPMENT_ALREADY_RUNNING"))}
        state.authorization=Some(Authorization{token,canonical_path:inspection.canonical_path.clone(),test:inspection.test,source_manifest_sha256:inspection.source_manifest_sha256,repository:inspection.repository.clone(),expires_unix_ms});
        if state.view.error.as_deref()==Some("INTERRUPTED_RUN_RECOVERED"){
            state.view.status="FAILED".into();state.view.phase="Interrupted run retained; project prepared for fresh recovery".into();state.view.project_path=Some(inspection.canonical_path);
        }else{state.view=DevelopmentView{status:"READY".into(),phase:"Project prepared; explicit authorization required".into(),project_path:Some(inspection.canonical_path),repository:Some(inspection.repository),..DevelopmentView::default()};}
        Ok(prepared)
    }
    pub(crate) fn status(&self)->DevelopmentView{
        self.state.lock().map(|state|state.view.clone()).unwrap_or_else(|_|DevelopmentView{status:"FAILED".into(),phase:"State unavailable".into(),error:Some("DEVELOPMENT_STATE_UNAVAILABLE".into()),..DevelopmentView::default()})
    }
    pub(crate) fn models(&self)->Result<Vec<provider::InstalledModel>,DevelopmentError>{
        provider::discover_models(&AtomicBool::new(false)).map_err(DevelopmentError::new)
    }
    #[cfg(test)] fn authorization_matches(&self,token:&str,path:&str)->bool{
        let now=SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_millis() as u64).unwrap_or(u64::MAX);
        self.state.lock().ok().and_then(|state|state.authorization.clone()).is_some_and(|auth|auth.token==token&&auth.canonical_path==path&&now<=auth.expires_unix_ms)
    }
    fn launch(&self,request:StartRequest,recovery:bool,provider_fn:ProviderFn,verifier:VerifierFn)->Result<DevelopmentView,DevelopmentError>{
        if request.api_version!=1||request.objective.trim().len()<3||request.objective.len()>2_000||request.model.is_empty()||request.model.len()>64||
            !request.model.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b':'|b'-')){return Err(DevelopmentError::new("DEVELOPMENT_REQUEST_REJECTED"))}
        if self.base_dir.as_os_str().is_empty(){return Err(DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))}
        let now=SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_millis() as u64).unwrap_or(u64::MAX);
        let mut state=self.state.lock().map_err(|_|DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some(){return Err(DevelopmentError::new("DEVELOPMENT_ALREADY_RUNNING"))}
        if recovery&&!matches!(state.view.status.as_str(),"FAILED"|"CANCELLED"){return Err(DevelopmentError::new("RECOVERY_NOT_AVAILABLE"))}
        if !recovery&&state.view.status!="READY"{return Err(DevelopmentError::new("DEVELOPMENT_NOT_READY"))}
        let auth=state.authorization.clone().filter(|auth|auth.token==request.authorization_token&&now<=auth.expires_unix_ms).ok_or_else(||DevelopmentError::new("AUTHORIZATION_REJECTED"))?;
        let current=workspace::inspect_project(Path::new(&auth.canonical_path)).map_err(|e|DevelopmentError::new(e.code()))?;
        if current.test!=auth.test||current.source_manifest_sha256!=auth.source_manifest_sha256{return Err(DevelopmentError::new("AUTHORIZED_PROJECT_CHANGED"))}
        let run_id=Uuid::new_v4().to_string();let recovery_of=if recovery{state.view.run_id.clone()}else{None};let cancel=Arc::new(AtomicBool::new(false));
        let work=self.base_dir.join(&run_id).join("workspace");
        let starting=DevelopmentView{status:"COPYING".into(),phase:"Creating disposable workspace".into(),progress:5,project_path:Some(auth.canonical_path.clone()),
            run_id:Some(run_id.clone()),recovery_of:recovery_of.clone(),workspace_path:Some(work.to_string_lossy().into_owned()),objective:Some(request.objective.clone()),
            model:Some(request.model.clone()),plan:None,changed_files:Vec::new(),test_attempts:0,logs:vec![if recovery{"Recovery authorized; creating a fresh isolated workspace.".into()}else{"Execution authorized; creating an isolated workspace.".into()}],report:None,error:None,
            baseline_checkpoint:None,candidate_checkpoint:None,rollback_available:false,diff:None,evidence:None,repository:Some(auth.repository.clone()),context:None,current_task:None,task_index:0,task_total:0};
        let run_root=self.base_dir.join(&run_id);fs::create_dir_all(&run_root).map_err(|_|DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))?;
        let active=ActiveRun{schema:1,run_id:run_id.clone(),project_path:auth.canonical_path.clone(),workspace_path:work.to_string_lossy().into_owned(),objective:request.objective.clone(),model:request.model.clone(),recovery_of:recovery_of.clone()};
        let active_bytes=serde_json::to_vec_pretty(&active).map_err(|_|DevelopmentError::new("STATE_PERSIST_FAILED"))?;
        fs::OpenOptions::new().create_new(true).write(true).open(run_root.join("active-run.json")).and_then(|mut file|{use std::io::Write;file.write_all(&active_bytes)?;file.sync_all()}).map_err(|_|DevelopmentError::new("STATE_PERSIST_FAILED"))?;
        state.active_cancel=Some(cancel.clone());state.active_run=Some(run_id.clone());state.view=starting.clone();drop(state);
        let shared=self.state.clone();let source=PathBuf::from(auth.canonical_path);let runs=self.base_dir.clone();let objective=request.objective;let model=request.model;let test=auth.test;let source_manifest_sha256=auth.source_manifest_sha256;
        let thread_run_id=run_id.clone();
        let spawn=std::thread::Builder::new().name("dakzo-development-worker".into()).spawn(move||{
            let update_shared=shared.clone();let update_run=thread_run_id.clone();let provider_cancel=cancel.clone();
            let terminal=run_workflow(&source,&runs,&objective,&model,test,&source_manifest_sha256,thread_run_id.clone(),recovery_of,cancel,
                move|kind,prompt|provider_fn(kind,prompt,&provider_cancel),move|run_root,work,test,probe,cancel,timeout,sequence|verifier(run_root,work,test,probe,cancel,timeout,sequence),move|view|{
                    if matches!(view.status.as_str(),"COMPLETED"|"FAILED"|"CANCELLED"){return}
                    if let Ok(mut state)=update_shared.lock(){if state.active_run.as_deref()==Some(update_run.as_str()){state.view=view.clone();}}
                });
            let mut terminal=terminal;let terminal_path=runs.join(&thread_run_id).join("terminal-state.json");
            let persisted=serde_json::to_vec_pretty(&serde_json::json!({"schema":1,"run_id":thread_run_id,"status":terminal.status,"error":terminal.error,"progress":terminal.progress}))
                .ok().and_then(|bytes|fs::OpenOptions::new().create_new(true).write(true).open(&terminal_path).ok().and_then(|mut file|{use std::io::Write;file.write_all(&bytes).ok()?;file.sync_all().ok()?;Some(())})).is_some();
            if persisted{let _=fs::remove_file(runs.join(&thread_run_id).join("active-run.json"));}else{terminal.status="FAILED".into();terminal.phase="Terminal state could not be persisted; run retained for recovery".into();terminal.error=Some("STATE_PERSIST_FAILED".into());terminal.report=None;terminal.evidence=None;terminal.rollback_available=false;}
            if let Ok(mut state)=shared.lock(){if state.active_run.as_deref()==terminal.run_id.as_deref(){state.view=terminal;state.active_cancel=None;state.active_run=None;}}
        });
        if spawn.is_err(){let mut state=self.state.lock().map_err(|_|DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;state.active_cancel=None;state.active_run=None;state.view.status="FAILED".into();state.view.error=Some("WORKER_START_FAILED".into());return Err(DevelopmentError::new("WORKER_START_FAILED"))}
        Ok(starting)
    }
    pub(crate) fn start(&self,request:StartRequest)->Result<DevelopmentView,DevelopmentError>{
        provider::ensure_model_available(&request.model,&AtomicBool::new(false)).map_err(DevelopmentError::new)?;
        let model=request.model.clone();let run_deadline=Instant::now()+WORKFLOW_TIMEOUT;
        self.launch(request,false,Arc::new(move|kind,prompt,cancel|provider::generate(&model,kind,prompt,cancel,bounded_provider_deadline(Instant::now(),run_deadline))),production_verifier())
    }
    pub(crate) fn recover(&self,request:StartRequest)->Result<DevelopmentView,DevelopmentError>{
        provider::ensure_model_available(&request.model,&AtomicBool::new(false)).map_err(DevelopmentError::new)?;
        let model=request.model.clone();let run_deadline=Instant::now()+WORKFLOW_TIMEOUT;
        self.launch(request,true,Arc::new(move|kind,prompt,cancel|provider::generate(&model,kind,prompt,cancel,bounded_provider_deadline(Instant::now(),run_deadline))),production_verifier())
    }
    #[cfg(test)] fn start_with(&self,request:StartRequest,provider:TestProviderFn)->Result<DevelopmentView,DevelopmentError>{
        self.launch(request,false,Arc::new(move|kind,prompt,cancel|provider(kind,prompt,cancel).map(provider::Generation::synthetic)),test_verifier())
    }
    #[cfg(test)] fn recover_with(&self,request:StartRequest,provider:TestProviderFn)->Result<DevelopmentView,DevelopmentError>{
        self.launch(request,true,Arc::new(move|kind,prompt,cancel|provider(kind,prompt,cancel).map(provider::Generation::synthetic)),test_verifier())
    }
    pub(crate) fn cancel(&self)->DevelopmentView{
        let mut state=match self.state.lock(){Ok(v)=>v,Err(_)=>return DevelopmentView{status:"FAILED".into(),error:Some("DEVELOPMENT_STATE_UNAVAILABLE".into()),..DevelopmentView::default()}};
        if let Some(cancel)=&state.active_cancel{cancel.store(true,Ordering::Release);state.view.status="CANCELLING".into();state.view.phase="Cancellation requested".into();state.view.logs.push("Cancellation requested by owner.".into());}
        state.view.clone()
    }
    pub(crate) fn create_demo(&self)->Result<String,DevelopmentError>{
        let parent=self.base_dir.parent().filter(|_|!self.base_dir.as_os_str().is_empty()).ok_or_else(||DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))?;
        fs::create_dir_all(parent).map_err(|_|DevelopmentError::new("DEVELOPMENT_STORAGE_UNAVAILABLE"))?;
        let root=parent.join(format!("development-demo-{}",Uuid::new_v4()));fs::create_dir(&root).map_err(|_|DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        fs::write(root.join("package.json"),b"{\"type\":\"module\",\"scripts\":{\"test\":\"node --test\"}}\n").map_err(|_|DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        fs::write(root.join("calculator.js"),b"export function answer(){return 41}\n").map_err(|_|DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        fs::write(root.join("calculator.test.js"),b"import test from 'node:test';import assert from 'node:assert/strict';import {answer} from './calculator.js';test('answer is 42',()=>assert.equal(answer(),42));\n").map_err(|_|DevelopmentError::new("DEMO_CREATE_FAILED"))?;
        Ok(root.to_string_lossy().into_owned())
    }
    pub(crate) fn rollback(&self,run_id:String)->Result<DevelopmentView,DevelopmentError>{
        let mut state=self.state.lock().map_err(|_|DevelopmentError::new("DEVELOPMENT_STATE_UNAVAILABLE"))?;
        if state.active_cancel.is_some()||state.view.status!="COMPLETED"||state.view.run_id.as_deref()!=Some(run_id.as_str())||!state.view.rollback_available{return Err(DevelopmentError::new("ROLLBACK_NOT_AVAILABLE"))}
        let baseline=state.view.baseline_checkpoint.clone().ok_or_else(||DevelopmentError::new("ROLLBACK_NOT_AVAILABLE"))?;
        let root=self.base_dir.join(&run_id);let work=root.join("workspace");let points=checkpoint::Checkpoints{store:root.join("checkpoint.git"),baseline};
        points.rollback(&work).map_err(|e|DevelopmentError::new(e.code()))?;
        state.view.status="ROLLED_BACK".into();state.view.phase="Workspace restored to verified baseline".into();state.view.rollback_available=false;
        if let Some(evidence)=state.view.evidence.as_mut(){evidence.rollback_verified=true;}
        state.view.logs.push("Rollback verified: workspace matches the baseline checkpoint with no untracked files.".into());Ok(state.view.clone())
    }
}

fn reconcile_interrupted(base:&Path)->Option<DevelopmentView>{
    let entries=fs::read_dir(base).ok()?;let mut found:Vec<(SystemTime,ActiveRun)>=Vec::new();
    for entry in entries.flatten(){
        let meta=fs::symlink_metadata(entry.path()).ok()?;if !meta.is_dir()||meta.file_type().is_symlink(){continue}
        let marker=entry.path().join("active-run.json");let marker_meta=match fs::symlink_metadata(&marker){Ok(v)=>v,Err(_)=>continue};
        if !marker_meta.is_file()||marker_meta.file_type().is_symlink()||marker_meta.len()>16*1024{continue}
        let record:ActiveRun=match fs::read(&marker).ok().and_then(|bytes|serde_json::from_slice(&bytes).ok()){Some(v)=>v,None=>continue};
        if record.schema!=1||Uuid::parse_str(&record.run_id).ok().map(|v|v.to_string())!=Some(record.run_id.clone())||entry.file_name()!=record.run_id.as_str(){continue}
        let expected=entry.path().join("workspace").to_string_lossy().into_owned();if record.workspace_path!=expected{continue}
        found.push((marker_meta.modified().unwrap_or(UNIX_EPOCH),record));
    }
    let (_,record)=found.into_iter().max_by_key(|(modified,_)|*modified)?;
    Some(DevelopmentView{status:"FAILED".into(),phase:"Interrupted run recovered; no execution replayed".into(),progress:0,project_path:Some(record.project_path),run_id:Some(record.run_id),
        recovery_of:record.recovery_of,workspace_path:Some(record.workspace_path),objective:Some(record.objective),model:Some(record.model),logs:vec!["A durable active-run marker was found at startup. Job handles were closed by process exit; completion is not assumed. Prepare the project again to authorize a fresh recovery run.".into()],
        error:Some("INTERRUPTED_RUN_RECOVERED".into()),..DevelopmentView::default()})
}

fn production_verifier_with(runner:IsolationRunnerFn,stage_backend:IsolationStageFn)->VerifierFn{
    let staged=Mutex::new(None::<(PathBuf,isolation::Staged)>);
    Arc::new(move|run_root,work,test,probe,cancel,timeout,sequence|{
        let mut guard=staged.lock().map_err(|_|workspace::WorkspaceError::new("ISOLATION_SETUP_FAILED"))?;
        if guard.is_none(){*guard=Some((run_root.to_path_buf(),stage_backend(run_root,cancel)?));}
        let (staged_root,staged)=guard.as_ref().ok_or_else(||workspace::WorkspaceError::new("ISOLATION_SETUP_FAILED"))?;
        if staged_root!=run_root{return Err(workspace::WorkspaceError::new("ISOLATION_RUN_MISMATCH"))}
        runner(run_root,work,staged,&test.files,probe,cancel,timeout,sequence)
    })
}
fn production_verifier_with_runner(runner:IsolationRunnerFn)->VerifierFn{
    production_verifier_with(runner,Arc::new(isolation::stage))
}
fn production_verifier()->VerifierFn{production_verifier_with_runner(Arc::new(|run_root,work,staged,files,probe,cancel,timeout,sequence|
    isolation::run_node_test(run_root,work,staged,files,probe,cancel,timeout,sequence)))}
#[cfg(test)]fn test_verifier()->VerifierFn{Arc::new(|_,work,test,_,cancel,timeout,_|workspace::run_test(work,test,cancel,Instant::now()+timeout))}

fn verify_unchanged<V>(verify:&mut V,run_root:&Path,work:&Path,test:&workspace::TestSpec,probe:&Path,cancel:&Arc<AtomicBool>,timeout:Duration,sequence:u8)->Result<workspace::TestResult,workspace::WorkspaceError>
where V:FnMut(&Path,&Path,&workspace::TestSpec,&Path,&Arc<AtomicBool>,Duration,u8)->Result<workspace::TestResult,workspace::WorkspaceError>{
    let before=workspace::verification_manifest(work)?;
    let result=verify(run_root,work,test,probe,cancel,timeout,sequence)?;
    if !workspace::verify_test_files(work,&test.files)?{return Err(workspace::WorkspaceError::new("TEST_MANIFEST_CHANGED"))}
    if workspace::verification_manifest(work)?!=before{return Err(workspace::WorkspaceError::new("WORKSPACE_CHANGED_DURING_VERIFICATION"))}
    Ok(result)
}

fn publish<F:FnMut(&DevelopmentView)>(view:&mut DevelopmentView,status:&str,phase:&str,progress:u8,on_update:&mut F){
    view.status=status.into();view.phase=phase.into();view.progress=progress;on_update(view)
}
fn log<F:FnMut(&DevelopmentView)>(view:&mut DevelopmentView,message:impl Into<String>,on_update:&mut F){
    let mut line=message.into().replace('\0',"");if line.len()>4_000{line.truncate(4_000)}
    view.logs.push(line);if view.logs.len()>200{view.logs.drain(..view.logs.len()-200);}on_update(view)
}
fn cancelled<F:FnMut(&DevelopmentView)>(view:&mut DevelopmentView,cancel:&AtomicBool,on_update:&mut F)->bool{
    if !cancel.load(Ordering::Acquire){return false}
    publish(view,"CANCELLED","Cancelled; no success report published",view.progress,on_update);log(view,"Cancellation observed. The disposable workspace is retained for inspection.",on_update);true
}
fn failed<F:FnMut(&DevelopmentView)>(view:&mut DevelopmentView,code:&str,on_update:&mut F)->DevelopmentView{
    view.error=Some(code.into());publish(view,"FAILED","Workflow stopped safely",view.progress,on_update);log(view,format!("Workflow failed closed: {code}"),on_update);view.clone()
}
fn failed_workspace<F:FnMut(&DevelopmentView)>(view:&mut DevelopmentView,error:&workspace::WorkspaceError,on_update:&mut F)->DevelopmentView{
    if let Some(diagnostic)=error.diagnostic(){log(view,diagnostic,on_update)}
    failed(view,error.code(),on_update)
}
fn test_excerpt(output:&str)->String{let chars:Vec<char>=output.chars().collect();chars[chars.len().saturating_sub(4_000)..].iter().collect()}
#[cfg(test)]fn compact(value:&str,max:usize)->String{value.chars().take(max).collect()}
#[cfg(test)]fn prompt_excerpt(output:&str)->String{let chars:Vec<char>=output.chars().collect();chars[chars.len().saturating_sub(800)..].iter().collect()}
#[cfg(test)]fn compact_plan(plan:&provider::PlanResponse)->String{
    let mut value=compact(&plan.summary,600);
    for task in &plan.tasks{let line=format!("\n- {} [{}]",compact(&task.title,80),task.files.iter().take(3).map(|path|compact(path,80)).collect::<Vec<_>>().join(", "));if value.len()+line.len()>1_200{break}value.push_str(&line)}
    value
}
fn prompt_context_budget(model:&str,fixed_bytes:usize)->usize{
    intelligence::context_budget(model).min((6*1024usize).saturating_sub(fixed_bytes.saturating_add(1_024))).max(1)
}
fn bounded_provider_deadline(now:Instant,run_deadline:Instant)->Instant{(now+PROVIDER_REQUEST_TIMEOUT).min(run_deadline)}
fn provider_failure(kind:&str,error:&'static str)->&'static str{match (kind,error){
    ("plan","TIMEOUT")=>"PLANNING_TIMEOUT",("implement","TIMEOUT")=>"IMPLEMENTATION_TIMEOUT",("repair","TIMEOUT")=>"REPAIR_TIMEOUT",_=>error
}}
fn log_inference<F:FnMut(&DevelopmentView)>(view:&mut DevelopmentView,kind:&str,generation:&provider::Generation,on_update:&mut F){
    log(view,format!("Inference {kind}: duration={} ms; tokens={}; speed={:.2} tokens/sec; termination={}",generation.metrics.duration_ms,generation.metrics.token_count,generation.metrics.tokens_per_second,generation.metrics.termination_reason),on_update)
}
fn parse_edits_with_correction<P,V,U>(kind:&str,prompt:&str,initial:&provider::Generation,view:&mut DevelopmentView,provider_call:&mut P,validate:&mut V,on_update:&mut U)->Result<provider::EditResponse,&'static str>
where P:FnMut(&str,&str)->Result<provider::Generation,&'static str>,V:FnMut(&provider::EditResponse)->Result<(),workspace::WorkspaceError>,U:FnMut(&DevelopmentView){
    let (first_code,first_diagnostic)=match provider::parse_edits(&initial.response){
        Ok(edits)=>match validate(&edits){Ok(())=>return Ok(edits),Err(error)=>(error.code(),error.code().to_owned())},
        Err(error)=>(error.code(),error.diagnostic())
    };
    log(view,format!("Edit response validation failed: {first_diagnostic}. Requesting one bounded automatic correction."),on_update);
    let correction_prompt=format!("{prompt}\n\nRESPONSE CORRECTION\nThe previous response failed validation: {first_code}. {} Generate the full response again. Follow the required JSON shape exactly; do not explain the correction and do not reproduce the invalid response.",provider::correction_instruction(first_code));
    let corrected=provider_call(kind,&correction_prompt).map_err(|error|provider_failure(kind,error))?;
    log_inference(view,&format!("{kind} correction"),&corrected,on_update);
    if corrected.truncated{return Err(match kind{"repair"=>"REPAIR_CORRECTION_TRUNCATED",_=>"IMPLEMENTATION_CORRECTION_TRUNCATED"})}
    let edits=provider::parse_edits(&corrected.response).map_err(|error|{
        log(view,format!("Corrected edit response validation failed: {}.",error.diagnostic()),on_update);error.failure_code(kind)
    })?;
    validate(&edits).map_err(|error|{log(view,format!("Corrected edit response security validation failed: {}.",error.code()),on_update);error.code()})?;
    Ok(edits)
}

fn actual_changed_files(work:&Path,tasks:&[sequential::ExecutionTask],baseline:&std::collections::HashMap<String,Vec<u8>>)->Result<Vec<String>,&'static str>{
    let mut changed=Vec::new();
    for task in tasks{let current=fs::read(work.join(&task.target)).map_err(|_|"WORKSPACE_READ_FAILED")?;if baseline.get(&task.target).is_none_or(|before|*before!=current){changed.push(task.target.clone())}}
    Ok(changed)
}

fn run_workflow<P,V,U>(source:&Path,runs:&Path,objective:&str,model:&str,test:workspace::TestSpec,source_manifest_sha256:&str,run_id:String,recovery_of:Option<String>,cancel:Arc<AtomicBool>,mut provider_call:P,mut verify:V,mut on_update:U)->DevelopmentView
where P:FnMut(&str,&str)->Result<provider::Generation,&'static str>,V:FnMut(&Path,&Path,&workspace::TestSpec,&Path,&Arc<AtomicBool>,Duration,u8)->Result<workspace::TestResult,workspace::WorkspaceError>,U:FnMut(&DevelopmentView){
    let run_root=runs.join(&run_id);let work=run_root.join("workspace");
    let mut view=DevelopmentView{status:"COPYING".into(),phase:"Creating disposable workspace".into(),progress:5,
        project_path:Some(source.to_string_lossy().into_owned()),run_id:Some(run_id.clone()),recovery_of,workspace_path:Some(work.to_string_lossy().into_owned()),
        objective:Some(objective.into()),model:Some(model.into()),plan:None,changed_files:Vec::new(),test_attempts:0,logs:Vec::new(),report:None,error:None,
        baseline_checkpoint:None,candidate_checkpoint:None,rollback_available:false,diff:None,evidence:None,repository:None,context:None,current_task:None,task_index:0,task_total:0};
    on_update(&view);
    if cancelled(&mut view,&cancel,&mut on_update){return view}
    if objective.trim().len()<3||objective.len()>2_000{return failed(&mut view,"OBJECTIVE_REJECTED",&mut on_update)}
    let copied=match workspace::copy_project(source,&work){Ok(v)=>v,Err(e)=>return failed(&mut view,e.code(),&mut on_update)};
    log(&mut view,format!("Created disposable workspace with {} files ({} bytes).",copied.files,copied.bytes),&mut on_update);
    let repository=match intelligence::scan(&work){Ok(value)=>value,Err(e)=>return failed(&mut view,e.code(),&mut on_update)};
    view.repository=Some(repository.summary());
    log(&mut view,format!("Indexed {} source files across {} detected language(s).",repository.total_files,repository.languages.len()),&mut on_update);
    if cancelled(&mut view,&cancel,&mut on_update){return view}
    let run_deadline=Instant::now()+WORKFLOW_TIMEOUT;
    let checkpoints=match checkpoint::Checkpoints::create(&work,&run_root){Ok(v)=>v,Err(e)=>return failed_workspace(&mut view,&e,&mut on_update)};
    view.baseline_checkpoint=Some(checkpoints.baseline.clone());log(&mut view,format!("Created local baseline checkpoint {}.",checkpoints.baseline),&mut on_update);
    let source_probe=source.join(&test.source_probe);
    publish(&mut view,"BASELINE_TEST","Running baseline tests",15,&mut on_update);
    let baseline_timeout=run_deadline.saturating_duration_since(Instant::now()).min(Duration::from_secs(90));
    let baseline=match verify_unchanged(&mut verify,&run_root,&work,&test,&source_probe,&cancel,baseline_timeout,0){
        Ok(v)=>v,Err(e)=>{if cancelled(&mut view,&cancel,&mut on_update){return view}return failed(&mut view,e.code(),&mut on_update)}};
    if baseline.cancelled||cancelled(&mut view,&cancel,&mut on_update){return view}
    if baseline.timed_out{return failed(&mut view,"BASELINE_TEST_TIMEOUT",&mut on_update)}
    if baseline.passed||baseline.evidence.failed==0{return failed(&mut view,"BASELINE_NOT_RED",&mut on_update)}
    log(&mut view,format!("Independent baseline verified red: {} test(s), {} expected failure(s), no skips/todos.",baseline.evidence.tests,baseline.evidence.failed),&mut on_update);
    log(&mut view,test_excerpt(&baseline.output),&mut on_update);
    let protected=test.files.iter().map(|file|file.path.to_ascii_lowercase()).collect::<std::collections::HashSet<_>>();
    let eligible_paths=sequential::eligible_source_paths(&repository,&protected);if eligible_paths.is_empty(){return failed(&mut view,"PLAN_NO_ELIGIBLE_SOURCE_PATHS",&mut on_update)}
    let immutable_tests=test.files.iter().map(|file|file.path.clone()).collect::<Vec<_>>();let read_only_references=sequential::read_only_reference_paths(&repository,&protected);
    let eligible_json=match serde_json::to_string(&eligible_paths){Ok(value)=>value,Err(_)=>return failed(&mut view,"PLAN_ALLOWLIST_SERIALIZATION_FAILED",&mut on_update)};
    let tests_json=match serde_json::to_string(&immutable_tests){Ok(value)=>value,Err(_)=>return failed(&mut view,"PLAN_ALLOWLIST_SERIALIZATION_FAILED",&mut on_update)};
    let references_json=match serde_json::to_string(&read_only_references){Ok(value)=>value,Err(_)=>return failed(&mut view,"PLAN_ALLOWLIST_SERIALIZATION_FAILED",&mut on_update)};
    let planning_constraints=format!("ELIGIBLE EDITABLE SOURCE PATHS (JSON)\n{eligible_json}\nIMMUTABLE TEST PATHS (JSON; NEVER TARGET)\n{tests_json}\nREAD-ONLY REFERENCE PATHS (JSON; NEVER TARGET)\n{references_json}");
    let planning_budget=prompt_context_budget(model,objective.len()+test.label.len()+planning_constraints.len()+512);
    let planning_selection=intelligence::select_context(&repository,objective,&[],model,planning_budget);view.context=Some(planning_selection.clone());on_update(&view);
    let context=match intelligence::render_context(&work,&repository,&planning_selection){Ok(v)=>v,Err(e)=>return failed(&mut view,e.code(),&mut on_update)};
    publish(&mut view,"PLANNING","AI is creating a task plan",30,&mut on_update);
    let plan_prompt=format!("OBJECTIVE\n{objective}\nTEST\n{}\n{planning_constraints}\nCONTEXT (READ-ONLY)\n{context}",test.label);
    let plan_generation=match provider_call("plan",&plan_prompt){Ok(v)=>v,Err(e)=>{if cancelled(&mut view,&cancel,&mut on_update){return view}return failed(&mut view,provider_failure("plan",e),&mut on_update)}};
    log_inference(&mut view,"planning",&plan_generation,&mut on_update);if plan_generation.truncated{return failed(&mut view,"PLANNING_GENERATION_TRUNCATED",&mut on_update)}
    let validate_plan=|response:&str|->Result<(provider::PlanResponse,Vec<sequential::ExecutionTask>),&'static str>{
        let plan=provider::parse_plan(response).map_err(|error|error.code())?;let tasks=sequential::execution_tasks(&plan,&repository,&protected)?;Ok((plan,tasks))
    };
    let (plan,tasks)=match validate_plan(&plan_generation.response){Ok(value)=>value,Err(reason)=>{
        log(&mut view,format!("Plan validation rejected the complete response: {reason}. Requesting one bounded automatic correction."),&mut on_update);
        let correction_prompt=format!("{plan_prompt}\n\nPLAN CORRECTION\nThe previous complete plan was rejected for exactly this reason: {reason}.\nEligible editable source paths: {eligible_json}\nReturn a complete replacement plan. Preserve all required implementation work, target only eligible paths, use each path once, use non-empty tasks, and make every dependency name an earlier task id. Never target immutable tests or read-only references. Output only the required JSON.");
        let corrected=match provider_call("plan",&correction_prompt){Ok(value)=>value,Err(error)=>{if cancelled(&mut view,&cancel,&mut on_update){return view}return failed(&mut view,provider_failure("plan",error),&mut on_update)}};
        log_inference(&mut view,"planning correction",&corrected,&mut on_update);if corrected.truncated{return failed(&mut view,"PLANNING_CORRECTION_TRUNCATED",&mut on_update)}
        match validate_plan(&corrected.response){Ok(value)=>value,Err(code)=>{log(&mut view,format!("Corrected complete plan was rejected: {code}. No implementation was authorized."),&mut on_update);return failed(&mut view,code,&mut on_update)}}
    }};
    log(&mut view,format!("Plan accepted with {} task(s) after complete validation: {}",plan.tasks.len(),plan.summary),&mut on_update);view.plan=Some(plan.clone());on_update(&view);
    if cancelled(&mut view,&cancel,&mut on_update){return view}
    view.task_total=tasks.len();on_update(&view);
    let mut baseline_sources=std::collections::HashMap::new();
    for task in &tasks{match fs::read(work.join(&task.target)){Ok(bytes)=>{baseline_sources.insert(task.target.clone(),bytes);},Err(_)=>return failed(&mut view,"WORKSPACE_READ_FAILED",&mut on_update)}}
    let mut candidate=baseline.clone();let mut observation=sequential::observe(&baseline);let mut repair_diagnostics=std::collections::HashMap::<String,Vec<sequential::FailureDiagnostic>>::new();let mut repaired_tasks=std::collections::HashSet::new();
    for (index,task) in tasks.iter().enumerate(){
        if cancelled(&mut view,&cancel,&mut on_update){return view}
        view.current_task=Some(task.title.clone());view.task_index=index+1;let progress=40+((index*35/tasks.len().max(1)) as u8);
        publish(&mut view,"IMPLEMENTING",&format!("Task {} of {}: {}",index+1,tasks.len(),task.title),progress,&mut on_update);
        let current_bytes=match fs::read(work.join(&task.target)){Ok(bytes)=>bytes,Err(_)=>return failed(&mut view,"WORKSPACE_READ_FAILED",&mut on_update)};
        let current=match String::from_utf8(current_bytes.clone()){Ok(value)=>value,Err(_)=>return failed(&mut view,"WORKSPACE_UTF8_REJECTED",&mut on_update)};
        let references=match sequential::read_references(&work,&task.dependencies){Ok(value)=>value,Err(error)=>return failed(&mut view,error.code(),&mut on_update)};
        let symbols=repository.files.iter().find(|file|file.path==task.target).map(|file|file.symbols.clone()).unwrap_or_default();
        let assertions=match sequential::applicable_assertions(&work,&test.files,&symbols){Ok(value)=>value,Err(error)=>return failed(&mut view,error.code(),&mut on_update)};
        let diagnostics=sequential::relevant_diagnostics(&assertions,&observation,&candidate);
        let prompt=match sequential::task_prompt(objective,task,index+1,tasks.len(),&current,&references,&assertions,&diagnostics){Ok(value)=>value,Err(code)=>return failed(&mut view,code,&mut on_update)};
        let generation=match provider_call("implement",&prompt){Ok(value)=>value,Err(error)=>{if cancelled(&mut view,&cancel,&mut on_update){return view}return failed(&mut view,provider_failure("implement",error),&mut on_update)}};
        log_inference(&mut view,&format!("implementation task {}",index+1),&generation,&mut on_update);if generation.truncated{return failed(&mut view,"IMPLEMENTATION_GENERATION_TRUNCATED",&mut on_update)}
        let mut validate=|edits:&provider::EditResponse|sequential::validate_task_edit(&work,&task.target,&current_bytes,edits,&protected);
        let edits=match parse_edits_with_correction("implement",&prompt,&generation,&mut view,&mut provider_call,&mut validate,&mut on_update){Ok(value)=>value,Err(error)=>{if cancelled(&mut view,&cancel,&mut on_update){return view}return failed(&mut view,error,&mut on_update)}};
        if let Err(error)=workspace::apply_changes_protected(&work,&edits.changes,&protected){return failed(&mut view,error.code(),&mut on_update)}
        view.changed_files=match actual_changed_files(&work,&tasks,&baseline_sources){Ok(value)=>value,Err(error)=>return failed(&mut view,error,&mut on_update)};
        log(&mut view,format!("Task {} of {} applied to {}: {}",index+1,tasks.len(),task.target,edits.summary),&mut on_update);
        publish(&mut view,"TESTING",&format!("Checkpoint testing task {} of {}",index+1,tasks.len()),progress.saturating_add(5),&mut on_update);view.test_attempts=view.test_attempts.saturating_add(1);on_update(&view);
        let timeout=run_deadline.saturating_duration_since(Instant::now()).min(Duration::from_secs(90));
        let tested=match verify_unchanged(&mut verify,&run_root,&work,&test,&source_probe,&cancel,timeout,view.test_attempts){Ok(value)=>value,Err(error)=>{if cancelled(&mut view,&cancel,&mut on_update){return view}return failed(&mut view,error.code(),&mut on_update)}};
        if tested.cancelled||cancelled(&mut view,&cancel,&mut on_update){return view}if tested.timed_out{return failed(&mut view,"CANDIDATE_TEST_TIMEOUT",&mut on_update)}
        let tested_observation=sequential::observe(&tested);
        if sequential::regressed(&observation,&tested_observation){
            log(&mut view,format!("Task {} regressed passing behavior; restoring its pre-task checkpoint before a bounded retry.",index+1),&mut on_update);
            if fs::write(work.join(&task.target),&current_bytes).is_err(){return failed(&mut view,"CHECKPOINT_RECOVERY_FAILED",&mut on_update)}
            repair_diagnostics.insert(task.id.clone(),tested_observation.failures.clone());view.changed_files=match actual_changed_files(&work,&tasks,&baseline_sources){Ok(value)=>value,Err(error)=>return failed(&mut view,error,&mut on_update)};
            view.test_attempts=view.test_attempts.saturating_add(1);let recovery_timeout=run_deadline.saturating_duration_since(Instant::now()).min(Duration::from_secs(90));
            let recovered=match verify_unchanged(&mut verify,&run_root,&work,&test,&source_probe,&cancel,recovery_timeout,view.test_attempts){Ok(value)=>value,Err(error)=>return failed(&mut view,error.code(),&mut on_update)};
            let recovered_observation=sequential::observe(&recovered);if recovered.timed_out||sequential::regressed(&observation,&recovered_observation){return failed(&mut view,"CHECKPOINT_RECOVERY_FAILED",&mut on_update)}
            candidate=recovered;
        }else{candidate=tested;observation=tested_observation;}
    }
    let mut repaired=false;
    if !candidate.passed{
        log(&mut view,"Diagnosing failed candidate tests with compact structured diagnostics.",&mut on_update);
        log(&mut view,"Sequential implementation left unresolved tests; starting bounded task-specific retries.",&mut on_update);
        for (index,task) in tasks.iter().enumerate(){
            if candidate.passed{break}if repaired_tasks.contains(&task.id)||cancelled(&mut view,&cancel,&mut on_update){if cancel.load(Ordering::Acquire){return view}continue}
            let symbols=repository.files.iter().find(|file|file.path==task.target).map(|file|file.symbols.clone()).unwrap_or_default();
            let assertions=match sequential::applicable_assertions(&work,&test.files,&symbols){Ok(value)=>value,Err(error)=>return failed(&mut view,error.code(),&mut on_update)};
            let current_observation=sequential::observe(&candidate);let assertion_names=assertions.iter().map(|item|item.test.as_str()).collect::<std::collections::HashSet<_>>();
            let mut diagnostics=repair_diagnostics.remove(&task.id).unwrap_or_else(||current_observation.failures.iter().filter(|failure|assertion_names.contains(failure.test.as_str())).cloned().collect());
            if diagnostics.is_empty()&&current_observation.failures.is_empty()&&index+1==tasks.len(){diagnostics.push(sequential::FailureDiagnostic{test:"immutable suite remains red".into(),expected:format!("{} passing tests",candidate.evidence.tests),actual:format!("{} passing tests",candidate.evidence.passed),details:"Structured assertion details were unavailable; retrying the final dependency task.".into()})}
            if diagnostics.is_empty(){continue}
            repaired_tasks.insert(task.id.clone());repaired=true;view.current_task=Some(task.title.clone());view.task_index=index+1;
            publish(&mut view,"REPAIRING",&format!("Retrying task {} of {}: {}",index+1,tasks.len(),task.title),82+((index*10/tasks.len().max(1)) as u8),&mut on_update);
            let current_bytes=match fs::read(work.join(&task.target)){Ok(bytes)=>bytes,Err(_)=>return failed(&mut view,"WORKSPACE_READ_FAILED",&mut on_update)};let current=match String::from_utf8(current_bytes.clone()){Ok(value)=>value,Err(_)=>return failed(&mut view,"WORKSPACE_UTF8_REJECTED",&mut on_update)};
            let references=match sequential::read_references(&work,&task.dependencies){Ok(value)=>value,Err(error)=>return failed(&mut view,error.code(),&mut on_update)};
            let prompt=match sequential::task_prompt(objective,task,index+1,tasks.len(),&current,&references,&assertions,&diagnostics){Ok(value)=>value,Err(code)=>return failed(&mut view,code,&mut on_update)};
            let generation=match provider_call("repair",&prompt){Ok(value)=>value,Err(error)=>return failed(&mut view,provider_failure("repair",error),&mut on_update)};log_inference(&mut view,&format!("repair task {}",index+1),&generation,&mut on_update);
            if generation.truncated{return failed(&mut view,"REPAIR_GENERATION_TRUNCATED",&mut on_update)}let mut validate=|edits:&provider::EditResponse|sequential::validate_task_edit(&work,&task.target,&current_bytes,edits,&protected);
            let edits=match parse_edits_with_correction("repair",&prompt,&generation,&mut view,&mut provider_call,&mut validate,&mut on_update){Ok(value)=>value,Err(error)=>return failed(&mut view,error,&mut on_update)};
            if let Err(error)=workspace::apply_changes_protected(&work,&edits.changes,&protected){return failed(&mut view,error.code(),&mut on_update)}view.changed_files=match actual_changed_files(&work,&tasks,&baseline_sources){Ok(value)=>value,Err(error)=>return failed(&mut view,error,&mut on_update)};
            publish(&mut view,"VERIFYING",&format!("Testing retry for task {} of {}",index+1,tasks.len()),94,&mut on_update);view.test_attempts=view.test_attempts.saturating_add(1);on_update(&view);
            let timeout=run_deadline.saturating_duration_since(Instant::now()).min(Duration::from_secs(90));let tested=match verify_unchanged(&mut verify,&run_root,&work,&test,&source_probe,&cancel,timeout,view.test_attempts){Ok(value)=>value,Err(error)=>return failed(&mut view,error.code(),&mut on_update)};
            if tested.cancelled||cancelled(&mut view,&cancel,&mut on_update){return view}if tested.timed_out{return failed(&mut view,"REPAIR_TEST_TIMEOUT",&mut on_update)}let tested_observation=sequential::observe(&tested);
            if sequential::regressed(&observation,&tested_observation){
                if fs::write(work.join(&task.target),&current_bytes).is_err(){return failed(&mut view,"CHECKPOINT_RECOVERY_FAILED",&mut on_update)}view.changed_files=match actual_changed_files(&work,&tasks,&baseline_sources){Ok(value)=>value,Err(error)=>return failed(&mut view,error,&mut on_update)};
                view.test_attempts=view.test_attempts.saturating_add(1);let recovery_timeout=run_deadline.saturating_duration_since(Instant::now()).min(Duration::from_secs(90));
                let recovered=match verify_unchanged(&mut verify,&run_root,&work,&test,&source_probe,&cancel,recovery_timeout,view.test_attempts){Ok(value)=>value,Err(error)=>return failed(&mut view,error.code(),&mut on_update)};let recovered_observation=sequential::observe(&recovered);
                if recovered.cancelled||cancelled(&mut view,&cancel,&mut on_update){return view}if recovered.timed_out||sequential::regressed(&observation,&recovered_observation){return failed(&mut view,"CHECKPOINT_RECOVERY_FAILED",&mut on_update)}
                candidate=recovered;observation=recovered_observation;log(&mut view,format!("Retry for task {} regressed passing behavior; its checkpoint was restored and reverified.",index+1),&mut on_update);
            }else{candidate=tested;observation=tested_observation;log(&mut view,format!("Applied bounded retry for task {}: {}",index+1,edits.summary),&mut on_update);}
        }
    }
    if !candidate.passed{log(&mut view,test_excerpt(&candidate.output),&mut on_update);return failed(&mut view,"TESTS_FAILED_AFTER_REPAIR",&mut on_update)}
    if candidate.evidence.tests!=baseline.evidence.tests||candidate.evidence.passed!=candidate.evidence.tests||candidate.evidence.failed!=0{return failed(&mut view,"TEST_EVIDENCE_MISMATCH",&mut on_update)}
    if !workspace::verify_test_files(&work,&test.files).unwrap_or(false){return failed(&mut view,"TEST_MANIFEST_CHANGED",&mut on_update)}
    let source_verified=workspace::verify_source_manifest(source,source_manifest_sha256).unwrap_or(false);if !source_verified{return failed(&mut view,"ORIGINAL_PROJECT_CHANGED",&mut on_update)}
    let verified_candidate_manifest=match workspace::verification_manifest(&work){Ok(value)=>value,Err(e)=>return failed(&mut view,e.code(),&mut on_update)};
    let _=fs::remove_dir_all(work.join(".dakzo-test-temp"));
    let candidate_checkpoint=match checkpoints.candidate(&work){Ok(v)=>v,Err(e)=>return failed_workspace(&mut view,&e,&mut on_update)};
    if workspace::verification_manifest(&work).ok().as_deref()!=Some(verified_candidate_manifest.as_str()){return failed(&mut view,"WORKSPACE_CHANGED_DURING_CHECKPOINT",&mut on_update)}
    view.candidate_checkpoint=Some(candidate_checkpoint.commit.clone());view.diff=Some(candidate_checkpoint.diff.clone());view.rollback_available=true;
    let report=format!("Independently verified {} immutable test(s): baseline red ({} failed), candidate green ({} passed){}; rootless Podman/WSL 2 containment and cleanup evidence verified independently for baseline and candidate; original project manifest unchanged; local checkpoints {} -> {}. {} file(s) changed by actual content diff: {}. Run: {}.",
        candidate.evidence.tests,baseline.evidence.failed,candidate.evidence.passed,if repaired{" after bounded task-specific repair attempts"}else{""},checkpoints.baseline,candidate_checkpoint.commit,view.changed_files.len(),view.changed_files.join(", "),run_id);
    let completion=CompletionEvidence{baseline:baseline.evidence.clone(),candidate:candidate.evidence.clone(),baseline_isolation:baseline.isolation.clone(),candidate_isolation:candidate.isolation.clone(),tests_immutable:true,
        source_manifest_verified:source_verified,baseline_checkpoint:checkpoints.baseline.clone(),candidate_checkpoint:candidate_checkpoint.commit.clone(),diff_sha256:candidate_checkpoint.diff_sha256.clone(),rollback_verified:false};
    if fs::create_dir_all(&run_root).is_err(){return failed(&mut view,"REPORT_WRITE_FAILED",&mut on_update)}
    let report_value=serde_json::json!({"schema":1,"run_id":run_id,"objective":objective,"model":model,"status":"COMPLETED","source_project":source,
        "workspace":work,"plan":plan,"execution_tasks":tasks,"changed_files":view.changed_files,"test_attempts":view.test_attempts,"source_untouched":source_verified,
        "baseline_checkpoint":checkpoints.baseline,"candidate_checkpoint":candidate_checkpoint.commit,"diff_sha256":candidate_checkpoint.diff_sha256,
        "verification":completion,"summary":report});
    let bytes=match serde_json::to_vec_pretty(&report_value){Ok(v)=>v,Err(_)=>return failed(&mut view,"REPORT_WRITE_FAILED",&mut on_update)};
    let report_path=run_root.join("completion-report.json");
    if fs::OpenOptions::new().create_new(true).write(true).open(&report_path).and_then(|mut file|std::io::Write::write_all(&mut file,&bytes)).is_err(){return failed(&mut view,"REPORT_WRITE_FAILED",&mut on_update)}
    view.evidence=Some(completion);view.report=Some(report);publish(&mut view,"COMPLETED","Implementation independently verified",100,&mut on_update);log(&mut view,"Completion evidence persisted; original project manifest was independently rechecked.",&mut on_update);view
}

#[cfg(test)]
fn run_workflow_for_test<P>(source:&Path,runs:&Path,objective:&str,model:&str,cancel:Arc<AtomicBool>,provider:P)->DevelopmentView
where P:FnMut(&str,&str)->Result<String,&'static str>{let inspection=workspace::inspect_project(source).unwrap();let mut provider=provider;run_workflow(source,runs,objective,model,inspection.test,&inspection.source_manifest_sha256,Uuid::new_v4().to_string(),None,cancel,move|kind,prompt|provider(kind,prompt).map(provider::Generation::synthetic),|_,work,test,_,cancel,timeout,_|workspace::run_test(work,test,cancel,Instant::now()+timeout),|_|{})}

#[cfg(test)]
mod tests {
    use super::{checkpoint,isolation,provider,workspace,DevelopmentController,StartRequest};
    use std::{fs,path::{Path,PathBuf},process::Command,sync::{Arc,atomic::{AtomicBool,AtomicUsize,Ordering}},time::{Duration,Instant}};
    use uuid::Uuid;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path=std::env::temp_dir().join(format!("dakzo-development-test-{}",Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();Self(path)
        }
        fn path(&self)->&Path{&self.0}
    }
    impl Drop for Temp {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}

    #[test]
    fn detects_only_fixed_manifest_based_test_commands(){
        let t=Temp::new();
        fs::write(t.path().join("package.json"),r#"{"scripts":{"test":"node --test"}}"#).unwrap();
        fs::write(t.path().join("sample.test.js"),"import test from 'node:test';test('real',()=>{});\n").unwrap();
        let spec=workspace::inspect_project(t.path()).unwrap().test;
        assert_eq!(spec.label,"Node test runner - 1 immutable test file(s)");
        assert_eq!(spec.files.len(),1);assert_eq!(spec.files[0].path,"sample.test.js");
        fs::remove_file(t.path().join("package.json")).unwrap();
        fs::write(t.path().join("not-a-project.txt"),"x").unwrap();
        assert_eq!(workspace::inspect_project(t.path()).unwrap_err().code(),"NO_AUTHORIZED_ISOLATION");
    }

    #[test]
    fn disposable_copy_excludes_secrets_dependencies_and_symlinks(){
        let t=Temp::new();let source=t.path().join("source");let dest=t.path().join("dest");
        fs::create_dir_all(source.join("src")).unwrap();fs::create_dir_all(source.join("node_modules/pkg")).unwrap();
        fs::write(source.join("package.json"),r#"{"scripts":{"test":"node --test"}}"#).unwrap();
        fs::write(source.join("src/app.js"),"export const answer=41;\n").unwrap();
        fs::write(source.join(".env"),"TOKEN=secret\n").unwrap();
        fs::write(source.join("private.pem"),"secret\n").unwrap();
        fs::write(source.join("node_modules/pkg/index.js"),"dependency\n").unwrap();
        #[cfg(unix)] let link_created=std::os::unix::fs::symlink(source.join("src/app.js"),source.join("src/link.js")).is_ok();
        #[cfg(windows)] let link_created=std::os::windows::fs::symlink_file(source.join("src/app.js"),source.join("src/link.js")).is_ok();
        let summary=workspace::copy_project(&source,&dest).unwrap();
        assert!(dest.join("package.json").is_file());assert!(dest.join("src/app.js").is_file());
        assert!(!dest.join(".env").exists());assert!(!dest.join("private.pem").exists());
        assert!(!dest.join("node_modules").exists());if link_created{assert!(!dest.join("src/link.js").exists())}
        assert_eq!(summary.files,2);assert!(summary.bytes>0);
    }

    #[test]
    fn disposable_copy_rejects_excessive_directory_depth(){
        let t=Temp::new();let source=t.path().join("source");fs::create_dir_all(&source).unwrap();
        fs::write(source.join("package.json"),r#"{"scripts":{"test":"node --test"}}"#).unwrap();
        fs::write(source.join("sample.test.js"),"import test from 'node:test';test('real',()=>{});\n").unwrap();
        let mut nested=source.clone();for _ in 0..40{nested=nested.join("level");fs::create_dir(&nested).unwrap();}
        assert_eq!(workspace::copy_project(&source,&t.path().join("dest")).unwrap_err().code(),"PROJECT_COPY_LIMIT");
    }

    #[test]
    fn model_changes_cannot_escape_the_disposable_workspace(){
        let t=Temp::new();fs::create_dir_all(t.path().join("src")).unwrap();
        let good=provider::FileChange{path:"src/app.js".into(),content:"export const answer=42;\n".into()};
        workspace::apply_changes(t.path(),&[good]).unwrap();
        assert_eq!(fs::read_to_string(t.path().join("src/app.js")).unwrap(),"export const answer=42;\n");
        for path in ["../outside.txt","/absolute.txt","src/../../outside.txt","C:/outside.txt","app.js:helper.js","CON.js"]{
            let bad=provider::FileChange{path:path.into(),content:"bad".into()};
            assert_eq!(workspace::apply_changes(t.path(),&[bad]).unwrap_err().code(),"UNSAFE_MODEL_PATH");
        }
    }

    #[test]
    fn invalid_change_batch_is_rejected_before_any_file_is_written(){
        let t=Temp::new();let changes=vec![
            provider::FileChange{path:"src/good.js".into(),content:"export const good=true;\n".into()},
            provider::FileChange{path:"../outside.js".into(),content:"bad\n".into()}];
        assert_eq!(workspace::apply_changes(t.path(),&changes).unwrap_err().code(),"UNSAFE_MODEL_PATH");
        assert!(!t.path().join("src/good.js").exists());assert!(!t.path().join("../outside.js").exists());
    }

    #[test]
    fn changed_files_are_derived_from_content_diffs_not_requested_replacements(){
        let t=Temp::new();let root=t.path().join("project");fs::create_dir(&root).unwrap();fs::write(root.join("same.js"),"export const value = 1;\n").unwrap();
        let changes=vec![provider::FileChange{path:"same.js".into(),content:"export const value = 1;\n".into()}];
        assert!(workspace::apply_changes(&root,&changes).unwrap().is_empty());
        assert_eq!(fs::read_to_string(root.join("same.js")).unwrap(),"export const value = 1;\n");
    }

    #[test]
    fn provider_json_is_strict_typed_and_bounded(){
        let plan=provider::parse_plan(r#"{"summary":"Add coverage","tasks":[{"title":"Implement","files":["src/app.js"]}]}"#).unwrap();
        assert_eq!(plan.tasks.len(),1);assert_eq!(plan.tasks[0].title,"Implement");
        assert!(provider::parse_plan(r#"{"summary":"x","tasks":[],"command":"rm -rf"}"#).is_err());
        let edits=provider::parse_edits(r#"```json
{"summary":"Implemented","changes":[{"path":"src/app.js","content":"ok"}]}
```"#).unwrap();
        assert_eq!(edits.changes.len(),1);
        assert_eq!(provider::parse_edits(r#"{"summary":"x","changes":[{"path":"a","content":"x","mode":"exec"}]}"#).unwrap_err().code(),"UNEXPECTED_CHANGE_FIELD");
        assert_eq!(provider::parse_edits(r#"{"summary":"x","changes":[{"path":"a"}]}"#).unwrap_err().code(),"CONTENT_MISSING");
        assert_eq!(provider::parse_edits("{not json").unwrap_err().diagnostic(),"INVALID_JSON at line 1, column 2");
        assert_eq!(provider::parse_edits(&"x".repeat(300_000)).unwrap_err().code(),"RESPONSE_TOO_LARGE");
    }

    #[test]
    fn preparation_binds_expiring_authorization_to_canonical_project(){
        let t=Temp::new();let source=t.path().join("source");fs::create_dir_all(&source).unwrap();
        fs::write(source.join("package.json"),r#"{"scripts":{"test":"node --test"}}"#).unwrap();
        fs::write(source.join("sample.test.js"),"import test from 'node:test';test('real',()=>{});\n").unwrap();
        let controller=DevelopmentController::new(t.path().join("runs"));
        let prepared=controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        assert_eq!(prepared.canonical_path,fs::canonicalize(&source).unwrap().to_string_lossy());
        assert_eq!(prepared.test_label,"Node test runner - 1 immutable test file(s)");
        assert!(controller.authorization_matches(&prepared.authorization_token,&prepared.canonical_path));
        assert!(!controller.authorization_matches("wrong-token",&prepared.canonical_path));
        assert!(!controller.authorization_matches(&prepared.authorization_token,t.path().to_string_lossy().as_ref()));
        let view=controller.status();assert_eq!(view.status,"READY");assert_eq!(view.project_path.as_deref(),Some(prepared.canonical_path.as_str()));
    }

    fn node_fixture(root:&Path,expected:i32){
        fs::create_dir_all(root).unwrap();
        fs::write(root.join("package.json"),r#"{"type":"module","scripts":{"test":"node --test"}}"#).unwrap();
        fs::write(root.join("app.js"),"export function answer(){return 41}\n").unwrap();
        fs::write(root.join("app.test.js"),format!("import test from 'node:test';import assert from 'node:assert/strict';import {{answer}} from './app.js';test('answer',()=>assert.equal(answer(),{expected}));\n")).unwrap();
    }

    fn verified_result(passed:bool)->workspace::TestResult{
        workspace::TestResult{passed,cancelled:false,timed_out:false,output:if passed{"passed".into()}else{"failed".into()},
            evidence:workspace::TestEvidence{tests:1,passed:u32::from(passed),failed:u32::from(!passed),skipped:0,todo:0,cancelled:0,exit_code:u32::from(!passed)},
            isolation:isolation::IsolationEvidence{mechanism:"test fixture".into(),wsl_distribution:"Ubuntu-24.04".into(),linux_user:"dakzo".into(),podman_version:"podman version 4.9.3".into(),rootless:true,
                image_reference:"docker.io/library/node:24-bookworm-slim".into(),image_id:"sha256:fixture".into(),image_digest:"docker.io/library/node@sha256:fixture".into(),node_version:"v24.23.0".into(),
                project_staged_in_linux:true,project_read_only:true,tests_read_only:true,writable_tmpfs:true,network_disabled:true,capabilities_dropped:true,no_new_privileges:true,
                environment_sanitized:true,memory_limit_bytes:268435456,cpu_limit_nanos:1000000000,pids_limit:64,container_cleanup_verified:true,linux_stage_cleanup_verified:true}}
    }

    #[test]
    fn production_backend_identity_is_resolved_once_for_baseline_candidate_and_repair(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let inspection=workspace::inspect_project(&source).unwrap();
        let run=t.path().join("run");let work=run.join("workspace");workspace::copy_project(&source,&work).unwrap();
        let sequences=Arc::new(std::sync::Mutex::new(Vec::new()));let observed=sequences.clone();let stages=Arc::new(AtomicUsize::new(0));let stage_calls=stages.clone();
        let verifier=super::production_verifier_with(Arc::new(move|_,_,_,_,_,_,_,sequence|{
            observed.lock().unwrap().push(sequence);Ok(verified_result(sequence==2))
        }),Arc::new(move|_,_|{stage_calls.fetch_add(1,Ordering::SeqCst);Ok(isolation::staged_fixture())}));
        for sequence in 0..=2{
            verifier(&run,&work,&inspection.test,&source.join("package.json"),&Arc::new(AtomicBool::new(false)),Duration::from_secs(1),sequence).unwrap();
        }
        assert_eq!(*sequences.lock().unwrap(),vec![0,1,2]);assert_eq!(stages.load(Ordering::SeqCst),1);
    }

    #[test]
    fn protected_tests_changed_during_execution_fail_before_model_calls(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let inspection=workspace::inspect_project(&source).unwrap();
        let calls=AtomicUsize::new(0);let run_id=Uuid::new_v4().to_string();
        let view=super::run_workflow(&source,&t.path().join("runs"),"Make answer return 42","local",inspection.test,&inspection.source_manifest_sha256,run_id,None,
            Arc::new(AtomicBool::new(false)),|_,_|{calls.fetch_add(1,Ordering::SeqCst);Ok(r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into())},
            |_,work,_,_,_,_,sequence|{assert_eq!(sequence,0);fs::write(work.join("app.test.js"),"import test from 'node:test';test.skip('weakened',()=>{});\n").unwrap();Ok(verified_result(false))},|_|{});
        assert_eq!(view.status,"FAILED");assert_eq!(view.error.as_deref(),Some("TEST_MANIFEST_CHANGED"));assert_eq!(calls.load(Ordering::SeqCst),0);assert!(view.report.is_none());
    }

    #[test]
    fn completion_rejects_candidate_bytes_changed_during_verification(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let inspection=workspace::inspect_project(&source).unwrap();
        let calls=AtomicUsize::new(0);let run_id=Uuid::new_v4().to_string();
        let view=super::run_workflow(&source,&t.path().join("runs"),"Make answer return 42","local",inspection.test,&inspection.source_manifest_sha256,run_id,None,
            Arc::new(AtomicBool::new(false)),|_,_|Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")}),
            |_,work,_,_,_,_,sequence|{if sequence==1{fs::write(work.join("app.js"),"export function answer(){return 0}\n").unwrap();Ok(verified_result(true))}else{Ok(verified_result(false))}},|_|{});
        assert_eq!(view.status,"FAILED");assert_eq!(view.error.as_deref(),Some("WORKSPACE_CHANGED_DURING_VERIFICATION"));assert!(view.candidate_checkpoint.is_none());assert!(view.evidence.is_none());assert!(view.report.is_none());
    }

    #[test]
    fn model_authored_temp_dependency_is_rejected_before_candidate_testing(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let calls=AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make answer return 42","local",Arc::new(AtomicBool::new(false)),|_,_|Ok(match calls.fetch_add(1,Ordering::SeqCst){
            0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
            1|2=>r#"{"summary":"Use a temporary dependency","changes":[{"path":"app.js","content":"export {answer} from './.dakzo-test-temp/answer.js'\n"},{"path":".dakzo-test-temp/answer.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("only one correction is allowed")
        }));
        assert_eq!(view.status,"FAILED");assert_eq!(view.error.as_deref(),Some("RESERVED_WORKSPACE_PATH"));assert_eq!(view.test_attempts,0);
        assert_eq!(fs::read_to_string(Path::new(view.workspace_path.as_deref().unwrap()).join("app.js")).unwrap(),"export function answer(){return 41}\n");
    }

    #[test]
    fn workflow_plans_edits_tests_and_reports_without_touching_source(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);
        let calls=AtomicUsize::new(0);let cancel=Arc::new(AtomicBool::new(false));
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make answer return 42","qwen2.5-coder:1.5b",cancel,|_,_|{
            Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Return the expected answer","tasks":[{"title":"Fix answer","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Fixed answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")
            })
        });
        assert_eq!(view.status,"COMPLETED");assert_eq!(view.progress,100);assert_eq!(view.test_attempts,1);
        assert_eq!(view.changed_files,vec!["app.js"]);assert!(view.report.as_deref().unwrap().contains("candidate green"));
        assert_eq!(fs::read_to_string(source.join("app.js")).unwrap(),"export function answer(){return 41}\n");
        let workspace=Path::new(view.workspace_path.as_deref().unwrap());
        assert_eq!(fs::read_to_string(workspace.join("app.js")).unwrap(),"export function answer(){return 42}\n");
        assert!(view.logs.iter().any(|line|line.contains("baseline verified red")));
        let run=t.path().join("runs").join(view.run_id.as_deref().unwrap());let candidate=view.candidate_checkpoint.as_deref().unwrap();
        let committed=Command::new("git.exe").arg(format!("--git-dir={}",run.join("checkpoint.git").to_string_lossy())).args(["show",&format!("{candidate}:app.js")]).output().unwrap();
        assert!(committed.status.success());assert_eq!(committed.stdout,b"export function answer(){return 42}\n");
        let report:serde_json::Value=serde_json::from_slice(&fs::read(run.join("completion-report.json")).unwrap()).unwrap();
        assert_eq!(report.pointer("/verification/candidate_checkpoint").and_then(|v|v.as_str()),Some(candidate));
        assert_eq!(report.pointer("/verification/diff_sha256").and_then(|v|v.as_str()),view.evidence.as_ref().map(|e|e.diff_sha256.as_str()));
    }

    #[test]
    fn invalid_edit_response_gets_one_correction_before_any_change_is_applied(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let calls=AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make answer return 42","qwen2.5-coder:3b",Arc::new(AtomicBool::new(false)),|kind,prompt|{
            Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Incomplete batch","changes":[{"path":"app.js","content":"export function answer(){return 0}\n"},{"path":"other.js"}]}"#.into(),
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("CONTENT_MISSING"));r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("only one correction is allowed")
            })
        });
        assert_eq!(view.status,"COMPLETED");assert_eq!(calls.load(Ordering::SeqCst),3);
        assert!(view.logs.iter().any(|line|line.contains("CONTENT_MISSING")&&line.contains("automatic correction")));
        let workspace=Path::new(view.workspace_path.as_deref().unwrap());
        assert_eq!(fs::read_to_string(workspace.join("app.js")).unwrap(),"export function answer(){return 42}\n");
        assert!(!workspace.join("other.js").exists());
    }

    #[test]
    fn initial_and_noop_correction_prompts_keep_concrete_checkpoint_failure_evidence(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let inspection=workspace::inspect_project(&source).unwrap();
        let provider_calls=AtomicUsize::new(0);let test_calls=AtomicUsize::new(0);
        let view=super::run_workflow(&source,&t.path().join("runs"),"Make answer return 42","qwen2.5-coder:3b",inspection.test,&inspection.source_manifest_sha256,Uuid::new_v4().to_string(),None,Arc::new(AtomicBool::new(false)),
            |kind,prompt|Ok(provider::Generation::synthetic(match provider_calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Fix answer","tasks":[{"id":"app","title":"Fix answer","files":["app.js"],"dependencies":[]}]}"#.into(),
                1=>{assert_eq!(kind,"implement");assert!(prompt.contains("\"expected\":\"42\"")&&prompt.contains("\"actual\":\"41\"")&&prompt.contains("assert.equal(answer(),42)")&&prompt.contains("export function answer(){return 41}")&&prompt.contains("READ-ONLY REFERENCE DEPENDENCIES"));r#"{"summary":"No change","changes":[{"path":"app.js","content":"export function answer(){return 41}\n"}]}"#.into()},
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("NO_OP_REPLACEMENT")&&prompt.contains("same concrete failing-test evidence")&&prompt.contains("\"expected\":\"42\"")&&prompt.contains("\"actual\":\"41\"")&&prompt.contains("assert.equal(answer(),42)"));r#"{"summary":"Fix answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("only one no-op correction is allowed") })),
            |_,_,_,_,_,_,_|{let passed=test_calls.fetch_add(1,Ordering::SeqCst)>0;let mut result=verified_result(passed);result.output=if passed{serde_json::json!({"type":"test:pass","data":{"name":"answer"}}).to_string()}else{serde_json::json!({"type":"test:fail","data":{"name":"answer","details":{"error":{"message":"Expected values to be strictly equal","expected":42,"actual":41,"operator":"strictEqual"}}}}).to_string()};Ok(result)},|_|{});
        assert_eq!(view.status,"COMPLETED","{:?}",view.error);assert_eq!(provider_calls.load(Ordering::SeqCst),3);assert_eq!(view.test_attempts,1);
    }

    #[test]
    fn a_second_invalid_edit_response_fails_with_specific_diagnostic_and_applies_nothing(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let calls=AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make answer return 42","qwen2.5-coder:3b",Arc::new(AtomicBool::new(false)),|_,_|{
            Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
                1|2=>r#"{"summary":"No files","changes":[]}"#.into(),
                _=>panic!("only one correction is allowed")
            })
        });
        assert_eq!(view.status,"FAILED");assert_eq!(view.error.as_deref(),Some("EDIT_RESPONSE_CHANGES_EMPTY"));assert_eq!(calls.load(Ordering::SeqCst),3);
        assert_eq!(fs::read_to_string(Path::new(view.workspace_path.as_deref().unwrap()).join("app.js")).unwrap(),"export function answer(){return 41}\n");
        assert!(view.changed_files.is_empty());assert_eq!(view.test_attempts,0);
    }

    #[test]
    fn immutable_test_target_gets_one_correction_before_any_change_is_applied(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let calls=AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make answer return 42","qwen2.5-coder:3b",Arc::new(AtomicBool::new(false)),|kind,prompt|{
            Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Wrong target","changes":[{"path":"app.test.js","content":"changed\n"}]}"#.into(),
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("TEST_MODIFICATION_REJECTED"));r#"{"summary":"Fixed source","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("only one correction is allowed")
            })
        });
        assert_eq!(view.status,"COMPLETED");assert_eq!(calls.load(Ordering::SeqCst),3);
        assert!(view.logs.iter().any(|line|line.contains("TEST_MODIFICATION_REJECTED")&&line.contains("automatic correction")));
    }

    #[test]
    fn protected_plan_target_gets_one_complete_correction_with_exact_allowlist(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let calls=AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make answer return 42","qwen2.5-coder:3b",Arc::new(AtomicBool::new(false)),|kind,prompt|{
            Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>{assert_eq!(kind,"plan");assert!(prompt.contains("ELIGIBLE EDITABLE SOURCE PATHS (JSON)\n[\"app.js\"]"));assert!(prompt.contains("IMMUTABLE TEST PATHS (JSON; NEVER TARGET)\n[\"app.test.js\"]"));assert!(prompt.contains("READ-ONLY REFERENCE PATHS (JSON; NEVER TARGET)\n[\"package.json\"]"));r#"{"summary":"Wrong target","tasks":[{"id":"test","title":"Change expectation","files":["app.test.js"],"dependencies":[]}]}"#.into()},
                1=>{assert_eq!(kind,"plan");assert!(prompt.contains("rejected for exactly this reason: PLAN_TARGET_PROTECTED")&&prompt.contains("Eligible editable source paths: [\"app.js\"]"));r#"{"summary":"Fix source","tasks":[{"id":"app","title":"Fix answer","files":["app.js"],"dependencies":[]}]}"#.into()},
                2=>{assert_eq!(kind,"implement");r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("only one plan correction and one implementation are allowed")
            })
        });
        assert_eq!(view.status,"COMPLETED");assert_eq!(calls.load(Ordering::SeqCst),3);assert_eq!(view.plan.as_ref().unwrap().tasks[0].files,vec!["app.js"]);
        assert!(view.logs.iter().any(|line|line.contains("PLAN_TARGET_PROTECTED")&&line.contains("automatic correction")));
    }

    #[test]
    fn phase2_fixture_requires_three_source_changes_and_preserves_originals(){
        let source=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("phase2-node");
        let before=workspace::inspect_project(&source).unwrap();let original_manifest=before.source_manifest_sha256.clone();let original_tests=before.test.files.clone();
        let t=Temp::new();let calls=AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Make catalog lookup case insensitive, calculate discounted quantity totals, and format order summaries as currency.","qwen2.5-coder:7b",Arc::new(AtomicBool::new(false)),|kind,prompt|{
            match calls.fetch_add(1,Ordering::SeqCst){
                0=>{assert_eq!(kind,"plan");assert!(prompt.contains("src/summary.js"));Ok(r#"{"summary":"Coordinate catalog, pricing, and summary behavior","tasks":[{"id":"catalog","title":"Normalize catalog lookup","files":["src/catalog.js"],"dependencies":[]},{"id":"pricing","title":"Calculate quantity totals","files":["src/pricing.js"],"dependencies":["catalog"]},{"id":"summary","title":"Format the integrated summary","files":["src/summary.js"],"dependencies":["pricing"]}]}"#.into())},
                1=>{assert_eq!(kind,"implement");assert!(prompt.contains("CURRENT TASK 1 OF 3")&&prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/catalog.js"));Ok(r#"{"summary":"Normalize lookup","changes":[{"path":"src/catalog.js","content":"const products = {\n  keyboard: { name: 'Keyboard', price: 80 }\n};\n\nexport function getProduct(id) {\n  return products[id.toLowerCase()];\n}\n"}]}"#.into())},
                2=>{assert_eq!(kind,"implement");assert!(prompt.contains("CURRENT TASK 2 OF 3")&&prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/pricing.js")&&prompt.contains("READ-ONLY FILE: src/catalog.js"));Ok(r#"{"summary":"Calculate totals","changes":[{"path":"src/pricing.js","content":"export function lineTotal(price, quantity, discount) {\n  return price * quantity * (1 - discount);\n}\n"}]}"#.into())},
                3=>{assert_eq!(kind,"implement");assert!(prompt.contains("CURRENT TASK 3 OF 3")&&prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/summary.js")&&prompt.contains("READ-ONLY FILE: src/pricing.js"));Ok(r#"{"summary":"Format summaries","changes":[{"path":"src/summary.js","content":"import { getProduct } from './catalog.js';\nimport { lineTotal } from './pricing.js';\n\nexport function summarizeOrder(productId, quantity, discount) {\n  const product = getProduct(productId);\n  const total = lineTotal(product.price, quantity, discount);\n  return `${product.name} — $${total.toFixed(2)}`;\n}\n"}]}"#.into())},
                _=>panic!("unexpected provider call")
            }
        });
        assert_eq!(view.status,"COMPLETED");assert_eq!(view.changed_files.len(),3);assert_eq!(view.test_attempts,3);assert_eq!(calls.load(Ordering::SeqCst),4);
        assert_eq!((view.current_task.as_deref(),view.task_index,view.task_total),(Some("Format the integrated summary"),3,3));
        assert_eq!(view.changed_files,vec!["src/catalog.js","src/pricing.js","src/summary.js"]);
        let evidence=view.evidence.unwrap();assert!(evidence.baseline.failed>0&&evidence.candidate.passed==evidence.candidate.tests);
        assert!(evidence.tests_immutable&&evidence.source_manifest_verified&&evidence.baseline_isolation.container_cleanup_verified&&evidence.candidate_isolation.container_cleanup_verified);
        assert!(!evidence.baseline_checkpoint.is_empty()&&!evidence.candidate_checkpoint.is_empty()&&evidence.baseline_checkpoint!=evidence.candidate_checkpoint);
        let report:serde_json::Value=serde_json::from_slice(&fs::read(t.path().join("runs").join(view.run_id.as_deref().unwrap()).join("completion-report.json")).unwrap()).unwrap();
        assert_eq!(report["execution_tasks"].as_array().map(Vec::len),Some(3));assert_eq!(report.pointer("/execution_tasks/1/target").and_then(|value|value.as_str()),Some("src/pricing.js"));
        let after=workspace::inspect_project(&source).unwrap();assert_eq!(after.source_manifest_sha256,original_manifest);assert_eq!(after.test.files,original_tests);
    }

    #[test]
    fn failed_candidate_is_diagnosed_repaired_and_retested_once(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);
        let calls=AtomicUsize::new(0);let cancel=Arc::new(AtomicBool::new(false));
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Keep behavior and improve the implementation","qwen2.5-coder:1.5b",cancel,|kind,_|{
            let n=calls.fetch_add(1,Ordering::SeqCst);
            Ok(match n{
                0=>r#"{"summary":"Preserve behavior","tasks":[{"title":"Refine answer","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Initial implementation","changes":[{"path":"app.js","content":"export function answer(){return 0}\n"}]}"#.into(),
                2=>{assert_eq!(kind,"repair");r#"{"summary":"Repaired regression","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into()},
                _=>panic!("unexpected provider call")
            })
        });
        assert_eq!(view.status,"COMPLETED");assert_eq!(view.test_attempts,2);assert_eq!(calls.load(Ordering::SeqCst),3);
        assert!(view.logs.iter().any(|line|line.contains("Diagnosing failed candidate tests")));
        assert!(view.report.as_deref().unwrap().contains("repair attempt"));
    }

    #[test]
    fn regression_restores_task_checkpoint_before_task_specific_retry(){
        let t=Temp::new();let source=t.path().join("source");fs::create_dir(&source).unwrap();
        fs::write(source.join("package.json"),"{\"type\":\"module\",\"scripts\":{\"test\":\"node --test\"}}\n").unwrap();
        fs::write(source.join("app.js"),"export function stable(){return 7}\nexport function answer(){return 41}\n").unwrap();
        fs::write(source.join("app.test.js"),"import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport {stable,answer} from './app.js';\ntest('stable behavior',()=>assert.equal(stable(),7));\ntest('answer behavior',()=>assert.equal(answer(),42));\n").unwrap();
        let inspection=workspace::inspect_project(&source).unwrap();let provider_calls=AtomicUsize::new(0);let test_calls=AtomicUsize::new(0);
        let event=|kind:&str,name:&str,expected:i32,actual:i32|serde_json::json!({"type":kind,"data":{"name":name,"details":{"type":"test","error":{"message":"strict equality","expected":expected,"actual":actual,"operator":"strictEqual"}},"file":"/workspace/app.test.js","line":1}}).to_string();
        let view=super::run_workflow(&source,&t.path().join("runs"),"Fix answer while preserving stable behavior","qwen2.5-coder:3b",inspection.test,&inspection.source_manifest_sha256,Uuid::new_v4().to_string(),None,Arc::new(AtomicBool::new(false)),
            |_,_|Ok(provider::Generation::synthetic(match provider_calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Fix safely","tasks":[{"id":"app","title":"Fix answer","files":["app.js"],"dependencies":[]}] }"#.into(),
                1=>r#"{"summary":"Fix answer but regress stable","changes":[{"path":"app.js","content":"export function stable(){return 0}\nexport function answer(){return 42}\n"}]}"#.into(),
                2=>r#"{"summary":"Preserve both behaviors","changes":[{"path":"app.js","content":"export function stable(){return 7}\nexport function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call") })),
            |_,_,_,_,_,_,_|{let call=test_calls.fetch_add(1,Ordering::SeqCst);let mut result=verified_result(call==3);match call{
                0|2=>{result.passed=false;result.evidence.tests=2;result.evidence.passed=1;result.evidence.failed=1;result.output=format!("{}\n{}",event("test:pass","stable behavior",7,7),event("test:fail","answer behavior",42,41));},
                1=>{result.passed=false;result.evidence.tests=2;result.evidence.passed=1;result.evidence.failed=1;result.output=format!("{}\n{}",event("test:fail","stable behavior",7,0),event("test:pass","answer behavior",42,42));},
                _=>{result.evidence.tests=2;result.evidence.passed=2;result.evidence.failed=0;result.output=format!("{}\n{}",event("test:pass","stable behavior",7,7),event("test:pass","answer behavior",42,42));}
            }Ok(result)},|_|{});
        assert_eq!(view.status,"COMPLETED");assert_eq!(view.test_attempts,3);assert_eq!(provider_calls.load(Ordering::SeqCst),3);assert_eq!(test_calls.load(Ordering::SeqCst),4);
        assert!(view.logs.iter().any(|line|line.contains("restoring its pre-task checkpoint")));assert_eq!(fs::read_to_string(Path::new(view.workspace_path.as_deref().unwrap()).join("app.js")).unwrap(),"export function stable(){return 7}\nexport function answer(){return 42}\n");
    }

    #[test]
    fn workflow_compacts_every_provider_prompt_below_transport_limit(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);fs::write(source.join("large.js"),"x".repeat(20_000)).unwrap();
        let calls=AtomicUsize::new(0);let objective="o".repeat(2_000);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),&objective,"qwen2.5-coder:1.5b",Arc::new(AtomicBool::new(false)),|_,prompt|{
            assert!(prompt.len()<=6*1024,"prompt was {} bytes",prompt.len());
            Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>serde_json::json!({"summary":"s".repeat(1_000),"tasks":[{"id":"app","title":"t".repeat(190),"files":["app.js"],"dependencies":[]}]}).to_string(),
                1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")
            })
        });
        assert_eq!(view.status,"COMPLETED");
    }

    #[test]
    fn workflow_reserves_transport_space_around_relevant_context(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);fs::write(source.join("feature.js"),format!("export const feature = '{}';\n","x".repeat(4_400))).unwrap();
        let objective="feature ".repeat(250);let calls=AtomicUsize::new(0);
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),objective.trim(),"qwen2.5-coder:7b",Arc::new(AtomicBool::new(false)),|_,prompt|{
            assert!(prompt.len()<=6*1024,"prompt was {} bytes",prompt.len());
            Ok(match calls.fetch_add(1,Ordering::SeqCst){0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),_=>panic!("unexpected provider call")})
        });
        assert_eq!(view.status,"COMPLETED");
    }

    #[test]
    fn cancellation_prevents_provider_calls_and_success_publication(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);
        let cancel=Arc::new(AtomicBool::new(true));
        let view=super::run_workflow_for_test(&source,&t.path().join("runs"),"Do work","qwen2.5-coder:1.5b",cancel,|_,_|->Result<String,&'static str>{panic!("provider must not run")});
        assert_eq!(view.status,"CANCELLED");assert!(view.report.is_none());assert!(view.changed_files.is_empty());
    }

    #[test]
    fn controller_publishes_live_run_and_fresh_recovery_rules(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);
        let controller=DevelopmentController::new(t.path().join("runs"));let prepared=controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        let request=StartRequest{api_version:1,authorization_token:prepared.authorization_token.clone(),objective:"Make answer return 42".into(),model:"qwen2.5-coder:1.5b".into()};
        assert_eq!(controller.recover_with(request.clone(),Arc::new(|_,_,_|panic!("not called"))).unwrap_err().code,"RECOVERY_NOT_AVAILABLE");
        let calls=Arc::new(AtomicUsize::new(0));let worker_calls=calls.clone();
        let started=controller.start_with(request.clone(),Arc::new(move|_,_,_|Ok(match worker_calls.fetch_add(1,Ordering::SeqCst){
            0=>r#"{"summary":"Plan","tasks":[{"title":"Fix","files":["app.js"]}]}"#.into(),
            1=>r#"{"summary":"Fixed","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("unexpected call")
        }))).unwrap();
        assert_eq!(started.status,"COPYING");let first_run=started.run_id.clone().unwrap();
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(10);let terminal=loop{
            let view=controller.status();if matches!(view.status.as_str(),"COMPLETED"|"FAILED"|"CANCELLED"){break view}
            assert!(std::time::Instant::now()<deadline);std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(terminal.status,"COMPLETED");assert_eq!(terminal.progress,100);
        assert_eq!(controller.recover_with(request,Arc::new(|_,_,_|panic!("completed runs do not recover"))).unwrap_err().code,"RECOVERY_NOT_AVAILABLE");
        assert_eq!(terminal.run_id.as_deref(),Some(first_run.as_str()));
    }

    #[test]
    fn controller_cancel_interrupts_provider_and_never_reports_completion(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);
        let controller=DevelopmentController::new(t.path().join("runs"));let prepared=controller.prepare(source.to_string_lossy().into_owned()).unwrap();
        let request=StartRequest{api_version:1,authorization_token:prepared.authorization_token,objective:"Keep answer stable".into(),model:"qwen2.5-coder:1.5b".into()};
        controller.start_with(request.clone(),Arc::new(|_,_,cancel|{while !cancel.load(Ordering::Acquire){std::thread::sleep(std::time::Duration::from_millis(5))}Err("CANCELLED")})).unwrap();
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(10);
        while controller.status().status!="PLANNING"{assert!(std::time::Instant::now()<deadline);std::thread::sleep(std::time::Duration::from_millis(10));}
        assert_eq!(controller.prepare(source.to_string_lossy().into_owned()).unwrap_err().code,"DEVELOPMENT_ALREADY_RUNNING");
        assert_eq!(controller.cancel().status,"CANCELLING");
        let terminal=loop{let view=controller.status();if view.status=="CANCELLED"{break view}assert!(std::time::Instant::now()<deadline);std::thread::sleep(std::time::Duration::from_millis(10));};
        assert!(terminal.report.is_none());assert_ne!(terminal.progress,100);let cancelled_run=terminal.run_id.clone().unwrap();
        let calls=Arc::new(AtomicUsize::new(0));let recovery_calls=calls.clone();
        let recovered=controller.recover_with(request,Arc::new(move|_,_,_|Ok(match recovery_calls.fetch_add(1,Ordering::SeqCst){
            0=>r#"{"summary":"Recover","tasks":[{"title":"Preserve answer","files":["app.js"]}]}"#.into(),
            1=>r#"{"summary":"Preserved","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
            _=>panic!("unexpected recovery call")
        }))).unwrap();
        assert_ne!(recovered.run_id.as_deref(),Some(cancelled_run.as_str()));assert_eq!(recovered.recovery_of.as_deref(),Some(cancelled_run.as_str()));
        let recovered_terminal=loop{let view=controller.status();if view.status=="COMPLETED"{break view}assert!(std::time::Instant::now()<deadline);std::thread::sleep(std::time::Duration::from_millis(10));};
        assert_eq!(recovered_terminal.recovery_of.as_deref(),Some(cancelled_run.as_str()));
    }

    #[test]
    fn cancellation_terminates_a_real_active_test_process(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,41);
        fs::write(source.join("slow.test.js"),"import test from 'node:test';test('slow',async()=>{await new Promise(resolve=>setTimeout(resolve,60000))});\n").unwrap();
        let spec=workspace::inspect_project(&source).unwrap().test;let cancel=Arc::new(AtomicBool::new(false));let flag=cancel.clone();
        std::thread::spawn(move||{std::thread::sleep(Duration::from_millis(150));flag.store(true,Ordering::Release);});
        let started=Instant::now();let result=workspace::run_test(&source,&spec,&cancel,Instant::now()+Duration::from_secs(10)).unwrap();
        assert!(result.cancelled);assert!(!result.passed);assert!(started.elapsed()<Duration::from_secs(5));
    }

    #[test]
    fn bundled_demo_is_a_supported_source_project(){
        let t=Temp::new();let controller=DevelopmentController::new(t.path().join("runs"));
        let path=controller.create_demo().unwrap();let inspected=workspace::inspect_project(Path::new(&path)).unwrap();
        assert_eq!(inspected.test.label,"Node test runner - 1 immutable test file(s)");
        assert!(Path::new(&path).join("calculator.test.js").is_file());
    }

    #[test]
    fn provider_deadline_never_exceeds_run_deadline(){
        let now=Instant::now();let run=now+Duration::from_secs(30);
        assert_eq!(super::bounded_provider_deadline(now,run),run);
        let long_run=now+Duration::from_secs(600);assert_eq!(super::bounded_provider_deadline(now,long_run),now+Duration::from_secs(180));
    }

    #[test]
    fn provider_timeouts_identify_the_active_phase(){
        assert_eq!(super::provider_failure("plan","TIMEOUT"),"PLANNING_TIMEOUT");
        assert_eq!(super::provider_failure("implement","TIMEOUT"),"IMPLEMENTATION_TIMEOUT");
        assert_eq!(super::provider_failure("repair","TIMEOUT"),"REPAIR_TIMEOUT");
        assert_eq!(super::provider_failure("plan","TRANSPORT_ERROR"),"TRANSPORT_ERROR");
    }

    #[test]
    fn inference_log_contains_metrics_but_not_generated_source(){
        let secret="export const privateSource = true;";
        let generation=provider::Generation{response:secret.into(),truncated:false,metrics:provider::InferenceMetrics{
            duration_ms:12_345,token_count:77,tokens_per_second:6.24,termination_reason:"stop".into()}};
        let mut view=super::DevelopmentView::default();super::log_inference(&mut view,"planning",&generation,&mut |_|{});
        let line=view.logs.last().unwrap();assert!(line.contains("duration=12345 ms")&&line.contains("tokens=77")&&line.contains("speed=6.24 tokens/sec")&&line.contains("termination=stop"));
        assert!(!line.contains(secret));
    }

    #[test]
    #[ignore = "requires the owner-context Ubuntu-24.04 rootless Podman runtime"]
    fn podman_runtime_completes_complete_red_to_green_workflow(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let inspection=workspace::inspect_project(&source).unwrap();
        let runs=t.path().join("runs");let run_id=Uuid::new_v4().to_string();let calls=AtomicUsize::new(0);let verifier=super::production_verifier();
        let view=super::run_workflow(&source,&runs,"Make answer return 42","qwen2.5-coder:1.5b",inspection.test,&inspection.source_manifest_sha256,run_id.clone(),None,
            Arc::new(AtomicBool::new(false)),|_,_|Ok(match calls.fetch_add(1,Ordering::SeqCst){
                0=>r#"{"summary":"Return the expected answer","tasks":[{"title":"Fix answer","files":["app.js"]}]}"#.into(),
                1=>r#"{"summary":"Fixed answer","changes":[{"path":"app.js","content":"export function answer(){return 42}\n"}]}"#.into(),
                _=>panic!("unexpected provider call")
            }),move|run_root,work,test,probe,cancel,timeout,sequence|verifier(run_root,work,test,probe,cancel,timeout,sequence),|_|{});
        assert_eq!(view.status,"COMPLETED","{:?}",view.error);let evidence=view.evidence.unwrap();
        assert_eq!(evidence.baseline.failed,1);assert_eq!(evidence.candidate.passed,1);assert!(evidence.tests_immutable&&evidence.source_manifest_verified);
        for isolation in [&evidence.baseline_isolation,&evidence.candidate_isolation]{
            assert_eq!(isolation.mechanism,"Rootless Podman in WSL 2");assert!(isolation.rootless&&isolation.project_staged_in_linux&&isolation.project_read_only&&isolation.tests_read_only);
            assert!(isolation.writable_tmpfs&&isolation.network_disabled&&isolation.capabilities_dropped&&isolation.no_new_privileges&&isolation.environment_sanitized);
            assert_eq!(isolation.memory_limit_bytes,268435456);assert_eq!(isolation.cpu_limit_nanos,1000000000);assert_eq!(isolation.pids_limit,64);
            assert!(isolation.container_cleanup_verified&&isolation.linux_stage_cleanup_verified);assert_eq!(isolation.node_version,"v24.23.0");
        }
        let evidence_root=runs.join(&run_id).join("execution-evidence");
        for file in ["podman-backend.json","test-0.inspect.json","test-0.stdout","test-0.stderr","test-0.preflight.json","test-0.containment.json","test-1.inspect.json","test-1.stdout","test-1.stderr","test-1.preflight.json","test-1.containment.json"]{assert!(evidence_root.join(file).is_file(),"missing {file}");}
        assert_eq!(fs::read_to_string(source.join("app.js")).unwrap(),"export function answer(){return 41}\n");
    }

    #[test]
    #[ignore = "requires installed qwen2.5-coder:3b (or DAKZO_OWNER_ACCEPTANCE_MODEL=qwen2.5-coder:7b), real Ollama, and owner-context production Podman"]
    fn owner_qwen3b_sequential_phase2_in_production_podman(){
        let source=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("tests").join("fixtures").join("phase2-node");
        let model=std::env::var("DAKZO_OWNER_ACCEPTANCE_MODEL").unwrap_or_else(|_|"qwen2.5-coder:3b".into());
        assert!(matches!(model.as_str(),"qwen2.5-coder:3b"|"qwen2.5-coder:7b"),"owner acceptance model must be the default 3b or stronger installed 7b model");
        let request_timeout=if model=="qwen2.5-coder:7b"{Duration::from_secs(300)}else{Duration::from_secs(180)};
        let inspection=workspace::inspect_project(&source).unwrap();let original_manifest=inspection.source_manifest_sha256.clone();let t=Temp::new();let cancel=Arc::new(AtomicBool::new(false));let provider_cancel=cancel.clone();let deadline=Instant::now()+super::WORKFLOW_TIMEOUT;let generation_model=model.clone();
        provider::ensure_model_available(&model,&cancel).unwrap();let verifier=super::production_verifier();
        let view=super::run_workflow(&source,&t.path().join("runs"),"Make catalog lookup case insensitive, calculate discounted quantity totals, and format order summaries as currency.",&model,inspection.test,&inspection.source_manifest_sha256,Uuid::new_v4().to_string(),None,cancel,
            move|kind,prompt|provider::generate(&generation_model,kind,prompt,&provider_cancel,(Instant::now()+request_timeout).min(deadline)),
            move|run_root,work,test,probe,cancel,timeout,sequence|verifier(run_root,work,test,probe,cancel,timeout,sequence),|view|println!("status={} progress={} task={}/{} phase={}",view.status,view.progress,view.task_index,view.task_total,view.phase));
        assert_eq!(view.status,"COMPLETED","error={:?} logs={:?}",view.error,view.logs);assert_eq!(view.changed_files,vec!["src/catalog.js","src/pricing.js","src/summary.js"]);assert_eq!(view.task_total,3);
        let evidence=view.evidence.unwrap();assert_eq!(evidence.candidate.passed,3);assert_eq!(evidence.candidate.failed,0);assert!(evidence.candidate_isolation.rootless&&evidence.candidate_isolation.container_cleanup_verified&&evidence.candidate_isolation.linux_stage_cleanup_verified);
        assert!(workspace::verify_source_manifest(&source,&original_manifest).unwrap());
    }

    #[test]
    fn immutable_tests_and_checkpoint_rollback_are_enforced(){
        let t=Temp::new();let source=t.path().join("source");node_fixture(&source,42);let inspection=workspace::inspect_project(&source).unwrap();
        let run=t.path().join("run");let work=run.join("workspace");workspace::copy_project(&source,&work).unwrap();let points=checkpoint::Checkpoints::create(&work,&run).unwrap();
        let protected=inspection.test.files.iter().map(|f|f.path.to_ascii_lowercase()).collect();
        let weakened=provider::FileChange{path:"app.test.js".into(),content:"import test from 'node:test';test.skip('disabled',()=>{});\n".into()};
        assert_eq!(workspace::apply_changes_protected(&work,&[weakened],&protected).unwrap_err().code(),"TEST_MODIFICATION_REJECTED");
        workspace::apply_changes(&work,&[provider::FileChange{path:"app.js".into(),content:"export function answer(){return 42}\n".into()}]).unwrap();
        let candidate=points.candidate(&work).unwrap();assert_ne!(candidate.commit,points.baseline);assert!(!candidate.diff.is_empty());
        points.rollback(&work).unwrap();assert_eq!(fs::read_to_string(work.join("app.js")).unwrap(),"export function answer(){return 41}\n");
    }

    #[cfg(windows)]
    #[test]
    fn checkpoint_accepts_desktop_canonical_extended_length_paths(){
        let t=Temp::new();
        let run=t.path().join("development-runs").join("00000000-0000-0000-0000-000000000000");
        let work=run.join("workspace");fs::create_dir_all(&work).unwrap();
        fs::write(work.join("app.js"),"export function answer(){return 41}\n").unwrap();
        let canonical_run=fs::canonicalize(&run).unwrap();let canonical_work=fs::canonicalize(&work).unwrap();
        assert!(canonical_run.to_string_lossy().starts_with(r"\\?\"));
        let points=checkpoint::Checkpoints::create(&canonical_work,&canonical_run).unwrap();
        fs::write(canonical_work.join("app.js"),"export function answer(){return 42}\n").unwrap();
        let candidate=points.candidate(&canonical_work).unwrap();assert_ne!(candidate.commit,points.baseline);
        points.rollback(&canonical_work).unwrap();
        assert_eq!(fs::read_to_string(canonical_work.join("app.js")).unwrap(),"export function answer(){return 41}\n");
    }

    #[test]
    fn failed_git_diagnostic_is_retained_in_application_logs(){
        let mut view=super::DevelopmentView::default();
        let error=workspace::WorkspaceError::with_diagnostic("GIT_CHECKPOINT_FAILED","Git diagnostic: command=git add; exit=128; stderr=fatal: synthetic".into());
        let terminal=super::failed_workspace(&mut view,&error,&mut |_|{});
        assert_eq!(terminal.error.as_deref(),Some("GIT_CHECKPOINT_FAILED"));
        assert!(terminal.logs.iter().any(|line|line=="Git diagnostic: command=git add; exit=128; stderr=fatal: synthetic"));
    }

    #[test]
    fn startup_recovers_durable_interrupted_run_without_replay(){
        let t=Temp::new();let runs=t.path().join("runs");let run_id=Uuid::new_v4().to_string();let root=runs.join(&run_id);let work=root.join("workspace");fs::create_dir_all(&work).unwrap();
        let source=t.path().join("source");node_fixture(&source,42);
        let record=serde_json::json!({"schema":1,"run_id":run_id,"project_path":source,"workspace_path":work,"objective":"repair","model":"local","recovery_of":null});
        fs::write(root.join("active-run.json"),serde_json::to_vec_pretty(&record).unwrap()).unwrap();
        let controller=DevelopmentController::new(runs);let interrupted=controller.status();assert_eq!(interrupted.status,"FAILED");assert_eq!(interrupted.error.as_deref(),Some("INTERRUPTED_RUN_RECOVERED"));
        let prepared=controller.prepare(source.to_string_lossy().into_owned()).unwrap();assert_eq!(controller.status().status,"FAILED");assert!(controller.authorization_matches(&prepared.authorization_token,&prepared.canonical_path));
    }
}
