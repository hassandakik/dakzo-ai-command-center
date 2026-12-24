//! The test suites a project already has, which of them a change touches, and
//! places where functions of two files work together without a test. A local
//! model drafts browser tests from what it is shown of the running page.
//! Nothing drafted here is saved or run before the owner looked at it.
use super::{browser, classify, files, stacks, standards, structure::{self, Unit}, suites, unused, Assistant, store::R};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, path::Path};

fn ext(path: &str) -> &str { path.rsplit_once('.').map_or("", |(_, e)| e) }
fn stem(path: &str) -> &str { path.rsplit_once('.').map_or(path, |(s, _)| s) }
/// Whether an import line that names `to` can mean this file.
pub(super) fn means(to: &str, file: &str) -> bool {
    let (to, s) = (to.trim_end_matches('/'), stem(file));
    !to.is_empty() && (to == file || to == s || stem(to) == s && ["js", "jsx", "mjs", "cjs"].contains(&ext(to)) || s == format!("{to}/index") || s == format!("{to}/__init__") || ext(file) == "py" && s.ends_with(&format!("/{to}")) || ext(file) == "rs" && to.split('/').any(|p| p.len() > 2 && s.rsplit('/').next() == Some(p)))
}
pub(super) struct Project { pub imports: BTreeMap<String, Vec<String>>, tests: BTreeMap<String, String> }
pub(super) fn read(root: &Path, adapters: &[stacks::Stack]) -> R<Project> {
    let _shortcuts = super::aliases::of(root);
    let mut p = Project { imports: BTreeMap::new(), tests: BTreeMap::new() };
    files::each_text(root, &|| false, &mut |path, text| {
        p.imports.insert(path.into(), text.lines().filter_map(|l| standards::import(path, l)).collect());
        let inside = path.ends_with(".rs") && text.contains("#[cfg(test)]");
        if inside || stacks::is_test(adapters, path) || unused::tested(path) && !structure::cases(text, ext(path)).is_empty() { p.tests.insert(path.into(), text.into()); }
    })?;
    Ok(p)
}
/// The changed files and everything that builds on them, step by step.
fn reached(p: &Project, changed: &[String]) -> BTreeSet<String> {
    let mut back: HashMap<&str, Vec<&str>> = HashMap::new();
    let names: Vec<&String> = p.imports.keys().collect();
    for (from, list) in &p.imports { for to in list { for f in names.iter().filter(|f| *f != &from && means(to, f)) { back.entry(f.as_str()).or_default().push(from) } } }
    let (mut all, mut open): (BTreeSet<String>, Vec<String>) = (BTreeSet::new(), changed.to_vec());
    while let Some(f) = open.pop() { if all.insert(f.clone()) { open.extend(back.get(f.as_str()).into_iter().flatten().map(|b| (*b).to_owned())) } }
    all
}
/// Tests that use one of these files, directly or through others. Go tests
/// need no import for their own folder.
pub(super) fn guarding(p: &Project, paths: &[String]) -> Vec<String> {
    let all = reached(p, paths);
    let folder = |f: &str| f.rsplit_once('/').map_or("", |x| x.0).to_owned();
    p.tests.keys().filter(|t| all.contains(*t) || ext(t) == "go" && all.iter().any(|f| ext(f) == "go" && folder(f) == folder(t))).cloned().collect()
}
/// Files where an import can be followed; for others nothing is claimed.
pub(super) fn followed(path: &str) -> bool { ["js", "jsx", "ts", "tsx", "mjs", "cjs", "py", "go", "rs"].contains(&ext(path)) }
/// The part of a file name an import would mention.
pub(super) fn called(path: &str) -> &str { let s = stem(path.rsplit('/').next().unwrap_or(path)); if ["index", "__init__", "mod"].contains(&s) { path.rsplit('/').nth(1).unwrap_or(s) } else { s } }
/// The test cases in files that build on any of these files.
pub(super) fn reaching(p: &Project, paths: &[String]) -> Vec<(String, String)> {
    guarding(p, paths).into_iter().flat_map(|t| structure::cases(&p.tests[&t], ext(&t)).into_iter().map(move |c| (t.clone(), c))).collect()
}
fn kind(path: &str) -> &'static str {
    let p = path.to_lowercase();
    let has = |w: &[&str]| p.split(['/', '.', '_', '-']).any(|x| w.contains(&x));
    if has(&["e2e", "cypress", "playwright", "selenium", "browser"]) { "browser" } else if has(&["integration", "it", "api", "functional"]) { "integration" } else { "unit" }
}
/// A command of the project for this kind of test, if it has one of its own.
fn command(root: &Path, s: &stacks::Found, kind: &str) -> String {
    if s.file.ends_with("package.json") && kind != "unit" {
        let scripts = std::fs::read(root.join(&s.file)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).map(|v| v["scripts"].clone()).unwrap_or_default();
        let words: &[&str] = if kind == "browser" { &["e2e", "browser", "playwright", "cypress"] } else { &["integration", "api", "functional"] };
        if let Some((k, _)) = scripts.as_object().into_iter().flatten().find(|(k, v)| words.iter().any(|w| k.contains(w) || k.contains("test") && v.as_str().is_some_and(|v| v.contains(w)))) { return format!("npm run {k}") }
        return String::new();
    }
    s.test.clone()
}
/// Files changed since the last commit, or by it when nothing is open.
fn changed(root: &Path) -> (Vec<String>, &'static str) {
    if !root.join(".git").exists() { return (vec![], "none") }
    let ask = |args: &[&str]| files::git(root, args, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text.lines().map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default();
    let mut open = ask(&["-c", "core.quotepath=off", "diff", "--name-only", "--relative", "HEAD"]);
    open.extend(ask(&["-c", "core.quotepath=off", "ls-files", "--others", "--exclude-standard"]));
    if !open.is_empty() { return (open, "open") }
    (ask(&["-c", "core.quotepath=off", "diff", "--name-only", "--relative", "HEAD~1", "HEAD"]), "commit")
}
/// Pairs of functions from two files where the first calls the second and no
/// test names the first.
fn joints<'a>(units: &'a [Unit], p: &Project, root: &Path) -> Vec<(&'a Unit, &'a Unit)> {
    let mut texts: HashMap<&str, String> = HashMap::new();
    let mut out = Vec::new();
    for u in units.iter().filter(|u| u.tests.is_empty() && u.reachable) {
        let text = texts.entry(u.path.as_str()).or_insert_with(|| files::read_text(root, &u.path).unwrap_or_default());
        let body = structure::cut(text, u);
        let empty = vec![];
        let from = p.imports.get(&u.path).unwrap_or(&empty);
        for v in units.iter().filter(|v| v.path != u.path && ext(&v.path) == ext(&u.path) || v.path != u.path && structure::family(ext(&v.path)) == structure::family(ext(&u.path))) {
            let near = ext(&u.path) == "go" && u.path.rsplit_once('/').map(|x| x.0) == v.path.rsplit_once('/').map(|x| x.0);
            if v.reachable && (near || from.iter().any(|t| means(t, &v.path))) && body.match_indices(&format!("{}(", v.name)).any(|(at, _)| !body[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$')) { out.push((u, v)) }
        }
    }
    out.sort_by_key(|(u, v)| std::cmp::Reverse(u.decisions + v.decisions));
    out
}

impl Assistant {
    /// Suites with their command, the files in them, and what a change touches.
    pub(super) fn coverage(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let (adapters, saved) = { let db = self.inner.db()?; (stacks::all(&db)?, super::store::rows(&db, "SELECT name,data FROM records WHERE project_id=?1 AND kind='suite' ORDER BY name COLLATE NOCASE", &[&project])?) };
        let (p, found) = (read(&root, &adapters)?, stacks::detect(&root, &adapters, &|| false)?);
        let (changes, since) = changed(&root);
        let hit = reached(&p, &changes);
        let mut groups: BTreeMap<(String, &str), Vec<&String>> = BTreeMap::new();
        for t in p.tests.keys() {
            let home = found.iter().filter(|s| s.folder.is_empty() || t.starts_with(&format!("{}/", s.folder))).max_by_key(|s| s.folder.len()).map(|s| s.folder.clone()).unwrap_or_default();
            groups.entry((home, kind(t))).or_default().push(t);
        }
        let mut list: Vec<Value> = groups.iter().map(|((folder, kind), all)| {
            let lang = |s: &&stacks::Found| s.folder == *folder && !s.test.is_empty();
            let own = found.iter().filter(lang).map(|s| command(&root, s, kind)).find(|c| !c.is_empty()).unwrap_or_default();
            let touched: Vec<&&String> = all.iter().filter(|t| hit.contains(**t)).collect();
            json!({"kind":kind,"folder":folder,"command":own,"count":all.len(),"files":all.iter().take(60).collect::<Vec<_>>(),"applies":touched.iter().take(60).collect::<Vec<_>>()})
        }).collect();
        let shown = changes.iter().any(|c| ["html", "css", "scss", "js", "jsx", "ts", "tsx", "mjs", "vue", "svelte", "php", "py", "rb", "cs", "go", "rs"].contains(&ext(c)) && !p.tests.contains_key(c));
        for s in &saved { list.push(json!({"kind":"browser","folder":"","command":"","saved":s["name"],"count":serde_json::from_str::<Value>(s["data"].as_str().unwrap_or("")).ok().and_then(|d| d["cases"].as_array().map(Vec::len)).unwrap_or(0),"files":[],"applies":if shown { json!([s["name"]]) } else { json!([]) }})) }
        let code = structure::read(&root, &|| false)?;
        let pairs = joints(&code.units, &p, &root);
        Ok(json!({"suites":list,"changed":changes.iter().take(60).collect::<Vec<_>>(),"changes":changes.len(),"since":since,"joints":pairs.iter().take(30).map(|(u, v)| json!({"path":u.path,"name":u.name,"line":u.line,"with_path":v.path,"with":v.name})).collect::<Vec<_>>()}))
    }
    /// Drafts browser tests for one page of the owner's own running app.
    pub(super) fn draft_suite(&self, project: &str, url: &str, goal: &str) -> R<Value> {
        let (url, goal) = (browser::address(url)?, files::clip(goal.trim(), 600));
        if goal.is_empty() { return Err("TITLE_REJECTED") }
        let (_, program) = browser::find().ok_or("BROWSER_NOT_FOUND")?;
        self.draft_later(project, "suites", &files::clip(&goal, 80), move |me, stop| {
            let page = browser::test(&program, &me.inner.dir.join("browser"), &url, &[], &|| stop().is_some())?;
            if classify::text(&page.text).0 == classify::Level::Restricted { return Err("SUITE_PAGE_SECRET") }
            let (model, max) = me.inner.writer(true)?;
            let v = me.inner.ask_model(&model, max, "You write browser tests. Each case has steps, one per line: `fill Label = value`, `click Button`, `expect Text`, `absent Text`. Use only fields and buttons that the page shows. Every case ends with expect or absent. Write at most 5 cases, also one for wrong input. Values may be {{name}}, {{email}}, {{number}}, {{date}} or {{text}}.",
                &format!("What to test: {goal}\n\nThe page now:\n{}", files::clip(&page.text, 6000)), &json!({"cases":{"type":"array","items":{"type":"object","properties":{"name":{"type":"string"},"steps":{"type":"string"}},"required":["name","steps"]}}}), stop)?;
            Ok(json!({"suite":suites::drafted(&goal, &url, &v["cases"], &page.text)?,"model":model}))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn existing_suites_are_listed_and_a_change_names_the_tests_that_reach_it() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |p: &str, t: &str| { std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap(); std::fs::write(root.join(p), t).unwrap() };
        let g = |args: &[&str]| assert!(std::process::Command::new("git").current_dir(&root).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).output().unwrap().status.success());
        write("package.json", r#"{"scripts":{"test":"node --test","test:e2e":"playwright test"}}"#);
        write("src/tax.js", "export function tax(a) {\n  return a + 1;\n}\n");
        write("src/cart.js", "import {tax} from './tax.js';\nexport function total(a) {\n  return tax(a);\n}\nexport function count(a) {\n  return a.length;\n}\n");
        write("src/name.js", "export function shown(a) {\n  return a;\n}\n");
        write("test/cart.test.js", "import {count} from '../src/cart.js';\ntest('counts', () => {});\n");
        write("test/name.test.js", "import {shown} from '../src/name.js';\ntest('shows', () => {});\n");
        write("test/integration/all.test.js", "import {shown} from '../../src/name.js';\nit('fits', () => {});\n");
        write("e2e/start.spec.js", "test('starts', () => {});\n");
        write("tool/Cargo.toml", "[package]"); write("tool/src/lib.rs", "pub fn a() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn works() {}\n}\n");
        g(&["init", "-q"]); g(&["add", "-A"]); g(&["commit", "-qm", "x"]);
        write("src/tax.js", "export function tax(a) {\n  return a + 2;\n}\n");
        let v = b.call(json!({"op":"work","request":{"do":"coverage","project_id":b.project}})).unwrap();
        let all: Vec<String> = v["suites"].as_array().unwrap().iter().map(|s| format!("{}|{}|{}|{}|{}", s["folder"].as_str().unwrap(), s["kind"].as_str().unwrap(), s["command"].as_str().unwrap(), s["count"], s["applies"])).collect();
        assert_eq!(all, ["|browser|npm run test:e2e|1|[]", "|integration||1|[]", r#"|unit|npm test|2|["test/cart.test.js"]"#, "tool|unit|cargo test|1|[]"]);
        assert_eq!((v["changed"].clone(), v["since"].clone()), (json!(["src/tax.js"]), json!("open")));
        // `count` has a test; `total` works with another file and has none.
        assert_eq!(v["joints"], json!([{"path":"src/cart.js","name":"total","line":2,"with_path":"src/tax.js","with":"tax"}]));
    }
}
