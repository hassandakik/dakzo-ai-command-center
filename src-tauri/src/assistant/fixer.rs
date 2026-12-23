//! After a scheduled check, small verified defects are mended and larger ones
//! proposed. "Small" is a short fixed list: links between documents that lead
//! nowhere although the file exists elsewhere, and an interface reference that
//! no longer matches the code. They are written only under a standing
//! permission for exactly those files, checked again, and undone if the defect
//! is still there. Everything else, and everything without a permission, waits
//! for the owner.
use super::{checks::Fetch, docs, files, proposals, standing, store::{self, R}, work, Assistant};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, PartialEq)]
pub(super) struct Broken { pub path: String, pub line: usize, pub to: String, pub right: Option<String> }

pub(super) fn place(from: &str, link: &str) -> Option<String> {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for p in link.split('/') { match p { "" | "." => {} ".." => { parts.pop()?; } p => parts.push(p) } }
    Some(parts.join("/"))
}
pub(super) fn relative(from: &str, to: &str) -> String {
    let (mut a, mut b): (Vec<&str>, Vec<&str>) = (from.split('/').collect(), to.split('/').collect());
    a.pop();
    while a.first().is_some() && a.first() == b.first() && b.len() > 1 { a.remove(0); b.remove(0); }
    format!("{}{}", "../".repeat(a.len()), b.join("/"))
}
/// Links in Markdown files that lead to no file of the project.
pub(super) fn broken(root: &Path, stop: &dyn Fn() -> bool) -> R<Vec<Broken>> {
    let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut all = std::collections::BTreeSet::new();
    let cut = files::walk(root, stop, &mut |path, _, _| { names.entry(path.rsplit('/').next().unwrap_or("").to_owned()).or_default().push(path.to_owned()); all.insert(path.to_owned()); all.len() < 50_000 })?;
    let mut out = Vec::new();
    if cut { return Ok(out) }
    files::each_text(root, stop, &mut |path, text| {
        if !path.to_ascii_lowercase().ends_with(".md") || out.len() >= 50 { return }
        let mut code = false;
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("```") { code = !code }
            if code { continue }
            for part in line.split("](").skip(1) {
                let Some(link) = part.split(')').next() else { continue };
                let file = link.split('#').next().unwrap_or("");
                // Only plain links to files; spaces, titles and codes are left alone.
                if file.is_empty() || file.contains([':', ' ', '%', '<', '?']) || file.starts_with('/') || file.ends_with('/') || !file.rsplit('/').next().unwrap_or("").contains('.') { continue }
                let Some(at) = place(path, file) else { continue };
                if all.contains(&at) || root.join(&at).exists() { continue }
                let same = names.get(at.rsplit('/').next().unwrap_or("")).filter(|v| v.len() == 1).map(|v| relative(path, &v[0]));
                out.push(Broken { path: path.into(), line: n + 1, to: file.into(), right: same });
            }
        }
    })?;
    Ok(out)
}

