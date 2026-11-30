//! Phase 11B owner qualification only. No new GUI or IPC execution permission.
//! The accepted 11A Gate reserves the exact plan before starting a trusted
//! native broker. The broker alone starts fixed Cargo/Git commands in jobs.
use crate::security11a::{Action,Call,Family,Scope,Gate,Outcome};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},fs,io::{self,Read,Write},path::{Path,PathBuf},process::{Child,Command,Stdio},thread,time::{Duration,Instant}};
const PARENT:&str="c946c1f49e5caa8865348bc725ae90ed25a39f542f5f2c84fadd45b5b6885c1b";
const ACTIONS:&[&str]=&["guard","timeout","cargo-check","path-probe","fs-rename","git-init","git-add","git-commit","git-head","git-tree","git-commit-read","git-tree-id","git-source-read","git-manifest-read","git-lock-read","git-status","git-remote"];
const FIXTURE:&[(&str,&str,&str)]=&[
 ("workspace/Cargo.toml","3b66ecd183b6767eff6b7288f62846fb74bc3b8791e56dc4c9598c00cb67b261","caaeae66498de75f330cb05f03a544bbe8a50b41"),
 ("workspace/Cargo.lock","7d14b0c2add7d59b410819aed94af16007015a95d7d3538d61fc9e68df0b392b","4d4dd9d08bdff2d1d9b691e14f439598567558c0"),
 ("workspace/src/lib.rs","db4a28ee2daf5fda5a697ff584e4e956eb713d07fc2e76a3513f8dc4de7f8328","2154d45ede4e3e2f20bb8152f27af554ef99ac85")];
