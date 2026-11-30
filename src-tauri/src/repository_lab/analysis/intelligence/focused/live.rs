//! Phase 8D2: one-shot owner-authorized live analysis, controller-owned journal.
//! The previous CLI and dashboard review formats remain unchanged.
use super::{Config as FocusConfig,Report as FocusReport,Stage,evaluate_with,R,Input,
    read_input,run_ok,commit_ok,plain,read_plain,write_new,rejected,sha,scan,score,
    recommendations,MAX_REPORT,RUN_SECONDS,GENERATION_SECONDS,CONTEXT,OUTPUT,MODEL};
use super::super::{Findings,Checks,DIGEST};
use crate::{model_http::{self,Route,Fault},repository_live::View};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::{cell::Cell,fs,path::{Path,PathBuf},sync::{Arc,mpsc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};

const SCOPE:&str="one-shot fixed disposable repository live analysis only";
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{schema:u32,scope:String,analysis:FocusConfig}
impl Config{
    fn new(run:&str,commit:&str,i:&Input)->Self{
        Self{schema:1,scope:SCOPE.into(),analysis:FocusConfig::new(run,commit,i)}
    }
    fn valid(&self,i:&Input)->bool{
        self.schema==1&&self.scope==SCOPE&&self.analysis.valid(i)&&
            *self==Self::new(&self.analysis.run_id,&self.analysis.commit,i)
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,config:Config,status:String,focused:FocusReport,requests_sent:u32,
    cancellation_requested:bool,cancelled_in_flight:bool,client_request_ended:bool,
    provider_compute_stopped_verified:bool,deterministic_findings:Option<Findings>,
    deterministic_checks:Option<Checks>,deterministic_recommendations:Vec<String>,
    execution_authorized:bool,real_project_access:bool
}
impl Report{
    fn build(c:&Config,i:&Input,focused:FocusReport,sent:u32,cancelled:bool)->R<Self>{
        if !c.valid(i)||!focused.valid(&c.analysis,i)||sent>2||sent<(focused.parts.len() as u32)||
            (focused.model_identity_rechecked&&sent!=2){return Err(rejected().into())}
        let cancelled_in_flight=focused.error.as_deref()==Some("CANCELLED_IN_FLIGHT");
        if cancelled_in_flight&&(!cancelled||sent==0||sent==focused.parts.len() as u32){
            return Err(rejected().into())
        }
        if !cancelled&&matches!(focused.error.as_deref(),Some("CANCELLED"|"CANCELLED_IN_FLIGHT")){
            return Err(rejected().into())
        }
        let complete=!cancelled&&matches!(focused.status.as_str(),"PASSED"|"FAILED")&&focused.model_identity_rechecked;
        let (findings,checks,recs)=if complete{
            let f=super::fallback::derive(&i.source)?;let checks=score(Some(&f));
            if checks.passed()!=4{return Err(rejected().into())}
            let recs=recommendations(&checks);(Some(f),Some(checks),recs)
        }else{(None,None,Vec::new())};
        let status=if cancelled{"CANCELLED"}else if complete{"DETERMINISTIC_VERIFIED"}else{focused.status.as_str()}.to_owned();
        Ok(Self{schema:1,config:c.clone(),status,focused,requests_sent:sent,cancellation_requested:cancelled,
            cancelled_in_flight,client_request_ended:true,provider_compute_stopped_verified:false,
            deterministic_findings:findings,deterministic_checks:checks,deterministic_recommendations:recs,
            execution_authorized:false,real_project_access:false})
    }
    fn valid(&self,c:&Config,i:&Input)->bool{
        Self::build(c,i,self.focused.clone(),self.requests_sent,self.cancellation_requested)
            .map(|r|r==*self).unwrap_or(false)
    }
}
fn read_config(dir:&Path,run:&str)->R<(Config,Input)>{
    if !run_ok(run){return Err(rejected().into())}
    plain(dir,true)?;
    let c:Config=serde_json::from_slice(&read_plain(&dir.join("live-config.json"),MAX_REPORT)?)?;
    if c.analysis.run_id!=run{return Err(rejected().into())}
    let i=read_input(dir.parent().ok_or_else(rejected)?,&c.analysis.prior_analysis.run_id)?;
    if !c.valid(&i){return Err(rejected().into())}Ok((c,i))
}
fn read_report(dir:&Path,c:&Config,i:&Input)->R<(Report,String)>{
    if read_plain(&dir.join("live-started.json"),MAX_REPORT)?!=serde_json::to_vec_pretty(c)?{
        return Err(rejected().into())
    }
    let bytes=read_plain(&dir.join("live-evidence.json"),MAX_REPORT)?;let h=sha(&bytes);
    if read_plain(&dir.join("live-evidence.sha256"),64)?!=h.as_bytes(){return Err(rejected().into())}
    let r:Report=serde_json::from_slice(&bytes)?;
    if !r.valid(c,i){return Err(rejected().into())}Ok((r,h))
}
fn persist(dir:&Path,r:&Report,i:&Input)->R<(Report,String)>{
    if !r.valid(&r.config,i){return Err(rejected().into())}
    let bytes=serde_json::to_vec_pretty(r)?;
    if bytes.len() as u64>MAX_REPORT{return Err(rejected().into())}
    write_new(&dir.join("live-evidence.json"),&bytes)?;
    write_new(&dir.join("live-evidence.sha256"),sha(&bytes).as_bytes())?;
    read_report(dir,&r.config,i)
}
fn input_unchanged(base:&Path,c:&Config)->bool{
    read_input(base,&c.analysis.prior_analysis.run_id).map(|i|c.valid(&i)).unwrap_or(false)
}
fn source_unchanged(base:&Path,i:&Input)->bool{
    scan(&base.join(&i.source.run_id).join("workspace")).map(|s|s==i.source.snapshot).unwrap_or(false)
}
enum Update{Sent(Stage),Done(FocusReport,u32)}
struct Active{flag:Arc<AtomicBool>,rx:mpsc::Receiver<Update>,clock:Instant}
pub(crate) struct Lab{
    cfg:Config,dir:PathBuf,review:bool,armed:bool,started:bool,cancelled:bool,
    active:Option<Active>,phase:String,sent:u32,report:Option<Report>,digest:Option<String>,error:Option<String>
}
impl Lab{
    fn fresh(base:&Path,run:&str,prior:&str,commit:&str)->R<Self>{
        if !run_ok(run)||!run_ok(prior)||!commit_ok(commit)||run==prior{return Err(rejected().into())}
        plain(base,true)?;
        let i=read_input(base,prior)?;let cfg=Config::new(run,commit,&i);
        if !cfg.valid(&i)||!source_unchanged(base,&i){return Err(rejected().into())}
        let dir=base.join(run);fs::create_dir(&dir)?;plain(&dir,true)?;
        write_new(&dir.join("live-config.json"),&serde_json::to_vec_pretty(&cfg)?)?;
        Ok(Self{cfg,dir,review:false,armed:true,started:false,cancelled:false,active:None,
            phase:"AWAITING_CONSENT".into(),sent:0,report:None,digest:None,error:None})
    }
    fn review(base:&Path,run:&str)->R<Self>{
        plain(base,true)?;let dir=base.join(run);let (cfg,i)=read_config(&dir,run)?;
        let (report,digest,error)=match read_report(&dir,&cfg,&i){
            Ok((r,h))=>(Some(r),Some(h),None),
            Err(_)=>(None,None,Some("LIVE_EVIDENCE_INCOMPLETE_OR_REJECTED".into()))
        };
        Ok(Self{cfg,dir,review:true,armed:false,started:true,cancelled:false,active:None,
            phase:"REVIEW".into(),sent:0,report,digest,error})
    }
    pub(crate) fn open(main:&Path)->R<Option<Self>>{
        let run=std::env::var_os("DAKZO_REPO_LIVE_RUN");
        let mode=std::env::var_os("DAKZO_REPO_LIVE_MODE");
        if run.is_none()&&mode.is_none(){
            if std::env::vars_os().any(|(k,_)|k.to_string_lossy().to_ascii_uppercase().starts_with("DAKZO_REPO_LIVE_")){
                return Err(rejected().into())
            }
            return Ok(None)
        }
        if !cfg!(all(windows,debug_assertions)){return Err(rejected().into())}
        let run=run.ok_or_else(rejected)?.into_string().map_err(|_|rejected())?;
        let mode=mode.ok_or_else(rejected)?.into_string().map_err(|_|rejected())?;
        let base=main.parent().ok_or_else(rejected)?.join("repository-lab");
        for(k,_)in std::env::vars_os(){
            let k=k.to_string_lossy().to_ascii_uppercase();
            if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||k.starts_with("DAKZO_REPO_LAB_")||
                k.starts_with("DAKZO_REPO_LIVE_")&&!matches!(k.as_str(),"DAKZO_REPO_LIVE_RUN"|"DAKZO_REPO_LIVE_MODE"|"DAKZO_REPO_LIVE_PRIOR"|"DAKZO_REPO_LIVE_COMMIT"){
                return Err(rejected().into())
            }
        }
        match mode.as_str(){
            "live"=>Self::fresh(&base,&run,&std::env::var("DAKZO_REPO_LIVE_PRIOR")?,&std::env::var("DAKZO_REPO_LIVE_COMMIT")?).map(Some),
            "review" if std::env::var_os("DAKZO_REPO_LIVE_PRIOR").is_none()&&std::env::var_os("DAKZO_REPO_LIVE_COMMIT").is_none()=>Self::review(&base,&run).map(Some),
            _=>Err(rejected().into())
        }
    }
    pub(crate) fn start(&mut self,run:&str)->R<()>{self.start_with(run,model_http::request)}
    fn start_with<F>(&mut self,run:&str,request:F)->R<()>
    where F:FnMut(Route,Option<&Value>,&AtomicBool,Instant,Option<&dyn Fn()>)->Result<Value,Fault>+Send+'static{
        if !self.armed||self.review||self.active.is_some()||self.cfg.analysis.run_id!=run{return Err(rejected().into())}
        self.armed=false;
        let base=self.dir.parent().ok_or_else(rejected)?.to_path_buf();
        let prep=(||->R<Input>{
            let (c,i)=read_config(&self.dir,run)?;
            if c!=self.cfg||!source_unchanged(&base,&i){return Err(rejected().into())}
            write_new(&self.dir.join("live-started.json"),&serde_json::to_vec_pretty(&c)?)?;Ok(i)
        })();
        let i=match prep{Ok(i)=>i,Err(e)=>{self.error=Some("LIVE_START_REJECTED".into());return Err(e)}};
        self.started=true;
        let c=self.cfg.clone();let (tx,rx)=mpsc::channel();let flag=Arc::new(AtomicBool::new(false));let cancel=flag.clone();
        let thread=std::thread::Builder::new().name("repository-local-client".into()).spawn(move||{
            let sent=Cell::new(0u32);
            // No stdout logging: stdout belongs exclusively to framed controller IPC.
            let mut r=evaluate_with(&c.analysis,&i,&cancel,request,|stage|{
                sent.set(sent.get()+1);let _=tx.send(Update::Sent(stage));
            });
            let source_ok=source_unchanged(&base,&i);let evidence_ok=input_unchanged(&base,&c);
            r.finish(source_ok,evidence_ok);let _=tx.send(Update::Done(r,sent.get()));
        });
        if thread.is_err(){self.error=Some("LIVE_CLIENT_START_FAILED".into());return Err(rejected().into())}
        self.active=Some(Active{flag,rx,clock:Instant::now()});self.phase="CHECKING_LOCAL_MODEL".into();Ok(())
    }
    pub(crate) fn cancel(&mut self){
        if self.review{return}
        self.armed=false;
        if let Some(a)=self.active.as_ref(){
            self.cancelled=true;self.phase="CANCELLING".into();a.flag.store(true,Ordering::Release);
        }else if !self.started&&self.error.is_none(){self.phase="AUTHORIZATION_CLOSED".into()}
    }
    pub(crate) fn poll(&mut self){
        loop{
            let update=match self.active.as_ref(){Some(a)=>a.rx.try_recv(),None=>return};
            match update{
                Ok(Update::Sent(stage))=>{
                    self.sent+=1;
                    if !self.cancelled{self.phase=match stage{Stage::Inspection=>"INSPECTION_REQUEST_SENT",Stage::Behavior=>"BEHAVIOR_REQUEST_SENT"}.into()}
                },
                Ok(Update::Done(mut focused,sent))=>{
                    self.active.take();
                    // Stop received before publication wins, even if the provider completed.
                    let saved=(||->R<(Report,String)>{
                        let (c,i)=read_config(&self.dir,&self.cfg.analysis.run_id)?;
                        if c!=self.cfg||sent!=self.sent{return Err(rejected().into())}
                        let base=self.dir.parent().ok_or_else(rejected)?;
                        if !source_unchanged(base,&i){focused.finish(false,true)}
                        let r=Report::build(&c,&i,focused,sent,self.cancelled)?;
                        persist(&self.dir,&r,&i)
                    })();
                    match saved{
                        Ok((r,h))=>{self.report=Some(r);self.digest=Some(h);self.phase="FINISHED".into()},
                        Err(_)=>{self.error=Some("LIVE_EVIDENCE_REJECTED_OR_WRITE_FAILED".into());self.phase="UNCERTAIN".into()}
                    }
                    return
                },
                Err(mpsc::TryRecvError::Empty)=>return,
                Err(mpsc::TryRecvError::Disconnected)=>{
                    self.active.take();self.error=Some("LIVE_CLIENT_OUTCOME_UNCERTAIN".into());self.phase="UNCERTAIN".into();return
                }
            }
        }
    }
    pub(crate) fn view(&self)->View{
        let r=self.report.as_ref();let a=self.active.as_ref();
        let status=if let Some(r)=r{r.status.as_str()}else if self.error.is_some()||self.started&&a.is_none(){"UNCERTAIN"}
            else if a.is_some(){if self.cancelled{"CANCELLING"}else{"RUNNING"}}else if self.armed{"READY"}else{"LOCKED"};
        let complete=r.filter(|r|r.status=="DETERMINISTIC_VERIFIED");
        View{run_id:self.cfg.analysis.run_id.clone(),source_run_id:self.cfg.analysis.prior_analysis.source_run_id.clone(),
            prior_run_id:self.cfg.analysis.prior_analysis.run_id.clone(),model:MODEL.into(),model_digest:DIGEST.into(),
            review_only:self.review,can_start:self.armed&&!self.review&&self.error.is_none(),
            status:status.into(),phase:self.phase.clone(),requests_sent:r.map_or(self.sent,|r|r.requests_sent),
            total_requests:2,elapsed_ms:r.map(|r|r.focused.elapsed_ms).or_else(||a.map(|a|a.clock.elapsed().as_millis() as u64)).unwrap_or(0),
            run_seconds:RUN_SECONDS,request_seconds:GENERATION_SECONDS,context_tokens:CONTEXT,output_tokens:OUTPUT,
            ai_status:complete.map(|r|r.focused.status.clone()),ai_checks:complete.map(|r|r.focused.checks.passed()),
            deterministic_checks:complete.and_then(|r|r.deterministic_checks.as_ref().map(|c|c.passed())),
            risk_result:complete.and_then(|r|r.deterministic_findings.as_ref().map(|f|f.risk_result)),
            recommendations:complete.map(|r|r.deterministic_recommendations.clone()).unwrap_or_default(),
            cancellation_requested:self.cancelled||r.is_some_and(|r|r.cancellation_requested),
            cancelled_in_flight:r.is_some_and(|r|r.cancelled_in_flight),
            client_request_ended:r.is_some_and(|r|r.client_request_ended),provider_compute_stopped_verified:false,
            source_snapshot_unchanged:r.map(|r|r.focused.source_snapshot_unchanged),
            evidence_sha256:self.digest.clone(),evidence_verified:r.is_some()&&self.digest.is_some(),
            error:self.error.clone().or_else(||r.and_then(|r|r.focused.error.clone()))}
    }
    pub(crate) fn shutdown(&mut self){
        self.cancel();let end=Instant::now()+Duration::from_secs(2);
        while self.active.is_some()&&Instant::now()<end{self.poll();std::thread::sleep(Duration::from_millis(20))}
    }
}
impl Drop for Lab{fn drop(&mut self){self.shutdown()}}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::repository_lab::analysis::intelligence::tests::{Temp,fixture};
    use serde_json::json;
    use uuid::Uuid;
    fn tags()->Value{json!({"models":[{"name":MODEL,"model":MODEL,"digest":DIGEST,"size":2497293803u64,
        "details":{"format":"gguf","family":"qwen3","quantization_level":"Q4_K_M"}}]})}
    fn generation(f:Value)->Value{json!({"model":MODEL,"done":true,"done_reason":"stop","response":f.to_string(),
        "prompt_eval_count":400,"eval_count":80,"eval_duration":10_000_000_000u64,"load_duration":1000000,"total_duration":11_000_000_000u64})}
    fn mock()->impl FnMut(Route,Option<&Value>,&AtomicBool,Instant,Option<&dyn Fn()>)->Result<Value,Fault>+Send+'static{
        let mut n=0;move|route,_,cancel,_,notify|{
            if cancel.load(Ordering::Acquire){return Err(Fault::Cancelled)}
            match route{
                Route::Version=>Ok(json!({"version":"0.40.18"})),Route::Tags=>Ok(tags()),
                Route::Generate=>{
                    if let Some(f)=notify{f()}n+=1;
                    Ok(generation(if n==1{json!({"module":"pricing","symbol":"discounted_price","main_import_line":1,
                        "test_import_line":1,"existing_percent":0,"assertion_line":4,"has_twenty_test":false})}
                    else{json!({"twenty_expected":80,"risk_result":80,"return_line":4,"percent_validated":false})}))
                },_=>panic!("unexpected route")
            }
        }
    }
    fn fresh(t:&Temp)->Lab{
        let i=fixture(t);Lab::fresh(&t.0,&Uuid::new_v4().simple().to_string(),&i.prior.config.run_id,&"f".repeat(40)).unwrap()
    }
    fn wait(l:&mut Lab){
        let end=Instant::now()+Duration::from_secs(5);
        while l.active.is_some()&&Instant::now()<end{l.poll();std::thread::sleep(Duration::from_millis(5))}
        assert!(l.active.is_none());
    }
    #[test]fn one_shot_and_separate_scores_with_offline_review(){
        let t=Temp::new();let mut l=fresh(&t);let run=l.view().run_id;
        assert!(l.view().can_start);assert!(l.start_with("wrong",mock()).is_err());
        l.start_with(&run,mock()).unwrap();assert!(l.start_with(&run,mock()).is_err());wait(&mut l);
        let v=l.view();assert_eq!(v.status,"DETERMINISTIC_VERIFIED");assert_eq!(v.ai_checks,Some(3));
        assert_eq!(v.deterministic_checks,Some(4));assert_eq!(v.risk_result,Some(-20));assert!(v.evidence_verified);
        let prior=l.cfg.analysis.prior_analysis.run_id.clone();
        assert!(Lab::fresh(&t.0,&run,&prior,&"f".repeat(40)).is_err());
        fs::remove_dir_all(t.0.join(&v.source_run_id).join("workspace")).unwrap();
        let mut review=Lab::review(&t.0,&run).unwrap();assert_eq!(review.view().evidence_sha256,v.evidence_sha256);
        assert!(!review.view().can_start);assert!(review.start_with(&run,mock()).is_err());
    }
    #[test]fn in_flight_stop_persists_no_deterministic_success(){
        let t=Temp::new();let mut l=fresh(&t);let run=l.view().run_id;
        l.start_with(&run,|route,_,cancel,_,notify|match route{
            Route::Version=>Ok(json!({"version":"0.40.18"})),Route::Tags=>Ok(tags()),Route::Generate=>{
                notify.unwrap()();let end=Instant::now()+Duration::from_secs(3);
                while !cancel.load(Ordering::Acquire)&&Instant::now()<end{std::thread::sleep(Duration::from_millis(5))}
                if cancel.load(Ordering::Acquire){Err(Fault::CancelledInFlight)}else{Err(Fault::Timeout)}
            },_=>panic!("unexpected route")
        }).unwrap();
        let end=Instant::now()+Duration::from_secs(2);
        while l.sent==0&&Instant::now()<end{l.poll();std::thread::sleep(Duration::from_millis(5))}
        assert_eq!(l.sent,1);l.cancel();wait(&mut l);let v=l.view();
        assert_eq!(v.status,"CANCELLED");assert!(v.cancelled_in_flight&&v.client_request_ended&&v.evidence_verified);
        assert!(!v.provider_compute_stopped_verified);assert!(v.deterministic_checks.is_none()&&v.ai_checks.is_none());
        let review=Lab::review(&t.0,&run).unwrap();assert_eq!(review.view().status,"CANCELLED");
    }
    #[test]fn stop_before_start_consumes_authorization_and_review_never_replays(){
        let t=Temp::new();let mut l=fresh(&t);let run=l.view().run_id;
        l.cancel();assert!(!l.view().can_start);assert!(l.start_with(&run,mock()).is_err());
        let r=Lab::review(&t.0,&run).unwrap();assert_eq!(r.view().status,"UNCERTAIN");assert!(!r.view().can_start);
        assert!(!l.dir.join("live-started.json").exists());
    }
    #[test]fn changed_input_and_tampered_terminal_evidence_rejected(){
        let t=Temp::new();let mut l=fresh(&t);let run=l.view().run_id;
        l.start_with(&run,mock()).unwrap();wait(&mut l);
        let mut r=l.report.take().unwrap();r.provider_compute_stopped_verified=true;
        let b=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(l.dir.join("live-evidence.json"),&b).unwrap();fs::write(l.dir.join("live-evidence.sha256"),sha(&b)).unwrap();
        assert_eq!(Lab::review(&t.0,&run).unwrap().view().status,"UNCERTAIN");
        let mut other=fresh(&t);let v=other.view();
        fs::write(t.0.join(&v.source_run_id).join("workspace/src/pricing.py"),b"changed").unwrap();
        assert!(other.start_with(&v.run_id,mock()).is_err());assert!(!other.view().can_start);
    }
    #[test]fn stop_wins_before_publication(){
        let t=Temp::new();let mut l=fresh(&t);let run=l.view().run_id;
        l.start_with(&run,mock()).unwrap();
        // Wait for a finished result in the queue without publishing it.
        let end=Instant::now()+Duration::from_secs(3);let mut done=None;
        while Instant::now()<end{
            match l.active.as_ref().unwrap().rx.try_recv(){
                Ok(Update::Sent(_))=>l.sent+=1,Ok(Update::Done(r,n))=>{done=Some((r,n));break},
                Err(mpsc::TryRecvError::Empty)=>std::thread::sleep(Duration::from_millis(5)),
                Err(_)=>break
            }
        }
        let (r,n)=done.unwrap();l.cancel();
        // Reconcile the queued completion with the controller's cancel fence.
        let (c,i)=read_config(&l.dir,&run).unwrap();
        let r=Report::build(&c,&i,r,n,l.cancelled).unwrap();
        assert_eq!(r.status,"CANCELLED");assert!(r.deterministic_checks.is_none());assert!(!r.cancelled_in_flight);
        l.active.take();
    }
}
