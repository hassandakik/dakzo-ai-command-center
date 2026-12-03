//! Phase 10E: supervised integration of genuine retained 10A--10D evidence.
//! Only the fixed 10C test fixture is executed; no model or live transport.
//! A fresh run uses the already qualified 10C executable entrypoints, with
//! separate approvals and an actual standalone Git/PR package of its repair.
use super::{self as multi, R, acquire_lock, absent, commit_ok, hash_ok, load, save, write_new, plain,
    read_plain, rejected, sha, run_ok, render, Answer, Target, TestResult,
    Observation, DirectChild, pipe, REPORT_LIMIT, LIMIT, BASE, TREE, IDS, IDS_TEST, EXPECT_IDS,
    PLAN_RUN, PLAN_HASH, PLAN_RAW};
use serde::{Serialize, Deserialize};
use serde_json::{json, Value};
use std::{fs, io, path::{Path, PathBuf}, process::{Command, Stdio}, thread, time::{Duration, Instant}};

const PREFIX: &str = "DAKZO_MULTI_E_";
const LAB: &str = "phase10e-supervised-lab";
const COMMIT: &str = "47c268bd73407e4dda2b611e1f1892768e45c144";
const B_RUN: &str = "d01ac8d03d464247bfefed8969c3be8e";
const B_PROPOSAL: &str = "35064a480d826429c251f3f95298a756fe30167ea82b426d8995167de9da8039";
const C_RUN: &str = "84ee85aeda1444e49c70fb1e9dcf68ce";
const C_PLAN: &str = "9da1bf47a29301035a64d929a2b20263f537c3e87a144c35b2af9ad61fc70ebb";
const C_APPLY: &str = "6c1cf444006aa6e90bf28e9b375f8f340d0cb9aaa741bc28a4ccb8614af88176";
const C_VALIDATION: &str = "91a6eba6b29a3b7428eedea64c65647102432e03c7e4c534ad82c5520888719d";
const C_ROLLBACK: &str = "84b2981926f9d90fae000daf96de7c98bdd371ef291c6db41ba1d34f03f1a3ec";
const D_RUN: &str = "13994932533c472d982969c3936c4183";
const D_APPROVAL: &str = "de7595db30999514d472811662e07a167007c196f553966924b2c0ed4576f8ff";
const D_RECEIPT: &str = "b01f4205cd86fb1a17f4eba8885cc1334153c47ab87987a3a3d7bda6e59e15f9";
const D_COMMIT: &str = "3a4d77f459d181999dac0fc97303baf7762cacfb";
const D_TREE: &str = "abb3e3de0e09515e0044838848fa1bd1e5953a12";
const D_READBACK: &str = "fb4fa5a3cfda5bf4cedb7c5bb4e1560b2f406cdd9234bbbd0e731a3adb78cd0d";
const D_RESERVATION: &str = "d95aa8f01edc431aefb137e37761f4045fe290e01901dd445d3b4c154c9d50ff";
const ORIGINAL: &str = "2146f9785f08e62f97b6f9a58b66121c7a61228131da0e465ab90ebaa2e598bf";
const ACTIONS: [&str; 4] = ["apply", "validate", "package", "rollback"];

fn check(b: bool) -> R<()> { if b { Ok(()) } else { Err(rejected().into()) } }
fn str_at<'a>(v: &'a Value, k: &str) -> R<&'a str> { v.get(k).and_then(Value::as_str).ok_or_else(|| rejected().into()) }
fn digest_at(v: &Value, k: &str) -> R<String> { let s=str_at(v,k)?; check(hash_ok(s))?; Ok(s.into()) }
fn pin(actual:&str,expected:&str)->R<()> {check(hash_ok(expected)&&actual==expected)}
fn output(cmd:&mut Command, seconds:u64)->R<Observation>{
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)] { use std::os::windows::process::CommandExt; cmd.creation_flags(0x08000000); }
    let clock=Instant::now(); let mut child=DirectChild(cmd.spawn()?);
    let out=pipe(child.0.stdout.take().ok_or_else(rejected)?); let err=pipe(child.0.stderr.take().ok_or_else(rejected)?);
    let status=loop { if clock.elapsed()>=Duration::from_secs(seconds){return Err(io::Error::new(io::ErrorKind::TimedOut,"bounded workflow child timeout").into())}
        if let Some(s)=child.0.try_wait()? {break s} thread::sleep(Duration::from_millis(50)); };
    let stdout=out.recv_timeout(Duration::from_secs(2))??; let stderr=err.recv_timeout(Duration::from_secs(2))??;
    check(stdout.len()<=65536&&stderr.len()<=65536)?;
    Ok(Observation{exit_code:status.code().ok_or_else(rejected)?,stdout:String::from_utf8(stdout)?,stderr:String::from_utf8(stderr)?,elapsed_ms:clock.elapsed().as_millis() as u64})
}
fn line(o:&Observation,s:&str)->bool{o.stdout.lines().any(|l|l.trim_end_matches('\r')==s)}
fn one_pass(o:&Observation)->bool{o.exit_code==0&&line(o,"running 1 test")&&o.stdout.lines().filter(|l|l.starts_with("test result: ok. 1 passed; 0 failed; 0 ignored;")).count()==1}

