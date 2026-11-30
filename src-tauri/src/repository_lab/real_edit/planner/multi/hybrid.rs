//! Phase 10B hybrid: reuse the verified literal HTTP fragment, derive UUID
//! assertions independently, never regrade either failed AI qualification.
use super::*;
const H_SCOPE:&str="hybrid two-file test proposal in a detached DAKZO worktree";
const H_STRATEGY:&str="retained_http_and_deterministic_uuid_v1";
const V2_RUN:&str="020eca225f264868b98b862a280eaf57";
const V2_HASH:&str="f4cc1a05c4a22d21daf354a5b31222eb550cd4f09ce3854987aa1c88b3ee3d37";
const V2_COMMIT:&str="1a200c3fad984731aab9ce49c091816af374fd4d";
const V2_HTTP:&str="bbc30e2438be65027d1cf1abce96f4685fde83c590556b2db46fbd56d06b5eac";
const V2_IDS:&str="be7277eb82ad393ba452be027cb04718dc080fecc36a8cffa22db0044f32df27";
const H_START:&str="hybrid-started.json";
const H_REPORT:&str="hybrid-proposal.json";
const H_SIDE:&str="hybrid-proposal.sha256";
const PREFIX:&str="DAKZO_MULTI_HYBRID_";
const LAB:&str="multi-edit-hybrid-lab";
const CASES:[&str;3]=["abc","12345678123412348234123456789abc","12345678123442348234123456789abc"];

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct RevisedFailure{
    run_id:String,evidence_sha256:String,implementation_commit:String,status:String,
    checks_passed:usize,total_checks:usize,response_sha256:Vec<String>,http_code:String
}
impl RevisedFailure{
    fn valid(&self)->bool{
        self.run_id==V2_RUN&&self.evidence_sha256==V2_HASH&&self.implementation_commit==V2_COMMIT&&
            self.status=="PROPOSALS_REJECTED"&&self.checks_passed==5&&self.total_checks==6&&
            self.response_sha256==vec![V2_HTTP.to_owned(),V2_IDS.to_owned()]&&
            serde_json::to_vec(&Answer{code:self.http_code.clone()}).map(|b|sha(&b)==V2_HTTP).unwrap_or(false)&&
            assess_for(Some(&Answer{code:self.http_code.clone()}),Target::Http,true).passed()==3
    }
}
fn read_revised_failure(base:&Path,run:&str,expected_hash:&str,i:&Input)->R<RevisedFailure>{
    if !run_ok(run)||!hash_ok(expected_hash)||i.prior_failure.is_none(){return Err(rejected().into())}
    plain(base,true)?;
    let(r,h,s)=super::inspect(&base.join(run),run,i)?;
    if r.schema!=2||r.config.schema!=2||r.config.prior_failure!=i.prior_failure||h!=expected_hash||
        r.status!="PROPOSALS_REJECTED"||r.checks_passed!=5||r.total_checks!=6||r.patches.is_some()||
        r.traces.len()!=2||s.apply.is_some()||s.validation.is_some()||s.rollback.is_some()||
        r.traces.iter().any(|t|!t.request_sent||!t.identity_after||t.error.is_some()){
        return Err(rejected().into())
    }
    let http=r.traces[0].generation.as_ref().ok_or_else(rejected)?;
    let ids=r.traces[1].generation.as_ref().ok_or_else(rejected)?;
    if http.checks.passed()!=3||ids.checks.passed()!=2||!ids.checks.exact_schema||
        !ids.checks.restricted_lines||ids.checks.expected_assertions{return Err(rejected().into())}
    Ok(RevisedFailure{run_id:run.into(),evidence_sha256:h,implementation_commit:r.config.implementation_commit,
        status:r.status,checks_passed:r.checks_passed,total_checks:r.total_checks,
        response_sha256:vec![http.response_sha256.clone(),ids.response_sha256.clone()],
        http_code:http.answer.as_ref().ok_or_else(rejected)?.code.clone()})
}
#[derive(Clone,Debug,PartialEq,Eq)]
struct HybridInput{base:Input,revised_failure:RevisedFailure}
impl HybridInput{
    fn valid(&self)->bool{self.base.valid()&&self.base.prior_failure.is_some()&&self.revised_failure.valid()}
}
fn accepted(app:&Path)->R<HybridInput>{
    let i=revised::accepted(app)?;
    let f=read_revised_failure(&app.join("multi-edit-v2-lab"),V2_RUN,V2_HASH,&i)?;
    let h=HybridInput{base:i,revised_failure:f};
    if !h.valid(){return Err(rejected().into())}Ok(h)
}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct UuidFact{input:String,bytes:usize,compact_lower_hex:bool,version:Option<u8>,expected_valid:bool}
fn uuid_fact(s:&str)->R<UuidFact>{
    // Independent byte inspection of the exact documented compact form.
    // The UUID library is a cross-check, not the subject valid_run().
    let b=s.as_bytes();
    let shape=b.len()==32&&b.iter().all(|x|x.is_ascii_digit()||(b'a'..=b'f').contains(x));
    let version=if shape{
        let v=(b[12] as char).to_digit(16).ok_or_else(rejected)? as u8;
        let parsed=uuid::Uuid::parse_str(s)?;
        if parsed.get_version_num()!=usize::from(v){return Err(rejected().into())}
        Some(v)
    }else{None};
    Ok(UuidFact{input:s.into(),bytes:b.len(),compact_lower_hex:shape,version,expected_valid:version==Some(4)})
}
fn uuid_facts()->R<Vec<UuidFact>>{CASES.iter().map(|s|uuid_fact(s)).collect()}
fn deterministic_code(facts:&[UuidFact])->R<String>{
    if facts!=uuid_facts()?.as_slice(){return Err(rejected().into())}
    Ok(facts.iter().map(|f|format!("assert_eq!(valid_run(\"{}\"),{});",f.input,f.expected_valid)).collect::<Vec<_>>().join(" "))
}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct HybridConfig{
    schema:u32,scope:String,strategy:String,run_id:String,implementation_commit:String,parent:Binding,
    original_failure:revised::PriorFailure,revised_failure:RevisedFailure,git_marker_sha256:String
}
impl HybridConfig{
    fn new(run:&str,commit:&str,mark:&str,i:&HybridInput)->R<Self>{
        if !run_ok(run)||!commit_ok(commit)||!hash_ok(mark)||!i.valid()||
            [PLAN_RUN,super::super::PARENT_RUN,V2_RUN].contains(&run)||
            i.base.prior_failure.as_ref().is_some_and(|p|p.run_id==run){return Err(rejected().into())}
        Ok(Self{schema:3,scope:H_SCOPE.into(),strategy:H_STRATEGY.into(),run_id:run.into(),
            implementation_commit:commit.into(),parent:i.base.binding.clone(),
            original_failure:i.base.prior_failure.clone().ok_or_else(rejected)?,
            revised_failure:i.revised_failure.clone(),git_marker_sha256:mark.into()})
    }
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
enum Origin{RetainedVerifiedAi,DeterministicUuid}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct Fragment{
    target:Target,path:String,test:String,origin:Origin,assertion_code:String,
    retained_raw_response_sha256:Option<String>,preimage_sha256:String,postimage_sha256:String,
    postimage_bytes:usize,unified_diff:String
}
impl Fragment{
    fn from_patch(p:&Patch)->Self{
        let (origin,raw)=match p.target{
            Target::Http=>(Origin::RetainedVerifiedAi,Some(V2_HTTP.into())),
            Target::Ids=>(Origin::DeterministicUuid,None)
        };
        Self{target:p.target,path:p.path.clone(),test:p.test.clone(),origin,assertion_code:p.model_code.clone(),
            retained_raw_response_sha256:raw,preimage_sha256:p.preimage_sha256.clone(),
            postimage_sha256:p.postimage_sha256.clone(),postimage_bytes:p.postimage_bytes,unified_diff:p.unified_diff.clone()}
    }
}
#[derive(Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
struct HybridReport{
    schema:u32,scope:String,config:HybridConfig,status:String,fragments:Vec<Fragment>,uuid_facts:Vec<UuidFact>,
    retained_ai_assertions_verified:usize,deterministic_uuid_cases_verified:usize,new_model_requests:usize,
    before_manifest_sha256:String,after_manifest_sha256:String,parent_unchanged:bool,
    source_edits_applied:usize,model_output_executed:bool,source_edit_authorized:bool,
    primary_checkout_write_authorized:bool,git_write_authorized:bool
}
impl HybridReport{
    fn build(c:&HybridConfig,i:&HybridInput)->R<(Self,Vec<Patch>)>{
        if *c!=HybridConfig::new(&c.run_id,&c.implementation_commit,&c.git_marker_sha256,i)?{return Err(rejected().into())}
        let facts=uuid_facts()?;
        let code=deterministic_code(&facts)?;
        // The existing exact token validator is a second independent gate.
        // Patch is internal only; the hybrid wire report labels provenance.
        let p=vec![
            render(Target::Http,&i.base,&Answer{code:i.revised_failure.http_code.clone()})?.0,
            render(Target::Ids,&i.base,&Answer{code})?.0
        ];
        let after_hash=manifest(&after(&i.base.binding.baseline,&p))?;
        let r=Self{schema:3,scope:H_SCOPE.into(),config:c.clone(),status:"HYBRID_PROPOSALS_VERIFIED".into(),
            fragments:p.iter().map(Fragment::from_patch).collect(),uuid_facts:facts,
            retained_ai_assertions_verified:2,deterministic_uuid_cases_verified:3,new_model_requests:0,
            before_manifest_sha256:i.base.binding.restored_manifest_sha256.clone(),after_manifest_sha256:after_hash,
            parent_unchanged:true,source_edits_applied:0,model_output_executed:false,
            source_edit_authorized:false,primary_checkout_write_authorized:false,git_write_authorized:false};
        Ok((r,p))
    }
    fn lifecycle<'a>(&'a self,p:&'a [Patch])->Lifecycle<'a>{
        Lifecycle{run:&self.config.run_id,before:&self.before_manifest_sha256,after:Some(&self.after_manifest_sha256),
            mark:&self.config.git_marker_sha256,patches:p}
    }
}
fn inspect(dir:&Path,run:&str,i:&HybridInput)->R<(HybridReport,String,State,Vec<Patch>)>{
    plain(dir,true)?;
    let c:HybridConfig=serde_json::from_slice(&read_plain(&dir.join(H_START),REPORT_LIMIT)?)?;
    if c.run_id!=run||c!=HybridConfig::new(run,&c.implementation_commit,&marker(dir)?,i)?{return Err(rejected().into())}
    backups(dir,&i.base)?;
    let(r,h):(HybridReport,String)=load(dir,H_REPORT,H_SIDE)?;
    let(expected,p)=HybridReport::build(&c,i)?;
    if r!=expected{return Err(rejected().into())}
    let state=inspect_state(dir,&i.base,&r.lifecycle(&p),&h)?;
    Ok((r,h,state,p))
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub(super) struct VerifiedHybridParent{
    pub status:String,pub proposal_sha256:String,pub parent_evidence_sha256:String,
    pub restored_manifest_sha256:String,pub source_preimages:Vec<String>
}
fn verified_rolled_back_in(dir:&Path,run:&str,i:&HybridInput)->R<VerifiedHybridParent>{
    let(r,h,s,_)=inspect(dir,run,i)?;
    if s.status_with(&r.status)!="ROLLED_BACK_VERIFIED"||s.validation.as_ref().map(|x|x.0.status.as_str())!=Some("VALIDATION_VERIFIED")||s.rollback.is_none(){return Err(rejected().into())}
    scan(dir,&i.base.binding.baseline,&r.config.git_marker_sha256)?;
    Ok(VerifiedHybridParent{status:"ROLLED_BACK_VERIFIED".into(),proposal_sha256:h.clone(),parent_evidence_sha256:h,
        restored_manifest_sha256:r.before_manifest_sha256,source_preimages:r.fragments.iter().map(|f|f.preimage_sha256.clone()).collect()})
}
pub(super) fn verified_rolled_back(app:&Path,run:&str)->R<VerifiedHybridParent>{
    let i=accepted(app)?;verified_rolled_back_in(&app.join(LAB).join(run),run,&i)
}
fn capture<G>(dir:&Path,run:&str,commit:&str,mut gate:G)->R<(HybridReport,String,State,Vec<Patch>)>
where G:FnMut()->R<HybridInput>{
    let i=gate()?;let c=HybridConfig::new(run,commit,&marker(dir)?,&i)?;
    scan(dir,&i.base.binding.baseline,&c.git_marker_sha256)?;
    if !absent(dir,&[H_START,H_REPORT,H_SIDE,"original-http.backup","original-ids.backup"])?||
        !transition_absent(dir,"apply")?||!transition_absent(dir,"rollback")?||!absent(dir,&[VAL_START,VAL_REPORT,VAL_SIDE])?{
        return Err(rejected().into())
    }
    write_new(&dir.join(H_START),&serde_json::to_vec_pretty(&c)?)?;
    for t in Target::all(){write_new(&dir.join(t.backup()),i.base.originals[t.idx()].as_bytes())?}
    let(r,_)=HybridReport::build(&c,&i)?;
    if gate()?!=i{return Err(rejected().into())}
    scan(dir,&i.base.binding.baseline,&c.git_marker_sha256)?;backups(dir,&i.base)?;
    save(dir,H_REPORT,H_SIDE,&r)?;
    inspect(dir,run,&i)
}
fn operate<G,F>(dir:&Path,run:&str,commit:&str,approval:&str,action:&str,mut gate:G,execute:F)->R<(HybridReport,String,State,Vec<Patch>)>
where G:FnMut()->R<HybridInput>,F:FnMut(Target,&Path)->R<Observation>{
    let i=gate()?;let(r,h,s,p)=inspect(dir,run,&i)?;
    if r.status!="HYBRID_PROPOSALS_VERIFIED"||h!=approval||r.config.implementation_commit!=commit{return Err(rejected().into())}
    // Every operation checkpoint reopens both rejected reports, not only
    // the earlier plan. The old worktrees remain unmodified.
    operate_state(dir,&i.base,&r.lifecycle(&p),&h,&s,action,||{
        if gate()?!=i{return Err(rejected().into())}Ok(i.base.clone())
    },execute)?;
    if gate()?!=i{return Err(rejected().into())}
    inspect(dir,run,&i)
}
fn print(dir:&Path,r:&HybridReport,h:&str,s:&State){
    println!("hybrid_run_id={}",r.config.run_id);println!("hybrid_status={}",s.status_with(&r.status));
    println!("hybrid_strategy={}",r.config.strategy);
    println!("hybrid_original_ai_status={}",r.config.original_failure.status);
    println!("hybrid_original_ai_checks={}/{}",r.config.original_failure.checks_passed,r.config.original_failure.total_checks);
    println!("hybrid_revised_ai_status={}",r.config.revised_failure.status);
    println!("hybrid_revised_ai_checks={}/{}",r.config.revised_failure.checks_passed,r.config.revised_failure.total_checks);
    println!("hybrid_retained_ai_assertions_verified={}",r.retained_ai_assertions_verified);
    println!("hybrid_deterministic_uuid_cases_verified={}",r.deterministic_uuid_cases_verified);
    println!("hybrid_new_model_requests=0");println!("hybrid_candidate_files={}",r.fragments.len());
    println!("hybrid_source_edits_currently_present={}",if s.edited(){2}else{0});
    println!("hybrid_proposal_sha256={h}");println!("hybrid_evidence={}",dir.join(H_REPORT).display());
    println!("hybrid_before_manifest_sha256={}",r.before_manifest_sha256);println!("hybrid_after_manifest_sha256={}",r.after_manifest_sha256);
    println!("hybrid_current_manifest_sha256={}",if s.edited(){&r.after_manifest_sha256}else{&r.before_manifest_sha256});
    println!("hybrid_parent_unchanged=1");println!("hybrid_primary_checkout_write_authorized=0");
    println!("hybrid_git_write_authorized=0");println!("hybrid_evidence_verified=1");
    if let Some(a)=&s.apply{println!("hybrid_apply_sha256={a}")}
    if let Some((v,h))=&s.validation{
        println!("hybrid_validation_status={}",v.status);println!("hybrid_validation_checks={}/2",v.passed);
        println!("hybrid_validation_sha256={h}");println!("{}",serde_json::to_string_pretty(v).expect("validation evidence"));
    }
    if let Some(rb)=&s.rollback{println!("hybrid_rollback_sha256={rb}")}
    for x in &r.fragments{println!("--- Verified {:?} assertion diff (not a command) ---\n{}",x.origin,x.unified_diff)}
    println!("{}",serde_json::to_string_pretty(r).expect("hybrid proposal"));
}
fn owner(mode:&str){
    let(app,dir,run)=owner_paths_for(mode,PREFIX,LAB).unwrap();
    let _controller=acquire_lock(&app.join("synthetic-preview.controller-lock.sqlite")).expect("close DAKZO");
    let _operation=acquire_lock(&app.join("real-edit-lab/operation-lock.sqlite")).expect("another real-edit operation is active");
    let gate=||accepted(&app);
    let result=(||->R<(HybridReport,String,State,Vec<Patch>)>{
        match mode{
            "preview"=>capture(&dir,&run,&std::env::var(format!("{PREFIX}COMMIT"))?,gate),
            "review"=>inspect(&dir,&run,&gate()?),
            "apply"|"validate"|"rollback"=>{
                let commit=std::env::var(format!("{PREFIX}COMMIT"))?;
                let approval=std::env::var(format!("{PREFIX}APPROVAL"))?;
                operate(&dir,&run,&commit,&approval,mode,gate,|t,root|{
                    let cargo=PathBuf::from(std::env::var_os(format!("{PREFIX}CARGO")).ok_or_else(rejected)?);
                    execute_cargo(t,&cargo,root,&app.join("real-edit-build-cache"))
                })
            },_=>Err(rejected().into())
        }
    })();
    match result{
        Ok((r,h,s,_))=>{print(&dir,&r,&h,&s);if mode=="review"{println!("hybrid_review_only=1")}
            else if mode=="validate"{assert_eq!(s.status_with(&r.status),"VALIDATION_VERIFIED","preserve failed validation; no retry")}},
        Err(e)=>{println!("hybrid_run_id={run}");println!("hybrid_status=UNCERTAIN_OR_REJECTED");eprintln!("Hybrid operation rejected: {e}");
            panic!("Preserve worktree and evidence; no automatic replay or repair.")}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::tests::{setup,Temp};
    fn fixture()->(Temp,String,HybridInput){
        let(d,run,mut base)=setup();
        // This fixture only models the pinned reference; the owner path
        // separately reopens and validates the actual old worktrees.
        base.prior_failure=Some(serde_json::from_value(json!({
            "run_id":"43cb9f242ff34ab5b6b56c9c08cda655",
            "evidence_sha256":"9c8ba192aff1ed504412fd796e33279ee4f6c5ebcfeb021b29bccb4e434308c6",
            "response_sha256":["71ed40cb9bbdc8e96260288a5e9f581118a693eb0cb2e4d6aecc9a022c2ad2a2",
                "4ed81b18577a973771519a51b181f30221f2f5dbc7747a5f41666fc892bc5d73"],
            "status":"PROPOSALS_REJECTED","checks_passed":2,"total_checks":6
        })).unwrap());
        let i=HybridInput{base,revised_failure:RevisedFailure{
            run_id:V2_RUN.into(),evidence_sha256:V2_HASH.into(),implementation_commit:V2_COMMIT.into(),
            status:"PROPOSALS_REJECTED".into(),checks_passed:5,total_checks:6,
            response_sha256:vec![V2_HTTP.into(),V2_IDS.into()],http_code:EXPECT_HTTP.join("")
        }};
        assert!(i.valid());(d,run,i)
    }
    fn prepare(d:&Temp,run:&str,i:&HybridInput)->(HybridReport,String,State,Vec<Patch>){
        capture(&d.0,run,&"a".repeat(40),||Ok(i.clone())).unwrap()
    }
    fn obs(t:Target,ok:bool)->Observation{
        Observation{exit_code:if ok{0}else{1},stdout:if ok{format!("running 1 test\ntest {} ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 165 filtered out; finished in 0.00s\n",t.test())}else{"test failed\n".into()},
            stderr:String::new(),elapsed_ms:1}
    }
    fn act(d:&Temp,run:&str,i:&HybridInput,h:&str,a:&str)->R<(HybridReport,String,State,Vec<Patch>)>{
        operate(&d.0,run,&"a".repeat(40),h,a,||Ok(i.clone()),|t,_|Ok(obs(t,true)))
    }
    #[test]fn uuid_oracle_reads_version_nibble_and_exact_shape(){
        let f=uuid_facts().unwrap();assert_eq!(f.iter().map(|x|x.version).collect::<Vec<_>>(),vec![None,Some(1),Some(4)]);
        assert_eq!(f.iter().map(|x|x.expected_valid).collect::<Vec<_>>(),vec![false,false,true]);
        assert!(!uuid_fact("12345678123442348234123456789ABC").unwrap().expected_valid);
        assert!(!uuid_fact("12345678-1234-4234-8234-123456789abc").unwrap().expected_valid);
        let mut wrong=f.clone();wrong[2].expected_valid=false;assert!(deterministic_code(&wrong).is_err());
    }
    #[test]fn retained_actual_http_hash_and_separate_provenance(){
        let(d,run,i)=fixture();let(r,h,s,p)=prepare(&d,&run,&i);
        assert_eq!(r.schema,3);assert_eq!(r.status,"HYBRID_PROPOSALS_VERIFIED");
        assert_eq!(r.new_model_requests,0);assert_eq!(r.config.original_failure.checks_passed,2);
        assert_eq!(r.config.revised_failure.checks_passed,5);assert_eq!(r.fragments[0].origin,Origin::RetainedVerifiedAi);
        assert_eq!(r.fragments[0].assertion_code,i.revised_failure.http_code);assert_eq!(r.fragments[1].origin,Origin::DeterministicUuid);
        assert_eq!(r.fragments[1].retained_raw_response_sha256,None);assert_eq!(r.fragments[1].assertion_code,EXPECT_IDS.join(" "));
        assert!(!s.edited()&&!r.source_edit_authorized&&!r.model_output_executed);
        assert_eq!(inspect(&d.0,&run,&i).unwrap().1,h);assert_eq!(p.len(),2);
        assert!(!serde_json::to_string(&r).unwrap().contains("\"model_code\""));
    }
    #[test]fn full_lifecycle_requires_exact_approval_and_restores_all_bytes(){
        let(d,run,i)=fixture();let(r,h,_,_)=prepare(&d,&run,&i);
        assert!(act(&d,&run,&i,&"0".repeat(64),"apply").is_err());
        assert!(act(&d,&run,&i,&h,"validate").is_err());
        assert_eq!(act(&d,&run,&i,&h,"apply").unwrap().2.status_with(&r.status),"APPLIED_VERIFIED");
        assert_eq!(act(&d,&run,&i,&h,"validate").unwrap().2.status_with(&r.status),"VALIDATION_VERIFIED");
        assert_eq!(act(&d,&run,&i,&h,"rollback").unwrap().2.status_with(&r.status),"ROLLED_BACK_VERIFIED");
        scan(&d.0,&i.base.binding.baseline,&r.config.git_marker_sha256).unwrap();assert!(act(&d,&run,&i,&h,"apply").is_err());
        let parent=verified_rolled_back_in(&d.0,&run,&i).unwrap();assert_eq!(parent.status,"ROLLED_BACK_VERIFIED");assert_eq!(parent.proposal_sha256,h);assert_eq!(parent.source_preimages.len(),2);
    }
    #[test]fn rejected_or_changed_history_blocks_hybrid(){
        let(d,run,i)=fixture();let(_,h,_,_)=prepare(&d,&run,&i);
        for n in 0..3{
            let mut bad=i.clone();
            match n{0=>bad.revised_failure.evidence_sha256="0".repeat(64),1=>bad.revised_failure.http_code.push(' '),
                _=>bad.base.prior_failure.as_mut().unwrap().checks_passed=3}
            assert!(!bad.valid());assert!(inspect(&d.0,&run,&bad).is_err());assert!(act(&d,&run,&bad,&h,"apply").is_err());
        }
        assert!(capture(&d.0,&run,&"a".repeat(40),||Ok(i.clone())).is_err());
    }
    #[test]fn history_change_during_operation_fails_closed(){
        let(d,run,i)=fixture();let(_,h,_,_)=prepare(&d,&run,&i);let mut calls=0;
        let result=operate(&d.0,&run,&"a".repeat(40),&h,"apply",||{
            calls+=1;let mut x=i.clone();if calls>=2{x.revised_failure.checks_passed=6}Ok(x)
        },|_,_|panic!("no test"));
        assert!(result.is_err());assert!(d.0.join(names("apply").0).exists());
        assert!(inspect(&d.0,&run,&i).is_err());
    }
    #[test]fn failed_validation_is_retained_and_rollback_available(){
        let(d,run,i)=fixture();let(r,h,_,_)=prepare(&d,&run,&i);act(&d,&run,&i,&h,"apply").unwrap();
        let(_,_,s,_)=operate(&d.0,&run,&"a".repeat(40),&h,"validate",||Ok(i.clone()),|t,_|Ok(obs(t,t==Target::Http))).unwrap();
        assert_eq!(s.status_with(&r.status),"VALIDATION_FAILED");assert_eq!(s.validation.unwrap().0.passed,1);
        assert_eq!(act(&d,&run,&i,&h,"rollback").unwrap().2.status_with(&r.status),"ROLLED_BACK_VERIFIED");
    }
    #[test]fn rehashed_provenance_or_facts_forgery_rejected(){
        let(d,run,i)=fixture();let(mut r,_,_,_)=prepare(&d,&run,&i);
        r.fragments[1].origin=Origin::RetainedVerifiedAi;r.uuid_facts[1].expected_valid=true;
        let b=serde_json::to_vec_pretty(&r).unwrap();fs::write(d.0.join(H_REPORT),&b).unwrap();fs::write(d.0.join(H_SIDE),sha(&b)).unwrap();
        assert!(inspect(&d.0,&run,&i).is_err());
    }
    #[test]fn actual_v2_reader_preserves_rejected_report_and_detects_tamper(){
        let(d,run,i)=fixture();let mut count=0;
        let(r,h)=super::super::capture(&d.0,&run,&"a".repeat(40),||Ok(i.base.clone()),|route,body,_,_,sent|{
            if matches!(route,Route::Generate){
                count+=1;
                let code=if count==1{i.revised_failure.http_code.clone()}else{
                    "assert_eq!(valid_run(\"abc\"), false); assert_eq!(valid_run(\"12345678123412348234123456789abc\"), true); assert_eq!(valid_run(\"12345678123442348234123456789abc\"), false);".into()
                };
                sent.unwrap()();return Ok(json!({"model":MODEL,"done":true,"done_reason":"stop",
                    "response":json!({"code":code}).to_string(),"prompt_eval_count":300,"eval_count":80,
                    "eval_duration":10000000000u64,"load_duration":1000000000u64,"total_duration":11000000000u64}))
            }
            super::super::tests::mock(route,body,sent,false)
        }).unwrap();
        assert_eq!(r.checks_passed,5);let f=read_revised_failure(d.0.parent().unwrap(),d.0.file_name().unwrap().to_str().unwrap_or(""),&h,&i.base);
        // setup's directory has a prefix; production reader requires UUID
        // path components, so exercise it using a fresh UUID directory.
        assert!(f.is_err());
        let base=d.0.join("retained");fs::create_dir(&base).unwrap();
        let dir=base.join(&run);fs::create_dir_all(dir.join("w/src-tauri/src")).unwrap();
        write_new(&dir.join("w/.git"),b"gitdir: mock\n").unwrap();
        for t in Target::all(){write_new(&dir.join("w").join(t.path()),i.base.originals[t.idx()].as_bytes()).unwrap()}
        write_new(&dir.join("w/README.md"),b"unchanged").unwrap();
        // Copy only verified evidence/backups from the original mock.
        for name in [START,REPORT,SIDE,Target::Http.backup(),Target::Ids.backup()]{
            write_new(&dir.join(name),&fs::read(d.0.join(name)).unwrap()).unwrap();
        }
        let f=read_revised_failure(&base,&run,&h,&i.base).unwrap();assert_eq!(f.response_sha256,vec![V2_HTTP.to_owned(),V2_IDS.to_owned()]);
        assert_eq!(f.checks_passed,5);assert!(!f.valid());
        fs::write(dir.join("w/README.md"),b"changed").unwrap();
        assert!(read_revised_failure(&base,&run,&h,&i.base).is_err());
    }
    #[test]#[ignore="requires explicit owner-prepared hybrid preview"]fn owner_preview(){owner("preview")}
    #[test]#[ignore="requires approved hybrid proposal digest"]fn owner_apply(){owner("apply")}
    #[test]#[ignore="requires separate hybrid validation approval"]fn owner_validate(){owner("validate")}
    #[test]#[ignore="requires separate hybrid rollback approval"]fn owner_rollback(){owner("rollback")}
    #[test]#[ignore="requires offline hybrid review"]fn owner_review(){owner("review")}
}
