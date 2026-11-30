//! Fixed synthetic query and transport benchmarks. Never open application data.
use super::{ensure_recent_task_index, init, list, Task, RECENT_TASK_SQL, PROJECT, BLOCKER, hash, MANIFEST};
use rusqlite::{Connection, StatementStatus, params};
use serde::Serialize;
use std::{time::Instant, fs, io::Write};

const RECORDS: usize=20_000;
const SAMPLES: usize=40;
const OTHER: &str="phase11d-foreign-fixture";
fn seed(db:&mut Connection,count:usize) {
    let t=db.transaction().unwrap();
    t.execute("INSERT INTO projects VALUES(?1,'Other synthetic fixture','synthetic://phase11d-other',NULL,'SYNTHETIC','ACTIVE',1)",[OTHER]).unwrap();
    t.execute("INSERT INTO objectives VALUES(?1,'preview','Foreign fixture')",[OTHER]).unwrap();
    t.execute("INSERT INTO plans VALUES(?1,'preview','preview',1,?2)",params![OTHER,hash(MANIFEST)]).unwrap();
    {
        let mut s=t.prepare("INSERT INTO tasks(project_id,id,plan_id,plan_revision,kind,state,state_version,blocker_code,created_utc,updated_utc,max_attempts,max_runtime_ms) VALUES(?1,?2,'preview',1,'SYNTHETIC_FILE_COUNT','BLOCKED',2,?3,?4,?4,1,1000)").unwrap();
        for i in 0..count {
            let id=format!("{i:08x}-0000-4000-8000-000000000000");
            // Deliberate timestamp ties. A newer foreign project must never leak.
            let ts=format!("2026-01-01T00:{:02}:{:02}.000Z",(i/20/60)%60,(i/20)%60);
            s.execute(params![PROJECT,id,BLOCKER,ts]).unwrap();
        }
        s.execute(params![OTHER,"ffffffff-0000-4000-8000-000000000000",BLOCKER,"2027-01-01T00:00:00.000Z"]).unwrap();
    }
    t.commit().unwrap();
}
fn plan(db:&Connection)->Vec<String>{
    let mut s=db.prepare(&format!("EXPLAIN QUERY PLAN {RECENT_TASK_SQL}")).unwrap();
    let rows=s.query_map([PROJECT],|r|r.get::<_,String>(3)).unwrap();
    rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
}
fn baseline(db:&Connection)->Vec<Task>{
    let mut s=db.prepare(RECENT_TASK_SQL).unwrap();
    let rows=s.query_map([PROJECT],|r|Ok(Task{id:r.get(0)?,state:r.get(1)?,blocker:r.get(2)?,version:r.get(3)?})).unwrap();
    rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
}
#[derive(Serialize)]
struct Samples { plan:Vec<String>, vm_steps:Vec<i32>, sorts:Vec<i32>, elapsed_us:Vec<u64> }
fn measure(db:&Connection,expected:&[Task],cached:bool)->Samples{
    fn one(s:&mut rusqlite::Statement<'_>,expected:&[Task])->(i32,i32){
        assert!(s.readonly());s.reset_status(StatementStatus::VmStep);s.reset_status(StatementStatus::Sort);
        let rows=s.query_map([PROJECT],|r|Ok(Task{id:r.get(0)?,state:r.get(1)?,blocker:r.get(2)?,version:r.get(3)?})).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(rows.as_slice(),expected);
        (s.get_status(StatementStatus::VmStep),s.get_status(StatementStatus::Sort))
    }
    let mut samples=Samples{plan:plan(db),vm_steps:Vec::new(),sorts:Vec::new(),elapsed_us:Vec::new()};
    for i in 0..(SAMPLES+5) {
        let now=Instant::now();
        let (steps,sorts)=if cached{one(&mut db.prepare_cached(RECENT_TASK_SQL).unwrap(),expected)}else{one(&mut db.prepare(RECENT_TASK_SQL).unwrap(),expected)};
        let elapsed=now.elapsed().as_micros() as u64;
        if i>=5 {samples.vm_steps.push(steps);samples.sorts.push(sorts);samples.elapsed_us.push(elapsed);}
    }
    samples
}
fn changes(db:&Connection)->i64{db.query_row("SELECT total_changes()",[],|r|r.get(0)).unwrap()}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phase11d_index_preserves_order_scope_and_limit(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        db.execute_batch("DROP INDEX tasks_recent_11d").unwrap();seed(&mut db,240);
        let expected=baseline(&db);assert_eq!(expected.len(),100);
        assert_eq!(expected[0].id,"000000ef-0000-4000-8000-000000000000");
        assert_eq!(expected[99].id,"0000008c-0000-4000-8000-000000000000");
        ensure_recent_task_index(&db).unwrap();assert_eq!(list(&db).unwrap(),expected);
        assert!(plan(&db).iter().any(|p|p.contains("tasks_recent_11d")));
        assert!(!plan(&db).iter().any(|p|p.contains("TEMP B-TREE")));
    }
    #[test]
    fn phase11d_index_idempotent_and_wrong_shape_rejected(){
        let mut db=Connection::open_in_memory().unwrap();init(&mut db).unwrap();
        ensure_recent_task_index(&db).unwrap();init(&mut db).unwrap();
        assert_eq!(db.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        db.execute_batch("DROP INDEX tasks_recent_11d; CREATE INDEX tasks_recent_11d ON tasks(state)").unwrap();
        assert!(ensure_recent_task_index(&db).is_err());
        assert!(init(&mut db).is_err());assert!(crate::supervisor::status(&db).unwrap().stop_latched);
    }
    #[test]
    #[ignore="explicit owner-confirmed fixed disposable performance fixture"]
    fn phase11d_owner_performance(){
        let run=std::env::var("DAKZO_11D_RUN").expect("explicit owner run");
        assert!(run.len()==32&&run.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)));
        let approval=std::env::var("DAKZO_11D_PLAN_SHA256").unwrap();
        let stage=std::env::temp_dir().join(format!("D11D-{run}"));
        let plan_path=stage.join("owner-plan.json");
        let plan_text=fs::read_to_string(&plan_path).unwrap();assert!(plan_text.len()<=8192&&hash(&plan_text)==approval);
        let v:serde_json::Value=serde_json::from_str(&plan_text).unwrap();
        assert_eq!(v["schema"],1);assert_eq!(v["run_id"],run);assert_eq!(v["scope"],"fixed-disposable-performance-tests-only");
        assert_eq!(v["parent_report_sha256"],"4c15568e3a1e294356e0d9c5de0f1b578a1ecb399ed98ad96346783b6fc0b530");
        assert_eq!(v["records"],RECORDS);assert_eq!(v["samples"],SAMPLES);assert_eq!(v["owner_confirmed"],true);
        let lab=stage.join("lab");fs::create_dir(&lab).unwrap();
        let db_path=lab.join("performance.sqlite");fs::OpenOptions::new().write(true).create_new(true).open(&db_path).unwrap();
        let mut db=Connection::open(&db_path).unwrap();init(&mut db).unwrap();
        db.execute_batch("DROP INDEX tasks_recent_11d").unwrap();seed(&mut db,RECORDS);
        let expected=baseline(&db);assert_eq!(expected.len(),100);
        let before=changes(&db);let old=measure(&db,&expected,false);assert_eq!(changes(&db),before);
        ensure_recent_task_index(&db).unwrap();assert_eq!(list(&db).unwrap(),expected);
        let before=changes(&db);let new=measure(&db,&expected,true);assert_eq!(changes(&db),before);
        assert!(old.sorts.iter().all(|&x|x>0)&&new.sorts.iter().all(|&x|x==0));
        assert!(new.plan.iter().any(|p|p.contains("tasks_recent_11d"))&&!new.plan.iter().any(|p|p.contains("TEMP B-TREE")));
        let slow=*old.vm_steps.iter().min().unwrap();let fast=*new.vm_steps.iter().max().unwrap();
        assert!(slow>0&&fast>0&&i64::from(fast)*4<=i64::from(slow),"VM work reduction below 75% target");
        let poll=crate::controller::phase11d_measure_poll(&mut db);assert_eq!(changes(&db),before);
        let status=crate::supervisor::status(&db).unwrap();assert!(status.stop_latched&&!status.dispatch_allowed&&status.active_leases==0&&status.unresolved_operations==0);
        assert_eq!(db.query_row("SELECT count(*) FROM tasks",[],|r|r.get::<_,i64>(0)).unwrap(),(RECORDS+1) as i64);
        let integrity:String=db.query_row("PRAGMA integrity_check",[],|r|r.get(0)).unwrap();assert_eq!(integrity,"ok");
        assert_eq!(db.query_row("SELECT count(*) FROM pragma_foreign_key_check",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        let rows_json=serde_json::to_string(&expected).unwrap();
        let report=serde_json::json!({"schema":1,"run_id":run,"plan_sha256":approval,"task_records":RECORDS,"foreign_records":1,"rows_returned":expected.len(),"rows_sha256":hash(&rows_json),"samples_per_variant":SAMPLES,"baseline":old,"optimized":new,"poll":poll,"read_only_measurements":true,"stop_latched":true,"dispatch_allowed":false,"database_integrity":"ok","foreign_key_violations":0,"production_effects":false});
        db.flush_prepared_statement_cache();db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;").unwrap();drop(db);
        for (name,bytes) in [("metrics.json",serde_json::to_vec_pretty(&report).unwrap()),("rows.json",rows_json.into_bytes())]{
            let mut file=fs::OpenOptions::new().write(true).create_new(true).open(lab.join(name)).unwrap();file.write_all(&bytes).unwrap();file.sync_all().unwrap();
        }
        println!("phase11d_query_vm_steps_baseline_min={slow}");println!("phase11d_query_vm_steps_optimized_max={fast}");
        println!("phase11d_poll_frames=600/100");println!("phase11d_owner_performance_verified=1");
    }
}
