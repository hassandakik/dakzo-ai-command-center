//! Phase 8D1: a read-only, owner-selected repository evidence view.
//! No model invocation, workspace read, launch, edit, or arbitrary UI path.
use serde::{Deserialize,Serialize};
use std::{io,path::Path};

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileView{
    pub relative_path:String,pub bytes:usize,pub lines:usize,pub sha256:String
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckView{
    pub label:String,pub single_ai:bool,pub focused_ai:bool,pub deterministic:bool
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Summary{
    pub source_run_id:String,pub analysis_run_id:String,pub single_run_id:String,pub focused_run_id:String,
    pub source_evidence_sha256:String,pub source_manifest_sha256:String,pub source_context_sha256:String,
    pub analysis_evidence_sha256:String,pub single_evidence_sha256:String,pub focused_evidence_sha256:String,
    pub model:String,pub model_digest:String,pub source_bytes:usize,pub context_bytes:usize,
    pub files:Vec<FileView>,pub analysis_checks_passed:usize,
    pub single_model_status:String,pub single_model_checks:usize,
    pub focused_model_status:String,pub focused_model_checks:usize,pub deterministic_checks:usize,
    pub comparisons:Vec<CheckView>,pub module:String,pub symbol:String,
    pub main_import_line:u64,pub test_import_line:u64,pub existing_percent:i64,pub assertion_line:u64,
    pub has_twenty_test:bool,pub twenty_expected:i64,pub risk_result:i64,pub return_line:u64,pub percent_validated:bool,
    pub recommendations:Vec<String>
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct View{
    pub run_id:String,pub status:String,pub review_only:bool,pub evidence_sha256:Option<String>,
    pub summary:Option<Summary>,pub error:Option<String>
}
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"repository review activation rejected")}
fn valid_run(s:&str)->bool{
    s.len()==32&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))&&
        uuid::Uuid::parse_str(s).map(|u|u.get_version_num()==4).unwrap_or(false)
}
#[cfg(any(test,all(windows,debug_assertions)))]
pub(crate) fn load(base:&Path,run:&str)->io::Result<View>{
    if !valid_run(run){return Err(invalid())}
    // Validate the chain at session open. Retained results are a historical
    // snapshot, not live workspace state or continuously revalidated evidence.
    Ok(crate::repository_lab::review_view(base,run).unwrap_or_else(|_|View{
        run_id:run.into(),status:"UNCERTAIN".into(),review_only:true,evidence_sha256:None,
        summary:None,error:Some("REPOSITORY_EVIDENCE_REJECTED".into())
    }))
}
pub(crate) fn open(main:&Path)->io::Result<Option<View>>{
    let run=std::env::var_os("DAKZO_REPO_LAB_RUN");
    let mode=std::env::var_os("DAKZO_REPO_LAB_MODE");
    if run.is_none()&&mode.is_none(){return Ok(None)}
    let run=run.ok_or_else(invalid)?.into_string().map_err(|_|invalid())?;
    if mode.as_deref().and_then(|m|m.to_str())!=Some("dashboard_review")||!valid_run(&run){
        return Err(invalid())
    }
    // Review activation must never be combined with the CLI lab inputs or
    // any separate execution/inference authorization.
    for (k,_) in std::env::vars_os(){
        let name=k.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("DAKZO_MODEL_")||name.starts_with("DAKZO_DASHBOARD_")||
            name.starts_with("DAKZO_REPO_LAB_")&&name!="DAKZO_REPO_LAB_RUN"&&name!="DAKZO_REPO_LAB_MODE"{
            return Err(invalid())
        }
    }
    #[cfg(all(windows,debug_assertions))]
    { let base=main.parent().ok_or_else(invalid)?.join("repository-lab");
      return load(&base,&run).map(Some) }
    #[cfg(not(all(windows,debug_assertions)))]
    { let _=main;Err(invalid()) }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn invalid_run_is_not_a_path(){
        assert!(!valid_run("../protected/canary.txt"));
        assert!(!valid_run("00000000000000000000000000000000"));
        assert!(!valid_run("F2CE513989E74377B37ECDF1F19098A0"));
        assert!(valid_run("f2ce513989e74377b37ecdf1f19098a0"));
    }
}
