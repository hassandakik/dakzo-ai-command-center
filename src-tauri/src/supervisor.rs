//! Fail-closed supervisor for the synthetic preview. No worker launch or resume API.
use rusqlite::{params,Connection,Transaction,TransactionBehavior};
use serde::{Deserialize,Serialize};
use std::{path::Path,time::Duration};
use uuid::Uuid;
use super::{hash,now,PROJECT};

#[derive(Debug,Serialize,Deserialize)]
pub(crate) struct Status {
    pub stop_latched: bool,
    pub stop_state: String,
    pub incident: Option<String>,
    pub stop_generation: i64,
    pub dispatch_allowed: bool,
    pub active_leases: i64,
    pub unresolved_operations: i64,
    pub controller_pid: u32,
}

pub(crate) fn status(db:&Connection)->rusqlite::Result<Status>{
    let (latch,generation):(i64,i64)=db.query_row("SELECT stop_latched,stop_generation FROM supervisor_state WHERE singleton=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let incident:Option<String>=db.query_row("SELECT (SELECT correlation_id FROM events WHERE task_id IS NULL AND event_type='EMERGENCY_STOP' ORDER BY sequence DESC LIMIT 1)",[],|r|r.get(0))?;
    Ok(Status{incident:incident.clone(),stop_state:if incident.is_some(){"EMERGENCY_STOPPED"}else{"STARTUP_DENY"}.to_owned(),stop_latched:latch==1,stop_generation:generation,dispatch_allowed:false,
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
    record_id(t,name,s,q,ts,&Uuid::new_v4().to_string())
}
fn record_id(t:&Transaction<'_>,name:&str,s:&Status,q:&Quarantine,ts:String,correlation:&str)->rusqlite::Result<()>{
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

// Phase 11C: verify retained audit bytes and links before exposing recovered
// state. This is corruption detection, not authentication against an attacker
// who can rewrite the entire database. Never make emergency stop depend on it.
const RECOVERY_MAX_EVENTS: i64 = 100_000;
const RECOVERY_MAX_EVENT_BYTES: i64 = 128 * 1024;
fn verify_recovery_audit(db: &Connection) -> rusqlite::Result<()> {
    let count: i64 = db.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
    let payload_count: i64 = db.query_row("SELECT count(*) FROM event_payloads", [], |r| r.get(0))?;
    if count > RECOVERY_MAX_EVENTS || count != payload_count {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let oversized: i64 = db.query_row("SELECT EXISTS(SELECT 1 FROM events WHERE
        length(CAST(project_id AS BLOB))>128 OR length(CAST(task_id AS BLOB))>128 OR
        length(CAST(event_type AS BLOB))>128 OR length(CAST(created_utc AS BLOB))>128 OR
        length(CAST(correlation_id AS BLOB))>128 OR length(CAST(prev_hash AS BLOB))!=64 OR
        length(CAST(payload_hash AS BLOB))!=64 OR length(CAST(event_hash AS BLOB))!=64)
        OR EXISTS(SELECT 1 FROM event_payloads WHERE length(CAST(redacted_payload AS BLOB))>?1)",
        [RECOVERY_MAX_EVENT_BYTES], |r| r.get(0))?;
    if oversized != 0 { return Err(rusqlite::Error::InvalidQuery); }
    let mut query = db.prepare("SELECT e.sequence,e.project_id,e.task_id,e.event_type,e.created_utc,
        e.correlation_id,e.prev_hash,e.payload_hash,e.event_hash,p.redacted_payload
        FROM events e LEFT JOIN event_payloads p ON p.sequence=e.sequence ORDER BY e.sequence")?;
    let mut rows = query.query([])?;
    let mut previous = "0".repeat(64);
    let mut last_sequence = 0_i64;
    let mut seen = 0_i64;
    let mut last_generation: Option<i64> = None;
    while let Some(row) = rows.next()? {
        let sequence: i64 = row.get(0)?;
        let project: String = row.get(1)?;
        let task: Option<String> = row.get(2)?;
        let name: String = row.get(3)?;
        let ts: String = row.get(4)?;
        let correlation: String = row.get(5)?;
        let prev: String = row.get(6)?;
        let payload_hash: String = row.get(7)?;
        let event_hash: String = row.get(8)?;
        let payload: String = row.get(9)?; // NULL/missing payload fails closed
        if sequence <= last_sequence || project != PROJECT || prev != previous || hash(&payload) != payload_hash {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let parsed = serde_json::from_str::<serde_json::Value>(&payload)
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        if task.is_none() {
            let generation = parsed["stop_generation"].as_i64()
                .filter(|n| *n > 0).ok_or(rusqlite::Error::InvalidQuery)?;
            if last_generation.is_some_and(|prev| prev.checked_add(1) != Some(generation)) {
                return Err(rusqlite::Error::InvalidQuery);
            }
            last_generation = Some(generation);
        }
        let valid = match task.as_deref() {
            None => matches!(name.as_str(), "STARTUP_RECOVERY" | "EMERGENCY_STOP") &&
                hash(&serde_json::json!(["preview-supervisor-v2",PROJECT,name,ts,correlation,prev,payload_hash]).to_string()) == event_hash,
            Some(id) => ["dashboard-lab-v1", "integration-test-v1"].iter().any(|domain|
                hash(&serde_json::json!([domain,PROJECT,id,name,ts,correlation,prev,payload_hash]).to_string()) == event_hash),
        };
        if !valid { return Err(rusqlite::Error::InvalidQuery); }
        previous = event_hash;
        last_sequence = sequence;
        seen += 1;
    }
    // Preserve pre-audit baselines. Once a supervisor event exists, the
    // mutable counter must agree with the retained history in this transaction.
    let current: i64 = db.query_row(
        "SELECT stop_generation FROM supervisor_state WHERE singleton=1", [], |r| r.get(0))?;
    if seen != count || current < 0 || last_generation.is_some_and(|n| n != current) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

// Verify within the same transaction as quarantine. UNKNOWN is deliberately
// unresolved: neither a successful effect nor evidence of worker termination.
fn verify_recovery_postconditions(db: &Connection) -> rusqlite::Result<()> {
    let remaining: i64 = db.query_row("SELECT
        EXISTS(SELECT 1 FROM tasks WHERE state IN('RUNNING','VERIFYING','REVIEWING')) OR
        EXISTS(SELECT 1 FROM operations WHERE state IN('PREPARED','SENT')) OR
        EXISTS(SELECT 1 FROM leases WHERE active=1) OR
        EXISTS(SELECT 1 FROM task_attempts WHERE ended_utc IS NULL)", [], |r| r.get(0))?;
    let s = status(db)?;
    if remaining != 0 || !s.stop_latched || s.dispatch_allowed || s.active_leases != 0 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

pub(crate) fn recover_startup(db:&mut Connection)->rusqlite::Result<Status>{
    // Called under the exclusive controller lock, after init has latched stop.
    let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !status(&t)?.stop_latched{return Err(rusqlite::Error::InvalidQuery)}
    verify_recovery_audit(&t)?;
    let q=quarantine(&t)?;
    if q.changed(){
        if t.execute("UPDATE supervisor_state SET stop_generation=stop_generation+1 WHERE singleton=1 AND stop_latched=1",[])?!=1{return Err(rusqlite::Error::InvalidQuery)}
    }
    let s=status(&t)?;
    if q.changed(){record(&t,"STARTUP_RECOVERY",&s,&q)?}
    verify_recovery_postconditions(&t)?;
    verify_recovery_audit(&t)?;
    t.commit()?;
    Ok(s)
}

pub(crate) fn emergency_stop(db:&mut Connection)->rusqlite::Result<Status>{
    stop_incident(db,&Uuid::new_v4().to_string())
}
pub(crate) fn stop_incident(db:&mut Connection,id:&str)->rusqlite::Result<Status>{
    let t=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let replay:bool=t.query_row("SELECT EXISTS(SELECT 1 FROM events WHERE task_id IS NULL AND event_type='EMERGENCY_STOP' AND correlation_id=?1)",[id],|r|r.get(0))?;
    let changed=t.execute("UPDATE supervisor_state SET stop_latched=1,stop_generation=stop_generation+?1 WHERE singleton=1",[if replay{0}else{1}])?;
    if changed!=1{return Err(rusqlite::Error::InvalidQuery)}
    let q=quarantine(&t)?;
    let mut s=status(&t)?;
    s.stop_state="EMERGENCY_STOPPED".into();
    s.incident=Some(id.to_owned());
    if !replay {record_id(&t,"EMERGENCY_STOP",&s,&q,now(&t)?,id)?;}
    t.commit()?;
    Ok(s)
}

#[cfg(test)]
mod tests {
    #[test]
    fn counter_regression_is_rejected_before_recovery() {
        let mut db = Connection::open_in_memory().unwrap();
        init(&mut db).unwrap();
        emergency_stop(&mut db).unwrap();
        let failure = db.execute("UPDATE supervisor_state SET stop_generation=0", []).unwrap_err();
        assert!(matches!(failure, rusqlite::Error::SqliteFailure(_, Some(ref reason))
            if reason == "stop generation regression"));
        assert_eq!(recover_startup(&mut db).unwrap().stop_generation, 1);
    }

    #[test]
    fn recovery_rejects_counter_drift_without_rewriting_history() {
        for edited in [0_i64, 1, 3] {
            let mut db = Connection::open_in_memory().unwrap();
            init(&mut db).unwrap();
            // Model a mixed snapshot at open. Build the two retained events
            // separately so the monotonic UPDATE trigger stays enabled.
            db.execute("UPDATE supervisor_state SET stop_generation=?1", [edited]).unwrap();
            let tx = db.transaction().unwrap();
            let mut retained = status(&tx).unwrap();
            for generation in [1_i64, 2] {
                retained.stop_generation = generation;
                record(&tx, "EMERGENCY_STOP", &retained, &Quarantine::default()).unwrap();
            }
            tx.commit().unwrap();
            assert!(recover_startup(&mut db).is_err());
            assert_eq!(status(&db).unwrap().stop_generation, edited);
            assert_eq!(db.query_row("SELECT count(*) FROM events WHERE event_type='EMERGENCY_STOP'",
                [], |r| r.get::<_,i64>(0)).unwrap(), 2);
        }
    }

    #[test]
    fn recovery_rejects_generation_gap_even_when_tail_matches() {
        let mut db = Connection::open_in_memory().unwrap();
        init(&mut db).unwrap();
        emergency_stop(&mut db).unwrap();
        db.execute("UPDATE supervisor_state SET stop_generation=9", []).unwrap();
        assert_eq!(emergency_stop(&mut db).unwrap().stop_generation, 10);
        assert!(recover_startup(&mut db).is_err());
    }

    #[test]
    fn ordinary_generation_is_not_an_emergency() {
        let mut db=Connection::open_in_memory().unwrap();
        init(&mut db).unwrap();
        db.execute("UPDATE supervisor_state SET stop_generation=8",[]).unwrap();
        assert_eq!(recover_startup(&mut db).unwrap().stop_state,"STARTUP_DENY");
        assert_eq!(emergency_stop(&mut db).unwrap().stop_state,"EMERGENCY_STOPPED");
        init(&mut db).unwrap();
        assert_eq!(recover_startup(&mut db).unwrap().stop_state,"EMERGENCY_STOPPED");
        assert!(crate::controller::StartupStatus::failed(crate::controller::StartupFailure::RecoveryValidationFailed).stop_state==Some("RECOVERY_BLOCKED"));
    }
    #[test]
    fn incident_replay_survives_ten_reopens() {
        let mut db=Connection::open_in_memory().unwrap();
        init(&mut db).unwrap();
        let id=Uuid::new_v4().to_string();
        for _ in 0..11 {
            init(&mut db).unwrap();
            recover_startup(&mut db).unwrap();
            assert_eq!(stop_incident(&mut db,&id).unwrap().stop_generation,1);
        }
        assert_eq!(db.query_row("SELECT count(*) FROM events WHERE event_type='EMERGENCY_STOP'",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        assert_eq!(emergency_stop(&mut db).unwrap().stop_generation,2);
    }
    use super::*;
    use crate::init;
    use rusqlite::OptionalExtension;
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

    // Corrupt payload, broken predecessor and a rehashed payload with stale
    // event digest all fail before recovery can mutate task state.
    #[test]
    fn recovery11c_rejects_corrupt_audit_before_quarantine() {
        for sql in [
            "UPDATE event_payloads SET redacted_payload='{}'",
            "UPDATE events SET prev_hash=printf('%064d',9)",
            "UPDATE events SET payload_hash=printf('%064d',9)",
            "DELETE FROM event_payloads",
        ] {
            let mut db=Connection::open_in_memory().unwrap(); init(&mut db).unwrap();
            emergency_stop(&mut db).unwrap();
            // The accepted schema may make the ledger immutable through
            // triggers. Fault injection deliberately removes only triggers on
            // these two tables in this disposable database.
            let triggers:Vec<String>={let mut s=db.prepare("SELECT name FROM sqlite_master WHERE type='trigger' AND tbl_name IN('events','event_payloads')").unwrap();let r=s.query_map([],|r|r.get(0)).unwrap();r.collect::<rusqlite::Result<Vec<_>>>().unwrap()};
            for name in triggers {db.execute_batch(&format!("DROP TRIGGER \"{}\"",name.replace('"',"\"\"").as_str())).unwrap();}
            db.execute_batch(sql).unwrap();
            let id=Uuid::new_v4().to_string();interrupted(&mut db,&id,true);init(&mut db).unwrap();
            let before=status(&db).unwrap();assert!(recover_startup(&mut db).is_err());
            let after=status(&db).unwrap();assert_eq!(before.stop_generation,after.stop_generation);
            assert!(after.stop_latched&&!after.dispatch_allowed);
            assert_eq!(db.query_row("SELECT state FROM operations WHERE id=?1",[&id],|r|r.get::<_,String>(0)).unwrap(),"SENT");
            // STOP is still allowed when the recovery audit check rejects.
            assert!(emergency_stop(&mut db).is_ok());assert_quarantined(&db,&id);
        }
    }
    #[test]
    fn recovery11c_valid_chain_and_idempotent_recovery() {
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        emergency_stop(&mut db).unwrap();verify_recovery_audit(&db).unwrap();
        let id=Uuid::new_v4().to_string();interrupted(&mut db,&id,true);init(&mut db).unwrap();
        let first=recover_startup(&mut db).unwrap();assert_quarantined(&db,&id);
        verify_recovery_postconditions(&db).unwrap();verify_recovery_audit(&db).unwrap();
        let second=recover_startup(&mut db).unwrap();assert_eq!(first.stop_generation,second.stop_generation);
        assert_eq!(db.query_row("SELECT count(*) FROM events WHERE event_type='STARTUP_RECOVERY'",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    }
    #[test]
    fn recovery11c_postconditions_detect_unreconciled_state() {
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        let id=Uuid::new_v4().to_string();interrupted(&mut db,&id,false);init(&mut db).unwrap();
        assert!(verify_recovery_postconditions(&db).is_err());
        recover_startup(&mut db).unwrap();verify_recovery_postconditions(&db).unwrap();
    }

    // Separate owner-only process-crash qualification. The helper has no
    // production entry point and only writes fixed, disposable fixture paths.
    use std::{fs, io::Write, path::PathBuf, process::{Child,Command,Stdio}, thread, time::Instant};
    use crate::security11a::{Action,Call,Denial,Family,Gate,Outcome,Scope};
    const RECOVERY_CASES: &[&str] = &["prepared","sent","uncommitted","recovery-transaction","intent-only","partial-intent","partial-receipt","completed-receipt"];
    const RECOVERY_TASK: &str = "11111111-1111-4111-8111-111111111111";
    const RECOVERY_KEY: &str = "22222222-2222-4222-8222-222222222222";
    const RECOVERY_ACTION: &str = "33333333444445558888999999999999";
    fn fixture_plain(p:&Path, directory:bool) {
        let m=fs::symlink_metadata(p).unwrap();assert!(!m.file_type().is_symlink());
        assert!(if directory {m.is_dir()} else {m.is_file()});
        #[cfg(windows)] {use std::os::windows::fs::MetadataExt;assert_eq!(m.file_attributes()&0x400,0);}
    }
    fn fixture_write(p:&Path,bytes:&[u8]) {
        let mut f=fs::OpenOptions::new().write(true).create_new(true).open(p).unwrap();
        f.write_all(bytes).unwrap();f.sync_all().unwrap();drop(f);
        fixture_plain(p,false);assert_eq!(fs::read(p).unwrap(),bytes);
    }
    fn fixture_stage()->(String,PathBuf) {
        assert!(cfg!(windows));
        let run=std::env::var("DAKZO_11C_RUN").unwrap();
        let id=Uuid::parse_str(&run).unwrap();assert_eq!(id.get_version_num(),4);assert_eq!(id.simple().to_string(),run);
        let temp=std::env::temp_dir();fixture_plain(&temp,true);
        let stage=temp.join(format!("D11C-{run}"));fixture_plain(&stage,true);
        let marker=stage.join("owner-plan.json");fixture_plain(&marker,false);
        let raw=fs::read_to_string(marker).unwrap();assert!(raw.len()<16384);
        assert_eq!(hash(&raw),std::env::var("DAKZO_11C_PLAN_SHA256").unwrap());
        let plan:serde_json::Value=serde_json::from_str(&raw).unwrap();
        assert_eq!(plan["schema"].as_u64(),Some(1));assert_eq!(plan["run_id"].as_str(),Some(run.as_str()));
        assert_eq!(plan["scope"],"fixed-disposable-recovery-tests-only");
        assert_eq!(plan["parent_report_sha256"],"bf8c1a029c56ee8d2a811263df31a701522b53eb62ca72c84e4a6f637bcaa08a");
        assert_eq!(plan["cases"],serde_json::json!(RECOVERY_CASES));
        (run,stage)
    }
    fn audit_call()->(Call,Scope) {
        let call=Call{action:Action::PatchApply,run_id:RECOVERY_ACTION.into(),generation:0,approval:Some("a".repeat(64))};
        let scope=Scope{family:Family::Patch,run_id:call.run_id.clone(),generation:0,stop_generation:0,approval:call.approval.clone()};(call,scope)
    }
    fn ready_and_hold(root:&Path)->! {
        fixture_write(&root.join("ready"),std::process::id().to_string().as_bytes());
        // Even if the test parent is lost, the harmless child has a finite
        // lifetime. No automatic retry or external effect exists in this test.
        thread::sleep(Duration::from_secs(90));panic!("recovery child was not terminated within the fixture deadline");
    }
    #[test]
    #[ignore = "internal fixed Phase 11C crash child, launched only by owner test"]
    fn recovery11c_crash_child() {
        let (_,stage)=fixture_stage();let case=std::env::var("DAKZO_11C_CASE").unwrap();assert!(RECOVERY_CASES.contains(&case.as_str()));
        let lab=stage.join("lab");fixture_plain(&lab,true);let root=lab.join(&case);fixture_plain(&root,true);
        assert!(!root.join("ready").exists());
        let _guard=acquire(&root.join("controller-lock.sqlite")).unwrap();
        // A partially written workspace is preserved rather than promoted.
        let workspace=root.join("workspace");fs::create_dir(&workspace).unwrap();
        fixture_write(&workspace.join("partial.tmp"),b"incomplete synthetic output\n");
        fixture_write(&workspace.join("owner.marker"),case.as_bytes());
        let mut db=Connection::open(root.join("fixture.sqlite")).unwrap();init(&mut db).unwrap();
        let blocked=crate::submit(&mut db,RECOVERY_KEY).unwrap();fixture_write(&root.join("blocked-id.txt"),blocked.as_bytes());
        match case.as_str() {
            "prepared"=>{interrupted(&mut db,RECOVERY_TASK,false);ready_and_hold(&root)},
            "sent"=>{interrupted(&mut db,RECOVERY_TASK,true);ready_and_hold(&root)},
            "uncommitted"=>{db.execute_batch("BEGIN IMMEDIATE").unwrap();interrupted(&mut db,RECOVERY_TASK,true);ready_and_hold(&root)},
            "recovery-transaction"=>{
                interrupted(&mut db,RECOVERY_TASK,true);init(&mut db).unwrap();
                let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).unwrap();
                let q=quarantine(&tx).unwrap();assert!(q.changed());
                tx.execute("UPDATE supervisor_state SET stop_generation=stop_generation+1 WHERE singleton=1",[]).unwrap();
                let s=status(&tx).unwrap();record(&tx,"STARTUP_RECOVERY",&s,&q).unwrap();
                verify_recovery_postconditions(&tx).unwrap();ready_and_hold(&root)
            },
            "partial-intent"=>{let audit=root.join("audit");fs::create_dir(&audit).unwrap();let journal=audit.join("security-11a-audit-v1");fs::create_dir(&journal).unwrap();fixture_write(&journal.join(format!("{RECOVERY_ACTION}-patch-apply.intent.json")),b"{\"body\":");ready_and_hold(&root)},
            "intent-only"|"partial-receipt"|"completed-receipt"=>{
                let audit=root.join("audit");fs::create_dir(&audit).unwrap();let (call,scope)=audit_call();let session=Uuid::new_v4().to_string();
                let mut gate=Gate::new(&session,Some(scope),Some(&audit),Instant::now());
                let pending=gate.begin(&call,&session,Some(0),true,Instant::now()).unwrap();
                if case=="partial-receipt" {fixture_write(&audit.join("security-11a-audit-v1").join(format!("{RECOVERY_ACTION}-patch-apply.receipt.json")),b"{\"body\":");}
                if case=="completed-receipt" {gate.finish(pending,Outcome::DispatchReturned).unwrap();}
                ready_and_hold(&root)
            },
            _=>unreachable!(),
        }
    }
    struct CrashChild(Child);
    impl Drop for CrashChild {fn drop(&mut self){if matches!(self.0.try_wait(),Ok(None)){let _=self.0.kill();let start=Instant::now();while start.elapsed()<Duration::from_secs(5){if !matches!(self.0.try_wait(),Ok(None)){break}thread::sleep(Duration::from_millis(20));}}}}
    fn quarantine_fixture_workspace(root:&Path,case:&str) {
        // Only the two exact benign fixture files; never recurse or delete
        // unknown material. This is not a general workspace cleanup API.
        let old=root.join("workspace");let new=root.join("quarantined-workspace");fixture_plain(&old,true);
        assert!(!new.exists());let mut names:Vec<_>=fs::read_dir(&old).unwrap().map(|r|r.unwrap().file_name().into_string().unwrap()).collect();names.sort();
        assert_eq!(names,vec!["owner.marker".to_string(),"partial.tmp".to_string()]);
        for (name,bytes) in [("owner.marker",case.as_bytes()),("partial.tmp",b"incomplete synthetic output\n".as_slice())] {let p=old.join(name);fixture_plain(&p,false);assert_eq!(fs::read(p).unwrap(),bytes);}
        fs::rename(&old,&new).unwrap();assert!(!old.exists());fixture_plain(&new,true);
        for (name,bytes) in [("owner.marker",case.as_bytes()),("partial.tmp",b"incomplete synthetic output\n".as_slice())] {let p=new.join(name);fixture_plain(&p,false);assert_eq!(fs::read(p).unwrap(),bytes);}
    }
    #[test]
    fn recovery11c_workspace_refuses_unknown_entry() {
        let root=std::env::temp_dir().join(format!("dakzo-11c-cleanup-{}",Uuid::new_v4()));
        fs::create_dir(&root).unwrap();let workspace=root.join("workspace");fs::create_dir(&workspace).unwrap();
        fixture_write(&workspace.join("owner.marker"),b"prepared");fixture_write(&workspace.join("partial.tmp"),b"incomplete synthetic output\n");fixture_write(&workspace.join("unexpected.txt"),b"preserve");
        let rejected=std::panic::catch_unwind(||quarantine_fixture_workspace(&root,"prepared"));
        assert!(rejected.is_err());assert!(workspace.is_dir());assert!(!root.join("quarantined-workspace").exists());assert_eq!(fs::read(workspace.join("unexpected.txt")).unwrap(),b"preserve");
        // Remove only files this test created after checking their contents.
        for name in ["owner.marker","partial.tmp","unexpected.txt"]{fs::remove_file(workspace.join(name)).unwrap();}fs::remove_dir(workspace).unwrap();fs::remove_dir(root).unwrap();
    }
    #[test]
    fn recovery11c_invalid_database_is_not_recreated() {
        let root=std::env::temp_dir().join(format!("dakzo-11c-corrupt-{}",Uuid::new_v4()));fs::create_dir(&root).unwrap();let path=root.join("fixture.sqlite");
        let bytes=vec![0x5a_u8;4096];fixture_write(&path,&bytes);
        match Connection::open(&path){Ok(mut db)=>{assert!(init(&mut db).is_err());drop(db);},Err(_)=>{}}
        assert_eq!(fs::read(&path).unwrap(),bytes);fs::remove_file(path).unwrap();fs::remove_dir(root).unwrap();
    }
    #[test]
    #[ignore = "explicit owner-confirmed Phase 11C disposable process crash matrix"]
    fn recovery11c_owner_crash_matrix() {
        let (run,stage)=fixture_stage();let lab=stage.join("lab");fs::create_dir(&lab).unwrap();
        for &case in RECOVERY_CASES {
            let root=lab.join(case);fs::create_dir(&root).unwrap();
            let out=fs::OpenOptions::new().write(true).create_new(true).open(root.join("child.stdout.log")).unwrap();
            let err=fs::OpenOptions::new().write(true).create_new(true).open(root.join("child.stderr.log")).unwrap();
            let mut cmd=Command::new(std::env::current_exe().unwrap());
            cmd.args(["supervisor::tests::recovery11c_crash_child","--ignored","--exact","--nocapture","--test-threads=1"])
                .current_dir(&root).stdin(Stdio::null()).stdout(Stdio::from(out)).stderr(Stdio::from(err)).env_clear();
            for key in ["SystemRoot","WINDIR","TEMP","TMP"] {if let Some(v)=std::env::var_os(key){cmd.env(key,v);}}
            cmd.env("DAKZO_11C_RUN",&run).env("DAKZO_11C_CASE",case).env("DAKZO_11C_PLAN_SHA256",std::env::var("DAKZO_11C_PLAN_SHA256").unwrap());
            let mut child=CrashChild(cmd.spawn().unwrap());let start=Instant::now();
            loop {assert!(child.0.try_wait().unwrap().is_none(),"child exited before crash point: {case}");if root.join("ready").is_file() {break}assert!(start.elapsed()<Duration::from_secs(30),"child did not reach crash point: {case}");thread::sleep(Duration::from_millis(25));}
            // File appears before its write completes: wait for its exact PID.
            while fs::read_to_string(root.join("ready")).unwrap_or_default()!=child.0.id().to_string() {assert!(start.elapsed()<Duration::from_secs(30));thread::sleep(Duration::from_millis(25));}
            let pid=child.0.id();let lock=root.join("controller-lock.sqlite");assert!(acquire(&lock).is_err());
            child.0.kill().unwrap();let killed=Instant::now();let exit=loop {if let Some(e)=child.0.try_wait().unwrap(){break e}assert!(killed.elapsed()<Duration::from_secs(10));thread::sleep(Duration::from_millis(25));};assert!(!exit.success());
            let guard=acquire(&lock).unwrap(); // same lock file, never delete
            let db_path=root.join("fixture.sqlite");fixture_plain(&db_path,false);
            let mut db=Connection::open(&db_path).unwrap();init(&mut db).unwrap();
            let before:Option<String>=db.query_row("SELECT state FROM operations WHERE id=?1",[RECOVERY_TASK],|r|r.get(0)).optional().unwrap();
            let expected=match case{"prepared"=>Some("PREPARED"),"sent"|"recovery-transaction"=>Some("SENT"),_=>None};assert_eq!(before.as_deref(),expected);
            assert_eq!(db.query_row("SELECT count(*) FROM events WHERE event_type='STARTUP_RECOVERY'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
            let first=recover_startup(&mut db).unwrap();assert!(first.stop_latched&&!first.dispatch_allowed);verify_recovery_postconditions(&db).unwrap();
            if expected.is_some(){assert_quarantined(&db,RECOVERY_TASK)}else{assert_eq!(db.query_row("SELECT count(*) FROM tasks WHERE id=?1",[RECOVERY_TASK],|r|r.get::<_,i64>(0)).unwrap(),0);}
            let blocked=fs::read_to_string(root.join("blocked-id.txt")).unwrap();assert_eq!(crate::submit(&mut db,RECOVERY_KEY).unwrap(),blocked);
            let generation=first.stop_generation;drop(db);drop(guard);
            // A separate connection and lock acquisition, not just a second
            // function call on the previous in-memory connection.
            let guard=acquire(&lock).unwrap();let mut db=Connection::open(&db_path).unwrap();init(&mut db).unwrap();let second=recover_startup(&mut db).unwrap();assert_eq!(second.stop_generation,generation);
            verify_recovery_audit(&db).unwrap();assert_eq!(crate::submit(&mut db,RECOVERY_KEY).unwrap(),blocked);
            let events:i64=db.query_row("SELECT count(*) FROM events WHERE event_type='STARTUP_RECOVERY'",[],|r|r.get::<_,i64>(0)).unwrap();assert_eq!(events,if expected.is_some(){1}else{0});
            let after:Option<String>=db.query_row("SELECT state FROM operations WHERE id=?1",[RECOVERY_TASK],|r|r.get(0)).optional().unwrap();
            assert_eq!(after.as_deref(),expected.map(|_|"UNKNOWN"));
            let mut journal_state="not-applicable";let mut replay_denied=false;
            if matches!(case,"intent-only"|"partial-intent"|"partial-receipt"|"completed-receipt") {
                let audit=root.join("audit");let (call,scope)=audit_call();let session=Uuid::new_v4().to_string();let mut gate=Gate::new(&session,Some(scope.clone()),Some(&audit),Instant::now());
                let available=gate.available(Some(0),Instant::now());assert_eq!(available,case=="completed-receipt");
                assert!(matches!(gate.begin(&call,&session,Some(0),true,Instant::now()),Err(Denial::ReplayOrAuditUnavailable)));replay_denied=true;
                if case!="completed-receipt" {let mut other=call.clone();other.run_id=Uuid::new_v4().simple().to_string();let mut other_scope=scope;other_scope.run_id=other.run_id.clone();let mut new=Gate::new(&session,Some(other_scope),Some(&audit),Instant::now());assert!(matches!(new.begin(&other,&session,Some(0),true,Instant::now()),Err(Denial::ReplayOrAuditUnavailable)));}
                journal_state=if available{"complete-pair-replay-denied"}else{"incomplete-fail-closed"};
            }
            let integrity:String=db.query_row("PRAGMA integrity_check",[],|r|r.get(0)).unwrap();assert_eq!(integrity,"ok");
            let busy:i64=db.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|r|r.get(0)).unwrap();assert_eq!(busy,0);drop(db);drop(guard);
            quarantine_fixture_workspace(&root,case);
            let receipt=serde_json::json!({"schema":1,"run_id":run,"case":case,"child_pid":pid,"child_exit_code":exit.code(),"child_terminated":true,"lock_excluded_while_alive":true,"lock_reacquired_after_exit":true,"operation_before":before,"operation_after":after,"startup_events":events,"second_recovery_generation_unchanged":true,"stop_latched":true,"dispatch_allowed":false,"duplicate_submission_same_id":true,"journal_state":journal_state,"replay_denied":replay_denied,"db_integrity":"ok","workspace_quarantined":true,"production_effects":false});
            fixture_write(&root.join("result.json"),serde_json::to_string_pretty(&receipt).unwrap().as_bytes());
            println!("phase11c_case={case},pass=1");
        }
        println!("phase11c_owner_crash_matrix_verified=1");
    }

}
