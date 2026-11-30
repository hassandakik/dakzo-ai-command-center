//! Explicit owner-run Phase 10C. The only mutation is a fixed test fixture
//! in a new detached worktree. No arbitrary paths, inference or Git writes
//! from Rust. A successful repair is rolled back and the original restored.
use super::{diagnose, DebugObservation, DebugReport, PARENT_PROPOSAL, TEST};
use super::super::{self as multi, acquire_lock, absent, commit_ok, execute_cargo, hash_ok,
    load, manifest, marker, plain, read_plain, read_target, rejected, render, run_ok, save, scan,
    sha, write_new, Answer, Observation, Record, Target, TestResult, Transition, Validation,
    BASE, TREE, IDS, EXPECT_IDS, R, REPORT_LIMIT, LIMIT};
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}};

const PARENT_RUN: &str = "d01ac8d03d464247bfefed8969c3be8e";
const PARENT_APPLY: &str = "c1d4f43ee52103422ef1769763619d67391ab368c20d393b25e35f990ac0a5f8";
const PARENT_VALIDATION: &str = "7f2fc56eaa0b99bfcf6dd210e1b5a5d7c98543bd51e2b36683c1105b9f70592b";
const PARENT_ROLLBACK: &str = "d4bbad8275ca504a36eac60c1499fe569d5eeb90ada7e2c20337d1cd50a027dd";
const PARENT_MANIFEST: &str = "2146f9785f08e62f97b6f9a58b66121c7a61228131da0e465ab90ebaa2e598bf";
const PREFIX: &str = "DAKZO_MULTI_DEBUG_";
const LAB: &str = "bounded-debug-lab";
const START: &str = "debug-prepare-started.json";
const PLAN: &str = "debug-repair-plan.json";
const SIDE: &str = "debug-repair-plan.sha256";
const BACKUP: &str = "original-repository-review.backup";
const PREP_TMP: &str = "prepare.tmp";
const CORRECT: &str = "assert_eq!(valid_run(\"12345678123412348234123456789abc\"),false);";
const INCORRECT: &str = "assert_eq!(valid_run(\"12345678123412348234123456789abc\"),true);";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Parent {
    run_id: String, proposal_sha256: String, apply_sha256: String, validation_sha256: String,
    rollback_sha256: String, restored_manifest_sha256: String, source_preimages: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Context {
    parent: Parent, baseline: Vec<Record>, original: Vec<u8>, failing: Vec<u8>, repaired: Vec<u8>,
}
// This is the owner path's only source of authority. No JSON status projection
// or caller-supplied parent hash can substitute for the existing hybrid reader.
fn bind_existing_hybrid(app: &Path) -> R<Context> {
    let base = app.join("multi-edit-hybrid-lab"); plain(&base, true)?;
    let dir = base.join(PARENT_RUN); plain(&dir, true)?;
    let p = multi::hybrid::verified_rolled_back(app, PARENT_RUN)?;
    if p.status != "ROLLED_BACK_VERIFIED" || p.proposal_sha256 != PARENT_PROPOSAL
        || p.parent_evidence_sha256 != PARENT_PROPOSAL || p.restored_manifest_sha256 != PARENT_MANIFEST {
        return Err(rejected().into());
    }
    // The genuine reader already reconstructs these transitions and checks
    // current bytes; additionally require the exact accepted owner run.
    let (a, ah): (Transition, String) = load(&dir, "multi-apply.json", "multi-apply.sha256")?;
    let (v, vh): (Validation, String) = load(&dir, "multi-validation.json", "multi-validation.sha256")?;
    let (r, rh): (Transition, String) = load(&dir, "multi-rollback.json", "multi-rollback.sha256")?;
    if ah != PARENT_APPLY || vh != PARENT_VALIDATION || rh != PARENT_ROLLBACK
        || a.status != "APPLIED_VERIFIED" || v.status != "VALIDATION_VERIFIED" || v.passed != 2
        || r.status != "ROLLED_BACK_VERIFIED" { return Err(rejected().into()); }
    let i = multi::revised::accepted(app)?;
    if i.binding.baseline.len() != 78 || manifest(&i.binding.baseline)? != PARENT_MANIFEST
        || p.source_preimages != i.originals.iter().map(|s| sha(s.as_bytes())).collect::<Vec<_>>() {
        return Err(rejected().into());
    }
    let original = i.originals[Target::Ids.idx()].as_bytes().to_vec();
    let (_, repaired) = render(Target::Ids, &i, &Answer { code: EXPECT_IDS.join(" ") })?;
    // Pin the repaired test bytes to the validated hybrid postimage.
    if a.effects.iter().filter(|e| e.path == IDS && e.before_sha256 == sha(&original)
        && e.after_sha256 == sha(&repaired)).count() != 1 { return Err(rejected().into()); }
    let repaired_text = std::str::from_utf8(&repaired)?;
    if repaired_text.matches(CORRECT).count() != 1 || repaired_text.contains(INCORRECT) {
        return Err(rejected().into());
    }
    let failing = repaired_text.replacen(CORRECT, INCORRECT, 1).into_bytes();
    Ok(Context { parent: Parent { run_id: PARENT_RUN.into(), proposal_sha256: p.proposal_sha256,
        apply_sha256: ah, validation_sha256: vh, rollback_sha256: rh,
        restored_manifest_sha256: p.restored_manifest_sha256, source_preimages: p.source_preimages },
        baseline: i.binding.baseline, original, failing, repaired })
}
impl Context {
    fn records(&self, bytes: &[u8]) -> Vec<Record> {
        self.baseline.iter().map(|r| if r.path == IDS {
            Record { path: r.path.clone(), bytes: bytes.len(), sha256: sha(bytes) }
        } else { r.clone() }).collect()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Config {
    schema: u32, run_id: String, implementation_commit: String, implementation_sources_sha256: Vec<String>,
    parent: Parent, base_commit: String, base_tree: String, git_marker_sha256: String, target: String, test: String,
    original_sha256: String, preimage_sha256: String, postimage_sha256: String,
    original_manifest_sha256: String, failing_manifest_sha256: String, repaired_manifest_sha256: String,
}
impl Config {
    fn new(run: &str, commit: &str, mark: &str, c: &Context) -> R<Self> {
        if !run_ok(run) || run == PARENT_RUN || !commit_ok(commit) || !hash_ok(mark)
            || c.baseline.iter().filter(|r| r.path == IDS && r.sha256 == sha(&c.original) && r.bytes == c.original.len()).count() != 1
            || c.original == c.failing || c.failing == c.repaired { return Err(rejected().into()); }
        Ok(Self { schema: 1, run_id: run.into(), implementation_commit: commit.into(),
            implementation_sources_sha256: vec![sha(include_bytes!("../debugging.rs")), sha(include_bytes!("owner_workflow.rs"))],
            parent: c.parent.clone(), base_commit: BASE.into(), base_tree: TREE.into(), git_marker_sha256: mark.into(),
            target: IDS.into(), test: TEST.into(), original_sha256: sha(&c.original), preimage_sha256: sha(&c.failing),
            postimage_sha256: sha(&c.repaired), original_manifest_sha256: manifest(&c.baseline)?,
            failing_manifest_sha256: manifest(&c.records(&c.failing))?, repaired_manifest_sha256: manifest(&c.records(&c.repaired))? })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: u32, config: Config, status: String, diagnosis: DebugReport,
    diagnostic_stdout_sha256: String, diagnostic_stderr_sha256: String,
    unified_diff: String, separate_approval_required: bool, source_edit_authorized: bool,
    arbitrary_command_authorized: bool, model_invoked: bool,
}
impl Plan {
    fn new(config: &Config, c: &Context, o: DebugObservation) -> R<Self> {
        let diagnosis = diagnose("ROLLED_BACK_VERIFIED", &c.parent.proposal_sha256, o.clone())
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let before = std::str::from_utf8(&c.failing)?;
        let after = std::str::from_utf8(&c.repaired)?;
        let mut diff = None;
        if before.lines().count() != after.lines().count() { return Err(rejected().into()); }
        for (n, (a, b)) in before.lines().zip(after.lines()).enumerate() {
            if a != b {
                if diff.is_some() || a.replace(INCORRECT, CORRECT) != b { return Err(rejected().into()); }
                let line = n+1;
                diff = Some(format!("--- a/{IDS}\n+++ b/{IDS}\n@@ -{line},1 +{line},1 @@\n-{a}\n+{b}\n"));
            }
        }
        Ok(Self { schema: 1, config: config.clone(), status: "DEBUG_REPAIR_PREVIEW_VERIFIED".into(), diagnosis,
            diagnostic_stdout_sha256: sha(o.stdout.as_bytes()), diagnostic_stderr_sha256: sha(o.stderr.as_bytes()),
            unified_diff: diff.ok_or_else(rejected)?, separate_approval_required: true, source_edit_authorized: false,
            arbitrary_command_authorized: false, model_invoked: false })
    }
}
fn replace(dir: &Path, c: &Context, mark: &str, before: &[u8], after: &[u8], temp: &str) -> R<()> {
    scan(dir, &c.records(before), mark)?;
    let tmp = dir.join(temp); write_new(&tmp, after)?;
    scan(dir, &c.records(before), mark)?;
    if read_plain(&tmp, LIMIT)?.as_slice() != after { return Err(rejected().into()); }
    fs::rename(&tmp, dir.join("w").join(IDS))?;
    scan(dir, &c.records(after), mark)
}
fn backup_ok(dir: &Path, c: &Context) -> R<()> {
    if read_plain(&dir.join(BACKUP), LIMIT)?.as_slice() != c.original.as_slice() { return Err(rejected().into()); } Ok(())
}
fn capture<G, F>(dir: &Path, run: &str, commit: &str, mut gate: G, execute: F) -> R<(Plan, String, State)>
where G: FnMut() -> R<Context>, F: FnOnce(&Path) -> R<Observation> {
    let c = gate()?; let config = Config::new(run, commit, &marker(dir)?, &c)?;
    if !absent(dir, &[START, PLAN, SIDE, BACKUP, PREP_TMP, "debug-failure-observation.json", "debug-failure-observation.sha256"])? || !all_actions_absent(dir)? { return Err(rejected().into()); }
    scan(dir, &c.baseline, &config.git_marker_sha256)?;
    write_new(&dir.join(START), &serde_json::to_vec_pretty(&config)?)?;
    write_new(&dir.join(BACKUP), &c.original)?;
    if gate()? != c { return Err(rejected().into()); }
    // Owner explicitly approved staging this known failing test fixture.
    replace(dir, &c, &config.git_marker_sha256, &c.original, &c.failing, PREP_TMP)?;
    let o = execute(&dir.join("w"))?;
    if gate()? != c { return Err(rejected().into()); }
    scan(dir, &c.records(&c.failing), &config.git_marker_sha256)?; backup_ok(dir, &c)?;
    // Retain the actual capture before diagnosis. Unknown failures do not
    // publish a repair plan, but their evidence is kept for manual review.
    save(dir, "debug-failure-observation.json", "debug-failure-observation.sha256", &o)?;
    let p = Plan::new(&config, &c, DebugObservation { test: TEST.into(), exit_code: o.exit_code,
        stdout: o.stdout, stderr: o.stderr, elapsed_ms: o.elapsed_ms })?;
    save(dir, PLAN, SIDE, &p)?;
    inspect(dir, run, &c)
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Intent {
    schema: u32, run_id: String, action: String, approved_plan_sha256: String,
    before_manifest_sha256: String, after_manifest_sha256: String,
    apply_sha256: Option<String>, validation_sha256: Option<String>,
}
impl Intent {
    fn new(p: &Plan, h: &str, action: &str, apply: Option<String>, validation: Option<String>) -> R<Self> {
        let c = &p.config;
        let (before, after) = match action {
            "apply" => (&c.failing_manifest_sha256, &c.repaired_manifest_sha256),
            "validate" => (&c.repaired_manifest_sha256, &c.repaired_manifest_sha256),
            "rollback" => (&c.repaired_manifest_sha256, &c.original_manifest_sha256),
            _ => return Err(rejected().into()),
        };
        Ok(Self { schema: 1, run_id: c.run_id.clone(), action: action.into(), approved_plan_sha256: h.into(),
            before_manifest_sha256: before.clone(), after_manifest_sha256: after.clone(), apply_sha256: apply, validation_sha256: validation })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Effect {
    schema: u32, intent: Intent, status: String, validation: Option<TestResult>,
    failing_preimage_restored_before_cleanup: bool, original_inventory_restored: bool,
    parent_unchanged: bool, full_process_tree_containment_verified: bool, network_isolation_verified: bool,
}
impl Effect {
    fn new(i: Intent, observation: Option<Observation>) -> R<Self> {
        let validation = observation.map(|o| TestResult::new(Target::Ids, o)).transpose()?;
        let status = match (i.action.as_str(), validation.as_ref()) {
            ("apply", None) => "APPLIED_VERIFIED",
            ("validate", Some(v)) => if v.passed { "VALIDATION_VERIFIED" } else { "VALIDATION_FAILED" },
            ("rollback", None) => "ROLLED_BACK_VERIFIED",
            _ => return Err(rejected().into()),
        };
        let restored = i.action == "rollback";
        Ok(Self { schema: 1, intent: i, status: status.into(), validation,
            failing_preimage_restored_before_cleanup: restored, original_inventory_restored: restored,
            parent_unchanged: true, full_process_tree_containment_verified: false, network_isolation_verified: false })
    }
}
fn names(a: &str) -> (&'static str, &'static str, &'static str, &'static str, &'static str) {
    match a {
        "apply" => ("debug-apply-started.json", "debug-apply.json", "debug-apply.sha256", "apply.tmp", "apply-unused.tmp"),
        "validate" => ("debug-validate-started.json", "debug-validate.json", "debug-validate.sha256", "validate-unused.tmp", "validate-unused2.tmp"),
        "rollback" => ("debug-rollback-started.json", "debug-rollback.json", "debug-rollback.sha256", "rollback.tmp", "cleanup.tmp"),
        _ => unreachable!("fixed action"),
    }
}
fn action_absent(dir: &Path, a: &str) -> R<bool> { let (s,r,h,t,u)=names(a); absent(dir,&[s,r,h,t,u]) }
fn all_actions_absent(dir: &Path) -> R<bool> { Ok(action_absent(dir,"apply")? && action_absent(dir,"validate")? && action_absent(dir,"rollback")?) }
fn read_action(dir: &Path, i: Intent) -> R<Option<(Effect,String)>> {
    let (s,r,h,t,u)=names(&i.action);
    if action_absent(dir,&i.action)? { return Ok(None); }
    if !absent(dir,&[t,u])? || read_plain(&dir.join(s),REPORT_LIMIT)? != serde_json::to_vec_pretty(&i)? {return Err(rejected().into());}
    let (e, digest):(Effect,String)=load(dir,r,h)?;
    if e != Effect::new(i,e.validation.as_ref().map(|v|v.observation.clone()))? {return Err(rejected().into());}
    Ok(Some((e,digest)))
}
struct State { apply:Option<(Effect,String)>, validation:Option<(Effect,String)>, rollback:Option<(Effect,String)> }
impl State {
    fn status(&self)->&str { if self.rollback.is_some(){"ROLLED_BACK_VERIFIED"} else if let Some((v,_))=&self.validation{&v.status} else if self.apply.is_some(){"APPLIED_VERIFIED"} else {"DEBUG_REPAIR_PREVIEW_VERIFIED"} }
    fn current<'a>(&self,c:&'a Context)->&'a [u8] { if self.rollback.is_some(){&c.original} else if self.apply.is_some(){&c.repaired} else {&c.failing} }
}
fn inspect(dir:&Path,run:&str,c:&Context)->R<(Plan,String,State)> {
    plain(dir,true)?; if !absent(dir,&[PREP_TMP])? {return Err(rejected().into());} backup_ok(dir,c)?;
    let (p,h):(Plan,String)=load(dir,PLAN,SIDE)?;
    let config=Config::new(run,&p.config.implementation_commit,&marker(dir)?,c)?;
    let (o,_):(Observation,String)=load(dir,"debug-failure-observation.json","debug-failure-observation.sha256")?;
    if read_plain(&dir.join(START),REPORT_LIMIT)? != serde_json::to_vec_pretty(&config)? ||
        p != Plan::new(&config,c,DebugObservation{test:TEST.into(),exit_code:o.exit_code,stdout:o.stdout,stderr:o.stderr,elapsed_ms:o.elapsed_ms})? { return Err(rejected().into()); }
    let apply=read_action(dir,Intent::new(&p,&h,"apply",None,None)?)?;
    let a=apply.as_ref().map(|(_,h)|h.clone());
    let validation=read_action(dir,Intent::new(&p,&h,"validate",a.clone(),None)?)?;
    let rollback=read_action(dir,Intent::new(&p,&h,"rollback",a,validation.as_ref().map(|(_,h)|h.clone()))?)?;
    if apply.is_none() && (validation.is_some()||rollback.is_some()) {return Err(rejected().into());}
    let state=State{apply,validation,rollback};
    scan(dir,&c.records(state.current(c)),&config.git_marker_sha256)?;
    Ok((p,h,state))
}
fn operate<G,F>(dir:&Path,run:&str,commit:&str,approval:&str,action:&str,mut gate:G,execute:F)->R<(Plan,String,State)>
where G:FnMut()->R<Context>,F:FnOnce(&Path)->R<Observation> {
    let c=gate()?;let(p,h,s)=inspect(dir,run,&c)?;
    if h!=approval || p.config.implementation_commit!=commit { return Err(rejected().into()); }
    let allowed=match action {"apply"=>s.apply.is_none(),"validate"=>s.apply.is_some()&&s.validation.is_none()&&s.rollback.is_none(),"rollback"=>s.apply.is_some()&&s.rollback.is_none(),_=>false};
    if !allowed {return Err(rejected().into());}
    let i=Intent::new(&p,&h,action,s.apply.as_ref().map(|(_,h)|h.clone()),s.validation.as_ref().map(|(_,h)|h.clone()))?;
    let (start,report,side,temp,cleanup)=names(action);let mark=&p.config.git_marker_sha256;
    if gate()?!=c {return Err(rejected().into());} backup_ok(dir,&c)?;
    scan(dir,&c.records(s.current(&c)),mark)?;
    write_new(&dir.join(start),&serde_json::to_vec_pretty(&i)?)?;
    let observation=match action {
        "apply"=>{replace(dir,&c,mark,&c.failing,&c.repaired,temp)?;None},
        "validate"=>{let o=execute(&dir.join("w"))?;scan(dir,&c.records(&c.repaired),mark)?;Some(o)},
        "rollback"=>{replace(dir,&c,mark,&c.repaired,&c.failing,temp)?;
            if gate()?!=c{return Err(rejected().into());}backup_ok(dir,&c)?;
            replace(dir,&c,mark,&c.failing,&c.original,cleanup)?;None},
        _=>return Err(rejected().into()),
    };
    if gate()?!=c{return Err(rejected().into());}backup_ok(dir,&c)?;
    scan(dir,&c.records(if action=="rollback"{&c.original}else{&c.repaired}),mark)?;
    save(dir,report,side,&Effect::new(i,observation)?)?;
    inspect(dir,run,&c)
}
fn print(dir:&Path,p:&Plan,h:&str,s:&State) {
    println!("debug_run_id={}",p.config.run_id);println!("debug_status={}",s.status());
    println!("debug_parent_run_id={}",p.config.parent.run_id);println!("debug_parent_proposal_sha256={}",p.config.parent.proposal_sha256);
    println!("debug_parent_lifecycle_verified=1");println!("debug_plan_sha256={h}");
    println!("debug_plan={}",dir.join(PLAN).display());println!("debug_preimage_sha256={}",p.config.preimage_sha256);
    println!("debug_postimage_sha256={}",p.config.postimage_sha256);println!("debug_original_manifest_sha256={}",p.config.original_manifest_sha256);
    println!("debug_diagnostic_stdout_sha256={}",p.diagnostic_stdout_sha256);println!("debug_diagnostic_stderr_sha256={}",p.diagnostic_stderr_sha256);
    for (key,entry) in [("apply",&s.apply),("validation",&s.validation),("rollback",&s.rollback)] {
        if let Some((e,h))=entry {println!("debug_{key}_sha256={h}");println!("{}",serde_json::to_string_pretty(e).expect("effect"));}
    }
    println!("debug_original_inventory_restored={}",u8::from(s.rollback.is_some()));
    println!("debug_model_invoked=0");println!("debug_arbitrary_command_authorized=0");println!("debug_evidence_verified=1");
    println!("--- Exact repair diff ---\n{}",p.unified_diff);println!("{}",serde_json::to_string_pretty(p).expect("plan"));
}
fn owner(mode:&str) {
    let(app,dir,run)=multi::owner_paths_for(mode,PREFIX,LAB).unwrap();
    let _controller=acquire_lock(&app.join("synthetic-preview.controller-lock.sqlite")).expect("close DAKZO");
    let _operation=acquire_lock(&app.join("real-edit-lab/operation-lock.sqlite")).expect("another lab operation is active");
    let gate=||bind_existing_hybrid(&app);
    let execute=|root:&Path| {let cargo=PathBuf::from(std::env::var_os(format!("{PREFIX}CARGO")).ok_or_else(rejected)?);
        execute_cargo(Target::Ids,&cargo,root,&app.join("real-edit-build-cache"))};
    let result=(||->R<(Plan,String,State)>{match mode {
        "preview"=>capture(&dir,&run,&std::env::var(format!("{PREFIX}COMMIT"))?,gate,execute),
        "review"=>inspect(&dir,&run,&gate()?),
        "apply"|"validate"|"rollback"=>operate(&dir,&run,&std::env::var(format!("{PREFIX}COMMIT"))?,&std::env::var(format!("{PREFIX}APPROVAL"))?,mode,gate,execute),
        _=>Err(rejected().into()),
    }})();
    match result {Ok((p,h,s))=>{print(&dir,&p,&h,&s);if mode=="review"{println!("debug_review_only=1")}if mode=="validate"{assert_eq!(s.status(),"VALIDATION_VERIFIED","preserve failed validation")}},
        Err(e)=>{println!("debug_run_id={run}");println!("debug_status=UNCERTAIN_OR_REJECTED");eprintln!("{e}");panic!("Preserve worktree and evidence; no automatic retry or repair")}}
}
#[cfg(test)]
mod tests {
    use super::*;
    use multi::tests::{setup, Temp};
    fn fixture()->(Temp,String,Context){
        let(d,run,i)=setup();let original=i.originals[Target::Ids.idx()].as_bytes().to_vec();
        let (_,repaired)=render(Target::Ids,&i,&Answer{code:EXPECT_IDS.join("\n")}).unwrap();
        let failing=std::str::from_utf8(&repaired).unwrap().replacen(CORRECT,INCORRECT,1).into_bytes();
        let c=Context{parent:Parent{run_id:PARENT_RUN.into(),proposal_sha256:PARENT_PROPOSAL.into(),apply_sha256:PARENT_APPLY.into(),
            validation_sha256:PARENT_VALIDATION.into(),rollback_sha256:PARENT_ROLLBACK.into(),restored_manifest_sha256:manifest(&i.binding.baseline).unwrap(),
            source_preimages:i.originals.iter().map(|x|sha(x.as_bytes())).collect()},baseline:i.binding.baseline,original,failing,repaired};(d,run,c)
    }
    fn fail(_: &Path)->R<Observation>{Ok(Observation{exit_code:101,stdout:format!("running 1 test\ntest {TEST} ... FAILED\nfailures:\n    {TEST}\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 165 filtered out; finished in 0.00s\n"),stderr:format!("thread '{TEST}' panicked at assertion `left == right` failed\n  left: false\n right: true\n"),elapsed_ms:1})}
    fn pass(_: &Path)->R<Observation>{Ok(Observation{exit_code:0,stdout:format!("running 1 test\ntest {TEST} ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 165 filtered out; finished in 0.00s\n"),stderr:String::new(),elapsed_ms:1})}
    #[test]fn mock_lifecycle_stale_approval_and_exact_restore(){
        let(d,run,c)=fixture();let(p,h,_)=capture(&d.0,&run,&"a".repeat(40),||Ok(c.clone()),fail).unwrap();
        assert!(operate(&d.0,&run,&"a".repeat(40),&"0".repeat(64),"apply",||Ok(c.clone()),|_|panic!("no execute")).is_err());
        assert!(action_absent(&d.0,"apply").unwrap());scan(&d.0,&c.records(&c.failing),&p.config.git_marker_sha256).unwrap();
        for (action,status) in [("apply","APPLIED_VERIFIED"),("validate","VALIDATION_VERIFIED"),("rollback","ROLLED_BACK_VERIFIED")]{
            assert_eq!(operate(&d.0,&run,&"a".repeat(40),&h,action,||Ok(c.clone()),pass).unwrap().2.status(),status);
        }
        assert_eq!(inspect(&d.0,&run,&c).unwrap().2.status(),"ROLLED_BACK_VERIFIED");scan(&d.0,&c.baseline,&p.config.git_marker_sha256).unwrap();
        assert!(operate(&d.0,&run,&"a".repeat(40),&h,"apply",||Ok(c.clone()),pass).is_err());
    }
    #[test]fn correctly_hashed_fabricated_parent_is_not_authority(){
        let(d,_,_)=fixture();let base=d.0.join("multi-edit-hybrid-lab");let parent=base.join(PARENT_RUN);fs::create_dir_all(&parent).unwrap();
        let bytes=serde_json::to_vec(&serde_json::json!({"schema":3,"raw_lifecycle_verified":true,"status":"ROLLED_BACK_VERIFIED","proposal_sha256":PARENT_PROPOSAL})).unwrap();
        write_new(&parent.join("hybrid-proposal.json"),&bytes).unwrap();write_new(&parent.join("hybrid-proposal.sha256"),sha(&bytes).as_bytes()).unwrap();
        assert!(bind_existing_hybrid(&d.0).is_err());
    }
    #[test]fn failed_validation_and_interrupted_intent_are_not_success(){
        let(d,run,c)=fixture();let(_,h,_)=capture(&d.0,&run,&"a".repeat(40),||Ok(c.clone()),fail).unwrap();
        operate(&d.0,&run,&"a".repeat(40),&h,"apply",||Ok(c.clone()),pass).unwrap();
        let(_,_,s)=operate(&d.0,&run,&"a".repeat(40),&h,"validate",||Ok(c.clone()),|_|Ok(Observation{exit_code:0,stdout:"running 0 tests".into(),stderr:String::new(),elapsed_ms:1})).unwrap();
        assert_eq!(s.status(),"VALIDATION_FAILED");
        assert_eq!(operate(&d.0,&run,&"a".repeat(40),&h,"rollback",||Ok(c.clone()),pass).unwrap().2.status(),"ROLLED_BACK_VERIFIED");
        let(d,run,c)=fixture();let(_,h,_)=capture(&d.0,&run,&"a".repeat(40),||Ok(c.clone()),fail).unwrap();
        write_new(&d.0.join(names("apply").0),b"incomplete").unwrap();assert!(inspect(&d.0,&run,&c).is_err());
        assert!(operate(&d.0,&run,&"a".repeat(40),&h,"apply",||Ok(c.clone()),pass).is_err());
    }
    #[test]#[ignore="explicit owner-confirmed known failing fixture and genuine 10B parent"]fn owner_preview(){owner("preview")}
    #[test]#[ignore="exact owner-approved repair plan"]fn owner_apply(){owner("apply")}
    #[test]#[ignore="separate exact owner approval for validation"]fn owner_validate(){owner("validate")}
    #[test]#[ignore="separate exact owner approval for rollback and cleanup"]fn owner_rollback(){owner("rollback")}
    #[test]#[ignore="offline retained debugging review"]fn owner_review(){owner("review")}
}
