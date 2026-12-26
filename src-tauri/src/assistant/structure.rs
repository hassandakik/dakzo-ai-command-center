//! The functions of a project: which tests name them, how large and branched
//! they are, and whether a file holds parts that have nothing to do with each
//! other. A local model drafts a missing test or a simpler version of one
//! function. Every draft is checked and waits as a change for the owner. A
//! test counts as proven only when it passed with the function and failed
//! while the function was switched off, both read from newer test reports.
use super::{asking, cleanup, delivery, docs, files, fixer, proposals, store::{self, R}, tried::Tried, unused, work, Assistant};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, HashSet}, path::Path};

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Limits { lines: usize, decisions: usize }
fn limits(db: &rusqlite::Connection, project: &str) -> R<Limits> { let d = work::data(db, project, "structure")?; Ok(serde_json::from_value(d).unwrap_or(Limits { lines: 60, decisions: 12 })) }

#[derive(Clone)]
pub(super) struct Unit { pub path: String, pub ext: String, pub name: String, pub line: usize, pub from: usize, pub to: usize, pub decisions: usize, pub reachable: bool, pub tests: Vec<String> }
pub(super) struct Code { pub units: Vec<Unit>, tests: BTreeMap<String, String>, mixed: Vec<Value> }
fn words(t: &str) -> HashSet<&str> { t.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).filter(|w| w.len() > 2).collect() }
pub(super) fn family(ext: &str) -> &str { match ext { "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => "js", e => e } }
/// Unindented functions of one text, with their whole extent.
pub(super) fn functions(path: &str, text: &str) -> Vec<Unit> {
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e).to_owned();
    let lines: Vec<&str> = text.lines().collect();
    let end = if ext == "rs" { lines.iter().position(|l| l.trim() == "#[cfg(test)]").unwrap_or(lines.len()) } else { lines.len() };
    (0..end).filter_map(|n| {
        let (name, shared) = unused::definition(lines[n], &ext)?;
        let is = match family(&ext) { "js" => lines[n].contains("function") || lines[n].contains("=>") || lines[n].trim_end().ends_with('('), "py" => lines[n].contains("def "), "rs" => lines[n].contains("fn "), "go" => lines[n].starts_with("func "), _ => false };
        if !is { return None }
        let (from, to) = cleanup::extent(&lines, n + 1, &ext)?;
        let listed = || lines.iter().any(|l| l.starts_with("export {") && words(l).contains(name) || l.trim_start().starts_with("module.exports") && words(l).contains(name) || l.starts_with(&format!("exports.{name}")));
        Some(Unit { path: path.into(), name: name.into(), line: n + 1, from, to, decisions: lines[from - 1..to].iter().map(|l| super::checks::branches(l)).sum(), reachable: family(&ext) != "js" || shared || listed(), tests: vec![], ext: ext.clone() })
    }).collect()
}
/// Groups of functions that neither use each other nor a common name of the file.
fn parts(text: &str, units: &[Unit]) -> Vec<Vec<String>> {
    let lines: Vec<&str> = text.lines().collect();
    let own: Vec<&str> = lines.iter().filter_map(|l| unused::definition(l, &units.first()?.ext).map(|d| d.0)).collect();
    let uses: Vec<HashSet<&str>> = units.iter().map(|u| { let body = lines[u.from - 1..u.to].join("\n"); let w = words(&body).into_iter().map(str::to_owned).collect::<HashSet<_>>(); own.iter().copied().filter(|o| w.contains(*o)).collect() }).collect();
    let mut group: Vec<usize> = (0..units.len()).collect();
    for a in 0..units.len() { for b in a + 1..units.len() { if !uses[a].is_disjoint(&uses[b]) { let (x, y) = (group[a], group[b]); for g in &mut group { if *g == y { *g = x } } } } }
    let mut out: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (n, u) in units.iter().enumerate() { out.entry(group[n]).or_default().push(u.name.clone()) }
    out.into_values().filter(|p| p.len() > 1).collect()
}
pub(super) fn read(root: &Path, stop: &dyn Fn() -> bool) -> R<Code> {
    let (mut units, mut tests, mut mixed) = (Vec::new(), BTreeMap::new(), Vec::new());
    files::each_text(root, stop, &mut |path, text| {
        if !["js", "py", "rs", "go"].contains(&family(path.rsplit_once('.').map_or("", |(_, e)| e))) || path.ends_with(".min.js") { return }
        if unused::tested(path) { tests.insert(path.to_owned(), text.to_owned()); return }
        if let Some(at) = path.ends_with(".rs").then(|| text.find("#[cfg(test)]")).flatten() { tests.insert(path.to_owned(), text[at..].to_owned()); }
        let mine = functions(path, text);
        let p = if text.lines().count() > 200 { parts(text, &mine) } else { vec![] };
        if p.len() > 1 { mixed.push(json!({"path":path,"parts":p})) }
        units.extend(mine);
    })?;
    let known: Vec<(&String, HashSet<&str>)> = tests.iter().map(|(p, t)| (p, words(t))).collect();
    for u in &mut units { u.tests = known.iter().filter(|(p, w)| family(p.rsplit_once('.').map_or("", |(_, e)| e)) == family(&u.ext) && w.contains(u.name.as_str())).map(|(p, _)| (*p).clone()).take(5).collect() }
    Ok(Code { units, tests, mixed })
}
impl Code {
    /// The tests that mention a name.
    pub(super) fn mention(&self, ext: &str, name: &str) -> Vec<String> { self.tests.iter().filter(|(p, t)| family(p.rsplit_once('.').map_or("", |(_, e)| e)) == family(ext) && t.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == name)).map(|(p, _)| p.clone()).take(5).collect() }
}
/// The names of the test cases a text defines.
pub(super) fn cases(text: &str, ext: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for (n, l) in lines.iter().enumerate() {
        let name = match family(ext) {
            "js" => ["test(", "it("].iter().find_map(|s| l.strip_prefix(s)).and_then(|r| { let q = r.chars().next().filter(|c| "'\"`".contains(*c))?; r[1..].find(q).map(|e| r[1..=e].to_owned()) }),
            "py" => l.strip_prefix("def ").filter(|r| r.starts_with("test")).and_then(|r| r.split('(').next()).map(str::to_owned),
            "rs" => l.strip_prefix("fn ").filter(|_| n > 0 && lines[n - 1].starts_with("#[test]")).and_then(|r| r.split('(').next()).map(str::to_owned),
            _ => l.strip_prefix("func ").filter(|r| r.starts_with("Test")).and_then(|r| r.split('(').next()).map(str::to_owned),
        };
        out.extend(name);
    }
    out
}
/// Where a new test goes and what the model must know to write it.
fn plan(root: &Path, code: &Code, u: &Unit) -> (String, String) {
    let mut near: Vec<&String> = code.tests.keys().filter(|p| **p != u.path && family(p.rsplit_once('.').map_or("", |(_, e)| e)) == family(&u.ext)).collect();
    let dir = |p: &str| p.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
    near.sort_by_key(|p| (dir(p) != dir(&u.path), p.len()));
    let stem = u.path.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |(s, _)| s);
    let place = near.first().map_or_else(|| if u.ext == "py" { "tests/".into() } else { dir(&u.path) }, |p| dir(p));
    let example = near.first().and_then(|p| code.tests.get(*p)).map(|t| format!("\nAn existing test shows the style:\n{}", files::clip(t, 1500))).unwrap_or_default();
    match family(&u.ext) {
        "js" => {
            let ext = if u.ext.starts_with("ts") { u.ext.as_str() } else if u.ext == "jsx" { "js" } else { &u.ext };
            let path = format!("{place}{stem}-{}.test.{ext}", u.name);
            let package = std::fs::read_to_string(root.join("package.json")).unwrap_or_default();
            let kit = if package.contains("\"vitest\"") { "import {test,expect} from 'vitest'" } else if package.contains("\"jest\"") { "Jest, where test and expect are global" } else { "import {test} from 'node:test' and import assert from 'node:assert/strict'" };
            let to = fixer::relative(&path, &u.path);
            let to = if to.starts_with("../") { to } else { format!("./{to}") };
            (path, format!("Use {kit}. Import {} from '{to}'. Write each case as test('name', () => {{…}}).{example}", u.name))
        }
        "py" => { let module = u.path.trim_end_matches(".py").replace('/', "."); (format!("{place}test_{stem}_{}.py", u.name), format!("Use pytest. Import with: from {module} import {}. Each case is a function test_….{example}", u.name)) }
        "go" => (format!("{}{}_test.go", dir(&u.path), u.name.to_lowercase()), format!("Use the testing package, in the same package as the function. Each case is func Test….{example}")),
        _ => (u.path.clone(), format!("Write only the inside of a Rust module `mod {}_tests` that already has `use super::*;`. Each case is a function with #[test].", u.name)),
    }
}
/// A test of two functions together must use both for real.
const STANDING_IN: &[&str] = &["mock", "Mock", "stub", "spyOn", "patch(", "sinon", "fake"];
/// Generated tests only calculate; they reach no files, programs or network.
const REACHING: &[&str] = &["child_process", "subprocess", "os.system", "exec(", "eval(", "fetch(", "http://", "https://", "socket", "unlink", "rmSync", "remove_", "os.remove", "rmtree", "writeFile", "std::process", "std::fs", "os/exec", "net/http", "process.env", "os.environ"];
pub(super) fn cut(text: &str, u: &Unit) -> String { text.lines().skip(u.from - 1).take(u.to + 1 - u.from).collect::<Vec<_>>().join("\n") }
fn with(text: &str, u: &Unit, new: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    format!("{}{}\n{}", lines[..u.from - 1].concat(), new.trim_end(), lines[u.to.min(lines.len())..].concat())
}
/// A Rust file with the new cases in a module of their own at its end.
fn inside_rust(source: &str, label: &str, draft: &str) -> String {
    let inside = draft.lines().filter(|l| l.trim() != "use super::*;").map(|l| if l.is_empty() { String::new() } else { format!("    {l}") }).collect::<Vec<_>>().join("\n");
    format!("{}\n\n#[cfg(test)]\nmod {label}_tests {{\n    use super::*;\n{inside}\n}}\n", source.trim_end())
}
/// The function with its inside replaced by a stop, so its tests must fail.
fn off(text: &str, u: &Unit) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines[u.line - 1];
    let indent = |n: usize| " ".repeat(n);
    if u.ext == "py" { return Some(with(text, u, &format!("{}\n{}raise RuntimeError(\"switched off by DAKZO\")", lines[u.from - 1..u.line].join("\n"), indent(4)))) }
    let mut head = String::new();
    for l in &lines[u.line - 1..u.to - 1] {
        head.push_str(l); head.push('\n');
        if l.trim_end().ends_with('{') && head.matches('(').count() == head.matches(')').count() {
            let stop = match family(&u.ext) { "js" => "throw new Error('switched off by DAKZO');", "rs" => "panic!(\"switched off by DAKZO\")", _ => "panic(\"switched off by DAKZO\")" };
            let above = lines[u.from - 1..u.line - 1].iter().map(|l| format!("{l}\n")).collect::<String>();
            return Some(with(text, u, &format!("{above}{head}{}{stop}\n{}", indent(2), lines[u.to - 1])));
        }
    }
    let _ = first;
    None
}
pub(super) fn about(db: &rusqlite::Connection, id: &str, v: &Value) -> R<()> { store::one(db, "UPDATE records SET data=json_set(data,'$.about',json(?2)) WHERE id=?1", &[&id, &v.to_string()]) }

