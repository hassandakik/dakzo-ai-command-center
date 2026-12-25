//! Removes code nobody uses, and only that. A definition counts as unused when
//! its name appears nowhere else, nothing in the project looks names up while
//! running, and, where a coverage report is given, it never ran. Everything
//! else stays and says why. The removal is one approval; a newer test report
//! afterwards shows whether everything still works.
use super::{files, proposals, store::R, unused, Assistant};
use serde_json::{json, Value};
use std::{collections::HashMap, path::Path};

/// Hits per line and file, from an lcov or Cobertura report.
fn coverage(text: &str) -> R<HashMap<String, HashMap<usize, u64>>> {
    const BAD: &str = "CLEANUP_REPORT_UNREADABLE";
    let mut out: HashMap<String, HashMap<usize, u64>> = HashMap::new();
    let mut now = String::new();
    if text.trim_start().starts_with('<') {
        let mut reader = quick_xml::Reader::from_reader(text.as_bytes());
        loop {
            match reader.read_event().map_err(|_| BAD)? {
                quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                    let get = |k: &str| e.try_get_attribute(k).ok().flatten().map(|a| a.value.into_owned()).unwrap_or_default();
                    match e.local_name().as_ref() { "class" => now = get("filename").replace('\\', "/"), "line" => if let (Ok(n), Ok(h)) = (get("number").parse(), get("hits").parse::<u64>()) { let at = out.entry(now.clone()).or_default().entry(n).or_default(); *at = (*at).max(h) }, _ => {} }
                }
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
    } else {
        for l in text.lines() {
            if let Some(f) = l.strip_prefix("SF:") { now = f.trim().replace('\\', "/") }
            else if let Some((n, h)) = l.strip_prefix("DA:").and_then(|r| r.split_once(',')) { if let (Ok(n), Ok(h)) = (n.parse(), h.split(',').next().unwrap_or("").parse::<u64>()) { *out.entry(now.clone()).or_default().entry(n).or_default() += h } }
        }
    }
    if out.is_empty() { Err(BAD) } else { Ok(out) }
}
fn covered<'a>(all: &'a HashMap<String, HashMap<usize, u64>>, path: &str) -> Option<&'a HashMap<usize, u64>> { all.iter().find(|(f, _)| *f == path || f.ends_with(&format!("/{path}")) || path.ends_with(&format!("/{f}"))).map(|(_, l)| l) }

/// First and last line (1-based) of a whole definition with its own comment,
/// or nothing when its end is not certain.
pub(super) fn extent(lines: &[&str], at: usize, ext: &str) -> Option<(usize, usize)> {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let (first, depth) = (lines[at - 1], indent(lines[at - 1]));
    let last = if ext == "py" {
        if !first.trim_end().ends_with(':') { return None }
        let mut end = at;
        for (n, l) in lines.iter().enumerate().skip(at) { if l.trim().is_empty() { continue } if indent(l) <= depth { break } end = n + 1 }
        end
    } else {
        // Brackets inside texts are skipped; an odd text gives no answer.
        let (mut open, mut seen, mut end) = (0i32, false, None);
        'all: for (n, l) in lines.iter().enumerate().skip(at - 1).take(400) {
            let (mut quote, mut back) = (None, false);
            let mut chars = l.chars().peekable();
            while let Some(c) = chars.next() {
                if back { back = false; continue }
                if let Some(q) = quote { if c == '\\' { back = true } else if c == q { quote = None } continue }
                match c {
                    '"' | '\'' | '`' => { if ext == "rs" && c == '\'' { continue } quote = Some(c) }
                    '/' if chars.peek() == Some(&'/') => break,
                    '{' | '(' | '[' => { open += 1; seen |= c == '{' }
                    '}' | ')' | ']' => { open -= 1; if open < 0 { return None } }
                    _ => {}
                }
            }
            if quote.is_some() { return None }
            if open == 0 && (seen || l.trim_end().ends_with(';')) { end = Some(n + 1); break 'all }
        }
        let end = end?;
        // The closing line must belong to the definition alone.
        let tail = lines[end - 1].trim();
        if end != at && !["}", "};", "})", "});", "];", "]"].contains(&tail) { return None }
        end
    };
    let mut from = at;
    while from > 1 && { let l = lines[from - 2]; indent(l) == depth && ["//", "#", "*", "/*", " *"].iter().any(|c| l.trim_start().starts_with(c)) && !l.contains("#[") } { from -= 1 }
    Some((from, last))
}

