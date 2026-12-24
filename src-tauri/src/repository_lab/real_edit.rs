//! Phase 9E: real committed DAKZO source in a new detached Git worktree.
//! The owner-side script creates/verifies Git identity and all original blob
//! IDs. Rust independently checks exact target bytes and all tracked hashes.
//! Test-only; no arbitrary edit, GUI activation or general dispatch.
use super::{R,plain,read_plain,write_new,ensure_dir,run_ok,commit_ok,hash_ok,rejected,sha};
use super::analysis::intelligence::focused::fallback::controlled_edit::validation::proposal::single_code::graphical::verify_real_edit_parent;
use serde::{Deserialize,Serialize};
use std::{fs,io::{self,Read},path::{Path,PathBuf},process::{Child,Command,Stdio},
    sync::mpsc,thread,time::{Duration,Instant}};

mod planner;

const INVENTORY:&str=include_str!("real_edit_inventory.json");
const BASE:&str="cbf1b59eda4f5ba768f893c68921ae89c829cbf2";
const TREE:&str="a390c5bba7ab440508afef3fef89e0eebcf59149";
const TARGET:&str="src-tauri/src/model_http.rs";
const PRE_SHA:&str="91d2235e489bb00a49484e2cadeda1ae8fabb05d8c8925fe47543f123d5c9b5d";
const POST_SHA:&str="0e9fefbaea48910807af1e7b19471671b44cfff0650591c8c251831bb85acd93";
const ANCHOR:&str=" #[test]fn cancellation_and_deadline_precede_connect(){\n";
const TEST:&str="model_http::tests::rejects_invalid_request_shape_before_connect";
const ADD:&str=" #[test]fn rejects_invalid_request_shape_before_connect(){\n  let c=AtomicBool::new(false);\n  let endpoint=SocketAddrV4::new(Ipv4Addr::LOCALHOST,0);\n  let deadline=Instant::now()+Duration::from_secs(1);\n  let body=serde_json::json!({});\n  assert_eq!(request_at(endpoint,Route::Generate,None,&c,deadline,None),Err(Fault::Protocol));\n  assert_eq!(request_at(endpoint,Route::Version,Some(&body),&c,deadline,None),Err(Fault::Protocol));\n }\n";
const SCOPE:&str="one test-only change in an owner-prepared detached DAKZO worktree";
const GUI_RUN:&str="b768ee13950c449db13d5a50dbb39d5c";
const GUI_HASH:&str="97937bd89da8580d267db2a1fbefc319ee2c0083dbfd5729ce9e2ee5a4514563";
const GUI_ROLLBACK:&str="ef194bfe76c0d0a5c411fe9f4ffa8a8a41be697ad0e6ca1ad33e51250e5de71f";
const GUI_VALIDATION:&str="718474303188926af492ccd5c6a896ec669ddee35322a525c7f73a3ed8adb51f";
const LIMIT:u64=2*1024*1024;
const REPORT_LIMIT:u64=512*1024;
const PIPE_LIMIT:u64=64*1024;
const BUILD_SECONDS:u64=900;
const PLAN:&str="real-edit-plan.json";
const PLAN_SHA:&str="real-edit-plan.sha256";
const BACKUP:&str="original-model-http.rs.backup";
const VALIDATE_START:&str="validate-started.json";
const VALIDATE_REPORT:&str="validate-evidence.json";
const VALIDATE_SHA:&str="validate-evidence.sha256";

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Entry{path:String,oid:String,bytes:usize}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Inventory{schema:u32,commit:String,tree:String,files:Vec<Entry>}
fn relative(p:&str)->bool{
    !p.is_empty()&&p.len()<=240&&p.split('/').all(|s|!s.is_empty()&&s!="."&&s!=".."&&
        s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-'))&&!s.eq_ignore_ascii_case(".git"))
}
fn inventory()->R<Inventory>{
    let i:Inventory=serde_json::from_str(INVENTORY)?;
    if i.schema!=1||i.commit!=BASE||i.tree!=TREE||i.files.len()!=78||i.files.iter().map(|f|f.bytes).sum::<usize>()>LIMIT as usize||
        i.files.iter().any(|f|!relative(&f.path)||!commit_ok(&f.oid)||f.bytes as u64>LIMIT)||
        i.files.iter().filter(|f|f.path==TARGET&&f.oid=="6425ad2b402ca6eda04cfd0bd4051e24d00b7930"&&f.bytes==9821).count()!=1{
        return Err(rejected().into())
    }
    let mut names:Vec<_>=i.files.iter().map(|f|f.path.to_ascii_lowercase()).collect();
    names.sort();names.dedup();if names.len()!=i.files.len(){return Err(rejected().into())}
    Ok(i)
}
fn patched(before:&[u8])->R<(Vec<u8>,String)>{
    if sha(before)!=PRE_SHA||before.len()!=9821{return Err(rejected().into())}
    let s=std::str::from_utf8(before)?;
    if s.matches(ANCHOR).count()!=1||s.contains(TEST.rsplit("::").next().unwrap()){return Err(rejected().into())}
    let line=s[..s.find(ANCHOR).unwrap()].lines().count()+1;
    let addition=ADD.lines().count();
    let mut diff=format!("--- a/{TARGET}\n+++ b/{TARGET}\n@@ -{line},1 +{line},{} @@\n",addition+1);
    for line in ADD.lines(){diff.push('+');diff.push_str(line);diff.push('\n')}
    diff.push(' ');diff.push_str(ANCHOR);
    let bytes=s.replacen(ANCHOR,&format!("{ADD}{ANCHOR}"),1).into_bytes();
    if sha(&bytes)!=POST_SHA{return Err(rejected().into())}
    Ok((bytes,diff))
}
fn read_target(root:&Path,path:&str,limit:u64)->R<Vec<u8>>{
    if !relative(path){return Err(rejected().into())}
    plain(root,true)?;
    let mut p=root.to_path_buf();let mut pieces=path.split('/').peekable();
    while let Some(part)=pieces.next(){p.push(part);if pieces.peek().is_some(){plain(&p,true)?;}}
    read_plain(&p,limit)
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Record{path:String,bytes:usize,sha256:String}
fn marker(dir:&Path)->R<String>{
    plain(dir,true)?;let root=dir.join("w");plain(&root,true)?;
    let b=read_plain(&root.join(".git"),4096)?;
    let t=std::str::from_utf8(&b)?;
    if !t.starts_with("gitdir: ")||t.lines().count()!=1||t.contains('\0'){return Err(rejected().into())}
    Ok(sha(&b))
}
fn scan(dir:&Path,i:&Inventory,edited:bool,post:&[u8])->R<Vec<Record>>{
    let _=marker(dir)?;let root=dir.join("w");let mut out=Vec::new();
    for f in &i.files{
        let len=if edited&&f.path==TARGET{post.len()}else{f.bytes};
        if len as u64>LIMIT{return Err(rejected().into())}
        let b=read_target(&root,&f.path,len as u64)?;
        if b.len()!=len{return Err(rejected().into())}
        if f.path==TARGET&&(if edited{b.as_slice()!=post}else{sha(&b)!=PRE_SHA}){return Err(rejected().into())}
        out.push(Record{path:f.path.clone(),bytes:b.len(),sha256:sha(&b)});
    }Ok(out)
}
fn manifest(records:&[Record])->R<String>{Ok(sha(&serde_json::to_vec(records)?))}
fn after_records(before:&[Record],post:&[u8])->Vec<Record>{
    before.iter().map(|r|if r.path==TARGET{Record{path:r.path.clone(),bytes:post.len(),sha256:sha(post)}}else{r.clone()}).collect()
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Plan{
    schema:u32,scope:String,run_id:String,implementation_commit:String,base_commit:String,base_tree:String,
    inventory_sha256:String,git_marker_sha256:String,gui_run_id:String,gui_config_sha256:String,
    gui_validation_sha256:String,gui_rollback_sha256:String,target:String,preimage_sha256:String,postimage_sha256:String,
    tracked_file_count:usize,baseline:Vec<Record>,before_manifest_sha256:String,after_manifest_sha256:String,
    unified_diff:String,validation_test:String,requires_explicit_approval:bool,
    primary_checkout_write_authorized:bool,model_invocation_authorized:bool,auto_commit_authorized:bool
}
impl Plan{
    fn new(run:&str,commit:&str,i:&Inventory,mark:&str,before:Vec<Record>,original:&[u8])->R<Self>{
        let(post,diff)=patched(original)?;
        if !run_ok(run)||!commit_ok(commit)||!hash_ok(mark)||before.len()!=i.files.len()||
            !before.iter().zip(&i.files).all(|(r,f)|r.path==f.path&&r.bytes==f.bytes&&hash_ok(&r.sha256))||
            before.iter().filter(|r|r.path==TARGET&&r.sha256==PRE_SHA).count()!=1{return Err(rejected().into())}
        let a=after_records(&before,&post);
        Ok(Self{schema:1,scope:SCOPE.into(),run_id:run.into(),implementation_commit:commit.into(),
            base_commit:i.commit.clone(),base_tree:i.tree.clone(),inventory_sha256:sha(&serde_json::to_vec(i)?),
            git_marker_sha256:mark.into(),gui_run_id:GUI_RUN.into(),gui_config_sha256:GUI_HASH.into(),
            gui_validation_sha256:GUI_VALIDATION.into(),gui_rollback_sha256:GUI_ROLLBACK.into(),
            target:TARGET.into(),preimage_sha256:PRE_SHA.into(),postimage_sha256:sha(&post),
            tracked_file_count:before.len(),before_manifest_sha256:manifest(&before)?,after_manifest_sha256:manifest(&a)?,
            baseline:before,unified_diff:diff,validation_test:TEST.into(),requires_explicit_approval:true,
            primary_checkout_write_authorized:false,model_invocation_authorized:false,auto_commit_authorized:false})
    }
}
fn save<T:Serialize>(dir:&Path,name:&str,side:&str,v:&T)->R<String>{
    let b=serde_json::to_vec_pretty(v)?;if b.len() as u64>REPORT_LIMIT{return Err(rejected().into())}
    let h=sha(&b);write_new(&dir.join(name),&b)?;write_new(&dir.join(side),h.as_bytes())?;Ok(h)
}
fn load<T:serde::de::DeserializeOwned>(dir:&Path,name:&str,side:&str)->R<(T,String)>{
    let b=read_plain(&dir.join(name),REPORT_LIMIT)?;let h=sha(&b);
    if read_plain(&dir.join(side),64)?!=h.as_bytes(){return Err(rejected().into())}
    Ok((serde_json::from_slice(&b)?,h))
}
fn absent(dir:&Path,names:&[&str])->R<bool>{
    for name in names{match fs::symlink_metadata(dir.join(name)){
        Ok(_)=>return Ok(false),Err(e) if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(e.into())
    }}Ok(true)
}
fn read_plan(dir:&Path,run:&str,i:&Inventory)->R<(Plan,String,Vec<u8>,Vec<u8>)>{
    plain(dir,true)?;
    let(p,h):(Plan,String)=load(dir,PLAN,PLAN_SHA)?;
    let original=read_plain(&dir.join(BACKUP),9821)?;let(post,_)=patched(&original)?;
    if p!=Plan::new(run,&p.implementation_commit,i,&marker(dir)?,p.baseline.clone(),&original)?{return Err(rejected().into())}
    Ok((p,h,original,post))
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Intent{
    schema:u32,run_id:String,action:String,approved_plan_sha256:String,
    expected_before_manifest_sha256:String,expected_after_manifest_sha256:String,
    apply_evidence_sha256:Option<String>,validation_evidence_sha256:Option<String>
}
impl Intent{
    fn new(p:&Plan,h:&str,action:&str,a:Option<String>,v:Option<String>)->Self{
        let (before,after)=match action{
            "apply"=>(&p.before_manifest_sha256,&p.after_manifest_sha256),
            "validate"=>(&p.after_manifest_sha256,&p.after_manifest_sha256),
            _=>(&p.after_manifest_sha256,&p.before_manifest_sha256)
        };
        Self{schema:1,run_id:p.run_id.clone(),action:action.into(),approved_plan_sha256:h.into(),
            expected_before_manifest_sha256:before.clone(),expected_after_manifest_sha256:after.clone(),
            apply_evidence_sha256:a,validation_evidence_sha256:v}
    }
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Transition{
    schema:u32,scope:String,intent:Intent,status:String,changed_tracked_files:usize,
    other_tracked_files_unchanged:bool,backup_unchanged:bool,parent_evidence_unchanged:bool,
    primary_checkout_write_authorized:bool,source_code_executed:bool
}
impl Transition{
    fn new(i:Intent)->Self{
        let status=if i.action=="apply"{"APPLIED_VERIFIED"}else{"ROLLED_BACK_VERIFIED"};
        Self{schema:1,scope:SCOPE.into(),intent:i,status:status.into(),changed_tracked_files:1,
            other_tracked_files_unchanged:true,backup_unchanged:true,parent_evidence_unchanged:true,
            primary_checkout_write_authorized:false,source_code_executed:false}
    }
}
fn names(action:&str)->(&'static str,&'static str,&'static str,&'static str){
    if action=="apply"{("apply-started.json","apply-evidence.json","apply-evidence.sha256","apply-replacement.tmp")}
    else{("rollback-started.json","rollback-evidence.json","rollback-evidence.sha256","rollback-replacement.tmp")}
}
fn read_transition(dir:&Path,i:Intent)->R<String>{
    let(start,report,side,tmp)=names(&i.action);
    if !absent(dir,&[tmp])?||read_plain(&dir.join(start),REPORT_LIMIT)?!=serde_json::to_vec_pretty(&i)?{
        return Err(rejected().into())
    }
    let(r,h):(Transition,String)=load(dir,report,side)?;
    if r!=Transition::new(i){return Err(rejected().into())}Ok(h)
}
fn no_transition(dir:&Path,action:&str)->R<bool>{
    let(a,b,c,d)=names(action);absent(dir,&[a,b,c,d])
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Observation{exit_code:i32,stdout:String,stderr:String,elapsed_ms:u64}
impl Observation{
    fn valid(&self)->bool{self.stdout.len() as u64<=PIPE_LIMIT&&self.stderr.len() as u64<=PIPE_LIMIT&&self.elapsed_ms<=(BUILD_SECONDS+4)*1000}
    fn passed(&self)->bool{
        self.exit_code==0&&self.stdout.lines().filter(|l|l.trim()=="running 1 test").count()==1&&
            self.stdout.lines().filter(|l|*l==format!("test {TEST} ... ok").as_str()).count()==1&&
            self.stdout.lines().filter(|l|l.starts_with("test result: ok. 1 passed; 0 failed; 0 ignored;")).count()==1
    }
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Validation{
    schema:u32,scope:String,intent:Intent,status:String,test:String,observation:Observation,
    stdout_sha256:String,stderr_sha256:String,tracked_files_unchanged:bool,parent_evidence_unchanged:bool,
    direct_cargo_exited:bool,full_process_tree_containment_verified:bool,network_isolation_verified:bool
}
impl Validation{
    fn new(i:Intent,o:Observation)->R<Self>{
        if !o.valid(){return Err(rejected().into())}
        Ok(Self{schema:1,scope:SCOPE.into(),intent:i,status:if o.passed(){"VALIDATION_VERIFIED"}else{"VALIDATION_FAILED"}.into(),
            test:TEST.into(),stdout_sha256:sha(o.stdout.as_bytes()),stderr_sha256:sha(o.stderr.as_bytes()),observation:o,
            tracked_files_unchanged:true,parent_evidence_unchanged:true,direct_cargo_exited:true,
            full_process_tree_containment_verified:false,network_isolation_verified:false})
    }
}
#[derive(Debug)]
struct State{apply:Option<String>,validation:Option<(Validation,String)>,rollback:Option<String>}
impl State{
    fn status(&self)->&str{
        if self.rollback.is_some(){"ROLLED_BACK_VERIFIED"}else if let Some((v,_))=&self.validation{&v.status}
        else if self.apply.is_some(){"APPLIED_VERIFIED"}else{"PREVIEW_READY"}
    }
    fn edited(&self)->bool{self.apply.is_some()&&self.rollback.is_none()}
}
fn inspect(dir:&Path,run:&str,i:&Inventory)->R<(Plan,String,State)>{
    let(p,h,_,post)=read_plan(dir,run,i)?;
    let a=if no_transition(dir,"apply")?{None}else{Some(read_transition(dir,Intent::new(&p,&h,"apply",None,None))?)};
    let v=if absent(dir,&[VALIDATE_START,VALIDATE_REPORT,VALIDATE_SHA])?{None}else{
        let a=a.clone().ok_or_else(rejected)?;let intent=Intent::new(&p,&h,"validate",Some(a),None);
        if read_plain(&dir.join(VALIDATE_START),REPORT_LIMIT)?!=serde_json::to_vec_pretty(&intent)?{return Err(rejected().into())}
        let(v,vh):(Validation,String)=load(dir,VALIDATE_REPORT,VALIDATE_SHA)?;
        if v!=Validation::new(intent,v.observation.clone())?{return Err(rejected().into())}Some((v,vh))
    };
    let r=if no_transition(dir,"rollback")?{None}else{
        Some(read_transition(dir,Intent::new(&p,&h,"rollback",Some(a.clone().ok_or_else(rejected)?),v.as_ref().map(|(_,h)|h.clone())))?)
    };
    let state=State{apply:a,validation:v,rollback:r};
    let expected=if state.edited(){after_records(&p.baseline,&post)}else{p.baseline.clone()};
    if scan(dir,i,state.edited(),&post)?!=expected{return Err(rejected().into())}
    Ok((p,h,state))
}
fn preview<G:FnMut()->R<()>>(dir:&Path,run:&str,commit:&str,i:&Inventory,mut gate:G)->R<(Plan,String,State)>{
    gate()?;plain(dir,true)?;
    if !absent(dir,&[PLAN,PLAN_SHA,BACKUP])?||!no_transition(dir,"apply")?||!no_transition(dir,"rollback")?||
        !absent(dir,&[VALIDATE_START,VALIDATE_REPORT,VALIDATE_SHA])?{return Err(rejected().into())}
    let original=read_target(&dir.join("w"),TARGET,9821)?;let(post,_)=patched(&original)?;
    let before=scan(dir,i,false,&post)?;
    let p=Plan::new(run,commit,i,&marker(dir)?,before,&original)?;
    write_new(&dir.join(BACKUP),&original)?;
    gate()?;save(dir,PLAN,PLAN_SHA,&p)?;
    inspect(dir,run,i)
}
fn operate<G,F>(dir:&Path,run:&str,commit:&str,i:&Inventory,approval:&str,action:&str,mut gate:G,execute:F)->R<(Plan,String,State)>
where G:FnMut()->R<()>,F:FnOnce(&Path)->R<Observation>{
    gate()?;let(p,h,state)=inspect(dir,run,i)?;
    if !hash_ok(approval)||approval!=h||p.implementation_commit!=commit{return Err(rejected().into())}
    let allowed=match action{
        "apply"=>state.apply.is_none(),"validate"=>state.edited()&&state.validation.is_none(),
        "rollback"=>state.edited(),_=>false
    };
    if !allowed{return Err(rejected().into())}
    let intent=Intent::new(&p,&h,action,state.apply.clone(),state.validation.as_ref().map(|(_,h)|h.clone()));
    let(_,_,original,post)=read_plan(dir,run,i)?;
    if action=="validate"{
        write_new(&dir.join(VALIDATE_START),&serde_json::to_vec_pretty(&intent)?)?;
        let o=execute(&dir.join("w"))?;
        if scan(dir,i,true,&post)?!=after_records(&p.baseline,&post)||marker(dir)?!=p.git_marker_sha256||
            read_plain(&dir.join(BACKUP),9821)?!=original{return Err(rejected().into())}
        gate()?;let v=Validation::new(intent,o)?;save(dir,VALIDATE_REPORT,VALIDATE_SHA,&v)?;
    }else{
        let(start,report,side,tmp)=names(action);
        write_new(&dir.join(start),&serde_json::to_vec_pretty(&intent)?)?;
        let expected=if state.edited(){after_records(&p.baseline,&post)}else{p.baseline.clone()};
        let bytes=if action=="rollback"{&original}else{&post};
        write_new(&dir.join(tmp),bytes)?;
        gate()?;
        if scan(dir,i,state.edited(),&post)?!=expected||marker(dir)?!=p.git_marker_sha256||
            read_plain(&dir.join(tmp),LIMIT)?.as_slice()!=bytes.as_slice()||read_plain(&dir.join(BACKUP),9821)?!=original{return Err(rejected().into())}
        fs::rename(dir.join(tmp),dir.join("w").join(TARGET))?;
        let edited=action=="apply";let after=if edited{after_records(&p.baseline,&post)}else{p.baseline.clone()};
        if scan(dir,i,edited,&post)?!=after||marker(dir)?!=p.git_marker_sha256||read_plain(&dir.join(BACKUP),9821)?!=original{return Err(rejected().into())}
        gate()?;save(dir,report,side,&Transition::new(intent))?;
    }
    inspect(dir,run,i)
}

fn pipe<T:Read+Send+'static>(r:T)->mpsc::Receiver<io::Result<Vec<u8>>>{
    let(tx,rx)=mpsc::channel();thread::spawn(move||{
        let mut b=Vec::new();let res=r.take(PIPE_LIMIT+1).read_to_end(&mut b).map(|_|b);let _=tx.send(res);
    });rx
}
struct DirectChild(Child);
impl Drop for DirectChild{
    fn drop(&mut self){
        if matches!(self.0.try_wait(),Ok(Some(_))){return}
        let _=self.0.kill();
        let until=Instant::now()+Duration::from_secs(1);
        while Instant::now()<until{if matches!(self.0.try_wait(),Ok(Some(_))){break}thread::sleep(Duration::from_millis(20))}
    }
}
fn execute_cargo(cargo:&Path,root:&Path,cache:&Path)->R<Observation>{
    if !cargo.is_absolute()||!cargo.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.eq_ignore_ascii_case("cargo.exe")){
        return Err(rejected().into())
    }
    plain(cargo,false)?;plain(root,true)?;ensure_dir(cache)?;
    let manifest=root.join("src-tauri/Cargo.toml");
    let mut cmd=Command::new(cargo);
    cmd.arg("test").args(["--locked","--offline","--manifest-path"]).arg(manifest)
        .arg("--target-dir").arg(cache).arg(TEST).args(["--","--exact","--nocapture","--test-threads=1"])
        .current_dir(root).env("CARGO_TERM_COLOR","never").env("CARGO_NET_OFFLINE","true")
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("DAKZO_REAL_EDIT_"){cmd.env_remove(k);}}
    #[cfg(windows)]{use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
    let clock=Instant::now();let mut child=DirectChild(cmd.spawn()?);
    let out=pipe(child.0.stdout.take().ok_or_else(rejected)?);let err=pipe(child.0.stderr.take().ok_or_else(rejected)?);
    let status=loop{
        if clock.elapsed()>=Duration::from_secs(BUILD_SECONDS){return Err(io::Error::new(io::ErrorKind::TimedOut,"fixed Cargo validation deadline").into())}
        if let Some(s)=child.0.try_wait()?{break s}thread::sleep(Duration::from_millis(50));
    };
    let stdout=out.recv_timeout(Duration::from_secs(1))??;let stderr=err.recv_timeout(Duration::from_secs(1))??;
    let o=Observation{exit_code:status.code().ok_or_else(rejected)?,stdout:String::from_utf8(stdout)?,stderr:String::from_utf8(stderr)?,
        elapsed_ms:clock.elapsed().as_millis() as u64};
    if !o.valid(){return Err(rejected().into())}Ok(o)
}
fn owner_paths(mode:&str)->R<(PathBuf,PathBuf,String)>{
    if !cfg!(all(windows,debug_assertions))||std::env::var("DAKZO_REAL_EDIT_MODE")?!=mode{return Err(rejected().into())}
    for(k,_)in std::env::vars_os(){
        let k=k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||k.starts_with("DAKZO_REPO_")||
            k.starts_with("DAKZO_PATCH_")||k.starts_with("DAKZO_VALIDATION_")||k.starts_with("DAKZO_PROPOSAL_")||
            k.starts_with("DAKZO_CODE_PROPOSAL_")||k.starts_with("DAKZO_REAL_")&&
            !matches!(k.as_str(),"DAKZO_REAL_EDIT_MODE"|"DAKZO_REAL_EDIT_RUN"|"DAKZO_REAL_EDIT_COMMIT"|"DAKZO_REAL_EDIT_APPROVAL"|"DAKZO_REAL_EDIT_CARGO"){
            return Err(rejected().into())
        }
    }
    let run=std::env::var("DAKZO_REAL_EDIT_RUN")?;if !run_ok(&run){return Err(rejected().into())}
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(rejected)?);
    if !local.is_absolute(){return Err(rejected().into())}
    let app=local.join("com.dakzo.foundationpreview");let base=app.join("real-edit-lab");
    plain(&local,true)?;plain(&app,true)?;plain(&base,true)?;
    let dir=base.join(&run);plain(&dir,true)?;Ok((app,dir,run))
}
fn print(dir:&Path,p:&Plan,h:&str,s:&State){
    println!("real_edit_run_id={}",p.run_id);println!("real_edit_status={}",s.status());
    println!("real_edit_plan_sha256={h}");println!("real_edit_plan={}",dir.join(PLAN).display());
    println!("real_edit_worktree={}",dir.join("w").display());
    println!("real_edit_base_commit={}",p.base_commit);println!("real_edit_tracked_files={}",p.tracked_file_count);
    println!("real_edit_target={TARGET}");println!("real_edit_preimage_sha256={}",p.preimage_sha256);
    println!("real_edit_postimage_sha256={}",p.postimage_sha256);
    println!("real_edit_before_manifest_sha256={}",p.before_manifest_sha256);println!("real_edit_after_manifest_sha256={}",p.after_manifest_sha256);
    println!("real_edit_current_manifest_sha256={}",if s.edited(){&p.after_manifest_sha256}else{&p.before_manifest_sha256});
    if let Some(a)=&s.apply{println!("real_edit_apply_evidence_sha256={a}")}
    if let Some((v,h))=&s.validation{
        println!("real_edit_validation_status={}",v.status);println!("real_edit_validation_evidence_sha256={h}");
        println!("real_edit_validation_exit={}",v.observation.exit_code);
        println!("real_edit_validation_stdout_sha256={}",v.stdout_sha256);
        println!("real_edit_validation_stderr_sha256={}",v.stderr_sha256);
        println!("{}",v.observation.stdout);
        if v.status!="VALIDATION_VERIFIED"{println!("{}",v.observation.stderr)}
    }
    if let Some(r)=&s.rollback{println!("real_edit_rollback_evidence_sha256={r}")}
    println!("real_edit_parent_unchanged=1");println!("real_edit_other_tracked_files_unchanged=1");
    println!("real_edit_primary_checkout_write_authorized=0");println!("real_edit_auto_commit_authorized=0");
    println!("real_edit_evidence_verified=1");
    println!("--- Exact proposed test-only diff (not a command) ---\n{}",p.unified_diff);
}
fn acquire_lock(path:&Path)->R<rusqlite::Connection>{
    match fs::symlink_metadata(path){
        Ok(_)=>{plain(path,false)?;},
        Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
        Err(e)=>return Err(e.into())
    }
    Ok(crate::supervisor::acquire(path)?)
}
fn owner(mode:&str){
    let(app,dir,run)=owner_paths(mode).unwrap();let i=inventory().unwrap();
    // Cooperating owner processes cannot run validation and rollback at
    // the same time, or start the main controller during this operation.
    let _controller=acquire_lock(&app.join("synthetic-preview.controller-lock.sqlite")).expect("close DAKZO");
    let _operation=acquire_lock(&app.join("real-edit-lab/operation-lock.sqlite")).expect("another real-edit operation is active");
    let gate=||verify_real_edit_parent(&app);
    let result=(||->R<(Plan,String,State)>{
        match mode{
            "preview"=>preview(&dir,&run,&std::env::var("DAKZO_REAL_EDIT_COMMIT")?,&i,gate),
            "review"=>{gate()?;inspect(&dir,&run,&i)},
            "apply"|"validate"|"rollback"=>{
                let commit=std::env::var("DAKZO_REAL_EDIT_COMMIT")?;let approval=std::env::var("DAKZO_REAL_EDIT_APPROVAL")?;
                operate(&dir,&run,&commit,&i,&approval,mode,gate,|root|{
                    let cargo=PathBuf::from(std::env::var_os("DAKZO_REAL_EDIT_CARGO").ok_or_else(rejected)?);
                    execute_cargo(&cargo,root,&app.join("real-edit-build-cache"))
                })
            },_=>Err(rejected().into())
        }
    })();
    match result{
        Ok((p,h,s))=>{print(&dir,&p,&h,&s);if mode=="review"{println!("real_edit_review_only=1")}
            if mode=="validate"{assert_eq!(s.status(),"VALIDATION_VERIFIED","preserve the failed validation; do not repeat")}},
        Err(_)=>{println!("real_edit_status=UNCERTAIN_OR_REJECTED");println!("real_edit_run_id={run}");
            panic!("Preserve the detached worktree and evidence. No automatic retry or repair.")}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    struct Temp(PathBuf);
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    // This laboratory is bound to BASE/PRE_SHA, not today's production source.
    fn original()->Vec<u8>{include_str!("fixtures/model_http-cbf1b59.rs.txt").replace("\r\n","\n").into_bytes()}
    fn setup()->(Temp,String,Inventory){
        let run=uuid::Uuid::new_v4().simple().to_string();
        let d=std::env::temp_dir().join(format!("dakzo-real-edit-test-{run}"));
        fs::create_dir(&d).unwrap();fs::create_dir_all(d.join("w/src-tauri/src")).unwrap();
        write_new(&d.join("w/.git"),b"gitdir: mock\n").unwrap();
        let b=original();write_new(&d.join("w").join(TARGET),&b).unwrap();write_new(&d.join("w/README.md"),b"other").unwrap();
        let i=Inventory{schema:1,commit:BASE.into(),tree:TREE.into(),files:vec![
            Entry{path:TARGET.into(),oid:"a".repeat(40),bytes:b.len()},Entry{path:"README.md".into(),oid:"b".repeat(40),bytes:5}]};
        (Temp(d),run,i)
    }
    fn mock()->Observation{Observation{exit_code:0,
        stdout:format!("running 1 test\ntest {TEST} ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 164 filtered out; finished in 0.00s\n"),
        stderr:String::new(),elapsed_ms:10}}
    fn plan(t:&Temp,run:&str,i:&Inventory)->(Plan,String,State){preview(&t.0,run,&"c".repeat(40),i,||Ok(())).unwrap()}
    fn action(t:&Temp,run:&str,i:&Inventory,h:&str,a:&str)->R<(Plan,String,State)>{
        operate(&t.0,run,&"c".repeat(40),i,h,a,||Ok(()),|_|Ok(mock()))
    }
    #[test]fn pinned_inventory_and_test_only_postimage(){
        let i=inventory().unwrap();assert_eq!(i.files.len(),78);
        let original=original();let(post,diff)=patched(&original).unwrap();assert_eq!(sha(&original),PRE_SHA);
        assert_eq!(String::from_utf8(post).unwrap().replacen(ADD,"",1).as_bytes(),original);
        assert!(diff.contains("rejects_invalid_request_shape_before_connect"));
        assert!(diff.lines().all(|l|!l.starts_with('-')||l.starts_with("---")));
    }
    #[test]fn real_worktree_lifecycle_and_exact_restore(){
        let(t,run,i)=setup();let(p,h,s)=plan(&t,&run,&i);assert_eq!(s.status(),"PREVIEW_READY");
        assert_eq!(action(&t,&run,&i,&h,"apply").unwrap().2.status(),"APPLIED_VERIFIED");
        assert_eq!(action(&t,&run,&i,&h,"validate").unwrap().2.status(),"VALIDATION_VERIFIED");
        let(_,_,s)=action(&t,&run,&i,&h,"rollback").unwrap();assert_eq!(s.status(),"ROLLED_BACK_VERIFIED");
        assert_eq!(fs::read(t.0.join("w").join(TARGET)).unwrap(),original());
        assert_eq!(inspect(&t.0,&run,&i).unwrap().0,p);assert!(action(&t,&run,&i,&h,"apply").is_err());
    }
    #[test]fn wrong_approval_or_order_rejected(){
        let(t,run,i)=setup();let(_,h,_)=plan(&t,&run,&i);
        assert!(action(&t,&run,&i,&"0".repeat(64),"apply").is_err());
        assert!(action(&t,&run,&i,&h,"validate").is_err());assert!(action(&t,&run,&i,&h,"rollback").is_err());
        assert_eq!(inspect(&t.0,&run,&i).unwrap().2.status(),"PREVIEW_READY");
    }
    #[test]fn other_file_or_marker_change_rejected(){
        let(t,run,i)=setup();let(_,h,_)=plan(&t,&run,&i);
        fs::write(t.0.join("w/README.md"),b"ALTER").unwrap();assert!(action(&t,&run,&i,&h,"apply").is_err());
        fs::write(t.0.join("w/README.md"),b"other").unwrap();fs::write(t.0.join("w/.git"),b"gitdir: changed\n").unwrap();
        assert!(inspect(&t.0,&run,&i).is_err());
    }
    #[test]fn incomplete_intent_refuses_replay(){
        let(t,run,i)=setup();let(p,h,_)=plan(&t,&run,&i);
        write_new(&t.0.join(names("apply").0),&serde_json::to_vec_pretty(&Intent::new(&p,&h,"apply",None,None)).unwrap()).unwrap();
        assert!(inspect(&t.0,&run,&i).is_err());assert!(action(&t,&run,&i,&h,"apply").is_err());
    }
    #[test]fn compiler_exit_alone_cannot_pass_and_failure_can_rollback(){
        let(t,run,i)=setup();let(_,h,_)=plan(&t,&run,&i);action(&t,&run,&i,&h,"apply").unwrap();
        let (_,_,s)=operate(&t.0,&run,&"c".repeat(40),&i,&h,"validate",||Ok(()),|_|{
            let mut o=mock();o.stdout="no test result".into();Ok(o)
        }).unwrap();
        assert_eq!(s.status(),"VALIDATION_FAILED");assert!(action(&t,&run,&i,&h,"validate").is_err());
        assert_eq!(action(&t,&run,&i,&h,"rollback").unwrap().2.status(),"ROLLED_BACK_VERIFIED");
    }
    #[test]fn parent_gate_and_rehashed_forgery_rejected(){
        let(t,run,i)=setup();let(_,h,_)=plan(&t,&run,&i);
        assert!(operate(&t.0,&run,&"c".repeat(40),&i,&h,"apply",||Err(rejected().into()),|_|Ok(mock())).is_err());
        action(&t,&run,&i,&h,"apply").unwrap();
        let(_,name,side,_)=names("apply");let(mut r,_):(Transition,String)=load(&t.0,name,side).unwrap();
        r.primary_checkout_write_authorized=true;let b=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(t.0.join(name),&b).unwrap();fs::write(t.0.join(side),sha(&b)).unwrap();assert!(inspect(&t.0,&run,&i).is_err());
    }
    #[test]fn operation_lock_excludes_second_cooperating_process(){
        let(t,_,_)=setup();let path=t.0.join("lock.sqlite");
        let guard=acquire_lock(&path).unwrap();assert!(acquire_lock(&path).is_err());
        drop(guard);assert!(acquire_lock(&path).is_ok());
    }
    #[test] #[ignore="requires explicit owner-prepared real Git worktree preview"]fn owner_preview(){owner("preview")}
    #[test] #[ignore="requires exact plan digest and owner real-worktree apply"]fn owner_apply(){owner("apply")}
    #[test] #[ignore="requires explicit owner fixed real Rust test validation"]fn owner_validate(){owner("validate")}
    #[test] #[ignore="requires exact plan digest and owner rollback"]fn owner_rollback(){owner("rollback")}
    #[test] #[ignore="requires explicit read-only real-edit evidence review"]fn owner_review(){owner("review")}
}
