//! Keeps the written side of a project true: interface reference, changelog,
//! release notes, development guide and decision records. The reference is
//! read from the code, never written by a model, and the old one is the base
//! for saying what changed. Own text around the marked parts stays untouched,
//! and every update is a change the owner approves.
use super::{files, proposals, redact, stacks, store::{self, R}, unused, Assistant};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

const API: &str = "docs/API.md";
/// One thing others may rely on.
#[derive(Clone, PartialEq, Debug)]
struct Item { path: String, line: usize, text: String, about: String }
type Contract = BTreeMap<String, Item>;

/// What a name is called for comparing: kind and name without the details.
fn key(text: &str) -> String {
    let head = text.split(['(', '=', ':', '<', '{']).next().unwrap_or(text).trim();
    if text.starts_with("HTTP ") { text.split_whitespace().take(3).collect::<Vec<_>>().join(" ") } else { head.split_whitespace().filter(|w| !["export", "default", "async", "declare", "abstract", "pub", "unsafe"].contains(w)).collect::<Vec<_>>().join(" ") }
}
/// `app.get('/orders', …)` and the usual forms of other frameworks.
fn route(line: &str) -> Option<String> {
    let l = line.trim();
    let first = |s: &str| { let q = s.trim_start().chars().next().filter(|c| "'\"`".contains(*c))?; let s = &s.trim_start()[1..]; s.find(q).map(|e| s[..e].to_owned()) };
    for verb in ["get", "post", "put", "patch", "delete"] {
        for who in ["app.", "router.", "server.", "api.", "@app.", "@router.", "@api."] {
            if let Some(p) = l.strip_prefix(who).and_then(|r| r.strip_prefix(verb)).and_then(|r| r.strip_prefix('(')).and_then(first).filter(|p| p.starts_with('/')) { return Some(format!("HTTP {} {p}", verb.to_uppercase())) }
        }
    }
    if let Some(r) = l.strip_prefix("@app.route(").or_else(|| l.strip_prefix("@bp.route(")) {
        let verb = r.split_once("methods=[").and_then(|(_, m)| first(m)).unwrap_or("GET".into());
        return first(r).map(|p| format!("HTTP {} {p}", verb.to_uppercase()));
    }
    None
}
/// Names the code takes out of `what` (such as `req.body`) in these lines:
/// `req.body.name`, `req.body["name"]`, `.get("name")` and `{ name, age = 1 } = req.body`.
fn taken(body: &str, what: &str, out: &mut Vec<String>) {
    let word = |s: &str| s.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect::<String>();
    let mut add = |n: String| if !n.is_empty() && !out.contains(&n) && out.len() < 30 { out.push(n) };
    for (at, _) in body.match_indices(what) {
        if body[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$' || c == '.') { continue }
        let rest = body[at + what.len()..].trim_start_matches('?');
        if rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '$') { continue }
        let quoted = |s: &str| s.trim_start().strip_prefix(['"', '\'']).map(&word).unwrap_or_default();
        if let Some(r) = rest.strip_prefix(".get(").or_else(|| rest.strip_prefix("[")).or_else(|| rest.strip_prefix(".[")) { add(quoted(r)) }
        else if let Some(r) = rest.strip_prefix('.') { let n = word(r); if !r[n.len()..].starts_with('(') { add(n) } }
        else if let Some(names) = body[..at].trim_end().strip_suffix("await").unwrap_or(&body[..at]).trim_end().strip_suffix('=').and_then(|b| b.trim_end().strip_suffix('}')).and_then(|b| b.rsplit_once('{')) {
            for n in names.1.split(',') { let n = n.trim(); if !n.starts_with("...") { add(word(n)) } }
        }
    }
}
/// The lines of the function that answers the address at `at`: written in
/// place, under the decorator, or named and defined in the same file.
fn answering(lines: &[&str], at: usize, ext: &str) -> (usize, String) {
    let deep = |l: &str| l.len() - l.trim_start().len();
    let block = |from: usize| {
        let mut out = String::new();
        let mut open = 0i64;
        for (n, l) in lines.iter().enumerate().skip(from).take(300) {
            // The next address or, in Python, the next unindented line ends it.
            if n > from && (route(l).is_some() || ext == "py" && open <= 0 && !l.trim().is_empty() && deep(l) <= deep(lines[from])) { break }
            let code = l.split(if ext == "py" { "#" } else { "//" }).next().unwrap_or("");
            out.push_str(code); out.push('\n');
            open += code.matches(['(', '{', '[']).count() as i64 - code.matches([')', '}', ']']).count() as i64;
            if ext != "py" && open <= 0 { break }
        }
        out
    };
    if ext == "py" { let d = (at + 1..lines.len().min(at + 12)).find(|n| ["def ", "async def "].iter().any(|w| lines[*n].trim_start().starts_with(w))); return d.map_or((at, String::new()), |d| (d, block(d))) }
    let own = block(at);
    if own.contains("=>") || own.contains("function") { return (at, own) }
    let last = own.trim().trim_end_matches([';', ')']).rsplit(',').next().unwrap_or("").trim().to_owned();
    let named = |l: &&str| unused::definition(l, ext).is_some_and(|(n, _)| n == last);
    lines.iter().position(|l| named(&l)).map_or((at, own), |n| (n, block(n)))
}
/// ` body: name, price; query: page`, or nothing if the code does not show it.
fn expects(lines: &[&str], at: usize, ext: &str) -> String {
    let (from, text) = answering(lines, at, ext);
    let (mut body, mut query) = (Vec::new(), Vec::new());
    let mut words: Vec<(String, bool)> = Vec::new();
    for who in ["req", "request", "ctx.request"] { words.push((format!("{who}.body"), true)); words.push((format!("{who}.query"), false)) }
    if ext == "py" { for (w, b) in [("request.json", true), ("request.form", true), ("request.args", false), ("request.query_params", false)] { words.push((w.into(), b)) } }
    // `data = request.get_json()` or `const input = req.body`: then its own name counts.
    for l in text.lines() {
        let Some((name, value)) = l.split_once(" = ") else { continue };
        let name = name.trim().trim_start_matches("const ").trim_start_matches("let ").trim_start_matches("var ").trim();
        let value = value.trim().trim_start_matches("await ").trim_end_matches(';').trim_end_matches(" || {}");
        let whole = ["request.get_json()", "request.get_json(force=True)", "request.json", "request.json()", "request.form", "req.body", "request.body", "req.json()"].contains(&value);
        if whole && !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') { words.push((name.into(), true)) }
    }
    for (w, b) in &words { taken(&text, w, if *b { &mut body } else { &mut query }) }
    // A typed argument names the form of the whole body.
    if ext == "py" && lines.get(from).is_some_and(|l| l.contains("def ")) {
        let head = head(lines, from, ext);
        let inside = head.split_once('(').and_then(|(_, r)| r.rsplit_once(')')).map_or("", |x| x.0);
        for a in inside.split(',') { if let Some((_, kind)) = a.split_once(':') { let k = kind.split('=').next().unwrap_or("").trim(); if k.starts_with(|c: char| c.is_uppercase()) && k.chars().all(|c| c.is_alphanumeric() || c == '_') && !["Request", "Response", "Session", "BackgroundTasks", "Optional"].contains(&k) && !body.contains(&k.to_owned()) { body.push(k.into()) } } }
    }
    let part = |name: &str, list: &[String]| if list.is_empty() { None } else { Some(format!("{name}: {}", list.join(", "))) };
    let all: Vec<String> = [part("body", &body), part("query", &query)].into_iter().flatten().collect();
    if all.is_empty() { String::new() } else { format!(" {}", all.join("; ")) }
}
/// The whole head of a definition, also when it runs over several lines.
pub(super) fn head(lines: &[&str], at: usize, ext: &str) -> String {
    let mut out = String::new();
    for l in lines.iter().skip(at).take(20) {
        if !out.is_empty() { out.push(' ') }
        out.push_str(l.trim());
        let open = out.matches('(').count() as i64 - out.matches(')').count() as i64;
        if open <= 0 { break }
    }
    // The body does not belong to the contract; a value of a constant neither.
    let mut depth = 0i32;
    let mut end = out.len();
    for (i, c) in out.char_indices() {
        match c {
            '(' | '[' | '<' => depth += 1,
            ')' | ']' => depth -= 1,
            '>' if !out[..i].ends_with(['=', '-']) => depth -= 1,
            '{' if depth <= 0 => { end = i; break }
            ':' if ext == "py" && depth <= 0 => { end = i; break }
            '=' if depth <= 0 && !out[i..].starts_with("=>") => { let rest = out[i + 1..].trim_start(); if !rest.starts_with(['(']) && !rest.starts_with("async") && !rest.starts_with("function") { end = i; break } }
            _ => {}
        }
    }
    let out = out[..end].trim_end();
    files::clip(out.strip_suffix("=>").unwrap_or(out).trim_end_matches([';', ' ']), 400)
}
/// Public methods of the class that starts at `at`, as `method Class.name(…)`.
fn methods(lines: &[&str], at: usize, class: &str, ext: &str) -> Vec<(usize, String)> {
    let deep = |l: &str| l.len() - l.trim_start().len();
    let (base, mut member, mut out) = (deep(lines[at]), None, Vec::new());
    for (n, l) in lines.iter().enumerate().skip(at + 1).take(5000) {
        if l.trim().is_empty() { continue }
        // The head of the class itself may go over several lines.
        if deep(l) <= base { if member.is_none() && !l.trim_start().starts_with('}') && ext != "py" { continue } break }
        if deep(l) != *member.get_or_insert(deep(l)) { continue }
        let mut rest = l.trim_start();
        let mut hidden = false;
        if ext == "py" { rest = rest.strip_prefix("async ").unwrap_or(rest); let Some(r) = rest.strip_prefix("def ") else { continue }; rest = r }
        else { while let Some(p) = ["public ", "private ", "protected ", "static ", "async ", "override ", "abstract ", "readonly ", "get ", "set ", "*"].iter().find(|p| rest.starts_with(**p)) { hidden |= p.starts_with("pr"); rest = &rest[p.len()..] } }
        let name = &rest[..rest.find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$').unwrap_or(rest.len())];
        if hidden || name.is_empty() || name.starts_with('_') && name != "__init__" || ["if", "for", "while", "switch", "catch", "return", "function", "new", "await", "super", "throw", "typeof", "do", "else", "try"].contains(&name) || !rest[name.len()..].starts_with(['(', '<']) { continue }
        let whole = head(lines, n, ext);
        // A call or a field with a call in it ends with `;` and has no body.
        if ext != "py" && lines[n].trim_end().ends_with(';') && !lines[n].contains(": ") { continue }
        if let Some(i) = whole.find(name) { out.push((n, format!("method {class}.{}", &whole[i..]))) }
    }
    out
}
fn contract(root: &Path, adapters: &[stacks::Stack], stop: &dyn Fn() -> bool) -> R<Contract> {
    let mut out = Contract::new();
    let cut = files::walk(root, stop, &mut |path, full, size| {
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        if size > files::MAX_READ || !["js", "jsx", "ts", "tsx", "mjs", "cjs", "py", "rs", "go"].contains(&ext) || stacks::is_test(adapters, path) || path.contains(".min.") || path.split('/').any(|d| ["test", "tests", "e2e", "examples", "fixtures"].contains(&d)) || path.split('/').next_back().is_some_and(|f| f.contains(".config.")) { return true }
        let Some(text) = std::fs::read(full).ok().and_then(|b| String::from_utf8(b).ok()) else { return true };
        let lines: Vec<&str> = text.lines().collect();
        for (n, l) in lines.iter().enumerate() {
            let shown = match route(l) { Some(r) => format!("{r}{}", expects(&lines, n, ext)), None => match unused::definition(l, ext) {
                // In Python everything without an underscore is open to others.
                Some((_, shared)) if shared || ext == "py" => head(&lines, n, ext),
                _ => continue,
            } };
            let about = n.checked_sub(1).and_then(|p| lines.get(p)).map(|p| p.trim().trim_start_matches(['/', '#', '*', '!']).trim_end_matches("*/").trim()).filter(|_| lines[n - 1].trim_start().starts_with(['/', '#', '*']) && !lines[n - 1].contains("#[")).unwrap_or("");
            let item = Item { path: path.into(), line: n + 1, text: shown, about: redact::redact(&files::clip(about, 200)) };
            out.insert(format!("{path}\n{}", key(&item.text)), item);
            if let Some((name, shared)) = unused::definition(l, ext).filter(|_| l.contains("class ")) {
                if shared || ext == "py" { for (at, text) in methods(&lines, n, name, ext) { let item = Item { path: path.into(), line: at + 1, text, about: String::new() }; out.entry(format!("{path}\n{}", key(&item.text))).or_insert(item); } }
            }
        }
        true
    })?;
    if cut { return Err("DOCS_TOO_LARGE") }
    Ok(out)
}

fn marks(name: &str) -> (String, String) { (format!("<!-- dakzo:{name} -->"), format!("<!-- /dakzo:{name} -->")) }
/// Replaces the marked part, or adds it at the end; everything else stays.
pub(super) fn place(old: Option<&str>, title: &str, name: &str, part: &str) -> R<String> {
    let (from, to) = marks(name);
    let part = format!("{from}\n{part}{to}");
    let Some(old) = old else { return Ok(format!("# {title}\n\n{part}\n")) };
    match (old.find(&from), old.find(&to)) {
        (Some(a), Some(b)) if a < b && old.matches(&from).count() == 1 => Ok(format!("{}{part}{}", &old[..a], &old[b + to.len()..])),
        (None, None) => Ok(format!("{}\n\n{part}\n", old.trim_end())),
        _ => Err("DOCS_MARKS_DAMAGED"),
    }
}
pub(super) fn marked<'a>(text: &'a str, name: &str) -> Option<&'a str> { let (a, b) = marks(name); let i = text.find(&a)? + a.len(); text[i..].find(&b).map(|e| &text[i..i + e]) }
/// A link from a document in `docs/`, or deeper, to a line of code.
pub(super) fn link(from: &str, path: &str, line: usize) -> String { format!("[{path}:{line}]({}{}#L{line})", "../".repeat(from.matches('/').count()), path.replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29")) }

fn reference(c: &Contract) -> String {
    let mut out = String::from("Read from the code by DAKZO. Changes here are replaced.\n");
    let mut now = "";
    for i in c.values() {
        if i.path != now { now = &i.path; out.push_str(&format!("\n## `{now}`\n\n")) }
        out.push_str(&format!("- `{}`{} ({})\n", i.text.replace('`', "'"), if i.about.is_empty() { String::new() } else { format!(": {}", i.about) }, link(API, &i.path, i.line)));
    }
    if c.is_empty() { out.push_str("\nNothing is open to others.\n") }
    out
}
/// The contract as the reference last said it.
fn written(text: &str) -> Contract {
    let mut out = Contract::new();
    let mut path = String::new();
    for l in marked(text, "api").unwrap_or("").lines() {
        if let Some(p) = l.strip_prefix("## `").and_then(|r| r.strip_suffix('`')) { path = p.into() }
        else if let Some((t, _)) = l.strip_prefix("- `").and_then(|r| r.split_once('`')) { out.insert(format!("{path}\n{}", key(t)), Item { path: path.clone(), line: 0, text: t.into(), about: String::new() }); }
    }
    out
}
#[derive(Default)]
struct Change { added: Vec<String>, changed: Vec<(String, String)>, removed: Vec<String> }
fn compare(old: &Contract, new: &Contract) -> Change {
    let mut c = Change::default();
    let same = |a: &str, b: &str| a.replace('`', "'") == b.replace('`', "'");
    for (k, n) in new { match old.get(k) { None => c.added.push(n.text.clone()), Some(o) if !same(&o.text, &n.text) => c.changed.push((o.text.clone(), n.text.clone())), _ => {} } }
    for (k, o) in old { if !new.contains_key(k) { c.removed.push(o.text.clone()) } }
    // Moved to another file: gone and new with the same head is no change.
    let moved: Vec<String> = c.removed.iter().filter(|t| c.added.contains(t)).cloned().collect();
    c.added.retain(|t| !moved.contains(t)); c.removed.retain(|t| !moved.contains(t));
    c
}
impl Change {
    fn is_empty(&self) -> bool { self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty() }
    fn text(&self, level: &str) -> String {
        let mut out = String::new();
        let mut part = |title: &str, rows: Vec<String>| if !rows.is_empty() { out.push_str(&format!("{level} {title}\n\n{}\n", rows.iter().map(|r| format!("- {r}\n")).collect::<String>())) };
        part("Breaking: removed", self.removed.iter().map(|t| format!("`{t}`")).collect());
        part("Breaking: changed", self.changed.iter().map(|(a, b)| format!("`{a}` is now `{b}`")).collect());
        part("Added", self.added.iter().map(|t| format!("`{t}`")).collect());
        out
    }
}
fn version_of(root: &Path) -> String {
    let read = |p: &str| files::read_text(root, p).unwrap_or_default();
    let json: Value = serde_json::from_str(&read("package.json")).unwrap_or_default();
    json["version"].as_str().map(str::to_owned).or_else(|| ["Cargo.toml", "pyproject.toml"].iter().find_map(|p| read(p).lines().find_map(|l| l.strip_prefix("version = \"").and_then(|r| r.split('"').next()).map(str::to_owned)))).unwrap_or_default()
}
fn commits(root: &Path) -> Vec<String> {
    let run = |a: &[&str]| files::git(root, a, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text);
    // Since the changelog was last written.
    let last = run(&["log", "-1", "--format=%H", "--", "CHANGELOG.md"]).unwrap_or_default();
    let range = if last.is_empty() { "HEAD".to_owned() } else { format!("{last}..HEAD") };
    run(&["log", "--no-merges", "--max-count=100", "--format=%s", &range]).unwrap_or_default().lines().map(|l| redact::redact(l)).filter(|l| !l.is_empty()).collect()
}
pub(super) fn old(root: &Path, path: &str) -> R<Option<String>> { if files::resolve(root, path)?.exists() { files::read_text(root, path).map(Some) } else { Ok(None) } }
fn good_version(v: &str) -> bool { !v.is_empty() && v.len() <= 40 && v.starts_with(|c: char| c.is_ascii_alphanumeric()) && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c)) && !v.contains("..") }

