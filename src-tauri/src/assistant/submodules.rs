//! Git repositories inside a project (submodules), as far as a commit needs
//! them: which repository a changed file belongs to, and which version of an
//! inner repository the outer one names.
use super::files;
use std::path::{Path, PathBuf};

/// One repository with its share of the files; `at` is empty for the project.
pub(super) struct Unit { pub at: String, pub root: PathBuf, pub files: Vec<String>, pub inner: Vec<String> }
impl Unit {
    pub(super) fn path(&self, file: &str) -> String { if self.at.is_empty() { file.into() } else { format!("{}/{file}", self.at) } }
}
fn git(root: &Path, args: &[&str]) -> Result<String, String> { let o = files::git(root, args, false, &|| false)?; if o.ok { Ok(o.text) } else { Err(o.text) } }
/// The inner repositories a list of files or a tree names, with their commit.
fn named(list: &str, place: usize) -> Vec<(String, String)> { list.split('\0').filter_map(|l| { let (about, path) = l.split_once('\t')?; let w: Vec<&str> = about.split(' ').collect(); (w[0] == "160000").then(|| (path.to_owned(), w.get(place).copied().unwrap_or("").to_owned())) }).collect() }
/// Inner repositories come before the one they are in.
pub(super) fn split(root: &Path, paths: &[String]) -> Result<Vec<Unit>, String> {
    fn walk(root: PathBuf, at: String, paths: Vec<String>, out: &mut Vec<Unit>) -> Result<(), String> {
        let links = named(&git(&root, &["ls-files", "--stage", "-z"])?, 1);
        let mut me = Unit { at, root, files: vec![], inner: vec![] };
        let mut below: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for p in paths {
            match links.iter().find(|(l, _)| p.starts_with(&format!("{l}/"))) {
                Some((l, _)) => below.entry(l.clone()).or_default().push(p[l.len() + 1..].to_owned()),
                None => {
                    // A repository Git was never told about is not touched.
                    if p.match_indices('/').any(|(i, _)| me.root.join(&p[..i]).join(".git").exists()) { return Err(format!("{} lies in a separate Git repository that is not registered as a submodule. Nothing was committed.", me.path(&p))) }
                    me.files.push(p);
                }
            }
        }
        for (l, files) in below {
            let inner = me.root.join(&l);
            if !inner.join(".git").exists() || me.at.matches('/').count() > 20 { return Err(format!("The submodule {} is not on this computer, so nothing can be committed in it.", me.path(&l))) }
            walk(inner, me.path(&l), files, out)?;
            me.inner.push(l);
        }
        out.push(me);
        Ok(())
    }
    let mut out = Vec::new();
    walk(root.into(), String::new(), paths.to_vec(), &mut out)?;
    Ok(out)
}
/// The commit the outer repository names for an inner one.
pub(super) fn wanted(root: &Path, inner: &str) -> Result<String, String> { Ok(named(&git(root, &["ls-tree", "-z", "HEAD", "--", inner])?, 2).pop().map(|x| x.1).unwrap_or_default()) }
/// Inner repositories whose named commit no server has yet, as far as is
/// known here. One that is not on this computer cannot have a new commit.
pub(super) fn unsent(root: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for (path, commit) in named(&git(root, &["ls-tree", "-r", "-z", "HEAD"])?, 2) {
        let inner = root.join(&path);
        if !inner.join(".git").exists() || !files::git(&inner, &["cat-file", "-e", &format!("{commit}^{{commit}}")], false, &|| false)?.ok { continue }
        if git(&inner, &["for-each-ref", "--count=1", "--contains", &commit, "refs/remotes", "refs/tags"])?.is_empty() { out.push(path) }
    }
    Ok(out)
}
/// A branch name nobody uses in this repository.
pub(super) fn free(root: &Path, name: &str) -> Result<String, String> {
    for n in 1..50 { let b = if n == 1 { name.to_owned() } else { format!("{name}-{n}") }; if !files::git(root, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{b}")], false, &|| false)?.ok { return Ok(b) } }
    Err("There are too many branches of this name.".into())
}
