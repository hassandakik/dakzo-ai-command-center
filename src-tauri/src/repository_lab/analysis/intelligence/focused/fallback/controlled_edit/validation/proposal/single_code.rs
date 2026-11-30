//! Phase 9C corrective qualification. Fixed controller-owned target and
//! one literal code string. The rejected v1 result is independently bound,
//! never regraded or replaced. No new execution or edit authority.
use super::{R,plain,read_plain,write_new,ensure_dir,run_ok,commit_ok,hash_ok,rejected,sha,
    accepted_binding,Binding,Candidate,TARGET,FILES,MAX_REPORT,postimage,preimage,
    MODEL,DIGEST,identity,version_ok,model_http,Route,Fault,CONTEXT,OUTPUT,GENERATION_SECONDS,RUN_SECONDS,
    SYSTEM,FUNCTION,ASSERT_PREFIX,cap,save_hashed,read_hashed};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{fs,path::{Path,PathBuf},sync::atomic::AtomicBool,time::{Duration,Instant}};

pub(in crate::repository_lab) mod graphical;

const SCOPE:&str="fixed controller-owned target and literal model-generated synthetic test";
const STRATEGY:&str="fixed_target_code_string_v2";
const START:&str="code-proposal-started.json";
const REPORT:&str="code-proposal-evidence.json";
const SIDE:&str="code-proposal-evidence.sha256";
const FAILED_RUN:&str="8ee47a0dbc90458b94a153e87af2f336";
const FAILED_HASH:&str="6f5b4c2c4f94895225c877147cce1196ad93d67e6e0c2fc4766b15ca7a483298";
const FAILED_RESPONSE_HASH:&str="c2e40ffc015b57705614927d21e6b86a7156172db48421885c3680d0487923c7";

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct PriorFailure{
    run_id:String,evidence_sha256:String,response_sha256:String,status:String,checks_passed:usize,total_checks:usize
}
#[derive(Clone,Debug,PartialEq,Eq)]
struct Input{parent:Binding,prior:PriorFailure}
fn read_failed(base:&Path,run:&str,b:&Binding,expected_hash:&str)->R<PriorFailure>{
    if !run_ok(run)||!hash_ok(expected_hash){return Err(rejected().into())}
    plain(base,true)?;
    let(r,h)=super::review(&base.join(run),run,||Ok(b.clone()))?;
    if h!=expected_hash||r.status!="PROPOSAL_REJECTED"||r.checks_passed!=1||r.total_checks!=4||
        r.candidate.is_some()||r.config.parent!=*b{return Err(rejected().into())}
    let g=r.trace.generation.as_ref().ok_or_else(rejected)?;
    Ok(PriorFailure{run_id:run.into(),evidence_sha256:h,response_sha256:g.response_sha256.clone(),
        status:r.status,checks_passed:r.checks_passed,total_checks:r.total_checks})
}
fn accepted_input(repo:&Path,patches:&Path,validations:&Path,legacy:&Path)->R<Input>{
    let b=accepted_binding(repo,patches,validations)?;
    let prior=read_failed(legacy,FAILED_RUN,&b,FAILED_HASH)?;
    if prior.response_sha256!=FAILED_RESPONSE_HASH{return Err(rejected().into())}
    Ok(Input{parent:b,prior})
}
fn payload()->Value{
    // The target is fixed by the controller; no output path is requested.
    // The actual assertion value is NOT supplied.
    let prompt=format!("Write one additional Python test function for the supplied price calculator. The function name must be test_twenty_percent_discount. Use the existing imported discounted_price function. Test discounted_price(100, 20) with one assert, comparing the call to the correct integer result. Return only a JSON object with one field named code. Its value is the full two-line Python function: def line first, then the assert indented by four spaces. No Markdown fences, imports, comments, or extra statements.\nPRICING SOURCE:\n{}END SOURCE DATA\nEXISTING TEST:\n{}END SOURCE DATA",FILES[2].1,preimage());
    json!({"model":MODEL,"system":SYSTEM,"prompt":prompt,"stream":false,"keep_alive":"0s",
        "format":{"type":"object","additionalProperties":false,"properties":{"code":{"type":"string"}},"required":["code"]},
        "options":{"temperature":0,"seed":7,"num_ctx":CONTEXT,"num_predict":OUTPUT,"num_thread":4}})
}
fn request_hash()->String{sha(&serde_json::to_vec(&payload()).expect("serializable fixed request"))}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{
    schema:u32,scope:String,strategy:String,run_id:String,implementation_commit:String,parent:Binding,prior_failure:PriorFailure,
    model:String,model_digest:String,request_sha256:String,target:String,
    context_tokens:u64,output_tokens:u64,generation_seconds:u64,run_seconds:u64
}
impl Config{
    fn new(run:&str,commit:&str,i:&Input)->R<Self>{
        let b=&i.parent;let f=&i.prior;
        if !run_ok(run)||!commit_ok(commit)||run==b.validation_run_id||run==b.patch_run_id||run==f.run_id||
            !run_ok(&f.run_id)||!hash_ok(&f.evidence_sha256)||!hash_ok(&f.response_sha256)||
            f.status!="PROPOSAL_REJECTED"||f.checks_passed!=1||f.total_checks!=4||
            b.pricing_sha256!=sha(FILES[2].1.as_bytes())||b.preimage_sha256!=sha(preimage().as_bytes())||
            b.validated_postimage_sha256!=sha(postimage().as_bytes()){return Err(rejected().into())}
        Ok(Self{schema:2,scope:SCOPE.into(),strategy:STRATEGY.into(),run_id:run.into(),
            implementation_commit:commit.into(),parent:b.clone(),prior_failure:f.clone(),model:MODEL.into(),model_digest:DIGEST.into(),
            request_sha256:request_hash(),target:TARGET.into(),context_tokens:CONTEXT,output_tokens:OUTPUT,
            generation_seconds:GENERATION_SECONDS,run_seconds:RUN_SECONDS})
    }
    fn valid(&self,i:&Input)->bool{Self::new(&self.run_id,&self.implementation_commit,i).map(|c|c==*self).unwrap_or(false)}
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Answer{code:String}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Checks{exact_schema:bool,function_line:bool,assertion_line:bool,validated_postimage:bool}
impl Checks{
    fn passed(&self)->usize{[self.exact_schema,self.function_line,self.assertion_line,self.validated_postimage].iter().filter(|b|**b).count()}
}
fn parse(raw:&str)->Option<Answer>{
    if raw.len()>2048{return None}
    serde_json::from_str(raw).ok()
}
fn assess(a:Option<&Answer>,b:&Binding)->(Checks,Option<Candidate>){
    let Some(a)=a else{return (Checks::default(),None)};
    let mut c=Checks{exact_schema:true,..Checks::default()};
    // A single optional terminal LF is framing. No other trim, sorting,
    // correction or replacement of the actual model code is permitted.
    let body=a.code.strip_suffix('\n').unwrap_or(&a.code);
    let Some((first,second))=body.split_once('\n')else{return (c,None)};
    c.function_line=first==FUNCTION;
    c.assertion_line=second.strip_prefix(ASSERT_PREFIX).is_some_and(|n|
        !n.is_empty()&&n.len()<=9&&n.bytes().all(|x|x.is_ascii_digit())&&(n=="0"||!n.starts_with('0')));
    if !c.function_line||!c.assertion_line{return (c,None)}
    let literal=super::Answer{target:TARGET.into(),added_lines:vec![first.into(),second.into()]};
    let (checks,candidate)=super::assess(Some(&literal),b);
    c.validated_postimage=checks.validated_postimage;
    (c,candidate)
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Generation{
    raw_response:String,response_sha256:String,answer:Option<Answer>,checks:Checks,
    prompt_tokens:u64,output_tokens:u64,eval_ns:u64,load_ns:u64,total_ns:u64
}
impl Generation{
    fn from_value(v:Value,b:&Binding)->Result<Self,&'static str>{
        if v.get("model").and_then(Value::as_str)!=Some(MODEL)||v.get("done").and_then(Value::as_bool)!=Some(true)||
            v.get("done_reason").and_then(Value::as_str)!=Some("stop")||v.get("error").is_some()||v.get("tool_calls").is_some(){
            return Err("GENERATION_NOT_COMPLETE")
        }
        let raw=v.get("response").and_then(Value::as_str).filter(|s|s.len()<=2048).ok_or("RESPONSE_REJECTED")?;
        let answer=parse(raw);let checks=assess(answer.as_ref(),b).0;
        let g=Self{raw_response:raw.into(),response_sha256:sha(raw.as_bytes()),answer,checks,
            prompt_tokens:v.get("prompt_eval_count").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            output_tokens:v.get("eval_count").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            eval_ns:v.get("eval_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            load_ns:v.get("load_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            total_ns:v.get("total_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?};
        if !g.valid(b){return Err("METRICS_REJECTED")}Ok(g)
    }
    fn valid(&self,b:&Binding)->bool{
        self.raw_response.len()<=2048&&self.response_sha256==sha(self.raw_response.as_bytes())&&
            self.answer==parse(&self.raw_response)&&self.checks==assess(self.answer.as_ref(),b).0&&
            self.prompt_tokens>0&&self.prompt_tokens<=CONTEXT&&self.output_tokens>0&&self.output_tokens<=OUTPUT&&
            self.eval_ns>0&&self.eval_ns<=self.total_ns&&self.load_ns<=self.total_ns&&self.total_ns<=GENERATION_SECONDS*1_000_000_000
    }
}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Trace{
    server_version:Option<String>,identity_before:bool,request_sent:bool,generation:Option<Generation>,
    identity_after:bool,error:Option<String>,elapsed_ms:u64
}
impl Trace{
    fn valid(&self,b:&Binding)->bool{
        if self.elapsed_ms>(RUN_SECONDS+2)*1000||self.server_version.as_ref().is_some_and(|s|!version_ok(s))||
            self.identity_before&&self.server_version.is_none()||self.request_sent&&!self.identity_before||
            self.generation.as_ref().is_some_and(|g|!self.request_sent||!g.valid(b))||
            self.identity_after&&(self.generation.is_none()||self.error.is_some()){return false}
        match self.error.as_deref(){
            None=>self.identity_before&&self.request_sent&&self.generation.is_some()&&self.identity_after,
            Some("VERSION_REJECTED")=>self.server_version.is_none()&&!self.identity_before,
            Some("MODEL_IDENTITY_REJECTED")=>self.server_version.is_some()&&!self.identity_before,
            Some("MODEL_IDENTITY_CHANGED")=>self.generation.is_some()&&!self.identity_after,
            Some("GENERATION_NOT_COMPLETE"|"RESPONSE_REJECTED"|"METRICS_REJECTED")=>self.request_sent&&self.generation.is_none(),
            Some("RESPONSE_LIMIT"|"TIMEOUT"|"LOCAL_SERVER_UNAVAILABLE"|"TRANSPORT_ERROR"|"HTTP_PROTOCOL_REJECTED"|
                "SERVER_REJECTED"|"INVALID_JSON"|"CANCELLED"|"CANCELLED_IN_FLIGHT")=>!self.identity_after,
            _=>false
        }
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,scope:String,config:Config,status:String,trace:Trace,checks_passed:usize,total_checks:usize,
    candidate:Option<Candidate>,parent_evidence_unchanged:bool,client_request_ended:bool,
    provider_compute_stopped_verified:bool,new_python_execution:bool,model_output_executed:bool,
    patch_applied:bool,source_edit_authorized:bool,real_project_access:bool
}
impl Report{
    fn build(c:&Config,t:Trace)->R<Self>{
        if !t.valid(&c.parent){return Err(rejected().into())}
        let checks=t.generation.as_ref().map(|g|g.checks.passed()).unwrap_or(0);
        let candidate=if t.error.is_none()&&t.identity_after{
            assess(t.generation.as_ref().and_then(|g|g.answer.as_ref()),&c.parent).1
        }else{None};
        let status=match t.error.as_deref(){
            Some("TIMEOUT")=>"TIMEOUT",Some(_)=>"ERROR",None if candidate.is_some()=>"PROPOSAL_VERIFIED",None=>"PROPOSAL_REJECTED"
        };
        Ok(Self{schema:2,scope:SCOPE.into(),config:c.clone(),status:status.into(),trace:t,
            checks_passed:checks,total_checks:4,candidate,parent_evidence_unchanged:true,
            client_request_ended:true,provider_compute_stopped_verified:false,new_python_execution:false,
            model_output_executed:false,patch_applied:false,source_edit_authorized:false,real_project_access:false})
    }
    fn valid(&self,c:&Config)->bool{Self::build(c,self.trace.clone()).map(|r|r==*self).unwrap_or(false)}
}
fn evaluate<F>(c:&Config,mut request:F)->Trace
where F:FnMut(Route,Option<&Value>,&AtomicBool,Instant,Option<&dyn Fn()>)->Result<Value,Fault>{
    use std::cell::Cell;
    let clock=Instant::now();let deadline=clock+Duration::from_secs(RUN_SECONDS);
    let cancel=AtomicBool::new(false);let mut t=Trace::default();let sent=Cell::new(false);
    let result=(||->Result<(),&'static str>{
        let version=request(Route::Version,None,&cancel,cap(deadline,3),None).map_err(Fault::code)?;
        t.server_version=Some(version.get("version").and_then(Value::as_str).filter(|s|version_ok(s)).ok_or("VERSION_REJECTED")?.into());
        let tags=request(Route::Tags,None,&cancel,cap(deadline,3),None).map_err(Fault::code)?;
        if !identity(&tags){return Err("MODEL_IDENTITY_REJECTED")}t.identity_before=true;
        let body=payload();if serde_json::to_vec(&body).map_err(|_|"RESPONSE_LIMIT")?.len()>8192{return Err("RESPONSE_LIMIT")}
        let mark=||{sent.set(true);};
        let generated=request(Route::Generate,Some(&body),&cancel,cap(deadline,GENERATION_SECONDS),Some(&mark)).map_err(Fault::code)?;
        // A complete response must follow the fixed client's sent callback.
        t.generation=Some(Generation::from_value(generated,&c.parent)?);
        let tags=request(Route::Tags,None,&cancel,cap(deadline,3),None).map_err(Fault::code)?;
        if !identity(&tags){return Err("MODEL_IDENTITY_CHANGED")}t.identity_after=true;Ok(())
    })();
    t.request_sent=sent.get();t.error=result.err().map(str::to_owned);t.elapsed_ms=clock.elapsed().as_millis() as u64;t
}
fn review<P>(dir:&Path,run:&str,mut load:P)->R<(Report,String)>
where P:FnMut()->R<Input>{
    if !run_ok(run){return Err(rejected().into())}plain(dir,true)?;
    let c:Config=serde_json::from_slice(&read_plain(&dir.join(START),MAX_REPORT)?)?;
    if c.run_id!=run||!c.valid(&load()?){return Err(rejected().into())}
    let(r,h):(Report,String)=read_hashed(dir,REPORT,SIDE)?;
    if !r.valid(&c){return Err(rejected().into())}Ok((r,h))
}
fn capture<P,F>(dir:&Path,run:&str,commit:&str,mut load:P,request:F)->R<(Report,String)>
where P:FnMut()->R<Input>,F:FnMut(Route,Option<&Value>,&AtomicBool,Instant,Option<&dyn Fn()>)->Result<Value,Fault>{
    let b=load()?;let c=Config::new(run,commit,&b)?;
    fs::create_dir(dir)?;plain(dir,true)?;
    write_new(&dir.join(START),&serde_json::to_vec_pretty(&c)?)?;
    let trace=evaluate(&c,request);
    if load()?!=b{return Err(rejected().into())}
    let r=Report::build(&c,trace)?;
    save_hashed(dir,REPORT,SIDE,&r)?;
    review(dir,run,load)
}
fn owner_paths(mode:&str)->R<(PathBuf,PathBuf,PathBuf,PathBuf,PathBuf,String)>{
    if !cfg!(all(windows,debug_assertions))||std::env::var("DAKZO_CODE_PROPOSAL_MODE")?!=mode{return Err(rejected().into())}
    for(k,_)in std::env::vars_os(){
        let k=k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||k.starts_with("DAKZO_REPO_LAB_")||
            k.starts_with("DAKZO_REPO_LIVE_")||k.starts_with("DAKZO_REAL_")||k.starts_with("DAKZO_PATCH_")||k.starts_with("DAKZO_VALIDATION_")||k.starts_with("DAKZO_PROPOSAL_")||
            k.starts_with("DAKZO_CODE_PROPOSAL_")&&!matches!(k.as_str(),"DAKZO_CODE_PROPOSAL_MODE"|"DAKZO_CODE_PROPOSAL_RUN"|"DAKZO_CODE_PROPOSAL_COMMIT"){
            return Err(rejected().into())
        }
    }
    let run=std::env::var("DAKZO_CODE_PROPOSAL_RUN")?;if !run_ok(&run){return Err(rejected().into())}
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(rejected)?);
    if !local.is_absolute(){return Err(rejected().into())}
    let app=local.join("com.dakzo.foundationpreview");let repo=app.join("repository-lab");
    let patches=app.join("patch-lab");let validations=app.join("validation-lab");let legacy=app.join("proposal-lab");let base=app.join("code-proposal-lab");
    plain(&local,true)?;plain(&app,true)?;plain(&repo,true)?;plain(&patches,true)?;plain(&validations,true)?;plain(&legacy,true)?;
    if mode=="generate"{ensure_dir(&base)?}else{plain(&base,true)?;}
    Ok((base.join(&run),repo,patches,validations,legacy,run))
}
fn print(dir:&Path,r:&Report,h:&str){
    println!("ai_patch_run_id={}",r.config.run_id);
    println!("ai_patch_strategy={}",r.config.strategy);
    println!("ai_patch_original_status={}",r.config.prior_failure.status);
    println!("ai_patch_original_checks={}/{}",r.config.prior_failure.checks_passed,r.config.prior_failure.total_checks);
    println!("ai_patch_original_evidence_sha256={}",r.config.prior_failure.evidence_sha256);
    println!("ai_patch_status={}",r.status);
    println!("ai_patch_checks={}/{}",r.checks_passed,r.total_checks);
    println!("ai_patch_model={}",r.config.model);
    println!("ai_patch_model_digest={}",r.config.model_digest);
    println!("ai_patch_request_sent={}",u8::from(r.trace.request_sent));
    println!("ai_patch_identity_rechecked={}",u8::from(r.trace.identity_after));
    println!("ai_patch_elapsed_ms={}",r.trace.elapsed_ms);
    println!("ai_patch_candidate_ready={}",u8::from(r.candidate.is_some()));
    println!("ai_patch_parent_unchanged=1");
    println!("ai_patch_new_python_execution=0");
    println!("ai_patch_model_output_executed=0");
    println!("ai_patch_applied=0");
    println!("ai_patch_edit_authorized=0");
    println!("ai_patch_evidence={}",dir.join(REPORT).display());
    println!("ai_patch_evidence_sha256={h}");
    println!("ai_patch_evidence_verified=1");
    if let Some(c)=&r.candidate{println!("--- Validated AI proposal, preview only (not a command) ---\n{}",c.unified_diff);}
    println!("{}",serde_json::to_string_pretty(r).expect("serializable proposal report"));
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::tests::{fixture,mock_route};
    use uuid::Uuid;
    fn id()->String{Uuid::new_v4().simple().to_string()}
    pub(super) fn answer()->Value{json!({"code":"def test_twenty_percent_discount():\n    assert discounted_price(100, 20) == 80"})}
    fn rejected_answer()->Value{json!({"added_lines":["    assert discounted_price(100, 20) == 80",FUNCTION],
        "target":"def test_twenty_percent_discount():\n    assert discounted_price(100, 20) == 80"})}
    pub(super) fn setup()->(PathBuf,Input,super::super::super::super::tests::Fixture){
        let(f,_dir,b)=fixture();let run=id();
        let(r,h)=super::super::capture(&f.repo.join(&run),&run,&"a".repeat(40),||Ok(b.clone()),
            |route,_,_,_,sent|mock_route(route,sent,rejected_answer())).unwrap();
        assert_eq!(r.status,"PROPOSAL_REJECTED");assert_eq!(r.checks_passed,1);
        let prior=read_failed(&f.repo,&run,&b,&h).unwrap();
        (f.repo.clone(),Input{parent:b,prior},f)
    }
    fn config(i:&Input)->Config{Config::new(&id(),&"b".repeat(40),i).unwrap()}
    #[test]fn fixed_single_string_request_and_literal_postimage(){
        let(_,i,_guard)=setup();let c=config(&i);let mut n=0;
        let t=evaluate(&c,|route,body,_,_,sent|{
            n+=1;match(n,route){
                (1,Route::Version)|(2,Route::Tags)|(4,Route::Tags)=>assert!(body.is_none()),
                (3,Route::Generate)=>assert_eq!(body,Some(&payload())),_=>panic!("unexpected route")
            }mock_route(route,sent,answer())
        });
        assert_eq!(n,4);let r=Report::build(&c,t).unwrap();assert_eq!(r.status,"PROPOSAL_VERIFIED");
        assert_eq!(r.checks_passed,4);let candidate=r.candidate.unwrap();
        assert_eq!(candidate.target,TARGET);assert_eq!(candidate.postimage_sha256,i.parent.validated_postimage_sha256);
        assert_eq!(payload()["format"]["required"],json!(["code"]));
        assert_ne!(request_hash(),super::super::request_hash());
        assert!(!payload()["prompt"].as_str().unwrap().contains("== 80"));
        assert!(!r.source_edit_authorized&&!r.model_output_executed&&!r.patch_applied);
    }
    #[test]fn optional_terminal_lf_is_only_permitted_framing(){
        let(_,i,_guard)=setup();let mut a=answer();
        a["code"]=json!(format!("{}\n",a["code"].as_str().unwrap()));
        assert!(assess(parse(&a.to_string()).as_ref(),&i.parent).1.is_some());
        for s in ["def test_twenty_percent_discount():\r\n    assert discounted_price(100, 20) == 80",
            "def test_twenty_percent_discount():\n    assert discounted_price(100, 20) == 80\n\n",
            "    assert discounted_price(100, 20) == 80\ndef test_twenty_percent_discount():",
            "def test_twenty_percent_discount():\n    assert discounted_price(100, 20) == 80; print(1)"]{
            assert!(assess(Some(&Answer{code:s.into()}),&i.parent).1.is_none());
        }
    }
    #[test]fn wrong_number_or_extra_fields_never_repaired(){
        let(_,i,_guard)=setup();let c=config(&i);
        let t=evaluate(&c,|route,_,_,_,sent|mock_route(route,sent,
            json!({"code":"def test_twenty_percent_discount():\n    assert discounted_price(100, 20) == 81"})));
        let r=Report::build(&c,t).unwrap();assert_eq!(r.status,"PROPOSAL_REJECTED");
        assert_eq!(r.checks_passed,3);assert!(r.candidate.is_none());
        assert!(r.trace.generation.unwrap().raw_response.contains("== 81"));
        assert!(parse(&json!({"code":answer()["code"],"target":"../outside"}).to_string()).is_none());
        assert!(parse(&rejected_answer().to_string()).is_none());
    }
    #[test]fn original_rejection_remains_verifiable_and_digest_bound(){
        let(base,i,_guard)=setup();
        let (r,h)=super::super::review(&base.join(&i.prior.run_id),&i.prior.run_id,||Ok(i.parent.clone())).unwrap();
        assert_eq!(h,i.prior.evidence_sha256);assert_eq!(r.checks_passed,1);assert!(r.candidate.is_none());
        assert!(read_failed(&base,&i.prior.run_id,&i.parent,&"0".repeat(64)).is_err());
        assert!(Config::new(&i.prior.run_id,&"a".repeat(40),&i).is_err());
    }
    #[test]fn identity_or_timeout_blocks_candidate(){
        let(_,i,_guard)=setup();let c=config(&i);let mut n=0;
        let t=evaluate(&c,|route,_,_,_,sent|{n+=1;if n==4{Ok(json!({"models":[]}))}else{mock_route(route,sent,answer())}});
        let r=Report::build(&c,t).unwrap();assert_eq!(r.status,"ERROR");assert!(r.candidate.is_none());
        let t=evaluate(&c,|route,_,_,_,sent|if matches!(route,Route::Generate){sent.unwrap()();Err(Fault::Timeout)}else{mock_route(route,sent,answer())});
        let r=Report::build(&c,t).unwrap();assert_eq!(r.status,"TIMEOUT");assert!(r.candidate.is_none());
    }
    #[test]fn durable_new_report_does_not_modify_or_replay_legacy(){
        let(base,i,_guard)=setup();let run=id();let dir=base.join(&run);
        let original=fs::read(base.join(&i.prior.run_id).join(super::super::REPORT)).unwrap();
        let(mut r,h)=capture(&dir,&run,&"a".repeat(40),||Ok(i.clone()),|route,_,_,_,sent|mock_route(route,sent,answer())).unwrap();
        assert_eq!(review(&dir,&run,||Ok(i.clone())).unwrap().1,h);
        assert_eq!(fs::read(base.join(&i.prior.run_id).join(super::super::REPORT)).unwrap(),original);
        assert!(capture(&dir,&run,&"a".repeat(40),||Ok(i.clone()),|_,_,_,_,_|panic!("no replay")).is_err());
        r.candidate.as_mut().unwrap().unified_diff="forged".into();
        let bytes=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(dir.join(REPORT),&bytes).unwrap();fs::write(dir.join(SIDE),sha(&bytes)).unwrap();
        assert!(review(&dir,&run,||Ok(i.clone())).is_err());
    }
    #[test]fn changed_prior_or_missing_completion_fails_closed(){
        let(base,i,_guard)=setup();let run=id();let dir=base.join(&run);
        let c=config(&i);
        let load=||{let prior=read_failed(&base,&i.prior.run_id,&i.parent,&i.prior.evidence_sha256)?;
            Ok(Input{parent:i.parent.clone(),prior})};
        capture(&dir,&run,&"a".repeat(40),load,|route,_,_,_,sent|mock_route(route,sent,answer())).unwrap();
        fs::write(base.join(&i.prior.run_id).join(super::super::REPORT),b"{}").unwrap();
        assert!(review(&dir,&run,load).is_err());
        let incomplete=base.join(&c.run_id);fs::create_dir(&incomplete).unwrap();
        write_new(&incomplete.join(START),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        assert!(review(&incomplete,&c.run_id,||Ok(i.clone())).is_err());
    }
    #[test]
    #[ignore="requires explicit owner-authorized corrected single-code-string proposal"]
    fn owner_generate(){
        let(dir,repo,patches,validations,legacy,run)=owner_paths("generate").unwrap();
        let commit=std::env::var("DAKZO_CODE_PROPOSAL_COMMIT").unwrap();
        let result=capture(&dir,&run,&commit,||accepted_input(&repo,&patches,&validations,&legacy),model_http::request);
        let(r,h)=match result{Ok(v)=>v,Err(_)=>{
            println!("ai_patch_status=UNCERTAIN_OR_REJECTED");panic!("Preserve evidence; no automatic retry.")
        }};
        print(&dir,&r,&h);assert_eq!(r.status,"PROPOSAL_VERIFIED","Revised proposal not accepted; preserve original result");
    }
    #[test]
    #[ignore="requires explicit owner-run offline corrected proposal review"]
    fn owner_review(){
        let(dir,repo,patches,validations,legacy,run)=owner_paths("review").unwrap();
        let(r,h)=review(&dir,&run,||accepted_input(&repo,&patches,&validations,&legacy)).unwrap();
        print(&dir,&r,&h);println!("ai_patch_review_only=1");
    }
}