const REQUIRED:&[&str]=&["broker.exe","protected/canary.txt","tools/git/bin/git.exe","tools/rust/bin/cargo.exe","tools/rust/bin/rustc.exe"];
const NET:&[&str]=&["loopback_ipv4_tcp","loopback_ipv4_udp","loopback_ipv6_tcp","loopback_ipv6_udp"];
const MAX_LOG:u64=256*1024;
fn bad(s:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,s.to_owned())}
fn ensure(b:bool,s:&str)->io::Result<()>{if b{Ok(())}else{Err(bad(s))}}
fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn nonce(s:&str)->bool{hex(s,32)&&uuid::Uuid::parse_str(s).map(|u|u.get_version_num()==4&&u.get_variant()==uuid::Variant::RFC4122).unwrap_or(false)}
fn sha(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn plain(p:&Path,dir:bool)->io::Result<()> {let m=fs::symlink_metadata(p)?;ensure(!m.file_type().is_symlink()&&(if dir{m.is_dir()}else{m.is_file()}),"unexpected path kind")?;#[cfg(windows)]{use std::os::windows::fs::MetadataExt;ensure(m.file_attributes()&0x400==0,"reparse point")?;}Ok(())}
fn path_ok(s:&str)->bool{!s.is_empty()&&s.len()<240&&s.split('/').all(|p|!p.is_empty()&&p!="."&&p!=".."&&!p.eq_ignore_ascii_case(".git")&&!p.ends_with('.')&&p.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'.'|b'_'|b'+'|b'-')))}
fn file_ok(s:&str)->bool{if !path_ok(s){return false}if REQUIRED.contains(&s)||FIXTURE.iter().any(|x|x.0==s){return true}if let Some(p)=s.strip_prefix("tools/git/bin/").or_else(||s.strip_prefix("tools/rust/bin/")){return !p.contains('/')&&p.to_ascii_lowercase().ends_with(".dll")}if let Some(p)=s.strip_prefix("tools/rust/lib/rustlib/x86_64-pc-windows-msvc/lib/"){return !p.contains('/')&&(p.ends_with(".rlib")||p.ends_with(".rmeta")||p.ends_with(".dll")||p.ends_with(".lib")||p.ends_with(".o"))}false}
fn child(root:&Path,rel:&str)->io::Result<PathBuf>{ensure(path_ok(rel),"unsafe path")?;plain(root,true)?;let parts:Vec<_>=rel.split('/').collect();let mut p=root.to_path_buf();for(i,part)in parts.iter().enumerate(){p.push(part);plain(&p,i+1<parts.len())?;}Ok(p)}
fn read_bound(p:&Path,cap:u64)->io::Result<Vec<u8>>{plain(p,false)?;let mut b=Vec::new();fs::File::open(p)?.take(cap+1).read_to_end(&mut b)?;ensure(b.len() as u64<=cap,"file exceeds bound")?;Ok(b)}
fn digest_file(p:&Path,max:u64)->io::Result<(u64,String)>{plain(p,false)?;let mut f=fs::File::open(p)?;let mut d=Sha256::new();let mut n=0u64;let mut b=vec![0u8;1024*1024];loop{let got=f.read(&mut b)?;if got==0{break}n+=got as u64;ensure(n<=max,"tool exceeds approved size")?;d.update(&b[..got]);}Ok((n,format!("{:x}",d.finalize())))}
#[derive(Debug,Clone,Serialize,Deserialize)]#[serde(deny_unknown_fields)]
struct FilePin{path:String,bytes:u64,sha256:String}
#[derive(Debug,Clone,Serialize,Deserialize)]#[serde(deny_unknown_fields)]
struct Plan{schema:u32,run_id:String,accepted_11a_sha256:String,operations:Vec<String>,files:Vec<FilePin>}
impl Plan{fn valid(&self)->bool{if self.schema!=1||!nonce(&self.run_id)||self.accepted_11a_sha256!=PARENT||!self.operations.iter().map(String::as_str).eq(ACTIONS.iter().copied())||self.files.len()<REQUIRED.len()+FIXTURE.len()||self.files.len()>2000{return false}let mut keys=BTreeSet::new();let mut total=0u64;for f in &self.files{if !file_ok(&f.path)||!hex(&f.sha256,64)||f.bytes==0||f.bytes>1024*1024*1024||!keys.insert(f.path.to_ascii_lowercase()){return false}total=match total.checked_add(f.bytes){Some(x)=>x,None=>return false};}total<=4*1024*1024*1024&&REQUIRED.iter().all(|p|self.files.iter().any(|f|f.path==*p))&&FIXTURE.iter().all(|(p,h,_)|self.files.iter().any(|f|f.path==*p&&f.sha256==*h))&&self.files.iter().any(|f|f.path=="protected/canary.txt"&&f.sha256=="2f0d0364ff695ce937855e0f5e4c05e346ea30e762bbc12827b88219fc6ef644")&&self.files.iter().any(|f|f.path.starts_with("tools/rust/lib/rustlib/x86_64-pc-windows-msvc/lib/libstd-")&&f.path.ends_with(".rlib"))}
fn verify(&self,root:&Path)->io::Result<()>{ensure(self.valid(),"plan schema or scope rejected")?;for f in &self.files{let p=child(root,&f.path)?;ensure(digest_file(&p,f.bytes)?==(f.bytes,f.sha256.clone()),&format!("staged file differs: {}",f.path))?;}Ok(())}}
fn inventory(root:&Path,base:&str,limit:usize)->io::Result<BTreeSet<String>>{let mut out=BTreeSet::new();let mut seen=BTreeSet::new();let mut stack=vec![(root.join(base),base.to_owned())];let mut visited=0;while let Some((p,rel))=stack.pop(){plain(&p,true)?;for e in fs::read_dir(&p)?{let e=e?;visited+=1;ensure(visited<=limit,"directory inventory exceeds bound")?;let name=e.file_name().into_string().map_err(|_|bad("non-UTF8 filename"))?;let path=if rel.is_empty(){name}else{format!("{rel}/{name}")};ensure(path_ok(&path)&&seen.insert(path.to_ascii_lowercase()),"unexpected path or alias")?;let m=fs::symlink_metadata(e.path())?;plain(&e.path(),m.is_dir())?;if m.is_dir(){stack.push((e.path(),path));}else{out.insert(path);}}}Ok(out)}
fn initial_layout(root:&Path,plan:&Plan)->io::Result<()> {for a in root.ancestors(){for n in ["config","config.toml"]{let p=a.join(".cargo").join(n);match fs::symlink_metadata(p){Ok(_)=>return Err(bad("ancestor Cargo configuration")),Err(e) if e.kind()==io::ErrorKind::NotFound=>{},Err(e)=>return Err(e)}}}let names=fs::read_dir(root)?.map(|e|e.and_then(|x|x.file_name().into_string().map_err(|_|bad("root path")))).collect::<io::Result<BTreeSet<_>>>()?;let expected:[&str;7]=["audit","broker.exe","plan.json","protected","scratch","tools","workspace"];ensure(names==expected.iter().map(|x|x.to_string()).collect::<BTreeSet<_>>(),"unexpected fixture root entry")?;let mut expected:BTreeSet<_>=plan.files.iter().filter(|f|f.path.starts_with("tools/")||f.path.starts_with("workspace/")||f.path.starts_with("protected/")).map(|f|f.path.clone()).collect();for d in ["tools","workspace","protected"]{for f in inventory(root,d,4000)?{ensure(expected.remove(&f),"unexpected staged file")?;}}ensure(expected.is_empty(),"staged file missing")?;let scratch=root.join("scratch");plain(&scratch,true)?;let entries=fs::read_dir(&scratch)?.map(|e|e.and_then(|x|x.file_name().into_string().map_err(|_|bad("scratch path")))).collect::<io::Result<BTreeSet<_>>>()?;ensure(entries==["cargo","empty.gitconfig","home","hooks","target","tmp"].iter().map(|x|x.to_string()).collect::<BTreeSet<_>>(),"unexpected scratch entry")?;for d in ["cargo","home","hooks","target","tmp"]{let p=scratch.join(d);plain(&p,true)?;ensure(fs::read_dir(&p)?.next().is_none(),"scratch directory not empty")?;}ensure(read_bound(&child(root,"scratch/empty.gitconfig")?,0)?.is_empty(),"Git config not empty")?;let audit=root.join("audit");plain(&audit,true)?;ensure(fs::read_dir(audit)?.next().is_none(),"prior execution record exists")?;Ok(())}
fn verify_tools_after(root:&Path,plan:&Plan)->io::Result<()> {let expected:BTreeSet<_>=plan.files.iter().filter(|f|f.path.starts_with("tools/")).map(|f|f.path.clone()).collect();ensure(inventory(root,"tools",4000)?==expected,"tool inventory changed")?;ensure(inventory(root,"protected",10)?==["protected/canary.txt".to_string()].into_iter().collect::<BTreeSet<_>>(),"protected inventory changed")}
fn field_map<'a>(s:&'a str)->io::Result<BTreeMap<&'a str,&'a str>>{let mut m=BTreeMap::new();for part in s.split(','){let(k,v)=part.split_once('=').ok_or_else(||bad("receipt field"))?;ensure(!k.is_empty()&&!v.is_empty()&&m.insert(k,v).is_none(),"duplicate or empty receipt field")?;}Ok(m)}
fn number(m:&BTreeMap<&str,&str>,k:&str)->io::Result<u32>{m.get(k).ok_or_else(||bad("missing numeric field"))?.parse().map_err(|_|bad("invalid numeric field"))}
fn action_ok(line:&str,name:&str)->bool{let r=(||->io::Result<bool>{let m=field_map(line)?;ensure(m.len()==17&&m.get("phase11b_action")==Some(&name),"action identity")?;for k in ["limits","token","job","image","resumed","ended","empty","output_saved"]{ensure(number(&m,k)?==1,"missing containment control")?;}for k in ["overflow","observed_bad","limit_terminated"]{ensure(number(&m,k)?==0,"containment or output failure")?;}let n=number(&m,"total")?;let compiler=number(&m,"compiler_seen")?;ensure(compiler<=1&&n>=1,"invalid process observation")?;if name=="timeout"{Ok(number(&m,"timeout")?==1&&number(&m,"exit")?==0xDA110001&&number(&m,"active_before_cleanup")?>=1)}else{Ok(number(&m,"timeout")?==0&&number(&m,"exit")?==0&&number(&m,"active_before_cleanup")?==0&&(name!="cargo-check"||(n>=2&&compiler==1)))}})();r.unwrap_or(false)}
fn net_ok(line:&str,name:&str)->bool{let r=(||->io::Result<bool>{let m=field_map(line)?;ensure(m.len()==8&&m.get("network_case")==Some(&name),"network identity")?;for k in ["receiver_before","receiver_clear","receiver_after","pass"]{ensure(number(&m,k)?==1,"receiver controls failed")?;}let w=m.get("worker").copied().unwrap_or("");Ok(m.get("before")==Some(&"0xDA040001")&&m.get("after")==Some(&"0xDA040001")&&(w=="0xDA040002"||(name.ends_with("udp")&&w=="0xDA040001")||(name.ends_with("tcp")&&w=="0xDA040003")))})();r.unwrap_or(false)}
fn native_ok(s:&str)->io::Result<()> {let lines:Vec<_>=s.lines().map(str::trim_end).collect();let a:Vec<_>=lines.iter().filter(|l|l.starts_with("phase11b_action=")).collect();ensure(a.len()==ACTIONS.len(),"missing or extra action receipt")?;for (line,name) in a.iter().zip(ACTIONS){ensure(action_ok(line,name),&format!("action rejected: {name}"))?;}let net:Vec<_>=lines.iter().filter(|l|l.starts_with("network_case=")).collect();ensure(net.len()==NET.len(),"missing network controls")?;for (line,name)in net.iter().zip(NET){ensure(net_ok(line,name),&format!("network control rejected: {name}"))?;}for marker in ["phase11b_guard_pass=1","phase11b_timeout_pass=1","phase11b_loopback_pass=1","phase11b_cargo_check_pass=1","phase11b_path_probe_pass=1","phase11b_fs_rename_pass=1","phase11b_local_git_pass=1","phase11b_profile_fixture_verified=1","phase11b_profile_cleanup=0x00000000","phase11b_native_pass=1"]{ensure(lines.iter().filter(|s|**s==marker).count()==1,&format!("missing marker: {marker}"))?;}Ok(())}
fn read_log(root:&Path,name:&str)->io::Result<Vec<u8>>{ensure(ACTIONS.contains(&name),"unknown log")?;read_bound(&child(root,&format!("audit/{name}.log"))?,MAX_LOG)}
fn text_log(root:&Path,name:&str)->io::Result<String>{String::from_utf8(read_log(root,name)?).map_err(|_|bad("invalid UTF-8 output"))}
fn verify_git(root:&Path)->io::Result<()> {let head=text_log(root,"git-head")?;let tree=text_log(root,"git-tree-id")?;let commit=text_log(root,"git-commit-read")?;ensure(hex(head.trim(),40)&&hex(tree.trim(),40)&&commit.lines().next()==Some(format!("tree {}",tree.trim()).as_str())&&!commit.lines().any(|l|l.starts_with("parent ")),"Git commit/tree identity")?;let listing=text_log(root,"git-tree")?;let mut got=BTreeSet::new();for line in listing.lines(){let (meta,path)=line.split_once('\t').ok_or_else(||bad("invalid tree line"))?;let mut parts=meta.split(' ');ensure(parts.next()==Some("100644")&&parts.next()==Some("blob"),"unexpected tree type")?;let oid=parts.next().ok_or_else(||bad("missing blob id"))?;ensure(parts.next().is_none()&&FIXTURE.iter().any(|(p,_,h)|p.strip_prefix("workspace/")==Some(path)&&*h==oid)&&got.insert(path),"unexpected Git blob")?;}ensure(got.len()==3,"incomplete tree")?;for (name,path) in [("git-source-read","workspace/src/lib.rs"),("git-manifest-read","workspace/Cargo.toml"),("git-lock-read","workspace/Cargo.lock")]{ensure(read_log(root,name)?==read_bound(&child(root,path)?,MAX_LOG)?,"Git blob readback differs")?;}ensure(read_log(root,"git-status")?.is_empty()&&read_log(root,"git-remote")?.is_empty(),"dirty or remote Git repo")?;Ok(())}
// Cargo 1.100 changed its private intermediate directory layout. Use the
// documented JSON artifact messages, never guess the intermediate path.
fn cargo_reported_file(root:&Path,value:&serde_json::Value,expected:&str)->io::Result<()> {
    let name=value.as_str().ok_or_else(||bad("missing Cargo source identity"))?;
    let p=Path::new(name);
    ensure(p.is_absolute()&&!p.components().any(|c|matches!(c,std::path::Component::ParentDir|std::path::Component::CurDir)),"unsafe Cargo source path")?;
    plain(p,false)?;
    ensure(fs::canonicalize(p)?==fs::canonicalize(child(root,expected)?)?,"Cargo source identity differs")
}
fn cargo_metadata_name(name:&str)->bool {
    let Some(stem)=name.strip_suffix(".rmeta") else{return false};
    stem=="libphase11b_fixture"||stem.strip_prefix("libphase11b_fixture-").map_or(false,|h|hex(h,16))
}
fn cargo_artifact(root:&Path,s:&str)->io::Result<(PathBuf,String)> {
    let mut artifact=None;
    let mut finished=false;
    for line in s.lines().map(str::trim).filter(|l|!l.is_empty()) {
        if !line.starts_with('{') {
            ensure(line.starts_with("Checking ")||line.starts_with("Finished "),"unexpected Cargo text output")?;
            continue;
        }
        ensure(!finished,"Cargo JSON after build-finished")?;
        let v:serde_json::Value=serde_json::from_str(line).map_err(|_|bad("invalid Cargo JSON message"))?;
        match v.get("reason").and_then(|r|r.as_str()) {
            Some("compiler-artifact")=>{
                ensure(artifact.is_none(),"duplicate Cargo artifact")?;
                ensure(v.get("fresh").and_then(|v|v.as_bool())==Some(false),"Cargo artifact is not from a fresh compile")?;
                ensure(v.get("package_id").and_then(|v|v.as_str()).map_or(false,|p|!p.is_empty())&&v.get("executable").map_or(false,|v|v.is_null()),"unexpected Cargo package or executable")?;
                cargo_reported_file(root,&v["manifest_path"],"workspace/Cargo.toml")?;
                let t=&v["target"];
                ensure(t["name"].as_str()==Some("phase11b_fixture")&&t["kind"]==serde_json::json!(["lib"])&&t["crate_types"]==serde_json::json!(["lib"])&&t["edition"].as_str()==Some("2021")&&v["features"]==serde_json::json!([])&&v["profile"]["test"].as_bool()==Some(false),"unexpected Cargo compilation target")?;
                cargo_reported_file(root,&t["src_path"],"workspace/src/lib.rs")?;
                let names=v["filenames"].as_array().ok_or_else(||bad("missing Cargo artifact filenames"))?;
                // This fixed dependency-free `cargo check --lib` must report
                // exactly one metadata artifact and no other artifact type.
                ensure(names.len()==1,"unexpected Cargo artifact count")?;
                let raw=names[0].as_str().ok_or_else(||bad("invalid Cargo artifact path"))?;
                let p=Path::new(raw);
                ensure(p.is_absolute()&&!p.components().any(|c|matches!(c,std::path::Component::ParentDir|std::path::Component::CurDir)),"unsafe Cargo artifact path")?;
                plain(&root.join("scratch"),true)?;
                let target=root.join("scratch/target");plain(&target,true)?;
                let base=fs::canonicalize(&target)?;
                plain(p,false)?;
                let actual=fs::canonicalize(p)?;
                let rel=actual.strip_prefix(&base).map_err(|_|bad("Cargo artifact outside approved target directory"))?;
                let rel=rel.to_str().ok_or_else(||bad("non-UTF8 Cargo artifact path"))?.replace('\\',"/");
                ensure(path_ok(&rel)&&rel.starts_with("x86_64-pc-windows-msvc/debug/")&&rel.rsplit('/').next().map_or(false,cargo_metadata_name),"unexpected Cargo metadata path")?;
                let verified=child(&target,&rel)?;
                ensure(fs::canonicalize(&verified)?==actual,"Cargo artifact path alias differs")?;
                let bytes=read_bound(&verified,MAX_LOG)?;
                ensure(!bytes.is_empty(),"empty compiler metadata")?;
                artifact=Some((verified,rel));
            }
            Some("build-finished")=>{
                ensure(artifact.is_some()&&v["success"].as_bool()==Some(true),"Cargo build-finished is not successful")?;
                finished=true;
            }
            _=>return Err(bad("unexpected Cargo JSON reason in fixed fixture")),
        }
    }
    ensure(finished,"missing Cargo build-finished")?;
    artifact.ok_or_else(||bad("missing compiler metadata artifact"))
}
fn retain_new(p:&Path,b:&[u8])->io::Result<()> {
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(p)?;
    f.write_all(b)?;f.sync_all()?;drop(f);
    ensure(read_bound(p,MAX_LOG)?.as_slice()==b,"retained artifact readback differs")
}
fn verify_cargo(root:&Path)->io::Result<()> {
    let log=read_log(root,"cargo-check")?;
    let s=std::str::from_utf8(&log).map_err(|_|bad("invalid Cargo JSON output encoding"))?;
    let (file,relative)=cargo_artifact(root,s)?;
    let bytes=read_bound(&file,MAX_LOG)?;
    ensure(!bytes.is_empty(),"empty compiler metadata")?;
    let audit=root.join("audit");plain(&audit,true)?;
    let digest=sha(&bytes);
    let record=serde_json::json!({"schema":1,"target_relative_path":relative,"bytes":bytes.len(),"sha256":digest.clone(),"cargo_log_sha256":sha(&log),"fresh":false});
    retain_new(&audit.join("cargo-artifact.rmeta"),&bytes)?;
    retain_new(&audit.join("cargo-artifact.json"),&serde_json::to_vec(&record).map_err(|_|bad("Cargo artifact record encoding"))?)?;
    ensure(read_bound(&file,MAX_LOG)?==bytes,"compiler metadata changed during retention")?;
    println!("phase11b_cargo_artifact_verified=1\nphase11b_cargo_artifact_sha256={digest}");
    Ok(())
}
struct ChildGuard(Child);impl Drop for ChildGuard{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
fn execute(root:&Path,run:&str)->io::Result<()> {let out=fs::OpenOptions::new().write(true).create_new(true).open(root.join("audit/broker.stdout.log"))?;let err=fs::OpenOptions::new().write(true).create_new(true).open(root.join("audit/broker.stderr.log"))?;let mut cmd=Command::new(child(root,"broker.exe")?);cmd.args(["--qualify"]).arg(root).arg(run).current_dir(root).env_clear().stdin(Stdio::null()).stdout(Stdio::from(out)).stderr(Stdio::from(err));for k in ["SystemRoot","WINDIR","LOCALAPPDATA","USERPROFILE","APPDATA","TEMP","TMP"]{if let Some(v)=std::env::var_os(k){cmd.env(k,v);}}let mut proc=ChildGuard(cmd.spawn()?);let clock=Instant::now();let status=loop{if let Some(s)=proc.0.try_wait()?{break s}ensure(clock.elapsed()<Duration::from_secs(600),"trusted broker deadline exceeded; job handles close on termination")?;thread::sleep(Duration::from_millis(25));};let out=read_bound(&child(root,"audit/broker.stdout.log")?,MAX_LOG)?;let s=String::from_utf8(out).map_err(|_|bad("invalid broker output"))?;print!("{s}");ensure(status.success(),"broker failed or inconclusive")?;ensure(read_bound(&child(root,"audit/broker.stderr.log")?,MAX_LOG)?.is_empty(),"unexpected broker stderr")?;native_ok(&s)?;let g=text_log(root,"guard")?;ensure(g.lines().filter(|l|*l=="guard_token=1,secret_absent=1,source_read=1,protected_denied=1,workspace_write=1").count()==1,"guard controls missing")?;verify_cargo(root).map_err(|e|io::Error::new(e.kind(),format!("Cargo artifact verification: {e}")))?;verify_git(root).map_err(|e|io::Error::new(e.kind(),format!("Git readback verification: {e}")))?;Ok(())}
fn owner_run()->io::Result<()> {ensure(cfg!(windows),"Windows only")?;let run=std::env::var("DAKZO_11B_RUN").map_err(|_|bad("missing run"))?;let approval=std::env::var("DAKZO_11B_PLAN_SHA256").map_err(|_|bad("missing owner approval"))?;ensure(nonce(&run)&&hex(&approval,64),"invalid run or approval")?;let root=std::env::temp_dir().join(format!("D11B-{run}")).join("fixture");plain(&root,true)?;plain(root.parent().ok_or_else(||bad("no parent"))?,true)?;let bytes=read_bound(&child(&root,"plan.json")?,1024*1024)?;ensure(sha(&bytes)==approval,"approval digest differs")?;let plan:Plan=serde_json::from_slice(&bytes).map_err(|_|bad("plan schema"))?;ensure(plan.run_id==run,"wrong run")?;plan.verify(&root)?;initial_layout(&root,&plan)?;let audit=root.join("audit");plain(&audit,true)?;let session=uuid::Uuid::new_v4().to_string();let scope=Scope{family:Family::Containment,run_id:run.clone(),generation:0,stop_generation:0,approval:Some(approval.clone())};let call=Call{action:Action::ContainmentWorkflow,run_id:run.clone(),generation:0,approval:Some(approval.clone())};let t=Instant::now();let mut gate=Gate::new(&session,Some(scope.clone()),Some(&audit),t);let pending=gate.begin(&call,&session,Some(0),true,Instant::now()).map_err(|_|bad("11A authorization rejected"))?;println!("phase11b_11a_intent_reserved=1");let result=execute(&root,&run).and_then(|_|plan.verify(&root)).and_then(|_|verify_tools_after(&root,&plan));gate.finish(pending,if result.is_ok(){Outcome::DispatchReturned}else{Outcome::DispatchRejectedOrUncertain})?;result?;let other=uuid::Uuid::new_v4().to_string();let mut reopen=Gate::new(&other,Some(scope),Some(&audit),Instant::now());ensure(reopen.begin(&call,&other,Some(0),true,Instant::now()).is_err(),"replay accepted")?;println!("phase11b_11a_restart_replay_denied=1\nphase11b_immutable_plan_files_verified=1\nphase11b_real_cargo_and_git_readback_verified=1\nphase11b_owner_workflow_verified=1");Ok(())}

mod tests {
use super::*;
fn sample()->Plan{let mut files:Vec<FilePin>=REQUIRED.iter().map(|s|FilePin{path:s.to_string(),bytes:1,sha256:if *s=="protected/canary.txt"{"2f0d0364ff695ce937855e0f5e4c05e346ea30e762bbc12827b88219fc6ef644".into()}else{"a".repeat(64)}}).collect();files.extend(FIXTURE.iter().map(|(p,h,_)|FilePin{path:p.to_string(),bytes:1,sha256:h.to_string()}));files.push(FilePin{path:"tools/rust/lib/rustlib/x86_64-pc-windows-msvc/lib/libstd-abc.rlib".into(),bytes:1,sha256:"b".repeat(64)});Plan{schema:1,run_id:uuid::Uuid::new_v4().simple().to_string(),accepted_11a_sha256:PARENT.into(),operations:ACTIONS.iter().map(|s|s.to_string()).collect(),files}}
fn action(name:&str)->String{let (exit,active,total,timeout,compiler)=if name=="timeout"{(0xDA110001u32,1,1,1,0)}else if name=="cargo-check"{(0,0,2,0,1)}else{(0,0,1,0,0)};format!("phase11b_action={name},limits=1,token=1,job=1,image=1,resumed=1,ended=1,exit={exit},empty=1,active_before_cleanup={active},total={total},limit_terminated=0,timeout={timeout},overflow=0,compiler_seen={compiler},observed_bad=0,output_saved=1")}
#[test]fn plan_pins_exact_parent_and_operations(){let mut p=sample();assert!(p.valid());p.operations.push("push".into());assert!(!p.valid());let mut p=sample();p.accepted_11a_sha256="0".repeat(64);assert!(!p.valid());}
#[test]fn plan_rejects_paths_and_unknown_tool(){for x in ["../outside","tools/git/bin/evil.exe","tools/rust/bin/a.dll:stream","workspace/build.rs","tools/rust/bin/../x.dll","workspace/.git/config"]{assert!(!file_ok(x),"{x}")}assert!(file_ok("tools/rust/bin/rustc.exe"));assert!(file_ok("tools/git/bin/libstdc++-6.dll"));}
#[test]fn plan_rejects_duplicate_and_changed_fixture(){let mut p=sample();p.files.push(p.files[0].clone());assert!(!p.valid());let mut p=sample();p.files.iter_mut().find(|f|f.path=="workspace/Cargo.toml").unwrap().sha256="a".repeat(64);assert!(!p.valid());}
#[test]fn plan_rejects_unapproved_schema_and_missing_binary(){let mut p=sample();p.schema=2;assert!(!p.valid());let mut p=sample();p.files.retain(|f|f.path!="broker.exe");assert!(!p.valid());}
#[test]fn action_requires_token_job_image_and_cleanup(){let s=action("git-init");assert!(action_ok(&s,"git-init"));for key in ["token","job","image","empty","limits","output_saved"]{assert!(!action_ok(&s.replace(&format!("{key}=1"),&format!("{key}=0")),"git-init"));}assert!(!action_ok(&s,"git-add"));}
#[test]fn filesystem_diagnostics_are_plan_bound(){assert_eq!(ACTIONS[3],"path-probe");assert_eq!(ACTIONS[4],"fs-rename");for name in ["path-probe","fs-rename"]{let s=action(name);assert!(action_ok(&s,name));assert!(!action_ok(&s,"git-init"));}let mut p=sample();p.operations.remove(3);assert!(!p.valid());}
#[test]fn compiler_observation_not_exit_alone(){let s=action("cargo-check");assert!(action_ok(&s,"cargo-check"));assert!(!action_ok(&s.replace("compiler_seen=1","compiler_seen=0"),"cargo-check"));assert!(!action_ok(&s.replace("total=2","total=1"),"cargo-check"));}
#[test]fn timeout_requires_real_termination_and_no_overflow(){let s=action("timeout");assert!(action_ok(&s,"timeout"));assert!(!action_ok(&s.replace("timeout=1","timeout=0"),"timeout"));assert!(!action_ok(&s.replace("overflow=0","overflow=1"),"timeout"));assert!(!action_ok(&format!("{s},empty=1"),"timeout"));}
#[test]fn network_controls_require_real_receiver_and_expected_outcome(){let s="network_case=loopback_ipv4_udp,before=0xDA040001,worker=0xDA040001,after=0xDA040001,receiver_before=1,receiver_clear=1,receiver_after=1,pass=1";assert!(net_ok(s,"loopback_ipv4_udp"));assert!(!net_ok(&s.replace("receiver_clear=1","receiver_clear=0"),"loopback_ipv4_udp"));assert!(!net_ok(&s.replace("ipv4_udp","ipv4_tcp"),"loopback_ipv4_tcp"));}
#[test]fn no_native_success_from_status_only(){assert!(native_ok("phase11b_native_pass=1\n").is_err());}
struct CargoFixture(PathBuf);
impl Drop for CargoFixture{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
impl CargoFixture{
    fn new()->Self{
        let p=std::env::temp_dir().join(format!("dakzo-11b-json-{}",uuid::Uuid::new_v4().simple()));
        fs::create_dir(&p).unwrap();
        for d in ["workspace/src","scratch/target","audit"]{fs::create_dir_all(p.join(d)).unwrap();}
        fs::write(p.join("workspace/Cargo.toml"),b"synthetic test manifest").unwrap();
        fs::write(p.join("workspace/src/lib.rs"),b"synthetic test source").unwrap();
        Self(p)
    }
    fn file(&self,rel:&str,bytes:&[u8])->PathBuf{
        let p=self.0.join("scratch/target").join(rel);fs::create_dir_all(p.parent().unwrap()).unwrap();fs::write(&p,bytes).unwrap();p
    }
    fn message(&self,p:&Path)->serde_json::Value{serde_json::json!({"reason":"compiler-artifact","package_id":"path+file:///fixture#0.1.0","manifest_path":self.0.join("workspace/Cargo.toml"),"target":{"name":"phase11b_fixture","kind":["lib"],"crate_types":["lib"],"src_path":self.0.join("workspace/src/lib.rs"),"edition":"2021"},"profile":{"test":false},"features":[],"filenames":[p],"executable":null,"fresh":false})}
    fn log(&self,v:&serde_json::Value)->String{format!("    Checking phase11b-fixture v0.1.0\n{v}\n{{\"reason\":\"build-finished\",\"success\":true}}\n    Finished `dev` profile\n")}
}
#[test]fn cargo_json_accepts_new_and_legacy_layouts(){
    let f=CargoFixture::new();
    for rel in ["x86_64-pc-windows-msvc/debug/deps/libphase11b_fixture-0123456789abcdef.rmeta","x86_64-pc-windows-msvc/debug/build/phase11b-fixture/0123456789abcdef/out/libphase11b_fixture.rmeta"]{
        let p=f.file(rel,b"metadata");let (got,path)=cargo_artifact(&f.0,&f.log(&f.message(&p))).unwrap();assert_eq!(path,rel);assert_eq!(fs::canonicalize(got).unwrap(),fs::canonicalize(p).unwrap());
    }
}
#[test]fn cargo_json_rejects_missing_stale_or_duplicate(){
    let f=CargoFixture::new();let p=f.file("x86_64-pc-windows-msvc/debug/build/phase11b-fixture/0123456789abcdef/out/libphase11b_fixture.rmeta",b"metadata");let v=f.message(&p);
    assert!(cargo_artifact(&f.0,"{\"reason\":\"build-finished\",\"success\":true}\n").is_err());
    let mut m=v.clone();m["fresh"]=serde_json::json!(true);assert!(cargo_artifact(&f.0,&f.log(&m)).is_err());
    assert!(cargo_artifact(&f.0,&format!("{v}\n{}",f.log(&v))).is_err());
    assert!(cargo_artifact(&f.0,&f.log(&v).replace("\"success\":true","\"success\":false")).is_err());
    fs::remove_file(p).unwrap();assert!(cargo_artifact(&f.0,&f.log(&v)).is_err());
}
#[test]fn cargo_json_rejects_wrong_scope(){
    let f=CargoFixture::new();let p=f.file("x86_64-pc-windows-msvc/debug/build/phase11b-fixture/0123456789abcdef/out/libphase11b_fixture.rmeta",b"metadata");let v=f.message(&p);
    let mut m=v.clone();m["manifest_path"]=serde_json::json!(f.0.join("workspace/src/lib.rs"));assert!(cargo_artifact(&f.0,&f.log(&m)).is_err());
    let mut m=v.clone();m["target"]["name"]=serde_json::json!("wrong");assert!(cargo_artifact(&f.0,&f.log(&m)).is_err());
    let outside=f.0.join("libphase11b_fixture.rmeta");fs::write(&outside,b"metadata").unwrap();assert!(cargo_artifact(&f.0,&f.log(&f.message(&outside))).is_err());
    let mut m=v.clone();m["filenames"]=serde_json::json!([p,p]);assert!(cargo_artifact(&f.0,&f.log(&m)).is_err());
}
#[test]fn cargo_artifact_copy_is_bounded_and_durable(){
    let f=CargoFixture::new();let rel="x86_64-pc-windows-msvc/debug/build/phase11b-fixture/0123456789abcdef/out/libphase11b_fixture.rmeta";let p=f.file(rel,b"");let v=f.message(&p);
    assert!(cargo_artifact(&f.0,&f.log(&v)).is_err());fs::write(&p,vec![0;MAX_LOG as usize+1]).unwrap();assert!(cargo_artifact(&f.0,&f.log(&v)).is_err());
    fs::write(&p,b"test metadata").unwrap();let log=f.log(&v);fs::write(f.0.join("audit/cargo-check.log"),log.as_bytes()).unwrap();verify_cargo(&f.0).unwrap();
    assert_eq!(fs::read(f.0.join("audit/cargo-artifact.rmeta")).unwrap().as_slice(),b"test metadata");let r:serde_json::Value=serde_json::from_slice(&fs::read(f.0.join("audit/cargo-artifact.json")).unwrap()).unwrap();assert_eq!(r["sha256"],serde_json::json!(sha(b"test metadata")));assert_eq!(r["cargo_log_sha256"],serde_json::json!(sha(log.as_bytes())));assert_eq!(r["target_relative_path"],serde_json::json!(rel));assert!(verify_cargo(&f.0).is_err());
}
#[test]#[ignore = "owner-authorized fixed Windows containment workflow only"]fn owner_contained_coding_workflow(){owner_run().expect("bounded containment workflow failed or inconclusive");}
}
