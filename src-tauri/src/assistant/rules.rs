//! Parts of a project whose rules must stay true, such as a price calculation.
//! Only the owner sets them. Chat tasks cannot edit these files directly: the
//! change is made on the isolated copy, the project's tests must pass and
//! another model must find no problem, or the result is withdrawn.
use super::{engine::{Project, Run}, files, store::{self, R}, Assistant};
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

impl Assistant {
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
        let mut hit: Vec<&Rule> = Vec::new();
        for f in &changed { for r in covering(&p.root, &rules, f)? { if !hit.contains(&r) { hit.push(r) } } }
        if hit.is_empty() { return Ok(None) }
        let t = &view["evidence"]["candidate"];
        if t["tests"].as_u64().unwrap_or(0) == 0 || t["tests"] != t["passed"] { return Err("Not every project test passed.".into()) }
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
    fn a_rule_covers_its_file_or_folder_however_the_path_is_written() {
        let root = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let rules = vec![Rule { path: "src/price.js".into(), text: "x".into() }, Rule { path: "Tax".into(), text: "y".into() }];
        let n = |p: &str| covering(&root, &rules, p).map(|v| v.len());
        for p in ["src/price.js", "./src/price.js", "src\\PRICE.js", "src//price.js", "tax/a/b.js", "TAX/new.js"] { assert_eq!(n(p), Ok(1), "{p}") }
        for p in ["src/price.jsx", "src/other.js", "taxes/a.js"] { assert_eq!(n(p), Ok(0), "{p}") }
        assert!(n("src/x/../price.js").is_err() && n("src/price.js.").is_err());
    }
}
