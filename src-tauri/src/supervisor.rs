//! Fail-closed supervisor for the synthetic preview. No worker launch or resume API.
use rusqlite::{params,Connection,TransactionBehavior};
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

pub(crate) fn emergency_stop(db:&mut Connection)->rusqlite::Result<Status>{
    let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed=t.execute("UPDATE supervisor_state SET stop_latched=1,stop_generation=stop_generation+1 WHERE singleton=1",[])?;
    if changed!=1{return Err(rusqlite::Error::InvalidQuery)}
    // Invalidate leases, but do not claim that previously dispatched effects were cancelled.
    t.execute("UPDATE leases SET active=0 WHERE active=1",[])?;
    let s=status(&t)?;
    let ts=now(&t)?;
    let correlation=Uuid::new_v4().to_string();
    let payload=serde_json::json!({"stop_generation":s.stop_generation,"dispatch_allowed":false,"active_leases":s.active_leases,"unresolved_operations":s.unresolved_operations}).to_string();
    let payload_hash=hash(&payload);
    let prev:String=t.query_row("SELECT COALESCE((SELECT event_hash FROM events ORDER BY sequence DESC LIMIT 1),printf('%064d',0))",[],|r|r.get(0))?;
    let event_hash=hash(&serde_json::json!(["preview-stop-v1",PROJECT,"EMERGENCY_STOP",ts,correlation,prev,payload_hash]).to_string());
    t.execute("INSERT INTO events(project_id,task_id,event_type,created_utc,correlation_id,prev_hash,payload_hash,event_hash) VALUES(?1,NULL,'EMERGENCY_STOP',?2,?3,?4,?5,?6)",params![PROJECT,ts,correlation,prev,payload_hash,event_hash])?;
    t.execute("INSERT INTO event_payloads(sequence,redacted_payload) VALUES(?1,?2)",params![t.last_insert_rowid(),payload])?;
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
