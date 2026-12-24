//! A folder and branch of its own for a task, made with Git worktrees. The
//! project's own folder and its protected branches stay as they are while
//! several tasks work side by side. A workspace is a project like any other,
//! so approvals, rules, standards and undo work there unchanged.
use super::{engine, files, standards, store::{self, R}, work, Assistant};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

const MOST: usize = 12;
fn git(root: &Path, args: &[&str]) -> R<String> { let o = files::git(root, args, false, &|| false)?; if o.ok { Ok(o.text) } else { Err("WORKSPACE_GIT_FAILED") } }

/// A short name for branch and folder.
fn slug(task: &str) -> String {
    let mut out = String::new();
    for c in task.to_lowercase().chars() { if c.is_ascii_alphanumeric() { out.push(c) } else if !out.ends_with('-') && !out.is_empty() { out.push('-') } if out.len() > 30 { break } }
    let out = out.trim_matches('-').to_owned();
    if out.is_empty() { "task".into() } else { out }
}
/// Repositories inside this one (submodules) at a commit: path and commit.
fn inner_repos(root: &Path, commit: &str) -> R<Vec<(String, String)>> {
    Ok(git(root, &["ls-tree", "-r", "-z", commit])?.split('\0').filter_map(|l| { let (about, path) = l.split_once('\t')?; let mut w = about.split(' '); (w.next() == Some("160000")).then(|| (path.to_owned(), w.nth(1).unwrap_or("").to_owned())) }).collect())
}
/// Which of them cannot be filled from this computer: never downloaded, or
/// without the commit that is needed.
fn absent(root: &Path, commit: &str, deep: usize) -> R<bool> {
    for (path, wanted) in inner_repos(root, commit)? {
        let from = root.join(&path);
        if deep > 3 || !from.join(".git").exists() || !files::git(&from, &["cat-file", "-e", &format!("{wanted}^{{commit}}")], false, &|| false)?.ok || absent(&from, &wanted, deep + 1)? { return Ok(true) }
    }
    Ok(false)
}
/// Fills the submodules of a new working copy from the copies the project has
/// here. Nothing is downloaded.
fn fill(root: &Path, at: &Path, commit: &str) -> R<()> {
    for (path, wanted) in inner_repos(root, commit)? {
        let (from, to) = (root.join(&path), at.join(&path));
        git(&from, &["worktree", "add", "--quiet", "--detach", &super::plain(&to), &wanted])?;
        fill(&from, &to, &wanted)?;
    }
    Ok(())
}
/// Takes the submodule folders of a working copy away again, the innermost
/// first. A commit that only this copy knows gets a branch, so it stays.
fn empty(root: &Path, at: &Path, branch: &str, force: bool) -> R<()> {
    if !root.join(".git").exists() { return Ok(()) }
    for (path, _) in inner_repos(at, "HEAD").or_else(|_| inner_repos(root, "HEAD"))? {
        let (from, to) = (root.join(&path), at.join(&path));
        if to.join(".git").exists() {
            empty(&from, &to, branch, force)?;
            let head = git(&to, &["rev-parse", "HEAD"])?;
            if git(&from, &["for-each-ref", "--count=1", "--contains", &head])?.is_empty() { git(&from, &["branch", branch, &head])?; }
            let place = super::plain(&to);
            let inside = !inner_repos(&to, "HEAD")?.is_empty();
            // Git never removes a copy that has submodules without being forced;
            // whether anything is uncommitted was looked at before.
            if force || inside { git(&from, &["worktree", "remove", "--force", &place])? } else { git(&from, &["worktree", "remove", &place])? };
        } else if from.join(".git").exists() { let _ = git(&from, &["worktree", "prune"]); }
    }
    Ok(())
}
/// The project a working copy was made from.
pub(super) fn origin(db: &rusqlite::Connection, project: &str) -> R<Option<String>> { Ok(store::rows(db, "SELECT project_id FROM records WHERE kind='workspace' AND state='open' AND json_extract(data,'$.project_id')=?1", &[&project])?.pop().and_then(|r| r["project_id"].as_str().map(str::to_owned))) }
struct Space { id: String, project: String, parent: String, name: String, root: PathBuf, branch: String, base: String }
/// The state of a workspace including uncommitted work, as a tree in Git's
/// own store. Neither files nor the workspace's index change.
fn snapshot(s: &Space) -> R<String> {
    // Git locks the index for a moment, so two looks take turns. The owner's own
    // Git may hold that lock too; it is waited for, never removed.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut tries = 0;
    let made = loop {
        match git(&s.root, &["stash", "create"]) {
            Err("WORKSPACE_GIT_FAILED") if tries < 20 => { tries += 1; std::thread::sleep(std::time::Duration::from_millis(100)) }
            other => break other?,
        }
    };
    if made.is_empty() { git(&s.root, &["rev-parse", "HEAD"]) } else { Ok(made) }
}
fn changed(s: &Space) -> R<Vec<String>> {
    let mut all: Vec<String> = git(&s.root, &["diff", "--name-only", &s.base])?.lines().chain(git(&s.root, &["ls-files", "--others", "--exclude-standard"])?.lines()).map(str::to_owned).collect();
    all.sort(); all.dedup();
    Ok(all)
}
/// Files where two pieces of work cannot simply be joined.
fn clash(root: &Path, a: &str, b: &str) -> R<Vec<String>> {
    let o = files::git(root, &["merge-tree", "--write-tree", "--name-only", "--no-messages", a, b], false, &|| false)?;
    if o.ok { return Ok(Vec::new()) }
    let mut lines = o.text.lines();
    // The first line is the tree; anything else means Git could not compare.
    if !lines.next().is_some_and(|l| l.len() >= 40 && l.chars().all(|c| c.is_ascii_hexdigit())) { return Err("WORKSPACE_GIT_FAILED") }
    Ok(lines.filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

impl Assistant {
    fn spaces(&self, parent: &str) -> R<Vec<Space>> {
        Ok(store::rows(&*self.inner.db()?, "SELECT id,name,data FROM records WHERE kind='workspace' AND state='open' AND project_id=?1 ORDER BY created_ms,rowid", &[&parent])?.into_iter().map(|mut r| {
            work::unpack(&mut r, "data");
            let get = |v: &Value| v.as_str().unwrap_or("").to_owned();
            Space { id: get(&r["id"]), name: get(&r["name"]), project: get(&r["data"]["project_id"]), parent: parent.into(), root: PathBuf::from(get(&r["data"]["path"])), branch: get(&r["data"]["branch"]), base: get(&r["data"]["base"]) }
        }).collect())
    }
    /// Makes branch, folder and project for one task; returns the project id.
    pub(super) fn new_workspace(&self, parent: &str, task: &str) -> R<Value> {
        (self.inner.fence)()?;
        let task = files::clip(task.trim().lines().next().unwrap_or(""), 80);
        if task.is_empty() { return Err("TITLE_REJECTED") }
        let root = self.project_root(parent)?;
        if self.spaces(parent)?.len() >= MOST { return Err("WORKSPACE_TOO_MANY") }
        let nested = !store::rows(&*self.inner.db()?, "SELECT id FROM records WHERE kind='workspace' AND state='open' AND json_extract(data,'$.project_id')=?1", &[&parent])?.is_empty();
        if nested { return Err("WORKSPACE_NESTED") }
        // A project in a subfolder of a repository would get the wrong folder.
        if !root.join(".git").exists() { return Err("WORKSPACE_NEEDS_GIT") }
        let base = git(&root, &["rev-parse", "HEAD"]).map_err(|_| "WORKSPACE_NEEDS_GIT")?;
        if absent(&root, &base, 0)? { return Err("WORKSPACE_SUBMODULE_MISSING") }
        let id = store::id();
        let short = format!("{}-{}", slug(&task), &id[..6]);
        let branch = format!("dakzo/{short}");
        if engine::protected(&branch) { return Err("CI_BRANCH_PROTECTED") }
        let folder = self.inner.dir.parent().ok_or("PROJECT_PATH_REJECTED")?.join(format!("{}-workspaces", self.inner.dir.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
        std::fs::create_dir_all(&folder).map_err(|_| "FILE_WRITE_FAILED")?;
        let at = folder.join(&short);
        git(&root, &["worktree", "add", "--quiet", "-b", &branch, &super::plain(&at), &base])?;
        let made = (|| {
            fill(&root, &at, &base)?;
            let at = files::root(&at.to_string_lossy())?;
            let shown = super::plain(&at);
            let db = self.inner.db()?;
            let t = db.unchecked_transaction().map_err(store::db_err)?;
            let p = store::row(&t, "SELECT name,instructions FROM projects WHERE id=?1", &[&parent])?;
            let project = store::id();
            store::exec(&t, "INSERT INTO projects(id,name,path,instructions,created_ms) VALUES(?1,?2,?3,?4,?5)", &[&project, &format!("{} · {task}", p["name"].as_str().unwrap_or("")), &shown, &p["instructions"].as_str().unwrap_or(""), &store::now_ms()])?;
            // Protected files and standards hold in the workspace as well.
            super::rules::copy(&t, parent, &project)?;
            let wanted = work::data(&t, parent, "standards")?;
            if !wanted.is_null() { work::put(&t, &project, "standards", &wanted)?; }
            let _ = standards::of(&t, &project)?;
            store::exec(&t, "INSERT INTO records VALUES(?1,?2,NULL,'workspace',?3,'open',?4,?5,?5)", &[&id, &parent, &task, &json!({"project_id":project,"path":shown,"branch":branch,"base":base}).to_string(), &store::now_ms()])?;
            t.commit().map_err(store::db_err)?;
            Ok(project)
        })();
        match made {
            Ok(project) => { (self.inner.emit)(json!({"type":"changed","conversation_id":null})); Ok(json!({"id":id,"project_id":project,"branch":branch})) }
            // Nothing half made stays behind; the empty branch is harmless.
            Err(code) => { let _ = empty(&root, &at, &branch, true); let _ = git(&root, &["worktree", "remove", "--force", &super::plain(&at)]); Err(code) }
        }
    }
    pub(super) fn workspaces(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let auto = work::data(&*self.inner.db()?, project, "workspaces")?["auto"] == true;
        let parent = store::rows(&*self.inner.db()?, "SELECT p.id,p.name,json_extract(r.data,'$.branch') AS branch FROM records r JOIN projects p ON p.id=r.project_id WHERE r.kind='workspace' AND r.state='open' AND json_extract(r.data,'$.project_id')=?1", &[&project])?.pop();
        let all = self.spaces(project)?;
        let (mut list, mut shots, mut touched) = (Vec::new(), BTreeMap::new(), BTreeMap::<String, Vec<String>>::new());
        for s in &all {
            let there = s.root.join(".git").exists();
            let files = if there { changed(s)? } else { Vec::new() };
            if there { shots.insert(s.id.clone(), snapshot(s)?); for f in &files { touched.entry(f.clone()).or_default().push(s.id.clone()) } }
            let ahead = if there { git(&s.root, &["rev-list", "--count", &format!("{}..HEAD", s.base)])?.parse::<i64>().unwrap_or(0) } else { 0 };
            let open = there && !git(&s.root, &["status", "--porcelain"])?.is_empty();
            let merged = there && ahead > 0 && files::git(&root, &["merge-base", "--is-ancestor", &s.branch, "HEAD"], false, &|| false)?.ok;
            list.push(json!({"id":s.id,"name":s.name,"project_id":s.project,"branch":s.branch,"there":there,"files":files.iter().take(100).collect::<Vec<_>>(),"commits":ahead,"uncommitted":open,"merged":merged}));
        }
        // Every pair, and every workspace with the project itself.
        let mut clashes = Vec::new();
        let here = if all.is_empty() { None } else { git(&root, &["rev-parse", "HEAD"]).ok() };
        for (n, a) in all.iter().enumerate() {
            let Some(mine) = shots.get(&a.id) else { continue };
            for b in &all[n + 1..] {
                let Some(other) = shots.get(&b.id) else { continue };
                let mut files = clash(&root, mine, other)?;
                // New files Git does not know yet: same path, other content.
                for (f, who) in &touched { if who.contains(&a.id) && who.contains(&b.id) && !files.contains(f) && a.root.join(f).is_dir() && b.root.join(f).is_dir() { files.push(f.clone()) } else if who.contains(&a.id) && who.contains(&b.id) && !files.contains(f) && std::fs::read(a.root.join(f)).ok() != std::fs::read(b.root.join(f)).ok() && (files::git(&a.root, &["ls-files", "--error-unmatch", "--", &format!(":(top,literal){f}")], false, &|| false)?.ok == false || files::git(&b.root, &["ls-files", "--error-unmatch", "--", &format!(":(top,literal){f}")], false, &|| false)?.ok == false) { files.push(f.clone()) } }
                if !files.is_empty() { clashes.push(json!({"a":a.name,"b":b.name,"files":files})) }
            }
            if let Some(h) = &here { let files = clash(&root, h, mine)?; if !files.is_empty() { clashes.push(json!({"a":a.name,"b":null,"files":files})) } }
        }
        Ok(json!({"git":root.join(".git").exists(),"auto":auto,"parent":parent,"list":list,"clashes":clashes}))
    }
    /// Every open workspace with its size and whether nothing would be lost by
    /// closing it: merged, all committed, no ignored files and no task in it.
    pub(super) fn all_workspaces(&self) -> R<Vec<Value>> {
        let (parents, busy) = {
            let db = self.inner.db()?;
            (store::rows(&db, "SELECT DISTINCT p.id,p.name FROM records r JOIN projects p ON p.id=r.project_id WHERE r.kind='workspace' AND r.state='open' ORDER BY p.name COLLATE NOCASE", &[])?,
                store::rows(&db, "SELECT DISTINCT c.project_id FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE r.ended_ms IS NULL AND c.project_id IS NOT NULL", &[])?)
        };
        let mut all = Vec::new();
        for p in parents {
            let parent = p["id"].as_str().unwrap_or("");
            let root = self.project_root(parent).ok();
            for s in self.spaces(parent)? {
                let there = s.root.join(".git").exists();
                let clean = || -> R<bool> {
                    let Some(root) = &root else { return Ok(false) };
                    // Without its folder there is nothing left to lose.
                    if !there { return Ok(!s.root.exists()) }
                    if !git(&s.root, &["status", "--porcelain", "--ignored"])?.is_empty() || git(&s.root, &["rev-parse", "HEAD"])? == s.base { return Ok(false) }
                    Ok(files::git(root, &["merge-base", "--is-ancestor", &s.branch, "HEAD"], false, &|| false)?.ok)
                };
                let finished = !busy.iter().any(|b| b["project_id"] == s.project.as_str()) && clean().unwrap_or(false);
                all.push(json!({"id":s.id,"name":s.name,"project":p["name"],"there":there,"size":super::space::size(&s.root),"finished":finished}));
            }
        }
        Ok(all)
    }
    pub(super) fn auto_workspaces(&self, project: &str, on: bool) -> R<Value> { work::put(&*self.inner.db()?, project, "workspaces", &json!({"auto":on})).map(|_| Value::Null) }
    /// The project a new changing task works in: its own workspace, if wanted.
    pub(super) fn own_workspace(&self, project: Option<String>, mode: &str, text: &str) -> R<Option<String>> {
        let Some(p) = project else { return Ok(None) };
        if mode != "execute" || work::data(&*self.inner.db()?, &p, "workspaces")?["auto"] != true { return Ok(Some(p)) }
        Ok(self.new_workspace(&p, text)?["project_id"].as_str().map(str::to_owned))
    }
    /// Takes the folder away. The branch with its commits stays in Git; work
    /// that is not committed is never thrown away.
    pub(super) fn close_workspace(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let parent: String = store::row(&*self.inner.db()?, "SELECT project_id FROM records WHERE id=?1 AND kind='workspace' AND state='open'", &[&id])?["project_id"].as_str().unwrap_or("").into();
        let s = self.spaces(&parent)?.into_iter().find(|s| s.id == id).ok_or("NOT_FOUND")?;
        let busy = !store::rows(&*self.inner.db()?, "SELECT r.id FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE c.project_id=?1 AND r.ended_ms IS NULL LIMIT 1", &[&s.project])?.is_empty();
        if busy { return Err("WORKSPACE_BUSY") }
        let root = self.project_root(&s.parent)?;
        if s.root.join(".git").exists() {
            if !git(&s.root, &["status", "--porcelain"])?.is_empty() { return Err("WORKSPACE_UNCOMMITTED") }
            let inside = !inner_repos(&s.root, "HEAD")?.is_empty();
            empty(&root, &s.root, &s.branch, false)?;
            let place = super::plain(&s.root);
            if inside { git(&root, &["worktree", "remove", "--force", &place])? } else { git(&root, &["worktree", "remove", &place])? };
        } else { let _ = git(&root, &["worktree", "prune"]); let _ = empty(&root, &s.root, &s.branch, false); }
        let db = self.inner.db()?;
        store::one(&db, "UPDATE records SET state='closed',updated_ms=?2 WHERE id=?1", &[&id, &store::now_ms()])?;
        store::exec(&db, "UPDATE projects SET archived=1 WHERE id=?1", &[&s.project])?;
        drop(db);
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(json!({"branch":s.branch}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn g(root: &Path, args: &[&str]) -> String { let o = std::process::Command::new("git").current_dir(root).args(args).output().unwrap(); assert!(o.status.success(), "{args:?} {}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).trim().to_owned() }
    #[test]
    fn looking_at_workspaces_from_several_places_at_once_never_fails() {
        let b = Bench::new();
        let (root, p) = (b.dir.join("project"), b.project.clone());
        g(&root, &["init", "-q", "-b", "main"]); g(&root, &["config", "user.name", "t"]); g(&root, &["config", "user.email", "t@example.invalid"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        g(&root, &["add", "-A"]); g(&root, &["commit", "-qm", "x"]);
        let v = b.a.new_workspace(&p, "Tax").unwrap();
        let at = b.a.project_root(v["project_id"].as_str().unwrap()).unwrap();
        std::fs::write(at.join("a.txt"), "two\n").unwrap();
        std::thread::scope(|s| for _ in 0..6 { s.spawn(|| for _ in 0..8 { b.a.workspaces(&p).unwrap(); }); });
        // The owner's own Git may hold the lock for a moment as well.
        let lock = PathBuf::from(g(&at, &["rev-parse", "--absolute-git-dir"])).join("index.lock");
        std::fs::write(&lock, "").unwrap();
        std::thread::scope(|s| { s.spawn(|| { std::thread::sleep(std::time::Duration::from_millis(400)); std::fs::remove_file(&lock).unwrap(); }); b.a.workspaces(&p).unwrap(); });
    }
    #[test]
    fn competing_tasks_get_their_own_folder_and_branch_and_clashes_are_seen_early() {
        let b = Bench::new();
        let (root, p) = (b.dir.join("project"), b.project.clone());
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        assert_eq!(ask(json!({"do":"new_workspace","project_id":p,"task":"Tax"})), Err("WORKSPACE_NEEDS_GIT"));
        g(&root, &["init", "-q", "-b", "main"]); g(&root, &["config", "user.name", "t"]); g(&root, &["config", "user.email", "t@example.invalid"]);
        std::fs::write(root.join("a.txt"), "one\ntwo\nthree\nfour\nfive\nsix\nseven\n").unwrap();
        g(&root, &["add", "-A"]); g(&root, &["commit", "-qm", "x"]);
        let main = g(&root, &["rev-parse", "main"]);
        super::super::store::exec(&b.a.inner.db().unwrap(), "INSERT INTO settings VALUES(?1,'[{\"path\":\"locked\",\"text\":\"Keep\"}]')", &[&format!("rules:{p}")]).unwrap();
        let make = |t: &str| { let v = ask(json!({"do":"new_workspace","project_id":p,"task":t})).unwrap(); let path = b.a.project_root(v["project_id"].as_str().unwrap()).unwrap(); (v, path) };
        let ((one, r1), (two, r2)) = (make("Tax: raise it!"), make("Names"));
        assert_eq!(super::super::rules::of(&b.a.inner.db().unwrap(), one["project_id"].as_str().unwrap()).unwrap().len(), 1, "protected files stay protected");
        assert!(one["branch"].as_str().unwrap().starts_with("dakzo/tax-raise-it-") && r1 != r2);
        let edit = |r: &Path, from: &str, to: &str| { let t = std::fs::read_to_string(r.join("a.txt")).unwrap().replace(from, to); std::fs::write(r.join("a.txt"), t).unwrap() };
        edit(&r1, "one", "ONE"); edit(&r2, "seven", "SEVEN");
        let state = || ask(json!({"do":"workspaces","project_id":p})).unwrap();
        let s = state();
        assert_eq!((s["clashes"].clone(), s["list"][0]["files"].clone(), s["list"][0]["uncommitted"].clone()), (json!([]), json!(["a.txt"]), json!(true)), "different places fit together");
        edit(&r2, "one", "Eins");
        assert_eq!(state()["clashes"], json!([{"a":"Tax: raise it!","b":"Names","files":["a.txt"]}]));
        for (r, t) in [(&r1, "x"), (&r2, "y")] { std::fs::write(r.join("new.txt"), t).unwrap() }
        assert_eq!(state()["clashes"][0]["files"], json!(["a.txt", "new.txt"]));
        // Nothing of this reached the project or its protected branch.
        assert_eq!((g(&root, &["status", "--porcelain"]).as_str(), g(&root, &["rev-parse", "main"])), ("", main.clone()));
        let close = |v: &Value| ask(json!({"do":"close_workspace","id":v["id"]}));
        assert_eq!(close(&one), Err("WORKSPACE_UNCOMMITTED"));
        g(&r1, &["add", "-A"]); g(&r1, &["commit", "-qm", "tax"]);
        close(&one).unwrap();
        assert!(!r1.exists());
        assert!(g(&root, &["show", &format!("{}:a.txt", one["branch"].as_str().unwrap())]).contains("ONE"), "the branch keeps the work");
        assert_eq!(ask(json!({"do":"new_workspace","project_id":two["project_id"],"task":"x"})), Err("WORKSPACE_NESTED"));
        assert_eq!(g(&root, &["rev-parse", "main"]), main);
    }
    #[test]
    fn submodules_come_along_without_a_download_or_the_workspace_is_refused_with_the_reason() {
        let b = super::super::services::Bench::new();
        let root = b.dir.join("project");
        let run = |at: &Path, args: &[&str]| { let o = std::process::Command::new("git").arg("-C").arg(super::super::plain(at)).args(["-c", "user.name=T", "-c", "user.email=t@localhost", "-c", "commit.gpgsign=false", "-c", "protocol.file.allow=always"]).args(args).output().unwrap(); assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).trim().to_owned() };
        let repo = |name: &str, file: &str| { let at = b.dir.join(name); std::fs::create_dir_all(&at).unwrap(); run(&at, &["init", "-qb", "main"]); std::fs::write(at.join(file), "one\n").unwrap(); run(&at, &["add", "."]); run(&at, &["commit", "-qm", "1"]); at };
        let (deep, lib) = (repo("deep", "deep.txt"), repo("lib", "lib.txt"));
        run(&lib, &["submodule", "add", "--quiet", &super::super::plain(&deep), "in/deep"]); run(&lib, &["commit", "-qm", "2"]);
        if !root.join(".git").exists() { run(&root, &["init", "-qb", "main"]) ; }
        run(&root, &["submodule", "add", "--quiet", &super::super::plain(&lib), "vendor/lib"]);
        run(&root, &["add", "-A"]); run(&root, &["commit", "-qm", "with lib"]);
        let new = |t: &str| b.call(json!({"op":"work","request":{"do":"new_workspace","project_id":b.project,"task":t}}));
        // The inner part of the submodule was never downloaded here.
        assert_eq!(new("A"), Err("WORKSPACE_SUBMODULE_MISSING"));
        run(&root, &["submodule", "update", "--quiet", "--init", "--recursive"]);
        let (one, two) = (new("One").unwrap(), new("Two").unwrap());
        let at = |w: &Value| b.a.project_root(w["project_id"].as_str().unwrap()).unwrap();
        let (x, y) = (at(&one), at(&two));
        assert_eq!(std::fs::read_to_string(x.join("vendor/lib/in/deep/deep.txt")).unwrap().trim(), "one");
        assert_eq!(run(&x, &["status", "--porcelain"]), "");
        let list = || b.call(json!({"op":"work","request":{"do":"workspaces","project_id":b.project}})).unwrap();
        assert_eq!(list()["clashes"], json!([]));
        // Changes in it stay in this workspace and are never thrown away.
        for w in [&x, &y] { std::fs::write(w.join("vendor/lib/lib.txt"), w.display().to_string()).unwrap() }
        assert_eq!(std::fs::read_to_string(root.join("vendor/lib/lib.txt")).unwrap().trim(), "one");
        assert_eq!(list()["clashes"][0]["files"], json!(["vendor/lib"]));
        let close = |w: &Value| b.call(json!({"op":"work","request":{"do":"close_workspace","id":w["id"]}}));
        assert_eq!(close(&one), Err("WORKSPACE_UNCOMMITTED"));
        run(&x.join("vendor/lib"), &["commit", "-qam", "mine"]);
        assert_eq!(close(&one), Err("WORKSPACE_UNCOMMITTED"), "the project does not know the commit yet");
        let mine = run(&x.join("vendor/lib"), &["rev-parse", "HEAD"]);
        run(&x, &["commit", "-qam", "newer lib"]);
        close(&one).unwrap();
        assert!(!x.exists() && y.exists());
        assert_eq!(run(&root.join("vendor/lib"), &["rev-parse", one["branch"].as_str().unwrap()]), mine, "its commit is kept under a name");
        run(&y.join("vendor/lib"), &["checkout", "-q", "--", "."]);
        close(&two).unwrap();
        assert_eq!(run(&root.join("vendor/lib"), &["worktree", "list"]).lines().count(), 1);
        assert!(run(&root.join("vendor/lib"), &["branch", "--list", two["branch"].as_str().unwrap()]).is_empty() && run(&root, &["status", "--porcelain"]).is_empty());
    }
}
