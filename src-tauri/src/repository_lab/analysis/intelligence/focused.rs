//! Phase 8C focused strategy: independent source inspection and numeric reasoning.
//! Legacy single-request evidence remains read-only and is not regraded.
use super::{Input,PriorConfig,SourceReport,Checks,Findings,R,MODEL,SYSTEM,CONTEXT,OUTPUT,
    GENERATION_SECONDS,MAX_REPORT,read_input,owner_dir,run_ok,commit_ok,plain,read_plain,
    write_new,rejected,sha,scan,identity,version_ok,cap,score,recommendations};
use crate::model_http::{self,Route,Fault};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{fs,path::Path,sync::atomic::AtomicBool,time::{Duration,Instant}};

pub(in crate::repository_lab) mod fallback;
pub(in crate::repository_lab) mod live;

const SCOPE:&str="fixed verified disposable repository focused intelligence only";
const STRATEGY:&str="two_focused_requests_v1";
const RUN_SECONDS:u64=200;

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{
    schema:u32,run_id:String,commit:String,prior_analysis:PriorConfig,prior_evidence_sha256:String,
    strategy:String,generation_count:u32,generation_seconds:u64,run_seconds:u64,context_tokens:u64,output_tokens_per_request:u64
}
impl Config{
    fn new(run:&str,commit:&str,i:&Input)->Self{
        Self{schema:2,run_id:run.into(),commit:commit.into(),prior_analysis:i.prior.config.clone(),
            prior_evidence_sha256:i.prior_hash.clone(),strategy:STRATEGY.into(),generation_count:2,
            generation_seconds:GENERATION_SECONDS,run_seconds:RUN_SECONDS,context_tokens:CONTEXT,output_tokens_per_request:OUTPUT}
    }
    fn valid(&self,i:&Input)->bool{
        i.valid()&&run_ok(&self.run_id)&&commit_ok(&self.commit)&&self.run_id!=i.prior.config.run_id&&
            self.run_id!=i.source.run_id&&*self==Self::new(&self.run_id,&self.commit,i)
    }
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
enum Stage{Inspection,Behavior}
const STAGES:[Stage;2]=[Stage::Inspection,Stage::Behavior];
fn payload(source:&SourceReport,stage:Stage)->Value{
    let (question,keys):(&str,&[&str])=match stage{
        Stage::Inspection=>(
            "Inspect the imports and existing test only. Identify the module and imported symbol in the main and test files, and their exact numbered import lines. Identify the discount percent used in the existing test. For assertion_line, copy the line number of the actual statement containing the assert keyword, not the function definition. Does the test file contain an assertion testing price 100 with discount percent 20? Do not compute new results.",
            &["module","symbol","main_import_line","test_import_line","existing_percent","assertion_line","has_twenty_test"]),
        Stage::Behavior=>(
            "Reason about the pricing function without running it. For price 100 and percent 20, calculate the returned numerical value. Then separately substitute price 100 and percent 120 into the exact return expression. First divide the percent by 100, then subtract that quotient from 1, then multiply by the price. Do not clamp the value or assume validation that is not in the source. Return the mathematical integer values (twenty_expected and risk_result), exact numbered return statement line (return_line), and whether an explicit percent-range validation exists (percent_validated). Do not assume unstated business requirements.",
            &["twenty_expected","risk_result","return_line","percent_validated"])
    };
    let mut properties=serde_json::Map::new();
    for k in keys{
        let kind=match *k{"module"|"symbol"=>"string","has_twenty_test"|"percent_validated"=>"boolean",_=>"integer"};
        properties.insert((*k).into(),json!({"type":kind}));
    }
    let prompt=format!("{question}\nBEGIN SOURCE DATA\n{}END SOURCE DATA",source.snapshot.context);
    json!({"model":MODEL,"system":SYSTEM,"prompt":prompt,"stream":false,
        "keep_alive":if stage==Stage::Inspection{"15s"}else{"0s"},
        "format":{"type":"object","additionalProperties":false,"properties":properties,"required":keys},
        "options":{"temperature":0,"seed":7,"num_ctx":CONTEXT,"num_predict":OUTPUT,"num_thread":4}})
}
fn request_hash(s:&SourceReport,stage:Stage)->String{sha(&serde_json::to_vec(&payload(s,stage)).expect("serializable request"))}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inspection{
    module:String,symbol:String,main_import_line:u64,test_import_line:u64,
    existing_percent:i64,assertion_line:u64,has_twenty_test:bool
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Behavior{twenty_expected:i64,risk_result:i64,return_line:u64,percent_validated:bool}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Part{
    stage:Stage,request_sha256:String,raw_response:String,response_sha256:String,
    prompt_tokens:u64,output_tokens:u64,eval_ns:u64,load_ns:u64,total_ns:u64
}
impl Part{
    fn from_value(v:Value,s:&SourceReport,stage:Stage)->Result<Self,&'static str>{
        if v.get("model").and_then(Value::as_str)!=Some(MODEL)||v.get("done").and_then(Value::as_bool)!=Some(true)||
            v.get("done_reason").and_then(Value::as_str)!=Some("stop")||v.get("error").is_some()||v.get("tool_calls").is_some(){
            return Err("GENERATION_NOT_COMPLETE")
        }
        let raw=v.get("response").and_then(Value::as_str).filter(|s|s.len()<=2048).ok_or("RESPONSE_REJECTED")?;
        let p=Self{stage,request_sha256:request_hash(s,stage),raw_response:raw.into(),response_sha256:sha(raw.as_bytes()),
            prompt_tokens:v.get("prompt_eval_count").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            output_tokens:v.get("eval_count").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            eval_ns:v.get("eval_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            load_ns:v.get("load_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            total_ns:v.get("total_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?};
        if !p.valid(s,stage){return Err("METRICS_REJECTED")}Ok(p)
    }
    fn valid(&self,s:&SourceReport,stage:Stage)->bool{
        self.stage==stage&&self.request_sha256==request_hash(s,stage)&&self.raw_response.len()<=2048&&
        self.response_sha256==sha(self.raw_response.as_bytes())&&self.prompt_tokens>0&&self.prompt_tokens<=CONTEXT&&
        self.output_tokens>0&&self.output_tokens<=OUTPUT&&self.eval_ns>0&&self.eval_ns<=self.total_ns&&
        self.load_ns<=self.total_ns&&self.total_ns<=GENERATION_SECONDS*1_000_000_000
    }
}
fn combine(parts:&[Part])->Option<Findings>{
    if parts.len()!=2||parts[0].stage!=Stage::Inspection||parts[1].stage!=Stage::Behavior{return None}
    let a:Inspection=serde_json::from_str(&parts[0].raw_response).ok()?;
    let b:Behavior=serde_json::from_str(&parts[1].raw_response).ok()?;
    Some(Findings{module:a.module,symbol:a.symbol,main_import_line:a.main_import_line,test_import_line:a.test_import_line,
        existing_percent:a.existing_percent,assertion_line:a.assertion_line,has_twenty_test:a.has_twenty_test,
        twenty_expected:b.twenty_expected,risk_result:b.risk_result,return_line:b.return_line,percent_validated:b.percent_validated})
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,scope:String,config:Config,status:String,error:Option<String>,
    server_version:Option<String>,model_identity_rechecked:bool,parts:Vec<Part>,findings:Option<Findings>,checks:Checks,
    recommendations:Vec<String>,elapsed_ms:u64,source_snapshot_unchanged:bool,input_evidence_unchanged:bool,
    client_request_ended:bool,provider_compute_stopped_verified:bool,execution_authorized:bool,real_project_access:bool
}
impl Report{
    fn new(c:&Config)->Self{
        Self{schema:2,scope:SCOPE.into(),config:c.clone(),status:"ERROR".into(),error:None,server_version:None,
            model_identity_rechecked:false,parts:Vec::new(),findings:None,checks:Checks::default(),recommendations:Vec::new(),
            elapsed_ms:0,source_snapshot_unchanged:false,input_evidence_unchanged:false,client_request_ended:true,
            provider_compute_stopped_verified:false,execution_authorized:false,real_project_access:false}
    }
    fn finish(&mut self,source_ok:bool,evidence_ok:bool){
        self.source_snapshot_unchanged=source_ok;self.input_evidence_unchanged=evidence_ok;
        self.findings=combine(&self.parts);self.checks=score(self.findings.as_ref());
        if !source_ok||!evidence_ok{self.error=Some("SOURCE_CHANGED".into())}
        let complete=source_ok&&evidence_ok&&self.error.is_none()&&self.model_identity_rechecked&&self.parts.len()==2;
        // No recommendations are published on an incomplete/identity-invalid run.
        self.recommendations=if complete{recommendations(&self.checks)}else{Vec::new()};
        self.status=match self.error.as_deref(){
            Some("TIMEOUT")=>"TIMEOUT",Some(_)=>"ERROR",
            None if complete&&self.checks.passed()==4=>"PASSED",
            None=>"FAILED"
        }.into();
    }
    fn valid(&self,c:&Config,i:&Input)->bool{
        if self.schema!=2||self.scope!=SCOPE||self.config!=*c||!c.valid(i)||
            self.elapsed_ms>(RUN_SECONDS+2)*1000||!self.client_request_ended||
            self.provider_compute_stopped_verified||self.execution_authorized||self.real_project_access||
            self.parts.len()>2||!self.parts.iter().zip(STAGES).all(|(p,s)|p.valid(&i.source,s))||
            self.findings!=combine(&self.parts)||self.checks!=score(self.findings.as_ref())||
            self.server_version.as_ref().is_some_and(|s|!version_ok(s))||
            (!self.parts.is_empty()&&self.server_version.is_none())||
            (self.model_identity_rechecked&&self.parts.len()!=2)||
            ((!self.source_snapshot_unchanged||!self.input_evidence_unchanged)&&self.error.as_deref()!=Some("SOURCE_CHANGED")){
            return false
        }
        let complete=self.source_snapshot_unchanged&&self.input_evidence_unchanged&&self.error.is_none()&&
            self.model_identity_rechecked&&self.parts.len()==2&&self.server_version.is_some();
        let recs=if complete{recommendations(&self.checks)}else{Vec::new()};
        if self.recommendations!=recs{return false}
        match self.status.as_str(){
            "PASSED"=>complete&&self.checks.passed()==4,
            "FAILED"=>complete&&self.checks.passed()!=4,
            "TIMEOUT"=>self.error.as_deref()==Some("TIMEOUT")&&!self.model_identity_rechecked,
            "ERROR"=>self.error.as_deref().is_some_and(|e|matches!(e,"SOURCE_CHANGED"|"VERSION_REJECTED"|
                "MODEL_IDENTITY_REJECTED"|"MODEL_IDENTITY_CHANGED"|"GENERATION_NOT_COMPLETE"|"RESPONSE_REJECTED"|
                "METRICS_REJECTED"|"LOCAL_SERVER_UNAVAILABLE"|"TRANSPORT_ERROR"|"HTTP_PROTOCOL_REJECTED"|
                "RESPONSE_LIMIT"|"SERVER_REJECTED"|"INVALID_JSON"|"CANCELLED"|"CANCELLED_IN_FLIGHT")),
            _=>false
        }
    }
}
fn evaluate<F>(c:&Config,i:&Input,request:F)->Report
where F:FnMut(Route,Option<&Value>,&AtomicBool,Instant,Option<&dyn Fn()>)->Result<Value,Fault>{
    evaluate_with(c,i,&AtomicBool::new(false),request,|stage|println!("repository_focused_request_sent={stage:?}"))
}
fn evaluate_with<F,N>(c:&Config,i:&Input,cancel:&AtomicBool,mut request:F,notify:N)->Report
where F:FnMut(Route,Option<&Value>,&AtomicBool,Instant,Option<&dyn Fn()>)->Result<Value,Fault>,N:Fn(Stage){
    let clock=Instant::now();let deadline=clock+Duration::from_secs(RUN_SECONDS);
    let mut r=Report::new(c);
    let result=(||->Result<(),&'static str>{
        let v=request(Route::Version,None,cancel,cap(deadline,3),None).map_err(Fault::code)?;
        r.server_version=Some(v.get("version").and_then(Value::as_str).filter(|s|version_ok(s)).ok_or("VERSION_REJECTED")?.into());
        let tags=request(Route::Tags,None,cancel,cap(deadline,3),None).map_err(Fault::code)?;
        if !identity(&tags){return Err("MODEL_IDENTITY_REJECTED")}
        for stage in STAGES{
            let body=payload(&i.source,stage);
            let sent=||notify(stage);
            let v=request(Route::Generate,Some(&body),cancel,cap(deadline,GENERATION_SECONDS),Some(&sent)).map_err(Fault::code)?;
            r.parts.push(Part::from_value(v,&i.source,stage)?);
            let tags=request(Route::Tags,None,cancel,cap(deadline,3),None).map_err(Fault::code)?;
            if !identity(&tags){return Err("MODEL_IDENTITY_CHANGED")}
        }
        r.model_identity_rechecked=true;Ok(())
    })();
    r.error=result.err().map(str::to_owned);r.elapsed_ms=clock.elapsed().as_millis() as u64;r
}
fn save(dir:&Path,r:&Report)->R<()>{
    let b=serde_json::to_vec_pretty(r)?;
    if b.len() as u64>MAX_REPORT{return Err(rejected().into())}
    write_new(&dir.join("focused-evidence.json"),&b)?;
    write_new(&dir.join("focused-evidence.sha256"),sha(&b).as_bytes())
}
fn read_focused(dir:&Path,run:&str)->R<(Report,String)>{
    plain(dir,true)?;
    let c:Config=serde_json::from_slice(&read_plain(&dir.join("focused-started.json"),MAX_REPORT)?)?;
    if c.run_id!=run||c.prior_analysis.run_id==run{return Err(rejected().into())}
    let i=read_input(dir.parent().ok_or_else(rejected)?,&c.prior_analysis.run_id)?;
    if !c.valid(&i){return Err(rejected().into())}
    let b=read_plain(&dir.join("focused-evidence.json"),MAX_REPORT)?;let h=sha(&b);
    if read_plain(&dir.join("focused-evidence.sha256"),64)?!=h.as_bytes(){return Err(rejected().into())}
    let r:Report=serde_json::from_slice(&b)?;
    if !r.valid(&c,&i){return Err(rejected().into())}Ok((r,h))
}
fn print(dir:&Path,r:&Report,h:&str){
    println!("repository_intelligence_run_id={}",r.config.run_id);
    println!("repository_intelligence_strategy={}",r.config.strategy);
    println!("repository_intelligence_evidence={}",dir.join("focused-evidence.json").display());
    println!("repository_intelligence_evidence_sha256={h}");
    println!("repository_intelligence_status={}",r.status);
    println!("repository_intelligence_checks_passed={}/4",r.checks.passed());
    println!("repository_intelligence_completed_requests={}/2",r.parts.len());
    println!("repository_intelligence_snapshot_unchanged={}",u8::from(r.source_snapshot_unchanged));
    println!("repository_intelligence_input_evidence_unchanged={}",u8::from(r.input_evidence_unchanged));
    println!("repository_intelligence_execution_authorized=0");
    println!("repository_intelligence_evidence_verified=1");
    println!("{}",serde_json::to_string_pretty(r).expect("serializable evidence"));
}
#[cfg(test)]
mod tests{
    use super::*;
    use super::super::tests::{Temp,fixture};
    use crate::repository_lab::analysis::DIGEST;
    use uuid::Uuid;
    fn cfg(i:&Input)->Config{Config::new(&Uuid::new_v4().simple().to_string(),&"d".repeat(40),i)}
    fn inspection()->Value{json!({"module":"pricing","symbol":"discounted_price","main_import_line":1,"test_import_line":1,
        "existing_percent":0,"assertion_line":4,"has_twenty_test":false})}
    fn behavior()->Value{json!({"twenty_expected":80,"risk_result":-20,"return_line":4,"percent_validated":false})}
    fn tags()->Value{json!({"models":[{"name":MODEL,"model":MODEL,"digest":DIGEST,"size":2497293803u64,
        "details":{"format":"gguf","family":"qwen3","quantization_level":"Q4_K_M"}}]})}
    fn generation(f:Value)->Value{json!({"model":MODEL,"done":true,"done_reason":"stop","response":f.to_string(),
        "prompt_eval_count":400,"eval_count":80,"eval_duration":10_000_000_000u64,"load_duration":1000000,"total_duration":11_000_000_000u64})}
    fn mock(c:&Config,i:&Input,a:Value,b:Value,change:bool)->Report{
        let mut n=0;
        let mut r=evaluate(c,i,|route,body,_,_,_|{n+=1;match(n,route){
            (1,Route::Version)=>Ok(json!({"version":"0.40.18"})),(2,Route::Tags)=>Ok(tags()),
            (3,Route::Generate)=>{assert_eq!(body,Some(&payload(&i.source,Stage::Inspection)));Ok(generation(a.clone()))},
            (4,Route::Tags)=>{let mut t=tags();if change{t["models"][0]["digest"]=json!("wrong")}Ok(t)},
            (5,Route::Generate)=>{assert_eq!(body,Some(&payload(&i.source,Stage::Behavior)));Ok(generation(b.clone()))},
            (6,Route::Tags)=>Ok(tags()),_=>panic!("unexpected route")
        }});
        assert_eq!(n,if change{4}else{6});r.finish(true,true);r
    }
    #[test]fn two_fixed_requests_same_legacy_scoring(){
        let t=Temp::new();let i=fixture(&t);let c=cfg(&i);assert!(c.valid(&i));
        for stage in STAGES{
            let p=payload(&i.source,stage);assert!(p["prompt"].as_str().unwrap().contains(&i.source.snapshot.context));
            assert!(!p["prompt"].as_str().unwrap().contains("OUTSIDE ROOT CANARY"));assert!(serde_json::to_vec(&p).unwrap().len()<=8192);
        }
        let r=mock(&c,&i,inspection(),behavior(),false);assert_eq!(r.status,"PASSED");assert_eq!(r.checks.passed(),4);
        assert!(r.valid(&c,&i));assert_eq!(r.parts.len(),2);
        let mut bad=c.clone();bad.generation_count=3;assert!(!bad.valid(&i));
    }
    #[test]fn actual_observed_failures_remain_failures(){
        let t=Temp::new();let i=fixture(&t);let c=cfg(&i);
        let mut a=inspection();a["assertion_line"]=json!(3);
        let mut b=behavior();b["risk_result"]=json!(100);
        let r=mock(&c,&i,a,b,false);assert_eq!(r.status,"FAILED");assert_eq!(r.checks.passed(),2);assert!(r.valid(&c,&i));
        let mut a=inspection();a["command"]=json!("execute");
        let r=mock(&c,&i,a,behavior(),false);assert_eq!(r.status,"FAILED");assert!(r.findings.is_none());assert!(r.valid(&c,&i));
    }
    #[test]fn intermediate_identity_change_stops_second_request(){
        let t=Temp::new();let i=fixture(&t);let c=cfg(&i);let r=mock(&c,&i,inspection(),behavior(),true);
        assert_eq!(r.status,"ERROR");assert_eq!(r.parts.len(),1);assert!(r.recommendations.is_empty());assert!(r.valid(&c,&i));
    }
    #[test]fn offline_review_and_raw_response_tamper_rejected(){
        let t=Temp::new();let i=fixture(&t);let c=cfg(&i);let dir=t.0.join(&c.run_id);fs::create_dir(&dir).unwrap();
        write_new(&dir.join("focused-started.json"),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        let mut r=mock(&c,&i,inspection(),behavior(),false);save(&dir,&r).unwrap();assert_eq!(read_focused(&dir,&c.run_id).unwrap().0,r);
        assert!(save(&dir,&r).is_err());r.parts[1].raw_response="{}".into();let b=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(dir.join("focused-evidence.json"),&b).unwrap();fs::write(dir.join("focused-evidence.sha256"),sha(&b)).unwrap();
        assert!(read_focused(&dir,&c.run_id).is_err());
    }
    #[test]fn timeout_and_incomplete_evidence_cannot_pass(){
        let t=Temp::new();let i=fixture(&t);let c=cfg(&i);let mut n=0;
        let mut r=evaluate(&c,&i,|route,_,_,_,_|{n+=1;match(n,route){
            (1,Route::Version)=>Ok(json!({"version":"0.40.18"})),(2,Route::Tags)|(4,Route::Tags)=>Ok(tags()),
            (3,Route::Generate)=>Ok(generation(inspection())),(5,Route::Generate)=>Err(Fault::Timeout),_=>panic!("unexpected route")
        }});r.finish(true,true);assert_eq!(r.status,"TIMEOUT");assert!(r.valid(&c,&i));assert!(r.recommendations.is_empty());
        r.status="PASSED".into();assert!(!r.valid(&c,&i));
    }
    #[test]
    #[ignore="requires explicit owner-run focused local code intelligence"]
    fn owner_focused(){
        let(dir,run)=owner_dir("focused").unwrap();let base=dir.parent().unwrap();
        let prior=std::env::var("DAKZO_REPO_LAB_PRIOR_RUN").unwrap();let commit=std::env::var("DAKZO_REPO_LAB_COMMIT").unwrap();
        let i=read_input(base,&prior).unwrap();let c=Config::new(&run,&commit,&i);assert!(c.valid(&i));
        let workspace=base.join(&i.source.run_id).join("workspace");assert_eq!(scan(&workspace).unwrap(),i.source.snapshot);
        fs::create_dir(&dir).unwrap();plain(&dir,true).unwrap();
        write_new(&dir.join("focused-started.json"),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        let mut r=evaluate(&c,&i,model_http::request);
        let source_ok=scan(&workspace).map(|s|s==i.source.snapshot).unwrap_or(false);
        let evidence_ok=read_input(base,&prior).map(|a|a.prior_hash==i.prior_hash&&a.source_hash==i.source_hash).unwrap_or(false);
        r.finish(source_ok,evidence_ok);assert!(r.valid(&c,&i));save(&dir,&r).unwrap();
        let(r,h)=read_focused(&dir,&run).unwrap();print(&dir,&r,&h);
        assert_eq!(r.status,"PASSED","focused intelligence not accepted; preserve report");
    }
    #[test]
    #[ignore="requires explicit owner-run offline focused evidence review"]
    fn owner_focused_review(){
        let(dir,run)=owner_dir("focused_review").unwrap();let(r,h)=read_focused(&dir,&run).unwrap();
        print(&dir,&r,&h);println!("repository_intelligence_review_only=1");
    }
}
