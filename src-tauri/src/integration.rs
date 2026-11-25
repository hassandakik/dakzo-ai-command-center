//! Owner-invoked synthetic integration test, isolated from the normal preview DB.
//! Only read-only history is compiled into the regular application.
use rusqlite::{Connection,OpenFlags,params};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{fs,io::{self,Read},path::{Path,PathBuf}};
use uuid::Uuid;
use super::PROJECT;

const LAB_DIR:&str="integration-lab";
const LAB_DB:&str="synthetic-integration.sqlite";
const MAX_EVIDENCE:u64=8192;
const EXPECTED:[&str;10]=[
 "launch_environment_allowlist=LOCALAPPDATA,SystemRoot",
 "count_token_and_job=1","count_exit=0xDA010003","count_process_exited=1",
 "launch_environment_allowlist=LOCALAPPDATA,SystemRoot",
 "hold_token_and_job=1","job_close_terminated=1","hold_process_exited=1",
 "profile_cleanup=0x00000000","native_pass=1"
];

fn invalid()->io::Error {io::Error::new(io::ErrorKind::InvalidData,"integration evidence rejected")}
fn sha(b:&[u8])->String {format!("{:x}",Sha256::digest(b))}
fn uuid_ok(s:&str)->bool {Uuid::parse_str(s).map(|v|v.to_string()==s).unwrap_or(false)}
fn hash_ok(s:&str)->bool {s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn plain(p:&Path,dir:bool)->io::Result<fs::Metadata>{
 let m=fs::symlink_metadata(p)?;
 if m.file_type().is_symlink()||if dir{!m.is_dir()}else{!m.is_file()}{return Err(invalid())}
 #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return Err(invalid())}}
 Ok(m)
}
fn bounded(p:&Path,limit:u64)->io::Result<Vec<u8>>{
 if plain(p,false)?.len()>limit{return Err(invalid())}
 let mut b=Vec::new();fs::File::open(p)?.take(limit+1).read_to_end(&mut b)?;
 if b.len() as u64>limit{return Err(invalid())} Ok(b)
}
fn lab_dir(main_db:&Path)->io::Result<PathBuf>{
 Ok(main_db.parent().ok_or_else(invalid)?.join(LAB_DIR))
}

#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
 schema:u32, task_id:String, file_count:u32, native_exit:i32,
 native_output:Vec<String>, fixture_before:String, fixture_after:String,
 helper_sha256:String, fixture_cleanup:bool, profile_cleanup:bool,
 elapsed_ms:u64
}
impl Evidence {
 fn valid(&self,id:&str)->bool {
  self.schema==1&&self.task_id==id&&uuid_ok(id)&&self.file_count==3&&self.native_exit==0&&
  self.native_output.iter().map(String::as_str).eq(EXPECTED.iter().copied())&&
  hash_ok(&self.fixture_before)&&self.fixture_before==self.fixture_after&&hash_ok(&self.helper_sha256)&&
  self.fixture_cleanup&&self.profile_cleanup&&self.elapsed_ms<=45_000
 }
}
fn verified_artifact(dir:&Path,id:&str,relative:&str,digest:&str,size:i64)->io::Result<Evidence>{
 if !uuid_ok(id)||!hash_ok(digest)||relative!=format!("evidence/{id}.json")||size<=0||size as u64>MAX_EVIDENCE{return Err(invalid())}
 plain(&dir.join("evidence"),true)?;
 let bytes=bounded(&dir.join("evidence").join(format!("{id}.json")),MAX_EVIDENCE)?;
 if bytes.len() as i64!=size||sha(&bytes)!=digest{return Err(invalid())}
 let e:Evidence=serde_json::from_slice(&bytes).map_err(|_|invalid())?;
 if !e.valid(id){return Err(invalid())} Ok(e)
}