pub(super) struct Candidate { pub path: String, pub line: usize, pub name: String, pub state: &'static str, pub from: usize, pub to: usize }
pub(super) fn candidates(root: &Path, report: Option<&HashMap<String, HashMap<usize, u64>>>, stop: &dyn Fn() -> bool) -> R<Vec<Candidate>> {
    let (mut names, mut texts, mut whole) = (unused::Names::default(), HashMap::<String, String>::new(), true);
    let mut loose: Vec<(String, String)> = Vec::new();
    let cut = files::walk(root, stop, &mut |path, full, size| {
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        let Some(text) = (size <= files::MAX_READ).then(|| std::fs::read(full).ok()).flatten().filter(|b| !b.contains(&0)).and_then(|b| String::from_utf8(b).ok()) else { whole &= !["js", "jsx", "ts", "tsx", "mjs", "cjs", "py", "rs", "vue", "svelte", "go", "java", "cs", "php", "rb"].contains(&ext); return true };
        names.read(path, ext, &text);
        // Places that pick a name while the program runs.
        for l in text.lines() { let c: String = l.chars().filter(|c| !c.is_whitespace()).collect(); if ["getattr(", "globals()[", "locals()[", "window[", "globalThis[", "this[", "self[", "exports[", "eval(", "require(name", "method_missing", "Reflect.", ".GetMethod(", "getDeclaredMethod", "call_user_func", "handlers[", "actions[", "commands["].iter().any(|k| c.contains(k)) || c.contains("](") && c.contains('[') { loose.push((ext.into(), l.to_owned())) } }
        texts.insert(path.into(), text);
        true
    })?;
    // One unread file may hold the only use.
    if cut || !whole { return Err("CLEANUP_NOT_COMPLETE") }
    let family = |e: &str| match e { "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte" => "js", e => e }.to_owned();
    let mut out = Vec::new();
    for (path, line, name, shared) in names.unused() {
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        let lines: Vec<&str> = texts.get(&path).map(|t| t.lines().collect()).unwrap_or_default();
        let above = line.checked_sub(2).and_then(|n| lines.get(n)).map_or("", |l| l.trim());
        let looked_up = loose.iter().any(|(e, _)| family(e) == family(ext));
        let ran = report.and_then(|r| covered(r, &path));
        let place = extent(&lines, line, ext);
        let hits = |(from, to): (usize, usize)| ran.map(|r| (from..=to).filter(|n| *n != line).filter_map(|n| r.get(&n)).copied().max());
        let state = match (place, place.and_then(hits)) {
            (None, _) => "unclear",
            _ if above.starts_with('@') || above.starts_with("#[") => "framework",
            _ if shared => "exported",
            (_, Some(Some(n))) if n > 0 => "ran",
            (_, Some(Some(_))) => "confirmed",
            _ if looked_up => "looked_up",
            _ => "confirmed",
        };
        let (from, to) = place.unwrap_or((line, line));
        out.push(Candidate { path, line, name, state, from, to });
    }
    Ok(out)
}

impl Assistant {
    fn unused_code(&self, project: &str, report: &str) -> R<(std::path::PathBuf, Vec<Candidate>)> {
        let root = self.project_root(project)?;
        let hits = if report.trim().is_empty() { None } else {
            let path = report.trim().replace('\\', "/");
            let text = String::from_utf8(files::read_upto(&root, &path, proposals::LARGE)?).map_err(|_| "CLEANUP_REPORT_UNREADABLE")?;
            let time = |p: &str| std::fs::metadata(root.join(p)).and_then(|m| m.modified()).ok();
            let all = coverage(&text)?;
            // Line numbers only mean something for the files as they were.
            Some(all.into_iter().filter(|(f, _)| { let at = if root.join(f).is_file() { f.clone() } else { f.strip_prefix(&format!("{}/", super::plain(&root).replace('\\', "/"))).unwrap_or(f).to_owned() }; time(&at) <= time(&path) }).collect())
        };
        Ok((root.clone(), candidates(&root, hits.as_ref(), &|| false)?))
    }
    pub(super) fn cleanup(&self, project: &str, report: &str) -> R<Value> {
        let (_, all) = self.unused_code(project, report)?;
        Ok(all.iter().take(200).map(|c| json!({"path":c.path,"line":c.line,"name":c.name,"state":c.state,"lines":c.to + 1 - c.from})).collect::<Vec<_>>().into())
    }
    /// Proposes removing exactly the chosen definitions, checked again now.
    pub(super) fn remove_unused(&self, project: &str, report: &str, chosen: &[String]) -> R<Value> {
        let (root, all) = self.unused_code(project, report)?;
        let mut cuts: HashMap<String, Vec<&Candidate>> = HashMap::new();
        for want in chosen {
            let c = all.iter().find(|c| format!("{}:{}", c.path, c.name) == *want).ok_or("NOT_FOUND")?;
            if c.state != "confirmed" { return Err("CLEANUP_NOT_CONFIRMED") }
            cuts.entry(c.path.clone()).or_default().push(c);
        }
        let mut changes = Vec::new();
        for (path, cuts) in &cuts {
            let text = files::read_text(&root, path)?;
            let gone = |n: usize| cuts.iter().any(|c| (c.from..=c.to).contains(&n));
            let mut kept = String::new();
            let mut blank = false;
            for (n, l) in text.split_inclusive('\n').enumerate() {
                if gone(n + 1) { continue }
                // No double gap where something was taken out.
                if l.trim().is_empty() && (blank || kept.is_empty()) && n > 0 && (1..=2).any(|b| n + 1 > b && gone(n + 1 - b)) { continue }
                blank = l.trim().is_empty();
                kept.push_str(l);
            }
            changes.push((path.clone(), Some(kept)));
        }
        changes.sort();
        let mut names: Vec<&str> = chosen.iter().filter_map(|c| c.rsplit(':').next()).collect();
        names.sort_unstable();
        let id = proposals::propose(&self.inner, project, "cleanup", &format!("Remove unused code: {}", files::clip(&names.join(", "), 80).lines().next().unwrap_or("")), &json!([{"fact":"unused_names","value":names.join(", ")},{"fact":if report.trim().is_empty() { "unused_static" } else { "unused_covered" },"value":report.trim()},{"fact":"tests_after","value":""}]), changes)?;
        Ok(json!({"id":id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    const SHOP: &str = "// Adds tax.\nfunction withTax(n) {\n  return n * 1.2;\n}\n\n// Nobody needs this.\nfunction leftOver(a) {\n  if (a) { return '}'; }\n  return 2;\n}\n\nfunction onlyByName() {\n  return 3;\n}\nmodule.exports = { withTax };\n";
    #[test]
    fn only_confirmed_unused_code_goes_and_names_looked_up_while_running_stay() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |p: &str, t: &str| std::fs::write(root.join(p), t).unwrap();
        write("shop.js", SHOP);
        write("use.js", "const { withTax } = require('./shop');\nwithTax(1);\n");
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let seen = |report: &str| ask(json!({"do":"cleanup","project_id":b.project,"report":report})).unwrap().as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap().to_owned(), c["state"].as_str().unwrap().to_owned())).collect::<Vec<_>>();
        let pair = |n: &str, s: &str| (n.to_owned(), s.to_owned());
        assert_eq!(seen(""), [pair("leftOver", "confirmed"), pair("onlyByName", "confirmed")]);
        // Now something picks functions by a name put together at run time.
        write("run.js", "const all = require('./shop');\nall['only' + 'ByName']();\n");
        assert_eq!(seen(""), [pair("leftOver", "looked_up"), pair("onlyByName", "looked_up")]);
        // What really ran decides: one was used, the other never.
        std::thread::sleep(std::time::Duration::from_millis(20));
        write("cov.info", "TN:\nSF:shop.js\nDA:3,5\nDA:8,0\nDA:9,0\nDA:13,2\nend_of_record\n");
        assert_eq!(seen("cov.info"), [pair("leftOver", "confirmed"), pair("onlyByName", "ran")]);
        let remove = |n: &str| ask(json!({"do":"remove_unused","project_id":b.project,"report":"cov.info","chosen":[n]}));
        assert_eq!(remove("shop.js:onlyByName"), Err("CLEANUP_NOT_CONFIRMED"));
        let id = remove("shop.js:leftOver").unwrap()["id"].clone();
        assert_eq!(std::fs::read_to_string(root.join("shop.js")).unwrap(), SHOP);
        ask(json!({"do":"decide_proposal","id":id,"approve":true})).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("shop.js")).unwrap(), "// Adds tax.\nfunction withTax(n) {\n  return n * 1.2;\n}\n\nfunction onlyByName() {\n  return 3;\n}\nmodule.exports = { withTax };\n");
        // The regression run decides whether it counts as checked.
        std::thread::sleep(std::time::Duration::from_millis(20));
        write("r.xml", "<testsuite><testcase name=\"tax\"/></testsuite>");
        assert_eq!(ask(json!({"do":"check_proposal","id":id,"report":"r.xml"})).unwrap()["failed"], 0);
        assert_eq!(ask(json!({"do":"proposals","project_id":b.project})).unwrap()[0]["state"], "verified");
        // An outdated report proves nothing about changed files.
        write("shop.js", &SHOP.replace("return 2", "return 4"));
        std::fs::File::options().append(true).open(root.join("shop.js")).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(seen("cov.info")[0], pair("leftOver", "looked_up"));
    }
    #[test]
    fn the_end_of_a_definition_is_certain_or_nothing_is_removed() {
        let at = |t: &str, n: usize, e: &str| extent(&t.lines().collect::<Vec<_>>(), n, e);
        assert_eq!(at("def a():\n    x\n\n    y\nz\n", 1, "py"), Some((1, 4)));
        assert_eq!(at("const a = 1;\n", 1, "js"), Some((1, 1)));
        assert_eq!(at("function a() {\n  '{';\n} + b();\n", 1, "js"), None);
        assert_eq!(at("function a() {\n  `\n}`\n", 1, "js"), None);
        assert_eq!(at("/// Doc\nfn a<'x>() {\n}\n", 2, "rs"), Some((1, 3)));
        assert_eq!(coverage("<coverage><class filename=\"a.py\"><lines><line number=\"2\" hits=\"1\"/></lines></class></coverage>").unwrap()["a.py"][&2], 1);
        assert_eq!(coverage("hello").err(), Some("CLEANUP_REPORT_UNREADABLE"));
    }
}
