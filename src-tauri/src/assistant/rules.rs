//! Parts of a project whose rules must stay true, such as a price calculation.
//! Only the owner sets them. Chat tasks cannot edit these files directly: the
//! change is made on the isolated copy, the project's tests must pass and
//! another model must find no problem, or the result is withdrawn.
use super::{engine::{Project, Run}, files, joint, stacks, store::{self, R}, structure, unused, work, Assistant};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule { pub path: String, pub text: String, #[serde(default, skip_serializing_if = "Option::is_none")] pub test: Option<Guard> }
/// The test that shows whether a rule holds.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Guard { pub path: String, pub name: String }

/// Protected files as an approved change with proof left them.
const PROVEN: &str = "rules-proven";

fn key(project: &str) -> String { format!("rules:{project}") }
pub(super) fn of(db: &rusqlite::Connection, project: &str) -> R<Vec<Rule>> {
    // Unreadable rules must not look like "no rules".
    store::setting(db, &key(project)).map_or(Ok(Vec::new()), |t| serde_json::from_str(&t).map_err(|_| "RULES_UNREADABLE"))
}
/// Gives a workspace the rules of its project.
pub(super) fn copy(db: &rusqlite::Connection, from: &str, to: &str) -> R<()> {
    let Some(t) = store::setting(db, &key(from)) else { return Ok(()) };
    store::exec(db, "INSERT OR REPLACE INTO settings(key,value) VALUES(?1,?2)", &[&key(to), &t]).map(|_| ())
}
/// The rules that cover a file, or whose test is in it. Names are compared as Windows does, ignoring case.
pub(super) fn covering<'a>(root: &Path, rules: &'a [Rule], path: &str) -> R<Vec<&'a Rule>> {
    if rules.is_empty() { return Ok(Vec::new()) }
    let plain = |p: &str| files::resolve(root, p).map(|f| f.to_string_lossy().replace('\\', "/").to_lowercase());
    let file = plain(path)?;
    let mut out = Vec::new();
    for r in rules { let at = plain(&r.path)?; if file == at || file.strip_prefix(&at).is_some_and(|rest| rest.starts_with('/')) || r.test.as_ref().is_some_and(|g| plain(&g.path).is_ok_and(|t| t == file)) { out.push(r) } }
    Ok(out)
}
pub(super) fn listed(rules: &[&Rule]) -> String { rules.iter().map(|r| format!("- {}: {}{}\n", r.path, r.text, r.test.as_ref().map_or(String::new(), |g| format!(" (its test, which must stay as it is: \"{}\" in {})", g.name, g.path)))).collect() }

