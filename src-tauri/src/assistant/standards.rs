//! Coding standards and architecture rules of one project. The owner sets
//! them; a plain check finds violations without running project code. A chat
//! cannot save or commit a file that would add a new violation.
use super::{files, flow, links, store::R, unused, work, Assistant};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path};

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule { pub kind: String, pub files: String, pub value: String }
#[derive(Serialize, Clone, PartialEq, Debug)]
pub(super) struct Violation { pub rule: String, pub path: String, pub line: usize, pub note: String, #[serde(skip)] key: String }

const STYLES: &[&str] = &["kebab", "snake", "camel", "pascal"];
const LIMIT: usize = 300;

/// `*` stays inside one folder, `**` crosses folders, `?` is one character.
pub(super) fn matches(pattern: &str, path: &str) -> bool {
    fn go(p: &[u8], s: &[u8], fuel: &mut u32) -> bool {
        if *fuel == 0 { return false }
        *fuel -= 1;
        match p {
            [] => s.is_empty(),
            [b'*', b'*', b'/', rest @ ..] => go(rest, s, fuel) || (0..s.len()).any(|i| s[i] == b'/' && go(rest, &s[i + 1..], fuel)),
            [b'*', b'*', rest @ ..] => (0..=s.len()).any(|i| go(rest, &s[i..], fuel)),
            [b'*', rest @ ..] => (0..=s.len()).take_while(|i| *i == 0 || s[i - 1] != b'/').any(|i| go(rest, &s[i..], fuel)),
            [b'?', rest @ ..] => s.first().is_some_and(|c| *c != b'/') && go(rest, &s[1..], fuel),
            [c, rest @ ..] => s.first() == Some(c) && go(rest, &s[1..], fuel),
        }
    }
    go(pattern.as_bytes(), path.as_bytes(), &mut 20_000)
}
fn styled(name: &str, style: &str) -> bool {
    let first = name.chars().next();
    let only = |f: fn(char) -> bool, extra: &str| name.chars().all(|c| f(c) || c.is_ascii_digit() || extra.contains(c));
    match style {
        "kebab" => only(|c| c.is_ascii_lowercase(), "-"),
        "snake" => only(|c| c.is_ascii_lowercase(), "_"),
        "camel" => first.is_some_and(|c| c.is_ascii_lowercase()) && only(|c| c.is_ascii_alphabetic(), ""),
        _ => first.is_some_and(|c| c.is_ascii_uppercase()) && only(|c| c.is_ascii_alphabetic(), ""),
    }
}
/// The last text in quotes of a line.
fn last(line: &str) -> Option<&str> { let at = line.rfind(['"', '\''])?; let q = line[at..].chars().next()?; let from = line[..at].rfind(q)?; Some(&line[from + 1..at]) }
/// What an import of JavaScript or TypeScript names, as written.
pub(super) fn target<'a>(path: &str, line: &'a str) -> Option<&'a str> {
    let line = line.trim();
    if !matches!(path.rsplit_once('.').map_or("", |(_, e)| e), "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte") { return None }
    if line.starts_with("import ") || line.starts_with("export ") && line.contains(" from ") || line.starts_with('}') && line.contains(" from ") || line.contains("require(") || line.contains("import(") { last(line) } else { None }
}
/// The project path an import line leads to, if it names one.
pub(super) fn import(path: &str, line: &str) -> Option<String> {
    let line = line.trim();
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
    let quoted = || last(line);
    match ext {
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte" => {
            let target = target(path, line)?;
            if let Some(p) = super::aliases::place(path, target) { return Some(p) }
            if !target.starts_with('.') { return Some(target.trim_start_matches("@/").trim_start_matches("~/").to_owned()) }
            let mut parts: Vec<&str> = path.split('/').collect();
            parts.pop();
            for part in target.split('/') { match part { "." | "" => {} ".." => { parts.pop(); } p => parts.push(p) } }
            Some(parts.join("/"))
        }
        "py" => { let rest = line.strip_prefix("from ").or_else(|| line.strip_prefix("import "))?; Some(rest.split([' ', ',', ';']).next()?.trim_start_matches('.').replace('.', "/")) }
        "rs" => { let rest = line.strip_prefix("pub ").unwrap_or(line).strip_prefix("use ")?; Some(rest.split(['{', ';', ' ']).next()?.trim_start_matches("crate::").replace("::", "/")) }
        "java" | "kt" | "cs" | "scala" => { let rest = line.strip_prefix("import ").or_else(|| line.strip_prefix("using "))?; Some(rest.trim_end_matches(';').trim().replace('.', "/")) }
        "go" | "php" | "rb" | "dart" => line.starts_with("import ").then(quoted).flatten().or_else(|| line.contains("require").then(quoted).flatten()).map(str::to_owned),
        _ => None,
    }
}
const FOLLOWED: &[&str] = &["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "rs", "java", "kt", "cs", "go", "php"];
fn mentions(l: &str, w: &str) -> bool { let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$'; l.match_indices(w).any(|(i, _)| !l[..i].ends_with(|c| part(c) || c == '.') && !l[i + w.len()..].starts_with(part)) }
/// Other names the file gives to something forbidden, such as `os.system`
/// taken in as `system`, and the line from which they count.
fn other_names(value: &str, ext: &str, lines: &[String]) -> Vec<(usize, String)> {
    let plain = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$');
    let Some((thing, part)) = value.trim_end_matches('(').rsplit_once('.').filter(|(a, b)| plain(b) && a.split('.').all(plain)) else { return vec![] };
    let mut out = Vec::new();
    for (n, l) in lines.iter().enumerate() {
        let l = l.trim().trim_end_matches(';');
        if ext == "py" {
            if let Some(r) = l.strip_prefix("import ") { for one in r.split(',') { if let Some((_, b)) = one.trim().split_once(" as ").filter(|(a, _)| a.trim() == thing) { out.push((n + 1, format!("{}.{part}", b.trim()))) } } }
            if let Some(r) = l.strip_prefix(&format!("from {thing} import ")) { for one in r.trim_matches(['(', ')']).split(',') { let (a, b) = one.trim().split_once(" as ").unwrap_or((one.trim(), one.trim())); if a == part { out.push((n + 1, b.trim().to_owned())) } } }
        }
        let Some((left, right)) = l.split_once('=') else { continue };
        let left = ["const ", "let ", "var "].iter().find_map(|k| left.trim().strip_prefix(k)).unwrap_or(left).trim();
        if right.trim() == thing {
            if plain(left) { out.push((n + 1, format!("{left}.{part}"))) }
            else if let Some(all) = left.strip_prefix('{').and_then(|x| x.strip_suffix('}')) { for one in all.split(',') { let (a, b) = one.split_once(':').unwrap_or((one, one)); if a.trim() == part { out.push((n + 1, b.trim().to_owned())) } } }
        } else if right.trim() == format!("{thing}.{part}") && plain(left) { out.push((n + 2, left.to_owned())) }
    }
    out
}
/// Every import of a file with its line, also when it goes over several
/// lines, names more than one place, or takes the place from a variable.
fn imports(path: &str, ext: &str, text: &str) -> Vec<(usize, String)> {
    if !FOLLOWED.contains(&ext) { return text.lines().enumerate().filter_map(|(n, l)| import(path, l).map(|t| (n, t))).collect() }
    let values = flow::Flow::read(ext, text);
    let mut out = Vec::new();
    for (n, l) in values.lines.iter().enumerate() {
        let t = l.trim();
        if ext == "py" {
            if let Some(r) = t.strip_prefix("import ") { out.extend(r.split(',').filter_map(|one| import(path, &format!("import {}", one.trim()))).map(|x| (n, x))); continue }
            if let Some(m) = t.split_once("import_module(").and_then(|x| quoted(values.written(n, x.1.trim_end_matches(')')))) { out.push((n, m.trim_start_matches('.').replace('.', "/"))); continue }
        }
        if ext == "rs" {
            // `use crate::{a::b, c}` and a full path in the code itself.
            if let Some(r) = t.strip_prefix("pub ").unwrap_or(t).strip_prefix("use ") { let whole = values.statement(n, r).replace('\n', " "); if let Some((head, rest)) = whole.split_once('{') { let head = head.trim().trim_start_matches("crate::"); for one in rest.split(['{', ',', '}', ';']) { let one = one.trim(); if !one.is_empty() { out.push((n, format!("{head}{one}").trim_end_matches("::").replace("::", "/"))) } } continue } }
            else { for (i, _) in t.match_indices("crate::") { let p: String = t[i + 7..].chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':').collect(); out.push((n, p.trim_end_matches(':').replace("::", "/"))) } continue }
        }
        if let Some(to) = import(path, t) { out.push((n, to)); continue }
        // `require(name)` where the name was written out before.
        if let Some(q) = ["require(", "import("].iter().find_map(|k| t.split_once(k)).and_then(|x| quoted(values.written(n, flow::first(x.1, false)))) { out.extend(import(path, &format!("require('{q}')")).map(|x| (n, x))); }
    }
    out
}
fn quoted(t: Option<String>) -> Option<String> { let t = t?; let t = t.trim().trim_end_matches(';'); let q = t.chars().next().filter(|c| "\"'`".contains(*c))?; t[1..].strip_suffix(q).filter(|x| !x.contains([q, '$'])).map(str::to_owned) }
/// Everything one file does against the rules. `line` 0 means the whole file.
pub(super) fn of_file(rules: &[Rule], path: &str, text: &str) -> Vec<Violation> {
    let mut out = Vec::new();
    for r in rules.iter().filter(|r| matches(&r.files, path)) {
        let mut add = |line: usize, note: String, content: &str| if out.len() < LIMIT { out.push(Violation { rule: r.kind.clone(), path: path.into(), line, note, key: format!("{}\n{}\n{}\n{}", r.kind, r.files, r.value, content.trim()) }) };
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        match r.kind.as_str() {
            "file_names" => { let name = path.rsplit('/').next().unwrap_or(""); let stem = name.trim_start_matches(['_', '.']).split('.').next().unwrap_or(""); if !styled(stem, &r.value) { add(0, format!("{name} ({})", r.value), "") } }
            "function_names" => for (n, l) in text.lines().enumerate() {
                let Some((name, _)) = unused::definition(l, ext).filter(|_| ["fn ", "function", "def ", "func "].iter().any(|w| l.contains(w))) else { continue };
                // Components of a user interface begin with a capital letter by design.
                if !styled(name, &r.value) && !(r.value == "camel" && ["tsx", "jsx"].contains(&ext) && styled(name, "pascal")) { add(n + 1, format!("{name} ({})", r.value), name) }
            },
            "forbidden" => {
                // A rule about code is not broken by a comment; a rule such as "TODO" is.
                let code = r.value.contains(['.', '(']) && FOLLOWED.contains(&ext);
                let clean = if code { flow::code(ext, text) } else { vec![] };
                let other = if code { other_names(&r.value, ext, &clean) } else { vec![] };
                for (n, l) in text.lines().enumerate() {
                    let seen = if code { clean[n].as_str() } else { l };
                    if seen.contains(&r.value) || other.iter().any(|(from, w)| n + 1 >= *from && mentions(seen, w)) { add(n + 1, r.value.clone(), l) }
                }
            }
            "boundary" => for (n, to) in imports(path, ext, text) { if matches(&r.value, &to) || matches(&r.value, &format!("{to}/index")) || matches(&r.value, &format!("src/{to}")) { add(n + 1, format!("{to} ({})", r.value), &to) } },
            "max_lines" => { let (n, max) = (text.lines().count(), r.value.parse().unwrap_or(usize::MAX)); if n > max { add(0, format!("{n} > {max}"), "") } }
            "max_width" => { let max = r.value.parse().unwrap_or(usize::MAX); for (n, l) in text.lines().enumerate() { let w = l.chars().count(); if w > max { add(n + 1, format!("{w} > {max}"), l) } } }
            "indent" => for (n, l) in text.lines().enumerate() { let lead = &l[..l.len() - l.trim_start().len()]; if lead.contains(if r.value == "tabs" { ' ' } else { '\t' }) && !(r.value == "tabs" && l.trim_start().starts_with('*')) { add(n + 1, r.value.clone(), l) } },
            "clean_ends" => {
                for (n, l) in text.lines().enumerate() { if l.ends_with([' ', '\t']) && !(ext == "md" && l.ends_with("  ")) { add(n + 1, "␠".into(), l) } }
                if !text.is_empty() && !text.ends_with('\n') { add(text.lines().count(), "⏎".into(), "end") }
            }
            _ => {}
        }
    }
    out
}
/// Violations a change adds. What was wrong before does not hold up other work.
pub(super) fn added(rules: &[Rule], path: &str, before: Option<&str>, after: &str) -> Vec<Violation> {
    let mut old: HashMap<String, usize> = HashMap::new();
    for v in before.map(|b| of_file(rules, path, b)).unwrap_or_default() { *old.entry(v.key).or_default() += 1 }
    of_file(rules, path, after).into_iter().filter(|v| match old.get_mut(&v.key) { Some(n) if *n > 0 => { *n -= 1; false } _ => true }).collect()
}
pub(super) fn listed(found: &[Violation]) -> String {
    found.iter().take(60).map(|v| format!("- {}{}: {} {}\n", v.path, if v.line > 0 { format!(":{}", v.line) } else { String::new() }, v.rule, v.note)).collect()
}
pub(super) fn of(db: &Connection, project: &str) -> R<Vec<Rule>> {
    let v = work::data(db, project, "standards")?;
    if v.is_null() { Ok(vec![]) } else { serde_json::from_value(v).map_err(|_| "STANDARDS_UNREADABLE") }
}
/// Told to the model, so that it can keep them from the start.
pub(super) fn prompt(db: &Connection, project: &str) -> R<String> {
    let rules = of(db, project)?;
    if rules.is_empty() { return Ok(String::new()) }
    Ok(format!("Coding standards set by the owner. A change that breaks one is refused:\n{}", rules.iter().map(|r| format!("- {} for {}: {}\n", r.kind, r.files, r.value)).collect::<String>()))
}
/// Forbidden places reached through a file that only hands names on.
fn through(root: &Path, rules: &[Rule], stop: &dyn Fn() -> bool, out: &mut Vec<Violation>) -> R<()> {
    let _shortcuts = super::aliases::of(root);
    let mut flows = std::collections::BTreeMap::new();
    files::each_text(root, stop, &mut |path, text| { if ["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py"].contains(&links::ext(path)) { flows.insert(path.to_owned(), flow::Flow::read(links::ext(path), text)); } })?;
    let all = links::Links::read(&flows);
    for (path, f) in &flows {
        for (name, first, end) in all.origins(path) {
            if first.0 == end.0 || end.0 == *path { continue }
            for r in rules.iter().filter(|r| r.kind == "boundary" && matches(&r.files, path)) {
                let hit = |p: &str| matches(&r.value, p) || matches(&r.value, p.rsplit_once('.').map_or(p, |x| x.0));
                if !hit(&end.0) || hit(&first.0) { continue }
                let line = f.lines.iter().position(|l| mentions(l, &name)).map_or(0, |n| n + 1);
                out.push(Violation { rule: r.kind.clone(), path: path.clone(), line, note: format!("{name} → {} → {} ({})", first.0, end.0, r.value), key: format!("{}\n{}\n{}\n{} {}", r.kind, r.files, r.value, first.0, end.0) });
            }
        }
    }
    Ok(())
}
pub(super) fn check(root: &Path, rules: &[Rule], stop: &dyn Fn() -> bool) -> R<(Vec<Violation>, bool)> {
    let _shortcuts = super::aliases::of(root);
    let (mut out, mut total) = (Vec::new(), 0usize);
    if rules.is_empty() { return Ok((out, false)) }
    let cut = files::walk(root, stop, &mut |path, full, size| {
        if size > files::MAX_READ || !rules.iter().any(|r| matches(&r.files, path)) { return true }
        if let Some(text) = std::fs::read(full).ok().and_then(|b| String::from_utf8(b).ok()).filter(|t| !t.contains('\0')) { total += text.len(); out.extend(of_file(rules, path, &text)) }
        out.len() < LIMIT && total < 64 << 20
    })?;
    if rules.iter().any(|r| r.kind == "boundary") { through(root, rules, stop, &mut out)? }
    out.truncate(LIMIT);
    Ok((out, cut))
}
/// Rules nearly every file already follows, so they cost nothing to keep.
pub(super) fn suggest(root: &Path) -> R<Value> {
    let _shortcuts = super::aliases::of(root);
    let mut kinds: HashMap<String, (usize, HashMap<(&str, String), usize>)> = HashMap::new();
    files::walk(root, &|| false, &mut |path, full, size| {
        let Some((_, ext)) = path.rsplit_once('.') else { return true };
        if size > files::MAX_READ || !["js", "jsx", "ts", "tsx", "py", "rs", "go", "java", "cs", "php", "rb", "css"].contains(&ext) { return true }
        let Ok(text) = std::fs::read_to_string(full) else { return true };
        let (n, seen) = kinds.entry(ext.to_owned()).or_default();
        *n += 1;
        let tests = STYLES.iter().map(|s| ("file_names", *s)).chain([("function_names", "snake"), ("function_names", "camel"), ("indent", "tabs"), ("indent", "spaces"), ("clean_ends", ""), ("max_width", "120"), ("max_lines", "800")]);
        for (kind, value) in tests {
            if of_file(&[Rule { kind: kind.into(), files: "**".into(), value: value.into() }], path, &text).is_empty() { *seen.entry((kind, value.into())).or_default() += 1 }
        }
        true
    })?;
    let mut out = Vec::new();
    let mut all: Vec<_> = kinds.into_iter().collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    for (ext, (n, seen)) in all {
        if n < 5 { continue }
        for kind in ["file_names", "function_names", "indent", "clean_ends", "max_width", "max_lines"] {
            let mut fits: Vec<(&String, usize)> = seen.iter().filter(|((k, _), c)| *k == kind && **c * 100 >= n * 95).map(|((_, v), c)| (v, *c)).collect();
            fits.sort_by_key(|(v, c)| (std::cmp::Reverse(*c), (*v).clone()));
            // Two styles that both fit say nothing about which one is meant.
            if let [(value, count)] | [(value, count), ..] = fits[..] { if fits.len() == 1 || count > fits[1].1 { out.push(json!({"rule":{"kind":kind,"files":format!("**/*.{ext}"),"value":value},"fits":count,"of":n})) } }
        }
    }
    Ok(out.into())
}

impl Assistant {
    pub(super) fn standards(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let rules = of(&*self.inner.db()?, project)?;
        let (found, cut) = check(&root, &rules, &|| false)?;
        Ok(json!({"rules":rules,"violations":found,"cut":cut}))
    }
    pub(super) fn save_standards(&self, project: &str, rules: Vec<Rule>) -> R<Value> {
        if rules.len() > 50 { return Err("STANDARD_REJECTED") }
        let mut clean: Vec<Rule> = vec![];
        for r in rules {
            let r = Rule { kind: r.kind, files: r.files.trim().replace('\\', "/"), value: r.value.trim().to_owned() };
            let number = |min: usize, max: usize| r.value.parse::<usize>().is_ok_and(|n| (min..=max).contains(&n));
            let fine = match r.kind.as_str() {
                "file_names" => STYLES.contains(&r.value.as_str()),
                "function_names" => ["snake", "camel", "pascal"].contains(&r.value.as_str()),
                "forbidden" | "boundary" => r.value.chars().count() >= 2 && r.value.len() <= 200 && !r.value.contains(char::is_control),
                "max_lines" => number(20, 100_000),
                "max_width" => number(40, 1000),
                "indent" => ["tabs", "spaces"].contains(&r.value.as_str()),
                "clean_ends" => r.value.is_empty(),
                _ => false,
            };
            if !fine || r.files.is_empty() || r.files.len() > 200 { return Err("STANDARD_REJECTED") }
            if !clean.contains(&r) { clean.push(r) }
        }
        work::put(&*self.inner.db()?, project, "standards", &json!(clean))?;
        self.standards(project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(kind: &str, files: &str, value: &str) -> Rule { Rule { kind: kind.into(), files: files.into(), value: value.into() } }
    fn lines(rules: &[Rule], path: &str, text: &str) -> Vec<usize> { of_file(rules, path, text).iter().map(|v| v.line).collect() }
    #[test]
    fn patterns_name_files_the_way_people_expect() {
        for (p, s, want) in [("src/**/*.ts", "src/a.ts", true), ("src/**/*.ts", "src/a/b/c.ts", true), ("*.ts", "src/a.ts", false), ("**", "a/b", true), ("src/ui/**", "src/ui/a.ts", true), ("src/ui/**", "src/uix/a.ts", false), ("a?.js", "ab.js", true), ("a?.js", "a/.js", false), ("**/*.ts", "a.ts", true)] { assert_eq!(matches(p, s), want, "{p} {s}") }
        // A hostile pattern ends instead of running for ever.
        let begin = std::time::Instant::now();
        matches(&"*a".repeat(60), &"a".repeat(200));
        assert!(begin.elapsed().as_secs() < 2);
    }
    #[test]
    fn every_kind_of_rule_finds_its_violation_and_nothing_else() {
        assert_eq!(of_file(&[rule("file_names", "**/*.ts", "kebab")], "src/PriceList.ts", "").len(), 1);
        assert_eq!(of_file(&[rule("file_names", "**/*.ts", "kebab")], "src/price-list.test.ts", "").len(), 0);
        assert_eq!(lines(&[rule("function_names", "**", "snake")], "a.py", "def good_name():\n    pass\ndef badName():\n    pass\nclass Big:\n"), [3]);
        assert_eq!(lines(&[rule("function_names", "**", "camel")], "a.tsx", "export function Page() {}\nfunction load_all() {}\n"), [2]);
        assert_eq!(lines(&[rule("forbidden", "src/**", "console.log")], "src/a.js", "a()\nconsole.log(1)\n"), [2]);
        assert_eq!(lines(&[rule("forbidden", "src/**", "console.log")], "tests/a.js", "console.log(1)\n"), Vec::<usize>::new());
        let border = [rule("boundary", "src/ui/**", "src/data/**")];
        assert_eq!(lines(&border, "src/ui/list.ts", "import x from '../data/db';\nimport y from './row';\nconst z = require(\"../data/z\");\nimport w from '@/data/w';\n"), [1, 3, 4]);
        assert_eq!(lines(&border, "src/data/db.ts", "import x from '../data/y';\n"), Vec::<usize>::new());
        assert_eq!(lines(&[rule("boundary", "ui/**", "data/**")], "ui/a.py", "from data.db import x\nimport data.b\nimport os\n"), [1, 2]);
        assert_eq!(lines(&[rule("boundary", "ui/**", "data/**")], "ui/a.rs", "use crate::data::db::Db;\n"), [1]);
        assert_eq!(lines(&[rule("max_lines", "**", "20")], "a.js", &"x\n".repeat(21)), [0]);
        assert_eq!(lines(&[rule("indent", "**", "spaces")], "a.js", "a\n\tb\n  c\n"), [2]);
        assert_eq!(lines(&[rule("clean_ends", "**", "")], "a.js", "a \nb"), [1, 2]);
    }
    #[test]
    fn names_given_to_forbidden_things_are_followed_and_comments_are_no_violation() {
        let f = |v: &str, p: &str, t: &str| lines(&[rule("forbidden", "**", v)], p, t);
        assert_eq!(f("console.log", "a.js", "// console.log(1)\nconst say = console.log;\nsay(1);\nconst { log: l } = console;\nl(2);\nother.log(3);\n"), [2, 3, 4, 5]);
        assert_eq!(f("os.system", "a.py", "from os import path, system as run\nimport os as o\nrun('x')\no.system('y')\n# os.system\n"), [1, 3, 4]);
        assert_eq!(f("TODO", "a.js", "// TODO later\n"), [1], "a rule about words still counts in comments");
        let border = [rule("boundary", "ui/**", "data/**")];
        assert_eq!(lines(&border, "ui/a.js", "import {\n  a,\n} from '../data/a';\nconst at = '../data/b';\nrequire(at);\n/*\nimport x from '../data/x';\n*/\n"), [3, 5]);
        assert_eq!(lines(&border, "ui/a.py", "import os, data.b\nm = importlib.import_module('data.c')\n"), [1, 2]);
        assert_eq!(lines(&border, "ui/a.rs", "use crate::{net, data::db::Db};\nfn a() { crate::data::x::go() }\n"), [1, 2]);
    }
    #[test]
    fn only_added_violations_hold_up_a_change() {
        let rules = [rule("forbidden", "**", "console.log")];
        let old = "console.log(1)\na()\n";
        assert!(added(&rules, "a.js", Some(old), "b()\nconsole.log(1)\na()\n").is_empty());
        assert_eq!(added(&rules, "a.js", Some(old), "console.log(1)\nconsole.log(2)\n").len(), 1);
        assert_eq!(added(&rules, "a.js", None, old).len(), 1);
    }
    #[test]
    fn a_border_is_not_passed_through_a_file_that_hands_names_on() {
        let root = std::env::temp_dir().join(format!("dakzo-border-{}", super::super::store::id()));
        for d in ["ui", "data", "shared"] { std::fs::create_dir_all(root.join(d)).unwrap() }
        for (p, t) in [("ui/a.js", "import { load, tidy } from '../shared/all.js';\nload();\n"), ("shared/all.js", "export { load } from '../data/db.js';\nexport { tidy } from './tidy.js';\n"), ("shared/tidy.js", "export function tidy() {\n  return 1;\n}\n"), ("data/db.js", "export function load() {\n  return 1;\n}\n")] { std::fs::write(root.join(p), t).unwrap() }
        let (found, _) = check(&root, &[rule("boundary", "ui/**", "data/**")], &|| false).unwrap();
        assert_eq!(found.iter().map(|v| (v.path.as_str(), v.line, v.note.as_str())).collect::<Vec<_>>(), [("ui/a.js", 1, "load → shared/all.js → data/db.js (data/**)")]);
        let _ = std::fs::remove_dir_all(root);
    }
}
