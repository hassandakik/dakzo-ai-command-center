//! Parts of a project whose rules must stay true, such as a price calculation.
//! Only the owner sets them. Chat tasks cannot edit these files directly: the
//! change is made on the isolated copy, the project's tests must pass and
//! another model must find no problem, or the result is withdrawn.
use super::{engine::{Project, Run}, files, joint, stacks, store::{self, R}, unused, Assistant};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule { pub path: String, pub text: String }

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
/// The rules that cover a file. Names are compared as Windows does, ignoring case.
pub(super) fn covering<'a>(root: &Path, rules: &'a [Rule], path: &str) -> R<Vec<&'a Rule>> {
    if rules.is_empty() { return Ok(Vec::new()) }
    let plain = |p: &str| files::resolve(root, p).map(|f| f.to_string_lossy().replace('\\', "/").to_lowercase());
    let file = plain(path)?;
    let mut out = Vec::new();
    for r in rules { let at = plain(&r.path)?; if file == at || file.strip_prefix(&at).is_some_and(|rest| rest.starts_with('/')) { out.push(r) } }
    Ok(out)
}
pub(super) fn listed(rules: &[&Rule]) -> String { rules.iter().map(|r| format!("- {}: {}\n", r.path, r.text)).collect() }

/// A protected code file no test uses: passing tests then say nothing about
/// its rule. A test that comes with the change counts if it names the file.
fn untested(p: &joint::Project, adapters: &[stacks::Stack], changed: &[&str], protected: &[&str], diff: &str) -> Vec<String> {
    let new: String = diff.split("diff --git ").filter(|part| { let name = part.lines().next().unwrap_or(""); changed.iter().any(|c| name.ends_with(&format!("b/{c}")) && (unused::tested(c) || stacks::is_test(adapters, c))) }).flat_map(|part| part.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++"))).collect::<Vec<_>>().join("\n");
    protected.iter().filter(|f| joint::followed(f) && !unused::tested(f) && joint::guarding(p, &[(**f).to_owned()]).is_empty() && !new.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).any(|w| w == joint::called(f))).map(|f| (*f).to_owned()).collect()
}

impl Assistant {
    /// For every rule the tests that use its files, so that the owner sees
    /// where a rule stands on nothing but words.
    pub(super) fn rule_tests(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let (rules, adapters) = { let db = self.inner.db()?; (of(&db, project)?, stacks::all(&db)?) };
        if rules.is_empty() { return Ok(json!([])) }
        let p = joint::read(&root, &adapters)?;
        let mut out = Vec::new();
        for r in &rules {
            let mut paths = Vec::new();
            for f in p.imports.keys().filter(|f| joint::followed(f) && !unused::tested(f)) { if !covering(&root, std::slice::from_ref(r), f)?.is_empty() { paths.push(f.clone()) } }
            let tests = joint::guarding(&p, &paths);
            out.push(json!({"path":r.path,"text":r.text,"code":!paths.is_empty(),"count":tests.len(),"tests":tests.iter().take(5).collect::<Vec<_>>()}));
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
            let r = Rule { path: r.path.trim().replace('\\', "/").trim_start_matches("./").trim_end_matches('/').to_owned(), text: r.text.split_whitespace().collect::<Vec<_>>().join(" ") };
            if r.path.is_empty() || r.text.is_empty() || r.text.chars().count() > 500 { return Err("RULE_INCOMPLETE") }
            // A rule may outlive its file; a new one must point to something real.
            if !old.contains(&r) && !files::resolve(Path::new(&root), &r.path)?.exists() { return Err("FILE_NOT_FOUND") }
            if !clean.contains(&r) { clean.push(r) }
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
        if hit.is_empty() { Ok(()) } else { Err(format!("{path} is protected by the owner's rules and cannot be changed directly. Use run_isolated_change with a precise objective that keeps these rules true. Only the owner can change a rule.\n{}", listed(&hit))) }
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
        let rules = vec![Rule { path: "src/price.js".into(), text: "x".into() }, Rule { path: "Tax".into(), text: "y".into() }];
        let n = |p: &str| covering(&root, &rules, p).map(|v| v.len());
        for p in ["src/price.js", "./src/price.js", "src\\PRICE.js", "src//price.js", "tax/a/b.js", "TAX/new.js"] { assert_eq!(n(p), Ok(1), "{p}") }
        for p in ["src/price.jsx", "src/other.js", "taxes/a.js"] { assert_eq!(n(p), Ok(0), "{p}") }
        assert!(n("src/x/../price.js").is_err() && n("src/price.js.").is_err());
    }
}
