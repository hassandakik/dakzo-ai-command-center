//! Phase 8E1: owner-staged committed DAKZO source, metadata and lexical references.
//! Owner capture is test-only; debug review uses retained approved copies.
use super::{R,plain,sha,hash_ok,run_ok,commit_ok,rejected,read_plain,write_new,exact_names};
use serde::{Deserialize,Serialize};
use std::path::{Path,PathBuf};

pub(in crate::repository_lab) mod review_analysis;

const SCOPE:&str="owner-selected committed DAKZO source snapshot only";
const MAX_FILE:u64=32*1024;
const MAX_TOTAL:usize=64*1024;
const MAX_LINES:usize=2048;
const MAX_MARKERS:usize=128;
const MAX_REPORT:u64=64*1024;
const FILES:[(&str,&str);3]=[
    ("src-tauri/src/model_http.rs","model_http.rs"),
    ("src-tauri/src/repository_review.rs","repository_review.rs"),
    ("src-tauri/src/repository_live.rs","repository_live.rs")
];
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Selection{source_path:String,git_blob_oid:String,bytes:usize,sha256:String}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{schema:u32,run_id:String,commit:String,files:Vec<Selection>}
impl Config{
    fn valid(&self,run:&str)->bool{
        self.schema==1&&self.run_id==run&&run_ok(run)&&commit_ok(&self.commit)&&
        self.files.len()==FILES.len()&&self.files.iter().zip(FILES).all(|(f,(p,_))|
            f.source_path==p&&commit_ok(&f.git_blob_oid)&&hash_ok(&f.sha256)&&
            f.bytes>0&&(f.bytes as u64)<=MAX_FILE)&&
        self.files.iter().map(|f|f.bytes).sum::<usize>()<=MAX_TOTAL
    }
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Marker{line:usize,kind:String,name:Option<String>}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct FileRecord{
    source_path:String,git_blob_oid:String,bytes:usize,sha256:String,lines:usize,
    lexical_candidates:Vec<Marker>
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Snapshot{files:Vec<FileRecord>,total_bytes:usize,total_lines:usize,manifest_sha256:String}
fn config(dir:&Path,run:&str)->R<Config>{
    plain(dir,true)?;
    let c:Config=serde_json::from_slice(&read_plain(&dir.join("selection.json"),MAX_REPORT)?)?;
    if !c.valid(run){return Err(rejected().into())}Ok(c)
}
// Bounded line-prefix index, not a Rust parser. Candidates may occur in
// multiline strings/comments; no semantic correctness/completeness claim.
fn name(s:&str)->Option<String>{
    let n:String=s.chars().take_while(|c|c.is_ascii_alphanumeric()||*c=='_').collect();
    if n.is_empty()||n.len()>128||!n.as_bytes().first().is_some_and(|b|b.is_ascii_alphabetic()||*b==b'_'){None}
    else{Some(n)}
}
fn candidate(line:usize,s:&str)->Option<Marker>{
    let s=s.trim_start();
    if s.starts_with("#[test]"){return Some(Marker{line,kind:"test_attribute".into(),name:None})}
    let s=s.strip_prefix("pub(crate) ").or_else(||s.strip_prefix("pub(super) ")).or_else(||s.strip_prefix("pub ")).unwrap_or(s);
    let s=s.strip_prefix("async ").unwrap_or(s);
    for (prefix,kind) in [("fn ","function"),("struct ","struct"),("enum ","enum"),("trait ","trait"),
        ("mod ","module"),("type ","type_alias"),("use ","import")]{
        if let Some(rest)=s.strip_prefix(prefix){return Some(Marker{line,kind:kind.into(),name:name(rest)})}
    }None
}
fn snapshot(dir:&Path,c:&Config)->R<Snapshot>{
    if !c.valid(&c.run_id){return Err(rejected().into())}
    let stage=dir.join("source");
    let names:Vec<&str>=FILES.iter().map(|(_,n)|*n).collect();
    exact_names(&stage,&names)?;
    let mut records=Vec::new();let mut total_bytes=0usize;let mut total_lines=0usize;
    for (s,(_,stage_name)) in c.files.iter().zip(FILES){
        // Only fixed filenames are opened. Selection data never becomes a path.
        let bytes=read_plain(&stage.join(stage_name),MAX_FILE)?;
        if bytes.len()!=s.bytes||sha(&bytes)!=s.sha256{return Err(rejected().into())}
        let text=std::str::from_utf8(&bytes)?;
        if text.chars().any(|ch|ch.is_control()&&!matches!(ch,'\r'|'\n'|'\t')){return Err(rejected().into())}
        let lines=text.lines().count();
        if lines==0||lines>MAX_LINES{return Err(rejected().into())}
        let markers:Vec<_>=text.lines().enumerate().filter_map(|(n,line)|candidate(n+1,line)).collect();
        if markers.len()>MAX_MARKERS{return Err(rejected().into())}
        total_bytes+=bytes.len();total_lines+=lines;
        records.push(FileRecord{source_path:s.source_path.clone(),git_blob_oid:s.git_blob_oid.clone(),
            bytes:bytes.len(),sha256:s.sha256.clone(),lines,lexical_candidates:markers});
    }
    if total_bytes>MAX_TOTAL{return Err(rejected().into())}
    Ok(Snapshot{manifest_sha256:sha(&serde_json::to_vec(&records)?),files:records,total_bytes,total_lines})
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,scope:String,config:Config,status:String,snapshot:Snapshot,after_manifest_sha256:String,
    staged_snapshot_unchanged:bool,source_bytes_retained_locally:bool,live_workspace_read_by_scanner:bool,
    model_invoked:bool,source_code_executed:bool,execution_authorized:bool,source_edit_authorized:bool
}
impl Report{
    fn new(c:Config,s:Snapshot)->Self{
        Self{schema:1,scope:SCOPE.into(),config:c,status:"COMMITTED_SOURCE_SNAPSHOT_VERIFIED".into(),
            after_manifest_sha256:s.manifest_sha256.clone(),snapshot:s,staged_snapshot_unchanged:true,
            source_bytes_retained_locally:true,live_workspace_read_by_scanner:false,model_invoked:false,
            source_code_executed:false,execution_authorized:false,source_edit_authorized:false}
    }
}
fn read_report(dir:&Path,run:&str)->R<(Report,String)>{
    let c=config(dir,run)?;
    let b=read_plain(&dir.join("real-source-evidence.json"),MAX_REPORT)?;let h=sha(&b);
    if read_plain(&dir.join("real-source-evidence.sha256"),64)?!=h.as_bytes(){return Err(rejected().into())}
    let r:Report=serde_json::from_slice(&b)?;
    // Reconstruct from retained committed source copies, not live root.
    let s=snapshot(dir,&c)?;
    if r!=Report::new(c,s){return Err(rejected().into())}Ok((r,h))
}
#[cfg(test)]
fn capture(dir:&Path,run:&str)->R<(Report,String)>{
    let c=config(dir,run)?;
    let before=snapshot(dir,&c)?;
    if config(dir,run)?!=c{return Err(rejected().into())}
    let after=snapshot(dir,&c)?;
    if before!=after{return Err(rejected().into())}
    let r=Report::new(c,before);let b=serde_json::to_vec_pretty(&r)?;
    if b.len() as u64>MAX_REPORT{return Err(rejected().into())}
    write_new(&dir.join("real-source-evidence.json"),&b)?;
    write_new(&dir.join("real-source-evidence.sha256"),sha(&b).as_bytes())?;
    read_report(dir,run)
}
#[cfg(test)]
fn owner_dir(mode:&str)->R<(PathBuf,String)>{
    if !cfg!(all(windows,debug_assertions))||std::env::var("DAKZO_REAL_SOURCE_MODE")?!=mode{return Err(rejected().into())}
    for(k,_)in std::env::vars_os(){
        let k=k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||
            k.starts_with("DAKZO_REPO_LAB_")||k.starts_with("DAKZO_REPO_LIVE_")||
            k.starts_with("DAKZO_REAL_SOURCE_")&&!matches!(k.as_str(),"DAKZO_REAL_SOURCE_MODE"|"DAKZO_REAL_SOURCE_RUN"){
            return Err(rejected().into())
        }
    }
    let run=std::env::var("DAKZO_REAL_SOURCE_RUN")?;
    if !run_ok(&run){return Err(rejected().into())}
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(rejected)?);
    if !local.is_absolute(){return Err(rejected().into())}
    let app=local.join("com.dakzo.foundationpreview");let base=app.join("real-source-lab");
    plain(&local,true)?;plain(&app,true)?;plain(&base,true)?;
    Ok((base.join(&run),run))
}
#[cfg(test)]
fn print(dir:&Path,r:&Report,h:&str){
    println!("real_source_run_id={}",r.config.run_id);
    println!("real_source_commit={}",r.config.commit);
    println!("real_source_status={}",r.status);
    println!("real_source_file_count={}",r.snapshot.files.len());
    println!("real_source_total_bytes={}",r.snapshot.total_bytes);
    println!("real_source_total_lines={}",r.snapshot.total_lines);
    println!("real_source_manifest_sha256={}",r.snapshot.manifest_sha256);
    println!("real_source_evidence={}",dir.join("real-source-evidence.json").display());
    println!("real_source_evidence_sha256={h}");
    println!("real_source_staged_snapshot_unchanged=1");
    println!("real_source_live_workspace_read_by_scanner=0");
    println!("real_source_model_invoked=0");
    println!("real_source_execution_authorized=0");
    println!("real_source_edit_authorized=0");
    println!("real_source_evidence_verified=1");
    println!("{}",serde_json::to_string_pretty(r).expect("serializable evidence"));
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::fs;
    use uuid::Uuid;
    struct Temp(PathBuf);
    impl Temp{fn new()->Self{
        let p=std::env::temp_dir().join(format!("dakzo-real-source-test-{}",Uuid::new_v4()));
        fs::create_dir(&p).unwrap();Self(p)
    }}
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn fixture(t:&Temp)->(PathBuf,Config){
        let run=Uuid::new_v4().simple().to_string();let dir=t.0.join(&run);
        fs::create_dir(&dir).unwrap();fs::create_dir(dir.join("source")).unwrap();
        let mut files=Vec::new();
        for (n,(p,s)) in FILES.iter().enumerate(){
            let bytes=format!("use std::io;\n// untrusted source comment\npub(crate) struct Item{n};\nfn sample() {{}}\n");
            write_new(&dir.join("source").join(s),bytes.as_bytes()).unwrap();
            files.push(Selection{source_path:(*p).into(),git_blob_oid:"a".repeat(40),bytes:bytes.len(),sha256:sha(bytes.as_bytes())});
        }
        let c=Config{schema:1,run_id:run,commit:"b".repeat(40),files};
        write_new(&dir.join("selection.json"),&serde_json::to_vec_pretty(&c).unwrap()).unwrap();(dir,c)
    }
    #[test]fn fixed_allowlist_and_bounds(){
        let t=Temp::new();let(_,mut c)=fixture(&t);let run=c.run_id.clone();assert!(c.valid(&run));
        c.files[0].source_path="../outside.rs".into();assert!(!c.valid(&run));
        c.files[0].source_path=FILES[0].0.into();c.files[0].bytes=MAX_FILE as usize+1;assert!(!c.valid(&run));
    }
    #[test]fn index_reports_line_candidates_not_executable_commands(){
        let t=Temp::new();let(dir,c)=fixture(&t);let s=snapshot(&dir,&c).unwrap();
        assert_eq!(s.files.len(),3);assert_eq!(s.files[0].lexical_candidates[0].line,1);
        assert_eq!(s.files[0].lexical_candidates[1].line,3);
        assert_eq!(s.files[0].lexical_candidates[2].kind,"function");
        assert_eq!(s.files[0].lexical_candidates[2].name.as_deref(),Some("sample"));
        assert!(candidate(1,"// fn hidden() {}").is_none());
    }
    #[test]fn capture_review_and_no_overwrite(){
        let t=Temp::new();let(dir,c)=fixture(&t);let(r,h)=capture(&dir,&c.run_id).unwrap();
        assert!(!r.model_invoked&&!r.execution_authorized&&!r.live_workspace_read_by_scanner);
        assert_eq!(read_report(&dir,&c.run_id).unwrap(),(r,h));
        assert!(capture(&dir,&c.run_id).is_err());
    }
    #[test]fn changed_source_or_extra_stage_entry_rejected(){
        let t=Temp::new();let(dir,c)=fixture(&t);
        fs::write(dir.join("source/extra.rs"),b"outside selection").unwrap();assert!(snapshot(&dir,&c).is_err());
        fs::remove_file(dir.join("source/extra.rs")).unwrap();
        fs::write(dir.join("source/model_http.rs"),b"changed").unwrap();assert!(capture(&dir,&c.run_id).is_err());
    }
    #[test]fn forged_metadata_rejected_even_with_rehashed_report(){
        let t=Temp::new();let(dir,c)=fixture(&t);let(mut r,_)=capture(&dir,&c.run_id).unwrap();
        r.snapshot.files[0].lexical_candidates[0].line=999;
        let b=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(dir.join("real-source-evidence.json"),&b).unwrap();
        fs::write(dir.join("real-source-evidence.sha256"),sha(&b).as_bytes()).unwrap();
        assert!(read_report(&dir,&c.run_id).is_err());
    }
    #[test]
    #[ignore="requires owner-staged approved committed DAKZO source"]
    fn owner_capture(){
        let(dir,run)=owner_dir("capture").unwrap();let(r,h)=capture(&dir,&run).unwrap();print(&dir,&r,&h);
    }
    #[test]
    #[ignore="requires explicit owner-run retained real-source snapshot review"]
    fn owner_review(){
        let(dir,run)=owner_dir("review").unwrap();let(r,h)=read_report(&dir,&run).unwrap();print(&dir,&r,&h);
        println!("real_source_review_only=1");
    }
}
