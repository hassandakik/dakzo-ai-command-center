//! Fail-closed supervisor for the synthetic preview. No worker launch or resume API.
use rusqlite::{params,Connection,Transaction,TransactionBehavior};
use serde::{Deserialize,Serialize};
use std::{path::Path,time::Duration};
use uuid::Uuid;
use super::{hash,now,PROJECT};

#[derive(Debug,Serialize,Deserialize)]
pub(crate) struct Status {
    pub stop_latched: bool,
    pub stop_generation: i64,
    pub dispatch_allowed: bool,
    pub active_leases: i64,
    pub unresolved_operations: i64,
    pub controller_pid: u32,
}

pub(crate) fn status(db:&Connection)->rusqlite::Result<Status>{
    let (latch,generation):(i64,i64)=db.query_row("SELECT stop_latched,stop_generation FROM supervisor_state WHERE singleton=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    Ok(Status{stop_latched:latch==1,stop_generation:generation,dispatch_allowed:false,
        active_leases:db.query_row("SELECT count(*) FROM leases WHERE active=1",[],|r|r.get(0))?,
        unresolved_operations:db.query_row("SELECT count(*) FROM operations WHERE state IN('PREPARED','SENT','UNKNOWN')",[],|r|r.get(0))?,
        controller_pid:std::process::id()})
}

// The separate lock database is a cooperative single-controller guard, not an ACL.
// SQLite releases its transaction lock on process death. Never delete the lock file.
pub(crate) fn acquire(path:&Path)->rusqlite::Result<Connection>{
    let db=Connection::open(path)?;
    db.busy_timeout(Duration::from_millis(500))?;
    db.execute_batch("PRAGMA journal_mode=DELETE; BEGIN EXCLUSIVE;")?;
    Ok(db)
}

#[derive(Default,Serialize)]
struct Quarantine { tasks:usize,leases:usize,attempts:usize,operations:usize }
impl Quarantine{
    fn changed(&self)->bool{self.tasks!=0||self.leases!=0||self.attempts!=0||self.operations!=0}
}

