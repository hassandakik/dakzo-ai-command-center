//! Separate, offline source-reference audit. Never changes the original AI
//! score or invokes a model. This is an explicit narrow lexical extractor,
//! not a Rust parser or a claim of general semantic understanding.
use super::{R,Report as AnalysisReport,Input,Case,SPECS,MANIFEST,MAX_REPORT,
    read_analysis_for_manifest,load_input_for_manifest,plain,read_plain,write_new,
    run_ok,commit_ok,hash_ok,rejected,sha,candidate};
use serde::{Deserialize,Serialize};
use std::{fs,path::{Path,PathBuf}};

const SCOPE:&str="offline audit of fixed approved DAKZO source references only";
const STRATEGY:&str="exact_source_token_and_notation_audit_v1";

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Fact{
    case_id:String,source_path:String,field:String,source_line:usize,source_line_sha256:String,
    canonical_value:String,source_spelling:String,observed_value:Option<String>,
    observed_line:Option<usize>,classification:String
}
fn line_at(case:&Case,line:usize)->R<&str>{
    let spec=SPECS.get(case.index).ok_or_else(rejected)?;
    if line<spec.first||line>spec.last{return Err(rejected().into())}
    let prefix=format!("{line}: ");
    case.excerpt.lines().nth(line-spec.first).and_then(|s|s.strip_prefix(prefix.as_str())).ok_or_else(||rejected().into())
}
fn identifier_after<'a>(line:&'a str,prefix:&str)->R<&'a str>{
    let (_,rest)=line.split_once(prefix).ok_or_else(rejected)?;
    let end=rest.find(|c:char|!c.is_ascii_alphanumeric()&&c!='_').unwrap_or(rest.len());
    let id=&rest[..end];
    if id.is_empty()||!id.as_bytes()[0].is_ascii_alphabetic()&&id.as_bytes()[0]!=b'_'{return Err(rejected().into())}Ok(id)
}
fn values(case:&Case)->R<[(usize,String,String);3]>{
    let spec=&SPECS[case.index];
    let function_line=line_at(case,spec.function_line)?;
    let marker=candidate(spec.function_line,function_line).ok_or_else(rejected)?;
    if marker.kind!="function"{return Err(rejected().into())}
    let function=marker.name.ok_or_else(rejected)?;
    let first=line_at(case,spec.first_line)?;
    let second=line_at(case,spec.second_line)?;
    let (a,a_spelling,b,b_spelling)=match case.index{
        0=>{
            let a=identifier_after(first,"return Err(Fault::")?;
            let b=identifier_after(second,"Route::Generate){Fault::")?;
            (a.to_owned(),format!("Fault::{a}"),b.to_owned(),format!("Fault::{b}"))
        },
        1=>{
            let a=first.split_once("status:\"").and_then(|(_,s)|s.split_once('"')).map(|(v,_)|v).ok_or_else(rejected)?;
            let b=identifier_after(second,"summary:")?;
            (a.to_owned(),a.to_owned(),b.to_owned(),b.to_owned())
        },
        2=>{
            let a=identifier_after(first,"std::io::ErrorKind::")?;
            let b=identifier_after(second,"->View{")?;
            let suffix=second.split_once("->View{").and_then(|(_,s)|s.strip_prefix(b)).ok_or_else(rejected)?;
            if !suffix.starts_with("!("){return Err(rejected().into())}
            (a.to_owned(),format!("std::io::ErrorKind::{a}"),b.to_owned(),format!("{b}!"))
        },
        _=>return Err(rejected().into())
    };
    // Cross-check the independent token extraction against the frozen rubric.
    // The model never supplies an expected value or chooses a source line.
    if function!=case.expected.function_name||a!=case.expected.first_value||b!=case.expected.second_value||
        spec.first_line!=case.expected.first_line||spec.second_line!=case.expected.second_line{return Err(rejected().into())}
    Ok([(spec.function_line,function.clone(),function),(spec.first_line,a,a_spelling),(spec.second_line,b,b_spelling)])
}
fn classify(canonical:&str,spelling:&str,source_line:usize,observed:Option<&str>,line:Option<usize>,needs_line:bool)->&'static str{
    let Some(observed)=observed else{return "INVALID_RESPONSE"};
    let value_exact=observed==canonical;
    let notation_only=!value_exact&&observed==spelling;
    let line_ok=!needs_line||line==Some(source_line);
    match (value_exact,notation_only,line_ok){
        (true,_,true)=>"EXACT",
        (false,true,true)=>"NOTATION_ONLY",
        (true,_,false)|(false,true,false)=>"WRONG_REFERENCE",
        (false,false,true)=>"WRONG_VALUE",
        (false,false,false)=>"WRONG_VALUE_AND_REFERENCE"
    }
}
fn audit_facts(r:&AnalysisReport,i:&Input)->R<Vec<Fact>>{
    if !r.valid(&r.config,i)||!matches!(r.status.as_str(),"PASSED"|"FAILED")||r.parts.len()!=SPECS.len(){
        return Err(rejected().into())
    }
    let mut facts=Vec::new();
    for (part,case) in r.parts.iter().zip(&i.cases){
        let spec=&SPECS[case.index];
        let extracted=values(case)?;
        let a=part.answer.as_ref();
        let observations=[
            ("function_name",a.map(|v|v.function_name.as_str()),None,false),
            ("first_fact",a.map(|v|v.first_value.as_str()),a.map(|v|v.first_line),true),
            ("second_fact",a.map(|v|v.second_value.as_str()),a.map(|v|v.second_line),true)
        ];
        for ((line,canonical,spelling),(field,observed,observed_line,needs_line)) in extracted.into_iter().zip(observations){
            let classification=classify(&canonical,&spelling,line,observed,observed_line,needs_line);
            facts.push(Fact{case_id:spec.id.into(),source_path:part.source_path.clone(),field:field.into(),source_line:line,
                source_line_sha256:sha(line_at(case,line)?.as_bytes()),canonical_value:canonical,source_spelling:spelling,
                observed_value:observed.map(str::to_owned),observed_line,classification:classification.into()});
        }
    }
    if facts.len()!=r.total_checks||facts.iter().filter(|f|f.classification=="EXACT").count()!=r.checks_passed{
        return Err(rejected().into())
    }
    Ok(facts)
}
struct Inputs{analysis:AnalysisReport,analysis_hash:String,input:Input}
fn read_inputs(base:&Path,run:&str,manifest:&str)->R<Inputs>{
    if !run_ok(run)||!hash_ok(manifest){return Err(rejected().into())}
    plain(base,true)?;
    let (analysis,analysis_hash)=read_analysis_for_manifest(&base.join(run),run,manifest)?;
    let input=load_input_for_manifest(base,&analysis.config.source_run_id,manifest)?;
    if !analysis.valid(&analysis.config,&input)||!matches!(analysis.status.as_str(),"PASSED"|"FAILED"){return Err(rejected().into())}
    Ok(Inputs{analysis,analysis_hash,input})
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{
    schema:u32,run_id:String,commit:String,strategy:String,analysis_run_id:String,
    analysis_evidence_sha256:String,source_run_id:String,source_evidence_sha256:String,source_manifest_sha256:String
}
impl Config{
    fn new(run:&str,commit:&str,i:&Inputs)->Self{
        Self{schema:1,run_id:run.into(),commit:commit.into(),strategy:STRATEGY.into(),
            analysis_run_id:i.analysis.config.run_id.clone(),analysis_evidence_sha256:i.analysis_hash.clone(),
            source_run_id:i.input.source.config.run_id.clone(),source_evidence_sha256:i.input.source_hash.clone(),
            source_manifest_sha256:i.input.source.snapshot.manifest_sha256.clone()}
    }
    fn valid(&self,i:&Inputs)->bool{
        run_ok(&self.run_id)&&commit_ok(&self.commit)&&self.run_id!=i.analysis.config.run_id&&
            self.run_id!=i.input.source.config.run_id&&hash_ok(&i.analysis_hash)&&
            i.analysis.valid(&i.analysis.config,&i.input)&&
            *self==Self::new(&self.run_id,&self.commit,i)
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,scope:String,config:Config,status:String,original_ai_status:String,
    original_strict_checks_passed:usize,total_checks:usize,notation_only:usize,
    exact_or_source_spelling:usize,substantive_errors:usize,verified_source_facts:usize,facts:Vec<Fact>,
    input_evidence_unchanged:bool,new_model_invoked:bool,live_workspace_read:bool,source_code_executed:bool,
    execution_authorized:bool,source_edit_authorized:bool
}
impl Report{
    fn build(c:&Config,i:&Inputs)->R<Self>{
        if !c.valid(i){return Err(rejected().into())}
        let facts=audit_facts(&i.analysis,&i.input)?;
        let notation_only=facts.iter().filter(|f|f.classification=="NOTATION_ONLY").count();
        let exact_or_source_spelling=i.analysis.checks_passed+notation_only;
        let total_checks=i.analysis.total_checks;
        Ok(Self{schema:1,scope:SCOPE.into(),config:c.clone(),status:"REFERENCE_AUDIT_VERIFIED".into(),
            original_ai_status:i.analysis.status.clone(),original_strict_checks_passed:i.analysis.checks_passed,
            total_checks,notation_only,exact_or_source_spelling,substantive_errors:total_checks-exact_or_source_spelling,
            verified_source_facts:facts.len(),facts,input_evidence_unchanged:true,new_model_invoked:false,
            live_workspace_read:false,source_code_executed:false,execution_authorized:false,source_edit_authorized:false})
    }
    fn valid(&self,c:&Config,i:&Inputs)->bool{Self::build(c,i).map(|r|r==*self).unwrap_or(false)}
}
fn read_verified(dir:&Path,run:&str,manifest:&str)->R<(Report,String,Inputs)>{
    plain(dir,true)?;
    let c:Config=serde_json::from_slice(&read_plain(&dir.join("reference-audit-started.json"),MAX_REPORT)?)?;
    if c.run_id!=run||!run_ok(run)||c.analysis_run_id==run||c.source_run_id==run{return Err(rejected().into())}
    let i=read_inputs(dir.parent().ok_or_else(rejected)?,&c.analysis_run_id,manifest)?;
    if !c.valid(&i){return Err(rejected().into())}
    let bytes=read_plain(&dir.join("reference-audit-evidence.json"),MAX_REPORT)?;let h=sha(&bytes);
    if read_plain(&dir.join("reference-audit-evidence.sha256"),64)?!=h.as_bytes(){return Err(rejected().into())}
    let r:Report=serde_json::from_slice(&bytes)?;
    if !r.valid(&c,&i){return Err(rejected().into())}Ok((r,h,i))
}
#[cfg(test)]
fn review(dir:&Path,run:&str,manifest:&str)->R<(Report,String)>{
    let (r,h,_)=read_verified(dir,run,manifest)?;Ok((r,h))
}
pub(in crate::repository_lab) fn dashboard_view(base:&Path,run:&str)->R<crate::real_source_review::View>{
    dashboard_view_for_manifest(base,run,MANIFEST)
}
fn dashboard_view_for_manifest(base:&Path,run:&str,manifest:&str)->R<crate::real_source_review::View>{
    use crate::real_source_review::{View,Summary,FileView,FactView};
    if !run_ok(run){return Err(rejected().into())}
    plain(base,true)?;
    let (r,h,i)=read_verified(&base.join(run),run,manifest)?;
    let s=&i.input.source.snapshot;
    let summary=Summary{
        source_run_id:r.config.source_run_id.clone(),source_commit:i.input.source.config.commit.clone(),
        source_evidence_sha256:r.config.source_evidence_sha256.clone(),
        source_manifest_sha256:r.config.source_manifest_sha256.clone(),
        analysis_run_id:r.config.analysis_run_id.clone(),analysis_commit:i.analysis.config.commit.clone(),
        analysis_evidence_sha256:r.config.analysis_evidence_sha256.clone(),audit_commit:r.config.commit.clone(),
        model:i.analysis.config.model.clone(),model_digest:i.analysis.config.model_digest.clone(),
        elapsed_ms:i.analysis.elapsed_ms,completed_requests:i.analysis.parts.len(),
        source_bytes:s.total_bytes,source_lines:s.total_lines,
        lexical_candidates:s.files.iter().map(|f|f.lexical_candidates.len()).sum(),
        original_ai_status:r.original_ai_status.clone(),strict_checks:r.original_strict_checks_passed,
        total_checks:r.total_checks,notation_only:r.notation_only,exact_or_source_spelling:r.exact_or_source_spelling,
        substantive_errors:r.substantive_errors,verified_source_facts:r.verified_source_facts,
        files:s.files.iter().map(|f|FileView{source_path:f.source_path.clone(),git_blob_oid:f.git_blob_oid.clone(),
            bytes:f.bytes,lines:f.lines,sha256:f.sha256.clone(),lexical_candidates:f.lexical_candidates.len()}).collect(),
        facts:r.facts.into_iter().map(|f|FactView{case_id:f.case_id,source_path:f.source_path,
            field:f.field,source_line:f.source_line,source_line_sha256:f.source_line_sha256,
            canonical_value:f.canonical_value,source_spelling:f.source_spelling,observed_value:f.observed_value,
            observed_line:f.observed_line,classification:f.classification}).collect()
    };
    Ok(View{run_id:run.into(),status:r.status,review_only:true,evidence_sha256:Some(h),summary:Some(summary),error:None})
}
#[cfg(test)]
fn capture(dir:&Path,run:&str,commit:&str,analysis_run:&str,manifest:&str)->R<(Report,String)>{
    let base=dir.parent().ok_or_else(rejected)?;
    let i=read_inputs(base,analysis_run,manifest)?;
    let c=Config::new(run,commit,&i);
    if !c.valid(&i){return Err(rejected().into())}
    fs::create_dir(dir)?;plain(dir,true)?;
    write_new(&dir.join("reference-audit-started.json"),&serde_json::to_vec_pretty(&c)?)?;
    let r=Report::build(&c,&i)?;
    let after=read_inputs(base,analysis_run,manifest)?;
    if !r.valid(&c,&after){return Err(rejected().into())}
    let bytes=serde_json::to_vec_pretty(&r)?;
    if bytes.len() as u64>MAX_REPORT{return Err(rejected().into())}
    write_new(&dir.join("reference-audit-evidence.json"),&bytes)?;
    write_new(&dir.join("reference-audit-evidence.sha256"),sha(&bytes).as_bytes())?;
    review(dir,run,manifest)
}
#[cfg(test)]
fn owner_dir(mode:&str)->R<(PathBuf,String)>{
    if !cfg!(all(windows,debug_assertions))||std::env::var("DAKZO_REAL_AUDIT_MODE")?!=mode{return Err(rejected().into())}
    for(k,_)in std::env::vars_os(){
        let k=k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||k.starts_with("DAKZO_REPO_LAB_")||
            k.starts_with("DAKZO_REPO_LIVE_")||k.starts_with("DAKZO_REAL_SOURCE_")||k.starts_with("DAKZO_REAL_ANALYSIS_")||
            k.starts_with("DAKZO_REAL_AUDIT_")&&!matches!(k.as_str(),"DAKZO_REAL_AUDIT_MODE"|"DAKZO_REAL_AUDIT_RUN"|"DAKZO_REAL_AUDIT_ANALYSIS_RUN"|"DAKZO_REAL_AUDIT_COMMIT"){
            return Err(rejected().into())
        }
    }
    let run=std::env::var("DAKZO_REAL_AUDIT_RUN")?;
    if !run_ok(&run){return Err(rejected().into())}
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(rejected)?);
    if !local.is_absolute(){return Err(rejected().into())}
    let app=local.join("com.dakzo.foundationpreview");let base=app.join("real-source-lab");
    plain(&local,true)?;plain(&app,true)?;plain(&base,true)?;
    Ok((base.join(&run),run))
}
#[cfg(test)]
fn print(dir:&Path,r:&Report,h:&str){
    println!("real_source_audit_run_id={}",r.config.run_id);
    println!("real_source_audit_status={}",r.status);
    println!("real_source_audit_original_ai_status={}",r.original_ai_status);
    println!("real_source_audit_original_strict_checks={}/{}",r.original_strict_checks_passed,r.total_checks);
    println!("real_source_audit_notation_only={}",r.notation_only);
    println!("real_source_audit_exact_or_source_spelling={}/{}",r.exact_or_source_spelling,r.total_checks);
    println!("real_source_audit_substantive_errors={}",r.substantive_errors);
    println!("real_source_audit_verified_source_facts={}/{}",r.verified_source_facts,r.total_checks);
    println!("real_source_audit_input_evidence_unchanged=1");
    println!("real_source_audit_model_invoked=0");
    println!("real_source_audit_execution_authorized=0");
    println!("real_source_audit_edit_authorized=0");
    println!("real_source_audit_evidence={}",dir.join("reference-audit-evidence.json").display());
    println!("real_source_audit_evidence_sha256={h}");
    println!("real_source_audit_evidence_verified=1");
    println!("{}",serde_json::to_string_pretty(r).expect("serializable report"));
}
#[cfg(test)]
mod tests{
    use super::*;
    use super::super::{evaluate,Report as PriorReport,save};
    use super::super::tests::{Temp,fixture,cfg,tags,generation};
    use crate::model_http::Route;
    use serde_json::json;
    use uuid::Uuid;
    fn prior(t:&Temp)->(String,String){
        let i=fixture(t);let c=cfg(&i);let run=c.run_id.clone();let dir=t.0.join(&run);fs::create_dir(&dir).unwrap();
        let mut n=0;let mut r=evaluate(&c,&i,|route,_,_,_,_|match route{
            Route::Version=>Ok(json!({"version":"0.40.18"})),Route::Tags=>Ok(tags()),
            Route::Generate=>{
                let mut a=serde_json::to_value(&i.cases[n].expected).unwrap();
                if n==0{a["first_value"]=json!("Fault::Protocol");a["second_value"]=json!("Fault::CancelledInFlight")}
                if n==2{a["first_line"]=json!(22);a["second_value"]=json!("debug_assertions");a["second_line"]=json!(26)}
                n+=1;Ok(generation(a))
            },_=>panic!("unexpected route")
        });
        r.finish(true);assert_eq!(r.status,"FAILED");assert_eq!(r.checks_passed,5);
        write_new(&dir.join("real-analysis-started.json"),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();
        save(&dir,&r).unwrap();(run,i.source.snapshot.manifest_sha256.clone())
    }
    #[test]fn dashboard_projection_preserves_original_scores_and_bound_references(){
        let t=Temp::new();let (p,m)=prior(&t);let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        let (r,h)=capture(&dir,&run,&"d".repeat(40),&p,&m).unwrap();
        let v=dashboard_view_for_manifest(&t.0,&run,&m).unwrap();
        assert_eq!(v.status,"REFERENCE_AUDIT_VERIFIED");assert!(v.review_only);assert_eq!(v.evidence_sha256,Some(h));
        let s=v.summary.unwrap();assert_eq!(s.original_ai_status,"FAILED");assert_eq!(s.strict_checks,5);
        assert_eq!(s.notation_only,2);assert_eq!(s.exact_or_source_spelling,7);assert_eq!(s.substantive_errors,2);
        assert_eq!(s.verified_source_facts,9);assert_eq!(s.files.len(),3);assert_eq!(s.facts.len(),9);
        assert_eq!(s.facts[7].source_line,26);assert_eq!(s.facts[7].observed_line,Some(22));
        assert_eq!(s.facts[8].classification,"WRONG_VALUE_AND_REFERENCE");
        assert_eq!(s.analysis_evidence_sha256,r.config.analysis_evidence_sha256);
        let value=serde_json::to_value(&s).unwrap();
        assert!(value.get("raw_response").is_none());assert!(value.get("excerpt").is_none());
        assert!(dashboard_view(&t.0,&run).is_err()); // mock manifest not owner-approved
    }
    #[test]fn dashboard_projection_rejects_missing_and_changed_retained_evidence(){
        let t=Temp::new();let(p,m)=prior(&t);let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        assert!(dashboard_view_for_manifest(&t.0,&run,&m).is_err());
        let(r,_)=capture(&dir,&run,&"d".repeat(40),&p,&m).unwrap();
        fs::write(t.0.join(&r.config.source_run_id).join("source/model_http.rs"),b"changed").unwrap();
        assert!(dashboard_view_for_manifest(&t.0,&run,&m).is_err());
        assert!(dashboard_view_for_manifest(&t.0,"../outside",&m).is_err());
    }
    #[test]fn exact_source_notation_only_never_excuses_wrong_reference(){
        assert_eq!(classify("Protocol","Fault::Protocol",92,Some("Fault::Protocol"),Some(92),true),"NOTATION_ONLY");
        assert_eq!(classify("Protocol","Fault::Protocol",92,Some("Fault::Protocol"),Some(93),true),"WRONG_REFERENCE");
        assert_eq!(classify("Protocol","Fault::Protocol",92,Some("Other::Protocol"),Some(92),true),"WRONG_VALUE");
        assert_eq!(classify("unreachable","unreachable!",28,Some("debug_assertions"),Some(26),true),"WRONG_VALUE_AND_REFERENCE");
        assert_eq!(classify("start","start",25,Some("start"),None,false),"EXACT");
        assert_eq!(classify("start","start",25,None,None,false),"INVALID_RESPONSE");
    }
    #[test]fn observed_result_preserved_and_diagnostics_separate(){
        let t=Temp::new();let (p,m)=prior(&t);let i=read_inputs(&t.0,&p,&m).unwrap();
        let run=Uuid::new_v4().simple().to_string();let c=Config::new(&run,&"d".repeat(40),&i);
        let r=Report::build(&c,&i).unwrap();
        assert_eq!(r.original_ai_status,"FAILED");assert_eq!(r.original_strict_checks_passed,5);
        assert_eq!(r.notation_only,2);assert_eq!(r.exact_or_source_spelling,7);assert_eq!(r.substantive_errors,2);
        assert_eq!(r.verified_source_facts,9);assert!(r.valid(&c,&i));assert!(!r.new_model_invoked);
        assert_eq!(r.facts[7].classification,"WRONG_REFERENCE");assert_eq!(r.facts[8].classification,"WRONG_VALUE_AND_REFERENCE");
    }
    #[test]fn source_token_extraction_refuses_changed_expected_or_missing_line(){
        let t=Temp::new();let mut i=fixture(&t);assert!(values(&i.cases[0]).is_ok());
        i.cases[0].expected.first_value="Timeout".into();assert!(values(&i.cases[0]).is_err());
        assert!(line_at(&i.cases[0],1).is_err());
        i.cases[2].excerpt=i.cases[2].excerpt.replace("unreachable!","unexpected!");
        assert!(values(&i.cases[2]).is_err());
    }
    #[test]fn durable_audit_reopens_without_overwrite_and_rejects_forgery(){
        let t=Temp::new();let (p,m)=prior(&t);let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        let original=fs::read(t.0.join(&p).join("real-analysis-evidence.json")).unwrap();
        let (mut r,h)=capture(&dir,&run,&"d".repeat(40),&p,&m).unwrap();
        assert_eq!(review(&dir,&run,&m).unwrap().1,h);
        assert_eq!(fs::read(t.0.join(&p).join("real-analysis-evidence.json")).unwrap(),original);
        assert!(capture(&dir,&run,&"d".repeat(40),&p,&m).is_err());
        r.original_strict_checks_passed=7;
        let bytes=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(dir.join("reference-audit-evidence.json"),&bytes).unwrap();
        fs::write(dir.join("reference-audit-evidence.sha256"),sha(&bytes)).unwrap();
        assert!(review(&dir,&run,&m).is_err());
    }
    #[test]fn changed_parent_rejected_even_if_sidecar_rehashed(){
        let t=Temp::new();let (p,m)=prior(&t);let i=read_inputs(&t.0,&p,&m).unwrap();
        let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        capture(&dir,&run,&"d".repeat(40),&p,&m).unwrap();
        let mut prior:PriorReport=serde_json::from_slice(&fs::read(t.0.join(&p).join("real-analysis-evidence.json")).unwrap()).unwrap();
        // Alter metrics while leaving the prior report internally valid:
        // the new audit must still reject the changed parent digest.
        prior.elapsed_ms+=1;let b=serde_json::to_vec_pretty(&prior).unwrap();
        fs::write(t.0.join(&p).join("real-analysis-evidence.json"),&b).unwrap();
        fs::write(t.0.join(&p).join("real-analysis-evidence.sha256"),sha(&b)).unwrap();
        assert!(prior.valid(&prior.config,&i.input));assert!(review(&dir,&run,&m).is_err());
    }
    #[test]
    #[ignore="requires explicit owner-run offline real-source reference audit"]
    fn owner_audit(){
        let(dir,run)=owner_dir("audit").unwrap();let prior=std::env::var("DAKZO_REAL_AUDIT_ANALYSIS_RUN").unwrap();
        let commit=std::env::var("DAKZO_REAL_AUDIT_COMMIT").unwrap();
        let(r,h)=capture(&dir,&run,&commit,&prior,MANIFEST).unwrap();print(&dir,&r,&h);
    }
    #[test]
    #[ignore="requires explicit owner-run offline audit evidence review"]
    fn owner_audit_review(){
        let(dir,run)=owner_dir("review").unwrap();let(r,h)=review(&dir,&run,MANIFEST).unwrap();
        print(&dir,&r,&h);println!("real_source_audit_review_only=1");
    }
}
