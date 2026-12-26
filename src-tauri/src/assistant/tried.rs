//! A drafted test is tried before the owner sees it, on a copy in the
//! protected area and nowhere else: it has to pass with the function as it is,
//! and each case has to fail once the function is switched off. The project
//! itself is not touched. Without the protected area nothing is claimed.
use super::{files, store::{self, R}, tryout, Assistant, Coder};
use serde_json::Value;
use std::{path::Path, sync::{atomic::{AtomicBool, Ordering}, Arc}};

pub(super) enum Tried {
    /// There is no protected area here, or it cannot run this kind of test.
    Not(String),
    /// What the test program said.
    /// Why, and which cases passed all the same.
    Failed(String, Vec<String>),
    /// The cases that still pass without the function; none is the aim.
    Passed(Vec<String>),
}
/// The command for one test file, where the fixed images can run it.
fn command(root: &Path, test: &str) -> Option<String> {
    let package = std::fs::read_to_string(root.join("package.json")).unwrap_or_default();
    match test.rsplit('.').next()? {
        "js" | "mjs" | "cjs" if !["\"vitest\"", "\"jest\""].iter().any(|k| package.contains(k)) => Some(format!("node --test --test-reporter=tap {test}")),
        "py" => Some(format!("python -m pytest -v {test}")),
        _ => None,
    }
}
/// A folder of its own that is gone afterwards.
pub(super) struct Copy(pub(super) std::path::PathBuf);
impl Copy { pub(super) fn new(data: &Path) -> R<Self> { let c = Self(data.join("tried").join(store::id())); std::fs::create_dir_all(&c.0).map_err(|_| "ASSISTANT_STORAGE_UNAVAILABLE")?; Ok(c) } }
impl Drop for Copy { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// The project in a folder of its own, or why that cannot be done.
fn copied(data: &Path, root: &Path, stop: &dyn Fn() -> Option<&'static str>) -> R<Result<Copy, &'static str>> {
    let copy = Copy::new(data)?;
    let (mut left, mut failed) = (64_000_000u64, None);
    files::walk(root, &|| stop().is_some(), &mut |path, full, size| {
        let to = copy.0.join(path);
        if size > left { failed = Some("PROJECT_COPY_LIMIT") } else if to.parent().is_none_or(|p| std::fs::create_dir_all(p).is_err()) || std::fs::copy(full, &to).is_err() { failed = Some("PROJECT_READ_FAILED") } else { left -= size }
        failed.is_none()
    })?;
    if let Some(code) = stop() { return Err(code) }
    Ok(failed.map_or(Ok(copy), Err))
}
/// What all tests of a project say about one changed file, on a copy in the
/// protected area: how many there are, and what failed. `Err`: not possible.
pub(super) fn whole(inner: &super::Inner, root: &Path, sort: &str, change: (&str, &str), wanted: &[&str], stop: &dyn Fn() -> Option<&'static str>) -> R<Result<(usize, Option<String>), String>> {
    let (Some(coder), Some(line)) = (inner.coder.clone(), command(root, sort)) else { return Ok(Err("SANDBOX_HAS_NO_TOOL".into())) };
    let words = tryout::plain(line.trim_end_matches(sort).trim())?;
    let copy = match copied(&inner.dir, root, stop)? { Ok(c) => c, Err(code) => return Ok(Err(code.into())) };
    std::fs::write(files::resolve(&copy.0, change.0)?, change.1).map_err(|_| "ASSISTANT_STORAGE_UNAVAILABLE")?;
    Ok(run(&*coder, &copy.0, &words, stop)?.map(|v| {
        let said = v["output"].as_str().unwrap_or("");
        let all = tryout::named(said, v["exit_code"] == 0);
        // Tests that were skipped or did not run prove nothing.
        let fine = v["exit_code"] == 0 && !all.is_empty() && all.iter().all(|c| c.outcome == "passed") && wanted.iter().all(|n| all.iter().any(|c| same(&c.name, n)));
        (all.len(), (!fine).then(|| tryout::failure(said)))
    }))
}
/// One command in the protected area; a stop ends the container too.
pub(super) fn run(coder: &dyn Coder, at: &Path, words: &[String], stop: &dyn Fn() -> Option<&'static str>) -> R<Result<Value, String>> {
    let cancel = Arc::new(AtomicBool::new(false));
    let commands = [words.to_vec()];
    let end = std::thread::scope(|s| {
        let run = s.spawn(|| coder.sandbox(at, &commands, &cancel));
        while !run.is_finished() { if stop().is_some() { cancel.store(true, Ordering::Release) } std::thread::sleep(std::time::Duration::from_millis(50)) }
        run.join().map_err(|_| "JOB_INTERRUPTED")
    })?;
    stop().map_or(Ok(end), Err)
}

impl Assistant {
    /// `off`: the file of the function with the function switched off.
    pub(super) fn try_draft(&self, root: &Path, test: (&str, &str), off: Option<(&str, &str)>, names: &[String], stop: &dyn Fn() -> Option<&'static str>) -> R<Tried> {
        let (Some(coder), Some(line)) = (self.inner.coder.clone(), command(root, test.0)) else { return Ok(Tried::Not(String::new())) };
        let words = tryout::plain(&line)?;
        let copy = match copied(&self.inner.dir, root, stop)? { Ok(c) => c, Err(code) => return Ok(Tried::Not(code.into())) };
        let put = |path: &str, text: &str| { let to = files::resolve(&copy.0, path)?; if let Some(p) = to.parent() { let _ = std::fs::create_dir_all(p); } std::fs::write(to, text).map_err(|_| "ASSISTANT_STORAGE_UNAVAILABLE") };
        put(test.0, test.1)?;
        let run = || run(&*coder, &copy.0, &words, stop);
        let said = |v: &Value| v["output"].as_str().unwrap_or("").to_owned();
        match run()? {
            Err(why) => return Ok(Tried::Not(why.split(':').next().unwrap_or("").to_owned())),
            Ok(v) => {
                let all = tryout::named(&said(&v), v["exit_code"] == 0);
                // A program that ends well without naming the new cases ran something else.
                if v["exit_code"] != 0 || !names.iter().all(|n| all.iter().any(|c| same(&c.name, n) && c.outcome == "passed")) { let good = names.iter().filter(|n| all.iter().any(|c| same(&c.name, n) && c.outcome == "passed")).cloned().collect(); return Ok(Tried::Failed(tryout::failure(&said(&v)), good)) }
            }
        }
        let Some((path, text)) = off else { return Ok(Tried::Passed(names.to_vec())) };
        put(path, text)?;
        match run()? {
            Err(why) => Ok(Tried::Not(why.split(':').next().unwrap_or("").to_owned())),
            Ok(v) => { let all = tryout::named(&said(&v), v["exit_code"] == 0); Ok(Tried::Passed(names.iter().filter(|n| all.iter().any(|c| same(&c.name, n) && c.outcome == "passed")).cloned().collect())) }
        }
    }
}
/// The test takes the function the way its file really gives it away. Small
/// models often guess that wrong, and it can be read.
pub(super) fn joined(draft: &str, test: &str, taken: &[(&str, &str, &str)]) -> String {
    let (js, mut head, mut lines): (bool, Vec<String>, Vec<&str>) = (!test.ends_with(".py"), vec![], draft.lines().collect());
    for (name, path, source) in taken {
        let stem = path.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |s| s.0);
        let line = if js {
            let to = super::fixer::relative(test, path);
            let to = if to.starts_with("../") { to } else { format!("./{to}") };
            lines.retain(|l| !((l.starts_with("import ") || l.contains("require(")) && [format!("/{stem}'"), format!("/{stem}\""), format!("/{stem}.")].iter().any(|k| l.contains(k.as_str()))));
            let whole = [format!("export default function {name}"), format!("export default async function {name}"), format!("export default {name}"), format!("module.exports = {name}")].iter().any(|k| source.contains(k.as_str()));
            format!("import {} from '{to}';", if whole { (*name).to_owned() } else { format!("{{{name}}}") })
        } else {
            lines.retain(|l| !((l.starts_with("from ") || l.starts_with("import ")) && l.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == stem)));
            format!("from {} import {name}", path.trim_end_matches(".py").replace('/', "."))
        };
        if !head.contains(&line) { head.push(line) }
    }
    let has = |what: &str| lines.iter().any(|l| (l.starts_with("import ") || l.starts_with("from ") || l.contains("require(")) && l.contains(what));
    if js && draft.contains("assert") && !has("assert") { head.insert(0, "import assert from 'node:assert/strict';".into()) }
    if js && !has("node:test") && !has("vitest") && !has("jest") && has("node:assert") | head.iter().any(|h| h.contains("node:assert")) { head.insert(0, "import {test} from 'node:test';".into()) }
    if !js && draft.contains("pytest.") && !has("pytest") { head.insert(0, "import pytest".into()) }
    format!("{}\n{}", head.join("\n"), lines.join("\n").trim_start_matches('\n'))
}
/// The draft without these cases, or nothing if it cannot be taken apart safely.
pub(super) fn without(draft: &str, test: &str, gone: &[String]) -> Option<String> {
    let mut lines: Vec<&str> = draft.lines().collect();
    for name in gone {
        let at = lines.iter().position(|l| if test.ends_with(".py") { l.starts_with(&format!("def {name}(")) } else { ["'", "\"", "`"].iter().any(|q| l.starts_with(&format!("test({q}{name}{q}"))) })?;
        let (from, to) = if test.ends_with(".py") {
            let from = (0..at).rev().take_while(|i| lines[*i].starts_with('@')).last().unwrap_or(at);
            (from, (at + 1..lines.len()).find(|i| !lines[*i].is_empty() && !lines[*i].starts_with([' ', '\t', ')'])).unwrap_or(lines.len()))
        } else { (at, (at..lines.len()).find(|i| if *i == at { lines[*i].ends_with("});") } else { lines[*i] == "});" || lines[*i] == "})" })? + 1) };
        lines.drain(from..to);
    }
    Some(lines.join("\n").replace("\n\n\n", "\n\n"))
}
fn same(found: &str, name: &str) -> bool { found == name || found.strip_suffix(name).is_some_and(|r| r.ends_with('.')) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_import_is_written_as_the_file_gives_the_function_away() {
        let body = "test('a', () => { assert.equal(price(1), 1); });";
        let js = |draft: &str, source: &str| joined(draft, "src/price-price.test.js", &[("price", "src/price.js", source)]);
        let good = format!("import {{price}} from './price.js';\nimport {{ test }} from 'node:test';\nimport assert from 'node:assert/strict';\n\n{body}");
        assert_eq!(js(&format!("import {{ test }} from 'node:test';\nimport assert from 'node:assert/strict';\nimport price from './price';\n\n{body}"), "export function price(a) {}"), good);
        assert_eq!(js(body, "export default function price(a) {}"), format!("import {{test}} from 'node:test';\nimport assert from 'node:assert/strict';\nimport price from './price.js';\n{body}"));
        assert_eq!(joined("import pytest\nfrom rates import shipping\n\ndef test_a():\n    assert shipping(1) == 5", "tests/test_rates_shipping.py", &[("shipping", "shop/rates.py", "")]), "from shop.rates import shipping\nimport pytest\n\ndef test_a():\n    assert shipping(1) == 5");
    }
    #[test]
    fn single_cases_are_taken_out_whole() {
        let js = "import x;\n\ntest('one', () => {\n  f({\n    a: 1\n  });\n});\n\ntest(\"two\", () => { g(); });\ntest('three', () => {\n  h();\n});";
        assert_eq!(without(js, "a.test.js", &["one".into(), "two".into()]).unwrap(), "import x;\n\ntest('three', () => {\n  h();\n});");
        assert_eq!(without(js, "a.test.js", &["four".into()]), None);
        let py = "import a\n\n@mark\ndef test_one():\n    assert f(\n        1\n    )\n\ndef test_two():\n    assert g()";
        assert_eq!(without(py, "test_a.py", &["test_one".into()]).unwrap(), "import a\n\ndef test_two():\n    assert g()");
    }
}
