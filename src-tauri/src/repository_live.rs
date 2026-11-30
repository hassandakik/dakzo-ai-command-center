//! Wire view and release-mode fail-closed stub for the live repository lab.
use serde::{Deserialize,Serialize};
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct View{
    pub run_id:String,pub source_run_id:String,pub prior_run_id:String,pub model:String,pub model_digest:String,
    pub review_only:bool,pub can_start:bool,pub status:String,pub phase:String,pub requests_sent:u32,pub total_requests:u32,
    pub elapsed_ms:u64,pub run_seconds:u64,pub request_seconds:u64,pub context_tokens:u64,pub output_tokens:u64,
    pub ai_status:Option<String>,pub ai_checks:Option<usize>,pub deterministic_checks:Option<usize>,pub risk_result:Option<i64>,
    pub recommendations:Vec<String>,pub cancellation_requested:bool,pub cancelled_in_flight:bool,pub client_request_ended:bool,
    pub provider_compute_stopped_verified:bool,pub source_snapshot_unchanged:Option<bool>,
    pub evidence_sha256:Option<String>,pub evidence_verified:bool,pub error:Option<String>
}
#[cfg(any(test,all(windows,debug_assertions)))]
pub(crate) use crate::repository_lab::LiveLab as Lab;
#[cfg(not(any(test,all(windows,debug_assertions))))]
pub(crate) struct Lab;
#[cfg(not(any(test,all(windows,debug_assertions))))]
impl Lab{
    pub(crate) fn open(_: &std::path::Path)->Result<Option<Self>,Box<dyn std::error::Error>>{
        if std::env::vars_os().any(|(k,_)|k.to_string_lossy().to_ascii_uppercase().starts_with("DAKZO_REPO_LIVE_")){
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied,"repository live lab disabled").into())
        }Ok(None)
    }
    pub(crate) fn start(&mut self,_:&str)->Result<(),Box<dyn std::error::Error>>{
        Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied,"repository live lab disabled").into())
    }
    pub(crate) fn view(&self)->View{unreachable!("release has no live lab instance")}
    pub(crate) fn cancel(&mut self){}
    pub(crate) fn poll(&mut self){}
    pub(crate) fn shutdown(&mut self){}
}
