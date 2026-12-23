//! After a scheduled check, small verified defects are mended and larger ones
//! proposed. "Small" is a short fixed list: links between documents that lead
//! nowhere although the file exists elsewhere, links to a heading that is
//! spelled a little differently, commands in documents that name a script the
//! project does not have but almost has, an interface reference that no longer
//! matches the code, folders of downloaded or built files that Git does not
//! ignore, and files a sudden end of DAKZO left behind. They are written only under a standing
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
                if all.contains(&at) || files::inside(root, &at).is_none_or(|f| f.exists()) { continue }
                let same = names.get(at.rsplit('/').next().unwrap_or("")).filter(|v| v.len() == 1).map(|v| relative(path, &v[0]));
                out.push(Broken { path: path.into(), line: n + 1, to: file.into(), right: same });
            }
        }
    })?;
    Ok(out)
}

/// The names Git platforms give to headings, and the ones written by hand.
fn anchors(text: &str) -> Vec<String> {
    let (mut out, mut code, mut count) = (Vec::new(), false, BTreeMap::<String, usize>::new());
    for l in text.lines() {
        if l.trim_start().starts_with("```") { code = !code }
        if code { continue }
        for key in ["id=\"", "name=\""] { for p in l.split(key).skip(1) { if let Some(n) = p.split('"').next() { out.push(n.to_owned()) } } }
        let head = l.trim_start_matches('#');
        if head.len() == l.len() || !head.starts_with(' ') { continue }
        // Of a link in a heading only its words count.
        let mut words = String::new();
        let mut rest = head.trim();
        while let Some(i) = rest.find("](") { words.push_str(&rest[..i]); rest = rest[i..].split_once(')').map_or("", |x| x.1); }
        words.push_str(rest);
        let slug: String = words.to_lowercase().chars().filter_map(|c| if c == ' ' || c == '-' { Some('-') } else if c.is_alphanumeric() || c == '_' { Some(c) } else { None }).collect();
        let n = count.entry(slug.clone()).or_default();
        out.push(if *n == 0 { slug } else { format!("{slug}-{n}") });
        *n += 1;
    }
    out
}
fn bare(t: &str) -> String { t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() }
/// How many letters differ, counting two that changed places as one.
fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut t = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() { for j in 0..=b.len() {
        t[i][j] = if i == 0 { j } else if j == 0 { i } else {
            let mut n = (t[i - 1][j] + 1).min(t[i][j - 1] + 1).min(t[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] { n = n.min(t[i - 2][j - 2] + 1) }
            n
        };
    } }
    t[a.len()][b.len()]
}
struct Fix { title: String, why: Value, changes: Vec<proposals::Change> }
/// What is wrong in the documents: at most one repair for each file.
fn documents(root: &Path, stop: &dyn Fn() -> bool) -> R<Vec<Fix>> {
    let mut by: BTreeMap<String, Vec<Broken>> = BTreeMap::new();
    for b in broken(root, stop)?.into_iter().filter(|b| b.right.is_some()) { by.entry(b.path.clone()).or_default().push(b) }
    let (mut texts, mut scripts) = (BTreeMap::<String, String>::new(), std::collections::BTreeSet::<String>::new());
    files::each_text(root, stop, &mut |path, text| {
        if path.to_ascii_lowercase().ends_with(".md") && texts.len() < 500 { texts.insert(path.into(), text.into()); }
        if path.rsplit('/').next() == Some("package.json") { if let Some(all) = serde_json::from_str::<Value>(text).ok().and_then(|v| v["scripts"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>())) { scripts.extend(all) } }
    })?;
    let heads: BTreeMap<&str, Vec<String>> = texts.iter().map(|(p, t)| (p.as_str(), anchors(t))).collect();
    let mut out = Vec::new();
    for (path, text) in &texts {
        let links = by.remove(path).unwrap_or_default();
        // Only the lines that were found; everything else keeps every byte.
        let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let (mut why, mut command_only) = (Vec::new(), true);
        for b in &links {
            let right = b.right.as_deref().unwrap_or("");
            if let Some(l) = lines.get_mut(b.line - 1) { for end in [")", "#"] { *l = l.replace(&format!("]({}{end}", b.to), &format!("]({right}{end}")); } }
            why.push(json!({"fact":"fix_link","value":format!("{}: {} → {right}", b.line, b.to)}));
            command_only = false;
        }
        let mut code = false;
        for (n, line) in lines.iter_mut().enumerate() {
            if line.trim_start().starts_with("```") { code = !code }
            if !code {
                let found: Vec<(String, String)> = line.split("](").skip(1).filter_map(|p| p.split(')').next()).filter_map(|link| {
                    let (file, mark) = link.split_once('#')?;
                    if mark.is_empty() || mark.contains([' ', '%', '"']) || file.contains(':') || file.starts_with('/') { return None }
                    let known = heads.get(if file.is_empty() { path.clone() } else { place(path, file)? }.as_str())?;
                    if known.iter().any(|k| k == mark) || bare(mark).is_empty() { return None }
                    let near: Vec<&String> = known.iter().filter(|k| bare(k) == bare(mark)).collect();
                    (near.len() == 1).then(|| (format!("]({link})"), format!("]({file}#{})", near[0])))
                }).collect();
                for (old, new) in found { *line = line.replace(&old, &new); command_only = false; why.push(json!({"fact":"fix_link","value":format!("{}: {} → {}", n + 1, &old[2..old.len() - 1], &new[2..new.len() - 1])})) }
            }
            if scripts.is_empty() { continue }
            let named: Vec<String> = line.split("npm run ").skip(1).map(|p| p.chars().take_while(|c| c.is_ascii_alphanumeric() || ":_-.".contains(*c)).collect::<String>().trim_end_matches(['.', ':']).to_owned()).filter(|n| n.len() > 3 && !scripts.contains(n)).collect();
            for wrong in named {
                let near: Vec<&String> = scripts.iter().filter(|s| s.len() > 3 && apart(s, &wrong) <= if wrong.len() > 7 { 2 } else { 1 }).collect();
                let [right] = near[..] else { continue };
                // A longer name that begins the same is another script.
                let mut new = String::new();
                let mut rest = line.as_str();
                let old = format!("npm run {wrong}");
                while let Some(i) = rest.find(&old) { let end = i + old.len(); let more = rest[end..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-') || rest[end..].starts_with(':') && rest[end + 1..].starts_with(|c: char| c.is_ascii_alphanumeric()); new.push_str(&rest[..i]); if more { new.push_str(&old) } else { new.push_str(&format!("npm run {right}")) } rest = &rest[end..]; }
                new.push_str(rest);
                if new != *line { *line = new; why.push(json!({"fact":"fix_command","value":format!("{}: {wrong} → {right}", n + 1)})) }
            }
        }
        if why.is_empty() { continue }
        out.push(Fix { title: format!("{} {path}", if command_only { "Correct commands in" } else { "Repair links in" }), why: why.into(), changes: vec![(path.clone(), Some(lines.join("\n")))] });
    }
    Ok(out)
}
/// Folders that tools fill by themselves and that Git would take along.
fn unignored(root: &Path, stop: &dyn Fn() -> bool) -> R<Option<Fix>> {
    if !root.join(".git").exists() { return Ok(None) }
    let mut homes: Vec<(String, &str)> = Vec::new();
    files::walk(root, stop, &mut |path, _, _| {
        let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (d, n));
        for folder in match name { "package.json" => &["node_modules"][..], "Cargo.toml" => &["target"], "requirements.txt" | "pyproject.toml" => &[".venv", "venv", "__pycache__"], _ => &[] } { let at = if dir.is_empty() { (*folder).to_owned() } else { format!("{dir}/{folder}") }; if root.join(&at).is_dir() && !homes.iter().any(|h| h.0 == at) { homes.push((at, folder)) } }
        homes.len() < 50
    })?;
    let mut add: Vec<&str> = Vec::new();
    for (at, folder) in &homes {
        if add.contains(folder) { continue }
        let ignored = files::git(root, &["check-ignore", "-q", "--", &format!("{at}/x")], false, stop)?.ok;
        // What is in Git already was put there on purpose.
        let kept = files::git(root, &["ls-files", "--", &format!(":(top,literal){at}")], false, stop)?;
        if !ignored && kept.ok && kept.text.is_empty() { add.push(folder) }
    }
    if add.is_empty() { return Ok(None) }
    let old = if root.join(".gitignore").exists() { files::read_text(root, ".gitignore")? } else { String::new() };
    let text = format!("{old}{}{}\n", if old.is_empty() || old.ends_with('\n') { "" } else { "\n" }, add.iter().map(|a| format!("{a}/")).collect::<Vec<_>>().join("\n"));
    Ok(Some(Fix { title: "Keep downloaded and built files out of Git".into(), why: add.iter().map(|a| json!({"fact":"fix_ignore","value":format!("{a}/")})).collect(), changes: vec![(".gitignore".into(), Some(text))] }))
}
/// The name of a file DAKZO writes before it takes the place of another.
pub(super) fn leftover(name: &str) -> bool { name.strip_prefix(".dakzo-").and_then(|n| n.strip_suffix(".tmp")).is_some_and(|n| uuid::Uuid::parse_str(n).is_ok()) }
/// Half-written files of DAKZO's own from before a sudden end. Their name
/// belongs to DAKZO alone, and the file they were meant for is untouched.
fn leftovers(root: &Path, stop: &dyn Fn() -> bool) -> R<Option<Fix>> {
    let mut all = Vec::new();
    files::walk_with(root, stop, &mut |path, _, meta| {
        let name = path.rsplit('/').next().unwrap_or("");
        if leftover(name) && meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|t| t.as_secs() > 3600) && files::read_text(root, path).is_ok() { all.push(path.to_owned()) }
        all.len() < 50
    })?;
    if all.is_empty() { return Ok(None) }
    Ok(Some(Fix { title: "Remove half-written files of DAKZO".into(), why: all.iter().map(|p| json!({"fact":"fix_leftover","value":p})).collect(), changes: all.into_iter().map(|p| (p, None)).collect() }))
}
/// Everything small that is wrong now.
fn small(root: &Path, adapters: &[super::stacks::Stack], stop: &dyn Fn() -> bool) -> R<Vec<Fix>> {
    let mut all = documents(root, stop)?;
    all.extend(unignored(root, stop)?);
    all.extend(leftovers(root, stop)?);
    if let Some((path, text)) = docs::refreshed(root, adapters, stop)? { all.push(Fix { title: format!("Bring {path} up to date"), why: json!([{"fact":"fix_docs","value":""}]), changes: vec![(path, Some(text))] }) }
    Ok(all)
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
        let (mut fixed, mut proposed, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        for f in small(&root, &adapters, &stop)? {
            if self.refused(project, &f)? { continue }
            let paths: Vec<String> = f.changes.iter().map(|c| c.0.clone()).collect();
            let diff: String = f.changes.iter().map(|(p, t)| files::diff(&files::read_text(&root, p).unwrap_or_default(), t.as_deref().unwrap_or(""))).collect();
            let id = match proposals::propose(&self.inner, project, "fix", &f.title, &f.why, f.changes) { Ok(id) => id, Err(code) => { failed.push(format!("{}: {code}", f.title)); continue } };
            let Some(grant) = standing::cover(&self.inner, project, None, "edit", &paths, &diff, None)? else { proposed.push(f.title); continue };
            proposals::apply(&self.inner, &id, &format!("standing:{grant}"))?;
            // Only what is really gone counts as mended.
            let again = small(&root, &adapters, &stop)?.iter().any(|x| x.title == f.title);
            if again { self.undo_proposal(&id)?; failed.push(f.title) } else { fixed.push(f.title) }
        }
        // Known weaknesses are never small: the repair is prepared, not made.
        if work::data(&*self.inner.db()?, project, "updates")?["online"] == true {
            for w in self.check_state(project)?["findings"].as_array().into_iter().flatten().filter(|w| w["kind"] == "vulnerable" && w["certainty"] == "confirmed").take(8) {
                let (Some((name, now)), Some(to)) = (w["path"].as_str().and_then(|p| p.rsplit_once(' ')), w["fixed"].as_str()) else { continue };
                let title = format!("Update {name} to {to}");
                // A package that came along may be repaired under another name.
                let within = format!("{{\"fact\":\"update_within\",\"value\":\"{name} {now}\"}}");
                let there = store::rows(&*self.inner.db()?, "SELECT id,state,data FROM records WHERE project_id=?1 AND kind='proposal' AND (name=?2 OR instr(data,?3)>0) AND state IN('open','rejected')", &[&project, &title, &within])?;
                // One that another change overtook is prepared again for the files as they are now.
                let (old, valid): (Vec<Value>, Vec<Value>) = there.into_iter().partition(|r| r["state"] == "open" && r["data"].as_str().and_then(|d| serde_json::from_str::<Value>(d).ok()).is_some_and(|d| proposals::stale(&root, &d)));
                if !valid.is_empty() { continue }
                match self.repair(project, w["ecosystem"].as_str().unwrap_or("npm"), name, now, to, fetch) { Ok(v) => {
                    for o in &old { store::exec(&*self.inner.db()?, "UPDATE records SET state='replaced',updated_ms=?2 WHERE id=?1 AND state='open'", &[&o["id"].as_str(), &store::now_ms()])?; }
                    proposed.push(store::row(&*self.inner.db()?, "SELECT name FROM records WHERE id=?1", &[&v["id"].as_str()])?["name"].as_str().unwrap_or(&title).to_owned())
                }
                // Another repair already took this version away.
                Err("NOT_FOUND") => {}
                Err(code) => failed.push(format!("{title}: {code}")) }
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
    #[test]
    fn headings_commands_ignored_folders_and_leftovers_are_mended_only_where_allowed() {
        assert_eq!(anchors("# The *first* Step!\n## [Set up](x.md) now\n# A\n# A\n```\n# no\n```\n<a name=\"Mine\">"), ["the-first-step", "set-up-now", "a", "a-1", "Mine"]);
        assert_eq!((apart("biuld", "build"), apart("test", "tests"), apart("lint", "dev")), (1, 1, 4));
        let b = Bench::new();
        let root = b.dir.join("project");
        for d in ["docs", "node_modules/list", "src"] { std::fs::create_dir_all(root.join(d)).unwrap() }
        let put = |p: &str, t: &str| std::fs::write(root.join(p), t).unwrap();
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let git = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&root).args(args).output().unwrap().status.success());
        if !root.join(".git").exists() { git(&["init", "-q"]) }
        put("node_modules/list/index.js", "1\n");
        put("package.json", "{\"scripts\":{\"build\":\"x\",\"build:all\":\"y\",\"lint\":\"z\"}}\n");
        let guide = "# Guide\n\n[up](#getting_Started) [far](setup.md#install) [same](#guide) [lost](#nothing)\n\n## Getting started\n\n```\nnpm run biuld && npm run build:all && npm run deploy\n```\n";
        put("docs/guide.md", guide);
        put("docs/setup.md", "## Install\n");
        put("README.md", "Run `npm run lnit`.\n");
        let own = format!("src/.dakzo-{}.tmp", store::id());
        put(&own, "half"); put("src/.dakzo-mine.tmp", "the owner's");
        let run = || { b.a.mend(&b.project, &|_, _| Err("NOT_FOUND")).unwrap() };
        // Fresh leftovers may belong to a write that goes on right now.
        assert_eq!(run()["proposed"], json!(["Correct commands in README.md", "Repair links in docs/guide.md", "Keep downloaded and built files out of Git"]));
        std::fs::File::options().append(true).open(root.join(&own)).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200)).unwrap();
        assert_eq!((read("docs/guide.md").as_str(), root.join(".gitignore").exists()), (guide, false), "without a permission nothing is written");
        b.a.grant_standing(&b.project, "edit", &["docs/".into(), "src/".into()], "", 20, 5, 3).unwrap();
        let done = run();
        assert_eq!((done["fixed"].clone(), done["failed"].clone()), (json!(["Repair links in docs/guide.md", "Remove half-written files of DAKZO"]), json!([])), "{done}");
        assert_eq!(read("docs/guide.md"), guide.replace("#getting_Started", "#getting-started").replace("npm run biuld ", "npm run build "));
        assert!(!root.join(&own).exists() && root.join("src/.dakzo-mine.tmp").exists());
        assert_eq!(read("README.md"), "Run `npm run lnit`.\n");
        // The rest waits for the owner and works after the approval.
        for p in b.a.proposals(&b.project).unwrap().as_array().unwrap().iter().filter(|p| p["state"] == "open") { b.a.decide_proposal(p["id"].as_str().unwrap(), true, true).unwrap(); }
        assert_eq!((read("README.md").as_str(), read(".gitignore").as_str()), ("Run `npm run lint`.\n", "node_modules/\n"));
        assert_eq!(run()["proposed"], json!([]));
    }
}
