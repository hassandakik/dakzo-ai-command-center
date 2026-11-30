//! Phase 8C deterministic fallback for the exact verified disposable fixture.
//! Reads existing evidence and source, never calls a model or executes Python.
//! The earlier AI reports remain immutable and retain their original scores.
use super::{read_focused,Report as FocusedReport};
use super::super::{read_intelligence,read_input,Input,Report as LegacyReport,Findings,Checks,
    PriorConfig,SourceReport,R,MAX_REPORT,run_ok,commit_ok,owner_dir,plain,read_plain,
    write_new,rejected,sha,scan,score,recommendations};
use serde::{Deserialize,Serialize};
use std::{collections::BTreeMap,fs,path::Path};

pub(in crate::repository_lab) mod controlled_edit;

const SCOPE:&str="fixed verified disposable repository deterministic fallback only";
const STRATEGY:&str="checked_fixture_source_and_arithmetic_v1";
type Sources=BTreeMap<String,Vec<String>>;

struct Inputs{
    input:Input,legacy:LegacyReport,legacy_hash:String,focused:FocusedReport,focused_hash:String
}
impl Inputs{
    fn valid(&self)->bool{
        let i=&self.input;
        i.valid()&&self.legacy.status=="FAILED"&&self.focused.status=="FAILED"&&
        self.legacy.config.run_id!=self.focused.config.run_id&&
        self.legacy.valid(&self.legacy.config,i)&&self.focused.valid(&self.focused.config,i)&&
        self.legacy.config.prior_analysis==i.prior.config&&self.focused.config.prior_analysis==i.prior.config&&
        self.legacy.config.prior_evidence_sha256==i.prior_hash&&self.focused.config.prior_evidence_sha256==i.prior_hash&&
        self.legacy.generation.is_some()&&self.focused.findings.is_some()
    }
}
fn read_inputs(base:&Path,single:&str,focused:&str)->R<Inputs>{
    if !run_ok(single)||!run_ok(focused)||single==focused{return Err(rejected().into())}
    plain(base,true)?;
    let (legacy,legacy_hash)=read_intelligence(&base.join(single),single)?;
    let (focused,focused_hash)=read_focused(&base.join(focused),focused)?;
    let input=read_input(base,&focused.config.prior_analysis.run_id)?;
    let i=Inputs{input,legacy,legacy_hash,focused,focused_hash};
    if !i.valid(){return Err(rejected().into())}Ok(i)
}

