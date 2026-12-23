//! Keeps the written side of a project true: interface reference, changelog,
//! release notes, development guide and decision records. The reference is
//! read from the code, never written by a model, and the old one is the base
//! for saying what changed. Own text around the marked parts stays untouched,
//! and every update is a change the owner approves.
use super::{answers::{self, Around}, files, proposals, redact, stacks, store::{self, R}, unused, Assistant};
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
    let _shortcuts = super::aliases::of(root);
    let (mut out, mut texts) = (Contract::new(), BTreeMap::new());
    let cut = files::walk(root, stop, &mut |path, full, size| {
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        if size > files::MAX_READ || !["js", "jsx", "ts", "tsx", "mjs", "cjs", "py", "rs", "go"].contains(&ext) || stacks::is_test(adapters, path) || path.contains(".min.") || path.split('/').any(|d| ["test", "tests", "e2e", "examples", "fixtures"].contains(&d)) || path.split('/').next_back().is_some_and(|f| f.contains(".config.")) { return true }
        let Some(text) = std::fs::read(full).ok().and_then(|b| String::from_utf8(b).ok()) else { return true };
        texts.insert(path.to_owned(), text);
        true
    })?;
    if cut { return Err("DOCS_TOO_LARGE") }
    // Other files are followed only if the project answers web addresses.
    let around = texts.values().any(|t| t.lines().any(|l| route(l).is_some())).then(|| Around::read(&texts));
    for (path, text) in &texts {
        if stop() { return Err("CANCELLED") }
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        let lines: Vec<&str> = text.lines().collect();
        for (n, l) in lines.iter().enumerate() {
            let shown = match route(l) { Some(r) => format!("{r}{}", around.as_ref().filter(|_| answers::reads(path)).map(|a| a.of(path, n, answering(&lines, n, ext))).unwrap_or_default()), None => match unused::definition(l, ext) {
                // In Python everything without an underscore is open to others.
                Some((_, shared)) if shared || ext == "py" => head(&lines, n, ext),
                _ => continue,
            } };
            let about = n.checked_sub(1).and_then(|p| lines.get(p)).map(|p| p.trim().trim_start_matches(['/', '#', '*', '!']).trim_end_matches("*/").trim()).filter(|_| lines[n - 1].trim_start().starts_with(['/', '#', '*']) && !lines[n - 1].contains("#[")).unwrap_or("");
            let item = Item { path: path.clone(), line: n + 1, text: shown, about: redact::redact(&files::clip(about, 200)) };
            out.insert(format!("{path}\n{}", key(&item.text)), item);
            if let Some((name, shared)) = unused::definition(l, ext).filter(|_| l.contains("class ")) {
                if shared || ext == "py" { for (at, text) in methods(&lines, n, name, ext) { let item = Item { path: path.clone(), line: at + 1, text, about: String::new() }; out.entry(format!("{path}\n{}", key(&item.text))).or_insert(item); } }
            }
        }
    }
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
        let of = |t: &str, ext: &str| { let f = format!("a.{ext}"); let a = Around::read(&BTreeMap::from([(f.clone(), t.to_owned())])); let l: Vec<&str> = t.lines().collect(); l.iter().enumerate().filter_map(|(n, x)| route(x).map(|r| format!("{r}{}", a.of(&f, n, answering(&l, n, ext))))).collect::<Vec<_>>() };
        let js = "app.post('/orders', async (req, res) => {\n  const { name, price = 1, tax: vat, ...rest } = req.body;\n  // req.body.old\n  save(req.body.count, req.query.page, req.body['note'], req.body.toString());\n});\napp.get('/orders', list);\nrouter.put('/orders/:id', check, change);\nfunction change(req, res) {\n  const input = req.body;\n  save(input.total);\n}\nfunction other(req) { req.body.hidden }\n";
        assert_eq!(of(js, "js"), ["HTTP POST /orders body: name, price?: number, tax, count, note; query: page", "HTTP GET /orders", "HTTP PUT /orders/:id body: total"]);
        let py = "@app.route('/a', methods=['POST'])\ndef a():\n    data = request.get_json()\n    # data['old']\n    return save(data['name'], data.get('age'), request.args.get('page'))\n\ndef b():\n    return request.json['hidden']\n\n@app.post('/items')\nasync def make(item: Item, db: Session = None, n: int = 1):\n    return item\n";
        assert_eq!(of(py, "py"), ["HTTP POST /a body: name, age; query: page", "HTTP POST /items body: Item; query: n?: int"]);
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
    fn fields_of_an_address_show_the_types_the_code_states() {
        let files = [
            ("src/api.ts", "import type { Order } from './forms';\nimport { Search } from './forms';\napp.post('/a', (req: Request, res) => {\n  const input: Order = req.body;\n  const out: Done = make(input);\n  res.json(out);\n});\ninterface Done { id: number; state: 'open' | 'paid' }\napp.get('/b', (req, res) => {\n  const { page = 1, sort } = req.query as Search;\n  if (typeof sort !== 'string') return res.status(400).json({ error: 'sort', ok: false });\n  show(Number(req.query.size), req.query.word.trim());\n});\napp.put('/c', (req: Request<{}, any, New>, res) => save(req.body));\ntype New = z.infer<typeof Form>;\nconst Form = z.object({ name: z.string(), tags: z.array(z.string()).optional() });\n"),
            ("src/forms.ts", "interface Base {\n  note?: string;\n}\nexport interface Order extends Base {\n  id: number;\n  lines: Array<{ sku: string }>;\n}\nexport interface Search { page?: string }\n"),
            ("app.py", "@app.route('/p')\ndef p():\n    n = request.args.get('n', 1, type=int)\n    size = int(request.args.get('size'))\n    data = request.get_json()\n    if isinstance(data['name'], str): pass\n    return {'ok': True, 'n': n}\n"),
        ].map(|(p, t)| (p.to_owned(), t.to_owned()));
        let a = Around::read(&BTreeMap::from(files.clone()));
        let of = |p: usize| { let (f, t) = &files[p]; let l: Vec<&str> = t.lines().collect(); l.iter().enumerate().filter_map(|(n, x)| route(x).map(|r| format!("{r}{}", a.of(f, n, answering(&l, n, f.rsplit('.').next().unwrap()))))).collect::<Vec<_>>() };
        assert_eq!(of(0), ["HTTP POST /a body: id: number, lines: Array<{ sku: string }>, note?: string -> 200 {id: number, state: 'open' | 'paid'}", "HTTP GET /b query: page?: number, sort: string, size: number, word: string -> 400 {error: string, ok: boolean}", "HTTP PUT /c body: name: string, tags?: string[]"]);
        assert_eq!(of(2), ["HTTP GET /p body: name: str; query: n?: int, size: int -> 200 {ok: bool, n}"]);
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
    #[test]
    fn answers_and_fields_checked_in_other_files_are_named() {
        let root = std::env::temp_dir().join(format!("dakzo-answers-{}", store::id()));
        for d in ["src/web", "app"] { std::fs::create_dir_all(root.join(d)).unwrap() }
        for (p, t) in [
            ("src/web/routes.js", "import { create, show } from './orders.js';\nimport * as check from '../check.js';\nimport { Guest } from '../check.js';\napp.post('/orders', check.signed, create);\napp.get('/orders/:id', show);\napp.post('/guests', valid(Guest), (req, res) => {\n  const out = { id: 1, ...more };\n  res.status(201).json(out);\n});\napp.delete('/orders/:id', (req, res) => res.sendStatus(204));\napp.get('/feed', (req, res) => {\n  res.json(rows);\n});\n"),
            ("src/web/orders.js", "import { price, Order } from '../check.js';\nexport async function create(req, res) {\n  const input = req.body;\n  if (!price(input)) return res.status(400).json({ error: 'price' });\n  const good = Order.parse(req.body);\n  save(good.note);\n  res.json({ id: 1, total: good.total });\n}\nexport const show = (req, res) => {\n  deny(res);\n  res.json({ id: 2 });\n};\nfunction deny(res) {\n  res.status(404).json({ error: 'gone', code: 7 });\n}\n"),
            ("src/check.js", "export function price(order) {\n  return order.total > 0 && order.currency;\n}\nexport const Order = z.object({\n  total: z.number(),\n  lines: z.array(z.object({ sku: z.string() })),\n});\nexport const Guest = z.object({ mail: z.string() });\nexport function signed(req, res, next) {\n  if (!req.query.key) return res.status(401).end();\n  next();\n}\n"),
            ("app/main.py", "from .forms import Item, Shown\n\n@app.post('/items', status_code=201, response_model=Shown)\nasync def make(item: Item):\n    if item.price < 0:\n        raise HTTPException(status_code=422, detail='x')\n    return item\n\n@app.route('/b')\ndef b():\n    if bad:\n        return jsonify(error='no'), 400\n    return {'id': 1, 'name': n}\n"),
            ("app/forms.py", "class Item(BaseModel):\n    name: str\n    price: float = 0\n\n    def x(self):\n        y: int = 1\n\nclass Shown(BaseModel):\n    id: int\n"),
        ] { std::fs::write(root.join(p), t).unwrap() }
        let c = contract(&root, &stacks::built_in(), &|| false).unwrap();
        let mut all: Vec<&str> = c.values().map(|i| i.text.as_str()).filter(|t| t.starts_with("HTTP")).collect();
        all.sort();
        assert_eq!(all, [
            "HTTP DELETE /orders/:id -> 204",
            "HTTP GET /b -> 200 {id: int, name}; 400 {error: str}",
            "HTTP GET /feed -> 200",
            "HTTP GET /orders/:id -> 200 {id: number}; 404 {error: string, code: number}",
            "HTTP POST /guests body: mail: string -> 201 {id: number, …}",
            "HTTP POST /items body: name: str, price?: float -> 201 {id: int}; 422 {detail}",
            "HTTP POST /orders body: note, total: number, currency, lines: object[]; query: key -> 200 {id: number, total}; 400 {error: string}; 401",
        ]);
        let _ = std::fs::remove_dir_all(root);
    }
}
