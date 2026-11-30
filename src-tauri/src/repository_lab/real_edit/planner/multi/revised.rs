//! Versioned corrective qualification. No regrading of the original.
use super::*;
pub(super) const SCOPE:&str="two single-line literal AI assertion fragments in a detached DAKZO worktree";
const FAILED_RUN:&str="43cb9f242ff34ab5b6b56c9c08cda655";
const FAILED_HASH:&str="9c8ba192aff1ed504412fd796e33279ee4f6c5ebcfeb021b29bccb4e434308c6";
const FAILED_HTTP:&str="71ed40cb9bbdc8e96260288a5e9f581118a693eb0cb2e4d6aecc9a022c2ad2a2";
const FAILED_IDS:&str="4ed81b18577a973771519a51b181f30221f2f5dbc7747a5f41666fc892bc5d73";
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct PriorFailure{
    pub(super) run_id:String,pub(super) evidence_sha256:String,response_sha256:Vec<String>,
    pub(super) status:String,pub(super) checks_passed:usize,pub(super) total_checks:usize
}
impl PriorFailure{
    fn pinned()->Self{
        Self{run_id:FAILED_RUN.into(),evidence_sha256:FAILED_HASH.into(),response_sha256:vec![FAILED_HTTP.into(),FAILED_IDS.into()],
            status:"PROPOSALS_REJECTED".into(),checks_passed:2,total_checks:6}
    }
    pub(super) fn valid(&self)->bool{*self==Self::pinned()}
}
fn read_failure(base:&Path,run:&str,i:&Input,expected_hash:&str)->R<PriorFailure>{
    if !run_ok(run)||!hash_ok(expected_hash)||i.prior_failure.is_some(){return Err(rejected().into())}
    plain(base,true)?;
    let(r,h,s)=super::inspect(&base.join(run),run,i)?;
    if r.config.schema!=1||r.config.prior_failure.is_some()||h!=expected_hash||r.status!="PROPOSALS_REJECTED"||
        r.checks_passed!=2||r.total_checks!=6||r.patches.is_some()||r.traces.len()!=2||
        s.apply.is_some()||s.validation.is_some()||s.rollback.is_some()||
        r.traces.iter().any(|t|t.error.is_some()||!t.identity_after){return Err(rejected().into())}
    let mut raw=Vec::new();
    for t in &r.traces{
        let g=t.generation.as_ref().ok_or_else(rejected)?;
        if g.checks.passed()!=1{return Err(rejected().into())}
        raw.push(g.response_sha256.clone());
    }
    Ok(PriorFailure{run_id:run.into(),evidence_sha256:h,response_sha256:raw,
        status:r.status,checks_passed:r.checks_passed,total_checks:r.total_checks})
}
pub(super) fn accepted(app:&Path)->R<Input>{
    let mut i=super::accepted(app)?;
    let p=read_failure(&app.join("multi-edit-lab"),FAILED_RUN,&i,FAILED_HASH)?;
    if !p.valid(){return Err(rejected().into())}
    i.prior_failure=Some(p);Ok(i)
}
pub(super) fn payload(t:Target,i:&Input)->Value{
    let goal=match t{
        Target::Http=>"Write exactly two Rust assert_eq! statements. Existing local variables: endpoint, c (AtomicBool), deadline, body (JSON Value). First assert the result of request_at(endpoint,Route::Generate,None,&c,deadline,None). Second assert the result of request_at(endpoint,Route::Version,Some(&body),&c,deadline,None). Infer the correct Err(Fault variant) from the source. Use semicolons. No declarations, function or Markdown.",
        Target::Ids=>"Write exactly three Rust assert_eq! statements in order. Call valid_run with the exact strings \"abc\", \"12345678123412348234123456789abc\", \"12345678123442348234123456789abc\". Compare each to the correct boolean literal. UUID reading guide: 32 hex digits form groups of 8-4-4-4-12. The version digit is the FIRST digit of the THIRD group (index 12, zero-based). For reading only, the long inputs group as 12345678-1234-1234-8234-123456789abc and 12345678-1234-4234-8234-123456789abc. Use the actual compact strings without hyphens in code. Check the version rule in the source. Use assert_eq!(valid_run(\"input\"), boolean);. No function or Markdown."
    };
    let prompt=format!("{goal}\nReturn a JSON object with one field code. Its value must contain ALL statements on ONE physical line, separated by spaces, ending with semicolons. Do not include line breaks, literal backslash-n sequences, or other text inside code.\nSOURCE DATA:\n{}END SOURCE DATA",i.binding.sources[t.idx()].excerpt);
    json!({"model":MODEL,"system":SYSTEM,"prompt":prompt,"stream":false,"keep_alive":"0s",
        "format":{"type":"object","additionalProperties":false,"properties":{"code":{"type":"string"}},"required":["code"]},
        "options":{"temperature":0,"seed":7,"num_ctx":CONTEXT,"num_predict":OUTPUT,"num_thread":4}})
}
pub(super) fn assess(a:Option<&Answer>,t:Target)->Checks{
    let Some(a)=a else{return Checks::default()};
    let mut c=Checks{exact_schema:true,..Checks::default()};
    let expected:&[&str]=match t{Target::Http=>&EXPECT_HTTP,Target::Ids=>&EXPECT_IDS};
    let Some(actual)=tokens(&a.code)else{return c};
    // Lexer rejects CR/LF, backslashes, comments and extra syntax.
    c.restricted_lines=!actual.is_empty()&&actual.last()==Some(&";")&&
        actual.iter().filter(|token|**token==";").count()==expected.len();
    let expected_tokens:Vec<_>=expected.iter().flat_map(|s|tokens(s).expect("fixed assertion tokens")).collect();
    c.expected_assertions=c.restricted_lines&&actual==expected_tokens;
    c
}
#[cfg(test)]
mod tests{
    use super::*;
    use super::super::tests::{setup,act,Temp};
    const OLD_HTTP:&str="assert_eq!(request_at(endpoint, Route::Generate, None, &c, deadline, None), Err(Fault::Protocol));\\nassert_eq!(request_at(endpoint, Route::Version, Some(&body), &c, deadline, None), Err(Fault::Protocol));";
    const OLD_IDS:&str="assert_eq!(valid_run(\"abc\"), false);\\nassert_eq!(valid_run(\"12345678123412348234123456789abc\"), true);\\nassert_eq!(valid_run(\"12345678123442348234123456789abc\"), false);";
    fn answer(t:Target)->Answer{Answer{code:match t{Target::Http=>EXPECT_HTTP.join(" "),Target::Ids=>EXPECT_IDS.join(" ")}}}
    fn mock(route:Route,body:Option<&Value>,sent:Option<&dyn Fn()>,old:bool,wrong:bool)->Result<Value,Fault>{
        if matches!(route,Route::Generate){
            let prompt=body.unwrap()["prompt"].as_str().unwrap();
            let t=if prompt.contains("two Rust"){Target::Http}else{Target::Ids};
            let code=if old{if t==Target::Http{OLD_HTTP.into()}else{OLD_IDS.into()}}else if wrong&&t==Target::Ids{
                answer(t).code.replace(",true",",false")
            }else{answer(t).code};
            sent.unwrap()();
            return Ok(json!({"model":MODEL,"done":true,"done_reason":"stop","response":json!({"code":code}).to_string(),
                "prompt_eval_count":400,"eval_count":80,"eval_duration":10_000_000_000u64,
                "load_duration":1_000_000u64,"total_duration":11_000_000_000u64}))
        }
        super::super::tests::mock(route,body,sent,false)
    }
    fn generate(dir:&Path,run:&str,i:&Input,old:bool,wrong:bool)->(Report,String){
        super::super::capture(dir,run,&"a".repeat(40),||Ok(i.clone()),|route,body,_,_,sent|mock(route,body,sent,old,wrong)).unwrap()
    }
    fn new_input()->(Temp,String,Input){let(d,run,mut i)=setup();i.prior_failure=Some(PriorFailure::pinned());(d,run,i)}
    #[test]fn original_observed_responses_still_rejected_and_v1_has_no_new_field(){
        let(d,run,i)=setup();let(r,h)=generate(&d.0,&run,&i,true,false);
        assert_eq!(r.config.schema,1);assert_eq!(r.status,"PROPOSALS_REJECTED");assert_eq!(r.checks_passed,2);assert!(r.patches.is_none());
        let raw=serde_json::to_string_pretty(&r).unwrap();assert!(!raw.contains("prior_failure"));assert_eq!(sha(raw.as_bytes()),h);
        assert_eq!(super::super::inspect(&d.0,&run,&i).unwrap().1,h);
        assert_eq!(assess(Some(&Answer{code:OLD_HTTP.into()}),Target::Http).passed(),1);
        assert_eq!(assess(Some(&Answer{code:OLD_IDS.into()}),Target::Ids).passed(),1);
    }
    #[test]fn exact_single_line_and_no_repair(){
        let(_,_,i)=new_input();
        for t in Target::all(){
            let a=answer(t);assert_eq!(assess(Some(&a),t).passed(),3);
            let(p,b)=super::super::render(t,&i,&a).unwrap();assert_eq!(p.model_code,a.code);
            assert!(String::from_utf8(b).unwrap().contains(&a.code));assert_ne!(super::super::assess(Some(&a),t).passed(),3);
            for code in [a.code.replace("; ",";\n"),a.code.replace("; ",";\\n"),format!("{} // extra",a.code),format!("{}\n",a.code)]{
                assert_ne!(assess(Some(&Answer{code}),t).passed(),3);
            }
        }
        let a=Answer{code:answer(Target::Ids).code.replace(",true",",false")};
        assert_eq!(assess(Some(&a),Target::Ids).passed(),2);
    }
    #[test]fn new_prompt_and_version_position_without_answer(){
        let(_,_,i)=new_input();let mut old=i.clone();old.prior_failure=None;
        for t in Target::all(){
            let p=payload(t,&i);assert_ne!(p,super::super::payload(t,&old));
            let prompt=p["prompt"].as_str().unwrap();assert!(prompt.contains("ONE physical line"));
            assert!(!prompt.contains(&answer(t).code));assert!(serde_json::to_vec(&p).unwrap().len()<=8192);
        }
        let p=payload(Target::Ids,&i);let prompt=p["prompt"].as_str().unwrap();
        assert!(prompt.contains("index 12"));assert!(!prompt.contains("), true);"));
    }
    #[test]fn revised_lifecycle_preserves_prior_failure_and_version(){
        let(d,run,i)=new_input();let(r,h)=generate(&d.0,&run,&i,false,false);
        assert_eq!(r.schema,2);assert_eq!(r.status,"PROPOSALS_VERIFIED");assert_eq!(r.checks_passed,6);
        assert_eq!(r.config.prior_failure,Some(PriorFailure::pinned()));
        let mut old=i.clone();old.prior_failure=None;assert!(super::super::inspect(&d.0,&run,&old).is_err());
        assert_eq!(act(&d,&run,&i,&h,"apply").unwrap().2.status(&r),"APPLIED_VERIFIED");
        assert_eq!(act(&d,&run,&i,&h,"validate").unwrap().2.status(&r),"VALIDATION_VERIFIED");
        assert_eq!(act(&d,&run,&i,&h,"rollback").unwrap().2.status(&r),"ROLLED_BACK_VERIFIED");
        assert!(act(&d,&run,&i,&h,"apply").is_err());
    }
    #[test]fn wrong_boolean_blocks_both(){
        let(d,run,i)=new_input();let(r,h)=generate(&d.0,&run,&i,false,true);
        assert_eq!(r.status,"PROPOSALS_REJECTED");assert_eq!(r.checks_passed,5);assert!(r.patches.is_none());
        assert!(act(&d,&run,&i,&h,"apply").is_err());super::super::scan(&d.0,&i.binding.baseline,&r.config.git_marker_sha256).unwrap();
    }
    #[test]fn wrong_prior_hash_rejected(){
        let(d,run,i)=new_input();let(_,h)=generate(&d.0,&run,&i,false,false);
        let mut changed=i.clone();changed.prior_failure.as_mut().unwrap().evidence_sha256="0".repeat(64);
        assert!(super::super::inspect(&d.0,&run,&changed).is_err());assert!(act(&d,&run,&changed,&h,"apply").is_err());
        let(d,run,_)=new_input();
        assert!(super::super::capture(&d.0,&run,&"a".repeat(40),||Ok(changed.clone()),|_,_,_,_,_|panic!("no send")).is_err());
    }
    #[test]fn original_reader_checks_failed_evidence_and_retained_source(){
        let(d,_run,i)=setup();let base=d.0.join("retained");fs::create_dir(&base).unwrap();
        let run=uuid::Uuid::new_v4().simple().to_string();let dir=base.join(&run);
        fs::create_dir_all(dir.join("w/src-tauri/src")).unwrap();write_new(&dir.join("w/.git"),b"gitdir: mock\n").unwrap();
        for t in Target::all(){write_new(&dir.join("w").join(t.path()),i.originals[t.idx()].as_bytes()).unwrap()}
        write_new(&dir.join("w/README.md"),b"unchanged").unwrap();
        let(_,h)=generate(&dir,&run,&i,true,false);let p=read_failure(&base,&run,&i,&h).unwrap();
        assert_eq!(p.checks_passed,2);assert!(!p.valid());assert!(read_failure(&base,&run,&i,&"0".repeat(64)).is_err());
        fs::write(dir.join("w/README.md"),b"corrupted").unwrap();assert!(read_failure(&base,&run,&i,&h).is_err());
    }
    #[test]fn parent_change_between_requests_blocks_publication(){
        let(d,run,i)=new_input();let mut n=0;let mut requests=0;
        assert!(super::super::capture(&d.0,&run,&"a".repeat(40),||{
            n+=1;let mut p=i.clone();if n>=3{p.prior_failure.as_mut().unwrap().checks_passed=3}Ok(p)
        },|route,body,_,_,sent|{if matches!(route,Route::Generate){requests+=1}mock(route,body,sent,false,false)}).is_err());
        assert_eq!(requests,1);assert!(d.0.join(START).exists()&&!d.0.join(REPORT).exists());
    }
    #[test]#[ignore="requires owner-confirmed revised multi-file preview"]fn owner_preview(){super::super::owner("preview",true)}
    #[test]#[ignore="requires exact revised proposal hash and owner apply"]fn owner_apply(){super::super::owner("apply",true)}
    #[test]#[ignore="requires separate owner validation approval"]fn owner_validate(){super::super::owner("validate",true)}
    #[test]#[ignore="requires separate owner rollback approval"]fn owner_rollback(){super::super::owner("rollback",true)}
    #[test]#[ignore="requires offline revised proposal review"]fn owner_review(){super::super::owner("review",true)}
}
