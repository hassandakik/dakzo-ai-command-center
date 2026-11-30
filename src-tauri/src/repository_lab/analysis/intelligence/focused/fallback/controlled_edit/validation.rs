//! Phase 9B: owner-authorized validation of three exact disposable fixtures.
//! Python receives verified source bytes, never a model command or path.
//! Trusted local interpreter, bounded direct child only; not OS isolation.
use super::{R,FILES,MAX_FILE,MAX_REPORT,FileRecord,plain,read_plain,write_new,ensure_dir,exact_names,
    run_ok,commit_ok,hash_ok,rejected,sha,review,State,postimage,ACCEPTED_PARENT,ACCEPTED_HASH,
    TARGET,CANARY,save_hashed,read_hashed};
use serde::{Deserialize,Serialize};
use std::{fs,io::{self,Read},path::{Path,PathBuf},process::{Child,Command,Stdio},
    sync::mpsc,thread,time::{Duration,Instant}};

pub(in crate::repository_lab) mod proposal;

const SCOPE:&str="fixed disposable price-calculator Python validation only";
const PATCH_RUN:&str="dadccc5472bb47759c5b5893bba73dc8";
const PATCH_PLAN:&str="0172d2c29fab06f396d3f7e5182332b9e5ddffdea3c582dfa5f620af0c8200a2";
const PATCH_APPLY:&str="9c4699d5dd2941d8f74cec3c2fdfdef39bfd754270b73b14fa578e1a7e704bef";
const PATCH_ROLLBACK:&str="06fdbb0718fc9e0f53b032ab2cb7d6a4b2c89c1098e67c68612db6337ff9a1ce";
const START:&str="validation-started.json";
const REPORT:&str="validation-evidence.json";
const SIDE:&str="validation-evidence.sha256";
const LIMIT:u64=4096;
const EXE_LIMIT:u64=32*1024*1024;
const DEADLINE_MS:u64=10000;
const CASES:[&str;3]=["baseline","patched","negative"];
const ZERO:&str="test_zero_discount";
const TWENTY:&str="test_twenty_percent_discount";

// All executable text below belongs to the checked-in test harness.
// Source snippets come from exact allowlisted staged files, not argv supplied
// by an AI. No imports from the workspace, no discovery, pytest or plugins.
const HARNESS:&str=r#"import json, sys, types
if sys.implementation.name != 'cpython' or sys.version_info.major != 3 or sys.flags.optimize != 0:
    raise RuntimeError('unsupported interpreter')
p = json.loads(sys.argv[1])
if set(p) != {'case_id', 'main', 'pricing', 'tests'} or p['case_id'] not in ('baseline', 'patched', 'negative'):
    raise RuntimeError('invalid fixed input')
version = '.'.join(str(x) for x in sys.version_info[:3])
result = {'implementation': 'cpython', 'version': version, 'syntax_ok': False, 'tests': []}
try:
    compile(p['main'], 'src/main.py', 'exec', dont_inherit=True, optimize=0)
    pricing_code = compile(p['pricing'], 'src/pricing.py', 'exec', dont_inherit=True, optimize=0)
    tests_code = compile(p['tests'], 'tests/test_pricing.py', 'exec', dont_inherit=True, optimize=0)
except SyntaxError:
    print(json.dumps(result, separators=(',', ':')))
    sys.exit(2)
result['syntax_ok'] = True
mod = types.ModuleType('pricing')
sys.modules['pricing'] = mod
exec(pricing_code, mod.__dict__)
namespace = {'__name__': 'controlled_tests'}
exec(tests_code, namespace)
names = ['test_zero_discount']
if p['case_id'] != 'baseline':
    names.append('test_twenty_percent_discount')
for name in names:
    try:
        namespace[name]()
    except AssertionError:
        result['tests'].append({'name': name, 'passed': False})
    else:
        result['tests'].append({'name': name, 'passed': True})
