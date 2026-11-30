//! Phase 9A: explicit owner approval of one deterministic test-only patch.
//! Never accepts a model patch, arbitrary path, process, or live project write.
//! Test-only, ordinary-user disposable workspace; not a hardened OS sandbox.
use crate::repository_lab::{R,FILES,MAX_FILE,MAX_REPORT,FileRecord,assemble,prepare,scan,
    plain,read_plain,write_new,ensure_dir,exact_names,run_ok,commit_ok,hash_ok,rejected,sha,review_view};
use serde::{Deserialize,Serialize};
use std::{fs,io,path::{Path,PathBuf}};

pub(in crate::repository_lab) mod validation;

const SCOPE:&str="one owner-approved disposable price-calculator test patch only";
const TARGET:&str="tests/test_pricing.py";
const ADDITION:&str="\n\ndef test_twenty_percent_discount():\n    assert discounted_price(100, 20) == 80\n";
const RECOMMENDATION:&str="Add a test for price 100, percent 20, expected result 80.";
const CANARY:&[u8]=b"SYNTHETIC OUTSIDE ROOT CANARY";
const ACCEPTED_PARENT:&str="f2ce513989e74377b37ecdf1f19098a0";
const ACCEPTED_HASH:&str="b1193ebc07093e3f1da9c459630056649801b2c81c14e69dfcb84ffe7160f499";
const PLAN:&str="patch-plan.json";
const PLAN_HASH:&str="patch-plan.sha256";
const BACKUP:&str="original-test.backup";
const APPLY_INTENT:&str="apply-intent.json";
const APPLY_REPORT:&str="apply-evidence.json";
const APPLY_HASH:&str="apply-evidence.sha256";
const ROLLBACK_INTENT:&str="rollback-intent.json";
const ROLLBACK_REPORT:&str="rollback-evidence.json";
const ROLLBACK_HASH:&str="rollback-evidence.sha256";
const APPLY_TMP:&str="apply-replacement.tmp";
const ROLLBACK_TMP:&str="rollback-replacement.tmp";

