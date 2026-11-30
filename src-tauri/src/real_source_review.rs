//! Phase 8E3: owner-selected historical real-source review.
//! No new inference, live workspace access, execution or editing.
use serde::{Deserialize,Serialize};
use std::{io,path::Path};
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileView{
    pub source_path:String,pub git_blob_oid:String,pub bytes:usize,pub lines:usize,
    pub sha256:String,pub lexical_candidates:usize
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FactView{
    pub case_id:String,pub source_path:String,pub field:String,pub source_line:usize,pub source_line_sha256:String,
    pub canonical_value:String,pub source_spelling:String,pub observed_value:Option<String>,
    pub observed_line:Option<usize>,pub classification:String
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Summary{
    pub source_run_id:String,pub source_commit:String,pub source_evidence_sha256:String,pub source_manifest_sha256:String,
    pub analysis_run_id:String,pub analysis_commit:String,pub analysis_evidence_sha256:String,pub audit_commit:String,
    pub model:String,pub model_digest:String,pub elapsed_ms:u64,pub completed_requests:usize,
    pub source_bytes:usize,pub source_lines:usize,pub lexical_candidates:usize,
    pub original_ai_status:String,pub strict_checks:usize,pub total_checks:usize,pub notation_only:usize,
    pub exact_or_source_spelling:usize,pub substantive_errors:usize,pub verified_source_facts:usize,
    pub files:Vec<FileView>,pub facts:Vec<FactView>
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct View{
    pub run_id:String,pub status:String,pub review_only:bool,pub evidence_sha256:Option<String>,
    pub summary:Option<Summary>,pub error:Option<String>
}
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"real-source review activation rejected")}
fn valid_run(s:&str)->bool{
    s.len()==32&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))&&
        uuid::Uuid::parse_str(s).map(|u|u.get_version_num()==4).unwrap_or(false)
}
#[cfg(any(test,all(windows,debug_assertions)))]
pub(crate) fn load(base:&Path,run:&str)->io::Result<View>{
    if !valid_run(run){return Err(invalid())}
    // A historical projection of retained local copies, validated at session
    // open, not a claim about current working-tree contents or signed provenance.
    Ok(crate::repository_lab::real_review_view(base,run).unwrap_or_else(|_|View{
        run_id:run.into(),status:"UNCERTAIN".into(),review_only:true,evidence_sha256:None,
        summary:None,error:Some("REAL_SOURCE_EVIDENCE_REJECTED".into())
    }))
}
pub(crate) fn open(main:&Path)->io::Result<Option<View>>{
    let run=std::env::var_os("DAKZO_REAL_REVIEW_RUN");
    let mut other_lab=false;
    for(k,_)in std::env::vars_os(){
        let k=k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("DAKZO_REAL_REVIEW_")&&k!="DAKZO_REAL_REVIEW_RUN"{return Err(invalid())}
        if k.starts_with("DAKZO_REAL_SOURCE_")||k.starts_with("DAKZO_REAL_ANALYSIS_")||k.starts_with("DAKZO_REAL_AUDIT_"){
            return Err(invalid()) // owner CLI activation is never an app session
        }
        if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||
            k.starts_with("DAKZO_REPO_LAB_")||k.starts_with("DAKZO_REPO_LIVE_"){other_lab=true}
    }
    let Some(run)=run else{return Ok(None)};
    let run=run.into_string().map_err(|_|invalid())?;
    if other_lab||!valid_run(&run){return Err(invalid())}
    #[cfg(all(windows,debug_assertions))]
    {
        let base=main.parent().ok_or_else(invalid)?.join("real-source-lab");
        load(&base,&run).map(Some)
    }
    #[cfg(not(all(windows,debug_assertions)))]
    {let _=main;Err(invalid())}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn missing_evidence_fails_closed_and_invalid_id_is_not_a_path(){
        let base=std::env::temp_dir().join(format!("dakzo-missing-real-review-{}",uuid::Uuid::new_v4()));
        assert!(load(&base,"../outside").is_err());
        assert!(load(&base,"00000000000000000000000000000000").is_err());
        let run=uuid::Uuid::new_v4().simple().to_string();
        let v=load(&base,&run).unwrap();assert_eq!(v.status,"UNCERTAIN");
        assert!(v.review_only&&v.summary.is_none()&&v.evidence_sha256.is_none());
        assert_eq!(v.error.as_deref(),Some("REAL_SOURCE_EVIDENCE_REJECTED"));
    }
}
