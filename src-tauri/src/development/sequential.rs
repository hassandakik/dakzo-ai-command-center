use super::{intelligence::RepositoryIndex,provider::{EditResponse,PlanResponse},workspace::{TestFile,TestResult,WorkspaceError}};
use serde::Serialize;
use std::{collections::{HashMap,HashSet},fs,path::Path};

const MAX_EXECUTION_TASKS:usize=5;
const MAX_PROMPT_BYTES:usize=6*1024;

#[derive(Debug,Clone,Serialize,PartialEq,Eq)]
pub(crate) struct ExecutionTask{
    pub id:String,pub title:String,pub target:String,pub dependencies:Vec<String>
}

#[derive(Debug,Clone,PartialEq,Eq)]
pub(crate) struct ReferenceFile{pub path:String,pub content:String}

#[derive(Debug,Clone,Serialize,PartialEq,Eq)]
pub(crate) struct TestAssertion{pub test:String,pub assertion:String}

#[derive(Debug,Clone,Serialize,PartialEq,Eq)]
pub(crate) struct FailureDiagnostic{pub test:String,pub expected:String,pub actual:String,pub details:String}

#[derive(Debug,Clone,PartialEq,Eq)]
pub(crate) struct TestObservation{pub passed:u32,pub passing_names:HashSet<String>,pub failures:Vec<FailureDiagnostic>}

pub(crate) fn execution_tasks(plan:&PlanResponse,index:&RepositoryIndex,protected:&HashSet<String>)->Result<Vec<ExecutionTask>,&'static str>{
    let indexed=index.files.iter().map(|file|(file.path.to_ascii_lowercase(),file)).collect::<HashMap<_,_>>();
    let mut groups=HashMap::<String,Vec<String>>::new();let mut seen=HashSet::new();let mut count=0usize;
    for task in &plan.tasks{
        if task.files.is_empty(){return Err("PLAN_TASK_FILES_EMPTY")}
        let mut targets=Vec::new();
        for requested in &task.files{
            let key=requested.to_ascii_lowercase();let file=indexed.get(&key).ok_or("PLAN_TARGET_NOT_INDEXED")?;
            if protected.contains(&key){return Err("PLAN_TARGET_PROTECTED")}
            if matches!(file.language.as_str(),"Configuration"|"JSON"|"TOML"|"YAML"|"Markdown"){return Err("PLAN_TARGET_NOT_SOURCE")}
            if !seen.insert(key){return Err("PLAN_TARGET_DUPLICATE")}
            count+=1;if count>MAX_EXECUTION_TASKS{return Err("PLAN_TASK_LIMIT")}
            targets.push(file.path.clone());
        }
        groups.insert(task.id.clone(),targets);
    }
    let mut output=Vec::new();
    for task in &plan.tasks{
        let targets=groups.get(&task.id).ok_or("PLAN_TASK_INVALID")?;
        for (index,target) in targets.iter().enumerate(){
            let mut dependencies=Vec::new();let mut visited=HashSet::new();
            fn expand(id:&str,plan:&PlanResponse,groups:&HashMap<String,Vec<String>>,visited:&mut HashSet<String>,out:&mut Vec<String>){
                let Some(task)=plan.tasks.iter().find(|task|task.id==id)else{return};
                for dependency in &task.dependencies{expand(dependency,plan,groups,visited,out);if let Some(paths)=groups.get(dependency){for path in paths{if visited.insert(path.to_ascii_lowercase()){out.push(path.clone())}}}}
            }
            expand(&task.id,plan,&groups,&mut visited,&mut dependencies);
            for earlier in targets.iter().take(index){if visited.insert(earlier.to_ascii_lowercase()){dependencies.push(earlier.clone())}}
            if let Some(file)=indexed.get(&target.to_ascii_lowercase()){for path in &file.dependencies{let key=path.to_ascii_lowercase();if !protected.contains(&key)&&visited.insert(key){dependencies.push(path.clone())}}}
            output.push(ExecutionTask{id:if targets.len()==1{task.id.clone()}else{format!("{}-{}",task.id,index+1)},title:task.title.clone(),target:target.clone(),dependencies});
        }
    }
    Ok(output)
}

fn read_utf8(path:&Path,code:&'static str)->Result<String,WorkspaceError>{
    let bytes=fs::read(path).map_err(|_|WorkspaceError::new(code))?;String::from_utf8(bytes).map_err(|_|WorkspaceError::new("WORKSPACE_UTF8_REJECTED"))
}

pub(crate) fn read_references(root:&Path,paths:&[String])->Result<Vec<ReferenceFile>,WorkspaceError>{
    paths.iter().map(|path|Ok(ReferenceFile{path:path.clone(),content:read_utf8(&root.join(path),"WORKSPACE_READ_FAILED")?})).collect()
}