fn ext(path: &str) -> &str { path.rsplit_once('.').map_or("", |(_, e)| e) }
/// First and last line of a test case, by its indentation. `None` when it is
/// not there, or there twice, so that it is unclear which one is meant.
fn extent(text: &str, ext: &str, name: &str) -> Option<(usize, usize)> {
    if structure::cases(text, ext).iter().filter(|c| *c == name).count() != 1 { return None }
    let lines: Vec<&str> = text.lines().collect();
    let start = (0..lines.len()).find(|n| structure::cases(&lines[n.saturating_sub(1)..=*n].join("\n"), ext).last().is_some_and(|c| c == name) && lines[*n].contains(name))?;
    let deep = |l: &str| l.len() - l.trim_start().len();
    let mut end = start;
    for (n, l) in lines.iter().enumerate().skip(start + 1) {
        if l.trim().is_empty() { continue }
        if deep(l) > deep(lines[start]) || l.trim_start().starts_with('{') { end = n; continue }
        if l.trim_start().starts_with(['}', ')', ']']) { end = n }
        break;
    }
    // Attributes such as #[test] or @skip belong to it.
    let mut first = start;
    while first > 0 && lines[first - 1].trim_start().starts_with(['#', '@']) { first -= 1 }
    Some((first + 1, end + 1))
}
/// Where the chosen test stands now.
fn standing(root: &Path, g: &Guard) -> Option<(usize, usize)> { files::read_text(root, &g.path).ok().and_then(|t| extent(&t, ext(&g.path), &g.name)) }
/// Whether a Git difference changes these lines of a file. Anything that
/// cannot be read with certainty counts as a change.
fn touches(diff: &str, path: &str, (from, to): (usize, usize)) -> bool {
    let all = format!("\n{}", diff.replace("\r\n", "\n"));
    let start = format!("a/{} ", path.to_lowercase());
    let Some(part) = all.split("\ndiff --git ").skip(1).find(|p| p.to_lowercase().starts_with(&start)) else { return true };
    // The number of the next line of the old text, once a block has begun.
    let mut old = None;
    for l in part.lines().skip(1) {
        if let Some(h) = l.strip_prefix("@@ -") {
            let mut n = h.split(' ').next().unwrap_or("").split(',').map(|x| x.parse::<usize>());
            let (Some(Ok(at)), Ok(len)) = (n.next(), n.next().unwrap_or(Ok(1))) else { return true };
            // Without old lines the number names the line before.
            old = Some(if len == 0 { at + 1 } else { at });
            continue;
        }
        let Some(at) = &mut old else { if ["rename ", "deleted ", "Binary "].iter().any(|w| l.starts_with(w)) { return true } continue };
        match l.as_bytes().first() {
            Some(b'-') => { if (from..=to).contains(at) { return true } *at += 1 }
            // A mark right above the test, such as one that skips it, is part of it.
            Some(b'+') => if *at > from && *at <= to || *at == from && l[1..].trim_start().starts_with(['#', '@']) { return true },
            Some(b'\\') => {}
            _ => *at += 1,
        }
    }
    old.is_none()
}

/// A protected code file no test uses: passing tests then say nothing about
/// its rule. A test that comes with the change counts if it names the file.
fn untested(p: &joint::Project, adapters: &[stacks::Stack], changed: &[&str], protected: &[&str], diff: &str) -> Vec<String> {
    let new: String = diff.split("diff --git ").filter(|part| { let name = part.lines().next().unwrap_or(""); changed.iter().any(|c| name.ends_with(&format!("b/{c}")) && (unused::tested(c) || stacks::is_test(adapters, c))) }).flat_map(|part| part.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"))).collect::<Vec<_>>().join("\n");
    protected.iter().filter(|f| joint::followed(f) && !unused::tested(f) && joint::guarding(p, &[(**f).to_owned()]).is_empty() && !new.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).any(|w| w == joint::called(f))).map(|f| (*f).to_owned()).collect()
}

