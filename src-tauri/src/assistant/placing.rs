//! Which folder a roadmap step works in. A changing step gets a workspace of
//! its own if the owner switched that on; a step that builds on it goes on in
//! the same folder. Steps that build on several are given one joined folder,
//! made only from committed work that fits together.
use super::{files, store::{self, R}, work, Assistant};
use rusqlite::Connection;
use std::path::PathBuf;

#[derive(Debug, PartialEq)]
pub(super) enum Aim { There(Option<String>), New, Join(Vec<String>) }

struct Open { project: String, branch: String, root: PathBuf }
fn open(db: &Connection, parent: &str) -> R<Vec<Open>> {
    Ok(store::rows(db, "SELECT json_extract(data,'$.project_id') AS project,json_extract(data,'$.branch') AS branch,json_extract(data,'$.path') AS path FROM records WHERE kind='workspace' AND state='open' AND project_id=?1", &[&parent])?.iter().map(|r| {
        let t = |k: &str| r[k].as_str().unwrap_or("").to_owned();
        Open { project: t("project"), branch: t("branch"), root: PathBuf::from(t("path")) }
    }).collect())
}
/// Branch of an open workspace, to show where a step worked.
pub(super) fn branch(db: &Connection, project: &str) -> Option<String> { store::rows(db, "SELECT json_extract(data,'$.branch') AS b FROM records WHERE kind='workspace' AND state='open' AND json_extract(data,'$.project_id')=?1", &[&project]).ok()?.pop()?["b"].as_str().map(str::to_owned) }
/// `own` is where an earlier attempt of the step worked, `before` where the
/// steps it builds on worked. A closed workspace no longer counts.
pub(super) fn aim(db: &Connection, parent: Option<&str>, changes: bool, own: Option<&String>, before: &[&String]) -> R<Aim> {
    let Some(p) = parent else { return Ok(Aim::There(None)) };
    let there = open(db, p)?;
    if let Some(o) = own.filter(|o| there.iter().any(|t| t.project == **o)) { return Ok(Aim::There(Some(o.clone()))) }
    let mut from: Vec<String> = Vec::new();
    for b in before { if there.iter().any(|t| t.project == **b) && !from.contains(b) { from.push((*b).clone()) } }
    Ok(match from.len() {
        0 if changes && work::data(db, p, "workspaces")?["auto"] == true => Aim::New,
        0 => Aim::There(parent.map(str::to_owned)),
        1 => Aim::There(from.pop()),
        _ => Aim::Join(from),
    })
}
impl Assistant {
    /// Makes the folder if there is none yet; returns the project to work in.
    pub(super) fn place(&self, parent: Option<&str>, aim: Aim, title: &str) -> R<Option<String>> {
        let (parent, from) = match (aim, parent) { (Aim::There(p), _) => return Ok(p), (_, None) => return Ok(None), (Aim::New, Some(p)) => (p, vec![]), (Aim::Join(f), Some(p)) => (p, f) };
        let git = |root: &PathBuf, args: &[&str]| files::git(root, args, false, &|| false);
        let mut parts: Vec<Open> = open(&*self.inner.db()?, parent)?.into_iter().filter(|o| from.contains(&o.project)).collect();
        for p in &parts { let o = git(&p.root, &["status", "--porcelain"])?; if !o.ok { return Err("WORKSPACE_GIT_FAILED") } if !o.text.is_empty() { return Err("WORKSPACE_JOIN_OPEN") } }
        // Work that is already contained in another part needs no joining.
        let mut n = 0;
        while n < parts.len() {
            let inside = parts.iter().enumerate().any(|(m, o)| m != n && git(&o.root, &["merge-base", "--is-ancestor", &parts[n].branch, &o.branch]).is_ok_and(|g| g.ok));
            if inside { parts.remove(n); } else { n += 1 }
        }
        if parts.len() == 1 { return Ok(parts.pop().map(|p| p.project)) }
        let made = self.new_workspace(parent, title)?;
        let project = made["project_id"].as_str().unwrap_or("").to_owned();
        let root = self.project_root(&project)?;
        for p in &parts {
            if git(&root, &["merge", "--quiet", "--no-edit", "--no-verify", &p.branch])?.ok { continue }
            let _ = git(&root, &["merge", "--abort"]);
            self.close_workspace(made["id"].as_str().unwrap_or(""))?;
            return Err("WORKSPACE_JOIN_CLASH");
        }
        Ok(Some(project))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn g(root: &std::path::Path, args: &[&str]) -> String { let o = std::process::Command::new("git").current_dir(root).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).output().unwrap(); assert!(o.status.success(), "{args:?} {}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).trim().to_owned() }
    #[test]
    fn a_step_goes_on_where_its_steps_worked_and_joins_only_committed_fitting_work() {
        let b = Bench::new();
        let (root, p) = (b.dir.join("project"), b.project.clone());
        g(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a.txt"), "base\n").unwrap();
        g(&root, &["add", "-A"]); g(&root, &["commit", "-qm", "x"]);
        let head = g(&root, &["rev-parse", "HEAD"]);
        let find = |changes: bool, own: Option<&String>, before: &[&String]| aim(&b.a.inner.db().unwrap(), Some(&p), changes, own, before).unwrap();
        let there = |x: &str| Aim::There(Some(x.to_owned()));
        assert_eq!(find(true, None, &[]), there(&p), "nothing changes until the owner switches it on");
        b.a.auto_workspaces(&p, true).unwrap();
        assert_eq!((find(true, None, &[]), find(false, None, &[])), (Aim::New, there(&p)));
        let new = |t: &str| b.a.place(Some(&p), Aim::New, t).unwrap().unwrap();
        let (one, two) = (new("one"), new("two"));
        assert_eq!((find(false, None, &[&one, &one]), find(true, Some(&two), &[&one])), (there(&one), there(&two)));
        let at = |x: &str| b.a.project_root(x).unwrap();
        std::fs::write(at(&one).join("one.txt"), "1\n").unwrap();
        let both = || find(true, None, &[&one, &two]);
        assert_eq!(b.a.place(Some(&p), both(), "three"), Err("WORKSPACE_JOIN_OPEN"));
        let commit = |x: &str| { g(&at(x), &["add", "-A"]); g(&at(x), &["commit", "-qm", "w"]) };
        commit(&one);
        std::fs::write(at(&two).join("two.txt"), "2\n").unwrap(); commit(&two);
        let three = b.a.place(Some(&p), both(), "three").unwrap().unwrap();
        assert!(three != one && three != two && ["a.txt", "one.txt", "two.txt"].iter().all(|f| at(&three).join(f).exists()));
        // What is already inside is not joined once more.
        assert_eq!(b.a.place(Some(&p), find(true, None, &[&three, &one]), "four").unwrap(), Some(three));
        for (x, t) in [(&one, "left\n"), (&two, "right\n")] { std::fs::write(at(x).join("a.txt"), t).unwrap(); commit(x); }
        let count = || b.a.workspaces(&p).unwrap()["list"].as_array().unwrap().len();
        let before = count();
        assert_eq!((b.a.place(Some(&p), both(), "five"), count()), (Err("WORKSPACE_JOIN_CLASH"), before), "nothing half joined stays");
        assert_eq!((g(&root, &["rev-parse", "main"]), g(&root, &["status", "--porcelain"])), (head, String::new()));
    }
}
