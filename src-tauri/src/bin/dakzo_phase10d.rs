use std::{env, fs, io::Write, path::Path, process::{Command, Stdio}};

#[path = "../repository_lab/real_edit/planner/multi/git_integration/live_transport.rs"]
#[allow(dead_code)]
mod shared_live;

const DIGEST:&str="37140b2ea546a4614aa85456b8e491620588925953d143a202283de92c383647";
const REPO_ID:u64=1_473_234_613;
const SLUG:&str="Hassan-Merhi/dakzo-integration-sandbox";
const MAIN:&str="1e6418a5592d20d1425d8e86d8e92594e8b22781";
const BRANCH:&str="dakzo/phase10d-e355ebf11ebd";
const COMMIT:&str="7da72a29800c8a370626fdbb3de7a978bfc83b69";
const TREE:&str="db5bbdb27ddaac719aae112c4ec7f01d4875e690";

fn fail(s:&str)->!{eprintln!("phase10d_error={s}");std::process::exit(2)}
fn credential()->String{
 let input=format!("protocol=https\nhost=github.com\npath={SLUG}.git\nusername=Hassan-Merhi\n\n");
 let mut c=Command::new("git");c.args(["-c","credential.useHttpPath=true","-c","credential.helper=manager","credential","fill"]).env("GIT_TERMINAL_PROMPT","0").env("GCM_INTERACTIVE","Never").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
 let mut child=c.spawn().unwrap_or_else(|_|fail("credential adapter unavailable"));child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();let out=child.wait_with_output().unwrap();if !out.status.success(){fail("scoped credential missing")}
 let text=String::from_utf8(out.stdout).unwrap_or_else(|_|fail("credential encoding"));let mut path=None;let mut pass=None;for l in text.lines(){if let Some((k,v))=l.split_once('='){match k{"path"=>path=Some(v),"password"=>pass=Some(v),"protocol"|"host"|"username"=>{},_=>fail("credential field")}}}
 if path!=Some(&format!("{SLUG}.git")){fail("host-only credential rejected")}pass.filter(|v|!v.is_empty()).unwrap_or_else(||fail("credential empty")).to_string()
}
fn preview(){println!("phase10d_status=PREVIEW_READY\nphase10d_repository_id={REPO_ID}\nphase10d_main_sha={MAIN}\nphase10d_branch={BRANCH}\nphase10d_commit={COMMIT}\nphase10d_tree={TREE}\nphase10d_approval_sha256={DIGEST}\nphase10d_network_started=0");}
fn review(){preview();println!("phase10d_review_only=1");}
fn ensure_live_approval_available(approved:&str)->Result<(),&'static str>{if approved==DIGEST{Err("historical approval consumed")}else{Err("approval digest rejected")}}
fn qualification_plan(a:&[String])->(shared_live::SharedPlan,Vec<u8>,Vec<u8>){
 let repo=Path::new(&a[2]);let body=fs::read(&a[4]).unwrap_or_else(|_|fail("PR body read"));let hook=fs::read(&a[5]).unwrap_or_else(|_|fail("hook read"));
 let diff=shared_live::local_diff(repo,&a[6]).unwrap_or_else(|e|fail(e));
 let plan=shared_live::SharedPlan::new(repo,a[6].clone(),a[7].clone(),&diff,&body,&hook).unwrap_or_else(|e|fail(e));
 (plan,body,hook)
}
fn qualify_local(a:&[String]){
 if a.len()!=9{fail("qualify-local requires repo evidence body hook commit tree approval; journal path is not accepted")}
 let repo=Path::new(&a[2]);let evidence=Path::new(&a[3]);let (plan,body,hook)=qualification_plan(a);
 if a[8]!=plan.approval_sha256{fail("approval digest rejected")}
 let mut transport=shared_live::FixtureTransport::new(repo,&plan,&body).unwrap_or_else(|e|fail(e));
 let status=shared_live::orchestrate_shared(repo,evidence,&plan,&a[8],&body,&hook,&mut transport).unwrap_or_else(|e|fail(e));
 println!("phase10d_status={status}\nphase10d_operation_key={}\nphase10d_independent_mock_readback=1\nphase10d_network_started=0\nphase10d_external_transmission=0",plan.approval_sha256);
}
fn qualify_preview(a:&[String]){
 if a.len()!=8{fail("qualify-preview requires repo evidence body hook commit tree; journal path is not accepted")}
 let (plan,_,_)=qualification_plan(a);
 println!("phase10d_status=QUALIFY_PREVIEW_READY\nphase10d_approval_sha256={}\nphase10d_network_started=0",plan.approval_sha256);
 println!("{}",serde_json::to_string_pretty(&plan).unwrap());
}
fn main(){let a:Vec<String>=env::args().collect();match a.get(1).map(String::as_str){Some("preview")=>preview(),Some("review")=>review(),Some("credential-status")=>{let mut token=credential();println!("phase10d_scoped_credential_available=1");token.clear()},Some("apply")=>fail(ensure_live_approval_available(a.get(2).map(String::as_str).unwrap_or("")).unwrap_err()),Some("qualify-preview")=>qualify_preview(&a),Some("qualify-local")=>qualify_local(&a),_=>fail("use preview, review, credential-status, apply, qualify-preview, or qualify-local")}}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_v2_approval_is_consumed_and_cannot_execute_again() {
        assert!(ensure_live_approval_available(DIGEST).is_err());
    }
}
