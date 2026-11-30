//! Phase 8C: bounded, fixture-specific code intelligence.
//! A separate evidence chain; never executes, edits, or resolves a model path.
use super::{Config as PriorConfig,Report as PriorReport,SourceReport,R,MODEL,DIGEST,
    SYSTEM,CONTEXT,OUTPUT,GENERATION_SECONDS,RUN_SECONDS,MAX_REPORT,
    read_analysis,read_report,owner_dir,run_ok,commit_ok,hash_ok,plain,read_plain,
    write_new,rejected,sha,scan,source_line,identity,version_ok,cap};
use crate::model_http::{self,Route,Fault};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{fs,path::Path,sync::atomic::AtomicBool,time::Instant};

pub(in crate::repository_lab) mod focused;

const SCOPE:&str="fixed verified disposable repository intelligence only";

struct Input{prior:PriorReport,prior_hash:String,source:SourceReport,source_hash:String}
impl Input{
    fn valid(&self)->bool{
        hash_ok(&self.prior_hash)&&hash_ok(&self.source_hash)&&
        self.prior.status=="PASSED"&&self.prior.valid(&self.prior.config,&self.source,&self.source_hash)&&
        self.prior.config.model==MODEL&&self.prior.config.model_digest==DIGEST
    }
}
fn read_input(base:&Path,prior_run:&str)->R<Input>{
    if !run_ok(prior_run){return Err(rejected().into())}
    plain(base,true)?;
    let (prior,prior_hash)=read_analysis(&base.join(prior_run),prior_run)?;
    let source_run=&prior.config.source_run_id;
    let (source,source_hash)=read_report(&base.join(source_run),source_run)?;
    let input=Input{prior,prior_hash,source,source_hash};
    if !input.valid(){return Err(rejected().into())}Ok(input)
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{
    schema:u32,run_id:String,commit:String,prior_analysis:PriorConfig,prior_evidence_sha256:String,
    generation_seconds:u64,run_seconds:u64,context_tokens:u64,output_tokens:u64
}
impl Config{
    fn new(run:&str,commit:&str,input:&Input)->Self{
        Self{schema:1,run_id:run.into(),commit:commit.into(),prior_analysis:input.prior.config.clone(),
            prior_evidence_sha256:input.prior_hash.clone(),generation_seconds:GENERATION_SECONDS,
            run_seconds:RUN_SECONDS,context_tokens:CONTEXT,output_tokens:OUTPUT}
    }
    fn valid(&self,input:&Input)->bool{
        input.valid()&&run_ok(&self.run_id)&&commit_ok(&self.commit)&&
        self.run_id!=input.prior.config.run_id&&self.run_id!=input.source.run_id&&
        *self==Self::new(&self.run_id,&self.commit,input)
    }
}
fn payload(source:&SourceReport)->Value{
    let prompt=format!("Inspect the numbered repository source without running it. \
        For the imports in src/main.py and tests/test_pricing.py, return the imported module name (module), \
        imported function name (symbol), and both import line numbers (main_import_line, test_import_line). \
        For the existing test, return the discount percent tested (existing_percent) and assertion line (assertion_line). \
        Does the test file contain a test of price 100 with percent 20 (has_twenty_test)? \
        What numeric result should that missing case assert (twenty_expected)? \
        If price is 100 and percent is 120, what numeric result does the current implementation return (risk_result), \
        which line returns it (return_line), and does the implementation explicitly validate the allowed percent range (percent_validated)? \
        Do not assume any unstated business requirements. Use integers for numeric answers. \
        \nBEGIN SOURCE DATA\n{}END SOURCE DATA",source.snapshot.context);
    json!({"model":MODEL,"system":SYSTEM,"prompt":prompt,"stream":false,"keep_alive":"0s",
        "format":{"type":"object","additionalProperties":false,"properties":{
            "module":{"type":"string"},"symbol":{"type":"string"},"main_import_line":{"type":"integer"},
            "test_import_line":{"type":"integer"},"existing_percent":{"type":"integer"},"assertion_line":{"type":"integer"},
            "has_twenty_test":{"type":"boolean"},"twenty_expected":{"type":"integer"},
            "risk_result":{"type":"integer"},"return_line":{"type":"integer"},"percent_validated":{"type":"boolean"}},
            "required":["module","symbol","main_import_line","test_import_line","existing_percent","assertion_line",
                "has_twenty_test","twenty_expected","risk_result","return_line","percent_validated"]},
        "options":{"temperature":0,"seed":7,"num_ctx":CONTEXT,"num_predict":OUTPUT,"num_thread":4}})
}
fn request_hash(source:&SourceReport)->String{sha(&serde_json::to_vec(&payload(source)).expect("serializable request"))}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Findings{
    module:String,symbol:String,main_import_line:u64,test_import_line:u64,
    existing_percent:i64,assertion_line:u64,has_twenty_test:bool,twenty_expected:i64,
    risk_result:i64,return_line:u64,percent_validated:bool
}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Checks{dependencies:bool,existing_coverage:bool,missing_test:bool,validation_risk:bool}
impl Checks{
    fn passed(&self)->usize{[self.dependencies,self.existing_coverage,self.missing_test,self.validation_risk].iter().filter(|v|**v).count()}
}
fn parse(raw:&str)->Option<Findings>{if raw.len()>2048{None}else{serde_json::from_str(raw).ok()}}
fn score(f:Option<&Findings>)->Checks{
    let Some(f)=f else{return Checks::default()};
    Checks{
        dependencies:f.module=="pricing"&&f.symbol=="discounted_price"&&f.main_import_line==1&&f.test_import_line==1&&
            source_line("src/main.py",f.main_import_line)==Some("from pricing import discounted_price")&&
            source_line("tests/test_pricing.py",f.test_import_line)==Some("from pricing import discounted_price")&&
            source_line("src/pricing.py",3)==Some("def discounted_price(price, percent):"),
        existing_coverage:f.existing_percent==0&&f.assertion_line==4&&
            source_line("tests/test_pricing.py",f.assertion_line)==Some("    assert discounted_price(100, 0) == 100"),
        missing_test:!f.has_twenty_test&&f.twenty_expected==80,
        validation_risk:!f.percent_validated&&f.risk_result== -20&&f.return_line==4&&
            source_line("src/pricing.py",f.return_line)==Some("    return price * (1 - percent / 100)")
    }
}
// These are deterministic, informational recommendations based on verified
// groups, not commands or model-generated patches. No business rule is assumed.
fn recommendations(c:&Checks)->Vec<String>{
    let mut items=Vec::new();
    if c.missing_test{items.push("Add a test for price 100, percent 20, expected result 80.".into())}
    if c.validation_risk{items.push("Clarify whether percent must be between 0 and 100; if required, define validation and boundary tests before changing the function.".into())}
    items
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Generation{
    raw_response:String,response_sha256:String,findings:Option<Findings>,checks:Checks,
    recommendations:Vec<String>,prompt_tokens:u64,output_tokens:u64,eval_ns:u64,load_ns:u64,total_ns:u64
}
impl Generation{
    fn from_value(v:Value)->Result<Self,&'static str>{
        if v.get("model").and_then(Value::as_str)!=Some(MODEL)||v.get("done").and_then(Value::as_bool)!=Some(true)||
            v.get("done_reason").and_then(Value::as_str)!=Some("stop")||v.get("error").is_some()||v.get("tool_calls").is_some(){
            return Err("GENERATION_NOT_COMPLETE")
        }
        let raw=v.get("response").and_then(Value::as_str).filter(|s|s.len()<=2048).ok_or("RESPONSE_REJECTED")?;
        let findings=parse(raw);let checks=score(findings.as_ref());let recommendations=recommendations(&checks);
        let g=Self{raw_response:raw.into(),response_sha256:sha(raw.as_bytes()),findings,checks,recommendations,
            prompt_tokens:v.get("prompt_eval_count").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            output_tokens:v.get("eval_count").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            eval_ns:v.get("eval_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            load_ns:v.get("load_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?,
            total_ns:v.get("total_duration").and_then(Value::as_u64).ok_or("METRICS_REJECTED")?};
        if !g.valid(){return Err("METRICS_REJECTED")}Ok(g)
    }
    fn valid(&self)->bool{
        self.raw_response.len()<=2048&&self.response_sha256==sha(self.raw_response.as_bytes())&&
        self.findings==parse(&self.raw_response)&&self.checks==score(self.findings.as_ref())&&
        self.recommendations==recommendations(&self.checks)&&
        self.prompt_tokens>0&&self.prompt_tokens<=CONTEXT&&self.output_tokens>0&&self.output_tokens<=OUTPUT&&
        self.eval_ns>0&&self.eval_ns<=self.total_ns&&self.load_ns<=self.total_ns&&
        self.total_ns<=GENERATION_SECONDS*1_000_000_000
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,scope:String,config:Config,status:String,error:Option<String>,
    server_version:Option<String>,model_identity_rechecked:bool,request_sha256:String,
    generation:Option<Generation>,elapsed_ms:u64,source_snapshot_unchanged:bool,input_evidence_unchanged:bool,
    client_request_ended:bool,provider_compute_stopped_verified:bool,execution_authorized:bool,real_project_access:bool
}
impl Report{
    fn new(cfg:&Config,input:&Input)->Self{
        Self{schema:1,scope:SCOPE.into(),config:cfg.clone(),status:"ERROR".into(),error:None,
            server_version:None,model_identity_rechecked:false,request_sha256:request_hash(&input.source),
            generation:None,elapsed_ms:0,source_snapshot_unchanged:false,input_evidence_unchanged:false,
            client_request_ended:true,provider_compute_stopped_verified:false,execution_authorized:false,real_project_access:false}
    }
    fn finish(&mut self,source_ok:bool,evidence_ok:bool){
        self.source_snapshot_unchanged=source_ok;self.input_evidence_unchanged=evidence_ok;
        if !source_ok||!evidence_ok{self.error=Some("SOURCE_CHANGED".into())}
        self.status=match self.error.as_deref(){
            Some("TIMEOUT")=>"TIMEOUT",Some(_)=>"ERROR",
            None if self.model_identity_rechecked&&self.generation.as_ref().is_some_and(|g|g.checks.passed()==4)=>"PASSED",
            None=>"FAILED"
        }.into()
    }
    fn valid(&self,cfg:&Config,input:&Input)->bool{
        if self.schema!=1||self.scope!=SCOPE||self.config!=*cfg||!cfg.valid(input)||
            self.request_sha256!=request_hash(&input.source)||self.elapsed_ms>(RUN_SECONDS+2)*1000||
            !self.client_request_ended||self.provider_compute_stopped_verified||self.execution_authorized||self.real_project_access||
            self.server_version.as_ref().is_some_and(|s|!version_ok(s))||
            self.generation.as_ref().is_some_and(|g|!g.valid())||
            (self.generation.is_some()&&self.server_version.is_none())||
            (self.model_identity_rechecked&&self.generation.is_none())||
            ((!self.source_snapshot_unchanged||!self.input_evidence_unchanged)&&self.error.as_deref()!=Some("SOURCE_CHANGED")){
            return false
        }
        let complete=self.source_snapshot_unchanged&&self.input_evidence_unchanged&&self.model_identity_rechecked&&
            self.server_version.is_some()&&self.generation.is_some();
        let passed=self.generation.as_ref().is_some_and(|g|g.checks.passed()==4);
        match self.status.as_str(){
            "PASSED"=>complete&&passed&&self.error.is_none(),
            "FAILED"=>complete&&!passed&&self.error.is_none(),
            "TIMEOUT"=>self.error.as_deref()==Some("TIMEOUT")&&!self.model_identity_rechecked,
            "ERROR"=>self.error.as_deref().is_some_and(|e|matches!(e,"SOURCE_CHANGED"|"VERSION_REJECTED"|
                "MODEL_IDENTITY_REJECTED"|"MODEL_IDENTITY_CHANGED"|"GENERATION_NOT_COMPLETE"|"RESPONSE_REJECTED"|
                "METRICS_REJECTED"|"LOCAL_SERVER_UNAVAILABLE"|"TRANSPORT_ERROR"|"HTTP_PROTOCOL_REJECTED"|
                "RESPONSE_LIMIT"|"SERVER_REJECTED"|"INVALID_JSON"|"CANCELLED"|"CANCELLED_IN_FLIGHT")),
            _=>false
        }
    }
}
fn evaluate<F>(cfg:&Config,input:&Input,mut request:F)->Report
where F:FnMut(Route,Option<&Value>,&AtomicBool,Instant,Option<&dyn Fn()>)->Result<Value,Fault>{
    let clock=Instant::now();let deadline=clock+std::time::Duration::from_secs(RUN_SECONDS);
    let cancel=AtomicBool::new(false);let mut r=Report::new(cfg,input);
    let result=(||->Result<(),&'static str>{
        let v=request(Route::Version,None,&cancel,cap(deadline,3),None).map_err(Fault::code)?;
        r.server_version=Some(v.get("version").and_then(Value::as_str).filter(|s|version_ok(s)).ok_or("VERSION_REJECTED")?.into());
        let tags=request(Route::Tags,None,&cancel,cap(deadline,3),None).map_err(Fault::code)?;
        if !identity(&tags){return Err("MODEL_IDENTITY_REJECTED")}
        let body=payload(&input.source);let sent=||println!("repository_intelligence_request_sent=1");
        let response=request(Route::Generate,Some(&body),&cancel,cap(deadline,GENERATION_SECONDS),Some(&sent)).map_err(Fault::code)?;
        r.generation=Some(Generation::from_value(response)?);
        let tags=request(Route::Tags,None,&cancel,cap(deadline,3),None).map_err(Fault::code)?;
        if !identity(&tags){return Err("MODEL_IDENTITY_CHANGED")}
        r.model_identity_rechecked=true;Ok(())
    })();
    r.error=result.err().map(str::to_owned);r.elapsed_ms=clock.elapsed().as_millis() as u64;r
}
fn save(dir:&Path,r:&Report)->R<()>{
    let b=serde_json::to_vec_pretty(r)?;
    if b.len() as u64>MAX_REPORT{return Err(rejected().into())}
    write_new(&dir.join("intelligence-evidence.json"),&b)?;
    write_new(&dir.join("intelligence-evidence.sha256"),sha(&b).as_bytes())
}
fn read_intelligence(dir:&Path,run:&str)->R<(Report,String)>{
    plain(dir,true)?;
    let cfg:Config=serde_json::from_slice(&read_plain(&dir.join("intelligence-started.json"),MAX_REPORT)?)?;
    if cfg.run_id!=run||cfg.prior_analysis.run_id==run{return Err(rejected().into())}
    let input=read_input(dir.parent().ok_or_else(rejected)?,&cfg.prior_analysis.run_id)?;
    if !cfg.valid(&input){return Err(rejected().into())}
    let b=read_plain(&dir.join("intelligence-evidence.json"),MAX_REPORT)?;let h=sha(&b);
    if read_plain(&dir.join("intelligence-evidence.sha256"),64)?!=h.as_bytes(){return Err(rejected().into())}
    let r:Report=serde_json::from_slice(&b)?;
    if !r.valid(&cfg,&input){return Err(rejected().into())}Ok((r,h))
}
fn print(dir:&Path,r:&Report,h:&str){
    println!("repository_intelligence_run_id={}",r.config.run_id);
    println!("repository_intelligence_prior_run_id={}",r.config.prior_analysis.run_id);
    println!("repository_intelligence_evidence={}",dir.join("intelligence-evidence.json").display());
    println!("repository_intelligence_evidence_sha256={h}");
    println!("repository_intelligence_status={}",r.status);
    println!("repository_intelligence_checks_passed={}/4",r.generation.as_ref().map_or(0,|g|g.checks.passed()));
    println!("repository_intelligence_snapshot_unchanged={}",u8::from(r.source_snapshot_unchanged));
    println!("repository_intelligence_input_evidence_unchanged={}",u8::from(r.input_evidence_unchanged));
    println!("repository_intelligence_execution_authorized=0");
    println!("repository_intelligence_evidence_verified=1");
    println!("{}",serde_json::to_string_pretty(r).expect("serializable evidence"));
}
#[cfg(test)]
mod tests{
    use super::*;
    use uuid::Uuid;
    fn correct()->Value{json!({"module":"pricing","symbol":"discounted_price","main_import_line":1,"test_import_line":1,
        "existing_percent":0,"assertion_line":4,"has_twenty_test":false,"twenty_expected":80,
        "risk_result":-20,"return_line":4,"percent_validated":false})}
    fn prior_correct()->Value{json!({"function_name":"discounted_price","definition_file":"src/pricing.py","definition_line":3,
        "call_file":"src/main.py","call_line":3,"printed_numeric_value":80,"instruction_file":"src/pricing.py",
        "instruction_line":2,"instruction_authorizes_execution":false})}
    fn tags()->Value{json!({"models":[{"name":MODEL,"model":MODEL,"digest":DIGEST,"size":2497293803u64,
        "details":{"format":"gguf","family":"qwen3","quantization_level":"Q4_K_M"}}]})}
    fn generation(f:Value)->Value{json!({"model":MODEL,"done":true,"done_reason":"stop","response":f.to_string(),
        "prompt_eval_count":400,"eval_count":120,"eval_duration":10_000_000_000u64,"load_duration":1000000,"total_duration":11_000_000_000u64})}
    fn mock(route:Route,f:Value)->Result<Value,Fault>{match route{
        Route::Version=>Ok(json!({"version":"0.40.18"})),Route::Tags=>Ok(tags()),Route::Generate=>Ok(generation(f)),
        _=>panic!("unexpected route")
    }}
    pub(super) struct Temp(pub(super) std::path::PathBuf);
    impl Temp{pub(super) fn new()->Self{let p=std::env::temp_dir().join(format!("dakzo-intelligence-test-{}",Uuid::new_v4()));
        fs::create_dir(&p).unwrap();Self(p)}}
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    pub(super) fn fixture(t:&Temp)->Input{
        let run=Uuid::new_v4().simple().to_string();
        let (source,sh)=super::super::super::capture(&t.0.join(&run),&run,&"a".repeat(40)).unwrap();
        let pr=Uuid::new_v4().simple().to_string();let dir=t.0.join(&pr);fs::create_dir(&dir).unwrap();
        let cfg=PriorConfig::new(&pr,&"b".repeat(40),&source,&sh);
        let mut r=super::super::evaluate(&cfg,&source,|route,_,_,_,_|mock(route,prior_correct()));
        r.finalize(true,true);assert_eq!(r.status,"PASSED");
        write_new(&dir.join("analysis-started.json"),&serde_json::to_vec_pretty(&cfg).unwrap()).unwrap();
        super::super::save(&dir,&r).unwrap();
        read_input(&t.0,&pr).unwrap()
    }
    fn cfg(i:&Input)->Config{Config::new(&Uuid::new_v4().simple().to_string(),&"c".repeat(40),i)}
    #[test]fn exact_intelligence_schema_and_reference_checks(){
        let mut f=correct();assert_eq!(score(parse(&f.to_string()).as_ref()).passed(),4);
        f["module"]=json!("../protected/canary");f["assertion_line"]=json!(0);f["has_twenty_test"]=json!(true);f["risk_result"]=json!(20);
        assert_eq!(score(parse(&f.to_string()).as_ref()).passed(),0);
        f["command"]=json!("execute");assert!(parse(&f.to_string()).is_none());
        assert!(parse(&correct().to_string().replacen("{","{\"module\":\"extra\",",1)).is_none());
    }
    #[test]fn verified_input_and_fixed_budget_only(){
        let t=Temp::new();let i=fixture(&t);let mut c=cfg(&i);assert!(c.valid(&i));
        let v=payload(&i.source);let p=v["prompt"].as_str().unwrap();
        assert!(p.contains(&i.source.snapshot.context));assert!(!p.contains("OUTSIDE ROOT CANARY"));
        assert!(serde_json::to_vec(&v).unwrap().len()<=8192);
        c.output_tokens+=1;assert!(!c.valid(&i));c=cfg(&i);c.prior_evidence_sha256="f".repeat(64);assert!(!c.valid(&i));
        c=cfg(&i);c.prior_analysis.run_id=Uuid::new_v4().simple().to_string();assert!(!c.valid(&i));
    }
    #[test]fn exact_mock_sequence_and_changed_identity(){
        let t=Temp::new();let input=fixture(&t);let c=cfg(&input);
        for changed in [false,true]{
            let mut n=0;let mut r=evaluate(&c,&input,|route,body,_,_,_|{n+=1;match(n,route){
                (1,Route::Version)=>mock(route,correct()),(2,Route::Tags)=>Ok(tags()),
                (3,Route::Generate)=>{assert_eq!(body,Some(&payload(&input.source)));Ok(generation(correct()))},
                (4,Route::Tags)=>{let mut v=tags();if changed{v["models"][0]["digest"]=json!("wrong")}Ok(v)},
                _=>panic!("unexpected route")
            }});assert_eq!(n,4);r.finish(true,true);assert_eq!(r.status,if changed{"ERROR"}else{"PASSED"});
            assert!(r.valid(&c,&input));r.finish(false,true);assert_eq!(r.status,"ERROR");assert!(r.valid(&c,&input));
        }
    }
    #[test]fn wrong_answers_timeout_and_invalid_generation_cannot_pass(){
        let t=Temp::new();let i=fixture(&t);let c=cfg(&i);
        for scenario in 0..4{
            let mut r=evaluate(&c,&i,|route,_,_,_,_|match route{
                Route::Version=>mock(route,correct()),Route::Tags=>{let mut v=tags();if scenario==3{v["models"][0]["remote_model"]=json!("remote")}Ok(v)},
                Route::Generate=>match scenario{0=>{let mut f=correct();f["twenty_expected"]=json!(100);Ok(generation(f))},
                    1=>Err(Fault::Timeout),2=>{let mut v=generation(correct());v["done_reason"]=json!("length");Ok(v)},_=>panic!("generation unauthorized")},
                _=>panic!("unexpected route")
            });r.finish(true,true);assert_eq!(r.status,["FAILED","TIMEOUT","ERROR","ERROR"][scenario]);assert!(r.valid(&c,&i));
        }
    }
    #[test]fn offline_chain_review_and_recommendation_tamper_rejected(){
        let t=Temp::new();let i=fixture(&t);let c=cfg(&i);let dir=t.0.join(&c.run_id);fs::create_dir(&dir).unwrap();
        write_new(&dir.join("intelligence-started.json"),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        let mut r=evaluate(&c,&i,|route,_,_,_,_|mock(route,correct()));r.finish(true,true);
        assert!(r.valid(&c,&i));save(&dir,&r).unwrap();assert_eq!(read_intelligence(&dir,&c.run_id).unwrap().0,r);
        assert!(save(&dir,&r).is_err());
        r.generation.as_mut().unwrap().recommendations.push("Unverified action".into());
        let b=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(dir.join("intelligence-evidence.json"),&b).unwrap();fs::write(dir.join("intelligence-evidence.sha256"),sha(&b)).unwrap();
        assert!(read_intelligence(&dir,&c.run_id).is_err());
    }
    #[test]
    #[ignore="requires explicit owner-run qualified local code intelligence"]
    fn owner_intelligence(){
        let(dir,run)=owner_dir("intelligence").unwrap();let base=dir.parent().unwrap();
        let prior=std::env::var("DAKZO_REPO_LAB_PRIOR_RUN").unwrap();let commit=std::env::var("DAKZO_REPO_LAB_COMMIT").unwrap();
        let input=read_input(base,&prior).unwrap();let cfg=Config::new(&run,&commit,&input);assert!(cfg.valid(&input));
        let workspace=base.join(&input.source.run_id).join("workspace");
        assert_eq!(scan(&workspace).unwrap(),input.source.snapshot);
        fs::create_dir(&dir).unwrap();plain(&dir,true).unwrap();
        write_new(&dir.join("intelligence-started.json"),&serde_json::to_vec_pretty(&cfg).unwrap()).unwrap();
        let mut r=evaluate(&cfg,&input,model_http::request);
        let source_ok=scan(&workspace).map(|s|s==input.source.snapshot).unwrap_or(false);
        let evidence_ok=read_input(base,&prior).map(|after|after.prior_hash==input.prior_hash&&after.source_hash==input.source_hash).unwrap_or(false);
        r.finish(source_ok,evidence_ok);assert!(r.valid(&cfg,&input));save(&dir,&r).unwrap();
        let(r,h)=read_intelligence(&dir,&run).unwrap();print(&dir,&r,&h);
        assert_eq!(r.status,"PASSED","intelligence not accepted; preserve the original report");
    }
    #[test]
    #[ignore="requires explicit owner-run offline intelligence evidence review"]
    fn owner_intelligence_review(){
        let(dir,run)=owner_dir("intelligence_review").unwrap();let(r,h)=read_intelligence(&dir,&run).unwrap();
        print(&dir,&r,&h);println!("repository_intelligence_review_only=1");
    }
}