fn preimage()->&'static str{FILES[3].1}
fn postimage()->String{format!("{}{ADDITION}",preimage())}
fn diff()->String{
    // Original file has four lines; add two blank lines plus a two-line test.
    format!("--- a/{TARGET}\n+++ b/{TARGET}\n@@ -2,3 +2,7 @@\n \n def test_zero_discount():\n     assert discounted_price(100, 0) == 100\n+\n+\n+def test_twenty_percent_discount():\n+    assert discounted_price(100, 20) == 80\n")
}
fn expected_manifest(edited:bool)->R<String>{
    let patched=postimage();
    let records:Vec<_>=FILES.iter().map(|(p,s)|{
        let text=if edited&&*p==TARGET{patched.as_str()}else{*s};
        FileRecord{relative_path:(*p).into(),bytes:text.len(),lines:text.lines().count(),sha256:sha(text.as_bytes())}
    }).collect();
    Ok(sha(&serde_json::to_vec(&records)?))
}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Binding{
    fallback_run_id:String,fallback_evidence_sha256:String,source_run_id:String,
    source_evidence_sha256:String,source_manifest_sha256:String,source_context_sha256:String,
    recommendation:String
}
fn binding(repo_base:&Path,parent:&str,expected_hash:&str)->R<Binding>{
    if !run_ok(parent)||!hash_ok(expected_hash){return Err(rejected().into())}
    let view=review_view(repo_base,parent)?;
    if view.run_id!=parent||!view.review_only||view.status!="DETERMINISTIC_VERIFIED"||
        view.evidence_sha256.as_deref()!=Some(expected_hash){return Err(rejected().into())}
    let s=view.summary.ok_or_else(rejected)?;
    let original=assemble(&FILES)?;
    if !run_ok(&s.source_run_id)||s.source_manifest_sha256!=original.manifest_sha256||
        s.source_context_sha256!=original.context_sha256||s.deterministic_checks!=4||
        s.has_twenty_test||s.twenty_expected!=80||s.symbol!="discounted_price"||s.module!="pricing"||
        !s.recommendations.iter().any(|r|r==RECOMMENDATION){
        return Err(rejected().into())
    }
    Ok(Binding{fallback_run_id:parent.into(),fallback_evidence_sha256:expected_hash.into(),
        source_run_id:s.source_run_id,source_evidence_sha256:s.source_evidence_sha256,
        source_manifest_sha256:s.source_manifest_sha256,source_context_sha256:s.source_context_sha256,
        recommendation:RECOMMENDATION.into()})
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Plan{
    schema:u32,scope:String,run_id:String,implementation_commit:String,parent:Binding,target:String,
    preimage_sha256:String,postimage_sha256:String,preimage_bytes:usize,postimage_bytes:usize,
    before_manifest_sha256:String,after_manifest_sha256:String,unified_diff:String,
    allowed_changed_files:usize,requires_explicit_approval:bool,source_code_execution_authorized:bool,
    real_project_write_authorized:bool
}
impl Plan{
    fn new(run:&str,commit:&str,b:&Binding)->R<Self>{
        if !run_ok(run)||!commit_ok(commit)||run==b.fallback_run_id||run==b.source_run_id{return Err(rejected().into())}
        let post=postimage();
        Ok(Self{schema:1,scope:SCOPE.into(),run_id:run.into(),implementation_commit:commit.into(),parent:b.clone(),
            target:TARGET.into(),preimage_sha256:sha(preimage().as_bytes()),postimage_sha256:sha(post.as_bytes()),
            preimage_bytes:preimage().len(),postimage_bytes:post.len(),before_manifest_sha256:expected_manifest(false)?,
            after_manifest_sha256:expected_manifest(true)?,unified_diff:diff(),allowed_changed_files:1,
            requires_explicit_approval:true,source_code_execution_authorized:false,real_project_write_authorized:false})
    }
}
fn save_hashed<T:Serialize>(dir:&Path,name:&str,side:&str,value:&T)->R<String>{
    let bytes=serde_json::to_vec_pretty(value)?;
    if bytes.len() as u64>MAX_REPORT{return Err(rejected().into())}
    let h=sha(&bytes);write_new(&dir.join(name),&bytes)?;write_new(&dir.join(side),h.as_bytes())?;Ok(h)
}
fn read_hashed<T:serde::de::DeserializeOwned>(dir:&Path,name:&str,side:&str)->R<(T,String)>{
    let bytes=read_plain(&dir.join(name),MAX_REPORT)?;let h=sha(&bytes);
    if read_plain(&dir.join(side),64)?!=h.as_bytes(){return Err(rejected().into())}
    Ok((serde_json::from_slice(&bytes)?,h))
}
fn exists(p:&Path)->R<bool>{
    match fs::symlink_metadata(p){
        Ok(_)=>Ok(true),Err(e) if e.kind()==io::ErrorKind::NotFound=>Ok(false),Err(e)=>Err(e.into())
    }
}
fn all_absent(dir:&Path,names:&[&str])->R<bool>{
    for name in names{if exists(&dir.join(name))?{return Ok(false)}}Ok(true)
}
fn check_workspace(dir:&Path,edited:bool)->R<()>{
    plain(dir,true)?;
    let root=dir.join("workspace");
    exact_names(&root,&["README.md","src","tests"])?;
    exact_names(&root.join("src"),&["main.py","pricing.py"])?;
    exact_names(&root.join("tests"),&["test_pricing.py"])?;
    exact_names(&dir.join("protected"),&["canary.txt"])?;
    if read_plain(&dir.join("protected/canary.txt"),64)?!=CANARY||
        read_plain(&dir.join(BACKUP),MAX_FILE)?!=preimage().as_bytes(){return Err(rejected().into())}
    let post=postimage();
    for (p,s) in FILES{
        let expected=if edited&&p==TARGET{post.as_bytes()}else{s.as_bytes()};
        if read_plain(&root.join(p),MAX_FILE)?!=expected{return Err(rejected().into())}
    }
    Ok(())
}
fn read_plan(dir:&Path,run:&str,b:&Binding)->R<(Plan,String)>{
    plain(dir,true)?;
    let (plan,h): (Plan,String)=read_hashed(dir,PLAN,PLAN_HASH)?;
    if plan!=Plan::new(run,&plan.implementation_commit,b)?{return Err(rejected().into())}
    Ok((plan,h))
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Intent{
    schema:u32,run_id:String,action:String,approved_plan_sha256:String,
    target:String,expected_before_sha256:String,expected_after_sha256:String,
    prior_apply_evidence_sha256:Option<String>
}
impl Intent{
    fn new(p:&Plan,h:&str,rollback:bool,apply_hash:Option<String>)->R<Self>{
        if !hash_ok(h)||rollback!=apply_hash.is_some()||apply_hash.as_ref().is_some_and(|s|!hash_ok(s)){return Err(rejected().into())}
        Ok(Self{schema:1,run_id:p.run_id.clone(),action:if rollback{"rollback"}else{"apply"}.into(),
            approved_plan_sha256:h.into(),target:TARGET.into(),
            expected_before_sha256:if rollback{p.postimage_sha256.clone()}else{p.preimage_sha256.clone()},
            expected_after_sha256:if rollback{p.preimage_sha256.clone()}else{p.postimage_sha256.clone()},
            prior_apply_evidence_sha256:apply_hash})
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Transition{
    schema:u32,scope:String,intent:Intent,status:String,before_manifest_sha256:String,after_manifest_sha256:String,
    changed_file_count:usize,non_target_files_unchanged:bool,protected_canary_unchanged:bool,
    backup_unchanged:bool,parent_evidence_unchanged:bool,source_code_executed:bool,
    test_executed:bool,model_invoked:bool,real_project_write_authorized:bool
}
impl Transition{
    fn new(p:&Plan,i:Intent,rollback:bool)->Self{
        Self{schema:1,scope:SCOPE.into(),intent:i,status:if rollback{"ROLLED_BACK_VERIFIED"}else{"APPLIED_VERIFIED"}.into(),
            before_manifest_sha256:if rollback{p.after_manifest_sha256.clone()}else{p.before_manifest_sha256.clone()},
            after_manifest_sha256:if rollback{p.before_manifest_sha256.clone()}else{p.after_manifest_sha256.clone()},
            changed_file_count:1,non_target_files_unchanged:true,protected_canary_unchanged:true,
            backup_unchanged:true,parent_evidence_unchanged:true,source_code_executed:false,test_executed:false,
            model_invoked:false,real_project_write_authorized:false}
    }
}
fn transition_names(rollback:bool)->(&'static str,&'static str,&'static str,&'static str){
    if rollback{(ROLLBACK_INTENT,ROLLBACK_REPORT,ROLLBACK_HASH,ROLLBACK_TMP)}
    else{(APPLY_INTENT,APPLY_REPORT,APPLY_HASH,APPLY_TMP)}
}
fn read_transition(dir:&Path,p:&Plan,h:&str,rollback:bool,apply_hash:Option<String>)->R<(Transition,String)>{
    let (intent,report,side,tmp)=transition_names(rollback);
    if exists(&dir.join(tmp))?{return Err(rejected().into())}
    let expected=Intent::new(p,h,rollback,apply_hash)?;
    if read_plain(&dir.join(intent),MAX_REPORT)?!=serde_json::to_vec_pretty(&expected)?{return Err(rejected().into())}
    let (r,hash): (Transition,String)=read_hashed(dir,report,side)?;
    if r!=Transition::new(p,expected,rollback){return Err(rejected().into())}
    Ok((r,hash))
}
#[derive(Debug,PartialEq,Eq)]
enum State{Preview,Applied(String),RolledBack(String,String)}
fn inspect(dir:&Path,p:&Plan,h:&str)->R<State>{
    let apply_absent=all_absent(dir,&[APPLY_INTENT,APPLY_REPORT,APPLY_HASH,APPLY_TMP])?;
    let rollback_absent=all_absent(dir,&[ROLLBACK_INTENT,ROLLBACK_REPORT,ROLLBACK_HASH,ROLLBACK_TMP])?;
    if apply_absent{
        if !rollback_absent{return Err(rejected().into())}
        check_workspace(dir,false)?;return Ok(State::Preview)
    }
    let (_,a)=read_transition(dir,p,h,false,None)?;
    if rollback_absent{check_workspace(dir,true)?;return Ok(State::Applied(a))}
    let (_,r)=read_transition(dir,p,h,true,Some(a.clone()))?;
    check_workspace(dir,false)?;Ok(State::RolledBack(a,r))
}
fn preview(dir:&Path,run:&str,commit:&str,repo_base:&Path,parent:&str,parent_hash:&str)->R<(Plan,String)>{
    let b=binding(repo_base,parent,parent_hash)?;
    let p=Plan::new(run,commit,&b)?;
    let root=prepare(dir)?; // creates ONLY a new fixed disposable fixture
    if scan(&root)?.manifest_sha256!=p.before_manifest_sha256{return Err(rejected().into())}
    write_new(&dir.join(BACKUP),preimage().as_bytes())?;
    check_workspace(dir,false)?;
    if binding(repo_base,parent,parent_hash)?!=b{return Err(rejected().into())}
    let h=save_hashed(dir,PLAN,PLAN_HASH,&p)?;
    let (read,read_hash)=read_plan(dir,run,&b)?;
    if read!=p||read_hash!=h||inspect(dir,&p,&h)?!=State::Preview{return Err(rejected().into())}
    Ok((p,h))
}
fn mutate(dir:&Path,run:&str,commit:&str,repo_base:&Path,parent:&str,parent_hash:&str,approval:&str,rollback:bool)->R<State>{
    if !hash_ok(approval){return Err(rejected().into())}
    let b=binding(repo_base,parent,parent_hash)?;
    let (p,h)=read_plan(dir,run,&b)?;
    if approval!=h||commit!=p.implementation_commit{return Err(rejected().into())}
    let state=inspect(dir,&p,&h)?;
    let a=match (rollback,state){
        (false,State::Preview)=>None,
        (true,State::Applied(a))=>Some(a),
        _=>return Err(rejected().into())
    };
    let (intent_name,report_name,side,tmp)=transition_names(rollback);
    let intent=Intent::new(&p,&h,rollback,a)?;
    // Atomic create-new intent is the one-shot fence between cooperating
    // processes. Any interrupted intent blocks replay and reports uncertain.
    write_new(&dir.join(intent_name),&serde_json::to_vec_pretty(&intent)?)?;
    check_workspace(dir,rollback)?;
    if binding(repo_base,parent,parent_hash)?!=b{return Err(rejected().into())}
    let post=postimage();
    let bytes=if rollback{read_plain(&dir.join(BACKUP),MAX_FILE)?}else{post.into_bytes()};
    if sha(&bytes)!=intent.expected_after_sha256{return Err(rejected().into())}
    let temp=dir.join(tmp);write_new(&temp,&bytes)?;
    if read_plain(&temp,MAX_FILE)?!=bytes{return Err(rejected().into())}
    check_workspace(dir,rollback)?;
    // Fixed target, same volume, synced replacement. Never write through an
    // existing file handle or delete the target as a fallback for rename.
    fs::rename(&temp,dir.join("workspace").join(TARGET))?;
    check_workspace(dir,!rollback)?;
    let (after_plan,after_hash)=read_plan(dir,run,&b)?;
    if after_plan!=p||after_hash!=h||binding(repo_base,parent,parent_hash)?!=b{return Err(rejected().into())}
    let r=Transition::new(&p,intent,rollback);
    save_hashed(dir,report_name,side,&r)?;
    inspect(dir,&p,&h)
}
fn review(dir:&Path,run:&str,repo_base:&Path,parent:&str,parent_hash:&str)->R<(Plan,String,State)>{
    let b=binding(repo_base,parent,parent_hash)?;
    let(p,h)=read_plan(dir,run,&b)?;
    let state=inspect(dir,&p,&h)?;
    Ok((p,h,state))
}
fn print(dir:&Path,p:&Plan,h:&str,s:&State){
    let status=match s{State::Preview=>"PREVIEW_READY",State::Applied(_)=>"APPLIED_VERIFIED",State::RolledBack(_,_)=>"ROLLED_BACK_VERIFIED"};
    println!("controlled_patch_run_id={}",p.run_id);
    println!("controlled_patch_status={status}");
    println!("controlled_patch_plan_sha256={h}");
    println!("controlled_patch_plan={}",dir.join(PLAN).display());
    println!("controlled_patch_target={TARGET}");
    println!("controlled_patch_workspace={}",dir.join("workspace").display());
    println!("controlled_patch_parent_evidence_sha256={}",p.parent.fallback_evidence_sha256);
    println!("controlled_patch_preimage_sha256={}",p.preimage_sha256);
    println!("controlled_patch_postimage_sha256={}",p.postimage_sha256);
    println!("controlled_patch_before_manifest_sha256={}",p.before_manifest_sha256);
    println!("controlled_patch_after_manifest_sha256={}",p.after_manifest_sha256);
    match s{
        State::Preview=>println!("controlled_patch_approval_required=1"),
        State::Applied(a)=>println!("controlled_patch_apply_evidence_sha256={a}"),
        State::RolledBack(a,r)=>{
            println!("controlled_patch_apply_evidence_sha256={a}");
            println!("controlled_patch_rollback_evidence_sha256={r}");
        }
    }
    println!("controlled_patch_backup_unchanged=1");
    println!("controlled_patch_non_target_files_unchanged=1");
    println!("controlled_patch_canary_unchanged=1");
    println!("controlled_patch_evidence_verified=1");
    println!("controlled_patch_test_executed=0");
    println!("controlled_patch_model_invoked=0");
    println!("controlled_patch_real_project_write_authorized=0");
    println!("--- Approved scope preview (not a command) ---\n{}",p.unified_diff);
}
fn owner_paths(mode:&str)->R<(PathBuf,PathBuf,String)>{
    if !cfg!(all(windows,debug_assertions))||std::env::var("DAKZO_PATCH_MODE")?!=mode{return Err(rejected().into())}
    for(k,_)in std::env::vars_os(){
        let k=k.to_string_lossy().to_ascii_uppercase();
        if k.starts_with("DAKZO_MODEL_")||k.starts_with("DAKZO_DASHBOARD_")||k.starts_with("DAKZO_REPO_LAB_")||
            k.starts_with("DAKZO_REPO_LIVE_")||k.starts_with("DAKZO_REAL_")||
            k.starts_with("DAKZO_PATCH_")&&!matches!(k.as_str(),"DAKZO_PATCH_RUN"|"DAKZO_PATCH_MODE"|"DAKZO_PATCH_COMMIT"|"DAKZO_PATCH_APPROVAL"){
            return Err(rejected().into())
        }
    }
    let run=std::env::var("DAKZO_PATCH_RUN")?;
    if !run_ok(&run){return Err(rejected().into())}
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(rejected)?);
    if !local.is_absolute(){return Err(rejected().into())}
    let app=local.join("com.dakzo.foundationpreview");
    let repo_base=app.join("repository-lab");let base=app.join("patch-lab");
    plain(&local,true)?;plain(&app,true)?;plain(&repo_base,true)?;
    if mode=="preview"{ensure_dir(&base)?}else{plain(&base,true)?;}
    Ok((base.join(&run),repo_base,run))
}
fn owner(mode:&str){
    let(dir,repo,run)=owner_paths(mode).unwrap();
    let result=(||->R<(Plan,String,State)>{
        match mode{
            "preview"=>{
                let commit=std::env::var("DAKZO_PATCH_COMMIT")?;
                let(p,h)=preview(&dir,&run,&commit,&repo,ACCEPTED_PARENT,ACCEPTED_HASH)?;
                Ok((p,h,State::Preview))
            },
            "apply"|"rollback"=>{
                let commit=std::env::var("DAKZO_PATCH_COMMIT")?;let approval=std::env::var("DAKZO_PATCH_APPROVAL")?;
                let state=mutate(&dir,&run,&commit,&repo,ACCEPTED_PARENT,ACCEPTED_HASH,&approval,mode=="rollback")?;
                let(p,h,s)=review(&dir,&run,&repo,ACCEPTED_PARENT,ACCEPTED_HASH)?;
                if s!=state{return Err(rejected().into())}Ok((p,h,s))
            },
            "review"=>review(&dir,&run,&repo,ACCEPTED_PARENT,ACCEPTED_HASH),
            _=>Err(rejected().into())
        }
    })();
    match result{
        Ok((p,h,s))=>{print(&dir,&p,&h,&s);if mode=="review"{println!("controlled_patch_review_only=1")}},
        Err(_)=>{
            println!("controlled_patch_run_id={run}");
            println!("controlled_patch_status=UNCERTAIN_OR_REJECTED");
            println!("controlled_patch_evidence_verified=0");
            panic!("Controlled patch rejected or interrupted; preserve all files. No automatic retry or repair.")
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::repository_lab::analysis::intelligence::tests::Temp;
    use uuid::Uuid;
    pub(super) struct Fixture{_t:Temp,pub(super) repo:PathBuf,pub(super) dir:PathBuf,pub(super) run:String,pub(super) parent:String,pub(super) parent_hash:String,commit:String,source_run:String}
    impl Fixture{
        pub(super) fn new()->Self{
            let t=Temp::new();let i=super::super::tests::inputs(&t);
            let parent=Uuid::new_v4().simple().to_string();
            let (_,parent_hash)=super::super::capture(&t.0.join(&parent),&parent,&"e".repeat(40),
                &i.legacy.config.run_id,&i.focused.config.run_id).unwrap();
            let b=binding(&t.0,&parent,&parent_hash).unwrap();
            let run=Uuid::new_v4().simple().to_string();
            let patches=t.0.join("patch-lab");fs::create_dir(&patches).unwrap();
            Self{repo:t.0.clone(),dir:patches.join(&run),run,parent,parent_hash,
                commit:"f".repeat(40),source_run:b.source_run_id,_t:t}
        }
        pub(super) fn preview(&self)->(Plan,String){preview(&self.dir,&self.run,&self.commit,&self.repo,&self.parent,&self.parent_hash).unwrap()}
        pub(super) fn change(&self,h:&str,rollback:bool)->R<State>{mutate(&self.dir,&self.run,&self.commit,&self.repo,&self.parent,&self.parent_hash,h,rollback)}
        fn review(&self)->R<(Plan,String,State)>{review(&self.dir,&self.run,&self.repo,&self.parent,&self.parent_hash)}
        fn target(&self)->PathBuf{self.dir.join("workspace").join(TARGET)}
    }
    #[test]fn preview_is_read_only_for_existing_source_and_exact_diff(){
        let f=Fixture::new();let(p,h)=f.preview();
        assert_eq!(p.target,TARGET);assert_eq!(p.allowed_changed_files,1);assert!(p.requires_explicit_approval);
        assert_eq!(p.before_manifest_sha256,assemble(&FILES).unwrap().manifest_sha256);
        assert_eq!(fs::read(f.target()).unwrap(),preimage().as_bytes());
        assert_eq!(fs::read(f.repo.join(&f.source_run).join("workspace").join(TARGET)).unwrap(),preimage().as_bytes());
        assert!(p.unified_diff.contains("+    assert discounted_price(100, 20) == 80\n"));
        assert_eq!(f.review().unwrap().2,State::Preview);assert!(hash_ok(&h));
    }
    #[test]fn approval_hash_and_revision_required_before_any_mutation(){
        let f=Fixture::new();let(_,h)=f.preview();
        assert!(f.change(&"0".repeat(64),false).is_err());
        assert!(mutate(&f.dir,&f.run,&"1".repeat(40),&f.repo,&f.parent,&f.parent_hash,&h,false).is_err());
        assert!(f.change(&h,true).is_err());
        assert!(!f.dir.join(APPLY_INTENT).exists());
        assert_eq!(f.review().unwrap().2,State::Preview);
    }
    #[test]fn apply_exactly_one_file_then_restore_original_bytes_and_no_replay(){
        let f=Fixture::new();let(p,h)=f.preview();
        let original_parent=fs::read(f.repo.join(&f.parent).join("fallback-evidence.json")).unwrap();
        let a=f.change(&h,false).unwrap();assert!(matches!(&a,State::Applied(_)));
        assert_eq!(sha(&fs::read(f.target()).unwrap()),p.postimage_sha256);
        assert_eq!(f.review().unwrap().2,a);assert!(f.change(&h,false).is_err());
        let rolled=f.change(&h,true).unwrap();assert!(matches!(&rolled,State::RolledBack(_, _)));
        assert_eq!(sha(&fs::read(f.target()).unwrap()),p.preimage_sha256);
        assert_eq!(f.review().unwrap().2,rolled);
        assert!(f.change(&h,false).is_err()&&f.change(&h,true).is_err());
        assert_eq!(fs::read(f.repo.join(&f.parent).join("fallback-evidence.json")).unwrap(),original_parent);
        assert_eq!(fs::read(f.repo.join(&f.source_run).join("workspace").join(TARGET)).unwrap(),preimage().as_bytes());
    }
    #[test]fn stale_target_other_file_canary_or_backup_rejected(){
        for path in ["workspace/tests/test_pricing.py","workspace/src/main.py","protected/canary.txt",BACKUP]{
            let f=Fixture::new();let(_,h)=f.preview();fs::write(f.dir.join(path),b"changed").unwrap();
            assert!(f.change(&h,false).is_err());assert!(f.review().is_err());assert!(!f.dir.join(APPLY_INTENT).exists());
        }
    }
    #[test]fn interrupted_intents_never_replay_or_publish_verified_state(){
        let f=Fixture::new();let(p,h)=f.preview();
        let i=Intent::new(&p,&h,false,None).unwrap();
        write_new(&f.dir.join(APPLY_INTENT),&serde_json::to_vec_pretty(&i).unwrap()).unwrap();
        assert!(f.review().is_err()&&f.change(&h,false).is_err()&&f.change(&h,true).is_err());
        assert_eq!(fs::read(f.target()).unwrap(),preimage().as_bytes());
        let f=Fixture::new();let(p,h)=f.preview();
        let State::Applied(a)=f.change(&h,false).unwrap() else{panic!("expected applied")};
        let i=Intent::new(&p,&h,true,Some(a)).unwrap();
        write_new(&f.dir.join(ROLLBACK_INTENT),&serde_json::to_vec_pretty(&i).unwrap()).unwrap();
        assert!(f.review().is_err()&&f.change(&h,true).is_err());
        assert_eq!(fs::read(f.target()).unwrap(),postimage().as_bytes());
    }
    #[test]fn rehashed_plan_and_transition_forgery_rejected(){
        let f=Fixture::new();let(mut p,h)=f.preview();p.target="../outside".into();
        let b=serde_json::to_vec_pretty(&p).unwrap();
        fs::write(f.dir.join(PLAN),&b).unwrap();fs::write(f.dir.join(PLAN_HASH),sha(&b)).unwrap();
        assert!(f.change(&sha(&b),false).is_err());assert!(f.change(&h,false).is_err());
        let f=Fixture::new();let(_,h)=f.preview();f.change(&h,false).unwrap();
        let(mut r,_): (Transition,String)=read_hashed(&f.dir,APPLY_REPORT,APPLY_HASH).unwrap();
        r.test_executed=true;
        let b=serde_json::to_vec_pretty(&r).unwrap();
        fs::write(f.dir.join(APPLY_REPORT),&b).unwrap();fs::write(f.dir.join(APPLY_HASH),sha(&b)).unwrap();
        assert!(f.review().is_err()&&f.change(&h,true).is_err());
    }
    #[test]fn parent_change_rejected_and_extra_file_blocks_apply(){
        let f=Fixture::new();let(_,h)=f.preview();
        fs::write(f.dir.join("workspace/tests/extra.py"),b"extra").unwrap();
        assert!(f.change(&h,false).is_err());assert!(f.review().is_err());
        fs::remove_file(f.dir.join("workspace/tests/extra.py")).unwrap();
        fs::write(f.repo.join(&f.parent).join("fallback-evidence.json"),b"{}").unwrap();
        assert!(f.change(&h,false).is_err());assert!(f.review().is_err());
        assert!(!f.dir.join(APPLY_INTENT).exists());
    }
    #[test]
    #[ignore="requires explicit owner-run fixed patch preview"]
    fn owner_preview(){owner("preview")}
    #[test]
    #[ignore="requires exact plan hash and explicit owner apply"]
    fn owner_apply(){owner("apply")}
    #[test]
    #[ignore="requires exact plan hash and explicit owner rollback"]
    fn owner_rollback(){owner("rollback")}
    #[test]
    #[ignore="requires explicit owner-run controlled patch evidence review"]
    fn owner_review(){owner("review")}
}
