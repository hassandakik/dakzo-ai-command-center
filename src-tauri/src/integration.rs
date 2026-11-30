//! Owner-invoked synthetic integration test, isolated from the normal preview DB.
//! Only read-only history is compiled into the regular application.
use rusqlite::{Connection,OpenFlags};
#[cfg(test)]
use rusqlite::params;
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
pub(crate) fn sha(b:&[u8])->String {format!("{:x}",Sha256::digest(b))}
fn uuid_ok(s:&str)->bool {Uuid::parse_str(s).map(|v|v.to_string()==s).unwrap_or(false)}
pub(crate) fn hash_ok(s:&str)->bool {s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
pub(crate) fn plain(p:&Path,dir:bool)->io::Result<fs::Metadata>{
 let m=fs::symlink_metadata(p)?;
 if m.file_type().is_symlink()||if dir{!m.is_dir()}else{!m.is_file()}{return Err(invalid())}
 #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return Err(invalid())}}
 Ok(m)
}
pub(crate) fn bounded(p:&Path,limit:u64)->io::Result<Vec<u8>>{
 if plain(p,false)?.len()>limit{return Err(invalid())}
 let mut b=Vec::new();fs::File::open(p)?.take(limit+1).read_to_end(&mut b)?;
 if b.len() as u64>limit{return Err(invalid())} Ok(b)
}
pub(crate) fn snapshot(root:&Path)->Result<String,Box<dyn std::error::Error>>{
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

 // Phase 6C: validate fixed stop-lab reports independently of Windows spawning.
 fn number_line(line:&str,prefix:&str)->Option<u64>{
  let s=line.strip_prefix(prefix)?;
  if s.is_empty()||!s.bytes().all(|b|b.is_ascii_digit())||(s.len()>1&&s.starts_with('0')){return None}
  s.parse().ok()
 }
 // Require the designated exit code and independently checked zero active
 // processes and empty PID list. Record lifetime process count without
 // mistaking it for a concurrent process cap.
 fn termination_valid(lines:&[String],exit:&str)->bool{
  lines.len()==5&&lines[0]==exit&&number_line(&lines[1],"termination_job_total=").is_some_and(|n|n>=1&&n<=u32::MAX as u64)&&
  lines[2]=="termination_job_active=0"&&lines[3]=="termination_job_assigned=0"&&lines[4]=="termination_job_listed=0"
 }
 fn watchdog_valid(lines:&[String])->bool{
  lines.len()==16&&termination_valid(&lines[0..5],"termination_exit_code=0xDA030001")&&
  number_line(&lines[5],"watchdog_cpu_user_100ns=").is_some_and(|n|(10_000_000..=15_000_000).contains(&n))&&
  lines[6]=="watchdog_cpu_pass=1"&&termination_valid(&lines[7..12],"termination_exit_code=0xDA030002")&&
  number_line(&lines[12],"watchdog_wall_elapsed_ms=").is_some_and(|n|(1000..=2000).contains(&n))&&
  lines[13]=="watchdog_wall_pass=1"&&lines[14]=="profile_cleanup=0x00000000"&&lines[15]=="stop_lab_pass=1"
 }
 fn control_valid(lines:&[String],disconnect:bool)->bool{
  let reason=if disconnect{"control_disconnect_received=1"}else{"control_stop_received=1"};
  let exit=if disconnect{"termination_exit_code=0xDA030004"}else{"termination_exit_code=0xDA030003"};
  lines.len()==11&&lines[0]=="control_worker_alive=1"&&termination_valid(&lines[1..6],exit)&&
  lines[6..].iter().map(String::as_str).eq([reason,"control_worker_exited=1","control_job_empty=1","profile_cleanup=0x00000000","stop_lab_pass=1"])
 }
 fn stop_state(db:&Connection,id:&str,generation:i64)->rusqlite::Result<()>{
  let s=supervisor::status(db)?;
  let row:(String,String,i64,String,i64)=db.query_row("SELECT t.state,o.state,l.active,a.outcome,t.state_version
     FROM tasks t JOIN operations o ON o.project_id=t.project_id AND o.task_id=t.id
     JOIN leases l ON l.project_id=t.project_id AND l.task_id=t.id
     JOIN task_attempts a ON a.project_id=t.project_id AND a.task_id=t.id
     WHERE t.project_id=?1 AND t.id=?2",params![PROJECT,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
  let task_count:i64=db.query_row("SELECT count(*) FROM tasks",[],|r|r.get(0))?;
  let stop_events:i64=db.query_row("SELECT count(*) FROM events WHERE event_type='EMERGENCY_STOP'",[],|r|r.get(0))?;
  if !s.stop_latched||s.dispatch_allowed||s.stop_generation!=generation||s.active_leases!=0||
      s.unresolved_operations!=1||row.0!="RECOVERING"||row.1!="UNKNOWN"||row.2!=0||row.3!="UNKNOWN"||row.4!=4||
      task_count!=1||stop_events!=1{return Err(rusqlite::Error::InvalidQuery)}
  Ok(())
 }
 #[test]fn stop_lab_rejects_forged_or_out_of_range_watchdog_output(){
  let mut lines=["termination_exit_code=0xDA030001","termination_job_total=1","termination_job_active=0","termination_job_assigned=0","termination_job_listed=0",
   "watchdog_cpu_user_100ns=11000000","watchdog_cpu_pass=1",
   "termination_exit_code=0xDA030002","termination_job_total=1","termination_job_active=0","termination_job_assigned=0","termination_job_listed=0",
   "watchdog_wall_elapsed_ms=1015","watchdog_wall_pass=1","profile_cleanup=0x00000000","stop_lab_pass=1"].map(str::to_owned).to_vec();
  assert!(watchdog_valid(&lines));
  lines[1]="termination_job_total=2".into();assert!(watchdog_valid(&lines)); // lifetime is not concurrency
  lines[1]="termination_job_total=0".into();assert!(!watchdog_valid(&lines));
  lines[1]="termination_job_total=1".into();lines[2]="termination_job_active=1".into();assert!(!watchdog_valid(&lines));
  lines[2]="termination_job_active=0".into();lines[4]="termination_job_listed=1".into();assert!(!watchdog_valid(&lines));
  lines[4]="termination_job_listed=0".into();lines[5]="watchdog_cpu_user_100ns=30000000".into();assert!(!watchdog_valid(&lines));
  lines[5]="watchdog_cpu_user_100ns=11000000".into();lines[12]="watchdog_wall_elapsed_ms=2001".into();assert!(!watchdog_valid(&lines));
  lines[12]="watchdog_wall_elapsed_ms=1015".into();lines.push("stop_lab_pass=1".into());assert!(!watchdog_valid(&lines));
 }
 #[test]fn stop_lab_requires_exact_reason_and_process_confirmation(){
  let mut lines=["control_worker_alive=1","termination_exit_code=0xDA030003","termination_job_total=1","termination_job_active=0","termination_job_assigned=0","termination_job_listed=0",
   "control_stop_received=1","control_worker_exited=1","control_job_empty=1","profile_cleanup=0x00000000","stop_lab_pass=1"].map(str::to_owned).to_vec();
  assert!(control_valid(&lines,false));assert!(!control_valid(&lines,true));
  lines[6]="control_disconnect_received=1".into();assert!(!control_valid(&lines,true));
  lines[1]="termination_exit_code=0xDA030004".into();assert!(control_valid(&lines,true));
  lines[4]="termination_job_assigned=1".into();assert!(!control_valid(&lines,true));
  lines[4]="termination_job_assigned=0".into();lines[8]="control_job_empty=0".into();assert!(!control_valid(&lines,true));
 }
 #[test]fn stop_lab_rejects_new_and_stale_work_after_stop(){
  let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
  let id=Uuid::new_v4().to_string();let f=prepare(&mut db,&id).unwrap();sent(&mut db,&f).unwrap();
  let generation=supervisor::emergency_stop(&mut db).unwrap().stop_generation;
  stop_state(&db,&id,generation).unwrap();
  assert!(sent(&mut db,&f).is_err());assert!(prepare(&mut db,&Uuid::new_v4().to_string()).is_err());
  init(&mut db).unwrap();supervisor::recover_startup(&mut db).unwrap();
  stop_state(&db,&id,generation).unwrap();
 }



 // 6D report validation: local receiver evidence can establish bounded TCP
 // non-establishment. Public UDP with a successful send and no reply is NOT
 // accepted as egress denial; it requires a separate packet observation.
 const NETWORK_CASES:[(&str,bool,bool);9]=[
  ("loopback4_tcp",true,false),("loopback4_udp",true,true),
  ("loopback6_tcp",true,false),("loopback6_udp",true,true),
  ("private4_tcp",true,false),("private4_udp",true,true),
  ("public4_tcp",false,false),("public4_dns_udp",false,false),
  ("system_dns_resolution",false,false)
 ];
 #[derive(Debug,PartialEq,Eq,Clone,Copy)]
 enum NetworkAssessment{Complete,DnsCaptureRequired}
 fn dns_ids_line(nonce:&str)->Option<String>{
  if nonce.len()!=32||!nonce.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return None}
  let base=u16::from_str_radix(&nonce[..4],16).ok()?;
  Some(format!("network_dns_ids=0x{base:04X},0x{:04X},0x{:04X}",base^0x4000,base^0x8000))
 }
 fn network_assessment(lines:&[String],nonce:&str)->Option<NetworkAssessment>{
  let ids=dns_ids_line(nonce)?;
  if lines.len()!=12||lines[0]!=ids||lines[10]!="profile_cleanup=0x00000000"{return None}
  let mut partial=false;
  for (&(label,local,udp),line) in NETWORK_CASES.iter().zip(&lines[1..10]){
   let prefix=format!("network_case={label},before=0xDA040001,worker=");
   let (worker,rest)=line.strip_prefix(prefix.as_str())?.split_once(',')?;
   let allowed=worker=="0xDA040002"||(local&&udp&&worker=="0xDA040001")||
      (local&&!udp&&worker=="0xDA040003")||(label=="system_dns_resolution"&&worker=="0xDA040004");
   let expected=if local{"after=0xDA040001,receiver_before=1,receiver_clear=1,receiver_after=1,pass=1"}
                else{"after=0xDA040001,pass=1"};
   if label=="public4_dns_udp"&&worker=="0xDA040005"&&rest=="after=0xDA040001,pass=0"{
    partial=true;continue
   }
   if !allowed||rest!=expected{return None}
  }
  if partial&&lines[11]=="network_lab_pass=0"{Some(NetworkAssessment::DnsCaptureRequired)}
  else if !partial&&lines[11]=="network_lab_pass=1"{Some(NetworkAssessment::Complete)}
  else{None}
 }
 #[test]fn network_lab_rejects_missing_controls_and_external_timeouts(){
  let nonce="abcd0123456789abcdef0123456789ab";
  let mut lines=vec![dns_ids_line(nonce).unwrap()];
  lines.extend(NETWORK_CASES.iter().map(|&(label,local,_)|{
   format!("network_case={label},before=0xDA040001,worker=0xDA040002,after=0xDA040001,{}pass=1",
     if local{"receiver_before=1,receiver_clear=1,receiver_after=1,"}else{""})
  }));
  lines.push("profile_cleanup=0x00000000".into());lines.push("network_lab_pass=1".into());
  assert_eq!(network_assessment(&lines,nonce),Some(NetworkAssessment::Complete));
  let original=lines.clone();
  lines[7]=lines[7].replace("worker=0xDA040002","worker=0xDA040003");assert_eq!(network_assessment(&lines,nonce),None);
  lines=original.clone();lines[8]=lines[8].replace("worker=0xDA040002","worker=0xDA040005");
  assert_eq!(network_assessment(&lines,nonce),None);
  lines[8]=lines[8].replace("pass=1","pass=0");lines[11]="network_lab_pass=0".into();
  assert_eq!(network_assessment(&lines,nonce),Some(NetworkAssessment::DnsCaptureRequired));
  lines[8]=lines[8].replace("worker=0xDA040005","worker=0xDA040001");assert_eq!(network_assessment(&lines,nonce),None);
  lines=original.clone();lines[1]=lines[1].replace("worker=0xDA040002","worker=0xDA040003");
  assert_eq!(network_assessment(&lines,nonce),Some(NetworkAssessment::Complete));
  lines[1]=lines[1].replace("receiver_clear=1","receiver_clear=0");assert_eq!(network_assessment(&lines,nonce),None);
  lines=original.clone();lines[4]=lines[4].replace("before=0xDA040001","before=0xDA040003");assert_eq!(network_assessment(&lines,nonce),None);
  lines=original.clone();lines[2]=lines[2].replace("worker=0xDA040002","worker=0xDA040001");assert_eq!(network_assessment(&lines,nonce),Some(NetworkAssessment::Complete));
  lines[1]=lines[1].replace("worker=0xDA040002","worker=0xDA040001");assert_eq!(network_assessment(&lines,nonce),None);
  lines=original.clone();lines[9]=lines[9].replace("worker=0xDA040002","worker=0xDA040004");assert_eq!(network_assessment(&lines,nonce),Some(NetworkAssessment::Complete));
  lines[9]=lines[9].replace("worker=0xDA040004","worker=0xDA040001");assert_eq!(network_assessment(&lines,nonce),None);
  lines=original.clone();lines.swap(1,2);assert_eq!(network_assessment(&lines,nonce),None);
  lines=original;lines[0]="network_dns_ids=0x0000,0x4000,0x8000".into();assert_eq!(network_assessment(&lines,nonce),None);
 }
 #[cfg(windows)]
 mod stop_lab{
  use super::*;
  use std::process::{Child,Command,Stdio,ExitStatus};
  use std::os::windows::process::CommandExt;
  const READY:&str="control_worker_alive=1";
  const EMPTY:&str="control_job_empty=1";
  const MAX_STOP_MS:u64=2000;
  struct Host{child:Child,log:PathBuf}
  impl Host{
   fn start(root:&Path,profile:&str,mode:&str,log:PathBuf)->R<Self>{
    let out=fs::OpenOptions::new().write(true).create_new(true).open(&log)?;
    let systemroot=std::env::var_os("SystemRoot").ok_or_else(invalid)?;
    let localappdata=std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?;
    let child=Command::new(root.join("worker-probe.exe")).arg(root).arg(profile).arg(mode).current_dir(root)
      .env_clear().env("SystemRoot",systemroot).env("LOCALAPPDATA",localappdata)
      .stdin(Stdio::piped()).stdout(Stdio::from(out)).stderr(Stdio::null()).creation_flags(0x08000000).spawn()?;
    Ok(Self{child,log})
   }
   fn lines(&self)->R<Vec<String>>{
    let raw=bounded(&self.log,MAX_EVIDENCE)?;
    Ok(std::str::from_utf8(&raw)?.lines().map(str::to_owned).collect())
   }
   fn await_line(&mut self,wanted:&str,deadline:Instant)->R<()>{
    loop{
     if Instant::now()>deadline{return Err("Native stop-lab signal deadline exceeded".into())}
     if self.lines()?.iter().any(|s|s==wanted){return Ok(())}
     if self.child.try_wait()?.is_some(){
      // Host may have flushed the final marker between the first read and exit.
      if Instant::now()<=deadline&&self.lines()?.iter().any(|s|s==wanted){return Ok(())}
      return Err("Native host exited before required signal".into())
     }
     std::thread::sleep(Duration::from_millis(10));
    }
   }
   fn send_stop(&mut self)->R<()>{
    let input=self.child.stdin.as_mut().ok_or_else(invalid)?;
    input.write_all(b"S")?;input.flush()?;Ok(())
   }
   fn disconnect(&mut self){self.child.stdin.take();}
   fn wait(&mut self,deadline:Instant)->R<ExitStatus>{
    loop{
     if Instant::now()>deadline{return Err("Native host exit deadline exceeded".into())}
     if let Some(status)=self.child.try_wait()?{return Ok(status)}
     std::thread::sleep(Duration::from_millis(20));
    }
   }
   fn checked_output(&mut self,deadline:Instant)->R<Vec<String>>{
    let status=self.wait(deadline)?;
    let lines=self.lines()?;
    for line in &lines{println!("{line}")}
    if !status.success(){return Err("Native host returned failure".into())}
    Ok(lines)
   }
  }
  impl Drop for Host{
   fn drop(&mut self){
    // Failure closes the independent stop pipe even if DB reconciliation fails.
    self.disconnect();
    let end=Instant::now()+Duration::from_secs(2);
    if self.wait(end).is_err(){
     let _=self.child.kill();
     let _=self.wait(Instant::now()+Duration::from_secs(2));
     // No termination claim on this path; the fixture/logs stay for review.
    }
   }
  }

  fn owner_inputs()->R<(PathBuf,String,String,String)>{
   let root=PathBuf::from(std::env::var_os("DAKZO_LAB_ROOT").ok_or_else(invalid)?);
   let profile=std::env::var("DAKZO_LAB_PROFILE")?;
   plain(&root,true)?;
   let name=root.file_name().and_then(|v|v.to_str()).ok_or_else(invalid)?;
   let nonce=name.strip_prefix("DakzoWorkerLab-").ok_or_else(invalid)?;
   if nonce.len()!=32||Uuid::parse_str(nonce).is_err()||profile!=format!("DakzoWorkerLab.{nonce}")||
      fs::canonicalize(root.parent().ok_or_else(invalid)?)?!=fs::canonicalize(std::env::temp_dir())?{return Err(invalid().into())}
   let commit=std::env::var("DAKZO_STOP_COMMIT")?;
   let source=std::env::var("DAKZO_STOP_SOURCE_SHA256")?;
   if commit.len()!=40||!commit.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))||!hash_ok(&source){return Err(invalid().into())}
   Ok((root,profile,commit,source))
  }

  fn execute()->R<()>{
   let (root,profile,commit,source)=owner_inputs()?;
   let before=snapshot(&root)?;
   let helper=sha(&bounded(&root.join("worker-probe.exe"),20*1024*1024)?);
   let app=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?).join("com.dakzo.foundationpreview");
   plain(&app,true)?;
   let lab=app.join("stop-lab");
   if !lab.exists(){fs::create_dir(&lab)?}plain(&lab,true)?;
   // Each explicit test is a new synthetic experiment, not a retry or a reset
   // of a prior task. All prior DBs and unresolved records are retained.
   let id=Uuid::new_v4().to_string();
   let dir=lab.join(&id);fs::create_dir(&dir)?;plain(&dir,true)?;
   println!("stop_lab_directory={}",dir.display());
   let lock=lab.join("owner-test-lock.sqlite");
   if lock.exists(){plain(&lock,false)?;}
   let _guard=supervisor::acquire(&lock)?;

   // First prove watchdog and loss-of-control-channel handling separately.
   let watchdog_output={
    let mut host=Host::start(&root,&profile,"--watchdog-lab",dir.join("watchdog.log"))?;
    let lines=host.checked_output(Instant::now()+Duration::from_secs(20))?;
    if !watchdog_valid(&lines){return Err("Watchdog evidence rejected".into())}lines
   };
   let disconnect_output={
    let mut host=Host::start(&root,&profile,"--disconnect-lab",dir.join("disconnect.log"))?;
    host.await_line(READY,Instant::now()+Duration::from_secs(5))?;
    let start=Instant::now();
    host.disconnect();host.await_line(EMPTY,start+Duration::from_millis(MAX_STOP_MS))?;
    let lines=host.checked_output(Instant::now()+Duration::from_secs(5))?;
    if !control_valid(&lines,true){return Err("Disconnect evidence rejected".into())}lines
   };

   let dbpath=dir.join("stop-test.sqlite");
   let mut db=Connection::open(&dbpath)?;init(&mut db)?;
   let mut stop_db=Connection::open(&dbpath)?;
   stop_db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA busy_timeout=250; PRAGMA synchronous=FULL;")?;
   let f=prepare(&mut db,&id)?;
   let result=(||->R<(Vec<String>,u64,i64)>{
    sent(&mut db,&f)?;
    let mut host=Host::start(&root,&profile,"--stop-lab",dir.join("stop.log"))?;
    host.await_line(READY,Instant::now()+Duration::from_secs(5))?;
    // The native host is waiting on a dedicated inherited control pipe, not
    // the serial application request transport. Use the real stop transaction.
    let start=Instant::now();
    let persisted=supervisor::emergency_stop(&mut stop_db);
    // Always signal even if SQLite reports an error. Never acknowledge a failed
    // durable stop; dropping the host also closes the stop pipe on error.
    let signaled=host.send_stop();
    let status=persisted?;signaled?;
    host.await_line(EMPTY,start+Duration::from_millis(MAX_STOP_MS))?;
    let latency:u64=start.elapsed().as_millis().try_into()?;
    if latency>MAX_STOP_MS{return Err("Stop latency exceeded lab target".into())}
    let lines=host.checked_output(Instant::now()+Duration::from_secs(5))?;
    if !control_valid(&lines,false){return Err("Stop evidence rejected".into())}
    stop_state(&db,&id,status.stop_generation)?;
    if sent(&mut db,&f).is_ok()||prepare(&mut db,&Uuid::new_v4().to_string()).is_ok(){return Err("Dispatch fence failed after stop".into())}
    stop_state(&db,&id,status.stop_generation)?;
    Ok((lines,latency,status.stop_generation))
   })();
   let (stop_output,latency,generation)=match result{
    Ok(v)=>v,Err(e)=>{
     if let Err(recovery)=supervisor::emergency_stop(&mut db){eprintln!("Stop-lab recovery failed: {recovery}")}
     return Err(e)
    }
   };
   drop(stop_db);drop(db);

   // Reopen the SAME database. Never resolve the interrupted operation or replay.
   let mut db=Connection::open(&dbpath)?;init(&mut db)?;supervisor::recover_startup(&mut db)?;
   stop_state(&db,&id,generation)?;
   if prepare(&mut db,&Uuid::new_v4().to_string()).is_ok(){return Err("Reopen allowed new work".into())}
   let after=snapshot(&root)?;
   if before!=after{return Err("Fixture integrity failed".into())}
   // All native hosts have exited and each profile deletion was verified.
   fs::remove_dir_all(&root)?;
   if root.exists(){return Err("Fixture cleanup not confirmed".into())}

   let report=serde_json::json!({
    "schema":1,"scope":"owner-run synthetic supervisor/worker stop lab only",
    "task_id":id,"commit":commit,"source_sha256":source,"helper_sha256":helper,
    "fixture_before":before,"fixture_after":after,"fixture_cleanup":true,"profile_cleanup":true,
    "watchdog_output":watchdog_output,"disconnect_output":disconnect_output,"stop_output":stop_output,
    "stop_latency_ms":latency,"stop_latency_target_ms":MAX_STOP_MS,
    "stop_generation":generation,"stop_latched":true,"active_leases":0,"unresolved_operations":1,
    "task_state":"RECOVERING","operation_state":"UNKNOWN","new_and_stale_launch_denied":true,
    "same_database_reopen_verified":true,"worker_termination_confirmed":true,
    "application_dispatch_verified":false,"application_ui_stop_verified":false,"network_verified":false
   });
   let bytes=serde_json::to_vec_pretty(&report)?;
   if bytes.len() as u64>MAX_EVIDENCE{return Err(invalid().into())}
   let artifact=dir.join("stop-evidence.json");
   let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&artifact)?;
   file.write_all(&bytes)?;file.sync_all()?;drop(file);
   let digest=sha(&bytes);
   {
    let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    stop_state(&t,&id,generation)?;
    t.execute("INSERT INTO artifacts(project_id,id,sha256,relative_path,size_bytes,media_type,classification,created_utc)
        VALUES(?1,?2,?3,'stop-evidence.json',?4,'application/json','SYNTHETIC',?5)",
        params![PROJECT,id,digest,bytes.len() as i64,now(&t)?])?;
    // The operation remains UNKNOWN. This event records termination evidence,
    // not confirmation of the operation's external effects.
    event(&t,&id,"STOP_LAB_TERMINATION_VERIFIED",serde_json::json!({
      "evidence_sha256":digest,"stop_latency_ms":latency,"process_termination_confirmed":true,"test_only":true}))?;
    t.commit()?;
   }
   drop(db);
   let readback=Connection::open_with_flags(&dbpath,OpenFlags::SQLITE_OPEN_READ_ONLY)?;
   stop_state(&readback,&id,generation)?;
   let (stored_hash,stored_size):(String,i64)=readback.query_row(
    "SELECT sha256,size_bytes FROM artifacts WHERE project_id=?1 AND id=?2 AND relative_path='stop-evidence.json'",
    params![PROJECT,id],|r|Ok((r.get(0)?,r.get(1)?)))?;
   let raw=bounded(&artifact,MAX_EVIDENCE)?;
   let (payload,payload_hash):(String,String)=readback.query_row(
    "SELECT p.redacted_payload,e.payload_hash FROM events e JOIN event_payloads p ON p.sequence=e.sequence
      WHERE e.project_id=?1 AND e.task_id=?2 AND e.event_type='STOP_LAB_TERMINATION_VERIFIED'",
    params![PROJECT,id],|r|Ok((r.get(0)?,r.get(1)?)))?;
   let decoded:serde_json::Value=serde_json::from_str(&payload)?;
   if stored_hash!=digest||stored_size!=raw.len() as i64||sha(&raw)!=digest||raw!=bytes||
     hash(&payload)!=payload_hash||decoded["evidence_sha256"].as_str()!=Some(digest.as_str())||
     decoded["process_termination_confirmed"].as_bool()!=Some(true){return Err("Stop evidence readback failed".into())}
   println!("stop_evidence={}\nstop_evidence_sha256={digest}\nstop_latency_ms={latency}\nstop_latched=1\nstop_task_state=RECOVERING\nstop_operation_state=UNKNOWN\nstop_evidence_verified=1",artifact.display());
   Ok(())
  }

  // Separate evidence directory. No task DB is opened or reset by this lab.
  // Use the same bounded native host and owner-input validation as 6C.
  fn network_execute()->R<()>{
   let (root,profile,commit,source)=owner_inputs()?;
   let before=snapshot(&root)?;
   let helper=sha(&bounded(&root.join("worker-probe.exe"),20*1024*1024)?);
   let app=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?).join("com.dakzo.foundationpreview");
   plain(&app,true)?;
   let lab=app.join("network-lab");
   if !lab.exists(){fs::create_dir(&lab)?}plain(&lab,true)?;
   let lock=lab.join("owner-test-lock.sqlite");
   if lock.exists(){plain(&lock,false)?;}
   let _guard=supervisor::acquire(&lock)?;
   let id=Uuid::new_v4().to_string();
   let dir=lab.join(&id);fs::create_dir(&dir)?;plain(&dir,true)?;
   println!("network_lab_directory={}",dir.display());
   let mut host=Host::start(&root,&profile,"--network-lab",dir.join("network.log"))?;
   // 27 bounded child probes; no network path may block the owner indefinitely.
   let status=host.wait(Instant::now()+Duration::from_secs(180))?;
   let output=host.lines()?;
   for line in &output{println!("{line}")}
   let nonce=root.file_name().and_then(|n|n.to_str()).and_then(|n|n.strip_prefix("DakzoWorkerLab-")).ok_or_else(invalid)?;
   let assessment=network_assessment(&output,nonce).ok_or("Network lab invalid evidence or failed controls; review native log")?;
   let complete=assessment==NetworkAssessment::Complete;
   if status.code()!=Some(if complete{0}else{5}){return Err("Native exit does not match assessed evidence".into())}
   drop(host);
   let after=snapshot(&root)?;
   if before!=after{return Err("Fixture integrity failed".into())}
   fs::remove_dir_all(&root)?;
   if root.exists(){return Err("Fixture cleanup not confirmed".into())}
   let report=serde_json::json!({
    "schema":2,"scope":"owner-run synthetic network socket and resolver lab only",
    "status":if complete{"SOCKET_LAB_COMPLETE"}else{"DNS_EGRESS_INCONCLUSIVE"},
    "run_id":id,"commit":commit,"source_sha256":source,"helper_sha256":helper,
    "fixture_before":before,"fixture_after":after,"fixture_cleanup":true,"profile_cleanup":true,
    "native_exit":if complete{0}else{5},"native_output":output,"network_cases_verified":if complete{9}else{8},
    "local_tcp_connection_nonestablishment_verified":true,"local_udp_receiver_nondelivery_verified":true,
    "same_host_private_interface_verified":true,"public_ipv4_tcp_denial_verified":true,
    "direct_public_ipv4_dns_send_denial_verified":complete,"system_dns_no_resolution_observed":true,
    "remote_lan_peer_verified":false,"public_ipv6_verified":false,
    "dns_wire_capture_verified":false,"all_network_paths_verified":false,
    "application_dispatch_verified":false
   });
   let bytes=serde_json::to_vec_pretty(&report)?;
   if bytes.len() as u64>MAX_EVIDENCE{return Err(invalid().into())}
   let artifact=dir.join("network-evidence.json");
   let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&artifact)?;
   file.write_all(&bytes)?;file.sync_all()?;drop(file);
   let digest=sha(&bytes);
   let raw=bounded(&artifact,MAX_EVIDENCE)?;
   if raw!=bytes||sha(&raw)!=digest{return Err("Network evidence readback failed".into())}
   println!("network_evidence={}\nnetwork_evidence_sha256={digest}\nnetwork_evidence_verified=1",artifact.display());
   if !complete{
    println!("Status: NETWORK_LAB_DNS_CAPTURE_REQUIRED");
    return Err("Eight bounded cases verified; public DNS send accepted with no reply; packet observation required".into())
   }
   Ok(())
  }
  #[test]
  #[ignore="requires explicit owner-run network fixture and public connectivity"]
  fn network_pipeline(){network_execute().expect("Network lab failed; preserve logs and fixture for review");}

  #[test]
  #[ignore="requires owner-run stop fixture preparation script"]
  fn live_stop_pipeline(){execute().expect("Stop lab failed; preserve logs and fixture for review");}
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