/// When a file was last written.
pub(super) fn changed(root: &Path, p: &str) -> i64 { std::fs::metadata(root.join(p)).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64) }

impl Assistant {
    pub(super) fn structure(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let code = read(&root, &|| false)?;
        let twins: Vec<Value> = super::twins::find(&root, &code, &|| false)?.iter().map(super::twins::show).collect();
        let db = self.inner.db()?;
        let most = limits(&db, project)?;
        // What the owner protected comes first and says why.
        let rules = super::rules::of(&db, project)?;
        let ruled = |u: &Unit| super::rules::covering(&root, &rules, &u.path).map(|r| r.iter().map(|r| r.text.clone()).collect::<Vec<_>>()).unwrap_or_default();
        let show = |u: &Unit| json!({"path":u.path,"name":u.name,"rules":ruled(u),"line":u.line,"lines":u.to + 1 - u.from,"decisions":u.decisions,"tests":u.tests,"reachable":u.reachable});
        let mut missing: Vec<&Unit> = code.units.iter().filter(|u| u.tests.is_empty()).collect();
        missing.sort_by_cached_key(|u| (!u.reachable, ruled(u).is_empty(), std::cmp::Reverse((u.decisions, u.to - u.from))));
        let mut large: Vec<&Unit> = code.units.iter().filter(|u| u.decisions > most.decisions || u.to + 1 - u.from > most.lines).collect();
        // What branches most is hardest to change safely, so it comes first.
        large.sort_by_key(|u| std::cmp::Reverse((u.decisions, u.to - u.from)));
        let mut drafts = store::rows(&db, "SELECT id,name,state,data FROM records WHERE project_id=?1 AND kind='proposal' AND state IN('open','applied','verified','applying') AND json_extract(data,'$.kind') IN('test','refactor','probe') ORDER BY created_ms DESC,rowid DESC LIMIT 20", &[&project])?;
        for d in &mut drafts { work::unpack(d, "data"); let x = d["data"].take(); if let Some(o) = d.as_object_mut() { o.remove("data"); } d["kind"] = x["kind"].clone(); d["about"] = x["about"].clone(); d["tests"] = x["tests"].clone() }
        Ok(json!({"functions":code.units.len(),"tested":code.units.iter().filter(|u| !u.tests.is_empty()).count(),"limits":most,"missing":missing.iter().take(40).map(|u| show(u)).collect::<Vec<_>>(),"large":large.iter().take(40).map(|u| show(u)).collect::<Vec<_>>(),"mixed":code.mixed,"twins":twins,"drafts":drafts,"job":asking::job(&db, project, "structure")?}))
    }
    pub(super) fn save_structure(&self, project: &str, l: Limits) -> R<Value> {
        if !(10..=2000).contains(&l.lines) || !(3..=200).contains(&l.decisions) { return Err("SETTING_REJECTED") }
        work::put(&*self.inner.db()?, project, "structure", &json!(l))?;
        self.structure(project)
    }
    fn unit(root: &Path, path: &str, name: &str) -> R<(Code, Unit, String)> {
        let code = read(root, &|| false)?;
        let u = code.units.iter().find(|u| u.path == path && u.name == name).cloned().ok_or("NOT_FOUND")?;
        let text = files::read_text(root, path)?;
        Ok((code, u, text))
    }
    /// With `other`, a function of another file it calls, both are tested together.
    pub(super) fn draft_test(&self, project: &str, path: &str, name: &str, other: Option<(String, String)>) -> R<Value> {
        let root = self.project_root(project)?;
        let (code, u, text) = Self::unit(&root, path, name)?;
        if !u.reachable { return Err("TEST_NOT_REACHABLE") }
        let (mut target, mut how) = plan(&root, &code, &u);
        let rules: Vec<String> = { let all = super::rules::of(&*self.inner.db()?, project)?; super::rules::covering(&root, &all, path)?.iter().map(|r| r.text.clone()).collect() };
        if !rules.is_empty() { how.push_str(&format!("\n\nThe owner's rules for this file:\n- {}\nIf this function decides about one, add a test that fails when the rule is broken, and put the word \"rule\" in its name.", rules.join("\n- "))) }
        let mate = match &other {
            None => None,
            Some((p, n)) => {
                let v = code.units.iter().find(|v| v.path == *p && v.name == *n).cloned().ok_or("NOT_FOUND")?;
                let label = format!("{}{}{n}", u.name, if family(&u.ext) == "js" { "-with-" } else { "_with_" });
                if u.ext != "rs" { let old = if u.ext == "go" { u.name.to_lowercase() } else { u.name.clone() }; if let Some(at) = target.rfind(&old) { target.replace_range(at..at + old.len(), &label); } how = how.replacen("Use pytest.", "Use pytest, no mocks.", 1); }
                how.push_str(&format!("\n\nTest {} together with the real {n} it calls. Never replace {n} by a stand-in. Choose values where the result of {n} changes the result of {}.\nIn {p}:\n{}", u.name, u.name, cut(&files::read_text(&root, p)?, &v)));
                Some((v, label))
            }
        };
        if u.ext != "rs" && files::resolve(&root, &target)?.exists() { return Err("TEST_FILE_EXISTS") }
        let (p, what) = (project.to_owned(), format!("{name}{} · {path}", mate.as_ref().map_or(String::new(), |m| format!(" + {}", m.0.name))));
        self.draft_later(project, "structure", &what, move |me, stop| {
            let (model, max) = me.inner.writer(true)?;
            // The function that is switched off: the other one, if two work together.
            let (gone, label) = match &mate { Some((v, l)) => (v, l.clone()), None => (&u, u.name.clone()) };
            let source = files::read_text(&root, &gone.path)?;
            let dead = off(&source, gone);
            let write = |hint: &str| -> R<(String, Vec<String>)> {
                let mut draft = me.inner.code_model(&model, max, "You write tests for one existing function. Test what it does now: normal values, limits and errors, in two to five short cases with different names. The tests only calculate: no files, network or programs.",
                    &format!("{how}\n\nThe function in {}:\n{}{hint}", u.path, cut(&text, &u)), stop)?;
                // A case that was cut off in the middle is no case.
                if family(&u.ext) == "js" && !draft.ends_with(')') && !draft.ends_with(';') { if let Some(end) = draft.rfind("\n});") { draft.truncate(end + 4) } }
                if u.ext == "py" || family(&u.ext) == "js" {
                    let mut taken = vec![(u.name.as_str(), u.path.as_str(), text.as_str())];
                    if let Some((v, _)) = &mate { if words(&draft).contains(v.name.as_str()) { taken.push((v.name.as_str(), v.path.as_str(), source.as_str())) } }
                    draft = super::tried::joined(&draft, &target, &taken);
                }
                let names = cases(&draft, &u.ext);
                if names.is_empty() || !words(&draft).contains(u.name.as_str()) || !["assert", "expect(", "t.Error", "t.Fatal"].iter().any(|a| draft.contains(a)) { return Err("TEST_DRAFT_EMPTY") }
                if REACHING.iter().any(|w| draft.contains(w)) { return Err("TEST_DRAFT_REACHES") }
                if mate.is_some() && STANDING_IN.iter().any(|w| draft.contains(w)) { return Err("TEST_DRAFT_MOCKS") }
                Ok((draft, names))
            };
            // Tried up to three times; the best attempt is shown, with what the runs said.
            let (mut best, mut hint): (Option<(u8, String, Vec<String>, Tried, Vec<String>)>, String) = (None, String::new());
            for turn in 1..=3 {
                let (mut draft, mut names) = match write(&hint) { Ok(d) => d, Err(code) if best.is_none() || ["CANCELLED", "EMERGENCY_STOP_LATCHED"].contains(&code) => return Err(code), Err(_) => break };
                let look = |draft: &str, names: &[String]| if u.ext == "rs" {
                    // The cases stand below the function; it is switched off in the same file, or in the other one.
                    let below = |source: &str| inside_rust(source, &label, draft);
                    let without = dead.as_deref().map(|t| if gone.path == u.path { below(t) } else { t.to_owned() });
                    me.try_draft(&root, (&target, &below(&text)), without.as_deref().map(|t| (gone.path.as_str(), t)), names, Some(&format!("{label}_tests")), stop)
                } else { me.try_draft(&root, (&target, &format!("{draft}\n")), dead.as_deref().map(|t| (gone.path.as_str(), t)), names, None, stop) };
                let mut tried = look(&draft, &names)?;
                // Good cases are not lost because of others that fail or prove nothing.
                let mut left_out: Vec<String> = vec![];
                loop {
                    let bad: Vec<String> = match &tried { Tried::Failed(_, good) if !good.is_empty() => names.iter().filter(|n| !good.contains(n)).cloned().collect(), Tried::Passed(weak) if dead.is_some() => weak.clone(), _ => break };
                    if bad.is_empty() || bad.len() >= names.len() { break }
                    let Some(less) = super::tried::without(&draft, &target, &bad) else { break };
                    draft = less;
                    names.retain(|n| !bad.contains(n));
                    left_out.extend(bad);
                    tried = look(&draft, &names)?;
                }
                let (good, told) = match &tried {
                    Tried::Not(_) => (4, String::new()),
                    Tried::Passed(weak) if weak.is_empty() => (3, String::new()),
                    Tried::Passed(weak) => (2, format!("These cases also pass when the function is switched off, so they test nothing: {}. Check the result for fixed values in every case.", weak.join("; "))),
                    Tried::Failed(why, _) => (1, format!("It fails:\n{why}\nWork out the right results from the function itself. Test only what it really does.")),
                };
                hint = format!("\n\nYour last test:\n{draft}\n\n{told}");
                if best.as_ref().is_none_or(|b| b.0 < good) { best = Some((good, draft, names, tried, left_out)) }
                if good > 2 || turn == 3 { break }
            }
            let (_, draft, names, tried, left_out) = best.ok_or("TEST_DRAFT_EMPTY")?;
            let new = if u.ext == "rs" { inside_rust(&files::read_text(&root, &u.path)?, &label, &draft) } else { format!("{draft}\n") };
            let mut facts = vec![json!({"fact":"test_for","value":format!("{} · {}:{}{}", u.name, u.path, u.line, mate.as_ref().map_or(String::new(), |(v, _)| format!(" + {} · {}:{}", v.name, v.path, v.line)))}), json!({"fact":"test_cases","value":names.join("; ")})];
            // Whether a test speaks about the rule at all; the owner judges how well.
            if !rules.is_empty() {
                let own: Vec<&str> = names.iter().map(String::as_str).filter(|n| n.to_lowercase().contains("rule")).collect();
                facts.push(json!({"fact":if own.is_empty() { "test_rule_none" } else { "test_rule" },"value":rules.join("; ")}));
                if !own.is_empty() { facts.push(json!({"fact":"test_rule_cases","value":own.join("; ")})) }
            }
            match &tried {
                Tried::Not(why) if why.is_empty() => {}
                Tried::Not(why) => facts.push(json!({"fact":"tried_not","value":why})),
                Tried::Failed(why, _) => facts.push(json!({"fact":"tried_failed","value":why,"warn":true})),
                Tried::Passed(weak) if weak.is_empty() => facts.push(json!({"fact":"tried_proven","value":names.join("; ")})),
                Tried::Passed(weak) if dead.is_some() => facts.push(json!({"fact":"tried_weak","value":weak.join("; "),"warn":true})),
                Tried::Passed(_) => facts.push(json!({"fact":"tried_passed","value":""})),
            }
            if !left_out.is_empty() { facts.push(json!({"fact":"tried_left_out","value":left_out.join("; "),"warn":true})) }
            facts.push(json!({"fact":"written_by","value":model}));
            let id = proposals::propose(&me.inner, &p, "test", &match &mate { Some((v, _)) => format!("Add tests for {} with {}", u.name, v.name), None => format!("Add tests for {}", u.name) }, &json!(facts), vec![(target, Some(new))])?;
            about(&*me.inner.db()?, &id, &json!({"path":gone.path,"name":gone.name,"with":mate.is_some(),"cases":names}))?;
            Ok(json!({"id":id}))
        })
    }
    fn draft(&self, id: &str, kind: &str) -> R<(String, String, Value)> {
        let mut r = store::rows(&*self.inner.db()?, "SELECT project_id,state,data FROM records WHERE id=?1 AND kind='proposal' AND json_extract(data,'$.kind')=?2", &[&id, &kind])?.pop().ok_or("NOT_FOUND")?;
        work::unpack(&mut r, "data");
        Ok((r["project_id"].as_str().unwrap_or("").into(), r["state"].as_str().unwrap_or("").into(), r["data"].take()))
    }
    /// Prepares switching the tested function off, to see its test fail.
    pub(super) fn switch_off(&self, id: &str) -> R<Value> {
        let (project, state, data) = self.draft(id, "test")?;
        if state != "verified" { return Err("TEST_NOT_PASSED_YET") }
        let mut a = data["about"].clone();
        if a["probe"].as_str().is_some_and(|p| self.draft(p, "probe").is_ok_and(|(_, s, _)| ["open", "applied", "applying"].contains(&s.as_str()))) { return Err("PROBE_WAITS") }
        let root = self.project_root(&project)?;
        let (path, name) = (a["path"].as_str().unwrap_or("").to_owned(), a["name"].as_str().unwrap_or("").to_owned());
        let (_, u, text) = Self::unit(&root, &path, &name)?;
        let probe = proposals::propose(&self.inner, &project, "probe", &format!("Switch {name} off for one test run"), &json!([{"fact":"probe","value":format!("{path}:{}", u.line)}]), vec![(path, Some(off(&text, &u).ok_or("PROBE_NOT_POSSIBLE")?))])?;
        a["probe"] = probe.clone().into();
        about(&*self.inner.db()?, id, &a)?;
        Ok(json!({"id":probe}))
    }
    /// Reads the run without the function and puts the function back.
    pub(super) fn prove_test(&self, id: &str, report: &str) -> R<Value> {
        let (project, _, data) = self.draft(id, "test")?;
        let mut a = data["about"].clone();
        let probe = a["probe"].as_str().ok_or("PROBE_MISSING")?.to_owned();
        let (_, state, p) = self.draft(&probe, "probe")?;
        if state != "applied" { return Err("PROBE_MISSING") }
        let (root, report) = (self.project_root(&project)?, report.trim().replace('\\', "/"));
        let since = p["applied_ms"].as_i64().unwrap_or(i64::MAX);
        let mut results = Vec::new();
        for c in a["cases"].as_array().into_iter().flatten().filter_map(Value::as_str) { results.push((c.to_owned(), delivery::outcome(&root, &report, since, c)?)) }
        if results.iter().all(|r| r.1.is_none()) { return Err("PROBE_CASES_MISSING") }
        self.undo_proposal(&probe)?;
        let weak: Vec<&String> = results.iter().filter(|r| r.1 != Some(false)).map(|r| &r.0).collect();
        a["proven"] = weak.is_empty().into();
        a["weak"] = json!(weak);
        a["proven_ms"] = store::now_ms().into();
        about(&*self.inner.db()?, id, &a)?;
        Ok(a)
    }
    /// Drafts a simpler version of one function that its tests already cover.
    pub(super) fn refactor(&self, project: &str, path: &str, name: &str, report: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let (_, u, text) = Self::unit(&root, path, name)?;
        let most = limits(&*self.inner.db()?, project)?;
        if u.decisions <= most.decisions && u.to + 1 - u.from <= most.lines { return Err("REFACTOR_NOT_JUSTIFIED") }
        if u.tests.is_empty() { return Err("REFACTOR_NEEDS_TEST") }
        let since = std::iter::once(path).chain(u.tests.iter().map(String::as_str)).map(|p| changed(&root, p)).max().unwrap_or(0);
        let before = delivery::names(&root, &report.trim().replace('\\', "/"), since)?;
        let (p, what) = (project.to_owned(), format!("{name} · {path}"));
        self.draft_later(project, "structure", &what, move |me, stop| {
            let (model, max) = me.inner.writer(true)?;
            let old = cut(&text, &u);
            let v = me.inner.ask_model(&model, max, "You simplify one function without changing what it does. Keep its name, parameters and results. Split it into small helper functions with clear names, use early returns, remove repetition. Give the complete new code of the function and its helpers, nothing else of the file.",
                &format!("File {}, {} lines and {} decisions:\n{old}", u.path, u.to + 1 - u.from, u.decisions), &json!({"code":{"type":"string"},"why":{"type":"string"}}), stop)?;
            let mut draft = v["code"].as_str().unwrap_or("").trim().to_owned();
            if let Some(inner) = draft.strip_prefix("```") { draft = inner.split_once('\n').map_or("", |x| x.1).trim_end().trim_end_matches("```").trim_end().to_owned() }
            let new = with(&text, &u, &draft);
            let (was, now) = (functions(&u.path, &text), functions(&u.path, &new));
            let head = |t: &str, x: &Unit| docs::head(&t.lines().collect::<Vec<_>>(), x.line - 1, &x.ext);
            let after = now.iter().find(|x| x.name == u.name).ok_or("REFACTOR_CHANGES_INTERFACE")?;
            if head(&new, after) != head(&text, &u) || was.iter().any(|w| !now.iter().any(|n| n.name == w.name)) { return Err("REFACTOR_CHANGES_INTERFACE") }
            let mut seen = HashSet::new();
            if now.iter().any(|n| !seen.insert(n.name.as_str())) { return Err("REFACTOR_NOT_SIMPLER") }
            let fresh: Vec<&Unit> = now.iter().filter(|n| n.name == u.name || !was.iter().any(|w| w.name == n.name)).collect();
            let (worst, sum) = (fresh.iter().map(|n| n.decisions).max().unwrap_or(0), fresh.iter().map(|n| n.decisions).sum::<usize>());
            // Fewer lines alone are no reason; the hardest part must get easier.
            if worst * 4 > u.decisions * 3 && u.decisions > most.decisions || after.to - after.from >= u.to - u.from || sum > u.decisions + u.decisions / 3 + 2 { return Err("REFACTOR_NOT_SIMPLER") }
            let id = proposals::propose(&me.inner, &p, "refactor", &format!("Simplify {}", u.name), &json!([{"fact":"refactor_decisions","value":format!("{} → {worst}", u.decisions)},{"fact":"refactor_lines","value":format!("{} → {}", u.to + 1 - u.from, after.to + 1 - after.from)},{"fact":"refactor_tests","value":format!("{} · {}", before.len(), u.tests.join(", "))},{"fact":"refactor_why","value":files::clip(v["why"].as_str().unwrap_or(""), 400)},{"fact":"written_by","value":model}]), vec![(u.path.clone(), Some(new))])?;
            about(&*me.inner.db()?, &id, &json!({"path":u.path,"name":u.name,"before":before}))?;
            Ok(json!({"id":id}))
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn functions_are_measured_and_switched_off_without_losing_their_head() {
        let js = "// Tax.\nexport function tax(\n  a,\n  b,\n) {\n  if (a && b) { return 1 }\n  return 2;\n}\nexport const one = (x) => x + 1;\n";
        let f = functions("a.js", js);
        assert_eq!(f.iter().map(|u| (u.name.as_str(), u.from, u.to, u.decisions)).collect::<Vec<_>>(), [("tax", 1, 8, 2), ("one", 9, 9, 0)]);
        assert_eq!(off(js, &f[0]).unwrap(), "// Tax.\nexport function tax(\n  a,\n  b,\n) {\n  throw new Error('switched off by DAKZO');\n}\nexport const one = (x) => x + 1;\n");
        assert_eq!(off(js, &f[1]), None);
        let py = "def tax(a):\n    if a:\n        return 1\n    return 2\n\n\nx = tax(1)\n";
        assert_eq!(off(py, &functions("a.py", py)[0]).unwrap(), "def tax(a):\n    raise RuntimeError(\"switched off by DAKZO\")\n\n\nx = tax(1)\n");
        assert!(functions("a.rs", "fn a_one() -> u8 {\n    1\n}\n#[cfg(test)]\nmod tests {\n}\nfn b_two() -> u8 {\n    1\n}\n").len() == 1);
        assert_eq!(cases("test('adds', () => {})\n  it(\"halts\", x)\n", "js"), ["adds", "halts"]);
        assert_eq!(cases("#[test]\nfn adds() {\n}\nfn helper() {}\n", "rs"), ["adds"]);
    }
    #[test]
    fn unrelated_parts_of_a_file_are_named() {
        let t = "const rate = 2;\nexport function net(a) {\n  return a * rate;\n}\nexport function gross(a) {\n  return net(a) + rate;\n}\nexport function send(a) {\n  return post(a);\n}\nfunction post(a) {\n  return a;\n}\nexport function alone() {\n  return 1;\n}\n";
        assert_eq!(parts(t, &functions("a.js", t)), [vec!["net", "gross"], vec!["send", "post"]]);
    }
}
