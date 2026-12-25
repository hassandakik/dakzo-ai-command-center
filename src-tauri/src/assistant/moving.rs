//! Moving to another computer. A backup brings chats, memory, settings and
//! open plans, but no project folders and no logins. Here the owner points a
//! project to its folder again, or takes the project along as one file: its
//! Git history, sealed with a password.
use super::{files, sealed, store::{self, R}, upkeep, Assistant, Request};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const END: &str = ".dakzo-project";
fn git(root: &Path, args: &[&str]) -> R<files::GitOutput> { files::git(root, args, true, &|| false) }
fn plain_name(name: &str) -> bool { !name.is_empty() && !name.starts_with(['.', '-']) && !name.ends_with(['.', ' ']) && name.len() <= 100 && name.chars().all(|c| c.is_alphanumeric() || "-_. ".contains(c)) }
/// Any other character could mean something in a path.
fn tidy_name(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || "-_. ".contains(c) { c } else { '-' }).take(40).collect();
    let name = name.trim_matches(['.', '-', ' ']);
    if name.is_empty() { "project".into() } else { name.into() }
}
fn packs() -> Vec<Value> {
    let mut all: Vec<Value> = super::home().and_then(|h| std::fs::read_dir(h.join("Downloads")).ok()).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let size = e.metadata().ok().filter(|m| m.is_file() && name.ends_with(END) && sealed::is(&e.path()))?.len();
        Some(json!({"name":name,"size":size}))
    }).collect();
    all.sort_by_key(|p| p["name"].as_str().unwrap_or("").to_owned());
    all
}
/// Deletes a file or folder of ours when it is dropped.
struct Gone(PathBuf);
impl Drop for Gone { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

impl Assistant {
    fn temporary(&self) -> R<Gone> {
        let dir = self.inner.dir.join("saves");
        std::fs::create_dir_all(&dir).map_err(|_| "FILE_WRITE_FAILED")?;
        Ok(Gone(dir.join(format!("{}.partial", store::id()))))
    }
    /// Copies that were not finished when DAKZO ended may hold readable data.
    pub(super) fn sweep(&self) {
        if self.inner.dir.as_os_str().is_empty() { return }
        for e in std::fs::read_dir(self.inner.dir.join("saves")).into_iter().flatten().flatten() { if e.file_name().to_string_lossy().ends_with(".partial") { let _ = std::fs::remove_file(e.path()); } }
    }
    fn missing(&self) -> R<Vec<Value>> { Ok(self.moved()?["projects"].as_array().into_iter().flatten().filter(|p| p["there"] == false).cloned().collect()) }
    /// What a backup could not bring along.
    pub(super) fn moved(&self) -> R<Value> {
        let (mut projects, schedules, goals, used) = {
            let db = self.inner.db()?;
            let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).map_err(store::db_err);
            // Workspaces are made anew from their branches, not moved.
            (store::rows(&db, "SELECT id,name,path FROM projects WHERE archived=0 AND id NOT IN(SELECT json_extract(data,'$.project_id') FROM records WHERE kind='workspace') ORDER BY name COLLATE NOCASE", &[])?,
                count("SELECT count(*) FROM schedules WHERE enabled=0")?, count("SELECT count(*) FROM goals WHERE status='paused'")?,
                store::rows(&db, "SELECT DISTINCT model FROM runs WHERE model<>'' AND created_ms>?1 UNION SELECT value FROM settings WHERE key='default_model' AND value<>''", &[&(store::now_ms() - 90 * 86_400_000)])?)
        };
        for p in &mut projects {
            let root = files::root(p["path"].as_str().unwrap_or(""));
            p["there"] = root.is_ok().into();
            p["git"] = root.is_ok_and(|r| r.join(".git").exists()).into();
        }
        // Without a connection nothing is known about models.
        let models: Vec<Value> = self.inner.models().map(|here| used.iter().map(|m| m["model"].clone()).filter(|m| !here.iter().any(|h| m == &h.name)).collect()).unwrap_or_default();
        Ok(json!({"projects":projects,"schedules":schedules,"goals":goals,"models":models,"packs":packs()}))
    }
    pub(super) fn tell_missing(&self) {
        let Ok(gone) = self.missing() else { return };
        if gone.is_empty() { return }
        if let Ok(db) = self.inner.db() { let _ = store::notify(&db, "warning", "Project folders are missing", "Open Settings, Moving to another computer, and choose where they are now.", None); }
    }
    /// Points a project to the place its folder has now. Chats, memory, rules
    /// and schedules belong to the project and stay as they are.
    pub(super) fn relocate(&self, id: &str, path: &str, sure: bool) -> R<Value> {
        let active = self.inner.active.lock().unwrap_or_else(|e| e.into_inner());
        let root = self.usable_root(path)?;
        let shown = super::plain(&root);
        let db = self.inner.db()?;
        let before = store::row(&db, "SELECT path FROM projects WHERE id=?1", &[&id])?["path"].as_str().unwrap_or("").to_owned();
        if !store::rows(&db, "SELECT id FROM records WHERE kind='workspace' AND json_extract(data,'$.project_id')=?1", &[&id])?.is_empty() { return Err("PROJECT_PATH_REJECTED") }
        if !store::rows(&db, "SELECT r.id FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE c.project_id=?1 AND r.ended_ms IS NULL LIMIT 1", &[&id])?.is_empty() { return Err("TASKS_RUNNING") }
        if !store::rows(&db, "SELECT id FROM projects WHERE path=?1 AND id<>?2", &[&shown, &id])?.is_empty() { return Err("PROJECT_PATH_USED") }
        // Files changed here before should be known in the right folder.
        let known = store::rows(&db, "SELECT path FROM edits WHERE project_id=?1 AND state='applied' GROUP BY path ORDER BY MAX(created_ms) DESC LIMIT 50", &[&id])?;
        if !sure && !known.is_empty() && !known.iter().any(|e| files::resolve(&root, e["path"].as_str().unwrap_or("")).is_ok_and(|p| p.is_file())) { return Err("PROJECT_OTHER_FOLDER") }
        store::one(&db, "UPDATE projects SET path=?2,archived=0 WHERE id=?1", &[&id, &shown])?;
        drop(db);
        self.accounts_moved(&before, &root)?;
        drop(active);
        let _ = self.make_profile(id);
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(json!({"path":shown}))
    }
    /// All branches, tags and commits of a project in one sealed file.
    pub(super) fn pack_project(&self, id: &str, password: &str, anyway: bool) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(id)?;
        if !root.join(".git").exists() || !git(&root, &["rev-parse", "--verify", "--quiet", "HEAD"])?.ok { return Err("PACK_NEEDS_GIT") }
        // Part of a history cannot be opened again on its own.
        if git(&root, &["rev-parse", "--is-shallow-repository"])?.text.trim() == "true" { return Err("PACK_SHALLOW") }
        let lines = |args: &[&str]| git(&root, args).and_then(|o| if o.ok { Ok(o.text.lines().filter(|l| !l.trim().is_empty()).count()) } else { Err("PACK_FAILED") });
        let left = lines(&["status", "--porcelain"])? + lines(&["stash", "list"])?;
        if left > 0 && !anyway { return Err("PACK_UNCOMMITTED") }
        let name = store::row(&*self.inner.db()?, "SELECT name FROM projects WHERE id=?1", &[&id])?["name"].as_str().map(tidy_name).unwrap_or_default();
        let (bundle, out) = (self.temporary()?, self.temporary()?);
        // The branch in use comes first, so it is the one in use again there.
        let current = git(&root, &["symbolic-ref", "--quiet", "HEAD"]).ok().filter(|o| o.ok).map_or("HEAD".into(), |o| o.text.trim().to_owned());
        if !git(&root, &["bundle", "create", "--quiet", &super::plain(&bundle.0), "HEAD", &current, "--branches", "--tags"])?.ok { return Err("PACK_FAILED") }
        sealed::seal(std::fs::File::open(&bundle.0).map_err(|_| "PACK_FAILED")?, std::fs::File::create(&out.0).map_err(|_| "PACK_FAILED")?, password)?;
        let mut done = std::fs::File::open(&out.0).map_err(|_| "PACK_FAILED")?;
        sealed::open(&done, std::io::sink(), password)?;
        std::io::Seek::rewind(&mut done).map_err(|_| "PACK_FAILED")?;
        let mut saved = upkeep::to_downloads(&format!("{name}{END}"), |mut f| std::io::copy(&mut done, &mut f).and_then(|_| f.sync_all()))?;
        saved["left"] = left.into();
        Ok(saved)
    }
    /// Makes a new folder from such a file. `id` is the project it belongs to;
    /// without one it becomes a new project.
    pub(super) fn unpack_project(&self, name: &str, password: &str, into: &str, id: Option<&str>) -> R<Value> {
        (self.inner.fence)()?;
        if !packs().iter().any(|p| p["name"] == name) { return Err("NOT_FOUND") }
        let source = upkeep::downloads()?.join(name);
        let folder = match id {
            Some(id) => tidy_name(store::row(&*self.inner.db()?, "SELECT name FROM projects WHERE id=?1", &[&id])?["name"].as_str().unwrap_or("")),
            None => tidy_name(name.trim_end_matches(END)),
        };
        let parent = files::root(into)?;
        if !plain_name(&folder) { return Err("PACK_FAILED") }
        let bundle = self.temporary()?;
        sealed::open(std::fs::File::open(source).map_err(|_| "NOT_FOUND")?, std::fs::File::create(&bundle.0).map_err(|_| "FILE_WRITE_FAILED")?, password)?;
        let target = parent.join(&folder);
        // Fails on anything that exists, so cleaning up removes only our own folder.
        std::fs::create_dir(&target).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "CLONE_FOLDER_EXISTS" } else { "FOLDER_UNAVAILABLE" })?;
        let result = (|| {
            let from = super::plain(&bundle.0);
            let run = |args: &[&str]| git(&target, args).and_then(|o| if o.ok { Ok(o.text) } else { Err("PACK_FAILED") });
            run(&["init", "--quiet", "--template="])?;
            let heads = run(&["bundle", "list-heads", &from])?;
            let heads: Vec<(&str, &str)> = heads.lines().filter_map(|l| l.split_once(' ')).collect();
            let head = heads.iter().find(|h| h.1 == "HEAD").ok_or("PACK_FAILED")?.0;
            let branch = heads.iter().filter(|h| h.0 == head).find_map(|h| h.1.strip_prefix("refs/heads/"));
            run(&["-c", "protocol.allow=never", "-c", "protocol.file.allow=always", "fetch", "--quiet", "--update-head-ok", "--no-recurse-submodules", &from, "HEAD", "+refs/heads/*:refs/heads/*", "+refs/tags/*:refs/tags/*"])?;
            match branch {
                Some(branch) => { run(&["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")])?; run(&["-c", "core.symlinks=false", "reset", "--quiet", "--hard"])?; }
                None => { run(&["-c", "core.symlinks=false", "checkout", "--quiet", "--detach", head])?; }
            }
            let shown = super::plain(&target);
            match id {
                Some(id) => self.relocate(id, &shown, false).map(|_| json!({"id":id,"path":shown})),
                None => { let p = self.call(Request::AddProject { path: shown.clone(), name: Some(folder.clone()) })?; let _ = self.make_profile(p["id"].as_str().unwrap_or("")); Ok(json!({"id":p["id"],"path":shown})) }
            }
        })();
        if result.is_err() { let _ = std::fs::remove_dir_all(&target); }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn g(root: &Path, args: &[&str]) -> String { let o = std::process::Command::new("git").current_dir(root).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).output().unwrap(); assert!(o.status.success(), "{args:?} {}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).trim().to_owned() }
    #[test]
    fn a_project_moves_as_one_sealed_file_and_keeps_its_chats() {
        let b = Bench::new();
        let (root, p) = (b.dir.join("project"), b.project.clone());
        b.sql(&format!("UPDATE projects SET name='Shop: {}' WHERE id='{p}'", &p[..8]));
        let pack = |anyway: bool| b.call(json!({"op":"pack_project","id":p,"password":"a long password","anyway":anyway}));
        assert_eq!(pack(false), Err("PACK_NEEDS_GIT"));
        g(&root, &["init", "-q", "-b", "trunk"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        g(&root, &["add", "-A"]); g(&root, &["commit", "-qm", "x"]); g(&root, &["tag", "v1"]); g(&root, &["branch", "idea"]);
        std::fs::write(root.join("a.txt"), "two\n").unwrap();
        assert_eq!(pack(false), Err("PACK_UNCOMMITTED"));
        let v = pack(true).unwrap();
        let file = PathBuf::from(v["path"].as_str().unwrap());
        let _end = Gone(file.clone());
        assert_eq!(v["left"], 1);
        assert!(!String::from_utf8_lossy(&std::fs::read(&file).unwrap()).contains("refs/heads"), "sealed");
        b.sql(&format!("INSERT INTO conversations(id,project_id,title,mode,created_ms,updated_ms) VALUES('c','{p}','Old chat','ask',1,1); INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('m','c','assistant','','done',1); INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('r','c','m','ask','','completed',1,1); INSERT INTO edits VALUES('e','r','{p}','a.txt',NULL,'x','','applied',1)"));
        // The other computer: the old folder is not there.
        std::fs::rename(&root, b.dir.join("elsewhere")).unwrap();
        let state = b.call(json!({"op":"moved"})).unwrap();
        assert_eq!(state["projects"][0]["there"], false);
        b.a.tell_missing();
        assert_eq!(store::rows(&b.a.inner.db().unwrap(), "SELECT id FROM notifications WHERE title='Project folders are missing'", &[]).unwrap().len(), 1);
        let (new, name) = (b.dir.join("new"), file.file_name().unwrap().to_string_lossy().into_owned());
        std::fs::create_dir_all(new.join("wrong")).unwrap();
        let unpack = |password: &str| b.call(json!({"op":"unpack_project","name":name,"password":password,"into":new,"id":p}));
        assert_eq!(unpack("another password"), Err("BACKUP_PASSWORD_WRONG"));
        let at = PathBuf::from(unpack("a long password").unwrap()["path"].as_str().unwrap());
        assert_eq!(std::fs::read_to_string(at.join("a.txt")).unwrap().trim(), "one", "only what was committed");
        assert_eq!((g(&at, &["branch", "--show-current"]).as_str(), g(&at, &["tag"]).as_str(), g(&at, &["status", "--porcelain"]).as_str(), g(&at, &["remote"]).as_str()), ("trunk", "v1", "", ""));
        g(&at, &["rev-parse", "--verify", "idea"]);
        assert_eq!(b.a.project_root(&p).unwrap(), std::fs::canonicalize(&at).unwrap());
        assert_eq!(unpack("a long password"), Err("CLONE_FOLDER_EXISTS"));
        assert!(at.join("a.txt").is_file(), "a folder that was there stays");
        assert_eq!(b.call(json!({"op":"moved"})).unwrap()["projects"][0]["there"], true);
        // By hand: a folder that knows none of the changed files is questioned.
        let to = |path: PathBuf, sure: bool| b.call(json!({"op":"relocate","id":p,"path":path,"sure":sure}));
        assert_eq!(to(new.join("wrong"), false), Err("PROJECT_OTHER_FOLDER"));
        to(b.dir.join("elsewhere"), false).unwrap();
        to(new.join("wrong"), true).unwrap();
        assert_eq!(to(b.dir.join("data"), true), Err("PROJECT_PATH_REJECTED"), "never DAKZO's own data");
        assert!(!std::fs::read_dir(b.dir.join("data/saves")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".partial")));
    }
    #[test]
    fn names_of_packed_projects_never_leave_the_folder() {
        for (from, to) in [("../../x", "x"), ("C:\\a", "C--a"), ("متجر", "متجر"), ("..", "project"), ("a b.", "a b")] { assert_eq!(tidy_name(from), to); assert!(plain_name(&tidy_name(from))) }
    }
}
