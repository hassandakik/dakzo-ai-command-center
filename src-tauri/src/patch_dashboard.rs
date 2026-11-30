//! Phase 9D wire types and disabled release implementation.
use serde::{Deserialize,Serialize};
#[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub(crate) enum Action{Apply,Validate,Rollback}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestView{pub name:String,pub passed:bool}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct ValidationView{
    pub status:String,pub syntax_ok:bool,pub exit_code:i32,pub elapsed_ms:u64,
    pub tests:Vec<TestView>,pub evidence_sha256:String
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Summary{
    pub proposal_run_id:String,pub proposal_sha256:String,pub original_failed_sha256:String,
    pub prior_validation_sha256:String,pub approval_sha256:String,pub plan_sha256:String,
    pub target:String,pub unified_diff:String,pub preimage_sha256:String,pub postimage_sha256:String,
    pub current_manifest_sha256:String,pub apply_sha256:Option<String>,pub rollback_sha256:Option<String>,
    pub validation:Option<ValidationView>
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct View{
    pub run_id:String,pub status:String,pub review_only:bool,pub authorization_closed:bool,
    pub can_apply:bool,pub can_validate:bool,pub can_rollback:bool,pub summary:Option<Summary>,pub error:Option<String>
}
#[cfg(any(test,all(windows,debug_assertions)))]
pub(crate) use crate::repository_lab::PatchLab as Lab;
#[cfg(not(any(test,all(windows,debug_assertions))))]
pub(crate) struct Lab;
#[cfg(not(any(test,all(windows,debug_assertions))))]
impl Lab{
    pub(crate) fn open(_: &std::path::Path)->Result<Option<Self>,Box<dyn std::error::Error>>{
        if std::env::vars_os().any(|(k,_)|k.to_string_lossy().to_ascii_uppercase().starts_with("DAKZO_PATCH_UI_")){
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied,"patch dashboard disabled").into())
        }Ok(None)
    }
    pub(crate) fn start(&mut self,_:&str,_:&str,_:Action)->Result<(),Box<dyn std::error::Error>>{
        Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied,"patch dashboard disabled").into())
    }
    pub(crate) fn view(&self)->View{unreachable!("release has no patch dashboard")}
    pub(crate) fn cancel(&mut self){}
    pub(crate) fn poll(&mut self){}
    pub(crate) fn shutdown(&mut self){}
}