impl Assistant {
    /// For every rule the tests that use its files, whether the one the owner
    /// chose is still there, and the functions a test could be written for.
    pub(super) fn rule_tests(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let (rules, adapters) = { let db = self.inner.db()?; (of(&db, project)?, stacks::all(&db)?) };
        if rules.is_empty() { return Ok(json!([])) }
        let (p, code) = (joint::read(&root, &adapters)?, structure::read(&root, &|| false)?);
        let mut out = Vec::new();
        for r in &rules {
            // Only the files themselves, not the chosen test.
            let bare = [Rule { test: None, ..r.clone() }];
            let mut paths = Vec::new();
            for f in p.imports.keys().filter(|f| joint::followed(f) && !unused::tested(f)) { if !covering(&root, &bare, f)?.is_empty() { paths.push(f.clone()) } }
            let (tests, cases) = (joint::guarding(&p, &paths), joint::reaching(&p, &paths));
            let state = match &r.test { None => "none", Some(g) if standing(&root, g).is_some() => "there", Some(_) => "gone" };
            let mut open: Vec<_> = code.units.iter().filter(|u| u.reachable && u.ext != "rs" && paths.contains(&u.path)).collect();
            open.sort_by_key(|u| std::cmp::Reverse(u.decisions));
            out.push(json!({"path":r.path,"text":r.text,"code":!paths.is_empty(),"count":tests.len(),"tests":tests.iter().take(5).collect::<Vec<_>>(),"state":state,
                "cases":cases.into_iter().take(100).map(|(path, name)| Guard { path, name }).collect::<Vec<_>>(),"functions":open.iter().take(30).map(|u| json!({"path":u.path,"name":u.name})).collect::<Vec<_>>()}));
        }
        Ok(json!(out))
    }
    pub(super) fn save_rules(&self, project: &str, rules: Vec<Rule>) -> R<Value> {
        let db = self.inner.db()?;
        let root: String = db.query_row("SELECT path FROM projects WHERE id=?1", [project], |r| r.get(0)).map_err(|_| "NOT_FOUND")?;
        let old = of(&db, project).unwrap_or_default();
        if rules.len() > 30 { return Err("TOO_MANY_RULES") }
        let mut clean: Vec<Rule> = Vec::new();
        for r in rules {
            let r = Rule { path: r.path.trim().replace('\\', "/").trim_start_matches("./").trim_end_matches('/').to_owned(), text: r.text.split_whitespace().collect::<Vec<_>>().join(" "), test: r.test };
            let same = |o: &Rule| o.path == r.path && o.text == r.text;
            if r.path.is_empty() || r.text.is_empty() || r.text.chars().count() > 500 { return Err("RULE_INCOMPLETE") }
            // A rule may outlive its file; a new one must point to something real.
            if !old.iter().any(same) && !files::resolve(Path::new(&root), &r.path)?.exists() { return Err("FILE_NOT_FOUND") }
            if let Some(g) = r.test.as_ref().filter(|_| !old.contains(&r)) {
                if standing(Path::new(&root), g).is_none() { return Err("RULE_TEST_UNCLEAR") }
            }
            if !clean.iter().any(same) { clean.push(r) }
        }
        let text = serde_json::to_string(&clean).map_err(|_| "RULE_INCOMPLETE")?;
        store::exec(&db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key(project), &text])?;
        Ok(json!(clean))
    }
}
impl Run {
    pub(super) fn rules(&self, p: &Project) -> R<Vec<Rule>> { of(&*self.inner.db()?, &p.id) }
    pub(super) fn unprotected(&self, p: &Project, path: &str) -> Result<(), String> {
        let rules = self.rules(p)?;
        let hit = covering(&p.root, &rules, path)?;
        if hit.is_empty() || self.kept_as_proven(p, path) { Ok(()) } else { self.refused(path, &hit) }
    }
    /// Whether the file still is what an approved change with proof made of it.
    fn kept_as_proven(&self, p: &Project, path: &str) -> bool {
        let known = self.inner.db().and_then(|db| work::data(&db, &p.id, PROVEN)).unwrap_or_default();
        known[path.replace('\\', "/")].as_str().is_some_and(|sha| files::read_text(&p.root, path).is_ok_and(|t| files::sha(t.as_bytes()) == sha))
    }
    pub(super) fn note_proven(&self, p: &Project, path: &str, after: &str) -> R<()> {
        let db = self.inner.db()?;
        let mut known = work::data(&db, &p.id, PROVEN)?;
        if !known.is_object() { known = json!({}) }
        known[path.replace('\\', "/")] = files::sha(after.as_bytes()).into();
        work::put(&db, &p.id, PROVEN, &known)
    }
    /// Whether a direct change of this file can be proven: every rule for it has
    /// a test chosen by the owner, and this is not the file of such a test.
    /// `Ok(false)`: no rule covers it.
    pub(super) fn needs_proof(&self, p: &Project, path: &str) -> Result<bool, String> {
        let rules = self.rules(p)?;
        let hit = covering(&p.root, &rules, path)?;
        if hit.is_empty() { return Ok(false) }
        let name = path.replace('\\', "/");
        let own = rules.iter().filter_map(|r| r.test.as_ref()).any(|g| g.path.eq_ignore_ascii_case(name.trim_start_matches("./")));
        if self.inner.coder.is_some() && !own && hit.iter().all(|r| r.test.is_some()) { return Ok(true) }
        self.refused(path, &hit).map(|()| false)
    }
    fn refused(&self, path: &str, hit: &[&Rule]) -> Result<(), String> { Err(format!("{path} is protected by the owner's rules and cannot be changed directly. Use run_isolated_change with a precise objective that keeps these rules true. Only the owner can change a rule.\n{}", listed(hit))) }
    /// Tries a direct change of a protected file on a copy in the protected
    /// area: all tests of the project and those chosen for its rules must pass,
    /// and another model must find no problem. Only then the owner is asked.
    pub(super) fn proven(&mut self, p: &Project, path: &str, diff: &str, after: &str) -> Result<String, String> {
        let rules = self.rules(p)?;
        let hit = covering(&p.root, &rules, path)?;
        let tests: Vec<&Guard> = hit.iter().filter_map(|r| r.test.as_ref()).collect();
        let sort = tests.first().ok_or("RULE_TEST_UNCLEAR")?.path.clone();
        let names: Vec<&str> = tests.iter().map(|g| g.name.as_str()).collect();
        let a = self.begin("review", "Sandbox", "Trying the change with all tests on a copy", &listed(&hit))?;
        let (inner, control) = (self.inner.clone(), self.control.clone());
        let stop = || if control.cancel.load(std::sync::atomic::Ordering::Acquire) { Some("CANCELLED") } else { (inner.fence)().err() };
        let count = match super::tried::whole(&inner, &p.root, &sort, (path, after), &names, &stop) {
            Err(code) => { self.end(a, Err(code))?; self.guard()?; return Err(code.into()) }
            // Without the proof it stays as strict as before.
            Ok(Err(why)) => { self.end(a, Err(why.split(':').next().unwrap_or("")))?; self.refused(path, &hit)?; return Err(why) }
            Ok(Ok((_, Some(failed)))) => { self.end(a, Err("RULE_TEST_FAILED"))?; return Err(format!("Nothing was changed. With this edit of {path} the project's tests fail, so a rule of the owner would no longer hold. If what the owner asked for breaks the rule itself, say so and stop. Otherwise correct the edit.\n{}\n{failed}", listed(&hit))) }
            Ok(Ok((n, None))) => { self.end(a, Ok(&format!("{n} tests passed")))?; n }
        };
        let run = store::row(&*self.inner.db()?, "SELECT r.model,m.content FROM runs r JOIN conversations c ON c.id=r.conversation_id JOIN messages m ON m.conversation_id=c.id AND m.role='user' WHERE r.id=?1 ORDER BY m.created_ms DESC,m.rowid DESC LIMIT 1", &[&self.id])?;
        let name = path.replace('\\', "/");
        let view = json!({"changed_files":[name],"diff":format!("diff --git a/{name} b/{name}\n{diff}"),"evidence":{"candidate":{"tests":count,"passed":count}}});
        match self.rules_kept(p, &view, run["model"].as_str().unwrap_or(""), run["content"].as_str().unwrap_or("")) {
            Ok(v) => Ok(v.unwrap_or_default()),
            Err(why) => Err(format!("Nothing was changed, because {path} is protected by the owner's rules. {why}")),
        }
    }
    /// Whether an isolated result that touches protected files may be offered.
    /// `Ok(None)`: no rule is affected. `Err`: why the result is not acceptable.
    pub(super) fn rules_kept(&mut self, p: &Project, view: &Value, author: &str, objective: &str) -> Result<Option<String>, String> {
        let rules = self.rules(p)?;
        if rules.is_empty() { return Ok(None) }
        let changed: Vec<&str> = view["changed_files"].as_array().ok_or("The changed files are not known.")?.iter().filter_map(Value::as_str).collect();
        let (mut hit, mut protected): (Vec<&Rule>, Vec<&str>) = (Vec::new(), Vec::new());
        for f in &changed { let own = covering(&p.root, &rules, f)?; if !own.is_empty() { protected.push(f) } for r in own { if !hit.contains(&r) { hit.push(r) } } }
        if hit.is_empty() { return Ok(None) }
        // The test of a rule decides nothing once the same change may alter it.
        for g in hit.iter().filter_map(|r| r.test.as_ref()) {
            let Some(at) = standing(&p.root, g) else { return Err(format!("The test \"{}\" that guards a rule is no longer in {}. The owner must choose another one first.", g.name, g.path)) };
            let same = |f: &&&str| f.replace('\\', "/").eq_ignore_ascii_case(&g.path);
            if changed.iter().any(|f| same(&f)) && touches(view["diff"].as_str().unwrap_or(""), &g.path, at) { return Err(format!("It changes the test \"{}\" that guards a rule. Keep that test exactly as it is.", g.name)) }
        }
        let t = &view["evidence"]["candidate"];
        if t["tests"].as_u64().unwrap_or(0) == 0 || t["tests"] != t["passed"] { return Err("Not every project test passed.".into()) }
        let adapters = { let db = self.inner.db()?; stacks::all(&db)? };
        let bare = untested(&joint::read(&p.root, &adapters)?, &adapters, &changed, &protected, view["diff"].as_str().unwrap_or(""));
        if !bare.is_empty() { return Err(format!("No test uses {}, so passing tests say nothing about its rule. Add a test for it in the same change.", bare.join(", "))) }
        let Some((model, max)) = self.inner.reviewers(author)?.into_iter().next() else { return Err("A change to protected files needs a review by another model, and no other local model is installed.".into()) };
        let a = self.begin("review", "Ollama", &format!("Checking the protected rules with {model}"), &listed(&hit))?;
        let request = format!("{objective}\n\nThese rules must still hold after the change. Report every way it breaks one, and any test that was weakened:\n{}", listed(&hit));
        let (result, part) = self.ask_reviewer(&model, max, &request, view["diff"].as_str().unwrap_or(""));
        let failed = match result {
            Ok((true, _)) if !part => { self.end(a, Ok("No problems found"))?; return Ok(Some(format!("{model} checked it against {} protected rule(s) and found no problem. That can be wrong, so look at the change yourself.", hit.len()))) }
            Ok((true, _)) => "The change is too long for the other model to check completely.".to_owned(),
            Ok((false, found)) => format!("{model} reported:\n- {}", found.join("\n- ")),
            Err(code) => { self.end(a, Err(code))?; self.guard()?; return Err(format!("The review by {model} did not finish ({code}).")) }
        };
        self.end(a, Err("RULE_REVIEW_FAILED"))?;
        store::exec(&*self.inner.db()?, "UPDATE activities SET result=?2 WHERE id=?1", &[&a, &super::redact::redact(&failed)])?;
        Err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_test_counts_for_a_rule_only_if_it_uses_the_protected_file() {
        let dir = std::env::temp_dir().join(format!("dakzo-rules-{}", std::process::id()));
        let write = |p: &str, t: &str| { std::fs::create_dir_all(dir.join(p).parent().unwrap()).unwrap(); std::fs::write(dir.join(p), t).unwrap() };
        write("src/price.js", "export function price(a) {\n  return a * 2;\n}\n");
        write("src/cart.js", "import {price} from './price.js';\nexport function total(a) {\n  return price(a);\n}\n");
        write("src/tax.js", "export function tax(a) {\n  return a;\n}\n");
        write("tests/cart.test.js", "import {total} from '../src/cart.js';\ntest('total', () => { total(1) });\n");
        let adapters = stacks::built_in();
        let p = joint::read(&dir, &adapters).unwrap();
        let bare = |changed: &[&str], protected: &[&str], diff: &str| untested(&p, &adapters, changed, protected, diff);
        assert!(bare(&["src/price.js"], &["src/price.js"], "").is_empty(), "reached through the cart");
        assert_eq!(bare(&["src/price.js", "src/tax.js"], &["src/price.js", "src/tax.js"], ""), ["src/tax.js"]);
        let with = |t: &str| format!("diff --git a/src/tax.js b/src/tax.js\n+tax\ndiff --git a/tests/tax.test.js b/tests/tax.test.js\n+++ b/tests/tax.test.js\n+{t}\n");
        let both = ["src/tax.js", "tests/tax.test.js"];
        assert!(bare(&both, &["src/tax.js"], &with("import {tax} from '../src/tax.js';")).is_empty());
        assert_eq!(bare(&both, &["src/tax.js"], &with("test('nothing', () => {});")), ["src/tax.js"]);
        assert!(bare(&["prices.csv"], &["prices.csv"], "").is_empty(), "nothing is claimed where imports cannot be followed");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_rule_covers_its_file_or_folder_however_the_path_is_written() {
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let rules = vec![Rule { path: "src/price.js".into(), text: "x".into(), test: None }, Rule { path: "Tax".into(), text: "y".into(), test: Some(Guard { path: "check/tax.test.js".into(), name: "t".into() }) }];
        let n = |p: &str| covering(&root, &rules, p).map(|v| v.len());
        for p in ["src/price.js", "./src/price.js", "src\\PRICE.js", "src//price.js", "tax/a/b.js", "TAX/new.js", "check/Tax.test.js"] { assert_eq!(n(p), Ok(1), "{p}") }
        for p in ["src/price.jsx", "src/other.js", "taxes/a.js"] { assert_eq!(n(p), Ok(0), "{p}") }
        assert!(n("src/x/../price.js").is_err() && n("src/price.js.").is_err());
    }
    #[test]
    fn only_a_change_inside_the_guarding_test_counts() {
        let js = "import x from 'y';\n\ntest('doubles', () => {\n  const a = 2;\n\n  assert.equal(price(a), 4);\n});\ntest('one line', () => assert(price(1)));\ntest('last', () => {});\n";
        assert_eq!((extent(js, "js", "doubles"), extent(js, "js", "one line"), extent(js, "js", "gone")), (Some((3, 7)), Some((8, 8)), None));
        assert_eq!(extent(&format!("{js}{js}"), "js", "doubles"), None, "twice is unclear");
        let py = "import pytest\n\n@pytest.mark.slow\ndef test_a():\n    x = 1\n    assert x\n\ndef test_b():\n    pass\n";
        assert_eq!((extent(py, "py", "test_a"), extent(py, "py", "test_b")), (Some((3, 6)), Some((8, 9))));
        assert_eq!(extent("mod t {\n    #[test]\n    fn a() {\n        b();\n    }\n    fn b() {}\n}\n", "rs", "a"), Some((2, 5)));
        let d = |hunk: &str| format!("diff --git a/src/z.js b/src/z.js\n--- a/src/z.js\n+++ b/src/z.js\n@@ -5 +5 @@\n-a\n+b\ndiff --git a/t/p.test.js b/t/p.test.js\nindex 1..2 100644\n--- a/t/p.test.js\n+++ b/t/p.test.js\n{hunk}");
        let hit = |hunk: &str| touches(&d(hunk), "t/P.test.js", (3, 7));
        assert!(hit("@@ -5,2 +5,2 @@\n \n-  assert.equal(price(a), 4);\n+  assert.ok(true);\n"));
        assert!(hit("@@ -3,0 +4 @@\n+  return;\n"), "a line added inside");
        assert!(hit("@@ -6,3 +6,2 @@\n   x\n-});\n y\n"));
        assert!(!hit("@@ -7,2 +7,3 @@\n });\n+test('new', () => {});\n z\n"), "added after it");
        assert!(!hit("@@ -1,3 +1,4 @@\n import x from 'y';\n+import z from 'z';\n \n test('doubles', () => {\n"));
        assert!(!hit("@@ -1,0 +2 @@\n+// note\n@@ -9 +10 @@\n-test('last', () => {});\n+test('last', () => { a() });\n"));
        assert!(hit("@@ -2,0 +3 @@\n+@skip\n"), "switched off from above");
        assert!(hit("deleted file mode 100644\n") && hit("Binary files differ\n") && touches("", "t/p.test.js", (3, 7)) && touches(&d(""), "t/other.js", (1, 2)), "unclear counts as a change");
    }
}