fn quoted_name(line:&str)->String{
    let Some(start)=line.find(['\'','"'])else{return "unnamed test".into()};let quote=line.as_bytes()[start];let tail=&line[start+1..];let Some(end)=tail.as_bytes().iter().position(|byte|*byte==quote)else{return "unnamed test".into()};tail[..end].to_owned()
}

pub(crate) fn applicable_assertions(root:&Path,tests:&[TestFile],symbols:&[String])->Result<Vec<TestAssertion>,WorkspaceError>{
    let mut assertions=Vec::new();
    for test in tests{
        let text=read_utf8(&root.join(&test.path),"TEST_MANIFEST_CHANGED")?;let mut block=String::new();let mut name=String::new();let mut balance=0isize;let mut active=false;
        for line in text.lines(){
            if !active&&(line.contains("test(")||line.contains("it(")){active=true;name=quoted_name(line);block.clear();balance=0;}
            if active{block.push_str(line);block.push('\n');balance+=line.matches('{').count() as isize-line.matches('}').count() as isize;
                if balance<=0&&line.contains(");"){
                    if symbols.iter().any(|symbol|block.contains(symbol))&&assertions.len()<8{
                        let assertion=block.chars().take(1_200).collect();assertions.push(TestAssertion{test:name.clone(),assertion});
                    }
                    active=false;
                }
            }
        }
    }
    Ok(assertions)
}

fn compact(value:&str,max:usize)->String{value.chars().filter(|character|*character!='\0').take(max).collect()}
fn json_text(value:Option<&serde_json::Value>)->String{match value{None=>String::new(),Some(serde_json::Value::String(value))=>compact(value,300),Some(value)=>compact(&value.to_string(),300)}}

#[allow(clippy::too_many_arguments)]
pub(crate) fn task_prompt(objective:&str,task:&ExecutionTask,ordinal:usize,total:usize,current:&str,references:&[ReferenceFile],assertions:&[TestAssertion],diagnostics:&[FailureDiagnostic])->Result<String,&'static str>{
    let references=if references.is_empty(){"(none)".into()}else{references.iter().map(|file|format!("--- READ-ONLY FILE: {} ---\n{}",file.path,file.content)).collect::<Vec<_>>().join("\n")};
    let assertions=if assertions.is_empty(){"(none selected for this target)".into()}else{serde_json::to_string(assertions).map_err(|_|"TASK_PROMPT_SERIALIZATION_FAILED")?};
    let diagnostics=if diagnostics.is_empty(){"(none; this is the initial implementation request)".into()}else{serde_json::to_string(diagnostics).map_err(|_|"TASK_PROMPT_SERIALIZATION_FAILED")?};
    let prompt=format!("OWNER OBJECTIVE (READ-ONLY REQUIREMENT)\n{objective}\n\nCURRENT TASK {ordinal} OF {total}\nID: {}\nOBJECTIVE: {}\nDEPENDENCY TARGETS ALREADY PROCESSED: {}\n\nEDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\n{}\nNo other path is editable. Return exactly one replacement whose path is exactly this value.\n\nCOMPLETE CURRENT UTF-8 CONTENT OF AUTHORIZED TARGET\n--- BEGIN {} ---\n{current}\n--- END {} ---\n\nREAD-ONLY REFERENCE DEPENDENCIES\n{references}\n\nREAD-ONLY IMMUTABLE TEST ASSERTIONS\n{assertions}\n\nCOMPACT FAILING TEST DIAGNOSTICS\n{diagnostics}\n\nPreserve passing behavior. Do not edit tests, references, or any path except the authorized target. A byte-for-byte no-op replacement is invalid.",task.id,task.title,if task.dependencies.is_empty(){"(none)".into()}else{task.dependencies.join(", ")},task.target,task.target,task.target);
    if prompt.len()>MAX_PROMPT_BYTES{return Err("TASK_PROMPT_LIMIT")}Ok(prompt)
}

pub(crate) fn validate_task_edit(root:&Path,target:&str,current:&[u8],edits:&EditResponse,protected:&HashSet<String>)->Result<(),WorkspaceError>{
    if edits.changes.len()!=1||!edits.changes[0].path.eq_ignore_ascii_case(target){return Err(WorkspaceError::new("UNAUTHORIZED_TARGET_PATH"))}
    super::workspace::validate_changes_protected(root,&edits.changes,protected)?;
    if edits.changes[0].content.as_bytes()==current{return Err(WorkspaceError::new("NO_OP_REPLACEMENT"))}Ok(())
}