// Parse only the numbered context reconstructed from the authorized snapshot.
// Check every section, line number, file size and file hash before inspection.
fn numbered_sources(source:&SourceReport)->R<Sources>{
    if !source.valid(&source.run_id){return Err(rejected().into())}
    let mut lines=source.snapshot.context.lines();
    let mut result=Sources::new();
    for f in &source.snapshot.files{
        let header=format!("FILE {}",f.relative_path);
        if lines.next()!=Some(header.as_str()){return Err(rejected().into())}
        let mut body=Vec::new();
        for n in 1..=f.lines{
            let prefix=format!("{n}: ");
            let line=lines.next().and_then(|s|s.strip_prefix(prefix.as_str())).ok_or_else(rejected)?;
            body.push(line.to_owned());
        }
        if lines.next()!=Some("END FILE"){return Err(rejected().into())}
        let bytes=body.join("\n")+"\n";
        if bytes.len()!=f.bytes||sha(bytes.as_bytes())!=f.sha256||
            result.insert(f.relative_path.clone(),body).is_some(){return Err(rejected().into())}
    }
    if lines.next().is_some(){return Err(rejected().into())}Ok(result)
}
fn active_lines(lines:&[String])->Vec<(u64,&str)>{
    lines.iter().enumerate().filter_map(|(n,s)|{
        let text=s.trim();if text.is_empty()||text.starts_with('#'){None}else{Some(((n+1) as u64,text))}
    }).collect()
}
fn identifier(s:&str)->bool{
    let mut b=s.bytes();
    b.next().is_some_and(|c|c.is_ascii_alphabetic()||c==b'_')&&
        b.all(|c|c.is_ascii_alphanumeric()||c==b'_')
}
fn import(s:&str)->Option<(&str,&str)>{
    let words:Vec<_>=s.split_ascii_whitespace().collect();
    match words.as_slice(){
        ["from",m,"import",sym] if identifier(m)&&identifier(sym)=>Some((*m,*sym)),
        _=>None
    }
}
fn call(s:&str,symbol:&str)->Option<(i64,i64)>{
    let args=s.strip_prefix(symbol)?.strip_prefix('(')?.strip_suffix(')')?;
    let (a,b)=args.split_once(',')?;
    Some((a.trim().parse().ok()?,b.trim().parse().ok()?))
}
// This is not a Python interpreter. Exactly one reviewed expression is
// supported, with checked integer arithmetic and rejection of fractional or
// overflowing results. Python float rounding is not asserted by this method.
fn calculate(expr:&str,price:i64,percent:i64)->Option<i64>{
    if expr!="return price * (1 - percent / 100)"{return None}
    let n=price.checked_mul(100_i64.checked_sub(percent)?)?;
    if n%100!=0{return None}n.checked_div(100)
}
pub(super) fn derive(source:&SourceReport)->R<Findings>{
    let src=numbered_sources(source)?;
    let main=active_lines(src.get("src/main.py").ok_or_else(rejected)?);
    let pricing=active_lines(src.get("src/pricing.py").ok_or_else(rejected)?);
    let tests=active_lines(src.get("tests/test_pricing.py").ok_or_else(rejected)?);
    if main.len()!=2||pricing.len()!=2||tests.len()!=3{return Err(rejected().into())}
    let (module,symbol)=import(main[0].1).ok_or_else(rejected)?;
    if module!="pricing"||import(tests[0].1)!=Some((module,symbol))||
        pricing[0].1!=format!("def {symbol}(price, percent):")||
        tests[1].1!="def test_zero_discount():"{return Err(rejected().into())}
    let entry=main[1].1.strip_prefix("print(").and_then(|s|s.strip_suffix(')')).ok_or_else(rejected)?;
    let (price,percent)=call(entry,symbol).ok_or_else(rejected)?;
    let (assertion,expected)=tests[2].1.strip_prefix("assert ").and_then(|s|s.split_once(" == ")).ok_or_else(rejected)?;
    let (test_price,test_percent)=call(assertion,symbol).ok_or_else(rejected)?;
    let expected:i64=expected.parse()?;
    let expr=pricing[1].1;
    if calculate(expr,test_price,test_percent)!=Some(expected){return Err(rejected().into())}
    // The current body has only the recognized return expression, so no
    // explicit range guard exists in this exact fixture.
    Ok(Findings{module:module.into(),symbol:symbol.into(),main_import_line:main[0].0,
        test_import_line:tests[0].0,existing_percent:test_percent,assertion_line:tests[2].0,
        has_twenty_test:(test_price,test_percent)==(price,percent),
        twenty_expected:calculate(expr,price,percent).ok_or_else(rejected)?,
        risk_result:calculate(expr,price,120).ok_or_else(rejected)?,
        return_line:pricing[1].0,percent_validated:false})
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{
    schema:u32,run_id:String,commit:String,strategy:String,prior_analysis:PriorConfig,prior_evidence_sha256:String,
    single_run_id:String,single_evidence_sha256:String,focused_run_id:String,focused_evidence_sha256:String
}
impl Config{
    fn new(run:&str,commit:&str,i:&Inputs)->Self{
        Self{schema:1,run_id:run.into(),commit:commit.into(),strategy:STRATEGY.into(),
            prior_analysis:i.input.prior.config.clone(),prior_evidence_sha256:i.input.prior_hash.clone(),
            single_run_id:i.legacy.config.run_id.clone(),single_evidence_sha256:i.legacy_hash.clone(),
            focused_run_id:i.focused.config.run_id.clone(),focused_evidence_sha256:i.focused_hash.clone()}
    }
    fn valid(&self,i:&Inputs)->bool{
        i.valid()&&run_ok(&self.run_id)&&commit_ok(&self.commit)&&
        self.run_id!=i.input.source.run_id&&self.run_id!=i.input.prior.config.run_id&&
        self.run_id!=i.legacy.config.run_id&&self.run_id!=i.focused.config.run_id&&
        *self==Self::new(&self.run_id,&self.commit,i)
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct ModelOutcome{status:String,checks_passed:usize,findings:Option<Findings>,checks:Checks}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,scope:String,config:Config,status:String,
    original_single_model:ModelOutcome,original_focused_model:ModelOutcome,
    deterministic_findings:Findings,deterministic_checks:Checks,deterministic_recommendations:Vec<String>,
    source_snapshot_unchanged:bool,input_evidence_unchanged:bool,
    new_model_invoked:bool,source_code_executed:bool,execution_authorized:bool,real_project_access:bool
}
impl Report{
    fn build(c:&Config,i:&Inputs)->R<Self>{
        if !c.valid(i){return Err(rejected().into())}
        let f=derive(&i.input.source)?;
        let checks=score(Some(&f));
        if checks.passed()!=4{return Err(rejected().into())}
        let g=i.legacy.generation.as_ref().ok_or_else(rejected)?;
        let recs=recommendations(&checks);
        Ok(Self{schema:1,scope:SCOPE.into(),config:c.clone(),status:"DETERMINISTIC_VERIFIED".into(),
            original_single_model:ModelOutcome{status:i.legacy.status.clone(),checks_passed:g.checks.passed(),
                findings:g.findings.clone(),checks:g.checks.clone()},
            original_focused_model:ModelOutcome{status:i.focused.status.clone(),checks_passed:i.focused.checks.passed(),
                findings:i.focused.findings.clone(),checks:i.focused.checks.clone()},
            deterministic_findings:f,deterministic_checks:checks,deterministic_recommendations:recs,
            source_snapshot_unchanged:true,input_evidence_unchanged:true,new_model_invoked:false,
            source_code_executed:false,execution_authorized:false,real_project_access:false})
    }
    fn valid(&self,c:&Config,i:&Inputs)->bool{Self::build(c,i).map(|r|r==*self).unwrap_or(false)}
}
fn save(dir:&Path,r:&Report)->R<()>{
    let bytes=serde_json::to_vec_pretty(r)?;
    if bytes.len() as u64>MAX_REPORT{return Err(rejected().into())}
    write_new(&dir.join("fallback-evidence.json"),&bytes)?;
    write_new(&dir.join("fallback-evidence.sha256"),sha(&bytes).as_bytes())
}
fn read_fallback(dir:&Path,run:&str)->R<(Report,String)>{
    plain(dir,true)?;
    let c:Config=serde_json::from_slice(&read_plain(&dir.join("fallback-started.json"),MAX_REPORT)?)?;
    if c.run_id!=run||c.single_run_id==run||c.focused_run_id==run{return Err(rejected().into())}
    let i=read_inputs(dir.parent().ok_or_else(rejected)?,&c.single_run_id,&c.focused_run_id)?;
    if !c.valid(&i){return Err(rejected().into())}
    let bytes=read_plain(&dir.join("fallback-evidence.json"),MAX_REPORT)?;let h=sha(&bytes);
    if read_plain(&dir.join("fallback-evidence.sha256"),64)?!=h.as_bytes(){return Err(rejected().into())}
    let r:Report=serde_json::from_slice(&bytes)?;
    if !r.valid(&c,&i){return Err(rejected().into())}Ok((r,h))
}
// The only Phase 8D1 controller entry point. It reads the retained chain,
// never scans the live workspace, invokes a model, or returns raw model text.
pub(in crate::repository_lab) fn dashboard_view(base:&Path,run:&str)->R<crate::repository_review::View>{
    use crate::repository_review::{View,Summary,FileView,CheckView};
    if !run_ok(run){return Err(rejected().into())}
    plain(base,true)?;
    let (r,h)=read_fallback(&base.join(run),run)?;
    let i=read_inputs(base,&r.config.single_run_id,&r.config.focused_run_id)?;
    if !r.valid(&r.config,&i){return Err(rejected().into())}
    let s=&i.input.source.snapshot;
    let a=&r.original_single_model.checks;
    let b=&r.original_focused_model.checks;
    let d=&r.deterministic_checks;
    let f=&r.deterministic_findings;
    let comparisons=[
        ("Dependencies",a.dependencies,b.dependencies,d.dependencies),
        ("Existing test coverage",a.existing_coverage,b.existing_coverage,d.existing_coverage),
        ("Missing test",a.missing_test,b.missing_test,d.missing_test),
        ("Validation risk",a.validation_risk,b.validation_risk,d.validation_risk)
    ].into_iter().map(|(label,single_ai,focused_ai,deterministic)|CheckView{label:label.into(),single_ai,focused_ai,deterministic}).collect();
    let summary=Summary{
        source_run_id:i.input.source.run_id.clone(),analysis_run_id:i.input.prior.config.run_id.clone(),
        single_run_id:r.config.single_run_id.clone(),focused_run_id:r.config.focused_run_id.clone(),
        source_evidence_sha256:i.input.source_hash.clone(),source_manifest_sha256:s.manifest_sha256.clone(),
        source_context_sha256:s.context_sha256.clone(),analysis_evidence_sha256:i.input.prior_hash.clone(),
        single_evidence_sha256:r.config.single_evidence_sha256.clone(),focused_evidence_sha256:r.config.focused_evidence_sha256.clone(),
        model:i.input.prior.config.model.clone(),model_digest:i.input.prior.config.model_digest.clone(),
        source_bytes:s.total_bytes,context_bytes:s.context_bytes,
        files:s.files.iter().map(|f|FileView{relative_path:f.relative_path.clone(),bytes:f.bytes,lines:f.lines,sha256:f.sha256.clone()}).collect(),
        analysis_checks_passed:i.input.prior.generation.as_ref().ok_or_else(rejected)?.checks.passed(),
        single_model_status:r.original_single_model.status.clone(),single_model_checks:r.original_single_model.checks_passed,
        focused_model_status:r.original_focused_model.status.clone(),focused_model_checks:r.original_focused_model.checks_passed,
        deterministic_checks:d.passed(),comparisons,module:f.module.clone(),symbol:f.symbol.clone(),
        main_import_line:f.main_import_line,test_import_line:f.test_import_line,existing_percent:f.existing_percent,
        assertion_line:f.assertion_line,has_twenty_test:f.has_twenty_test,twenty_expected:f.twenty_expected,
        risk_result:f.risk_result,return_line:f.return_line,percent_validated:f.percent_validated,
        recommendations:r.deterministic_recommendations.clone()
    };
    Ok(View{run_id:run.into(),status:r.status,review_only:true,evidence_sha256:Some(h),summary:Some(summary),error:None})
}

fn capture(dir:&Path,run:&str,commit:&str,single:&str,focused:&str)->R<(Report,String)>{
    let base=dir.parent().ok_or_else(rejected)?;
    let i=read_inputs(base,single,focused)?;
    let c=Config::new(run,commit,&i);
    if !c.valid(&i){return Err(rejected().into())}
    let workspace=base.join(&i.input.source.run_id).join("workspace");
    if scan(&workspace)?!=i.input.source.snapshot{return Err(rejected().into())}
    fs::create_dir(dir)?;plain(dir,true)?;
    write_new(&dir.join("fallback-started.json"),&serde_json::to_vec_pretty(&c)?)?;
    let r=Report::build(&c,&i)?;
    let after=read_inputs(base,single,focused)?;
    if !c.valid(&after)||scan(&workspace)?!=i.input.source.snapshot{return Err(rejected().into())}
    save(dir,&r)?;read_fallback(dir,run)
}
fn print(dir:&Path,r:&Report,h:&str){
    println!("repository_fallback_run_id={}",r.config.run_id);
    println!("repository_fallback_evidence={}",dir.join("fallback-evidence.json").display());
    println!("repository_fallback_evidence_sha256={h}");
    println!("repository_fallback_status={}",r.status);
    println!("repository_single_model_status={}",r.original_single_model.status);
    println!("repository_single_model_checks={}/4",r.original_single_model.checks_passed);
    println!("repository_focused_model_status={}",r.original_focused_model.status);
    println!("repository_focused_model_checks={}/4",r.original_focused_model.checks_passed);
    println!("repository_deterministic_checks={}/4",r.deterministic_checks.passed());
    println!("repository_deterministic_risk_result={}",r.deterministic_findings.risk_result);
    println!("repository_fallback_snapshot_unchanged=1");
    println!("repository_fallback_input_evidence_unchanged=1");
    println!("repository_fallback_model_invoked=0");
    println!("repository_fallback_source_executed=0");
    println!("repository_fallback_execution_authorized=0");
    println!("repository_fallback_evidence_verified=1");
    println!("{}",serde_json::to_string_pretty(r).expect("serializable report"));
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::repository_lab::analysis::intelligence as legacy;
    use crate::repository_lab::analysis::intelligence::focused;
    use crate::repository_lab::analysis::intelligence::tests::{Temp,fixture};
    use crate::repository_lab::analysis::{MODEL,DIGEST};
    use crate::model_http::{Route,Fault};
    use serde_json::{json,Value};
    use uuid::Uuid;
    fn tags()->Value{json!({"models":[{"name":MODEL,"model":MODEL,"digest":DIGEST,"size":2497293803u64,
        "details":{"format":"gguf","family":"qwen3","quantization_level":"Q4_K_M"}}]})}
    fn generation(f:Value)->Value{json!({"model":MODEL,"done":true,"done_reason":"stop","response":f.to_string(),
        "prompt_eval_count":400,"eval_count":80,"eval_duration":10_000_000_000u64,"load_duration":1000000,"total_duration":11_000_000_000u64})}
    fn mock(route:Route,f:Value)->Result<Value,Fault>{match route{
        Route::Version=>Ok(json!({"version":"0.40.18"})),Route::Tags=>Ok(tags()),Route::Generate=>Ok(generation(f)),
        _=>panic!("unexpected route")
    }}
    pub(super) fn inputs(t:&Temp)->Inputs{
        let i=fixture(t);
        let single=Uuid::new_v4().simple().to_string();let dir=t.0.join(&single);fs::create_dir(&dir).unwrap();
        let c=legacy::Config::new(&single,&"c".repeat(40),&i);
        let mut r=legacy::evaluate(&c,&i,|route,_,_,_,_|mock(route,json!({"module":"pricing","symbol":"discounted_price",
            "main_import_line":1,"test_import_line":1,"existing_percent":0,"assertion_line":3,"has_twenty_test":false,
            "twenty_expected":80,"risk_result":100,"return_line":4,"percent_validated":false})));
        r.finish(true,true);assert_eq!(r.status,"FAILED");
        write_new(&dir.join("intelligence-started.json"),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        legacy::save(&dir,&r).unwrap();
        let focused_run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&focused_run);fs::create_dir(&dir).unwrap();
        let c=focused::Config::new(&focused_run,&"d".repeat(40),&i);
        let mut generated=0;
        let mut r=focused::evaluate(&c,&i,|route,_,_,_,_|{
            if matches!(route,Route::Generate){generated+=1}
            let f=if generated<=1{json!({"module":"pricing","symbol":"discounted_price","main_import_line":1,
                "test_import_line":1,"existing_percent":0,"assertion_line":4,"has_twenty_test":false})}
                else{json!({"twenty_expected":80,"risk_result":80,"return_line":4,"percent_validated":false})};
            mock(route,f)
        });
        r.finish(true,true);assert_eq!(r.status,"FAILED");
        write_new(&dir.join("focused-started.json"),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        focused::save(&dir,&r).unwrap();
        read_inputs(&t.0,&single,&focused_run).unwrap()
    }
    #[test]fn derive_from_verified_numbered_source(){
        let t=Temp::new();let i=fixture(&t);let f=derive(&i.source).unwrap();
        assert_eq!(f.assertion_line,4);assert_eq!(f.risk_result,-20);assert_eq!(f.twenty_expected,80);
        assert_eq!(score(Some(&f)).passed(),4);assert_eq!(numbered_sources(&i.source).unwrap().len(),4);
    }
    #[test]fn arithmetic_is_checked_not_hardcoded(){
        let expr="return price * (1 - percent / 100)";
        assert_eq!(calculate(expr,200,25),Some(150));assert_eq!(calculate(expr,100,120),Some(-20));
        assert_eq!(calculate(expr,100,100),Some(0));assert_eq!(calculate(expr,50,10),Some(45));
        assert_eq!(calculate(expr,1,20),None);assert_eq!(calculate(expr,i64::MAX,0),None);
        assert_eq!(calculate(expr,100,i64::MIN),None);assert_eq!(calculate("return price + percent",100,20),None);
        assert_eq!(call("discounted_price(100, 20)","discounted_price"),Some((100,20)));
        assert!(call("discounted_price(100, 20, 5)","discounted_price").is_none());
        assert!(import("from pricing import discounted_price; extra").is_none());
    }
    #[test]fn modified_source_evidence_rejected(){
        let t=Temp::new();let mut i=fixture(&t);
        i.source.snapshot.context=i.source.snapshot.context.replace("4:     return","5:     return");
        assert!(derive(&i.source).is_err());
    }
    #[test]fn preserves_failed_model_scores_and_offline_reopens(){
        let t=Temp::new();let i=inputs(&t);let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        let (r,h)=capture(&dir,&run,&"e".repeat(40),&i.legacy.config.run_id,&i.focused.config.run_id).unwrap();
        assert_eq!(r.original_single_model.checks_passed,2);assert_eq!(r.original_focused_model.checks_passed,3);
        assert_eq!(r.original_single_model.status,"FAILED");assert_eq!(r.original_focused_model.status,"FAILED");
        assert_eq!(r.deterministic_checks.passed(),4);assert_eq!(r.deterministic_recommendations.len(),2);
        assert!(!r.new_model_invoked&&!r.source_code_executed);
        assert_eq!(read_fallback(&dir,&run).unwrap(),(r,h));
        assert!(capture(&dir,&run,&"e".repeat(40),&i.legacy.config.run_id,&i.focused.config.run_id).is_err());
        // The reviewer needs no live workspace: it uses only retained evidence.
        fs::remove_dir_all(t.0.join(&i.input.source.run_id).join("workspace")).unwrap();
        assert!(read_fallback(&dir,&run).is_ok());
    }
    #[test]fn tampered_scores_and_changed_live_source_fail_closed(){
        let t=Temp::new();let i=inputs(&t);let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        let (mut r,_)=capture(&dir,&run,&"e".repeat(40),&i.legacy.config.run_id,&i.focused.config.run_id).unwrap();
        r.original_focused_model.checks_passed=4;
        let bytes=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(dir.join("fallback-evidence.json"),&bytes).unwrap();
        fs::write(dir.join("fallback-evidence.sha256"),sha(&bytes)).unwrap();
        assert!(read_fallback(&dir,&run).is_err());
        fs::write(t.0.join(&i.input.source.run_id).join("workspace/src/pricing.py"),b"changed").unwrap();
        let run=Uuid::new_v4().simple().to_string();
        assert!(capture(&t.0.join(&run),&run,&"e".repeat(40),&i.legacy.config.run_id,&i.focused.config.run_id).is_err());
    }
    #[test]fn dashboard_view_preserves_scores_and_does_not_read_workspace(){
        let t=Temp::new();let i=inputs(&t);let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        let (_,h)=capture(&dir,&run,&"e".repeat(40),&i.legacy.config.run_id,&i.focused.config.run_id).unwrap();
        let evidence=fs::read(dir.join("fallback-evidence.json")).unwrap();
        fs::remove_dir_all(t.0.join(&i.input.source.run_id).join("workspace")).unwrap();
        let v=crate::repository_review::load(&t.0,&run).unwrap();
        assert_eq!(v.status,"DETERMINISTIC_VERIFIED");assert_eq!(v.evidence_sha256.as_deref(),Some(h.as_str()));
        assert!(v.review_only);let s=v.summary.unwrap();assert_eq!(s.files.len(),4);assert_eq!(s.analysis_checks_passed,4);
        assert_eq!(s.single_model_status,"FAILED");assert_eq!(s.single_model_checks,2);
        assert_eq!(s.focused_model_status,"FAILED");assert_eq!(s.focused_model_checks,3);
        assert_eq!(s.deterministic_checks,4);assert_eq!(s.risk_result,-20);assert_eq!(s.comparisons.len(),4);
        assert_eq!(fs::read(dir.join("fallback-evidence.json")).unwrap(),evidence);
    }
    #[test]fn dashboard_view_fails_closed_on_missing_or_changed_chain(){
        let t=Temp::new();let missing=Uuid::new_v4().simple().to_string();
        let v=crate::repository_review::load(&t.0,&missing).unwrap();
        assert_eq!(v.status,"UNCERTAIN");assert!(v.summary.is_none()&&v.evidence_sha256.is_none());
        let i=inputs(&t);let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        capture(&dir,&run,&"e".repeat(40),&i.legacy.config.run_id,&i.focused.config.run_id).unwrap();
        fs::write(t.0.join(&i.focused.config.run_id).join("focused-evidence.json"),b"{}").unwrap();
        let v=crate::repository_review::load(&t.0,&run).unwrap();
        assert_eq!(v.status,"UNCERTAIN");assert!(v.summary.is_none()&&v.evidence_sha256.is_none());
    }
    #[test]
    #[ignore="requires explicit owner-run deterministic repository fallback"]
    fn owner_fallback(){
        let(dir,run)=owner_dir("fallback").unwrap();
        let single=std::env::var("DAKZO_REPO_LAB_SINGLE_RUN").unwrap();
        let focused=std::env::var("DAKZO_REPO_LAB_FOCUSED_RUN").unwrap();
        let commit=std::env::var("DAKZO_REPO_LAB_COMMIT").unwrap();
        let(r,h)=capture(&dir,&run,&commit,&single,&focused).unwrap();print(&dir,&r,&h);
    }
    #[test]
    #[ignore="requires explicit owner-run offline fallback evidence review"]
    fn owner_fallback_review(){
        let(dir,run)=owner_dir("fallback_review").unwrap();let(r,h)=read_fallback(&dir,&run).unwrap();
        print(&dir,&r,&h);println!("repository_fallback_review_only=1");
    }
}