// This is database reconciliation, NOT proof that a worker or external
// operation has stopped. No replay, no terminal-success or cancellation claim.
fn quarantine(t:&Transaction<'_>)->rusqlite::Result<Quarantine>{
    let ts=now(t)?;
    let tasks=t.execute("UPDATE tasks SET state='RECOVERING',state_version=state_version+1,
        blocker_code='INTERRUPTED_WORK_REVIEW_REQUIRED',updated_utc=?1
        WHERE state NOT IN('COMPLETED','CANCELLED','FAILED','RECOVERING','CANCEL_PENDING_RECONCILIATION')
        AND (state IN('RUNNING','VERIFYING','REVIEWING')
          OR EXISTS(SELECT 1 FROM operations o WHERE o.project_id=tasks.project_id AND o.task_id=tasks.id AND o.state IN('PREPARED','SENT','UNKNOWN'))
          OR EXISTS(SELECT 1 FROM leases l WHERE l.project_id=tasks.project_id AND l.task_id=tasks.id AND l.active=1)
          OR EXISTS(SELECT 1 FROM task_attempts a WHERE a.project_id=tasks.project_id AND a.task_id=tasks.id AND a.ended_utc IS NULL))",[&ts])?;
    let operations=t.execute("UPDATE operations SET state='UNKNOWN' WHERE state IN('PREPARED','SENT')",[])?;
    let leases=t.execute("UPDATE leases SET active=0 WHERE active=1",[])?;
    let attempts=t.execute("UPDATE task_attempts SET ended_utc=?1,outcome='UNKNOWN' WHERE ended_utc IS NULL",[&ts])?;
    Ok(Quarantine{tasks,leases,attempts,operations})
}

fn record(t:&Transaction<'_>,name:&str,s:&Status,q:&Quarantine)->rusqlite::Result<()>{
    let ts=now(t)?;
    let correlation=Uuid::new_v4().to_string();
    let payload=serde_json::json!({"stop_generation":s.stop_generation,"dispatch_allowed":false,
        "active_leases":s.active_leases,"unresolved_operations":s.unresolved_operations,
        "quarantined":q,"process_termination_confirmed":false}).to_string();
    let payload_hash=hash(&payload);
    let prev:String=t.query_row("SELECT COALESCE((SELECT event_hash FROM events ORDER BY sequence DESC LIMIT 1),printf('%064d',0))",[],|r|r.get(0))?;
    let event_hash=hash(&serde_json::json!(["preview-supervisor-v2",PROJECT,name,ts,correlation,prev,payload_hash]).to_string());
    t.execute("INSERT INTO events(project_id,task_id,event_type,created_utc,correlation_id,prev_hash,payload_hash,event_hash) VALUES(?1,NULL,?2,?3,?4,?5,?6,?7)",params![PROJECT,name,ts,correlation,prev,payload_hash,event_hash])?;
    t.execute("INSERT INTO event_payloads(sequence,redacted_payload) VALUES(?1,?2)",params![t.last_insert_rowid(),payload])?;
    Ok(())
}

pub(crate) fn recover_startup(db:&mut Connection)->rusqlite::Result<Status>{
    // Called under the exclusive controller lock, after init has latched stop.
    let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !status(&t)?.stop_latched{return Err(rusqlite::Error::InvalidQuery)}
    let q=quarantine(&t)?;
    if q.changed(){
        if t.execute("UPDATE supervisor_state SET stop_generation=stop_generation+1 WHERE singleton=1 AND stop_latched=1",[])?!=1{return Err(rusqlite::Error::InvalidQuery)}
    }
    let s=status(&t)?;
    if q.changed(){record(&t,"STARTUP_RECOVERY",&s,&q)?}
    t.commit()?;
    Ok(s)
}

pub(crate) fn emergency_stop(db:&mut Connection)->rusqlite::Result<Status>{
    let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed=t.execute("UPDATE supervisor_state SET stop_latched=1,stop_generation=stop_generation+1 WHERE singleton=1",[])?;
    if changed!=1{return Err(rusqlite::Error::InvalidQuery)}
    let q=quarantine(&t)?;
    let s=status(&t)?;
    record(&t,"EMERGENCY_STOP",&s,&q)?;
    t.commit()?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::init;
    #[test]fn stop_is_persisted_and_audited(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let before=status(&db).unwrap();
        assert!(before.stop_latched&&!before.dispatch_allowed);
        let first=emergency_stop(&mut db).unwrap();
        let second=emergency_stop(&mut db).unwrap();
        assert_eq!(first.stop_generation,before.stop_generation+1);
        assert_eq!(second.stop_generation,first.stop_generation+1);
        assert!(second.stop_latched&&!second.dispatch_allowed);
        assert_eq!(db.query_row("SELECT count(*) FROM events WHERE event_type='EMERGENCY_STOP'",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        assert_eq!(db.query_row("SELECT count(*) FROM events a JOIN events b ON a.event_hash=b.prev_hash",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        init(&mut db).unwrap();
        assert_eq!(status(&db).unwrap().stop_generation,second.stop_generation);
    }
    // Construct interrupted work using the actual schema and intent guards.
    fn interrupted(db:&mut Connection,id:&str,sent:bool){
        let ts=now(db).unwrap();
        db.execute("UPDATE supervisor_state SET stop_latched=0 WHERE singleton=1",[]).unwrap();
        let boot:String=db.query_row("SELECT boot_id FROM supervisor_state WHERE singleton=1",[],|r|r.get(0)).unwrap();
        db.execute("INSERT INTO tasks(project_id,id,plan_id,plan_revision,kind,state,epoch,state_version,created_utc,updated_utc,max_attempts,max_runtime_ms) VALUES(?1,?2,'preview',1,'SYNTHETIC_FILE_COUNT','RUNNING',1,3,?3,?3,1,45000)",params![PROJECT,id,ts]).unwrap();
        db.execute("INSERT INTO task_attempts(project_id,task_id,attempt_no,epoch,worker_id,started_utc) VALUES(?1,?2,1,1,'test',?3)",params![PROJECT,id,ts]).unwrap();
        db.execute("INSERT INTO leases(project_id,task_id,attempt_no,epoch,boot_id,expires_tick,heartbeat_tick,active) VALUES(?1,?2,1,1,?3,45000,0,1)",params![PROJECT,id,boot]).unwrap();
        db.execute("INSERT INTO operations(project_id,id,task_id,epoch,actor,endpoint,idempotency_key,request_hash,expected_revision,policy_version,state,created_utc) VALUES(?1,?2,?2,1,'test','synthetic_sink',?2,?3,'fixture-v1',1,'PREPARED',?4)",params![PROJECT,id,hash(crate::MANIFEST),ts]).unwrap();
        if sent{db.execute("UPDATE operations SET state='SENT' WHERE id=?1",[id]).unwrap();}
    }
    fn assert_quarantined(db:&Connection,id:&str){
        let row:(String,String,i64,String,i64)=db.query_row("SELECT t.state,o.state,l.active,a.outcome,t.state_version FROM tasks t JOIN operations o ON o.project_id=t.project_id AND o.task_id=t.id JOIN leases l ON l.project_id=t.project_id AND l.task_id=t.id JOIN task_attempts a ON a.project_id=t.project_id AND a.task_id=t.id WHERE t.id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap();
        assert_eq!(row,("RECOVERING".into(),"UNKNOWN".into(),0,"UNKNOWN".into(),4));
        assert!(db.execute("UPDATE operations SET state='SENT' WHERE id=?1",[id]).is_err());
        assert!(db.execute("UPDATE leases SET active=1 WHERE task_id=?1",[id]).is_err());
    }
    #[test]fn startup_quarantines_interrupted_work_once(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let prepared=Uuid::new_v4().to_string();let sent=Uuid::new_v4().to_string();
        interrupted(&mut db,&prepared,false);interrupted(&mut db,&sent,true);
        let blocked=crate::submit(&mut db,&Uuid::new_v4().to_string()).unwrap();
        init(&mut db).unwrap();
        let first=recover_startup(&mut db).unwrap();
        assert!(first.stop_latched&&!first.dispatch_allowed);
        assert_eq!((first.active_leases,first.unresolved_operations),(0,2));
        assert_quarantined(&db,&prepared);assert_quarantined(&db,&sent);
        assert_eq!(db.query_row("SELECT state FROM tasks WHERE id=?1",[&blocked],|r|r.get::<_,String>(0)).unwrap(),"BLOCKED");
        init(&mut db).unwrap();
        let second=recover_startup(&mut db).unwrap();
        assert_eq!(second.stop_generation,first.stop_generation);
        assert_eq!(db.query_row("SELECT count(*) FROM events WHERE event_type='STARTUP_RECOVERY'",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    }
    #[test]fn emergency_stop_marks_sent_unknown_not_cancelled(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let id=Uuid::new_v4().to_string();interrupted(&mut db,&id,true);
        let s=emergency_stop(&mut db).unwrap();assert!(s.stop_latched&&!s.dispatch_allowed);
        assert_eq!((s.active_leases,s.unresolved_operations),(0,1));
        assert_quarantined(&db,&id);
        let payload:String=db.query_row("SELECT redacted_payload FROM event_payloads",[],|r|r.get(0)).unwrap();
        let payload:serde_json::Value=serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["process_termination_confirmed"],serde_json::Value::Bool(false));
    }
    #[test]fn recovery_refuses_unlatched_supervisor(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        db.execute("UPDATE supervisor_state SET stop_latched=0 WHERE singleton=1",[]).unwrap();
        assert!(recover_startup(&mut db).is_err());
    }
    #[test]fn exclusive_controller_guard(){
        let dir=std::env::temp_dir().join(format!("dakzo-lock-test-{}",Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path=dir.join("controller.lock.sqlite");
        let first=acquire(&path).unwrap();
        assert!(acquire(&path).is_err());
        drop(first);
        drop(acquire(&path).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