/// The finding of the project check: the reference no longer fits the code.
pub(super) fn outdated(root: &Path, adapters: &[stacks::Stack], stop: &dyn Fn() -> bool) -> R<Option<String>> {
    let Some(text) = old(root, API)?.filter(|t| marked(t, "api").is_some()) else { return Ok(None) };
    let c = compare(&written(&text), &contract(root, adapters, stop)?);
    Ok((!c.is_empty()).then(|| c.removed.iter().chain(c.changed.iter().map(|(_, b)| b)).chain(&c.added).take(5).cloned().collect::<Vec<_>>().join(", ")))
}

/// The reference with its own part brought up to date, if it fell behind.
pub(super) fn refreshed(root: &Path, adapters: &[stacks::Stack], stop: &dyn Fn() -> bool) -> R<Option<(String, String)>> {
    if outdated(root, adapters, stop)?.is_none() { return Ok(None) }
    let text = place(old(root, API)?.as_deref(), "Interface", "api", &reference(&contract(root, adapters, stop)?))?;
    Ok(Some((API.into(), text)))
}

impl Assistant {
    pub(super) fn docs(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let adapters = stacks::all(&*self.inner.db()?)?;
        let now = contract(&root, &adapters, &|| false)?;
        let api = old(&root, API)?;
        let c = compare(&api.as_deref().map(written).unwrap_or_default(), &now);
        let mut decisions: Vec<Value> = Vec::new();
        if let Ok(all) = std::fs::read_dir(root.join("docs/decisions")) { for f in all.flatten().take(500) { let n = f.file_name().to_string_lossy().into_owned(); if n.ends_with(".md") && n.starts_with(|c: char| c.is_ascii_digit()) { let p = format!("docs/decisions/{n}"); let title = files::read_text(&root, &p).ok().and_then(|t| t.lines().next().map(|l| l.trim_start_matches('#').trim().to_owned())); decisions.push(json!({"path":p,"title":title})) } } }
        decisions.sort_by_key(|d| d["path"].as_str().unwrap_or("").to_owned());
        Ok(json!({"known":api.as_deref().is_some_and(|t| marked(t, "api").is_some()),"items":now.len(),"version":version_of(&root),"commits":commits(&root).len(),
            "change":{"added":c.added,"removed":c.removed,"changed":c.changed.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>()},"decisions":decisions}))
    }
    /// Reference, changelog and release notes for a version, as one approval.
    pub(super) fn write_docs(&self, project: &str, version: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let version = version.trim();
        if !good_version(version) { return Err("DOCS_VERSION_REJECTED") }
        let adapters = stacks::all(&*self.inner.db()?)?;
        let now = contract(&root, &adapters, &|| false)?;
        let api = old(&root, API)?;
        let first = !api.as_deref().is_some_and(|t| marked(t, "api").is_some());
        let change = compare(&api.as_deref().map(written).unwrap_or_default(), &now);
        let day: String = self.inner.db()?.query_row("SELECT strftime('%Y-%m-%d','now','localtime')", [], |r| r.get(0)).map_err(store::db_err)?;
        let work: String = commits(&root).iter().map(|c| format!("- {c}\n")).collect();
        let contract_text = if first { "The interface was written down for the first time.\n\n".to_owned() } else if change.is_empty() { "The interface did not change.\n\n".into() } else { change.text("###") };
        let entry = format!("## {version} ({day})\n\n{contract_text}{}", if work.is_empty() { String::new() } else { format!("### Commits\n\n{work}\n") });
        let log = old(&root, "CHANGELOG.md")?;
        let head = format!("## {version} (");
        let log = match log {
            None => format!("# Changelog\n\n{entry}"),
            Some(t) if t.lines().any(|l| l.starts_with(&head) || l.trim() == format!("## {version}")) => return Err("DOCS_VERSION_EXISTS"),
            // New versions come first, below the introduction.
            Some(t) => { let at = t.find("\n## ").map_or(t.len(), |i| i + 1); format!("{}{}{entry}{}", &t[..at], if t[..at].ends_with("\n\n") || at == 0 { "" } else if t[..at].ends_with('\n') { "\n" } else { "\n\n" }, &t[at..]) }
        };
        let name = store::row(&*self.inner.db()?, "SELECT name FROM projects WHERE id=?1", &[&project])?["name"].as_str().unwrap_or("").to_owned();
        let notes = format!("# {name} {version}\n\n{day}\n\n{}{}", if first || change.is_empty() { contract_text.clone() } else { change.text("##") }, if work.is_empty() { String::new() } else { format!("## What was done\n\n{work}") });
        let found = stacks::detect(&root, &adapters, &|| false)?;
        let mut guide = String::from("| Technology | Folder | Build | Test | Start |\n| --- | --- | --- | --- | --- |\n");
        for s in &found { let c = |t: &str| if t.is_empty() { "-".to_owned() } else { format!("`{t}`") }; guide.push_str(&format!("| {} | `{}` | {} | {} | {} |\n", s.name, if s.folder.is_empty() { "." } else { &s.folder }, c(&s.build), c(&s.test), c(&s.run))) }
        guide.push_str("\nThese are the usual commands of each technology; DAKZO did not run them.\n");
        let mut changes = vec![(API.into(), Some(place(api.as_deref(), "Interface", "api", &reference(&now))?)), ("CHANGELOG.md".into(), Some(log)), (format!("docs/releases/{version}.md"), Some(notes))];
        if !found.is_empty() { changes.push(("docs/DEVELOPMENT.md".into(), Some(place(old(&root, "docs/DEVELOPMENT.md")?.as_deref(), "Development", "commands", &guide)?))) }
        for (path, text) in self.maps(project, &root, &adapters, version, &day)? { changes.push((path, Some(text))) }
        let id = proposals::propose(&self.inner, project, "docs", &format!("Documents for version {version}"), &json!([{"fact":"docs_items","value":now.len().to_string()},{"fact":"docs_breaking","value":(change.removed.len() + change.changed.len()).to_string(),"warn":!first && change.removed.len() + change.changed.len() > 0}]), changes)?;
        Ok(json!({"id":id}))
    }
    /// A decision record with the next free number.
    pub(super) fn write_decision(&self, project: &str, title: &str, context: &str, decision: &str, consequences: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 120 || title.contains('\n') || [context, decision, consequences].iter().any(|t| t.trim().chars().count() < 10 || t.len() > 8000) { return Err("DOCS_DECISION_INCOMPLETE") }
        let used = std::fs::read_dir(root.join("docs/decisions")).map(|d| d.flatten().filter_map(|f| f.file_name().to_string_lossy().split('-').next()?.parse::<u32>().ok()).max().unwrap_or(0)).unwrap_or(0);
        let short: String = title.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>().split('-').filter(|p| !p.is_empty()).take(8).collect::<Vec<_>>().join("-");
        let (day, head): (String, Option<String>) = (self.inner.db()?.query_row("SELECT strftime('%Y-%m-%d','now','localtime')", [], |r| r.get(0)).map_err(store::db_err)?, files::git(&root, &["rev-parse", "--short=10", "HEAD"], false, &|| false).ok().filter(|o| o.ok).map(|o| o.text));
        let text = format!("# {title}\n\n- Date: {day}\n- State: accepted by the owner\n{}\n## Context\n\n{}\n\n## Decision\n\n{}\n\n## Consequences\n\n{}\n", head.map(|h| format!("- Written at commit: {h}\n")).unwrap_or_default(), context.trim(), decision.trim(), consequences.trim());
        let path = format!("docs/decisions/{:04}-{short}.md", used + 1);
        Ok(json!({"id":proposals::propose(&self.inner, project, "decision", "A decision record", &json!([{"fact":"docs_decision","value":title}]), vec![(path, Some(text))])?}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn a_changed_interface_reaches_reference_changelog_and_release_notes_exactly() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |p: &str, t: &str| { std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap(); std::fs::write(root.join(p), t).unwrap() };
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let docs = |version: &str| { let id = ask(json!({"do":"write_docs","project_id":b.project,"version":version}))?["id"].clone(); ask(json!({"do":"decide_proposal","id":id,"approve":true})) };
        write("package.json", "{\"version\":\"1.0.0\"}");
        write("src/cart.js", "// Adds all prices.\nexport function total(items) {\n  return 1;\n}\nexport const LIMIT = 5;\nfunction hidden() {}\napp.get('/orders', list);\n");
        docs("1.0.0").unwrap();
        assert!(read("docs/API.md").contains("- `export function total(items)`: Adds all prices. ([src/cart.js:2](../src/cart.js#L2))"));
        assert!(!read("docs/API.md").contains("hidden") && read("docs/API.md").contains("`export const LIMIT` ("));
        assert_eq!(outdated(&root, &stacks::built_in(), &|| false).unwrap(), None);
        // The owner's own words around it stay.
        write("docs/API.md", &format!("My preface\n\n{}\nMy ending\n", read("docs/API.md")));
        write("src/cart.js", "\n\nexport function total(items,\n  currency) {\n}\napp.get('/orders', list);\napp.post('/orders', add);\n");
        assert!(outdated(&root, &stacks::built_in(), &|| false).unwrap().unwrap().contains("total(items, currency)"));
        let seen = ask(json!({"do":"docs","project_id":b.project})).unwrap()["change"].clone();
        assert_eq!(seen, json!({"added":["HTTP POST /orders"],"removed":["export const LIMIT"],"changed":[["export function total(items)","export function total(items, currency)"]]}));
        assert_eq!(docs("1.0.0"), Err("DOCS_VERSION_EXISTS"));
        docs("2.0.0").unwrap();
        let (api, log, notes) = (read("docs/API.md"), read("CHANGELOG.md"), read("docs/releases/2.0.0.md"));
        assert!(api.starts_with("My preface") && api.trim_end().ends_with("My ending") && api.contains("total(items, currency)") && !api.contains("LIMIT"));
        assert!(log.find("## 2.0.0").unwrap() < log.find("## 1.0.0").unwrap());
        for t in [&log, &notes] { assert!(t.contains("`export function total(items)` is now `export function total(items, currency)`") && t.contains("Breaking: removed") && t.contains("`HTTP POST /orders`"), "{t}") }
        assert_eq!(outdated(&root, &stacks::built_in(), &|| false).unwrap(), None);
        assert_eq!(docs("../x"), Err("DOCS_VERSION_REJECTED"));
    }
    #[test]
    fn public_methods_of_classes_belong_to_the_reference() {
        let of = |t: &str, ext: &str| methods(&t.lines().collect::<Vec<_>>(), 0, "Cart", ext).into_iter().map(|m| m.1).collect::<Vec<_>>();
        let ts = "export class Cart extends Base {\n  private items = make(1);\n  constructor(private db: Db) {\n    super(db);\n  }\n  static async total(items: Item[],\n    tax = 2): Promise<number> {\n    if (tax) { return 1 }\n  }\n  private secret() {}\n  #own() {}\n  _inner() {}\n  get size(): number { return 1 }\n}\nfunction after() {}\n";
        assert_eq!(of(ts, "ts"), ["method Cart.constructor(private db: Db)", "method Cart.total(items: Item[], tax = 2): Promise<number>", "method Cart.size(): number"]);
        let py = "class Cart:\n    LIMIT = 4\n\n    def __init__(self, db):\n        self.db = db\n    async def total(self, tax: int = 2) -> int:\n        def inner(): pass\n        return 1\n    def _own(self): pass\n\ndef after(): pass\n";
        assert_eq!(of(py, "py"), ["method Cart.__init__(self, db)", "method Cart.total(self, tax: int = 2) -> int"]);
        let b = Bench::new();
        let root = b.dir.join("project");
        std::fs::write(root.join("cart.ts"), "export class Cart {\n  total(a: number): number {\n    return a\n  }\n}\nclass Hidden {\n  no() {}\n}\n").unwrap();
        let c = contract(&root, &stacks::built_in(), &|| false).unwrap();
        let text = reference(&c);
        assert!(text.contains("- `method Cart.total(a: number): number` ([cart.ts:2]") && !text.contains("no()"), "{text}");
        // What was written is recognised again, so a changed method shows as changed.
        let old = written(&place(None, "API", "api", &text).unwrap());
        std::fs::write(root.join("cart.ts"), "export class Cart {\n  total(a: number, b: number): number {\n    return a\n  }\n}\n").unwrap();
        let change = compare(&old, &contract(&root, &stacks::built_in(), &|| false).unwrap());
        assert_eq!((change.added.len(), change.removed.len(), change.changed.len()), (0, 0, 1));
    }
    #[test]
    fn a_web_address_names_what_it_expects_in_the_request() {
        let of = |t: &str, ext: &str| { let l: Vec<&str> = t.lines().collect(); l.iter().enumerate().filter_map(|(n, x)| route(x).map(|r| format!("{r}{}", expects(&l, n, ext)))).collect::<Vec<_>>() };
        let js = "app.post('/orders', async (req, res) => {\n  const { name, price = 1, tax: vat, ...rest } = req.body;\n  // req.body.old\n  save(req.body.count, req.query.page, req.body['note'], req.body.toString());\n});\napp.get('/orders', list);\nrouter.put('/orders/:id', check, change);\nfunction change(req, res) {\n  const input = req.body;\n  save(input.total);\n}\nfunction other(req) { req.body.hidden }\n";
        assert_eq!(of(js, "js"), ["HTTP POST /orders body: name, price, tax, count, note; query: page", "HTTP GET /orders", "HTTP PUT /orders/:id body: total"]);
        let py = "@app.route('/a', methods=['POST'])\ndef a():\n    data = request.get_json()\n    # data['old']\n    return save(data['name'], data.get('age'), request.args.get('page'))\n\ndef b():\n    return request.json['hidden']\n\n@app.post('/items')\nasync def make(item: Item, db: Session = None, n: int = 1):\n    return item\n";
        assert_eq!(of(py, "py"), ["HTTP POST /a body: name, age; query: page", "HTTP POST /items body: Item"]);
        // A new field changes the address, it does not remove it.
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |f: &str| std::fs::write(root.join("api.js"), format!("app.post('/orders', (req, res) => {{\n  add(req.body.name{f});\n}});\n")).unwrap();
        write("");
        let old = written(&place(None, "API", "api", &reference(&contract(&root, &stacks::built_in(), &|| false).unwrap())).unwrap());
        write(", req.body.price");
        let c = compare(&old, &contract(&root, &stacks::built_in(), &|| false).unwrap());
        assert_eq!((c.added.len(), c.removed.len(), c.changed), (0, 0, vec![("HTTP POST /orders body: name".to_owned(), "HTTP POST /orders body: name, price".to_owned())]));
    }
    #[test]
    fn decisions_are_numbered_and_heads_are_read_exactly() {
        let b = Bench::new();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        for n in 1..=2 {
            let id = ask(json!({"do":"write_decision","project_id":b.project,"title":"Use SQLite: one file","context":"We need a store.","decision":"SQLite is used.","consequences":"One writer at a time."})).unwrap()["id"].clone();
            ask(json!({"do":"decide_proposal","id":id,"approve":true})).unwrap();
            assert!(b.dir.join(format!("project/docs/decisions/{n:04}-use-sqlite-one-file.md")).exists());
        }
        let h = |t: &str, e: &str| head(&t.lines().collect::<Vec<_>>(), 0, e);
        assert_eq!(h("pub fn a<T: X>(b: &str) -> Result<u8, E> {", "rs"), "pub fn a<T: X>(b: &str) -> Result<u8, E>");
        assert_eq!(h("export const add = (a: number, b = 2) => a + b;", "ts"), "export const add = (a: number, b = 2) => a + b");
        assert_eq!(h("def f(a: int = 1) -> str:", "py"), "def f(a: int = 1) -> str");
        assert_eq!(route("@app.route(\"/x\", methods=[\"POST\"])").as_deref(), Some("HTTP POST /x"));
        assert_eq!(place(Some("a <!-- dakzo:x -->"), "T", "x", "p"), Err("DOCS_MARKS_DAMAGED"));
    }
}