pub(crate) fn observe(result:&TestResult)->TestObservation{
    let mut passing_names=HashSet::new();let mut failures=Vec::new();
    for line in result.output.lines(){let Ok(value)=serde_json::from_str::<serde_json::Value>(line)else{continue};let kind=value.get("type").and_then(serde_json::Value::as_str).unwrap_or("");let name=value.pointer("/data/name").and_then(serde_json::Value::as_str).unwrap_or("unnamed test");
        if kind=="test:pass"{passing_names.insert(compact(name,200));continue}if kind!="test:fail"||failures.len()>=8{continue}
        let error=value.pointer("/data/details/error");let message=error.and_then(|item|item.get("message")).and_then(serde_json::Value::as_str).unwrap_or("test assertion failed");
        let operator=error.and_then(|item|item.get("operator")).and_then(serde_json::Value::as_str).unwrap_or("");let details=if operator.is_empty(){compact(message,500)}else{compact(&format!("{message}; operator={operator}"),500)};
        failures.push(FailureDiagnostic{test:compact(name,200),expected:json_text(error.and_then(|item|item.get("expected"))),actual:json_text(error.and_then(|item|item.get("actual"))),details});
    }
    TestObservation{passed:result.evidence.passed,passing_names,failures}
}

pub(crate) fn regressed(before:&TestObservation,after:&TestObservation)->bool{
    if !before.passing_names.is_empty()&&!after.passing_names.is_empty(){!before.passing_names.is_subset(&after.passing_names)}else{after.passed<before.passed}
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::development::{intelligence,provider,workspace};
    use std::{fs,path::PathBuf};
    use uuid::Uuid;

    struct Temp(PathBuf);
    impl Temp{fn new()->Self{let path=std::env::temp_dir().join(format!("dakzo-sequential-{}",Uuid::new_v4()));fs::create_dir_all(&path).unwrap();Self(path)}fn path(&self)->&Path{&self.0}}
    impl Drop for Temp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}

    fn fixture()->(Temp,RepositoryIndex,workspace::TestSpec){
        let temp=Temp::new();fs::create_dir_all(temp.path().join("src")).unwrap();fs::create_dir_all(temp.path().join("test")).unwrap();
        fs::write(temp.path().join("package.json"),"{\"type\":\"module\"}\n").unwrap();
        fs::write(temp.path().join("src/catalog.js"),"export function getProduct(id) { return id; }\n").unwrap();
        fs::write(temp.path().join("src/pricing.js"),"import { getProduct } from './catalog.js';\nexport function total() { return getProduct('x'); }\n").unwrap();
        fs::write(temp.path().join("test/order.test.js"),"import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport { getProduct } from '../src/catalog.js';\ntest('catalog lookup', () => {\n  assert.equal(getProduct('KEYBOARD'), 'keyboard');\n});\n").unwrap();
        let inspection=workspace::inspect_project(temp.path()).unwrap();let index=intelligence::scan(temp.path()).unwrap();(temp,index,inspection.test)
    }

    #[test]
    fn splits_plan_into_dependency_ordered_one_file_tasks(){
        let (_temp,index,test)=fixture();let plan=provider::parse_plan(r#"{"summary":"ordered","tasks":[{"id":"catalog","title":"Catalog","files":["src/catalog.js"],"dependencies":[]},{"id":"pricing","title":"Pricing","files":["src/pricing.js"],"dependencies":["catalog"]}]}"#).unwrap();
        let protected=test.files.iter().map(|file|file.path.to_ascii_lowercase()).collect();let tasks=execution_tasks(&plan,&index,&protected).unwrap();
        assert_eq!(tasks,vec![ExecutionTask{id:"catalog".into(),title:"Catalog".into(),target:"src/catalog.js".into(),dependencies:vec![]},ExecutionTask{id:"pricing".into(),title:"Pricing".into(),target:"src/pricing.js".into(),dependencies:vec!["src/catalog.js".into()]}]);
    }

    #[test]
    fn rejects_non_source_duplicate_protected_and_unbounded_plan_targets(){
        let (_temp,index,test)=fixture();let protected=test.files.iter().map(|file|file.path.to_ascii_lowercase()).collect();
        for raw in [
            r#"{"summary":"test","tasks":[{"id":"x","title":"x","files":["test/order.test.js"],"dependencies":[]}]}"#,
            r#"{"summary":"config","tasks":[{"id":"x","title":"x","files":["package.json"],"dependencies":[]}]}"#,
            r#"{"summary":"duplicate","tasks":[{"id":"x","title":"x","files":["src/catalog.js"],"dependencies":[]},{"id":"y","title":"y","files":["src/catalog.js"],"dependencies":[]}]}"#,
        ]{assert!(execution_tasks(&provider::parse_plan(raw).unwrap(),&index,&protected).is_err());}
    }

    #[test]
    fn prompt_names_one_editable_target_and_marks_dependencies_and_assertions_read_only(){
        let (temp,index,test)=fixture();let task=ExecutionTask{id:"pricing".into(),title:"Pricing".into(),target:"src/pricing.js".into(),dependencies:vec!["src/catalog.js".into()]};
        let current=fs::read_to_string(temp.path().join(&task.target)).unwrap();let references=read_references(temp.path(),&task.dependencies).unwrap();
        let symbols=index.files.iter().find(|file|file.path==task.target).unwrap().symbols.clone();let assertions=applicable_assertions(temp.path(),&test.files,&symbols).unwrap();
        let prompt=task_prompt("Fix café pricing",&task,2,2,&current,&references,&assertions,&[]).unwrap();
        assert!(prompt.len()<=6*1024);assert!(prompt.contains("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)\nsrc/pricing.js"));
        assert!(prompt.contains("COMPLETE CURRENT UTF-8 CONTENT")&&prompt.contains(&current));assert!(prompt.contains("READ-ONLY REFERENCE DEPENDENCIES")&&prompt.contains("src/catalog.js"));
        assert!(prompt.contains("READ-ONLY IMMUTABLE TEST ASSERTIONS"));assert_eq!(prompt.matches("EDITABLE SOURCE FILE (ONLY AUTHORIZED PATH)").count(),1);
    }

    #[test]
    fn oversized_complete_target_is_rejected_instead_of_truncated(){
        let task=ExecutionTask{id:"x".into(),title:"x".into(),target:"src/x.js".into(),dependencies:vec![]};
        assert_eq!(task_prompt("objective",&task,1,1,&"x".repeat(6*1024),&[],&[],&[]),Err("TASK_PROMPT_LIMIT"));
    }

    #[test]
    fn edit_validation_rejects_unauthorized_and_noop_replacements(){
        let (temp,_,test)=fixture();let current=fs::read(temp.path().join("src/catalog.js")).unwrap();let protected=test.files.iter().map(|file|file.path.to_ascii_lowercase()).collect();
        let noop=provider::parse_edits(&serde_json::json!({"summary":"noop","changes":[{"path":"src/catalog.js","content":String::from_utf8(current.clone()).unwrap()}]}).to_string()).unwrap();
        assert_eq!(validate_task_edit(temp.path(),"src/catalog.js",&current,&noop,&protected).unwrap_err().code(),"NO_OP_REPLACEMENT");
        let wrong=provider::parse_edits(r#"{"summary":"wrong","changes":[{"path":"src/pricing.js","content":"changed\n"}]}"#).unwrap();
        assert_eq!(validate_task_edit(temp.path(),"src/catalog.js",&current,&wrong,&protected).unwrap_err().code(),"UNAUTHORIZED_TARGET_PATH");
    }

    #[test]
    fn extracts_compact_expected_actual_diagnostics_and_detects_named_regressions(){
        let output=[
            serde_json::json!({"type":"test:pass","data":{"name":"catalog lookup","details":{"type":"test"},"file":"/workspace/test.js","line":1}}).to_string(),
            serde_json::json!({"type":"test:fail","data":{"name":"pricing total","details":{"type":"test","error":{"message":"Expected values to be strictly equal","expected":144,"actual":72,"operator":"strictEqual"}},"file":"/workspace/test.js","line":2}}).to_string(),
        ].join("\n");
        let result=workspace::TestResult{passed:false,cancelled:false,timed_out:false,output,evidence:workspace::TestEvidence{tests:2,passed:1,failed:1,skipped:0,todo:0,cancelled:0,exit_code:1},isolation:super::super::isolation::IsolationEvidence{mechanism:String::new(),wsl_distribution:String::new(),linux_user:String::new(),podman_version:String::new(),rootless:false,image_reference:String::new(),image_id:String::new(),image_digest:String::new(),node_version:String::new(),project_staged_in_linux:false,project_read_only:false,tests_read_only:false,writable_tmpfs:false,network_disabled:false,capabilities_dropped:false,no_new_privileges:false,environment_sanitized:false,memory_limit_bytes:0,cpu_limit_nanos:0,pids_limit:0,container_cleanup_verified:false,linux_stage_cleanup_verified:false}};
        let after=observe(&result);assert_eq!(after.failures[0],FailureDiagnostic{test:"pricing total".into(),expected:"144".into(),actual:"72".into(),details:"Expected values to be strictly equal; operator=strictEqual".into()});
        let before=TestObservation{passed:1,passing_names:HashSet::from(["existing behavior".into()]),failures:vec![]};
        assert!(regressed(&before,&after));assert!(!regressed(&TestObservation{passed:0,passing_names:HashSet::new(),failures:vec![]},&after));
    }
}