print(json.dumps(result, separators=(',', ':')))
sys.exit(0 if all(t['passed'] for t in result['tests']) else 1)
"#;

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Parent{
    patch_run_id:String,plan_sha256:String,apply_sha256:String,rollback_sha256:String,
    fallback_run_id:String,fallback_sha256:String,before_manifest_sha256:String,after_manifest_sha256:String
}
fn parent(repo:&Path,patches:&Path,run:&str,fallback:&str,fallback_hash:&str)->R<Parent>{
    if !run_ok(run){return Err(rejected().into())}
    plain(repo,true)?;plain(patches,true)?;
    let(p,h,state)=review(&patches.join(run),run,repo,fallback,fallback_hash)?;
    let State::RolledBack(a,r)=state else{return Err(rejected().into())};
    Ok(Parent{patch_run_id:run.into(),plan_sha256:h,apply_sha256:a,rollback_sha256:r,
        fallback_run_id:fallback.into(),fallback_sha256:fallback_hash.into(),
        before_manifest_sha256:p.before_manifest_sha256,after_manifest_sha256:p.after_manifest_sha256})
}
fn accepted_parent(repo:&Path,patches:&Path)->R<Parent>{
    let p=parent(repo,patches,PATCH_RUN,ACCEPTED_PARENT,ACCEPTED_HASH)?;
    if p.plan_sha256!=PATCH_PLAN||p.apply_sha256!=PATCH_APPLY||p.rollback_sha256!=PATCH_ROLLBACK{return Err(rejected().into())}
    Ok(p)
}
fn sources(case:&str)->R<Vec<(&'static str,String)>>{
    if !CASES.contains(&case){return Err(rejected().into())}
    let patched=postimage();
    let negative=patched.replace("discounted_price(100, 20) == 80","discounted_price(100, 20) == 81");
    if negative==patched{return Err(rejected().into())}
    Ok(FILES.iter().map(|(p,s)|(*p,if *p==TARGET{
        match case{"baseline"=>(*s).into(),"patched"=>patched.clone(),_=>negative.clone()}
    }else{(*s).into()})).collect())
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Payload{case_id:String,main:String,pricing:String,tests:String}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct CaseSpec{case_id:String,manifest_sha256:String,payload_sha256:String,expected_tests:usize}
fn spec(case:&str,files:&[(&str,String)])->R<(CaseSpec,Payload)>{
    if files!=sources(case)?.as_slice(){return Err(rejected().into())}
    let records:Vec<_>=files.iter().map(|(p,s)|FileRecord{relative_path:(*p).into(),
        bytes:s.len(),lines:s.lines().count(),sha256:sha(s.as_bytes())}).collect();
    let payload=Payload{case_id:case.into(),main:files[1].1.clone(),pricing:files[2].1.clone(),tests:files[3].1.clone()};
    let hash=sha(&serde_json::to_vec(&payload)?);
    Ok((CaseSpec{case_id:case.into(),manifest_sha256:sha(&serde_json::to_vec(&records)?),
        payload_sha256:hash,expected_tests:if case=="baseline"{1}else{2}},payload))
}
fn expected_specs()->R<Vec<CaseSpec>>{
    CASES.iter().map(|case|Ok(spec(case,&sources(case)?)?.0)).collect()
}
fn stage(dir:&Path,case:&str)->R<()>{
    let files=sources(case)?;
    let root=dir.join("workspace");
    fs::create_dir(dir)?;
    for p in [&root,&root.join("src"),&root.join("tests"),&dir.join("protected")]{
        fs::create_dir(p)?;plain(p,true)?;
    }
    for (p,s) in files{write_new(&root.join(p),s.as_bytes())?;}
    write_new(&dir.join("protected/canary.txt"),CANARY)?;
    Ok(())
}
fn read_stage(dir:&Path,case:&str)->R<(CaseSpec,Payload)>{
    exact_names(dir,&["workspace","protected"])?;
    let root=dir.join("workspace");
    exact_names(&root,&["README.md","src","tests"])?;
    exact_names(&root.join("src"),&["main.py","pricing.py"])?;
    exact_names(&root.join("tests"),&["test_pricing.py"])?;
    exact_names(&dir.join("protected"),&["canary.txt"])?;
    if read_plain(&dir.join("protected/canary.txt"),64)?!=CANARY{return Err(rejected().into())}
    let mut files=Vec::new();
    for (p,_) in FILES{files.push((p,String::from_utf8(read_plain(&root.join(p),MAX_FILE)?)?));}
    spec(case,&files)
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Config{
    schema:u32,scope:String,run_id:String,implementation_commit:String,parent:Parent,
    python_exe_sha256:String,harness_sha256:String,deadline_ms:u64,output_limit_bytes:u64,
    cases:Vec<CaseSpec>,fixed_validation_authorized:bool,real_project_write_authorized:bool
}
impl Config{
    fn new(run:&str,commit:&str,p:&Parent,python_hash:&str)->R<Self>{
        if !run_ok(run)||!commit_ok(commit)||!hash_ok(python_hash)||run==p.patch_run_id||run==p.fallback_run_id{
            return Err(rejected().into())
        }
        let cases=expected_specs()?;
        if cases[0].manifest_sha256!=p.before_manifest_sha256||cases[1].manifest_sha256!=p.after_manifest_sha256||
            cases[2].manifest_sha256==cases[1].manifest_sha256{return Err(rejected().into())}
        Ok(Self{schema:1,scope:SCOPE.into(),run_id:run.into(),implementation_commit:commit.into(),parent:p.clone(),
            python_exe_sha256:python_hash.into(),harness_sha256:sha(HARNESS.as_bytes()),deadline_ms:DEADLINE_MS,
            output_limit_bytes:LIMIT,cases,fixed_validation_authorized:true,real_project_write_authorized:false})
    }
    fn valid(&self,p:&Parent)->bool{
        Self::new(&self.run_id,&self.implementation_commit,p,&self.python_exe_sha256).map(|c|c==*self).unwrap_or(false)
    }
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct TestResult{name:String,passed:bool}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Outcome{implementation:String,version:String,syntax_ok:bool,tests:Vec<TestResult>}
fn version_ok(s:&str)->bool{
    let parts:Vec<_>=s.split('.').collect();
    s.len()<=32&&parts.len()==3&&parts[0]=="3"&&parts.iter().all(|p|!p.is_empty()&&p.bytes().all(|b|b.is_ascii_digit()))
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Observation{exit_code:i32,stdout:String,stderr:String,elapsed_ms:u64}
impl Observation{
    fn valid(&self)->bool{
        self.stdout.len() as u64<=LIMIT&&self.stderr.len() as u64<=LIMIT&&self.elapsed_ms<=DEADLINE_MS+2000
    }
}
fn parse(o:&Observation)->Option<Outcome>{
    let r:Outcome=serde_json::from_str(&o.stdout).ok()?;
    if r.implementation!="cpython"||!version_ok(&r.version)||r.tests.len()>2{return None}
    Some(r)
}
fn expected_tests(case:&str)->Vec<TestResult>{
    let mut v=vec![TestResult{name:ZERO.into(),passed:true}];
    if case!="baseline"{v.push(TestResult{name:TWENTY.into(),passed:case!="negative"})}v
}
fn classify(case:&str,o:&Observation,r:Option<&Outcome>)->&'static str{
    let expected_exit=if case=="negative"{1}else{0};
    if o.stderr.is_empty()&&o.exit_code==expected_exit&&r.is_some_and(|v|v.syntax_ok&&v.tests==expected_tests(case)){
        if case=="negative"{"EXPECTED_FAILURE_DETECTED"}else{"EXPECTED_PASS"}
    }else{"UNEXPECTED_RESULT"}
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Part{
    case:CaseSpec,observation:Observation,stdout_sha256:String,stderr_sha256:String,
    parsed:Option<Outcome>,classification:String
}
impl Part{
    fn new(c:&CaseSpec,o:Observation)->R<Self>{
        if !o.valid(){return Err(rejected().into())}
        let parsed=parse(&o);let classification=classify(&c.case_id,&o,parsed.as_ref()).into();
        Ok(Self{case:c.clone(),stdout_sha256:sha(o.stdout.as_bytes()),stderr_sha256:sha(o.stderr.as_bytes()),
            observation:o,parsed,classification})
    }
    fn valid(&self,c:&CaseSpec)->bool{Self::new(c,self.observation.clone()).map(|p|p==*self).unwrap_or(false)}
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Report{
    schema:u32,scope:String,config:Config,status:String,parts:Vec<Part>,
    positive_cases_passed:usize,expected_failure_detected:bool,all_syntax_checks_passed:bool,
    staged_fixtures_unchanged:bool,parent_evidence_unchanged:bool,protected_canaries_unchanged:bool,
    direct_processes_exited:bool,model_invoked:bool,live_project_access:bool,
    real_project_write_authorized:bool,process_tree_containment_verified:bool,network_isolation_verified:bool
}
impl Report{
    fn new(c:&Config,parts:Vec<Part>)->R<Self>{
        if parts.len()!=CASES.len()||!parts.iter().zip(&c.cases).all(|(p,s)|p.valid(s)){return Err(rejected().into())}
        let positives=parts[..2].iter().filter(|p|p.classification=="EXPECTED_PASS").count();
        let negative=parts[2].classification=="EXPECTED_FAILURE_DETECTED";
        let syntax=parts.iter().all(|p|p.parsed.as_ref().is_some_and(|v|v.syntax_ok));
        let same_version=parts.first().and_then(|p|p.parsed.as_ref()).is_some_and(|v|
            parts.iter().all(|p|p.parsed.as_ref().is_some_and(|x|x.version==v.version)));
        let status=if positives==2&&negative&&syntax&&same_version{"VALIDATION_VERIFIED"}else{"VALIDATION_FAILED"};
        Ok(Self{schema:1,scope:SCOPE.into(),config:c.clone(),status:status.into(),parts,
            positive_cases_passed:positives,expected_failure_detected:negative,all_syntax_checks_passed:syntax,
            staged_fixtures_unchanged:true,parent_evidence_unchanged:true,protected_canaries_unchanged:true,
            direct_processes_exited:true,model_invoked:false,live_project_access:false,real_project_write_authorized:false,
            process_tree_containment_verified:false,network_isolation_verified:false})
    }
    fn valid(&self,c:&Config)->bool{
        Self::new(c,self.parts.clone()).map(|r|r==*self).unwrap_or(false)
    }
}
fn validate_stages(dir:&Path,c:&Config)->R<()>{
    for s in &c.cases{
        let (actual,_)=read_stage(&dir.join(&s.case_id),&s.case_id)?;
        if actual!=*s{return Err(rejected().into())}
    }Ok(())
}
fn read_review<P>(dir:&Path,run:&str,mut load_parent:P)->R<(Report,String)>
where P:FnMut()->R<Parent>{
    if !run_ok(run){return Err(rejected().into())}
    plain(dir,true)?;
    let c:Config=serde_json::from_slice(&read_plain(&dir.join(START),MAX_REPORT)?)?;
    if c.run_id!=run||!c.valid(&load_parent()?){return Err(rejected().into())}
    validate_stages(dir,&c)?;
    let(r,h):(Report,String)=read_hashed(dir,REPORT,SIDE)?;
    if !r.valid(&c){return Err(rejected().into())}Ok((r,h))
}
fn capture<P,F>(dir:&Path,run:&str,commit:&str,python_hash:&str,mut load_parent:P,mut execute:F)->R<(Report,String)>
where P:FnMut()->R<Parent>,F:FnMut(&Path,&Payload)->R<Observation>{
    let p=load_parent()?;let c=Config::new(run,commit,&p,python_hash)?;
    fs::create_dir(dir)?;plain(dir,true)?;
    write_new(&dir.join(START),&serde_json::to_vec_pretty(&c)?)?;
    for s in &c.cases{stage(&dir.join(&s.case_id),&s.case_id)?;}
    validate_stages(dir,&c)?;
    let mut parts=Vec::new();
    for s in &c.cases{
        if load_parent()?!=p{return Err(rejected().into())}
        let case_dir=dir.join(&s.case_id);let(actual,payload)=read_stage(&case_dir,&s.case_id)?;
        if actual!=*s{return Err(rejected().into())}
        let o=execute(&case_dir.join("workspace"),&payload)?;
        if read_stage(&case_dir,&s.case_id)?.0!=*s{return Err(rejected().into())}
        parts.push(Part::new(s,o)?);
    }
    validate_stages(dir,&c)?;
    if load_parent()?!=p{return Err(rejected().into())}
    let r=Report::new(&c,parts)?;
    save_hashed(dir,REPORT,SIDE,&r)?;
    read_review(dir,run,load_parent)
}

fn python_hash(path:&Path)->R<String>{
    if !path.is_absolute()||!path.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("python.exe"))||
        path.components().any(|c|c.as_os_str().to_string_lossy().eq_ignore_ascii_case("WindowsApps")){
        return Err(rejected().into())
    }
    plain(path.parent().ok_or_else(rejected)?,true)?;
    Ok(sha(&read_plain(path,EXE_LIMIT)?))
}
fn read_pipe<T:Read+Send+'static>(r:T)->mpsc::Receiver<io::Result<Vec<u8>>>{
    let(tx,rx)=mpsc::channel();
    thread::spawn(move||{let mut b=Vec::new();let result=r.take(LIMIT+1).read_to_end(&mut b).map(|_|b);let _=tx.send(result);});rx
}
struct DirectChild(Child);
impl Drop for DirectChild{
    fn drop(&mut self){
        if matches!(self.0.try_wait(),Ok(Some(_))){return}
        let _=self.0.kill();
        let until=Instant::now()+Duration::from_secs(1);
        while Instant::now()<until{
            if matches!(self.0.try_wait(),Ok(Some(_))){break}
            thread::sleep(Duration::from_millis(20));
        }
    }
}
fn execute_python(path:&Path,expected:&str,workspace:&Path,payload:&Payload)->R<Observation>{
    execute_python_cancel(path,expected,workspace,payload,&std::sync::atomic::AtomicBool::new(false))
}
fn execute_python_cancel(path:&Path,expected:&str,workspace:&Path,payload:&Payload,cancel:&std::sync::atomic::AtomicBool)->R<Observation>{
    use std::sync::atomic::Ordering;
    if cancel.load(Ordering::Acquire){return Err(rejected().into())}
    if python_hash(path)?!=expected{return Err(rejected().into())}
    let expected_payload=spec(&payload.case_id,&sources(&payload.case_id)?)?.1;
    if *payload!=expected_payload{return Err(rejected().into())}
    let arg=serde_json::to_string(payload)?;
    if arg.len()>4096{return Err(rejected().into())}
    let mut cmd=Command::new(path);
    cmd.args(["-I","-S","-B","-c",HARNESS,arg.as_str()])
        .current_dir(workspace).env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]{
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        cmd.env("SystemRoot",std::env::var_os("SystemRoot").ok_or_else(rejected)?);
    }
    let clock=Instant::now();let deadline=clock+Duration::from_millis(DEADLINE_MS);
    if cancel.load(Ordering::Acquire){return Err(rejected().into())}
    let mut child=DirectChild(cmd.spawn()?);
    let out=read_pipe(child.0.stdout.take().ok_or_else(rejected)?);
    let err=read_pipe(child.0.stderr.take().ok_or_else(rejected)?);
    let status=loop{
        if cancel.load(Ordering::Acquire){return Err(io::Error::new(io::ErrorKind::Interrupted,"fixed validation cancellation requested").into())}
        if Instant::now()>=deadline{return Err(io::Error::new(io::ErrorKind::TimedOut,"fixed validation direct child timed out").into())}
        if let Some(s)=child.0.try_wait()?{break s}
        thread::sleep(Duration::from_millis(20));
    };
    let stdout=out.recv_timeout(Duration::from_millis(800))??;
    let stderr=err.recv_timeout(Duration::from_millis(800))??;
    if cancel.load(Ordering::Acquire)||stdout.len() as u64>LIMIT||stderr.len() as u64>LIMIT||python_hash(path)?!=expected{return Err(rejected().into())}
    let o=Observation{exit_code:status.code().ok_or_else(rejected)?,stdout:String::from_utf8(stdout)?,
        stderr:String::from_utf8(stderr)?,elapsed_ms:clock.elapsed().as_millis() as u64};
    if !o.valid(){return Err(rejected().into())}Ok(o)
}

fn owner_paths(mode:&str)->R<(PathBuf,PathBuf,PathBuf,String)>{
    if !cfg!(all(windows,debug_assertions))||std::env::var("DAKZO_VALIDATION_MODE")?!=mode{return Err(rejected().into())}
    for(k,_)in std::env::vars_os(){
        let k=k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||k.starts_with("DAKZO_REPO_LAB_")||
            k.starts_with("DAKZO_REPO_LIVE_")||k.starts_with("DAKZO_REAL_")||k.starts_with("DAKZO_PATCH_")||
            k.starts_with("DAKZO_VALIDATION_")&&!matches!(k.as_str(),"DAKZO_VALIDATION_MODE"|"DAKZO_VALIDATION_RUN"|"DAKZO_VALIDATION_COMMIT"|"DAKZO_VALIDATION_PYTHON"){
            return Err(rejected().into())
        }
    }
    let run=std::env::var("DAKZO_VALIDATION_RUN")?;
    if !run_ok(&run){return Err(rejected().into())}
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(rejected)?);
    if !local.is_absolute(){return Err(rejected().into())}
    let app=local.join("com.dakzo.foundationpreview");let repo=app.join("repository-lab");
    let patches=app.join("patch-lab");let base=app.join("validation-lab");
    plain(&local,true)?;plain(&app,true)?;plain(&repo,true)?;plain(&patches,true)?;
    if mode=="validate"{ensure_dir(&base)?}else{plain(&base,true)?;}
    Ok((base.join(&run),repo,patches,run))
}
fn print(dir:&Path,r:&Report,h:&str){
    println!("controlled_validation_run_id={}",r.config.run_id);
    println!("controlled_validation_status={}",r.status);
    println!("controlled_validation_positive_cases_passed={}/2",r.positive_cases_passed);
    println!("controlled_validation_expected_failure_detected={}",u8::from(r.expected_failure_detected));
    println!("controlled_validation_all_syntax_checks_passed={}",u8::from(r.all_syntax_checks_passed));
    for p in &r.parts{
        println!("controlled_validation_case={} classification={} exit_code={} elapsed_ms={}",
            p.case.case_id,p.classification,p.observation.exit_code,p.observation.elapsed_ms);
    }
    println!("controlled_validation_parent_unchanged=1");
    println!("controlled_validation_fixtures_unchanged=1");
    println!("controlled_validation_canaries_unchanged=1");
    println!("controlled_validation_model_invoked=0");
    println!("controlled_validation_real_project_write_authorized=0");
    println!("controlled_validation_evidence={}",dir.join(REPORT).display());
    println!("controlled_validation_evidence_sha256={h}");
    println!("controlled_validation_evidence_verified=1");
    println!("{}",serde_json::to_string_pretty(r).expect("serializable evidence"));
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::tests::Fixture;
    use serde_json::json;
    use uuid::Uuid;
    pub(super) fn setup()->(Fixture,Parent){
        let f=Fixture::new();let(_,h)=f.preview();f.change(&h,false).unwrap();f.change(&h,true).unwrap();
        let p=parent(&f.repo,f.dir.parent().unwrap(),&f.run,&f.parent,&f.parent_hash).unwrap();(f,p)
    }
    fn id()->String{Uuid::new_v4().simple().to_string()}
    pub(super) fn mock(payload:&Payload)->Observation{
        let case=&payload.case_id;let o=Outcome{implementation:"cpython".into(),version:"3.12.10".into(),
            syntax_ok:true,tests:expected_tests(case)};
        Observation{exit_code:if case=="negative"{1}else{0},stdout:serde_json::to_string(&o).unwrap()+"\n",
            stderr:String::new(),elapsed_ms:10}
    }
    #[test]fn exact_staged_cases_and_manifests(){
        let(f,p)=setup();let run=id();let dir=f.repo.join(&run);
        let(r,_)=capture(&dir,&run,&"e".repeat(40),&"f".repeat(64),||Ok(p.clone()),|_,v|Ok(mock(v))).unwrap();
        assert_eq!(r.status,"VALIDATION_VERIFIED");assert_eq!(r.positive_cases_passed,2);
        assert!(r.expected_failure_detected&&r.all_syntax_checks_passed);
        assert_eq!(r.config.cases[0].manifest_sha256,p.before_manifest_sha256);
        assert_eq!(r.config.cases[1].manifest_sha256,p.after_manifest_sha256);
        assert_ne!(r.config.cases[2].manifest_sha256,p.after_manifest_sha256);
        assert!(!r.process_tree_containment_verified&&!r.network_isolation_verified);
    }
    #[test]fn wrong_exit_or_missing_tests_never_pass(){
        let(f,p)=setup();let run=id();let dir=f.repo.join(&run);
        let(r,_)=capture(&dir,&run,&"e".repeat(40),&"f".repeat(64),||Ok(p.clone()),|_,v|{
            let mut o=mock(v);
            if v.case_id=="negative"{o.exit_code=0}
            if v.case_id=="patched"{o.stdout=json!({"implementation":"cpython","version":"3.12.10","syntax_ok":true,"tests":[]}).to_string()}
            Ok(o)
        }).unwrap();
        assert_eq!(r.status,"VALIDATION_FAILED");assert_eq!(r.positive_cases_passed,1);assert!(!r.expected_failure_detected);
    }
    #[test]fn extra_schema_or_output_is_rejected(){
        let o=Observation{exit_code:0,stdout:json!({"implementation":"cpython","version":"3.12.10","syntax_ok":true,
            "tests":[{"name":ZERO,"passed":true}],"command":"extra"}).to_string(),stderr:String::new(),elapsed_ms:1};
        assert!(parse(&o).is_none());
        let c=expected_specs().unwrap();
        let mut o=o;o.stdout="x".repeat(LIMIT as usize+1);
        assert!(Part::new(&c[0],o).is_err());
        assert!(sources("../outside").is_err());
    }
    #[test]fn applied_parent_is_not_enough(){
        let f=Fixture::new();let(_,h)=f.preview();
        assert!(parent(&f.repo,f.dir.parent().unwrap(),&f.run,&f.parent,&f.parent_hash).is_err());
        f.change(&h,false).unwrap();
        assert!(parent(&f.repo,f.dir.parent().unwrap(),&f.run,&f.parent,&f.parent_hash).is_err());
        f.change(&h,true).unwrap();
        assert!(parent(&f.repo,f.dir.parent().unwrap(),&f.run,&f.parent,&f.parent_hash).is_ok());
    }
    #[test]fn interrupted_or_changed_fixture_is_not_replayed(){
        let(f,p)=setup();let run=id();let dir=f.repo.join(&run);
        assert!(capture(&dir,&run,&"e".repeat(40),&"f".repeat(64),||Ok(p.clone()),|workspace,v|{
            fs::write(workspace.join("src/pricing.py"),b"changed").unwrap();Ok(mock(v))
        }).is_err());
        assert!(dir.join(START).exists()&&!dir.join(REPORT).exists());
        assert!(read_review(&dir,&run,||Ok(p.clone())).is_err());
        assert!(capture(&dir,&run,&"e".repeat(40),&"f".repeat(64),||Ok(p.clone()),|_,v|Ok(mock(v))).is_err());
    }
    #[test]fn review_recomputes_scores_and_binds_parent(){
        let(f,p)=setup();let run=id();let dir=f.repo.join(&run);
        let(mut r,h)=capture(&dir,&run,&"e".repeat(40),&"f".repeat(64),||Ok(p.clone()),|_,v|Ok(mock(v))).unwrap();
        assert_eq!(read_review(&dir,&run,||Ok(p.clone())).unwrap().1,h);
        let mut changed=p.clone();changed.rollback_sha256="a".repeat(64);
        assert!(read_review(&dir,&run,||Ok(changed.clone())).is_err());
        r.parts[2].classification="EXPECTED_PASS".into();
        let b=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(dir.join(REPORT),&b).unwrap();fs::write(dir.join(SIDE),sha(&b)).unwrap();
        assert!(read_review(&dir,&run,||Ok(p.clone())).is_err());
    }
    #[test]fn syntax_error_and_wrong_test_names_never_validate(){
        let (s,p)=spec("patched",&sources("patched").unwrap()).unwrap();
        let mut o=mock(&p);let mut parsed=parse(&o).unwrap();parsed.syntax_ok=false;
        o.stdout=serde_json::to_string(&parsed).unwrap();assert_eq!(Part::new(&s,o).unwrap().classification,"UNEXPECTED_RESULT");
        parsed.syntax_ok=true;parsed.tests[1].name="other".into();let mut o=mock(&p);
        o.stdout=serde_json::to_string(&parsed).unwrap();assert_eq!(Part::new(&s,o).unwrap().classification,"UNEXPECTED_RESULT");
    }
    #[test]
    #[ignore="requires explicit owner-run fixed Python validation"]
    fn owner_validate(){
        let(dir,repo,patches,run)=owner_paths("validate").unwrap();
        let commit=std::env::var("DAKZO_VALIDATION_COMMIT").unwrap();
        let exe=PathBuf::from(std::env::var_os("DAKZO_VALIDATION_PYTHON").expect("trusted Python path required"));
        let hash=python_hash(&exe).expect("trusted local python.exe required");
        let result=capture(&dir,&run,&commit,&hash,||accepted_parent(&repo,&patches),|cwd,p|execute_python(&exe,&hash,cwd,p));
        let(r,h)=match result{Ok(v)=>v,Err(_)=>{
            println!("controlled_validation_status=UNCERTAIN_OR_REJECTED");
            panic!("Validation rejected or interrupted; preserve the run and do not retry.")
        }};
        print(&dir,&r,&h);assert_eq!(r.status,"VALIDATION_VERIFIED","validation failed; preserve original evidence");
    }
    #[test]
    #[ignore="requires explicit owner-run offline validation evidence review"]
    fn owner_review(){
        let(dir,repo,patches,run)=owner_paths("review").unwrap();
        let(r,h)=read_review(&dir,&run,||accepted_parent(&repo,&patches)).unwrap();print(&dir,&r,&h);
        println!("controlled_validation_review_only=1");
    }
}