// Fixed local command vocabulary only, called with constructed arguments below
// or by the existing 10D local package adapter. No caller-controlled command.
pub(super) fn git(repo:&Path,args:&[&str])->R<Vec<u8>>{
    plain(repo,true)?;
    check(matches!(args.first().copied(),Some("init"|"add"|"commit"|"checkout"|"rev-parse"|"status"|"remote"|"show"|"diff-tree"|"ls-tree")))?;
    // The disabled hook directory must not exist. No global/system Git config.
    let hooks=repo.join(".git/dakzo-disabled-hooks"); check(matches!(fs::symlink_metadata(&hooks),Err(e) if e.kind()==io::ErrorKind::NotFound))?;
    let mut cmd=Command::new("git");cmd.current_dir(repo).env_clear();
    for key in ["PATH","Path","PATHEXT","SystemRoot","WINDIR"]{if let Some(value)=std::env::var_os(key){cmd.env(key,value);}}
    cmd.env("GIT_CONFIG_NOSYSTEM","1")
        .env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .env("GIT_NO_LAZY_FETCH","1").env("GIT_TERMINAL_PROMPT","0")
        .args(["--no-replace-objects","-c","core.autocrlf=false","-c","core.eol=lf","-c","core.longpaths=true","-c","core.fsmonitor=false","-c","commit.gpgsign=false","-c","user.name=DAKZO fixture","-c","user.email=fixture@invalid.local","-c"])
        .arg(format!("core.hooksPath={}",hooks.display())).args(args);
    let o=output(&mut cmd,60)?; if o.exit_code!=0 {eprintln!("local Git rejected: {}",o.stderr);return Err(rejected().into())} Ok(o.stdout.into_bytes())
}
pub(super) fn git_text(repo:&Path,args:&[&str])->R<String>{Ok(String::from_utf8(git(repo,args)?)?.trim().to_owned())}
fn debug_dir(app:&Path,run:&str)->R<PathBuf>{check(run_ok(run))?; let base=app.join("bounded-debug-lab");plain(&base,true)?;let d=base.join(run);plain(&d,true)?;Ok(d)}
fn child_debug(run:&str,mode:&str,approval:Option<&str>,cargo:&Path)->R<Observation>{
    check(run_ok(run)&&matches!(mode,"preview"|"apply"|"validate"|"rollback"|"review"))?;
    let exe=std::env::current_exe()?;plain(&exe,false)?;
    let mut cmd=Command::new(exe);
    for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("DAKZO_MULTI_"){cmd.env_remove(k);}}
    let test=format!("repository_lab::real_edit::planner::multi::debugging::owner_workflow::tests::owner_{mode}");
    cmd.env("DAKZO_MULTI_DEBUG_RUN",run).env("DAKZO_MULTI_DEBUG_MODE",mode)
        .env("DAKZO_MULTI_DEBUG_COMMIT",COMMIT).env("DAKZO_MULTI_DEBUG_CARGO",cargo)
        .args([test.as_str(),"--ignored","--exact","--nocapture","--test-threads=1"]);
    if let Some(a)=approval{cmd.env("DAKZO_MULTI_DEBUG_APPROVAL",a);}
    output(&mut cmd,1100)
}
fn debug_report(d:&Path,name:&str)->R<(Value,String)>{load(d,&format!("debug-{name}.json"),&format!("debug-{name}.sha256"))}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct DebugState { plan_sha256:String, apply_sha256:Option<String>, validation_sha256:Option<String>, rollback_sha256:Option<String>, status:String }
fn read_debug(app:&Path,run:&str,cargo:&Path)->R<(DebugState,Value,Option<TestResult>)>{
    let d=debug_dir(app,run)?;
    // The actual existing 10C verifier reconstructs parent, plan, all intents,
    // source bytes, transitions and final state. Status-only JSON cannot pass it.
    let o=child_debug(run,"review",None,cargo)?;
    check(one_pass(&o)&&line(&o,"debug_review_only=1")&&line(&o,"debug_parent_lifecycle_verified=1")&&line(&o,"debug_evidence_verified=1"))?;
    let(p,h)=debug_report(&d,"repair-plan")?;
    check(line(&o,&format!("debug_plan_sha256={h}"))&&p["config"]["run_id"]==run&&p["config"]["implementation_commit"]==COMMIT)?;
    let mut state=DebugState{plan_sha256:h,apply_sha256:None,validation_sha256:None,rollback_sha256:None,status:"DEBUG_REPAIR_PREVIEW_VERIFIED".into()};let mut validation=None;
    for (file,key,expected) in [("apply","apply","APPLIED_VERIFIED"),("validate","validation","VALIDATION_VERIFIED"),("rollback","rollback","ROLLED_BACK_VERIFIED")] {
        if !absent(&d,&[&format!("debug-{file}.json")])?{
            let(v,digest)=debug_report(&d,file)?;
            check(v["status"]==expected&&line(&o,&format!("debug_{key}_sha256={digest}"))&&str_at(&v["intent"],"approved_plan_sha256")?==state.plan_sha256.as_str()&&v["parent_unchanged"]==true)?;
            match file {"apply"=>state.apply_sha256=Some(digest),"validate"=>{
                check(state.apply_sha256.is_some())?; let t:TestResult=serde_json::from_value(v["validation"].clone())?;
                check(t.passed&&t==TestResult::new(Target::Ids,t.observation.clone())?)?;validation=Some(t);state.validation_sha256=Some(digest);
            },"rollback"=>{check(state.validation_sha256.is_some()&&v["original_inventory_restored"]==true&&v["failing_preimage_restored_before_cleanup"]==true&&v["intent"]["after_manifest_sha256"]==ORIGINAL)?;state.rollback_sha256=Some(digest)},_=>unreachable!()}
            state.status=expected.into();
        }
    }
    check(line(&o,&format!("debug_status={}",state.status)))?;
    Ok((state,p,validation))
}
// 10D sidecars use a trailing LF, unlike the older lab's exact 64-byte sidecar.
fn d_report(dir:&Path,name:&str)->R<(Value,String)>{
    plain(dir,true)?;let bytes=read_plain(&dir.join(name),REPORT_LIMIT)?;let h=sha(&bytes);
    let side=read_plain(&dir.join(format!("{name}.sha256")),66)?;
    check(std::str::from_utf8(&side)?.trim()==h)?;Ok((serde_json::from_slice(&bytes)?,h))
}
fn verify_d(app:&Path)->R<()> {
    let root=app.join("phase10d-local-mock-lab-v3");plain(&root,true)?;let dir=root.join(D_RUN);plain(&dir,true)?;
    let repo=dir.join("fixture");plain(&repo,true)?;plain(&repo.join(".git"),true)?;
    let e=dir.join("evidence");plain(&e,true)?;
    let body=read_plain(&dir.join("pr-body.md"),16384)?;let hook=read_plain(&dir.join("mock-hook.txt"),4096)?;
    let(p,_)=d_report(&e,"approved-plan.json")?;
    check(p==multi::git_integration::verified_mock_plan(&repo,D_COMMIT,D_TREE,&body,&hook)?&&p["approval_sha256"]==D_APPROVAL)?;
    check(git_text(&repo,&["rev-parse","HEAD"])?==D_COMMIT&&git(&repo,&["remote"])?.is_empty()&&git(&repo,&["status","--porcelain=v1","--untracked-files=all"])?.is_empty()&&git_text(&repo,&["rev-parse","HEAD^"])?==git_text(&repo,&["rev-parse","refs/heads/main"])? )?;
    let(r,rh)=d_report(&e,"qualification-receipt.json")?;pin(&rh,D_RECEIPT)?;
    let(res,sh)=d_report(&e,"operation-reservation.json")?;pin(&sh,D_RESERVATION)?;
    let(read,bh)=d_report(&e,"mock-readback.json")?;pin(&bh,D_READBACK)?;
    check(r==json!({"schema":2,"scope":"phase10d-local-mock-v3","status":"LOCAL_MOCK_VERIFIED","operation_key":D_APPROVAL,"reservation_sha256":sh,"readback_sha256":bh,"diff_sha256":p["diff_sha256"],"network_started":false,"external_transmission":false}))?;
    check(res==json!({"schema":2,"scope":"phase10d-local-mock-v3","operation_key":D_APPROVAL,"state":"reserved_no_replay","approval_sha256":D_APPROVAL,"external_transmission":false}))?;
    check(read["repository_id"]==p["repository_id"]&&read["branch"]==p["branch"]&&read["commit"]==D_COMMIT&&read["tree"]==D_TREE&&read["pr_base"]=="main"&&read["pr_head"]==p["branch"]&&read["draft"]==true&&read["merged"]==false)?;
    let files=read["changed_files"].as_array().ok_or_else(rejected)?;check(files.len()==1&&files[0]["filename"]=="fixture.txt"&&files[0]["status"]=="added")?;
    check(str_at(&read,"fixture")?.as_bytes()==git(&repo,&["show",&format!("{D_COMMIT}:fixture.txt")])?.as_slice()&&sha(str_at(&read,"fixture")?.as_bytes())==str_at(&p,"fixture_sha256")?)?;
    check(str_at(&files[0],"diff")?.as_bytes()==git(&repo,&["diff-tree","--root","--patch","--no-color","--no-ext-diff","--no-textconv",D_COMMIT,"--","fixture.txt"])?.as_slice()&&sha(str_at(&files[0],"diff")?.as_bytes())==str_at(&p,"diff_sha256")?)?;
    let(request_hashes,response_hash)=multi::git_integration::verified_mock_journal_hashes(&p,&body)?;
    for (n,action) in ["push_new_branch","create_pull_request"].iter().copied().enumerate(){
        let(a,_)=d_report(&e,&format!("{action}-prepared.json"))?;let(b,_)=d_report(&e,&format!("{action}-completed.json"))?;
        check(a["schema"]==1&&b["schema"]==1&&a["repository_id"]==p["repository_id"]&&b["repository_id"]==p["repository_id"]&&a["action"]==action&&b["action"]==action&&a["state"]=="prepared"&&b["state"]=="completed"&&a["approval_sha256"]==D_APPROVAL&&b["approval_sha256"]==D_APPROVAL&&digest_at(&a,"request_sha256")?==request_hashes[n]&&digest_at(&b,"request_sha256")?==request_hashes[n]&&a["response_sha256"].is_null()&&digest_at(&b,"response_sha256")?==response_hash)?;
    }
    let j=app.join("phase10d-mock-operation-journal-v3");plain(&j,true)?;
    check(sha(&read_plain(&j.join(format!("{D_APPROVAL}.consumed.json")),REPORT_LIMIT)?)==D_RESERVATION&&sha(&read_plain(&j.join(format!("{D_APPROVAL}.verified.json")),REPORT_LIMIT)?)==D_RECEIPT)?;Ok(())
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Chain { planning_run:String, planning_sha256:String, planning_raw_sha256:String, hybrid_run:String, hybrid_proposal_sha256:String,
    original_ai_checks_passed:usize,revised_ai_checks_passed:usize,ai_only_accepted:bool,debug_run:String,debug_plan_sha256:String,
    debug_apply_sha256:String,debug_validation_sha256:String,debug_rollback_sha256:String,mock_git_run:String,mock_git_approval_sha256:String,mock_git_receipt_sha256:String }
fn chain(app:&Path,cargo:&Path)->R<Chain>{
    let b=multi::hybrid::verified_rolled_back(app,B_RUN)?;check(b.status=="ROLLED_BACK_VERIFIED"&&b.proposal_sha256==B_PROPOSAL&&b.restored_manifest_sha256==ORIGINAL)?;
    // The hybrid reader recursively validates the real 10A plan, both rejected
    // model reports, hybrid candidate, exact tests and restored source inventory.
    let(c,_,v)=read_debug(app,C_RUN,cargo)?;check(c.status=="ROLLED_BACK_VERIFIED"&&c.plan_sha256==C_PLAN&&c.apply_sha256.as_deref()==Some(C_APPLY)&&c.validation_sha256.as_deref()==Some(C_VALIDATION)&&c.rollback_sha256.as_deref()==Some(C_ROLLBACK)&&v.is_some())?;
    verify_d(app)?;
    Ok(Chain{planning_run:PLAN_RUN.into(),planning_sha256:PLAN_HASH.into(),planning_raw_sha256:PLAN_RAW.into(),hybrid_run:B_RUN.into(),hybrid_proposal_sha256:B_PROPOSAL.into(),original_ai_checks_passed:2,revised_ai_checks_passed:5,ai_only_accepted:false,debug_run:C_RUN.into(),debug_plan_sha256:C_PLAN.into(),debug_apply_sha256:C_APPLY.into(),debug_validation_sha256:C_VALIDATION.into(),debug_rollback_sha256:C_ROLLBACK.into(),mock_git_run:D_RUN.into(),mock_git_approval_sha256:D_APPROVAL.into(),mock_git_receipt_sha256:D_RECEIPT.into()})
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Plan {schema:u32,run_id:String,implementation_commit:String,implementation_source_sha256:Vec<String>,chain:Chain,
    debug_plan_sha256:String,preview_child_sha256:String,baseline_commit:String,baseline_tree:String,baseline_manifest_sha256:String,original_sha256:String,repair_sha256:String,repair_diff:String,validation_test:String,actions:Vec<String>,network_authorized:bool,model_authorized:bool}
fn derive_plan(run:&str,c:Chain,state:&DebugState,p:&Value,original:&[u8],repair:&[u8],preview_hash:&str)->R<Plan>{
    check(run_ok(run)&&run!=C_RUN&&p["config"]["base_commit"]==BASE&&p["config"]["base_tree"]==TREE&&p["config"]["original_manifest_sha256"]==ORIGINAL&&str_at(&p["config"],"original_sha256")?==sha(original).as_str()&&str_at(&p["config"],"postimage_sha256")?==sha(repair).as_str()&&p["config"]["test"]==IDS_TEST&&p["status"]=="DEBUG_REPAIR_PREVIEW_VERIFIED")?;
    Ok(Plan{schema:1,run_id:run.into(),implementation_commit:COMMIT.into(),implementation_source_sha256:vec![sha(include_bytes!("workflow.rs")),sha(include_bytes!("git_integration.rs"))],chain:c,debug_plan_sha256:state.plan_sha256.clone(),preview_child_sha256:preview_hash.into(),baseline_commit:BASE.into(),baseline_tree:TREE.into(),baseline_manifest_sha256:ORIGINAL.into(),original_sha256:sha(original),repair_sha256:sha(repair),repair_diff:str_at(p,"unified_diff")?.into(),validation_test:IDS_TEST.into(),actions:ACTIONS.iter().map(|s|s.to_string()).collect(),network_authorized:false,model_authorized:false})
}
fn save_stage(dir:&Path,name:&str,v:&Value)->R<String>{save(dir,&format!("workflow-{name}.json"),&format!("workflow-{name}.sha256"),v)}
fn read_stage(dir:&Path,name:&str)->R<(Value,String)>{load(dir,&format!("workflow-{name}.json"),&format!("workflow-{name}.sha256"))}
fn intent(plan:&Plan,h:&str,action:&str,previous:&str)->Value{json!({"schema":1,"run_id":plan.run_id,"action":action,"approved_plan_sha256":h,"previous_sha256":previous,"network_authorized":false})}
fn effect(dir:&Path,a:&str,i:&Value,debug_hash:&str,package:Value)->R<Value>{
    let child=if a=="package"{None}else{
        let expected=match a{"apply"=>"APPLIED_VERIFIED","validate"=>"VALIDATION_VERIFIED","rollback"=>"ROLLED_BACK_VERIFIED",_=>return Err(rejected().into())};
        Some(child_record(dir,&format!("child-{a}"),expected,Some(debug_hash))?)
    };
    let stale=if a=="apply"{let(o,h):(Observation,String)=load(dir,"stale-rejection.json","stale-rejection.sha256")?;
        check(o.exit_code!=0&&line(&o,"debug_status=UNCERTAIN_OR_REJECTED"))?;Some(h)}else{None};
    Ok(json!({"schema":1,"intent":i,"debug_transition_sha256":debug_hash,"child_execution_sha256":child,"stale_rejection_sha256":stale,"local_git":package}))
}
fn start(dir:&Path,action:&str,i:&Value)->R<()> {write_new(&dir.join(format!("workflow-{action}-started.json")),&serde_json::to_vec_pretty(i)?)}
fn not_started(dir:&Path,a:&str)->R<()> {check(absent(dir,&[&format!("workflow-{a}-started.json"),&format!("workflow-{a}.json"),&format!("workflow-{a}.sha256")])?)}
fn verify_stage(dir:&Path,a:&str,i:&Value,expected:&Value)->R<String>{
    check(read_plain(&dir.join(format!("workflow-{a}-started.json")),REPORT_LIMIT)?==serde_json::to_vec_pretty(i)?)?;
    let(v,h)=read_stage(dir,a)?;check(v==*expected)?;Ok(h)
}
fn package_repo(dir:&Path)->PathBuf{dir.join("local-package")}
fn clean_repo(repo:&Path)->R<()> {plain(repo,true)?;plain(&repo.join(".git"),true)?;check(git(repo,&["remote"])?.is_empty()&&git(repo,&["status","--porcelain=v1","--untracked-files=all"])?.is_empty())}
fn package_read(dir:&Path,parent:&str,v:&TestResult,original:&[u8],repair:&[u8],rolled:bool)->R<Value>{
    let repo=package_repo(dir);clean_repo(&repo)?;
    let head=git_text(&repo,&["rev-parse","HEAD"])?;let commit=if rolled{git_text(&repo,&["rev-parse","HEAD^"])?}else{head.clone()};
    let base=git_text(&repo,&["rev-parse",&format!("{commit}^")])?;let base_tree=git_text(&repo,&["rev-parse",&format!("{base}^{{tree}}")])?;
    let tree=git_text(&repo,&["rev-parse",&format!("{commit}^{{tree}}")])?;
    check(git_text(&repo,&["rev-parse","refs/heads/main"])?==base&&git_text(&repo,&["ls-tree","-r","--name-only",&base])?==IDS&&git_text(&repo,&["ls-tree","-r","--name-only",&commit])?==IDS&&git(&repo,&["show",&format!("{base}:{IDS}")])?.as_slice()==original&&base_tree!=tree)?;
    let envelope=multi::git_integration::package_verified_repair(&repo,parent,v,&base,&commit,&tree,repair)?;
    check(read_plain(&repo.join(IDS),LIMIT)?.as_slice()==(if rolled{original}else{repair}))?;
    if rolled{check(git_text(&repo,&["rev-parse","HEAD^{tree}"])?==base_tree)?;}
    Ok(json!({"baseline_commit":base,"baseline_tree":base_tree,"package_commit":commit,"package_tree":tree,"mock_pr_envelope":envelope,"exported_source":IDS,"exported_source_sha256":sha(repair)}))
}
fn create_package(dir:&Path,parent:&str,v:&TestResult,original:&[u8],repair:&[u8])->R<Value>{
    let repo=package_repo(dir);fs::create_dir(&repo)?;let template=dir.join("empty-git-template");fs::create_dir(&template)?;let template_arg=format!("--template={}",template.display());
    git(&repo,&["init","-q","-b","main",&template_arg])?;fs::create_dir_all(repo.join("src-tauri/src"))?;write_new(&repo.join(IDS),original)?;
    git(&repo,&["add","--",IDS])?;git(&repo,&["commit","-q","-m","Baseline approved repair source"])?;git(&repo,&["checkout","-q","-b","local-qualification"])?;
    fs::write(repo.join(IDS),repair)?;git(&repo,&["add","--",IDS])?;git(&repo,&["commit","-q","-m","Package validated Phase 10E test repair"])?;
    package_read(dir,parent,v,original,repair,false)
}
fn rollback_package(dir:&Path,original:&[u8])->R<String>{let repo=package_repo(dir);plain(&repo.join(IDS),false)?;fs::write(repo.join(IDS),original)?;git(&repo,&["add","--",IDS])?;git(&repo,&["commit","-q","-m","Restore original approved source"])?;git_text(&repo,&["rev-parse","HEAD"])}
fn require_approval(approval:&str,h:&str)->R<()>{pin(approval,h)}
fn child_record(dir:&Path,name:&str,status:&str,digest:Option<&str>)->R<String>{
    let(o,h):(Observation,String)=load(dir,&format!("{name}.json"),&format!("{name}.sha256"))?;
    check(one_pass(&o)&&line(&o,&format!("debug_status={status}")))?;
    if let Some(d)=digest{let k=match name{"child-preview"=>"plan","child-apply"=>"apply","child-validate"=>"validation","child-rollback"=>"rollback",_=>return Err(rejected().into())};check(line(&o,&format!("debug_{k}_sha256={d}")))?;}
    Ok(h)
}
fn capture_child(dir:&Path,name:&str,o:&Observation)->R<()> {save(dir,&format!("{name}.json"),&format!("{name}.sha256"),o)?;check(one_pass(o))}
fn finish(dir:&Path,plan:&Plan,h:&str,state:&DebugState,package:&Value,rollback_commit:&str,previous:&str)->Value{
    let _=dir;
    json!({"schema":1,"status":"PHASE_10E_SUPERVISED_VERIFIED","run_id":plan.run_id,"approved_plan_sha256":h,"parent_chain":plan.chain,"debug_lifecycle":state,"package":package,"rollback_commit":rollback_commit,"rollback_tree":package["baseline_tree"],"original_manifest_sha256":ORIGINAL,"rollback_record_sha256":previous,"validation_passed":1,"restored_tracked_files":78,"external_transmission":false,"network_started_by_workflow":false,"model_invoked":false,"arbitrary_command_authorized":false,"push_authorized":false,"merge_authorized":false,"deployment_authorized":false,"full_process_tree_containment_verified":false,"network_isolation_verified":false})
}
fn owner_run(app:&Path,dir:&Path,run:&str,mode:&str,cargo:&Path,approval:Option<&str>)->R<()> {
    let c=chain(app,cargo)?;
    let i=multi::revised::accepted(app)?;let original=i.originals[Target::Ids.idx()].as_bytes();let(_,repair)=render(Target::Ids,&i,&Answer{code:EXPECT_IDS.join(" ")})?;
    let debug=debug_dir(app,run)?;check(run!=C_RUN&&run!=B_RUN)?;
    if mode=="preview"{
        check(absent(dir,&["workflow-preview-started.json","workflow-plan.json","workflow-plan.sha256","local-package"])? )?;for a in ACTIONS{not_started(dir,a)?;}
        write_new(&dir.join("workflow-preview-started.json"),&serde_json::to_vec_pretty(&json!({"schema":1,"run_id":run,"chain":c}))?)?;
        let o=child_debug(run,"preview",None,cargo)?;capture_child(dir,"child-preview",&o)?;
        let(s,p,_)=read_debug(app,run,cargo)?;check(s.status=="DEBUG_REPAIR_PREVIEW_VERIFIED")?;
        let ph=child_record(dir,"child-preview","DEBUG_REPAIR_PREVIEW_VERIFIED",Some(&s.plan_sha256))?;let plan=derive_plan(run,c,&s,&p,original,&repair,&ph)?;let h=save(dir,"workflow-plan.json","workflow-plan.sha256",&plan)?;
        println!("phase10e_status=SUPERVISED_PREVIEW_VERIFIED\nphase10e_run_id={run}\nphase10e_approval_sha256={h}\nphase10e_debug_plan_sha256={}\nphase10e_parent_chain_verified=1\nphase10e_network_started=0\n--- Exact repair diff ---\n{}\n{}",s.plan_sha256,plan.repair_diff,serde_json::to_string_pretty(&plan)?);return Ok(())
    }
    let(plan,h):(Plan,String)=load(dir,"workflow-plan.json","workflow-plan.sha256")?;
    if mode!="review"{require_approval(approval.ok_or_else(rejected)?,&h)?;}
    let(s,p,v)=read_debug(app,run,cargo)?;let ph=child_record(dir,"child-preview","DEBUG_REPAIR_PREVIEW_VERIFIED",Some(&s.plan_sha256))?;check(plan==derive_plan(run,c,&s,&p,original,&repair,&ph)?)?;
    check(read_plain(&dir.join("workflow-preview-started.json"),REPORT_LIMIT)?==serde_json::to_vec_pretty(&json!({"schema":1,"run_id":run,"chain":plan.chain}))?)?;
    let idx=match mode{"apply"=>0,"validate"=>1,"package"=>2,"rollback"=>3,"review"=>4,_=>return Err(rejected().into())};
    if idx<4{not_started(dir,"final")?;}if idx<=2{check(absent(dir,&["local-package","empty-git-template"])? )?;}
    let expected=["DEBUG_REPAIR_PREVIEW_VERIFIED","APPLIED_VERIFIED","VALIDATION_VERIFIED","VALIDATION_VERIFIED","ROLLED_BACK_VERIFIED"][idx];check(s.status==expected)?;
    // Reconstruct all prior outer intents and results from real child reports
    // and actual Git objects. A missing or partial record never resumes/replays.
    let mut previous=h.clone();let mut packaged=Value::Null;
    for (n,a) in ACTIONS.iter().enumerate(){
        if n>=idx{not_started(dir,a)?;continue}
        let j=intent(&plan,&h,a,&previous);
        let (dh,pkg)=match *a{
            "apply"=>(s.apply_sha256.as_deref().ok_or_else(rejected)?,Value::Null),
            "validate"=>(s.validation_sha256.as_deref().ok_or_else(rejected)?,Value::Null),
            "package"=>{packaged=package_read(dir,&s.plan_sha256,v.as_ref().ok_or_else(rejected)?,original,&repair,idx==4)?;(s.validation_sha256.as_deref().ok_or_else(rejected)?,packaged.clone())},
            "rollback"=>{let repo=package_repo(dir);(s.rollback_sha256.as_deref().ok_or_else(rejected)?,json!({"rollback_commit":git_text(&repo,&["rev-parse","HEAD"])? ,"rollback_tree":packaged["baseline_tree"]}))},_=>unreachable!()};
        previous=verify_stage(dir,a,&j,&effect(dir,a,&j,dh,pkg)?)?;
    }
    if mode=="review"{
        let repo=package_repo(dir);let expected=finish(dir,&plan,&h,&s,&packaged,&git_text(&repo,&["rev-parse","HEAD"])?,&previous);
        let(report,rh)=read_stage(dir,"final")?;check(report==expected)?;
        println!("phase10e_status=PHASE_10E_SUPERVISED_VERIFIED\nphase10e_run_id={run}\nphase10e_report_sha256={rh}\nphase10e_review_only=1\nphase10e_original_inventory_restored=1\nphase10e_external_transmission=0\n{}",serde_json::to_string_pretty(&report)?);return Ok(())
    }
    let j=intent(&plan,&h,mode,&previous);
    if mode=="apply"{
        check(absent(dir,&["stale-rejection.json","stale-rejection.sha256"])? )?;
        // Exercise the actual 10C apply gate with an incorrect digest before
        // reserving the approved operation. Reopen the fixture to prove no edit.
        let stale=child_debug(run,"apply",Some(&"0".repeat(64)),cargo)?;
        save(dir,"stale-rejection.json","stale-rejection.sha256",&stale)?;
        check(stale.exit_code!=0&&line(&stale,"debug_status=UNCERTAIN_OR_REJECTED"))?;
        check(read_debug(app,run,cargo)?.0==s&&absent(&debug,&["debug-apply-started.json","debug-apply.json","debug-apply.sha256"])? )?;
        println!("phase10e_stale_approval_rejected_without_mutation=1");
    }
    check(absent(dir,&[&format!("child-{mode}.json"),&format!("child-{mode}.sha256")])?)?;
    start(dir,mode,&j)?;
    let (after,dh,pkg,final_rollback)=match mode{
        "apply"|"validate"=>{let o=child_debug(run,mode,Some(&s.plan_sha256),cargo)?;capture_child(dir,&format!("child-{mode}"),&o)?;
            let(t,_,_)=read_debug(app,run,cargo)?;let d=if mode=="apply"{check(t.status=="APPLIED_VERIFIED")?;t.apply_sha256.clone()}else{check(t.status=="VALIDATION_VERIFIED")?;t.validation_sha256.clone()}.ok_or_else(rejected)?;(t,d,Value::Null,None)},
        "package"=>{let _controller=acquire_lock(&app.join("synthetic-preview.controller-lock.sqlite"))?;let _operation=acquire_lock(&app.join("real-edit-lab/operation-lock.sqlite"))?;check(read_plain(&debug.join("w").join(IDS),LIMIT)?.as_slice()==repair.as_slice())?;
            let pkg=create_package(dir,&s.plan_sha256,v.as_ref().ok_or_else(rejected)?,original,&repair)?;
            (s.clone(),s.validation_sha256.clone().ok_or_else(rejected)?,pkg,None)},
        "rollback"=>{let o=child_debug(run,"rollback",Some(&s.plan_sha256),cargo)?;capture_child(dir,"child-rollback",&o)?;
            let(t,_,validated)=read_debug(app,run,cargo)?;check(t.status=="ROLLED_BACK_VERIFIED")?;
            let rc={let _controller=acquire_lock(&app.join("synthetic-preview.controller-lock.sqlite"))?;let _operation=acquire_lock(&app.join("real-edit-lab/operation-lock.sqlite"))?;rollback_package(dir,original)?};check(package_read(dir,&t.plan_sha256,validated.as_ref().ok_or_else(rejected)?,original,&repair,true)?==packaged)?;
            (t.clone(),t.rollback_sha256.clone().ok_or_else(rejected)?,json!({"rollback_commit":&rc,"rollback_tree":packaged["baseline_tree"]}),Some(rc))},_=>unreachable!()};
    // Reopen the genuine historical chain again, not just the prior claims.
    check(chain(app,cargo)?==plan.chain)?;
    let record=effect(dir,mode,&j,&dh,pkg.clone())?;let sh=save_stage(dir,mode,&record)?;
    if let Some(rc)=final_rollback {
        let report=finish(dir,&plan,&h,&after,&packaged,&rc,&sh);let rh=save_stage(dir,"final",&report)?;
        println!("phase10e_status=PHASE_10E_SUPERVISED_VERIFIED\nphase10e_report_sha256={rh}\nphase10e_original_inventory_restored=1\n{}",serde_json::to_string_pretty(&report)?);
    } else {println!("phase10e_status={}\nphase10e_stage_sha256={sh}\n{}",match mode{"apply"=>"APPLIED_VERIFIED","validate"=>"VALIDATION_VERIFIED","package"=>"LOCAL_GIT_PACKAGE_VERIFIED",_=>unreachable!()},serde_json::to_string_pretty(&record)?);}
    println!("phase10e_run_id={run}\nphase10e_approval_sha256={h}\nphase10e_parent_chain_verified=1\nphase10e_network_started=0\nphase10e_external_transmission=0");Ok(())
}
fn owner(mode:&str){
    println!();
    let(app,dir,run)=multi::owner_paths_for(mode,PREFIX,LAB).expect("fixed owner activation");
    let _lock=acquire_lock(&app.join(LAB).join("operation-lock.sqlite")).expect("another 10E operation is active");
    assert_eq!(std::env::var(format!("{PREFIX}COMMIT")).ok().as_deref(),Some(COMMIT),"fixed implementation revision");
    let cargo=PathBuf::from(std::env::var_os(format!("{PREFIX}CARGO")).expect("fixed Cargo path"));assert!(cargo.is_absolute()&&cargo.file_name().and_then(|x|x.to_str()).is_some_and(|x|x.eq_ignore_ascii_case("cargo.exe")));plain(&cargo,false).expect("plain Cargo executable");let approval=std::env::var(format!("{PREFIX}APPROVAL")).ok();
    if let Err(e)=owner_run(&app,&dir,&run,mode,&cargo,approval.as_deref()){eprintln!("phase10e_error={e}");panic!("Preserve fixture and evidence; no automatic retry or repair");}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn pinned_receipt_rejects_correctly_hashed_status_only_json(){let b=serde_json::to_vec(&json!({"status":"LOCAL_MOCK_VERIFIED","operation_key":D_APPROVAL})).unwrap();assert!(pin(&sha(&b),D_RECEIPT).is_err());assert!(pin(D_RECEIPT,D_RECEIPT).is_ok());}
    #[test]fn stale_approval_is_rejected(){assert!(require_approval(&"0".repeat(64),C_PLAN).is_err());assert!(require_approval(C_PLAN,C_PLAN).is_ok());}
    #[test]fn exact_named_validation_rejects_zero_tests(){let o=Observation{exit_code:0,stdout:"running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored;".into(),stderr:String::new(),elapsed_ms:1};assert!(!TestResult::new(Target::Ids,o).unwrap().passed);}
    #[test]fn local_package_reopens_actual_objects_and_restores_tree(){
        let root=std::env::temp_dir().join(format!("dakzo-10e-{}",uuid::Uuid::new_v4()));fs::create_dir(&root).unwrap();
        let v=TestResult::new(Target::Ids,Observation{exit_code:0,stdout:format!("running 1 test\ntest {IDS_TEST} ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;"),stderr:String::new(),elapsed_ms:1}).unwrap();
        let a=b"// baseline fixture\n";let b=b"// validated test-only fixture\n";let p=create_package(&root,C_PLAN,&v,a,b).unwrap();
        assert!(package_read(&root,C_PLAN,&v,a,b,false).is_ok());assert!(package_read(&root,C_PLAN,&v,a,b"wrong",false).is_err());
        let rc=rollback_package(&root,a).unwrap();assert!(commit_ok(&rc));assert_eq!(package_read(&root,C_PLAN,&v,a,b,true).unwrap(),p);
        assert_eq!(p["mock_pr_envelope"]["mock_pr"]["transmitted"],false);let _=fs::remove_dir_all(root);
    }
    #[test]fn incomplete_intent_blocks_replay(){let d=std::env::temp_dir().join(format!("dakzo-10e-intent-{}",uuid::Uuid::new_v4()));fs::create_dir(&d).unwrap();assert!(not_started(&d,"apply").is_ok());start(&d,"apply",&json!({"test":"interrupted"})).unwrap();assert!(not_started(&d,"apply").is_err());let _=fs::remove_dir_all(d);}
    #[test]#[ignore="owner confirmed fresh bounded fixture and verified historical chain"]fn owner_preview(){owner("preview")}
    #[test]#[ignore="owner approved exact integrated plan apply"]fn owner_apply(){owner("apply")}
    #[test]#[ignore="owner approved exact integrated plan validation"]fn owner_validate(){owner("validate")}
    #[test]#[ignore="owner approved local Git package only"]fn owner_package(){owner("package")}
    #[test]#[ignore="owner approved exact rollback"]fn owner_rollback(){owner("rollback")}
    #[test]#[ignore="read-only reconstruction of final supervised evidence"]fn owner_review(){owner("review")}
}
