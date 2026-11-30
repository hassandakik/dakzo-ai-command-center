//! Phase 9D: one owner-armed GUI session for the accepted AI proposal.
//! Uses the existing exact patch journal and fixed CPython validation.
//! No arbitrary paths from IPC; no new model request or real-project edit.
use super::{R,plain,read_plain,write_new,ensure_dir,run_ok,commit_ok,hash_ok,rejected,sha,
    accepted_input,review as review_proposal,Report as ProposalReport,Candidate,TARGET,FILES,MAX_REPORT,
    preimage,postimage,save_hashed,read_hashed};
use super::super::super as validation;
use super::super::super::super as edit;
use crate::patch_dashboard::{Action,View,Summary,ValidationView,TestView};
use serde::{Deserialize,Serialize};
use std::{fs,path::{Path,PathBuf},sync::{Arc,mpsc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const PROPOSAL_RUN:&str="abbb11c73b7e464496fa4fe65b0e7522";
const PROPOSAL_HASH:&str="f3fd333f1c58c334621e86f5f039033834212cb25e9e6f0a52e373d73d2a3012";
const PYTHON_HASH:&str="03168c01b7b7491423350e82c26fee71f35b43694d1319d3c668bda6903a0c38";
const SCOPE:&str="one verified AI test patch in a fresh disposable GUI workspace";
const CONFIG:&str="gui-config.json";
const CONFIG_HASH:&str="gui-config.sha256";
const VALIDATE_INTENT:&str="gui-validation-started.json";
const VALIDATE_REPORT:&str="gui-validation-evidence.json";
const VALIDATE_HASH:&str="gui-validation-evidence.sha256";

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Evidence{
    proposal_run_id:String,proposal_sha256:String,original_failed_sha256:String,prior_validation_sha256:String,
    fallback_run_id:String,fallback_sha256:String,candidate:Candidate
}
fn evidence(r:&ProposalReport,h:&str,fallback:&str,fallback_hash:&str)->R<Evidence>{
    if r.status!="PROPOSAL_VERIFIED"||r.checks_passed!=4||r.total_checks!=4||!hash_ok(h)||
        !run_ok(fallback)||!hash_ok(fallback_hash)||r.source_edit_authorized||r.patch_applied{
        return Err(rejected().into())
    }
    let c=r.candidate.clone().ok_or_else(rejected)?;
    if c.target!=TARGET||c.added_lines.len()!=2{return Err(rejected().into())}
    // The candidate bytes are reconstructed from actual model lines.
    let proposed=format!("{}\n\n{}\n{}\n",preimage(),c.added_lines[0],c.added_lines[1]);
    if proposed!=postimage()||sha(proposed.as_bytes())!=c.postimage_sha256||
        sha(preimage().as_bytes())!=c.preimage_sha256{return Err(rejected().into())}
    Ok(Evidence{proposal_run_id:r.config.run_id.clone(),proposal_sha256:h.into(),
        original_failed_sha256:r.config.prior_failure.evidence_sha256.clone(),
        prior_validation_sha256:r.config.parent.validation_evidence_sha256.clone(),
        fallback_run_id:fallback.into(),fallback_sha256:fallback_hash.into(),candidate:c})
}
fn accepted(app:&Path)->R<Evidence>{
    plain(app,true)?;
    let repo=app.join("repository-lab");let patches=app.join("patch-lab");
    let validations=app.join("validation-lab");let legacy=app.join("proposal-lab");let base=app.join("code-proposal-lab");
    plain(&base,true)?;
    let(r,h)=review_proposal(&base.join(PROPOSAL_RUN),PROPOSAL_RUN,
        ||accepted_input(&repo,&patches,&validations,&legacy))?;
    if h!=PROPOSAL_HASH{return Err(rejected().into())}
    evidence(&r,&h,edit::ACCEPTED_PARENT,edit::ACCEPTED_HASH)
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{
    schema:u32,scope:String,run_id:String,implementation_commit:String,evidence:Evidence,
    patch_plan_sha256:String,python_exe_sha256:String,validation_harness_sha256:String,
    real_project_write_authorized:bool
}
impl Config{
    fn new(run:&str,commit:&str,e:&Evidence,p:&edit::Plan,plan_hash:&str,python_hash:&str)->R<Self>{
        if !run_ok(run)||!commit_ok(commit)||!hash_ok(plan_hash)||!hash_ok(python_hash)||
            run==e.proposal_run_id||p.run_id!=run||p.implementation_commit!=commit||
            p.target!=e.candidate.target||p.unified_diff!=e.candidate.unified_diff||
            p.preimage_sha256!=e.candidate.preimage_sha256||p.postimage_sha256!=e.candidate.postimage_sha256||
            p.parent.fallback_run_id!=e.fallback_run_id||p.parent.fallback_evidence_sha256!=e.fallback_sha256{
            return Err(rejected().into())
        }
        Ok(Self{schema:1,scope:SCOPE.into(),run_id:run.into(),implementation_commit:commit.into(),
            evidence:e.clone(),patch_plan_sha256:plan_hash.into(),python_exe_sha256:python_hash.into(),
            validation_harness_sha256:sha(validation::HARNESS.as_bytes()),real_project_write_authorized:false})
    }
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Intent{
    schema:u32,run_id:String,approved_config_sha256:String,apply_evidence_sha256:String,
    patched_payload_sha256:String,python_exe_sha256:String
}
impl Intent{
    fn new(c:&Config,h:&str,a:&str,s:&validation::CaseSpec)->Self{
        Self{schema:1,run_id:c.run_id.clone(),approved_config_sha256:h.into(),apply_evidence_sha256:a.into(),
            patched_payload_sha256:s.payload_sha256.clone(),python_exe_sha256:c.python_exe_sha256.clone()}
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct ValidationEvidence{
    schema:u32,intent:Intent,status:String,result:validation::Part,
    workspace_unchanged:bool,parent_unchanged:bool,direct_process_exited:bool,
    process_tree_containment_verified:bool,network_isolation_verified:bool,real_project_write_authorized:bool
}
impl ValidationEvidence{
    fn new(i:Intent,p:validation::Part)->Self{
        Self{schema:1,intent:i,status:if p.classification=="EXPECTED_PASS"{"VALIDATION_VERIFIED"}else{"VALIDATION_FAILED"}.into(),
            result:p,workspace_unchanged:true,parent_unchanged:true,direct_process_exited:true,
            process_tree_containment_verified:false,network_isolation_verified:false,real_project_write_authorized:false}
    }
}
fn patched_spec()->R<validation::CaseSpec>{Ok(validation::spec("patched",&validation::sources("patched")?)?.0)}
fn actual_payload(dir:&Path)->R<(validation::CaseSpec,validation::Payload)>{
    edit::check_workspace(dir,true)?;
    let mut files=Vec::new();
    for(p,_)in FILES{files.push((p,String::from_utf8(read_plain(&dir.join("workspace").join(p),edit::MAX_FILE)?)?));}
    validation::spec("patched",&files)
}
struct Snapshot{
    config:Config,config_hash:String,plan:edit::Plan,state:edit::State,validation:Option<(ValidationEvidence,String)>
}
fn inspect(dir:&Path,run:&str,repo:&Path,e:&Evidence)->R<Snapshot>{
    if !run_ok(run){return Err(rejected().into())}plain(dir,true)?;
    let(c,h):(Config,String)=read_hashed(dir,CONFIG,CONFIG_HASH)?;
    let(p,ph,state)=edit::review(&dir.join("patch"),run,repo,&e.fallback_run_id,&e.fallback_sha256)?;
    if c!=Config::new(run,&c.implementation_commit,e,&p,&ph,&c.python_exe_sha256)?{return Err(rejected().into())}
    let val=if edit::all_absent(dir,&[VALIDATE_INTENT,VALIDATE_REPORT,VALIDATE_HASH])?{None}else{
        let a=match &state{edit::State::Applied(a)|edit::State::RolledBack(a,_)=>a,_=>return Err(rejected().into())};
        let s=patched_spec()?;let expected=Intent::new(&c,&h,a,&s);
        if read_plain(&dir.join(VALIDATE_INTENT),MAX_REPORT)?!=serde_json::to_vec_pretty(&expected)?{return Err(rejected().into())}
        let(v,vh):(ValidationEvidence,String)=read_hashed(dir,VALIDATE_REPORT,VALIDATE_HASH)?;
        if !v.result.valid(&s)||v!=ValidationEvidence::new(expected,v.result.clone()){return Err(rejected().into())}
        Some((v,vh))
    };
    Ok(Snapshot{config:c,config_hash:h,plan:p,state,validation:val})
}
// Phase 9E binds the accepted complete GUI run without reopening authority.
#[cfg(test)]
pub(in crate::repository_lab) fn verify_real_edit_parent(app:&Path)->R<()>{
    const RUN:&str="b768ee13950c449db13d5a50dbb39d5c";
    let e=accepted(app)?;
    let base=app.join("patch-dashboard-lab");plain(&base,true)?;
    let s=inspect(&base.join(RUN),RUN,&app.join("repository-lab"),&e)?;
    if s.config_hash!="97937bd89da8580d267db2a1fbefc319ee2c0083dbfd5729ce9e2ee5a4514563"||
        s.config.patch_plan_sha256!="feeb9757318e370f87df7b9d2e5272baf17f4042b43cf9f7005d0df3f61e427b"||
        s.state!=edit::State::RolledBack("b584a81b2a3715eec321301f076814cc4e30fd43980ab752bbaf0f8428dd5473".into(),
            "ef194bfe76c0d0a5c411fe9f4ffa8a8a41be697ad0e6ca1ad33e51250e5de71f".into())||
        !s.validation.as_ref().is_some_and(|(v,h)|v.status=="VALIDATION_VERIFIED"&&
            h=="718474303188926af492ccd5c6a896ec669ddee35322a525c7f73a3ed8adb51f"){
        return Err(rejected().into())
    }
    Ok(())
}
fn prepare(dir:&Path,run:&str,commit:&str,repo:&Path,e:&Evidence,python_hash:&str)->R<Snapshot>{
    fs::create_dir(dir)?;plain(dir,true)?;
    let(p,ph)=edit::preview(&dir.join("patch"),run,commit,repo,&e.fallback_run_id,&e.fallback_sha256)?;
    let c=Config::new(run,commit,e,&p,&ph,python_hash)?;
    save_hashed(dir,CONFIG,CONFIG_HASH,&c)?;
    inspect(dir,run,repo,e)
}
fn permits(s:&Snapshot,a:Action)->bool{
    match a{
        Action::Apply=>s.state==edit::State::Preview,
        Action::Validate=>matches!(&s.state,edit::State::Applied(_))&&s.validation.is_none(),
        Action::Rollback=>matches!(&s.state,edit::State::Applied(_))
    }
}
fn perform<L,F>(dir:&Path,run:&str,repo:&Path,approval:&str,action:Action,cancel:&AtomicBool,mut load:L,mut execute:F)->R<Snapshot>
where L:FnMut()->R<Evidence>,F:FnMut(&Path,&validation::Payload,&str)->R<validation::Observation>{
    let e=load()?;let s=inspect(dir,run,repo,&e)?;
    if approval!=s.config_hash||!permits(&s,action)||cancel.load(Ordering::Acquire){return Err(rejected().into())}
    let patch=dir.join("patch");let p=&s.plan;let c=&s.config;
    match action{
        Action::Apply|Action::Rollback=>{
            // 9A's writer constructs the exact byte-identical approved
            // postimage; Config binds that plan to the literal AI proposal.
            // Once replacement begins, stop cannot undo it.
            edit::mutate(&patch,run,&c.implementation_commit,repo,&e.fallback_run_id,&e.fallback_sha256,
                &c.patch_plan_sha256,action==Action::Rollback)?;
        },
        Action::Validate=>{
            let edit::State::Applied(a)=&s.state else{return Err(rejected().into())};
            let(spec,payload)=actual_payload(&patch)?;
            if spec!=patched_spec()?||spec.manifest_sha256!=p.after_manifest_sha256{return Err(rejected().into())}
            let i=Intent::new(c,approval,a,&spec);
            write_new(&dir.join(VALIDATE_INTENT),&serde_json::to_vec_pretty(&i)?)?;
            if cancel.load(Ordering::Acquire){return Err(rejected().into())}
            let o=execute(&patch.join("workspace"),&payload,&c.python_exe_sha256)?;
            if cancel.load(Ordering::Acquire)||actual_payload(&patch)?.0!=spec||load()?!=e{return Err(rejected().into())}
            let(p_after,h_after,state)=edit::review(&patch,run,repo,&e.fallback_run_id,&e.fallback_sha256)?;
            if p_after!=*p||h_after!=c.patch_plan_sha256||state!=s.state{return Err(rejected().into())}
            let result=validation::Part::new(&spec,o)?;
            let v=ValidationEvidence::new(i,result);
            // If stop arrives before terminal publication, leave the intent
            // incomplete rather than claiming successful validation.
            if cancel.load(Ordering::Acquire){return Err(rejected().into())}
            save_hashed(dir,VALIDATE_REPORT,VALIDATE_HASH,&v)?;
        }
    }
    if load()?!=e{return Err(rejected().into())}
    inspect(dir,run,repo,&e)
}
fn projection(s:&Snapshot,review_only:bool,closed:bool)->View{
    let(a,r)=match &s.state{
        edit::State::Preview=>(None,None),edit::State::Applied(a)=>(Some(a.clone()),None),
        edit::State::RolledBack(a,r)=>(Some(a.clone()),Some(r.clone()))
    };
    let validation=s.validation.as_ref().map(|(v,h)|{
        let parsed=v.result.parsed.as_ref();
        ValidationView{status:v.status.clone(),syntax_ok:parsed.is_some_and(|p|p.syntax_ok),
            exit_code:v.result.observation.exit_code,elapsed_ms:v.result.observation.elapsed_ms,
            tests:parsed.map(|p|p.tests.iter().map(|t|TestView{name:t.name.clone(),passed:t.passed}).collect()).unwrap_or_default(),
            evidence_sha256:h.clone()}
    });
    let status=match &s.state{
        edit::State::Preview=>"PREVIEW_READY",edit::State::Applied(_)=>validation.as_ref().map(|v|v.status.as_str()).unwrap_or("APPLIED_VERIFIED"),
        edit::State::RolledBack(_,_)=>"ROLLED_BACK_VERIFIED"
    }.to_owned();
    let enabled=!review_only&&!closed;
    View{run_id:s.config.run_id.clone(),status,review_only,authorization_closed:!enabled||r.is_some(),
        can_apply:enabled&&permits(s,Action::Apply),can_validate:enabled&&permits(s,Action::Validate),
        can_rollback:enabled&&permits(s,Action::Rollback),error:None,
        summary:Some(Summary{proposal_run_id:s.config.evidence.proposal_run_id.clone(),proposal_sha256:s.config.evidence.proposal_sha256.clone(),
            original_failed_sha256:s.config.evidence.original_failed_sha256.clone(),prior_validation_sha256:s.config.evidence.prior_validation_sha256.clone(),
            approval_sha256:s.config_hash.clone(),plan_sha256:s.config.patch_plan_sha256.clone(),
            target:s.plan.target.clone(),unified_diff:s.plan.unified_diff.clone(),preimage_sha256:s.plan.preimage_sha256.clone(),
            postimage_sha256:s.plan.postimage_sha256.clone(),current_manifest_sha256:if matches!(&s.state,edit::State::Applied(_)){
                s.plan.after_manifest_sha256.clone()}else{s.plan.before_manifest_sha256.clone()},
            apply_sha256:a,rollback_sha256:r,validation})}
}
fn uncertain(run:&str,review_only:bool)->View{
    View{run_id:run.into(),status:"UNCERTAIN".into(),review_only,authorization_closed:true,
        can_apply:false,can_validate:false,can_rollback:false,summary:None,error:Some("PATCH_WORKFLOW_EVIDENCE_REJECTED_OR_INCOMPLETE".into())}
}
struct Active{cancel:Arc<AtomicBool>,rx:mpsc::Receiver<Result<View,()>>}
pub(crate) struct Lab{app:PathBuf,dir:PathBuf,python:Option<PathBuf>,view:View,closed:bool,active:Option<Active>}
impl Lab{
    pub(crate) fn open(main:&Path)->R<Option<Self>>{
        let run=std::env::var_os("DAKZO_PATCH_UI_RUN");let mode=std::env::var_os("DAKZO_PATCH_UI_MODE");
        let any=std::env::vars_os().any(|(k,_)|k.to_string_lossy().to_ascii_uppercase().starts_with("DAKZO_PATCH_UI_"));
        if !any{return Ok(None)}
        if !cfg!(all(windows,debug_assertions)){return Err(rejected().into())}
        let run=run.ok_or_else(rejected)?.into_string().map_err(|_|rejected())?;
        let mode=mode.ok_or_else(rejected)?.into_string().map_err(|_|rejected())?;
        if !run_ok(&run){return Err(rejected().into())}
        for(k,_)in std::env::vars_os(){
            let k=k.to_string_lossy().to_ascii_uppercase();
            if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||k.starts_with("DAKZO_REPO_LAB_")||
                k.starts_with("DAKZO_REPO_LIVE_")||k.starts_with("DAKZO_REAL_")||k.starts_with("DAKZO_VALIDATION_")||
                k.starts_with("DAKZO_PROPOSAL_")||k.starts_with("DAKZO_CODE_PROPOSAL_")||
                k.starts_with("DAKZO_PATCH_")&&!matches!(k.as_str(),"DAKZO_PATCH_UI_RUN"|"DAKZO_PATCH_UI_MODE"|"DAKZO_PATCH_UI_COMMIT"|"DAKZO_PATCH_UI_PYTHON"){
                return Err(rejected().into())
            }
        }
        let app=main.parent().ok_or_else(rejected)?.to_path_buf();let base=app.join("patch-dashboard-lab");let dir=base.join(&run);
        let repo=app.join("repository-lab");
        if mode=="review"{
            if std::env::var_os("DAKZO_PATCH_UI_PYTHON").is_some()||std::env::var_os("DAKZO_PATCH_UI_COMMIT").is_some(){return Err(rejected().into())}
            let v=(||->R<View>{plain(&base,true)?;let e=accepted(&app)?;let s=inspect(&dir,&run,&repo,&e)?;
                if s.config.python_exe_sha256!=PYTHON_HASH{return Err(rejected().into())}Ok(projection(&s,true,true))})()
                .unwrap_or_else(|_|uncertain(&run,true));
            return Ok(Some(Self{app,dir,python:None,view:v,closed:true,active:None}))
        }
        if mode!="live"{return Err(rejected().into())}
        let commit=std::env::var("DAKZO_PATCH_UI_COMMIT")?;
        let python=PathBuf::from(std::env::var_os("DAKZO_PATCH_UI_PYTHON").ok_or_else(rejected)?);
        if validation::python_hash(&python)?!=PYTHON_HASH{return Err(rejected().into())}
        let e=accepted(&app)?;ensure_dir(&base)?;
        let s=prepare(&dir,&run,&commit,&repo,&e,PYTHON_HASH)?;
        if accepted(&app)?!=e{return Err(rejected().into())}
        Ok(Some(Self{app,dir,python:Some(python),view:projection(&s,false,false),closed:false,active:None}))
    }
    pub(crate) fn start(&mut self,run:&str,approval:&str,action:Action)->R<()>{
        let allowed=match action{Action::Apply=>self.view.can_apply,Action::Validate=>self.view.can_validate,Action::Rollback=>self.view.can_rollback};
        if self.closed||self.view.review_only||self.active.is_some()||!allowed||run!=self.view.run_id||
            !hash_ok(approval)||self.view.summary.as_ref().map(|s|s.approval_sha256.as_str())!=Some(approval){return Err(rejected().into())}
        let app=self.app.clone();let dir=self.dir.clone();let run=run.to_owned();let approval=approval.to_owned();
        let python=self.python.clone().ok_or_else(rejected)?;let repo=app.join("repository-lab");
        let(tx,rx)=mpsc::channel();let flag=Arc::new(AtomicBool::new(false));let cancel=flag.clone();
        let thread=std::thread::Builder::new().name("patch-dashboard-operation".into()).spawn(move||{
            let result=perform(&dir,&run,&repo,&approval,action,&cancel,||accepted(&app),|cwd,p,h|
                validation::execute_python_cancel(&python,h,cwd,p,&cancel)).map(|s|projection(&s,false,false)).map_err(|_|());
            let _=tx.send(result);
        });
        if thread.is_err(){self.closed=true;self.view=uncertain(&self.view.run_id,false);return Err(rejected().into())}
        self.active=Some(Active{cancel:flag,rx});
        self.view.status=match action{Action::Apply=>"APPLYING",Action::Validate=>"VALIDATING",Action::Rollback=>"ROLLING_BACK"}.into();
        self.disable();Ok(())
    }
    fn disable(&mut self){self.view.can_apply=false;self.view.can_validate=false;self.view.can_rollback=false;}
    pub(crate) fn view(&self)->View{self.view.clone()}
    pub(crate) fn cancel(&mut self){
        if self.view.review_only{return}
        self.closed=true;self.disable();self.view.authorization_closed=true;
        if let Some(a)=&self.active{a.cancel.store(true,Ordering::Release);self.view.status="STOP_REQUESTED".into()}
    }
    pub(crate) fn poll(&mut self){
        let result=match &self.active{
            None=>return,Some(a)=>match a.rx.try_recv(){Ok(r)=>r,Err(mpsc::TryRecvError::Empty)=>return,Err(_)=>Err(())}
        };
        self.active.take();
        match result{
            Ok(v)=>self.view=v,
            Err(_)=>{self.closed=true;self.view=uncertain(&self.view.run_id,false)}
        }
        if self.closed{self.disable();self.view.authorization_closed=true}
    }
    pub(crate) fn shutdown(&mut self){
        self.cancel();let until=Instant::now()+Duration::from_secs(2);
        while self.active.is_some()&&Instant::now()<until{self.poll();std::thread::sleep(Duration::from_millis(20))}
    }
}
impl Drop for Lab{fn drop(&mut self){self.shutdown()}}
#[cfg(test)]
mod tests{
    use super::*;
    use super::super::tests::{setup,answer};
    use super::super::super::tests::mock_route;
    use uuid::Uuid;
    fn id()->String{Uuid::new_v4().simple().to_string()}
    struct Fixture{
        _guard:super::super::super::super::super::tests::Fixture,repo:PathBuf,dir:PathBuf,run:String,e:Evidence
    }
    impl Fixture{
        fn new()->Self{
            let(base,i,guard)=setup();let proposal=id();let(r,h)=super::super::capture(&base.join(&proposal),&proposal,&"a".repeat(40),
                ||Ok(i.clone()),|route,_,_,_,sent|mock_route(route,sent,answer())).unwrap();
            let e=evidence(&r,&h,&guard.parent,&guard.parent_hash).unwrap();
            let run=id();Self{dir:base.join(&run),repo:base,run,e,_guard:guard}
        }
        fn prepare(&self)->Snapshot{prepare(&self.dir,&self.run,&"b".repeat(40),&self.repo,&self.e,&"f".repeat(64)).unwrap()}
        fn inspect(&self)->R<Snapshot>{inspect(&self.dir,&self.run,&self.repo,&self.e)}
        fn action(&self,h:&str,a:Action)->R<Snapshot>{
            perform(&self.dir,&self.run,&self.repo,h,a,&AtomicBool::new(false),||Ok(self.e.clone()),
                |_,p,_|Ok(validation::tests::mock(p)))
        }
    }
    #[test]fn graphical_lifecycle_binds_proposal_and_restores_bytes(){
        let f=Fixture::new();let s=f.prepare();let h=s.config_hash.clone();assert!(projection(&s,false,false).can_apply);
        let s=f.action(&h,Action::Apply).unwrap();assert!(projection(&s,false,false).can_validate);
        let s=f.action(&h,Action::Validate).unwrap();assert_eq!(projection(&s,false,false).status,"VALIDATION_VERIFIED");
        let s=f.action(&h,Action::Rollback).unwrap();let v=projection(&s,true,true);
        assert_eq!(v.status,"ROLLED_BACK_VERIFIED");assert!(v.authorization_closed&&!v.can_apply&&!v.can_validate&&!v.can_rollback);
        let sum=v.summary.unwrap();assert_eq!(sum.current_manifest_sha256,s.plan.before_manifest_sha256);
        assert_eq!(sum.validation.unwrap().status,"VALIDATION_VERIFIED");
        assert_eq!(fs::read(f.dir.join("patch/workspace").join(TARGET)).unwrap(),preimage().as_bytes());
        assert!(f.action(&h,Action::Apply).is_err());
    }
    #[test]fn wrong_approval_and_wrong_order_block_mutation(){
        let f=Fixture::new();let s=f.prepare();assert!(f.action(&"0".repeat(64),Action::Apply).is_err());
        assert!(f.action(&s.config_hash,Action::Validate).is_err());assert!(f.action(&s.config_hash,Action::Rollback).is_err());
        assert_eq!(f.inspect().unwrap().state,edit::State::Preview);
    }
    #[test]fn failed_validation_preserved_and_rollback_available(){
        let f=Fixture::new();let h=f.prepare().config_hash;f.action(&h,Action::Apply).unwrap();
        let s=perform(&f.dir,&f.run,&f.repo,&h,Action::Validate,&AtomicBool::new(false),||Ok(f.e.clone()),|_,p,_|{
            let mut o=validation::tests::mock(p);o.exit_code=1;Ok(o)
        }).unwrap();let v=projection(&s,false,false);assert_eq!(v.status,"VALIDATION_FAILED");assert!(v.can_rollback&&!v.can_validate);
        let s=f.action(&h,Action::Rollback).unwrap();assert_eq!(projection(&s,true,true).summary.unwrap().validation.unwrap().status,"VALIDATION_FAILED");
    }
    #[test]fn stop_before_action_or_during_validation_cannot_publish_success(){
        let f=Fixture::new();let h=f.prepare().config_hash;let cancel=AtomicBool::new(true);
        assert!(perform(&f.dir,&f.run,&f.repo,&h,Action::Apply,&cancel,||Ok(f.e.clone()),|_,_,_|panic!("no execution")).is_err());
        f.action(&h,Action::Apply).unwrap();cancel.store(false,Ordering::Release);
        assert!(perform(&f.dir,&f.run,&f.repo,&h,Action::Validate,&cancel,||Ok(f.e.clone()),|_,p,_|{
            cancel.store(true,Ordering::Release);Ok(validation::tests::mock(p))
        }).is_err());
        assert!(f.dir.join(VALIDATE_INTENT).exists()&&!f.dir.join(VALIDATE_REPORT).exists());assert!(f.inspect().is_err());
        assert!(f.action(&h,Action::Validate).is_err());
    }
    #[test]fn changed_candidate_or_workspace_fails_closed(){
        let f=Fixture::new();let h=f.prepare().config_hash;let mut e=f.e.clone();e.proposal_sha256="0".repeat(64);
        assert!(inspect(&f.dir,&f.run,&f.repo,&e).is_err());
        fs::write(f.dir.join("patch/workspace/src/pricing.py"),b"changed").unwrap();
        assert!(f.action(&h,Action::Apply).is_err());assert!(f.inspect().is_err());
    }
    #[test]fn rehashed_validation_forgery_and_replay_rejected(){
        let f=Fixture::new();let h=f.prepare().config_hash;f.action(&h,Action::Apply).unwrap();f.action(&h,Action::Validate).unwrap();
        assert!(f.action(&h,Action::Validate).is_err());
        let(mut v,_):(ValidationEvidence,String)=read_hashed(&f.dir,VALIDATE_REPORT,VALIDATE_HASH).unwrap();
        v.network_isolation_verified=true;let b=serde_json::to_vec_pretty(&v).unwrap();
        fs::write(f.dir.join(VALIDATE_REPORT),&b).unwrap();fs::write(f.dir.join(VALIDATE_HASH),sha(&b)).unwrap();
        assert!(f.inspect().is_err());
    }
    #[test]fn review_only_and_stop_close_all_action_controls(){
        let f=Fixture::new();let s=f.prepare();let h=s.config_hash.clone();
        let mut lab=Lab{app:f.repo.clone(),dir:f.dir.clone(),python:None,view:projection(&s,true,true),closed:true,active:None};
        assert!(lab.start(&f.run,&h,Action::Apply).is_err());
        lab.view=projection(&s,false,false);lab.closed=false;lab.cancel();
        assert!(lab.view().authorization_closed&&!lab.view().can_apply);assert!(lab.start(&f.run,&h,Action::Apply).is_err());
    }
}