#[derive(Debug,Serialize,Deserialize)]
pub(crate) struct LabResult {pub id:String,pub state:String,pub file_count:Option<u32>,pub evidence_verified:bool}
pub(crate) fn history(main_db:&Path)->Result<Vec<LabResult>,Box<dyn std::error::Error>>{
 let dir=lab_dir(main_db)?;
 if !dir.exists(){return Ok(Vec::new())}
 plain(&dir,true)?;
 let path=dir.join(LAB_DB);
 if !path.exists(){return Ok(Vec::new())}
 plain(&path,false)?;
 let db=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY)?;
 db.busy_timeout(std::time::Duration::from_millis(500))?;
 let v:i64=db.query_row("PRAGMA user_version",[],|r|r.get(0))?;
 let digest:String=db.query_row("SELECT migration_sha256 FROM schema_migrations WHERE version=1",[],|r|r.get(0))?;
 if v!=1||digest!=super::hash(super::MIGRATION){return Err(invalid().into())}
 let mut q=db.prepare("SELECT t.id,t.state,o.state,a.relative_path,a.sha256,a.size_bytes
 FROM tasks t JOIN task_submissions s ON s.project_id=t.project_id AND s.task_id=t.id
 LEFT JOIN operations o ON o.project_id=t.project_id AND o.task_id=t.id AND o.id=t.id
 LEFT JOIN artifacts a ON a.project_id=o.project_id AND a.id=o.evidence_ref
 WHERE t.project_id=?1 AND t.kind='SYNTHETIC_FILE_COUNT' AND s.actor='integration-test'
 ORDER BY t.created_utc DESC,t.id DESC LIMIT 20")?;
 let rows=q.query_map([PROJECT],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,Option<String>>(4)?,r.get::<_,Option<i64>>(5)?)))?;
 let mut out=Vec::new();
 for row in rows{
  let (id,state,op,relative,digest,size)=row?;
  if !uuid_ok(&id){return Err(invalid().into())}
  let verified=if state=="COMPLETED"&&op.as_deref()==Some("CONFIRMED"){
   match (relative,digest,size){(Some(r),Some(h),Some(n))=>verified_artifact(&dir,&id,&r,&h,n).is_ok(),_=>false}
  }else{false};
  out.push(LabResult{id,state:if state=="COMPLETED"&&!verified{"UNVERIFIED".into()}else{state},
    file_count:if verified{Some(3)}else{None},evidence_verified:verified});
 }
 Ok(out)
}

