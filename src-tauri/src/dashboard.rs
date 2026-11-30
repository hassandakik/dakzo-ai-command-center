//! Phase 6E, debug-only, owner-prepared, one-shot synthetic dashboard lab.
//! Separate journal; never unlatch the normal application supervisor.
//! Owner activation and UI consent are NOT strong identity/human presence proof.
use crate::{hash,init,now,supervisor,integration::{bounded,plain,sha,hash_ok,snapshot},PROJECT};
use rusqlite::{params,Connection,OptionalExtension,Transaction,TransactionBehavior};
use serde::{Deserialize,Serialize};
use std::{fs,io::{self,Write},path::{Path,PathBuf},process::{Child,Command,Stdio,ExitStatus},
 time::{Duration,Instant}};
use uuid::Uuid;
type R<T>=Result<T,Box<dyn std::error::Error>>;
const FIXTURE_HASH:&str="1d3a2b60a58a405696fddace5f6a2939c5e5f0ffea2806ec615b632534eeace1";
const MAX_REPORT:u64=8192;
const MAX_HELPER:u64=20*1024*1024;
const STOP_LIMIT:Duration=Duration::from_secs(2);
const HOST_LIMIT:Duration=Duration::from_secs(25);
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"dashboard lab rejected or uncertain")}
fn nonce_ok(s:&str)->bool{s.len()==32&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))&&Uuid::parse_str(s).map(|u|u.get_version_num()==4).unwrap_or(false)}
fn one(n:usize)->rusqlite::Result<()>{if n==1{Ok(())}else{Err(rusqlite::Error::InvalidQuery)}}
fn regular_or_absent(path:&Path)->R<()>{
 match fs::symlink_metadata(path){
  Ok(_)=>{plain(path,false)?;Ok(())},
  Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(()),
  Err(e)=>Err(e.into())
 }
}
fn write_new(path:&Path,bytes:&[u8])->R<()>{
 let mut f=fs::OpenOptions::new().write(true).create_new(true).open(path)?;
 f.write_all(bytes)?;f.sync_all()?;drop(f);
 if bounded(path,MAX_REPORT)?!=bytes{return Err(invalid().into())}Ok(())
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(deny_unknown_fields)]
struct Config{schema:u32,run_id:String,mode:String,commit:String,source_sha256:String,helper_sha256:String}
impl Config{
 fn valid(&self)->bool{
  self.schema==1&&nonce_ok(&self.run_id)&&matches!(self.mode.as_str(),"count"|"hold")&&
  self.commit.len()==40&&self.commit.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))&&hash_ok(&self.source_sha256)&&hash_ok(&self.helper_sha256)
 }
 fn root(&self)->PathBuf{std::env::temp_dir().join(format!("DakzoWorkerLab-{}",self.run_id))}
 fn profile(&self)->String{format!("DakzoWorkerLab.{}",self.run_id)}
 fn task(&self)->String{Uuid::parse_str(&self.run_id).expect("validated config").to_string()}
 fn action_hash(&self)->String{hash(&serde_json::json!(["dashboard-lab-v1",self.run_id,self.mode,self.commit,self.source_sha256,self.helper_sha256,FIXTURE_HASH]).to_string())}
 fn fixture(&self)->R<()>{
  let root=self.root();plain(&root,true)?;
  if fs::canonicalize(root.parent().ok_or_else(invalid)?)?!=fs::canonicalize(std::env::temp_dir())?||
     snapshot(&root)?!=FIXTURE_HASH||sha(&bounded(&root.join("worker-probe.exe"),MAX_HELPER)?)!=self.helper_sha256{return Err(invalid().into())}
  Ok(())
 }
}
#[derive(Debug,Serialize,Deserialize)]
pub(crate) struct View{
 pub run_id:String,pub mode:String,pub review_only:bool,pub can_start:bool,pub task_id:Option<String>,
 pub task_state:String,pub operation_state:Option<String>,pub worker_state:String,pub host_pid:Option<u32>,
 pub worker_pid:Option<u32>,pub stop_latched:bool,pub stop_generation:i64,pub active_leases:i64,
 pub unresolved_operations:i64,pub termination_confirmed:bool,pub stop_confirmed:bool,pub stop_latency_ms:Option<u64>,pub termination_reason:Option<String>,
 pub file_count:Option<u32>,pub evidence_sha256:Option<String>,pub evidence_verified:bool,pub error:Option<String>,
}
#[derive(Clone,Debug,PartialEq)]
struct Native{pid:u32,reason:String}
fn pid_line(s:&str)->Option<u32>{
 let n=s.strip_prefix("dashboard_worker_pid=")?;
 let v:u32=n.parse().ok()?;if v>0&&v.to_string()==n{Some(v)}else{None}
}
fn native_result(lines:&[String],mode:&str)->Option<Native>{
 let hold=mode=="hold";
 let base=if hold{3}else{2};
 if !matches!(mode,"hold"|"count")||lines.len()!=base+9||lines[1]!="dashboard_token_job_verified=1"||
    (hold&&lines[2]!="dashboard_worker_alive=1"){return None}
 let pid=pid_line(&lines[0])?;
 let reason=lines[base+5].strip_prefix("dashboard_reason=")?;
 let code=match reason{
  "count" if !hold=>"0xDA010003","stop"=>"0xDA030003","disconnect"=>"0xDA030004",
  "cpu"=>"0xDA030001","wall"=>"0xDA030002",_=>return None
 };
 let total=lines[base+1].strip_prefix("termination_job_total=")?.parse::<u32>().ok()?;
 if total==0||lines[base+1]!=format!("termination_job_total={total}")||
    lines[base]!=format!("termination_exit_code={code}")||lines[base+2]!="termination_job_active=0"||
    lines[base+3]!="termination_job_assigned=0"||lines[base+4]!="termination_job_listed=0"||
    lines[base+6]!="dashboard_worker_exited=1"||lines[base+7]!="profile_cleanup=0x00000000"||
    lines[base+8]!="dashboard_native_pass=1"{return None}
 Some(Native{pid,reason:reason.to_owned()})
}
#[derive(Debug,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence{
 schema:u32,scope:String,config:Config,task_id:String,host_pid:u32,worker_pid:u32,native_exit:i32,
 native_output:Vec<String>,reason:String,fixture_before:String,fixture_after:String,fixture_cleanup:bool,
 profile_cleanup:bool,stop_requested:bool,stop_origin:Option<String>,stop_latency_ms:Option<u64>,stop_confirmed:bool,
 count:Option<u32>,termination_confirmed:bool,elapsed_ms:u64
}
impl Evidence{
 fn valid(&self,cfg:&Config)->bool{
  let Some(native)=native_result(&self.native_output,&cfg.mode)else{return false};
  self.schema==1&&self.scope=="one-shot synthetic dashboard lab only"&&self.config==*cfg&&self.task_id==cfg.task()&&
  self.host_pid>0&&self.worker_pid==native.pid&&self.reason==native.reason&&self.native_exit==0&&
  self.fixture_before==FIXTURE_HASH&&self.fixture_after==FIXTURE_HASH&&self.fixture_cleanup&&self.profile_cleanup&&
  self.termination_confirmed&&self.elapsed_ms<=30000&&
  self.stop_confirmed==(self.stop_origin.as_deref()==Some("ui")&&self.reason=="stop"&&self.stop_latency_ms.is_some_and(|n|n<=2000))&&
  self.stop_requested==self.stop_latency_ms.is_some()&&self.stop_requested==self.stop_origin.is_some()&&
  self.stop_origin.as_deref().map(|o|matches!(o,"ui"|"shutdown")).unwrap_or(true)&&
  (self.reason!="stop"||self.stop_origin.as_deref()==Some("ui"))&&
  self.count==if self.reason=="count"&&!self.stop_requested{Some(3)}else{None}
 }
}
fn event(t:&Transaction<'_>,id:&str,name:&str,payload:serde_json::Value)->rusqlite::Result<()>{
 let ts=now(t)?;let payload=payload.to_string();let ph=hash(&payload);
 let prev:String=t.query_row("SELECT COALESCE((SELECT event_hash FROM events ORDER BY sequence DESC LIMIT 1),printf('%064d',0))",[],|r|r.get(0))?;
 let correlation=Uuid::new_v4().to_string();
 let eh=hash(&serde_json::json!(["dashboard-lab-v1",PROJECT,id,name,ts,correlation,prev,ph]).to_string());
 t.execute("INSERT INTO events(project_id,task_id,event_type,created_utc,correlation_id,prev_hash,payload_hash,event_hash) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
  params![PROJECT,id,name,ts,correlation,prev,ph,eh])?;
 t.execute("INSERT INTO event_payloads(sequence,redacted_payload) VALUES(?1,?2)",params![t.last_insert_rowid(),payload])?;Ok(())
}
#[derive(Debug)]
struct Fence{boot:String,generation:i64}
fn prepare(db:&mut Connection,cfg:&Config,generation:i64)->rusqlite::Result<Fence>{
 let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
 let tasks:i64=t.query_row("SELECT count(*) FROM tasks",[],|r|r.get(0))?;
 let (boot,actual):(String,i64)=t.query_row("SELECT boot_id,stop_generation FROM supervisor_state WHERE singleton=1 AND stop_latched=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
 if tasks!=0||actual!=generation||generation!=0{return Err(rusqlite::Error::InvalidQuery)}
 let id=cfg.task();let ts=now(&t)?;let digest=cfg.action_hash();
 let expiry:String=t.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now','+30 seconds')",[],|r|r.get(0))?;
 // A consumed synthetic consent record is scoped to this fixed action, not
 // evidence of authenticated human presence. No UI-supplied paths or commands.
 t.execute("INSERT INTO approvals(project_id,id,action_hash,policy_version,actor,challenge_hash,state,synthetic_only,expires_utc) VALUES(?1,?2,?3,1,'dashboard-lab',?4,'PENDING',1,?5)",
  params![PROJECT,id,digest,hash(&format!("synthetic-consent:{}:{}",cfg.run_id,digest)),expiry])?;
 one(t.execute("UPDATE approvals SET state='APPROVED' WHERE project_id=?1 AND id=?2 AND state='PENDING' AND expires_utc>?3",params![PROJECT,id,ts])?)?;
 one(t.execute("UPDATE approvals SET state='CONSUMED',used_utc=?3 WHERE project_id=?1 AND id=?2 AND state='APPROVED' AND expires_utc>?3",params![PROJECT,id,ts])?)?;
 one(t.execute("UPDATE supervisor_state SET stop_latched=0 WHERE singleton=1 AND stop_latched=1 AND boot_id=?1 AND stop_generation=?2",params![boot,generation])?)?;
 t.execute("INSERT INTO tasks(project_id,id,plan_id,plan_revision,kind,state,created_utc,updated_utc,max_attempts,max_runtime_ms) VALUES(?1,?2,'preview',1,?3,'CREATED',?4,?4,1,25000)",params![PROJECT,id,if cfg.mode=="count"{"SYNTHETIC_FILE_COUNT"}else{"SYNTHETIC_TEST"},ts])?;
 for (old,new,version,epoch) in [("CREATED","PLANNING",0,0),("PLANNING","QUEUED",1,0),("QUEUED","RUNNING",2,1)]{
  one(t.execute("UPDATE tasks SET state=?3,state_version=state_version+1,epoch=?4,updated_utc=?5 WHERE project_id=?1 AND id=?2 AND state=?6 AND state_version=?7",params![PROJECT,id,new,epoch,ts,old,version])?)?;
 }
 t.execute("INSERT INTO task_submissions VALUES(?1,'dashboard-lab',?2,?3,?2)",params![PROJECT,id,digest])?;
 t.execute("INSERT INTO task_attempts(project_id,task_id,attempt_no,epoch,worker_id,started_utc) VALUES(?1,?2,1,1,'dashboard-native',?3)",params![PROJECT,id,ts])?;
 t.execute("INSERT INTO leases(project_id,task_id,attempt_no,epoch,boot_id,expires_tick,heartbeat_tick,active) VALUES(?1,?2,1,1,?3,25000,0,1)",params![PROJECT,id,boot])?;
 t.execute("INSERT INTO operations(project_id,id,task_id,epoch,actor,endpoint,idempotency_key,request_hash,expected_revision,policy_version,approval_id,state,created_utc) VALUES(?1,?2,?2,1,'dashboard-lab','synthetic_sink',?2,?3,'fixture-v1',1,?2,'PREPARED',?4)",params![PROJECT,id,digest,ts])?;
 event(&t,&id,"DASHBOARD_PREPARED",serde_json::json!({"mode":cfg.mode,"action_hash":digest,"synthetic_only":true}))?;
 t.commit()?;Ok(Fence{boot,generation})
}
fn fence(t:&Transaction<'_>,cfg:&Config,f:&Fence)->rusqlite::Result<()>{
 let good:bool=t.query_row("SELECT EXISTS(SELECT 1 FROM supervisor_state s JOIN tasks t ON t.project_id=?1 AND t.id=?2 JOIN leases l ON l.project_id=t.project_id AND l.task_id=t.id AND l.epoch=t.epoch JOIN operations o ON o.project_id=t.project_id AND o.task_id=t.id JOIN projects p ON p.id=t.project_id JOIN policies v ON v.project_id=p.id AND v.version=p.policy_version WHERE s.singleton=1 AND s.stop_latched=0 AND s.boot_id=?3 AND s.stop_generation=?4 AND l.boot_id=s.boot_id AND l.active=1 AND t.epoch=1 AND t.state='RUNNING' AND t.state_version=3 AND t.cancel_requested=0 AND o.request_hash=?5 AND p.status='ACTIVE' AND p.policy_version=1 AND v.revoked_utc IS NULL)",params![PROJECT,cfg.task(),f.boot,f.generation,cfg.action_hash()],|r|r.get(0))?;
 if good{Ok(())}else{Err(rusqlite::Error::InvalidQuery)}
}
fn sent(db:&mut Connection,cfg:&Config,f:&Fence)->rusqlite::Result<()>{
 let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;fence(&t,cfg,f)?;
 let id=cfg.task();
 one(t.execute("UPDATE operations SET state='SENT' WHERE project_id=?1 AND id=?2 AND state='PREPARED'",params![PROJECT,id])?)?;
 event(&t,&id,"DASHBOARD_SENT",serde_json::json!({"epoch":1,"synthetic_only":true}))?;t.commit()
}
struct Host{child:Child,log:PathBuf,clock:Instant,fence:Fence,stop_at:Option<Instant>,stop_sent:bool,stop_origin:Option<&'static str>}
impl Host{
 fn start(cfg:&Config,dir:&Path,fence:Fence)->R<Self>{
  let root=cfg.root();let log=dir.join("native.log");let out=fs::OpenOptions::new().write(true).create_new(true).open(&log)?;
  let mut cmd=Command::new(root.join("worker-probe.exe"));
  cmd.arg(&root).arg(cfg.profile()).arg(if cfg.mode=="count"{"--dashboard-count"}else{"--dashboard-hold"})
    .current_dir(&root).env_clear()
    .env("SystemRoot",std::env::var_os("SystemRoot").ok_or_else(invalid)?)
    .env("LOCALAPPDATA",std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?)
    .stdin(Stdio::piped()).stdout(Stdio::from(out)).stderr(Stdio::null());
  #[cfg(windows)]{use std::os::windows::process::CommandExt;cmd.creation_flags(0x08000000);}
  let clock=Instant::now();let child=cmd.spawn()?;
  Ok(Self{child,log,clock,fence,stop_at:None,stop_sent:false,stop_origin:None})
 }
 fn lines(&self)->R<Vec<String>>{
  let bytes=bounded(&self.log,MAX_REPORT)?;
  Ok(std::str::from_utf8(&bytes)?.lines().map(str::to_owned).collect())
 }
 fn signal(&mut self,origin:&'static str){
  if self.stop_at.is_some(){return}
  self.stop_at=Some(Instant::now());self.stop_origin=Some(origin);
  if origin!="ui"{self.child.stdin.take();return}
  self.stop_sent=self.child.stdin.as_mut().map(|s|s.write_all(b"S").and_then(|_|s.flush()).is_ok()).unwrap_or(false);
  if !self.stop_sent{self.child.stdin.take();}
 }
 fn wait(&mut self,deadline:Instant)->R<ExitStatus>{
  loop{
   if let Some(status)=self.child.try_wait()?{return Ok(status)}
   if Instant::now()>=deadline{return Err(invalid().into())}
   std::thread::sleep(Duration::from_millis(10));
  }
 }
}
impl Drop for Host{
 fn drop(&mut self){
  self.child.stdin.take(); // EOF triggers independent native stop.
  if self.wait(Instant::now()+STOP_LIMIT).is_err(){
   let _=self.child.kill();let _=self.wait(Instant::now()+STOP_LIMIT);
  }
 }
}
pub(crate) struct Dashboard{
 cfg:Config,dir:PathBuf,db:Connection,_guard:Connection,armed:bool,review_only:bool,host:Option<Host>,error:Option<String>
}
impl Dashboard{
 pub(crate) fn open(main:&Path)->R<Option<Self>>{
  let Some(run)=std::env::var_os("DAKZO_DASHBOARD_RUN")else{return Ok(None)};
  if !cfg!(all(windows,debug_assertions)){return Err(invalid().into())}
  let run=run.into_string().map_err(|_|invalid())?;
  let mode=std::env::var("DAKZO_DASHBOARD_MODE")?;
  if !nonce_ok(&run)||!matches!(mode.as_str(),"count"|"hold"|"review"){return Err(invalid().into())}
  let base=main.parent().ok_or_else(invalid)?.join("dashboard-lab");
  if !base.exists(){fs::create_dir(&base)?}plain(&base,true)?;
  let dir=base.join(&run);
  let review=mode=="review";
  let cfg=if review{
   plain(&dir,true)?;
   let cfg:Config=serde_json::from_slice(&bounded(&dir.join("config.json"),MAX_REPORT)?)?;
   if !cfg.valid()||cfg.run_id!=run{return Err(invalid().into())}cfg
  }else{
   let cfg=Config{schema:1,run_id:run,mode,commit:std::env::var("DAKZO_DASHBOARD_COMMIT")?,
    source_sha256:std::env::var("DAKZO_DASHBOARD_SOURCE_SHA256")?,helper_sha256:std::env::var("DAKZO_DASHBOARD_HELPER_SHA256")?};
   if !cfg.valid(){return Err(invalid().into())}
   cfg.fixture()?;
   // Fresh directory is the one-shot claim. No restart can arm this run.
   fs::create_dir(&dir)?;plain(&dir,true)?;write_new(&dir.join("config.json"),&serde_json::to_vec_pretty(&cfg)?)?;cfg
  };
  let dbpath=dir.join("dashboard.sqlite");let lockpath=dir.join("controller-lock.sqlite");
  for p in [&dbpath,&lockpath,&dir.join("dashboard.sqlite-wal"),&dir.join("dashboard.sqlite-shm")]{regular_or_absent(p)?;}
  if review{plain(&dbpath,false)?;}
  let guard=supervisor::acquire(&lockpath)?;
  let mut db=Connection::open(&dbpath)?;init(&mut db)?;db.busy_timeout(Duration::from_millis(200))?;
  supervisor::recover_startup(&mut db)?;
  Ok(Some(Self{cfg,dir,db,_guard:guard,armed:!review,review_only:review,host:None,error:None}))
 }
 pub(crate) fn start(&mut self,run:&str,generation:i64)->R<()>{
  if !self.armed||self.review_only||self.host.is_some()||run!=self.cfg.run_id||generation!=0{return Err(invalid().into())}
  self.armed=false; // even failure consumes the in-memory authorization
  let result=(||->R<()>{
   self.cfg.fixture()?;
   let fence=prepare(&mut self.db,&self.cfg,generation)?;
   sent(&mut self.db,&self.cfg,&fence)?;
   self.host=Some(Host::start(&self.cfg,&self.dir,fence)?);Ok(())
  })();
  if result.is_err(){self.fail_closed("Launch rejected or uncertain; inspect retained evidence")}
  result
 }
 fn fail_closed(&mut self,message:&str){
  self.armed=false;
  if let Some(mut host)=self.host.take(){host.signal("shutdown");drop(host)}
  let _=supervisor::emergency_stop(&mut self.db);
  self.error=Some(message.to_owned());
 }
 pub(crate) fn poll(&mut self){
  if self.host.is_none(){return}
  let result=(||->R<()>{
   let host=self.host.as_mut().ok_or_else(invalid)?;
   if let Some(status)=host.child.try_wait()?{
    let host=self.host.take().ok_or_else(invalid)?;self.finish(host,status)?;
   }else if host.clock.elapsed()>HOST_LIMIT{return Err(invalid().into())}
   Ok(())
  })();
  if result.is_err(){self.fail_closed("Native result or journal uncertain; fixture/logs retained for review")}
 }
 pub(crate) fn stop(&mut self)->R<()>{self.stop_inner("ui")}
 fn stop_inner(&mut self,origin:&'static str)->R<()>{
  if self.review_only{return Ok(())}
  self.armed=false;
  // Signal the independent pipe BEFORE a potentially blocked SQLite write.
  // A failed durable stop must not prevent the physical stop attempt.
  if let Some(host)=self.host.as_mut(){host.signal(origin)}
  let durable=supervisor::emergency_stop(&mut self.db);
  let result=(||->R<()>{
   if let Some(mut host)=self.host.take(){
    let deadline=host.stop_at.ok_or_else(invalid)?+STOP_LIMIT;
    let status=host.wait(deadline)?;
    if durable.is_err(){return Err(invalid().into())}
    self.finish(host,status)?;
   }
   durable?;
   Ok(())
  })();
  if result.is_err(){self.fail_closed("Stop confirmation unavailable; no further launch permitted")}
  result
 }
 fn finish(&mut self,host:Host,status:ExitStatus)->R<()>{
  let elapsed=host.clock.elapsed().as_millis() as u64;
  let latency=host.stop_at.map(|s|s.elapsed().as_millis() as u64);
  let lines=host.lines()?;let native=native_result(&lines,&self.cfg.mode).ok_or_else(invalid)?;
  if !status.success()||elapsed>30000{return Err(invalid().into())}
  let count=native.reason=="count"&&host.stop_at.is_none()&&!supervisor::status(&self.db)?.stop_latched;
  if !count&&!supervisor::status(&self.db)?.stop_latched{supervisor::emergency_stop(&mut self.db)?;}
  self.cfg.fixture()?;
  let root=self.cfg.root();let mut removed=false;
  for _ in 0..5{
   if fs::remove_dir_all(&root).is_ok()||!root.exists(){removed=!root.exists();if removed{break}}
   std::thread::sleep(Duration::from_millis(100));
  }
  if !removed{return Err(invalid().into())}
  let e=Evidence{schema:1,scope:"one-shot synthetic dashboard lab only".into(),config:self.cfg.clone(),task_id:self.cfg.task(),
   host_pid:host.child.id(),worker_pid:native.pid,native_exit:0,native_output:lines,reason:native.reason.clone(),
   fixture_before:FIXTURE_HASH.into(),fixture_after:FIXTURE_HASH.into(),fixture_cleanup:true,profile_cleanup:true,
   stop_requested:host.stop_at.is_some(),stop_origin:host.stop_origin.map(str::to_owned),stop_latency_ms:latency,
   stop_confirmed:host.stop_origin==Some("ui")&&host.stop_sent&&native.reason=="stop"&&latency.is_some_and(|n|n<=2000),
   count:if count{Some(3)}else{None},termination_confirmed:true,elapsed_ms:elapsed};
  commit_report(&mut self.db,&self.dir,&self.cfg,&host.fence,&e)
 }
 fn read_evidence(&self)->R<Option<(Evidence,String)>>{read_report(&self.db,&self.dir,&self.cfg)}
 pub(crate) fn view(&self)->R<View>{
  let s=supervisor::status(&self.db)?;let id=self.cfg.task();
  let row:Option<(String,Option<String>)>=self.db.query_row("SELECT t.state,o.state FROM tasks t LEFT JOIN operations o ON o.project_id=t.project_id AND o.task_id=t.id WHERE t.project_id=?1 AND t.id=?2",params![PROJECT,id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
  let mut error=self.error.clone();
  let evidence=match self.read_evidence(){Ok(e)=>e,Err(_)=>{error=Some("Evidence integrity rejected".into());None}};
  let (e,digest)=match evidence.as_ref(){Some((e,d))=>(Some(e),Some(d.clone())),None=>(None,None)};
  let (mut worker,mut host_pid,mut worker_pid)=("NOT_STARTED".to_owned(),None,None);
  if let Some(host)=self.host.as_ref(){
   host_pid=Some(host.child.id());
   worker="STARTING".into();
   if let Ok(lines)=host.lines(){
    worker_pid=lines.first().and_then(|s|pid_line(s));
    if self.cfg.mode=="hold"&&lines.get(2).is_some_and(|s|s=="dashboard_worker_alive=1")&&
       !lines.iter().any(|s|s.starts_with("dashboard_reason=")){worker="LIVE_OBSERVED".into()}
   }
  }else if let Some(e)=e{worker="EXIT_CONFIRMED".into();host_pid=Some(e.host_pid);worker_pid=Some(e.worker_pid)}
  else if row.is_some(){worker="TERMINATION_UNCONFIRMED".into()}
  let task_state=row.as_ref().map(|r|r.0.clone()).unwrap_or_else(||"NOT_STARTED".into());
  let count=e.and_then(|x|x.count).filter(|_|task_state=="COMPLETED");
  let operation_state=row.as_ref().and_then(|r|r.1.clone());
  let consistent=e.is_some_and(|x|if x.count.is_some(){task_state=="COMPLETED"&&operation_state.as_deref()==Some("CONFIRMED")&&s.unresolved_operations==0}else{task_state=="RECOVERING"&&operation_state.as_deref()==Some("UNKNOWN")&&s.unresolved_operations==1})&&s.stop_latched&&s.active_leases==0;
  if e.is_some()&&!consistent{worker="TERMINATION_UNCONFIRMED".into();error=Some("Evidence and journal state disagree".into())}
  Ok(View{run_id:self.cfg.run_id.clone(),mode:self.cfg.mode.clone(),review_only:self.review_only,
   can_start:self.armed&&!self.review_only&&row.is_none()&&s.stop_latched&&s.stop_generation==0&&error.is_none(),
   task_id:row.as_ref().map(|_|id),task_state:if task_state=="COMPLETED"&&!consistent{"UNVERIFIED".into()}else{task_state},
   operation_state,worker_state:worker,host_pid,worker_pid,stop_latched:s.stop_latched,stop_generation:s.stop_generation,
   active_leases:s.active_leases,unresolved_operations:s.unresolved_operations,termination_confirmed:consistent,
   stop_confirmed:consistent&&e.is_some_and(|x|x.stop_confirmed),stop_latency_ms:if consistent{e.and_then(|x|x.stop_latency_ms)}else{None},termination_reason:if consistent{e.map(|x|x.reason.clone())}else{None},
   file_count:if consistent{count}else{None},evidence_sha256:if consistent{digest}else{None},evidence_verified:consistent,error})
 }
 pub(crate) fn shutdown(&mut self){if self.host.is_some(){let _=self.stop_inner("shutdown");}self.armed=false;}
}
impl Drop for Dashboard{fn drop(&mut self){self.shutdown()}}
fn commit_report(db:&mut Connection,dir:&Path,cfg:&Config,f:&Fence,e:&Evidence)->R<()>{
  if !e.valid(cfg){return Err(invalid().into())}
  let count=e.count.is_some();
  let bytes=serde_json::to_vec_pretty(e)?;
  if bytes.len() as u64>MAX_REPORT{return Err(invalid().into())}
  let relative="dashboard-evidence.json";write_new(&dir.join(relative),&bytes)?;
  let digest=sha(&bytes);let id=cfg.task();
  let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
  let ts=now(&t)?;
  if count{fence(&t,cfg,f)?;}
  t.execute("INSERT INTO artifacts(project_id,id,sha256,relative_path,size_bytes,media_type,classification,created_utc) VALUES(?1,?2,?3,?4,?5,'application/json','SYNTHETIC',?6)",params![PROJECT,id,digest,relative,bytes.len() as i64,ts])?;
  if count{
   one(t.execute("UPDATE operations SET state='CONFIRMED',external_ref='native-count:3',evidence_ref=?2 WHERE project_id=?1 AND id=?2 AND state='SENT'",params![PROJECT,id])?)?;
   one(t.execute("UPDATE leases SET active=0 WHERE project_id=?1 AND task_id=?2 AND active=1",params![PROJECT,id])?)?;
   one(t.execute("UPDATE tasks SET state='VERIFYING',state_version=4,updated_utc=?3 WHERE project_id=?1 AND id=?2 AND state='RUNNING' AND state_version=3",params![PROJECT,id,ts])?)?;
   one(t.execute("UPDATE task_attempts SET ended_utc=?3,outcome='VERIFIED' WHERE project_id=?1 AND task_id=?2 AND ended_utc IS NULL",params![PROJECT,id,ts])?)?;
   one(t.execute("UPDATE tasks SET state='COMPLETED',state_version=5,updated_utc=?3 WHERE project_id=?1 AND id=?2 AND state='VERIFYING' AND state_version=4",params![PROJECT,id,ts])?)?;
   one(t.execute("UPDATE supervisor_state SET stop_latched=1 WHERE singleton=1 AND boot_id=?1 AND stop_generation=?2",params![f.boot,f.generation])?)?;
  }else{
   let row:(String,String,i64)=t.query_row("SELECT t.state,o.state,l.active FROM tasks t JOIN operations o ON o.project_id=t.project_id AND o.task_id=t.id JOIN leases l ON l.project_id=t.project_id AND l.task_id=t.id WHERE t.project_id=?1 AND t.id=?2",params![PROJECT,id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
   if row!=("RECOVERING".into(),"UNKNOWN".into(),0){return Err(invalid().into())}
  }
  event(&t,&id,if count{"DASHBOARD_COMPLETED"}else{"DASHBOARD_TERMINATION_OBSERVED"},serde_json::json!({"evidence_sha256":digest,"reason":e.reason,"stop_confirmed":e.stop_confirmed,"synthetic_only":true}))?;
  t.commit()?;
  if read_report(db,dir,cfg)?.is_none(){return Err(invalid().into())}
  Ok(())
 }
fn read_report(db:&Connection,dir:&Path,cfg:&Config)->R<Option<(Evidence,String)>>{
  let row:Option<(String,String,i64)>=db.query_row("SELECT sha256,relative_path,size_bytes FROM artifacts WHERE project_id=?1 AND id=?2",params![PROJECT,cfg.task()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
  let Some((digest,relative,size))=row else{return Ok(None)};
  if !hash_ok(&digest)||relative!="dashboard-evidence.json"||size<=0||size as u64>MAX_REPORT{return Err(invalid().into())}
  let raw=bounded(&dir.join(relative),MAX_REPORT)?;
  if raw.len() as i64!=size||sha(&raw)!=digest{return Err(invalid().into())}
  let e:Evidence=serde_json::from_slice(&raw)?;
  if !e.valid(cfg){return Err(invalid().into())}
  let event_name=if e.count.is_some(){"DASHBOARD_COMPLETED"}else{"DASHBOARD_TERMINATION_OBSERVED"};
  let mut events=db.prepare("SELECT v.created_utc,v.correlation_id,v.prev_hash,v.payload_hash,v.event_hash,p.redacted_payload FROM events v JOIN event_payloads p ON p.sequence=v.sequence WHERE v.project_id=?1 AND v.task_id=?2 AND v.event_type=?3")?;
  let mut rows=events.query(params![PROJECT,cfg.task(),event_name])?;
  let row=rows.next()?.ok_or_else(invalid)?;
  let (ts,correlation,prev,ph,eh,payload):(String,String,String,String,String,String)=(row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?);
  if rows.next()?.is_some()||ph!=hash(&payload)||eh!=hash(&serde_json::json!(["dashboard-lab-v1",PROJECT,cfg.task(),event_name,ts,correlation,prev,ph]).to_string())||
     payload!=serde_json::json!({"evidence_sha256":digest,"reason":e.reason,"stop_confirmed":e.stop_confirmed,"synthetic_only":true}).to_string(){return Err(invalid().into())}
  Ok(Some((e,digest)))
 }

#[cfg(test)]
mod tests{
 use super::*;
 fn cfg()->Config{Config{schema:1,run_id:"2b18d24dbebd4c858e38af4c2f57a8a8".into(),mode:"hold".into(),commit:"a".repeat(40),source_sha256:"b".repeat(64),helper_sha256:"c".repeat(64)}}
 #[test]fn one_shot_consent_fence_and_durable_stop(){
  let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();let cfg=cfg();
  assert!(cfg.valid());assert!(prepare(&mut db,&cfg,1).is_err());
  let f=prepare(&mut db,&cfg,0).unwrap();assert!(prepare(&mut db,&cfg,0).is_err());
  sent(&mut db,&cfg,&f).unwrap();assert!(sent(&mut db,&cfg,&f).is_err());
  assert_eq!(db.query_row("SELECT state FROM approvals",[],|r|r.get::<_,String>(0)).unwrap(),"CONSUMED");
  let s=supervisor::emergency_stop(&mut db).unwrap();assert!(s.stop_latched);assert_eq!(s.active_leases,0);assert_eq!(s.unresolved_operations,1);
  assert!(sent(&mut db,&cfg,&f).is_err());assert!(prepare(&mut db,&cfg,0).is_err());
  init(&mut db).unwrap();supervisor::recover_startup(&mut db).unwrap();assert!(prepare(&mut db,&cfg,0).is_err());
  assert_eq!(db.query_row("SELECT state FROM tasks",[],|r|r.get::<_,String>(0)).unwrap(),"RECOVERING");
 }
 #[test]fn completion_readback_and_tamper_rejection(){
  let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();let mut cfg=cfg();cfg.mode="count".into();
  let f=prepare(&mut db,&cfg,0).unwrap();sent(&mut db,&cfg,&f).unwrap();
  let dir=std::env::temp_dir().join(format!("dakzo-dashboard-test-{}",Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let lines=["dashboard_worker_pid=123","dashboard_token_job_verified=1","termination_exit_code=0xDA010003","termination_job_total=2","termination_job_active=0","termination_job_assigned=0","termination_job_listed=0","dashboard_reason=count","dashboard_worker_exited=1","profile_cleanup=0x00000000","dashboard_native_pass=1"].map(str::to_owned).to_vec();
  let e=Evidence{schema:1,scope:"one-shot synthetic dashboard lab only".into(),config:cfg.clone(),task_id:cfg.task(),host_pid:100,worker_pid:123,native_exit:0,native_output:lines,reason:"count".into(),fixture_before:FIXTURE_HASH.into(),fixture_after:FIXTURE_HASH.into(),fixture_cleanup:true,profile_cleanup:true,stop_requested:false,stop_origin:None,stop_latency_ms:None,stop_confirmed:false,count:Some(3),termination_confirmed:true,elapsed_ms:50};
  commit_report(&mut db,&dir,&cfg,&f,&e).unwrap();
  assert_eq!(db.query_row("SELECT state FROM tasks",[],|r|r.get::<_,String>(0)).unwrap(),"COMPLETED");
  assert_eq!(db.query_row("SELECT state FROM operations",[],|r|r.get::<_,String>(0)).unwrap(),"CONFIRMED");
  assert_eq!(supervisor::status(&db).unwrap().unresolved_operations,0);
  init(&mut db).unwrap();supervisor::recover_startup(&mut db).unwrap();
  assert_eq!(read_report(&db,&dir,&cfg).unwrap().unwrap().0.count,Some(3));
  fs::write(dir.join("dashboard-evidence.json"),b"tampered").unwrap();
  assert!(read_report(&db,&dir,&cfg).is_err());fs::remove_dir_all(&dir).unwrap();
 }
 #[test]fn native_evidence_requires_exact_reason_and_empty_job(){
  let mut l=["dashboard_worker_pid=123","dashboard_token_job_verified=1","dashboard_worker_alive=1","termination_exit_code=0xDA030003","termination_job_total=2","termination_job_active=0","termination_job_assigned=0","termination_job_listed=0","dashboard_reason=stop","dashboard_worker_exited=1","profile_cleanup=0x00000000","dashboard_native_pass=1"].map(str::to_owned).to_vec();
  assert_eq!(native_result(&l,"hold"),Some(Native{pid:123,reason:"stop".into()}));
  assert!(native_result(&l,"count").is_none());
  l[6]="termination_job_assigned=1".into();assert!(native_result(&l,"hold").is_none());
  l[6]="termination_job_assigned=0".into();l[8]="dashboard_reason=disconnect".into();assert!(native_result(&l,"hold").is_none());
 }
}