struct Fix { title: String, why: Value, changes: Vec<proposals::Change> }
fn links(root: &Path, stop: &dyn Fn() -> bool) -> R<Vec<Fix>> {
    let mut by: BTreeMap<String, Vec<Broken>> = BTreeMap::new();
    for b in broken(root, stop)?.into_iter().filter(|b| b.right.is_some()) { by.entry(b.path.clone()).or_default().push(b) }
    by.into_iter().map(|(path, all)| {
        // Only the lines that were found; everything else keeps every byte.
        let mut lines: Vec<String> = files::read_text(root, &path)?.split('\n').map(str::to_owned).collect();
        for b in &all { let right = b.right.as_deref().unwrap_or(""); if let Some(l) = lines.get_mut(b.line - 1) { for end in [")", "#"] { *l = l.replace(&format!("]({}{end}", b.to), &format!("]({right}{end}")); } } }
        let text = lines.join("\n");
        Ok(Fix { title: format!("Repair links in {path}"), why: all.iter().map(|b| json!({"fact":"fix_link","value":format!("{}: {} → {}", b.line, b.to, b.right.as_deref().unwrap_or(""))})).collect(), changes: vec![(path, Some(text))] })
    }).collect()
}
impl Assistant {
    pub(super) fn mending(&self, project: &str) -> R<Value> { let d = work::data(&*self.inner.db()?, project, "mending")?; Ok(json!({"on":d["on"] == true,"last":d["last"]})) }
    pub(super) fn save_mending(&self, project: &str, on: bool) -> R<Value> {
        let mut d = self.mending(project)?;
        d["on"] = on.into();
        work::put(&*self.inner.db()?, project, "mending", &d)?;
        self.mending(project)
    }
    /// Whether the owner already said no to exactly this change.
    fn refused(&self, project: &str, fix: &Fix) -> R<bool> {
        let shas: Vec<Value> = fix.changes.iter().map(|c| json!(c.1.as_ref().map(|t| files::sha(t.as_bytes())))).collect();
        Ok(store::rows(&*self.inner.db()?, "SELECT data FROM records WHERE project_id=?1 AND kind='proposal' AND name=?2 AND state IN('rejected','undone') ORDER BY updated_ms DESC LIMIT 20", &[&project, &fix.title])?.iter().any(|r| r["data"].as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()).is_some_and(|d| d["changes"].as_array().is_some_and(|c| c.iter().map(|c| c["after"].clone()).eq(shas.iter().cloned())))))
    }
    /// Mends what is small and allowed, proposes the rest.
    pub(super) fn mend(&self, project: &str, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        let stop = || (self.inner.fence)().is_err();
        let adapters = super::stacks::all(&*self.inner.db()?)?;
        let mut small = links(&root, &stop)?;
        if let Some((path, text)) = docs::refreshed(&root, &adapters, &stop)? { small.push(Fix { title: format!("Bring {path} up to date"), why: json!([{"fact":"fix_docs","value":""}]), changes: vec![(path, Some(text))] }) }
        let (mut fixed, mut proposed, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        for f in small {
            if self.refused(project, &f)? { continue }
            let paths: Vec<String> = f.changes.iter().map(|c| c.0.clone()).collect();
            let diff: String = f.changes.iter().map(|(p, t)| files::diff(&files::read_text(&root, p).unwrap_or_default(), t.as_deref().unwrap_or(""))).collect();
            let id = match proposals::propose(&self.inner, project, "fix", &f.title, &f.why, f.changes) { Ok(id) => id, Err(code) => { failed.push(format!("{}: {code}", f.title)); continue } };
            let Some(grant) = standing::cover(&self.inner, project, None, "edit", &paths, &diff, None)? else { proposed.push(f.title); continue };
            proposals::apply(&self.inner, &id, &format!("standing:{grant}"))?;
            // Only what is really gone counts as mended.
            let again = links(&root, &stop)?.iter().any(|x| x.title == f.title) || f.title.starts_with("Bring") && docs::outdated(&root, &adapters, &stop)?.is_some();
            if again { self.undo_proposal(&id)?; failed.push(f.title) } else { fixed.push(f.title) }
        }
        // Known weaknesses are never small: the repair is prepared, not made.
        if work::data(&*self.inner.db()?, project, "updates")?["online"] == true {
            for w in self.check_state(project)?["findings"].as_array().into_iter().flatten().filter(|w| w["kind"] == "vulnerable" && w["certainty"] == "confirmed" && w["direct"] == true).take(5) {
                let (Some((name, now)), Some(to)) = (w["path"].as_str().and_then(|p| p.rsplit_once(' ')), w["fixed"].as_str()) else { continue };
                let title = format!("Update {name} to {to}");
                if !store::rows(&*self.inner.db()?, "SELECT id FROM records WHERE project_id=?1 AND kind='proposal' AND name=?2 AND state IN('open','rejected')", &[&project, &title])?.is_empty() { continue }
                match self.repair(project, w["ecosystem"].as_str().unwrap_or("npm"), name, now, to, fetch) { Ok(_) => proposed.push(title), Err(code) => failed.push(format!("{title}: {code}")) }
            }
        }
        let result = json!({"fixed":fixed,"proposed":proposed,"failed":failed,"ms":store::now_ms()});
        let db = self.inner.db()?;
        let mut d = work::data(&db, project, "mending")?;
        if d.is_null() { d = json!({"on":false}) }
        let before = d["last"]["proposed"].clone();
        d["last"] = result.clone();
        work::put(&db, project, "mending", &d)?;
        if !fixed.is_empty() { store::notify(&db, "info", "Small problems were fixed", &fixed.join(", "), None)? }
        if !proposed.is_empty() && before != json!(proposed) { store::notify(&db, "approval", "Fixes wait for your approval", &proposed.join(", "), None)? }
        drop(db);
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn links_are_followed_from_where_they_stand() {
        assert_eq!((place("docs/a.md", "../src/b.js"), place("a.md", "../x")), (Some("src/b.js".into()), None));
        for (from, to, want) in [("docs/a.md", "docs/b.md", "b.md"), ("docs/a.md", "src/x/b.md", "../src/x/b.md"), ("a.md", "docs/b.md", "docs/b.md"), ("docs/deep/a.md", "docs/b.md", "../b.md")] { assert_eq!(relative(from, to), want); assert_eq!(place(from, want).as_deref(), Some(to)) }
    }
    #[test]
    fn a_small_defect_is_fixed_within_the_permission_and_a_large_one_only_proposed() {
        let b = Bench::new();
        let root = b.dir.join("project");
        std::fs::create_dir_all(root.join("docs/guide")).unwrap();
        let put = |p: &str, t: &str| std::fs::write(root.join(p), t).unwrap();
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        put("docs/guide/setup.md", "# Setup\n");
        let bad = "See [setup](setup.md#top), [web](https://example.com/x.md) and [lost](gone.md).\n```\n[code](setup.md)\n```\n";
        put("docs/index.md", bad);
        put("README.md", "[setup](setup.md)\n");
        put("package.json", "{\n  \"dependencies\": {\n    \"list\": \"^1.0.0\"\n  }\n}\n");
        put("package-lock.json", "{\n  \"name\": \"shop\",\n  \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {\n    \"\": {\n      \"dependencies\": {\n        \"list\": \"^1.0.0\"\n      }\n    },\n    \"node_modules/list\": {\n      \"version\": \"1.0.0\",\n      \"resolved\": \"https://registry.npmjs.org/list/-/list-1.0.0.tgz\",\n      \"integrity\": \"sha512-a\"\n    }\n  }\n}\n");
        let fetch = |url: &str, body: Option<&Value>| Ok((200, match body {
            Some(q) => json!({"results":q["queries"].as_array().unwrap().iter().map(|q| if q["version"] == "1.0.0" { json!({"vulns":[{"id":"G-1"}]}) } else { json!({}) }).collect::<Vec<_>>()}),
            None if url.contains("vulns") => json!({"id":"G-1","database_specific":{"severity":"HIGH"},"affected":[{"package":{"name":"list"},"ranges":[{"type":"SEMVER","events":[{"introduced":"0"},{"fixed":"1.4.0"}]}]}]}),
            None => { let v = json!({"dependencies":{},"dist":{"tarball":"https://registry.npmjs.org/x.tgz","integrity":"sha512-n"}}); json!({"versions":{"1.0.0":v,"1.4.0":v}}) }
        }));
        b.call(json!({"op":"save_check","id":b.project,"every":1440,"online":true,"max_lines":800})).unwrap();
        b.a.look_for_updates(&b.project, &fetch).unwrap();
        // Off: a check changes and proposes nothing.
        b.a.check(&b.project, true, &fetch).unwrap();
        assert_eq!((read("docs/index.md").as_str(), b.a.proposals(&b.project).unwrap()), (bad, json!([])));
        b.a.grant_standing(&b.project, "edit", &["docs/".into()], "", 20, 5, 3).unwrap();
        b.a.save_mending(&b.project, true).unwrap();
        b.a.check(&b.project, true, &fetch).unwrap();
        let last = b.a.mending(&b.project).unwrap()["last"].clone();
        assert_eq!((last["fixed"].clone(), last["proposed"].clone()), (json!(["Repair links in docs/index.md"]), json!(["Repair links in README.md", "Update list to 1.4.0"])), "{last}");
        assert_eq!(read("docs/index.md"), bad.replacen("(setup.md#top)", "(guide/setup.md#top)", 1), "nothing else in the file changes");
        assert_eq!((read("README.md").as_str(), read("package.json").contains("1.4.0")), ("[setup](setup.md)\n", false));
        // What the owner refuses is not proposed again.
        for p in b.a.proposals(&b.project).unwrap().as_array().unwrap().iter().filter(|p| p["state"] == "open") { b.a.decide_proposal(p["id"].as_str().unwrap(), false, false).unwrap(); }
        b.a.check(&b.project, true, &fetch).unwrap();
        assert!(!b.a.proposals(&b.project).unwrap().as_array().unwrap().iter().any(|p| p["state"] == "open"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.mend(&b.project, &fetch).is_err());
    }
}