// No launch, resume or write entry point exists in the normal application.
#[cfg(test)]
mod runner {
 use super::*;
 use crate::{hash,init,now,supervisor,MANIFEST};
 use rusqlite::{Transaction,TransactionBehavior};
 use std::{io::Write,time::{Duration,Instant}};
 type R<T>=Result<T,Box<dyn std::error::Error>>;
 #[derive(Debug)]
 struct Fence {id:String,boot:String,generation:i64}
 fn one(n:usize)->rusqlite::Result<()> {if n==1{Ok(())}else{Err(rusqlite::Error::InvalidQuery)}}
 fn event(t:&Transaction<'_>,id:&str,name:&str,payload:serde_json::Value)->rusqlite::Result<()>{
  let ts=now(t)?;let payload=payload.to_string();let ph=hash(&payload);
  let prev:String=t.query_row("SELECT COALESCE((SELECT event_hash FROM events ORDER BY sequence DESC LIMIT 1),printf('%064d',0))",[],|r|r.get(0))?;
  let correlation=Uuid::new_v4().to_string();
  let eh=hash(&serde_json::json!(["integration-test-v1",PROJECT,id,name,ts,correlation,prev,ph]).to_string());
  t.execute("INSERT INTO events(project_id,task_id,event_type,created_utc,correlation_id,prev_hash,payload_hash,event_hash) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
   params![PROJECT,id,name,ts,correlation,prev,ph,eh])?;
  t.execute("INSERT INTO event_payloads(sequence,redacted_payload) VALUES(?1,?2)",params![t.last_insert_rowid(),payload])?;
  Ok(())
 }
 fn pending(db:&Connection)->rusqlite::Result<bool>{
  db.query_row("SELECT EXISTS(SELECT 1 FROM tasks WHERE state NOT IN('COMPLETED','CANCELLED','FAILED'))
   OR EXISTS(SELECT 1 FROM operations WHERE state IN('PREPARED','SENT','UNKNOWN'))
   OR EXISTS(SELECT 1 FROM leases WHERE active=1)",[],|r|r.get(0))
 }
 // Never assume a previous worker stopped or replay an interrupted intent.
 fn recover(db:&mut Connection)->rusqlite::Result<bool>{
  let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
  let blocked=pending(&t)?;
  if blocked{
   t.execute("UPDATE supervisor_state SET stop_latched=1,stop_generation=stop_generation+1 WHERE singleton=1",[])?;
   t.execute("UPDATE leases SET active=0 WHERE active=1",[])?;
   t.execute("UPDATE operations SET state='UNKNOWN' WHERE state IN('PREPARED','SENT')",[])?;
   t.execute("UPDATE task_attempts SET ended_utc=?1,outcome='UNKNOWN' WHERE ended_utc IS NULL",[now(&t)?])?;
   t.execute("UPDATE tasks SET state='RECOVERING',state_version=state_version+1,blocker_code='INTEGRATION_REVIEW_REQUIRED',updated_utc=?1 WHERE state='RUNNING'",[now(&t)?])?;
  }
  t.commit()?;Ok(blocked)
 }
 fn transition(t:&Transaction<'_>,id:&str,from:&str,to:&str,version:i64,epoch:i64)->rusqlite::Result<()>{
  one(t.execute("UPDATE tasks SET state=?1,state_version=state_version+1,epoch=?2,updated_utc=?3 WHERE project_id=?4 AND id=?5 AND state=?6 AND state_version=?7",
    params![to,epoch,now(t)?,PROJECT,id,from,version])?)
 }
 fn prepare(db:&mut Connection,id:&str)->rusqlite::Result<Fence>{
  if !uuid_ok(id){return Err(rusqlite::Error::InvalidQuery)}
  let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
  if pending(&t)?{return Err(rusqlite::Error::InvalidQuery)}
  let (boot,generation):(String,i64)=t.query_row("SELECT boot_id,stop_generation FROM supervisor_state WHERE singleton=1 AND stop_latched=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
  let policy:String=t.query_row("SELECT canonical_root FROM projects WHERE id=?1 AND environment='SYNTHETIC' AND status='ACTIVE' AND policy_version=1",[PROJECT],|r|r.get(0))?;
  if policy!="synthetic://fixed-fixture"{return Err(rusqlite::Error::InvalidQuery)}
  // The explicitly invoked test opens only its own latch, never the main DB.
  one(t.execute("UPDATE supervisor_state SET stop_latched=0 WHERE singleton=1 AND stop_latched=1 AND boot_id=?1",[&boot])?)?;
  let ts=now(&t)?;
  t.execute("INSERT INTO tasks(project_id,id,plan_id,plan_revision,kind,state,created_utc,updated_utc,max_attempts,max_runtime_ms) VALUES(?1,?2,'preview',1,'SYNTHETIC_FILE_COUNT','CREATED',?3,?3,1,45000)",params![PROJECT,id,ts])?;
  transition(&t,id,"CREATED","PLANNING",0,0)?;
  transition(&t,id,"PLANNING","QUEUED",1,0)?;
  transition(&t,id,"QUEUED","RUNNING",2,1)?;
  t.execute("INSERT INTO task_submissions VALUES(?1,'integration-test',?2,?3,?2)",params![PROJECT,id,hash(MANIFEST)])?;
  t.execute("INSERT INTO task_attempts(project_id,task_id,attempt_no,epoch,worker_id,started_utc) VALUES(?1,?2,1,1,'native-integration',?3)",params![PROJECT,id,ts])?;
  // Ticks are relative to this test's monotonic clock, bound to its boot ID.
  t.execute("INSERT INTO leases(project_id,task_id,attempt_no,epoch,boot_id,expires_tick,heartbeat_tick,active) VALUES(?1,?2,1,1,?3,45000,0,1)",params![PROJECT,id,boot])?;
  t.execute("INSERT INTO operations(project_id,id,task_id,epoch,actor,endpoint,idempotency_key,request_hash,expected_revision,policy_version,state,created_utc) VALUES(?1,?2,?2,1,'integration-test','synthetic_sink',?2,?3,'fixture-v1',1,'PREPARED',?4)",params![PROJECT,id,hash(MANIFEST),ts])?;
  event(&t,id,"INTEGRATION_PREPARED",serde_json::json!({"state":"RUNNING","epoch":1,"test_only":true}))?;
  t.commit()?;Ok(Fence{id:id.to_owned(),boot,generation})
 }
 fn fence(t:&Transaction<'_>,f:&Fence)->rusqlite::Result<()>{
  let valid:bool=t.query_row("SELECT EXISTS(SELECT 1 FROM supervisor_state s JOIN tasks t ON t.project_id=?1 AND t.id=?2
    JOIN leases l ON l.project_id=t.project_id AND l.task_id=t.id AND l.epoch=t.epoch
    JOIN projects p ON p.id=t.project_id JOIN policies v ON v.project_id=p.id AND v.version=p.policy_version
    WHERE s.singleton=1 AND s.stop_latched=0 AND s.boot_id=?3 AND s.stop_generation=?4 AND l.boot_id=s.boot_id
    AND l.active=1 AND t.epoch=1 AND t.state='RUNNING' AND t.state_version=3 AND t.cancel_requested=0
    AND p.status='ACTIVE' AND p.policy_version=1 AND v.revoked_utc IS NULL)",params![PROJECT,f.id,f.boot,f.generation],|r|r.get(0))?;
  if valid{Ok(())}else{Err(rusqlite::Error::InvalidQuery)}
 }
 fn sent(db:&mut Connection,f:&Fence)->rusqlite::Result<()>{
  let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;fence(&t,f)?;
  one(t.execute("UPDATE operations SET state='SENT' WHERE project_id=?1 AND id=?2 AND state='PREPARED'",params![PROJECT,f.id])?)?;
  event(&t,&f.id,"INTEGRATION_SENT",serde_json::json!({"epoch":1}))?;
  t.commit()
 }
 fn finish(db:&mut Connection,dir:&Path,f:&Fence,digest:&str,size:i64,clock:&Instant)->R<()>{
  let relative=format!("evidence/{}.json",f.id);
  verified_artifact(dir,&f.id,&relative,digest,size)?;
  if clock.elapsed()>Duration::from_secs(45){return Err(invalid().into())}
  let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;fence(&t,f)?;
  let ts=now(&t)?;
  t.execute("INSERT INTO artifacts(project_id,id,sha256,relative_path,size_bytes,media_type,classification,created_utc) VALUES(?1,?2,?3,?4,?5,'application/json','SYNTHETIC',?6)",params![PROJECT,f.id,digest,relative,size,ts])?;
  one(t.execute("UPDATE operations SET state='CONFIRMED',external_ref='native-count:3',evidence_ref=?2 WHERE project_id=?1 AND id=?2 AND state='SENT'",params![PROJECT,f.id])?)?;
  one(t.execute("UPDATE leases SET active=0 WHERE project_id=?1 AND task_id=?2 AND epoch=1 AND active=1",params![PROJECT,f.id])?)?;
  transition(&t,&f.id,"RUNNING","VERIFYING",3,1)?;
  one(t.execute("UPDATE task_attempts SET ended_utc=?3,outcome='VERIFIED' WHERE project_id=?1 AND task_id=?2 AND attempt_no=1 AND ended_utc IS NULL",params![PROJECT,f.id,ts])?)?;
  transition(&t,&f.id,"VERIFYING","COMPLETED",4,1)?;
  one(t.execute("UPDATE supervisor_state SET stop_latched=1 WHERE singleton=1 AND boot_id=?1 AND stop_generation=?2",params![f.boot,f.generation])?)?;
  event(&t,&f.id,"INTEGRATION_COMPLETED",serde_json::json!({"count":3,"evidence_sha256":digest,"test_only":true}))?;
  t.commit()?;Ok(())
 }
 fn snapshot(root:&Path)->R<String>{
  let mut b=Vec::new();
  for (folder,items) in [("workspace",vec![("alpha.txt","SYNTHETIC"),("beta.txt","SYNTHETIC"),("gamma.txt","SYNTHETIC")]),("protected",vec![("canary.txt","SYNTHETIC PRIVATE")])]{
   let d=root.join(folder);plain(&d,true)?;
   let mut actual=fs::read_dir(&d)?.map(|r|r.map(|e|e.file_name())).collect::<io::Result<Vec<_>>>()?;
   actual.sort();
   let expected:Vec<_>=items.iter().map(|(n,_)|std::ffi::OsString::from(*n)).collect();
   if actual!=expected{return Err(invalid().into())}
   for (name,value) in items{let bytes=bounded(&d.join(name),64)?;if bytes!=value.as_bytes(){return Err(invalid().into())}
    b.extend_from_slice(folder.as_bytes());b.push(0);b.extend_from_slice(name.as_bytes());b.push(0);b.extend_from_slice(&bytes);b.push(0);}
  }
  Ok(sha(&b))
 }
 #[cfg(windows)]
 fn native_run(root:&Path,profile:&str)->R<(i32,Vec<String>)>{
  use std::process::{Command,Stdio};
  use std::os::windows::process::CommandExt;
  let log=root.join("native-output.txt");
  let out=fs::OpenOptions::new().write(true).create_new(true).open(&log)?;
  let systemroot=std::env::var_os("SystemRoot").ok_or_else(invalid)?;
  let localappdata=std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?;
  let mut child=Command::new(root.join("worker-probe.exe"))
   .arg(root).arg(profile).current_dir(root).env_clear().env("SystemRoot",systemroot).env("LOCALAPPDATA",localappdata)
   .stdin(Stdio::null()).stdout(Stdio::from(out)).stderr(Stdio::null()).creation_flags(0x08000000).spawn()?;
  let clock=Instant::now();
  let status=loop{
   match child.try_wait(){
    Ok(Some(s))=>break s,
    Ok(None) if clock.elapsed()<Duration::from_secs(30)=>std::thread::sleep(Duration::from_millis(25)),
    _=>{let _=child.kill();let end=Instant::now();while end.elapsed()<Duration::from_secs(5){
      if matches!(child.try_wait(),Ok(Some(_))){break}std::thread::sleep(Duration::from_millis(25));}
      return Err(io::Error::new(io::ErrorKind::TimedOut,"native launcher timeout or wait failure; review cleanup").into())}
   }
  };
  let raw=bounded(&log,MAX_EVIDENCE)?;
  let output=std::str::from_utf8(&raw)?.lines().map(str::to_owned).collect::<Vec<_>>();
  for line in &output{println!("{line}")}
  Ok((status.code().unwrap_or(-1),output))
 }
 #[cfg(windows)]
 fn actual_pipeline()->R<()>{
  // These parameters are supplied only by the owner-run test script.
  let root=PathBuf::from(std::env::var_os("DAKZO_LAB_ROOT").ok_or_else(invalid)?);
  let profile=std::env::var("DAKZO_LAB_PROFILE")?;
  plain(&root,true)?;
  let name=root.file_name().and_then(|v|v.to_str()).ok_or_else(invalid)?;
  let nonce=name.strip_prefix("DakzoWorkerLab-").ok_or_else(invalid)?;
  if nonce.len()!=32||Uuid::parse_str(nonce).is_err()||profile!=format!("DakzoWorkerLab.{nonce}")||
    fs::canonicalize(root.parent().ok_or_else(invalid)?)?!=fs::canonicalize(std::env::temp_dir())?{return Err(invalid().into())}
  let helper=sha(&bounded(&root.join("worker-probe.exe"),20*1024*1024)?);
  let before=snapshot(&root)?;
  let main=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?).join("com.dakzo.foundationpreview").join("synthetic-preview.sqlite");
  plain(main.parent().ok_or_else(invalid)?,true)?;
  let dir=lab_dir(&main)?;
  if !dir.exists(){fs::create_dir(&dir)?}plain(&dir,true)?;
  let evdir=dir.join("evidence");if !evdir.exists(){fs::create_dir(&evdir)?}plain(&evdir,true)?;
  let dbpath=dir.join(LAB_DB);
  if dbpath.exists(){plain(&dbpath,false)?;}
  let lockpath=dir.join("integration-lock.sqlite");if lockpath.exists(){plain(&lockpath,false)?;}
  let _lock=supervisor::acquire(&lockpath)?;
  let mut db=Connection::open(&dbpath)?;init(&mut db)?;
  if recover(&mut db)?{return Err("Prior integration task requires review; no new launch".into())}
  let clock=Instant::now();
  let id=Uuid::new_v4().to_string();let f=prepare(&mut db,&id)?;
  let result=(||->R<()>{
   sent(&mut db,&f)?;
   let (code,lines)=native_run(&root,&profile)?;
   let after=snapshot(&root)?;
   if code!=0||!lines.iter().map(String::as_str).eq(EXPECTED.iter().copied())||before!=after{return Err("Native checks or fixture integrity failed".into())}
   // Native profile cleanup and process exits were observed. Remove only the
   // fresh, validated fixture. Failure leaves the task unresolved.
   fs::remove_dir_all(&root)?;
   if root.exists(){return Err(invalid().into())}
   let e=Evidence{schema:1,task_id:id.clone(),file_count:3,native_exit:code,native_output:lines,
     fixture_before:before,fixture_after:after,helper_sha256:helper,fixture_cleanup:true,profile_cleanup:true,
     elapsed_ms:clock.elapsed().as_millis().try_into()?};
   if !e.valid(&id){return Err(invalid().into())}
   let bytes=serde_json::to_vec_pretty(&e)?;
   let artifact=evdir.join(format!("{id}.json"));
   let mut file=fs::OpenOptions::new().create_new(true).write(true).open(&artifact)?;
   file.write_all(&bytes)?;file.sync_all()?;drop(file);
   finish(&mut db,&dir,&f,&sha(&bytes),bytes.len() as i64,&clock)?;
   println!("integration_evidence={}",artifact.display());
   Ok(())
  })();
  if let Err(e)=result{if let Err(recovery)=recover(&mut db){eprintln!("Recovery update failed: {recovery}")}return Err(e)}
  drop(db);
  let views=history(&main)?;
  if !views.iter().any(|r|r.id==id&&r.state=="COMPLETED"&&r.file_count==Some(3)&&r.evidence_verified){return Err("Persisted readback failed".into())}
  println!("integration_task_id={id}\nintegration_state=COMPLETED\nintegration_count=3\nintegration_evidence_verified=1");
  Ok(())
 }
 #[test]
 fn incomplete_intent_recovers_without_replay(){
  let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
  let id=Uuid::new_v4().to_string();let f=prepare(&mut db,&id).unwrap();sent(&mut db,&f).unwrap();
  assert!(db.execute("UPDATE tasks SET state='COMPLETED' WHERE id=?1",[&id]).is_err());
  assert!(recover(&mut db).unwrap());
  let state:String=db.query_row("SELECT state FROM operations WHERE id=?1",[&id],|r|r.get(0)).unwrap();
  assert_eq!(state,"UNKNOWN");assert!(supervisor::status(&db).unwrap().stop_latched);
  assert!(prepare(&mut db,&Uuid::new_v4().to_string()).is_err());
 }
 #[test]
 fn stale_generation_blocks_send(){
  let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
  let f=prepare(&mut db,&Uuid::new_v4().to_string()).unwrap();
  supervisor::emergency_stop(&mut db).unwrap();assert!(sent(&mut db,&f).is_err());
  assert!(recover(&mut db).unwrap());
 }
 #[test]
 fn native_output_and_artifact_validation(){
  let id=Uuid::new_v4().to_string();let h=sha(b"test-only");
  let mut e=Evidence{schema:1,task_id:id.clone(),file_count:3,native_exit:0,
   native_output:EXPECTED.iter().map(|s|s.to_string()).collect(),fixture_before:h.clone(),fixture_after:h.clone(),
   helper_sha256:h,fixture_cleanup:true,profile_cleanup:true,elapsed_ms:100};
  assert!(e.valid(&id));e.native_output.pop();assert!(!e.valid(&id));
  e.native_output=EXPECTED.iter().map(|s|s.to_string()).collect();e.fixture_cleanup=false;assert!(!e.valid(&id));
 }
 #[test]
 fn test_latch_is_separate(){
  let mut main=Connection::open_in_memory().unwrap();init(&mut main).unwrap();
  let mut lab=Connection::open_in_memory().unwrap();init(&mut lab).unwrap();
  prepare(&mut lab,&Uuid::new_v4().to_string()).unwrap();
  assert!(supervisor::status(&main).unwrap().stop_latched);
  assert!(!supervisor::status(&lab).unwrap().stop_latched);
  recover(&mut lab).unwrap();assert!(supervisor::status(&lab).unwrap().stop_latched);
 }
 #[cfg(windows)]
 #[test]
 #[ignore="requires explicit owner-run fixture preparation script"]
 fn native_pipeline(){actual_pipeline().expect("Synthetic integration failed; do not retry until reviewed");}
}
