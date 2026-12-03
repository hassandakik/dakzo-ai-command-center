use sha2::{Digest,Sha256};
use std::{ffi::OsString,path::{Path,PathBuf},process::{Command,Output,Stdio}};
use super::workspace::WorkspaceError;

fn err(code:&'static str)->WorkspaceError{WorkspaceError::new(code)}
fn path_text(path:&Path)->String{
    let value=path.to_string_lossy();
    if let Some(unc)=value.strip_prefix(r"\\?\UNC\"){format!(r"\\{}",unc)}
    else if let Some(local)=value.strip_prefix(r"\\?\"){local.to_owned()}
    else{value.into_owned()}
}
fn redact_path(mut value:String,path:&Path,label:&str)->String{
    let raw=path.to_string_lossy().into_owned();let native=path_text(path);
    for candidate in [raw.clone(),raw.replace('\\',"/"),native.clone(),native.replace('\\',"/")]{
        if !candidate.is_empty(){value=value.replace(&candidate,label)}
    }
    value
}
fn sanitize_git_diagnostic(command:&str,exit:Option<i32>,stderr:&str,root:&Path,store:&Path)->String{
    let mut detail=stderr.replace('\0',"").replace(['\r','\n']," ");
    detail=redact_path(detail,store,"<checkpoint-store>");detail=redact_path(detail,root,"<workspace>");
    if detail.len()>1_000{detail.truncate(1_000)}
    format!("Git diagnostic: command={}; exit={}; stderr={}",command,exit.map_or_else(||"terminated".into(),|v|v.to_string()),detail.trim())
}
fn git_path(path:&Path)->PathBuf{PathBuf::from(path_text(path))}
fn process_dir(root:&Path)->PathBuf{
    root.ancestors().map(git_path).find(|path|path.as_os_str().len()<240&&path.is_dir()).unwrap_or_else(||git_path(root))
}
fn command_path(path:&Path,current:&Path)->PathBuf{
    let native=git_path(path);match native.strip_prefix(current){Ok(relative)if relative.as_os_str().is_empty()=>PathBuf::from("."),Ok(relative)=>relative.to_path_buf(),Err(_)=>native}
}
fn restricted_git(root:&Path)->(Command,PathBuf){
    let current=process_dir(root);
    let mut command=Command::new("git.exe");command.current_dir(&current).env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for key in ["PATH","Path","PATHEXT","SystemRoot","WINDIR"]{if let Some(value)=std::env::var_os(key){command.env(key,value);}}
    command.env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .env("GIT_TERMINAL_PROMPT","0").env("GIT_NO_LAZY_FETCH","1").env("GIT_PAGER","cat");(command,current)
}
fn checked_output(mut command:Command,label:&str,root:&Path,store:&Path)->Result<Output,WorkspaceError>{
    let output=command.output().map_err(|_|err("GIT_UNAVAILABLE"))?;
    if !output.status.success(){
        let stderr=String::from_utf8_lossy(&output.stderr);
        return Err(WorkspaceError::with_diagnostic("GIT_CHECKPOINT_FAILED",sanitize_git_diagnostic(label,output.status.code(),&stderr,root,store)))
    }
    Ok(output)
}
fn command_label(args:&[&str])->&'static str{match args.first().copied(){
    Some("config")=>"git config (local checkpoint identity)",Some("add")=>"git add",Some("commit")=>"git commit",
    Some("rev-parse")=>"git rev-parse",Some("diff")=>"git diff",Some("status")=>"git status",
    Some("reset")=>"git reset",Some("clean")=>"git clean",_=>"git checkpoint operation"}}
fn git(root:&Path,store:&Path,args:&[&str])->Result<Output,WorkspaceError>{
    let (mut command,current)=restricted_git(root);
    let mut git_dir=OsString::from("--git-dir=");git_dir.push(command_path(store,&current));
    let mut work_tree=OsString::from("--work-tree=");work_tree.push(command_path(root,&current));
    command.args(["--no-replace-objects","-c","core.longpaths=true"]).arg(git_dir).arg(work_tree).args(args);
    checked_output(command,command_label(args),root,store)
}
fn initialize(root:&Path,store:&Path)->Result<(),WorkspaceError>{
    let (mut command,current)=restricted_git(root);command.args(["--no-replace-objects","-c","core.longpaths=true","init","--bare","--quiet"]).arg(command_path(store,&current));
    checked_output(command,"git init --bare",root,store).map(|_|())
}
fn text(output:Output)->Result<String,WorkspaceError>{String::from_utf8(output.stdout).map(|s|s.trim().to_owned()).map_err(|_|err("GIT_CHECKPOINT_FAILED"))}
pub(crate) struct Checkpoints{pub store:PathBuf,pub baseline:String}
#[derive(Debug,Clone)]pub(crate) struct Candidate{pub commit:String,pub diff:String,pub diff_sha256:String}
impl Checkpoints{
    pub(crate) fn create(root:&Path,run_root:&Path)->Result<Self,WorkspaceError>{
        let store=run_root.join("checkpoint.git");if store.exists(){return Err(err("GIT_CHECKPOINT_EXISTS"))}
        initialize(root,&store)?;
        git(root,&store,&["config","user.name","DAKZO local checkpoint"])?;git(root,&store,&["config","user.email","local@dakzo.invalid"])?;
        git(root,&store,&["add","-A","--", "."])?;git(root,&store,&["commit","--quiet","--no-gpg-sign","-m","DAKZO verified baseline"])?;
        let baseline=text(git(root,&store,&["rev-parse","--verify","HEAD"] )?)?;
        if baseline.len()!=40||!baseline.bytes().all(|b|b.is_ascii_hexdigit()){return Err(err("GIT_CHECKPOINT_FAILED"))}Ok(Self{store,baseline})
    }
    pub(crate) fn candidate(&self,root:&Path)->Result<Candidate,WorkspaceError>{
        git(root,&self.store,&["add","-A","--", "."])?;git(root,&self.store,&["commit","--quiet","--no-gpg-sign","-m","DAKZO independently verified candidate"])?;
        let commit=text(git(root,&self.store,&["rev-parse","--verify","HEAD"] )?)?;
        let diff=text(git(root,&self.store,&["diff","--no-ext-diff","--no-color","--binary",&self.baseline,&commit,"--"] )?)?;
        let status=text(git(root,&self.store,&["status","--porcelain=v1","--untracked-files=all"] )?)?;
        if diff.is_empty()||diff.len()>256*1024||!status.is_empty(){return Err(err("CHANGE_EVIDENCE_REJECTED"))}
        let diff_sha256=format!("{:x}",Sha256::digest(diff.as_bytes()));Ok(Candidate{commit,diff,diff_sha256})
    }
    pub(crate) fn rollback(&self,root:&Path)->Result<(),WorkspaceError>{
        git(root,&self.store,&["reset","--hard",&self.baseline,"--"])?;git(root,&self.store,&["clean","-fdx","--", "."])?;
        let head=text(git(root,&self.store,&["rev-parse","--verify","HEAD"] )?)?;if head!=self.baseline{return Err(err("ROLLBACK_FAILED"))}
        let status=text(git(root,&self.store,&["status","--porcelain=v1","--untracked-files=all"] )?)?;if !status.is_empty(){return Err(err("ROLLBACK_FAILED"))}Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::sanitize_git_diagnostic;
    use std::path::Path;

    #[test]
    fn git_diagnostic_retains_failure_without_absolute_paths(){
        let root=Path::new(r"\\?\C:\Users\owner\AppData\Local\com.dakzo.foundationpreview\development-runs\run\workspace");
        let store=Path::new(r"\\?\C:\Users\owner\AppData\Local\com.dakzo.foundationpreview\development-runs\run\checkpoint.git");
        let stderr=r"fatal: cannot mkdir \\?\C:\Users\owner\AppData\Local\com.dakzo.foundationpreview\development-runs\run\checkpoint.git: Invalid argument";
        let diagnostic=sanitize_git_diagnostic("git init --bare",Some(128),stderr,root,store);
        assert!(diagnostic.contains("command=git init --bare"));
        assert!(diagnostic.contains("exit=128"));
        assert!(diagnostic.contains("stderr=fatal: cannot mkdir <checkpoint-store>: Invalid argument"));
        assert!(!diagnostic.contains("owner"));
        assert!(!diagnostic.contains(r"C:\Users"));
    }
}
