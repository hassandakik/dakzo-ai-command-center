//! Joining copied functions of Rust and Go. Both languages say exactly which
//! file belongs to which module, so DAKZO works out from the text whether one
//! file can reach the other. Whatever is not plain is left as it is.
use super::{store::R, structure::Unit};
use std::collections::{BTreeMap, BTreeSet};

type All = BTreeMap<String, String>;
fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }
fn dir(p: &str) -> &str { p.rsplit_once('/').map_or("", |x| x.0) }
fn under(d: &str, n: &str) -> String { if d.is_empty() { n.into() } else { format!("{d}/{n}") } }
/// The words of a function that are neither fields nor methods, each with what
/// stands before and after it.
fn uses(text: &str) -> Vec<(&str, &str, &str)> {
    let mut out = Vec::new();
    let mut from = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (from, word(c)) {
            (None, true) => from = Some(i),
            (Some(f), false) => { let w = &text[f..i]; if !w.starts_with(|c: char| c.is_ascii_digit()) && !(text[..f].ends_with('.') && !text[..f].ends_with("..")) { out.push((w, &text[..f], &text[i..])) } from = None }
            _ => {}
        }
    }
    out
}
/// The text without comments and without what stands in quotes, except what a
/// Rust text puts in between braces.
fn plain(ext: &str, text: &str) -> String {
    super::flow::code(ext, text).iter().map(|l| {
        let (mut out, mut quote, mut skip, mut fill) = (String::new(), false, false, false);
        for c in l.chars() {
            if quote { if skip { skip = false } else if c == '\\' { skip = true } else if c == '"' { quote = false; fill = false } else if ext == "rs" && c == '{' { fill = true; out.push(' ') } else if fill && !word(c) { fill = false; out.push(' ') } else if fill { out.push(c) } continue }
            if c == '"' { quote = true; out.push(' '); continue }
            out.push(c);
        }
        out
    }).collect::<Vec<_>>().join("\n")
}

// ---- Rust ----
#[derive(Clone, PartialEq, Debug)]
struct Step { name: String, seen: String }
/// Where a file stands: the first file of its crate and the modules down to it.
type Place = (String, Vec<Step>);
/// The word before an item that says who may use it, and the rest.
fn seen(l: &str) -> (&str, &str) {
    let Some(r) = l.strip_prefix("pub") else { return ("", l) };
    if let Some(r) = r.strip_prefix(' ') { return ("pub", r) }
    if r.starts_with('(') { if let Some(i) = r.find(')') { return (&l[..3 + i + 1], r[i + 1..].trim_start()) } }
    ("", l)
}
fn places(all: &All) -> BTreeMap<String, Vec<Place>> {
    let mut out: BTreeMap<String, Vec<Place>> = BTreeMap::new();
    let first = |p: &str| { let d = dir(p); let last = d.rsplit('/').next().unwrap_or(""); p.ends_with(".rs") && (last == "src" && (p.ends_with("/lib.rs") || p.ends_with("/main.rs")) || last == "bin" || dir(d).ends_with("src/bin") && p.ends_with("/main.rs") || ["tests", "examples", "benches"].contains(&last)) };
    for root in all.keys().filter(|p| first(p)) {
        let mut open: Vec<(String, Vec<Step>, bool)> = vec![(root.clone(), vec![], true)];
        while let Some((file, path, top)) = open.pop() {
            out.entry(file.clone()).or_default().push((root.clone(), path.clone()));
            if path.len() > 12 { continue }
            let base = if top || file.ends_with("/mod.rs") { dir(&file).to_owned() } else { file.trim_end_matches(".rs").to_owned() };
            let mut before = "";
            for l in all[&file].lines() {
                let (who, r) = seen(l);
                if let Some(name) = r.strip_prefix("mod ").and_then(|r| r.trim_end().strip_suffix(';')).map(str::trim) {
                    // `#[cfg]` or `#[path]` before it: not certain, so it has no place.
                    if !before.trim_end().ends_with(']') && name.chars().all(word) { if let Some(f) = [format!("{name}.rs"), format!("{name}/mod.rs")].iter().map(|n| under(&base, n)).find(|f| all.contains_key(f)) { let mut p = path.clone(); p.push(Step { name: name.into(), seen: who.into() }); open.push((f, p, false)) } }
                }
                before = l;
            }
        }
    }
    out
}
fn whole(path: &[Step]) -> String { std::iter::once("crate").chain(path.iter().map(|s| s.name.as_str())).collect::<Vec<_>>().join("::") }
/// `a::{b, c as d}` written out one by one: the name here and what it means.
fn unfold(before: &str, t: &str, out: &mut Vec<(String, String)>) {
    let t = t.trim();
    if let Some(i) = t.find('{') {
        let head = format!("{before}{}", &t[..i]);
        let inner = t[i + 1..].trim_end().trim_end_matches('}');
        let (mut deep, mut from) = (0, 0);
        // The last bracket was cut off with others that belong inside.
        let inner = format!("{inner}{}", "}".repeat(inner.matches('{').count().saturating_sub(inner.matches('}').count())));
        for (n, c) in inner.char_indices() { match c { '{' => deep += 1, '}' => deep -= 1, ',' if deep == 0 => { unfold(&head, &inner[from..n], out); from = n + 1 } _ => {} } }
        if !inner[from..].trim().is_empty() { unfold(&head, &inner[from..], out) }
        return;
    }
    if t.is_empty() { return }
    let (what, name) = t.split_once(" as ").map_or((t, None), |(a, b)| (a.trim(), Some(b.trim())));
    let full = format!("{before}{what}");
    let full = full.strip_suffix("::self").unwrap_or(&full).to_owned();
    out.push((name.unwrap_or(full.rsplit("::").next().unwrap_or("")).to_owned(), full));
}
/// What the names of a file mean, and everything it takes in as a whole.
fn meanings(text: &str, path: &[Step]) -> (BTreeMap<String, String>, BTreeSet<String>) {
    let (mut own, mut taken) = (BTreeSet::new(), Vec::new());
    let mut lines = text.lines();
    while let Some(l) = lines.next() {
        let mut r = seen(l).1;
        if let Some(u) = r.strip_prefix("use ") {
            let mut all = u.to_owned();
            while !all.contains(';') { let Some(n) = lines.next() else { break }; all.push(' '); all.push_str(n.trim()) }
            unfold("", all.split(';').next().unwrap_or(""), &mut taken);
            continue;
        }
        while let Some(x) = ["async ", "unsafe ", "const fn ", "extern \"C\" "].iter().find_map(|p| r.strip_prefix(p).map(|x| if *p == "const fn " { &r[6..] } else { x })) { r = x }
        if let Some(x) = ["fn ", "struct ", "enum ", "union ", "trait ", "type ", "const ", "static mut ", "static ", "mod ", "macro_rules! "].iter().find_map(|p| r.strip_prefix(p)) { own.insert(x.split(|c| !word(c)).next().unwrap_or("").to_owned()); }
    }
    let here = whole(path);
    let up = |n: usize| whole(&path[..path.len().saturating_sub(n)]);
    let full = |t: &str| {
        let t = t.trim_start_matches("::");
        let (first, rest) = t.split_once("::").map_or((t, String::new()), |(a, b)| (a, format!("::{b}")));
        match first { "self" => here.clone() + &rest, "super" => { let n = t.split("::").take_while(|p| *p == "super").count(); let left: Vec<&str> = t.split("::").skip(n).collect(); std::iter::once(up(n)).chain(left.into_iter().map(str::to_owned)).collect::<Vec<_>>().join("::") } f if own.contains(f) => format!("{here}::{t}"), _ => t.to_owned() }
    };
    let (mut names, mut globs) = (BTreeMap::new(), BTreeSet::new());
    for (n, t) in &taken { if n == "*" { globs.insert(full(t)); } else { names.insert(n.clone(), full(t)); } }
    for o in own { names.insert(o, "own".into()); }
    (names, globs)
}
// ---- methods ----
/// What a method belongs to: the line that opens its `impl`, or its receiver.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Owner { head: String, kind: String, own: String }
/// The name of a method alone, without the type before it.
pub(super) fn bare<'a>(ext: &str, name: &'a str) -> &'a str { match ext { "rs" => name.rsplit("::").next().unwrap_or(name), "go" => name.rsplit('.').next().unwrap_or(name), _ => name } }
/// `func (c *Cart[T]) Total(…)`: the receiver, its type, and what follows.
fn receiver(head: &str) -> Option<(&str, &str, &str)> {
    let r = head.strip_prefix("func (")?;
    let (inside, rest) = r.split_once(") ")?;
    let (name, kind) = inside.trim().split_once(' ').unwrap_or(("", inside.trim()));
    Some((name, kind.trim(), rest))
}
/// The type an `impl` line is about; none for a trait and for anything unusual.
fn implements(l: &str) -> Option<&str> {
    let r = l.strip_prefix("impl")?.trim_end().strip_suffix('{')?.trim();
    let r = if r.starts_with('<') { let mut deep = 0; let end = r.char_indices().find(|(i, c)| { match c { '<' => deep += 1, '>' if !r[..*i].ends_with('-') => deep -= 1, _ => {} } deep == 0 })?.0; r[end + 1..].trim() } else { r };
    let name = &r[..r.find(|c| !word(c)).unwrap_or(r.len())];
    let after = r[name.len()..].split(" where ").next().unwrap_or("");
    (!name.is_empty() && !after.contains(" for ") && (after.trim().is_empty() || after.starts_with('<'))).then_some(name)
}
pub(super) fn owner(ext: &str, text: &str, u: &Unit) -> Option<Owner> {
    let lines: Vec<&str> = text.lines().collect();
    if ext == "go" { let (own, kind, _) = receiver(lines[u.line - 1])?; return Some(Owner { head: kind.into(), kind: kind.trim_start_matches('*').split('[').next().unwrap_or("").into(), own: own.into() }) }
    if !lines[u.line - 1].starts_with(' ') { return None }
    let head = lines[..u.line - 1].iter().rev().find(|l| !l.is_empty() && !l.starts_with([' ', '\t', '/', '#']))?;
    Some(Owner { head: (*head).into(), kind: implements(head)?.into(), own: String::new() })
}
/// The methods of a file. Their names carry the type, as `Cart::total` or `Cart.Total`.
pub(super) fn methods(path: &str, text: &str) -> Vec<Unit> {
    let ext = if path.ends_with(".rs") { "rs" } else if path.ends_with(".go") { "go" } else { return vec![] };
    let lines: Vec<&str> = text.lines().collect();
    let end = lines.iter().position(|l| l.trim() == "#[cfg(test)]").filter(|_| ext == "rs").unwrap_or(lines.len());
    let mut kind = None;
    (0..end).filter_map(|n| {
        let l = lines[n];
        let (name, shown) = if ext == "go" { let (_, kind, rest) = receiver(l)?; let kind = kind.trim_start_matches('*').split('[').next().unwrap_or(""); let name = &rest[..rest.find(|c| !word(c))?]; (name, format!("{kind}.{name}")) } else {
            if !l.starts_with([' ', '\t', '/', '#']) && !l.is_empty() { kind = implements(l) }
            // Written the usual way: directly inside, four places in.
            let r = l.strip_prefix("    ").filter(|r| !r.starts_with(' '))?;
            let mut r = seen(r).1;
            while let Some(x) = ["async ", "const fn "].iter().find_map(|p| r.strip_prefix(p).map(|x| if *p == "async " { x } else { &r[6..] })) { r = x }
            let r = r.strip_prefix("fn ")?;
            let name = &r[..r.find(|c| !word(c))?];
            (name, format!("{}::{name}", kind?))
        };
        let (from, to) = super::cleanup::extent(&lines, n + 1, ext)?;
        Some(Unit { path: path.into(), ext: ext.into(), name: shown, line: n + 1, from, to, decisions: 0, reachable: true, tests: vec![] }).filter(|_| !name.is_empty())
    }).collect()
}
/// Whether the text of a method needs the object or the type it belongs to.
fn needs(ext: &str, text: &str, o: &Owner) -> bool {
    if ext == "rs" { return uses(&plain("rs", text)).iter().any(|(w, _, _)| *w == "self" || *w == "Self") }
    let inside = text.split_once('\n').map_or("", |x| x.1);
    !o.own.is_empty() && uses(&plain("go", inside)).iter().any(|(w, _, _)| *w == o.own)
}
/// The text two copies have in common, and what else has to be the same: the
/// type, if they use the object, or nothing at all.
pub(super) fn alike(ext: &str, all: &All, path: &str, text: &str, o: &Owner) -> String {
    if !needs(ext, text, o) { return if ext == "go" { receiver(text).map_or(text.to_owned(), |r| format!("func {}", r.2)) } else { text.into() } }
    let place = if ext == "go" { format!("{} {}", dir(path), package(&all[path])) } else {
        let at = places(all);
        let Some([(root, p)]) = at.get(path).map(Vec::as_slice) else { return format!("{path} {}\n{text}", o.head) };
        format!("{root} {}", meanings(&all[path], p).0.get(&o.kind).map_or(String::new(), |m| if m == "own" { format!("{}::{}", whole(p), o.kind) } else { m.clone() }))
    };
    format!("{place} {}\n{text}", o.head)
}
/// The names of the parameters of a Rust function, whether it has `self`, and
/// its head without `mut`, which a call does not need.
fn given(head: &str, name: &str) -> Option<(Vec<String>, bool, String)> {
    let at = head.find(&format!("fn {name}"))? + 3 + name.len();
    let r = &head[at..];
    let (kinds, r) = if r.starts_with('<') { let mut deep = 0; let end = r.char_indices().find(|(i, c)| { match c { '<' => deep += 1, '>' if !r[..*i].ends_with('-') => deep -= 1, _ => {} } deep == 0 })?.0; (&r[1..end], &r[end + 1..]) } else { ("", r) };
    let r = r.strip_prefix('(')?;
    let (mut deep, mut end) = (1, None);
    for (i, c) in r.char_indices() { match c { '(' | '[' | '{' => deep += 1, ')' | ']' | '}' => { deep -= 1; if deep == 0 { end = Some(i); break } } _ => {} } }
    let params = &r[..end?];
    if !r[params.len()..].trim_end().ends_with('{') { return None }
    let (mut out, mut own, mut deep, mut from, mut new) = (Vec::new(), false, 0, 0, Vec::new());
    for (i, c) in params.char_indices().chain([(params.len(), ',')]) {
        match c { '(' | '[' | '{' | '<' => deep += 1, ')' | ']' | '}' => deep -= 1, '>' if !params[..i].ends_with('-') => deep -= 1, _ => {} }
        if c != ',' || deep != 0 { continue }
        let one = params[from.min(i)..i].trim();
        from = i + 1;
        if one.is_empty() { continue }
        let left = one.split(':').next().unwrap_or("").trim();
        if left == "self" || left == "mut self" || left.starts_with('&') && left.ends_with("self") { own = true; new.push(if left == "mut self" { one.replacen("mut ", "", 1) } else { one.to_owned() }); continue }
        let one = one.strip_prefix("mut ").unwrap_or(one);
        let n = one.split(':').next().unwrap_or("").trim();
        if n == "_" || !one.contains(':') || !n.chars().all(word) { return None }
        out.push(n.to_owned());
        new.push(one.to_owned());
    }
    // A type that only the caller can name has to be in the parameters.
    let known: BTreeSet<&str> = params.split(|c| !word(c)).collect();
    for k in kinds.split(',').map(str::trim).filter(|k| !k.is_empty() && !k.starts_with('\'') && k.starts_with(|c: char| c.is_alphabetic())) { let n = k.trim_start_matches("const ").split(|c| !word(c)).next().unwrap_or(""); if !known.contains(n) { return None } }
    Some((out, own, format!("{}{}{}", &head[..head.len() - r.len()], new.join(", "), &r[params.len()..])))
}
/// Joins methods: the copy keeps its name and hands its work to the other one.
fn method(all: &All, keep: &Unit, copy: &Unit) -> R<(Option<String>, String)> {
    let (a, b) = (all.get(&keep.path).ok_or("NOT_FOUND")?, all.get(&copy.path).ok_or("NOT_FOUND")?);
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let marked = |l: &[&str], u: &Unit| u.from > 1 && l[u.from - 2].trim_end().ends_with(']') || l[u.from - 1..u.line].iter().any(|x| x.trim_start().starts_with("#["));
    if marked(&la, keep) || marked(&lb, copy) { return Err("TWIN_OWN_FILE") }
    let same = keep.path == copy.path;
    let raw = la[keep.line - 1..keep.to].join("\n");
    let (oa, ob) = (owner("rs", a, keep), owner("rs", b, copy));
    let bound = oa.as_ref().is_some_and(|o| needs("rs", &raw, o));
    let (keep_name, copy_name) = (bare("rs", &keep.name), bare("rs", &copy.name));
    let text = plain("rs", &raw);
    for (w, _, after) in uses(&text) { if ["super", "static", "thread_local"].contains(&w) && !(same && w == "super") || after.starts_with('!') && ["file", "line", "column", "module_path", "include", "include_str", "include_bytes"].contains(&w) { return Err("TWIN_OWN_FILE") } }
    let (indent, rest_a) = la[keep.line - 1].split_at(la[keep.line - 1].len() - la[keep.line - 1].trim_start().len());
    let (args, own, _) = given(la[keep.line - 1], keep_name).ok_or("TWIN_NO_WAY")?;
    let (_, _, head) = given(lb[copy.line - 1], copy_name).ok_or("TWIN_NO_WAY")?;
    if rest_a.contains("unsafe ") || rest_a.contains("extern ") { return Err("TWIN_NO_WAY") }
    let mut kept = None;
    let mut before = String::new();
    if !same {
        let at = places(all);
        let one = |p: &str| at.get(p).filter(|l| l.len() == 1).map(|l| l[0].clone()).ok_or("TWIN_NO_WAY");
        let ((ra, pa), (rb, pb)) = (one(&keep.path)?, one(&copy.path)?);
        if ra != rb { return Err("TWIN_NO_WAY") }
        let ((na, ga), (nb, gb)) = (meanings(a, &pa), meanings(b, &pb));
        let full = |n: &BTreeMap<String, String>, p: &[Step], w: &str| n.get(w).map(|m| if m == "own" { format!("{}::{w}", whole(p)) } else { m.clone() });
        let about = if bound { oa.as_ref().map_or(String::new(), |o| o.head.clone()) } else { String::new() };
        for (w, before, _) in uses(&text).into_iter().chain(uses(&about)) {
            if w == keep_name || w == "self" || w == "Self" || before.ends_with("::") { continue }
            let (x, y) = (full(&na, &pa, w), full(&nb, &pb, w));
            if x != y || x.is_none() && w.len() > 1 && w.chars().any(|c| c.is_ascii_uppercase()) && !w.chars().any(|c| c.is_ascii_lowercase()) { return Err("TWIN_OTHER_MEANING") }
        }
        if ga != gb { return Err("TWIN_OTHER_MEANING") }
        let now = seen(rest_a).0;
        let need = open(&pa, &pb, now, "")?;
        if need != now { let mut l: Vec<String> = la.iter().map(|x| x.to_string()).collect(); l[keep.line - 1] = format!("{indent}{need} {}", seen(rest_a).1); kept = Some(l.join("\n") + if a.ends_with('\n') { "\n" } else { "" }) }
        before = format!("{}::", whole(&pa));
        if let Some(o) = oa.as_ref().filter(|_| !bound) {
            // The type itself has to be within reach as well.
            let line = la.iter().find(|l| { let r = seen(l).1; ["struct ", "enum ", "union "].iter().any(|k| r.strip_prefix(k).is_some_and(|r| r.split(|c| !word(c)).next() == Some(o.kind.as_str()))) }).ok_or("TWIN_NO_WAY")?;
            let now = seen(line).0;
            if open(&pa, &pb, now, "")? != now { return Err("TWIN_NO_WAY") }
        }
    }
    if same && oa.is_none() && args.iter().any(|x| x == keep_name) { return Err("TWIN_NO_WAY") }
    let call = match &oa {
        Some(o) if bound => { if ob.as_ref().map(|x| &x.head) != Some(&o.head) { return Err("TWIN_OTHER_MEANING") } if own { format!("self.{keep_name}") } else { format!("Self::{keep_name}") } }
        // Which types an `impl<T>` is about cannot be told from a call alone.
        Some(o) => { if own || o.head.trim_end() != format!("impl {} {{", o.kind) { return Err("TWIN_NO_WAY") } format!("{before}{}::{keep_name}", o.kind) }
        None => format!("{before}{keep_name}"),
    };
    let mut out: Vec<String> = lb.iter().map(|l| l.to_string()).collect();
    let inner = " ".repeat(lb[copy.line - 1].len() - lb[copy.line - 1].trim_start().len() + 4);
    out.splice(copy.line - 1..copy.to - 1, [head, format!("{inner}{call}({}){}", args.join(", "), if rest_a.contains("async fn ") { ".await" } else { "" })]);
    Ok((kept, out.join("\n") + if b.ends_with('\n') { "\n" } else { "" }))
}
/// How open a name has to be so that the other file reaches it; an error if
/// a module on the way is closed.
fn open<'a>(pa: &[Step], pb: &[Step], now: &'a str, other: &str) -> R<&'a str> {
    let name = |p: &[Step]| p.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    let (to, from) = (name(pa), name(pb));
    for (i, s) in pa.iter().enumerate() {
        let need = match s.seen.as_str() { "pub" | "pub(crate)" => continue, "" => i, "pub(super)" => i.saturating_sub(1), _ => return Err("TWIN_NO_WAY") };
        if !from.starts_with(&to[..need]) { return Err("TWIN_NO_WAY") }
    }
    let near = from.starts_with(&to) || now == "pub(super)" && from.starts_with(&to[..to.len().saturating_sub(1)]);
    // What is handed on must be as open as the name it is handed on by.
    Ok(match (now, other) { ("pub", _) => "pub", (_, "pub") => "pub", ("pub(crate)", _) => "pub(crate)", (_, "") if near => now, _ => "pub(crate)" })
}
/// Both files after the change, as `twins::joined` gives them.
pub(super) fn rust(all: &All, keep: &Unit, copy: &Unit) -> R<(Option<String>, String)> {
    let (a, b) = (all.get(&keep.path).ok_or("NOT_FOUND")?, all.get(&copy.path).ok_or("NOT_FOUND")?);
    if keep.path == copy.path || [(a, keep), (b, copy)].iter().any(|(t, u)| t.lines().nth(u.line - 1).is_some_and(|l| l.starts_with(' '))) { return method(all, keep, copy) }
    let at = places(all);
    let one = |p: &str| at.get(p).filter(|l| l.len() == 1).map(|l| l[0].clone()).ok_or("TWIN_NO_WAY");
    let ((ra, pa), (rb, pb)) = (one(&keep.path)?, one(&copy.path)?);
    if ra != rb { return Err("TWIN_NO_WAY") }
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    // An attribute, such as `#[test]` or `#[cfg(…)]`, belongs to its function.
    let marked = |l: &[&str], u: &Unit| u.from > 1 && l[u.from - 2].trim_end().ends_with(']') || l[u.from - 1..u.line].iter().any(|x| x.starts_with("#["));
    if marked(&la, keep) || marked(&lb, copy) { return Err("TWIN_OWN_FILE") }
    let text = plain("rs", &la[keep.line - 1..keep.to].join("\n"));
    let ((na, ga), (nb, gb)) = (meanings(a, &pa), meanings(b, &pb));
    for (w, before, after) in uses(&text) {
        if w == keep.name { continue }
        // Its own module, its place in the text, or a value it keeps between calls.
        if ["super", "self", "Self", "static", "thread_local"].contains(&w) || after.starts_with('!') && ["file", "line", "column", "module_path", "include", "include_str", "include_bytes"].contains(&w) { return Err("TWIN_OWN_FILE") }
        if before.ends_with("::") { continue }
        let (x, y) = (na.get(w), nb.get(w));
        if x != y || x.is_some_and(|x| x == "own") { return Err("TWIN_OTHER_MEANING") }
        // A constant nobody declares in plain sight may come from a macro.
        if x.is_none() && w.len() > 1 && w.chars().any(|c| c.is_ascii_uppercase()) && !w.chars().any(|c| c.is_ascii_lowercase()) { return Err("TWIN_OTHER_MEANING") }
    }
    if ga != gb { return Err("TWIN_OTHER_MEANING") }
    let (head, other) = (la[keep.line - 1], seen(lb[copy.line - 1]).0);
    let (now, rest) = seen(head);
    let need = open(&pa, &pb, now, other)?;
    let end = |t: &str| if t.ends_with('\n') { "\n" } else { "" };
    let kept = (need != now).then(|| { let mut l: Vec<String> = la.iter().map(|x| x.to_string()).collect(); l[keep.line - 1] = format!("{need} {rest}"); l.join("\n") + end(a) });
    let line = format!("{}{}use {}::{}{};", other, if other.is_empty() { "" } else { " " }, whole(&pa), keep.name, if keep.name == copy.name { String::new() } else { format!(" as {}", copy.name) });
    let mut out: Vec<String> = lb.iter().map(|l| l.to_string()).collect();
    out.splice(copy.from - 1..copy.to, []);
    if copy.from >= 2 && out.get(copy.from - 2).is_some_and(|l| l.is_empty()) && out.get(copy.from - 1).is_none_or(|l| l.is_empty()) { out.remove(copy.from - 2); }
    let place = lb.iter().take(copy.from - 1).position(|l| l.starts_with("use ")).filter(|i| *i == 0 || !lb[i - 1].trim_end().ends_with(']') && !lb[i - 1].starts_with("//"));
    match place { Some(i) => out.insert(i, line), None => out.insert((copy.from - 1).min(out.len()), line) }
    while out.last().is_some_and(|l| l.is_empty()) { out.pop(); }
    Ok((kept, out.join("\n") + "\n"))
}

// ---- Go ----
/// The imports of a file: name here, path, line; and whether the name is only guessed.
struct Import { name: String, path: String, line: usize, guessed: bool }
fn imports(text: &str) -> Vec<Import> {
    let (mut out, mut open) = (Vec::new(), false);
    for (n, l) in text.lines().enumerate() {
        let t = l.trim();
        let one = if open { if t.starts_with(')') { open = false; continue } t } else if let Some(r) = l.strip_prefix("import ") { if r.trim() == "(" { open = true; continue } r } else { continue };
        let Some((before, rest)) = one.split_once('"') else { continue };
        let Some(path) = rest.split('"').next() else { continue };
        let given = before.trim();
        let versioned = |s: &str| s.len() > 1 && s.starts_with('v') && s[1..].chars().all(|c| c.is_ascii_digit());
        let mut parts = path.rsplit('/');
        let mut last = parts.next().unwrap_or("");
        if versioned(last) { last = parts.next().unwrap_or(last) }
        let last = last.rsplit_once('.').filter(|(_, v)| versioned(v)).map_or(last, |x| x.0).trim_start_matches("go-");
        out.push(Import { name: if given.is_empty() { last.into() } else { given.into() }, path: path.into(), line: n, guessed: given.is_empty() });
    }
    out
}
fn package(text: &str) -> &str { text.lines().find_map(|l| l.strip_prefix("package ")).map_or("", |r| r.split_whitespace().next().unwrap_or("")) }
/// Names every file of a package can use without saying where they are.
fn shared(all: &All, d: &str, name: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for t in all.iter().filter(|(p, t)| p.ends_with(".go") && dir(p) == d && package(t) == name).map(|x| x.1) {
        let mut group = false;
        for l in t.lines() {
            if group { if l.starts_with(')') { group = false } else if l.starts_with('\t') && !l.starts_with("\t\t") || l.starts_with(' ') { for w in l.trim().split('=').next().unwrap_or("").split(',') { out.insert(w.split_whitespace().next().unwrap_or("").to_owned()); } } continue }
            for k in ["func ", "type ", "var ", "const "] { if let Some(r) = l.strip_prefix(k) { if r.trim() == "(" { group = true } else { for w in r.split(['(', '[', '=']).next().unwrap_or("").split(',') { out.insert(w.split_whitespace().next().unwrap_or("").to_owned()); } } } }
        }
    }
    out.remove("");
    out
}
/// The module a folder belongs to: its folder and its name.
fn module(all: &All, d: &str) -> Option<(String, String)> {
    let mut at = d;
    loop {
        if let Some(t) = all.get(&under(at, "go.mod")) { return Some((at.to_owned(), t.lines().find_map(|l| l.strip_prefix("module "))?.trim().trim_matches('"').to_owned())) }
        if at.is_empty() { return None }
        at = dir(at);
    }
}
/// The call that hands every parameter on, if each has a name; types a function
/// is told, as in `func Keys[K comparable, V any]`, are handed on first.
fn handed(head: &str, name: &str) -> Option<(String, String, bool)> {
    let r = head.strip_prefix("func ")?;
    let r = receiver(head).map_or(r, |x| x.2).strip_prefix(name)?;
    let (kinds, r) = if let Some(k) = r.strip_prefix('[') {
        let inside = super::flow::first(k, true);
        let all: Option<Vec<&str>> = { let (mut left, mut out) = (inside, Vec::new()); loop { let one = super::flow::first(left, false); left = left[one.len()..].strip_prefix(',').unwrap_or(""); let n = one.trim().split(' ').next().unwrap_or(""); out.push((!n.is_empty() && n != "_" && n.chars().all(word)).then_some(n)); if left.trim().is_empty() { break } } out.into_iter().collect() };
        (format!("[{}]", all?.join(", ")), &k[inside.len() + 1..])
    } else { (String::new(), r) };
    let r = r.strip_prefix('(')?;
    let params = super::flow::first(r, true);
    let rest = r[params.len()..].strip_prefix(')')?.trim().strip_suffix('{')?.trim();
    let (mut out, mut typed, mut left) = (Vec::new(), false, params);
    while !left.trim().is_empty() {
        let one = super::flow::first(left, false);
        left = left[one.len()..].strip_prefix(',').unwrap_or("");
        let one = one.trim();
        let (n, kind) = one.split_once(' ').unwrap_or((one, ""));
        if n.is_empty() || n == "_" || !n.chars().all(word) { return None }
        typed = !kind.is_empty();
        out.push(if kind.trim().starts_with("...") { format!("{n}...") } else { n.to_owned() });
    }
    (typed || out.is_empty()).then(|| (kinds, out.join(", "), !rest.is_empty()))
}
pub(super) fn go(all: &All, keep: &Unit, copy: &Unit) -> R<(Option<String>, String)> {
    let (a, b) = (all.get(&keep.path).ok_or("NOT_FOUND")?, all.get(&copy.path).ok_or("NOT_FOUND")?);
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    // Files only built for some systems, and files a program wrote.
    if [a, b].iter().any(|t| t.lines().any(|l| l.starts_with("//go:") || l.starts_with("// +build") || l.starts_with("// Code generated") || l.starts_with("import \"C\""))) || [&keep.path, &copy.path].iter().any(|p| ["_windows.go", "_linux.go", "_darwin.go", "_amd64.go", "_arm64.go", "_unix.go"].iter().any(|e| p.ends_with(e))) { return Err("TWIN_OWN_FILE") }
    let (keep_name, copy_name) = (bare("go", &keep.name), bare("go", &copy.name));
    let (da, db, pa, pb) = (dir(&keep.path), dir(&copy.path), package(a), package(b));
    let same = da == db && pa == pb;
    let (oa, ob) = (shared(all, da, pa), shared(all, db, pb));
    let (ia, ib) = (imports(a), imports(b));
    if ia.iter().chain(&ib).any(|i| i.name == ".") { return Err("TWIN_OTHER_MEANING") }
    let text = plain("go", &la[keep.line - 1..keep.to].join("\n"));
    let means = |i: &[Import], w: &str| i.iter().find(|i| i.name == w).map(|i| i.path.clone());
    // The real name of a package can differ from its path. If one is never
    // used by the name expected here, only the same package may be meant.
    let odd = |t: &str, i: &[Import]| { let t = plain("go", t); i.iter().filter(|i| i.name != "_" && i.guessed && !uses(&t).iter().any(|(w, _, after)| *w == i.name && after.starts_with('.'))).map(|i| i.path.clone()).collect::<BTreeSet<_>>() };
    let (sa, sb) = (odd(a, &ia), odd(b, &ib));
    if !sb.is_empty() || !sa.is_empty() { return Err("TWIN_OTHER_MEANING") }
    for (w, _, after) in uses(&text) {
        if w == keep_name { continue }
        if w == "recover" || w == "runtime" && after.starts_with('.') { return Err("TWIN_OWN_FILE") }
        if after.starts_with('.') && means(&ia, w) != means(&ib, w) { return Err("TWIN_OTHER_MEANING") }
        if !same && (oa.contains(w) || ob.contains(w)) { return Err("TWIN_OTHER_MEANING") }
    }
    let (kinds, args, gives) = handed(lb[copy.line - 1], copy_name).ok_or("TWIN_NO_WAY")?;
    let shadowed = |n: &str| args.split(", ").any(|p| p.trim_end_matches("...") == n);
    let mut out: Vec<String> = lb.iter().map(|l| l.to_string()).collect();
    let (xa, xb) = (owner("go", a, keep), owner("go", b, copy));
    let mut call = match (&xa, &xb) {
        // A method is called on the same object; it has to have a name here.
        (Some(x), Some(y)) => { if !same || x.head != y.head { return Err("TWIN_OTHER_MEANING") } if y.own.is_empty() || y.own == "_" || shadowed(&y.own) { return Err("TWIN_NO_WAY") } format!("{}.{keep_name}", y.own) }
        (Some(_), None) => return Err("TWIN_NO_WAY"),
        _ => { if same && (shadowed(keep_name) || xb.as_ref().is_some_and(|o| o.own == keep_name)) { return Err("TWIN_NO_WAY") } keep_name.to_owned() }
    };
    let mut new = None;
    if !same {
        let (Some((ma, module_name)), Some((mb, _))) = (module(all, da), module(all, db)) else { return Err("TWIN_NO_WAY") };
        if ma != mb || pa == "main" || da == db || !keep_name.starts_with(char::is_uppercase) { return Err("TWIN_NO_WAY") }
        let path_of = |d: &str| { let r = d.strip_prefix(ma.as_str()).unwrap_or(d).trim_start_matches('/'); if r.is_empty() { module_name.clone() } else { format!("{module_name}/{r}") } };
        // `internal` can only be reached from the folder it stands in.
        if let Some(i) = da.split('/').position(|p| p == "internal") { let top: Vec<&str> = da.split('/').take(i).collect(); if !db.split('/').collect::<Vec<_>>().starts_with(&top) { return Err("TWIN_NO_WAY") } }
        let (want, mine) = (path_of(da), path_of(db));
        let (mut open, mut done) = (vec![want.clone()], BTreeSet::new());
        while let Some(p) = open.pop() {
            if p == mine { return Err("TWIN_CIRCLE") }
            if done.insert(p.clone()) { for (f, t) in all.iter().filter(|(f, _)| f.ends_with(".go") && !f.ends_with("_test.go")) { if path_of(dir(f)) == p { open.extend(imports(t).into_iter().map(|i| i.path)) } } }
        }
        let known = ib.iter().find(|i| i.path == want).map(|i| i.name.clone());
        if known.as_deref() == Some("_") { return Err("TWIN_NO_WAY") }
        let by = known.clone().unwrap_or_else(|| pa.to_owned());
        if known.is_none() && (ob.contains(&by) || ib.iter().any(|i| i.name == by) || uses(b).iter().any(|(w, _, _)| *w == by)) || copy_name == by || shadowed(&by) { return Err("TWIN_NO_WAY") }
        call = format!("{by}.{keep_name}");
        if known.is_none() { new = Some(if want.ends_with(&format!("/{by}")) || want == by { format!("\"{want}\"") } else { format!("{by} \"{want}\"") }) }
    }
    out.splice(copy.line..copy.to - 1, [format!("\t{}{call}{kinds}({args})", if gives { "return " } else { "" })]);
    // Go refuses imports nobody uses any more.
    let left = plain("go", &out.join("\n"));
    let used: BTreeSet<&str> = uses(&left).into_iter().filter(|(_, _, after)| after.starts_with('.')).map(|x| x.0).collect();
    let mut gone: Vec<usize> = ib.iter().filter(|i| i.name != "_" && !used.contains(i.name.as_str())).map(|i| i.line).collect();
    if let Some(l) = new {
        match out.iter().position(|l| l.trim_end() == "import (") {
            Some(i) => { let end = (i..out.len()).find(|n| out[*n].starts_with(')')).ok_or("TWIN_NO_WAY")?; let local = |l: &str| l.contains(&format!("\"{}", module(all, da).map(|m| m.1).unwrap_or_default())); if end == i + 1 || local(&out[end - 1]) || gone.len() + 1 == end - i { out.insert(end, format!("\t{l}")) } else { out.splice(end..end, [String::new(), format!("\t{l}")]); } }
            None => { let at = ib.last().map(|i| i.line + 1); match at { Some(n) => out.insert(n, format!("import {l}")), None => { let n = out.iter().position(|l| l.starts_with("package ")).ok_or("TWIN_NO_WAY")? + 1; out.splice(n..n, [String::new(), format!("import {l}")]); } } }
        }
    }
    gone.sort_unstable();
    for n in gone.into_iter().rev() { out.remove(n); }
    if let Some(i) = out.iter().position(|l| l.trim_end() == "import (") {
        while out.get(i + 1).is_some_and(|l| l.trim().is_empty()) { out.remove(i + 1); }
        if out.get(i + 1).is_some_and(|l| l.starts_with(')')) { out.drain(i..i + 2); if out.get(i).is_some_and(|l| l.is_empty()) && i > 0 && out[i - 1].is_empty() { out.remove(i); } }
    }
    while out.last().is_some_and(|l| l.is_empty()) { out.pop(); }
    Ok((None, out.join("\n") + "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{structure, twins};
    fn all(files: &[(&str, &str)]) -> All { files.iter().map(|(p, t)| ((*p).to_owned(), (*t).to_owned())).collect() }
    fn join(all: &All, keep: &str, copy: &str) -> R<(Option<String>, String)> {
        let u = |at: &str| { let (p, n) = at.split_once(' ').unwrap(); structure::functions(p, &all[p]).into_iter().chain(methods(p, &all[p])).find(|u| u.name == n).unwrap() };
        twins::joined(all, &u(keep), &u(copy))
    }
    fn total(name: &str) -> String { format!("fn {name}(list: &[u64]) -> u64 {{\n    let mut sum = 0;\n    for n in list {{ sum += clean(*n) }}\n    sum\n}}\n") }
    const LOW: &str = "pub(crate) fn clean(n: u64) -> u64 { n.min(100) }\n";
    #[test]
    fn copies_in_rust_are_joined_where_one_module_can_reach_the_other() {
        let a = format!("use crate::low::clean;\n\n/// Adds.\n{}", total("total"));
        let b = format!("use super::low::clean;\nuse std::fmt::Write;\n\n/// Same again.\n{}\npub fn show(out: &mut String) {{ let _ = write!(out, \"{{}}\", sum_up(&[clean(1)])); }}\n", total("sum_up"));
        let files = |main: &str, a: &str, b: &str| all(&[("src/main.rs", main), ("src/low.rs", LOW), ("src/a.rs", a), ("src/b.rs", b)]);
        let main = "mod a;\nmod b;\nmod low;\nfn main() {}\n";
        let (kept, new) = join(&files(main, &a, &b), "src/a.rs total", "src/b.rs sum_up").unwrap();
        assert_eq!(kept.unwrap(), a.replace("fn total", "pub(crate) fn total"));
        assert_eq!(new, "use crate::a::total as sum_up;\nuse super::low::clean;\nuse std::fmt::Write;\n\npub fn show(out: &mut String) { let _ = write!(out, \"{}\", sum_up(&[clean(1)])); }\n");
        // A name others can use stays one, and needs the kept one to be as open.
        let (kept, new) = join(&files(main, &a, &b.replace("fn sum_up", "pub fn sum_up")), "src/a.rs total", "src/b.rs sum_up").unwrap();
        assert!(kept.unwrap().contains("\npub fn total") && new.starts_with("pub use crate::a::total as sum_up;\n"));
        for (main, a, b, why) in [
            (main, a.clone(), b.replace("use super::low::clean;", "fn clean(n: u64) -> u64 { n }"), "TWIN_OTHER_MEANING"),
            (main, a.clone(), b.replace("use super::low::clean;", "use super::low::*;"), "TWIN_OTHER_MEANING"),
            (main, a.replace("fn total", "#[inline]\nfn total"), b.clone(), "TWIN_OWN_FILE"),
            (main, a.replace("let mut sum = 0;", "static N: u8 = 0;"), b.replace("let mut sum = 0;", "static N: u8 = 0;"), "TWIN_OWN_FILE"),
            (main, a.replace("clean(*n)", "LIMIT"), b.replace("clean(*n)", "LIMIT"), "TWIN_OTHER_MEANING"),
            // Only built sometimes, or not part of the program at all.
            ("#[cfg(windows)]\nmod a;\nmod b;\nmod low;\nfn main() {}\n", a.clone(), b.clone(), "TWIN_NO_WAY"),
            ("mod b;\nmod low;\nfn main() {}\n", a.clone(), b.clone(), "TWIN_NO_WAY"),
        ] { assert_eq!(join(&files(main, &a, &b), "src/a.rs total", "src/b.rs sum_up"), Err(why), "{main}{a}{b}") }
        // A module inside another one is closed to its neighbours unless it says otherwise.
        let deep = |seen: &str| all(&[("src/lib.rs", "mod low;\nmod shop;\nmod b;\n"), ("src/low.rs", LOW), ("src/shop/mod.rs", &format!("{seen}mod a;\n")), ("src/shop/a.rs", &a), ("src/b.rs", &b)]);
        assert_eq!(join(&deep(""), "src/shop/a.rs total", "src/b.rs sum_up"), Err("TWIN_NO_WAY"));
        assert!(join(&deep("pub(crate) "), "src/shop/a.rs total", "src/b.rs sum_up").unwrap().1.contains("use crate::shop::a::total as sum_up;"));
        assert!(join(&deep(""), "src/b.rs sum_up", "src/shop/a.rs total").unwrap().1.contains("use crate::b::sum_up as total;"));
        // Two programs of one project are two crates.
        let two = all(&[("src/main.rs", "mod low;\nmod a;\nfn main() {}\n"), ("src/lib.rs", "mod b;\n"), ("src/low.rs", LOW), ("src/a.rs", &a), ("src/b.rs", &b)]);
        assert_eq!(join(&two, "src/a.rs total", "src/b.rs sum_up"), Err("TWIN_NO_WAY"));
    }
    #[test]
    fn names_taken_in_by_a_nested_use_are_written_out() {
        let mut out = vec![];
        unfold("", "super::{files, store::{self, R as Res}, text::*}", &mut out);
        assert_eq!(out, [("files", "super::files"), ("store", "super::store"), ("Res", "super::store::R"), ("*", "super::text::*")].map(|(a, b)| (a.to_owned(), b.to_owned())));
        let path = [Step { name: "a".into(), seen: String::new() }, Step { name: "b".into(), seen: String::new() }];
        let (names, globs) = meanings("use super::{x, y::Z};\nuse self::k::m;\nmod k;\nuse k::n;\nuse std::fmt::*;\n", &path);
        assert_eq!((&*names["x"], &*names["Z"], &*names["m"], &*names["n"], globs.len()), ("crate::a::x", "crate::a::y::Z", "crate::a::b::k::m", "crate::a::b::k::n", 1));
    }
    fn keys(name: &str) -> String { format!("func {name}(m map[string]int, more ...string) []string {{\n\tout := append([]string{{}}, more...)\n\tfor k := range m {{\n\t\tout = append(out, strings.ToLower(k))\n\t}}\n\tsort.Strings(out)\n\treturn out\n}}\n") }
    #[test]
    fn copies_in_go_call_the_kept_one_and_leave_no_unused_import() {
        let file = |p: &str, more: &str, body: &str| format!("package {p}\n\nimport (\n{more}\t\"sort\"\n\t\"strings\"\n)\n\n{body}");
        // In one package a call is enough.
        let near = all(&[("go.mod", "module example.com/shop\n\ngo 1.21\n"), ("a.go", &file("main", "", &keys("sortedKeys"))), ("b.go", &file("main", "\t\"fmt\"\n", &format!("// Again.\n{}\nfunc show() {{\n\tfmt.Println(names(nil))\n}}\n", keys("names"))))]);
        assert_eq!(join(&near, "a.go sortedKeys", "b.go names"), Ok((None, "package main\n\nimport (\n\t\"fmt\"\n)\n\n// Again.\nfunc names(m map[string]int, more ...string) []string {\n\treturn sortedKeys(m, more...)\n}\n\nfunc show() {\n\tfmt.Println(names(nil))\n}\n".into())));
        // In another package it has to be open to others, and to be imported.
        let far = |name: &str, util: &str, b: &str| all(&[("go.mod", "module example.com/shop\n"), ("util/keys.go", &format!("{}{util}", file("util", "", &keys(name)))), ("web/b.go", b)]);
        let b = file("web", "", &keys("names"));
        assert_eq!(join(&far("SortedKeys", "", &b), "util/keys.go SortedKeys", "web/b.go names").unwrap().1, "package web\n\nimport (\n\t\"example.com/shop/util\"\n)\n\nfunc names(m map[string]int, more ...string) []string {\n\treturn util.SortedKeys(m, more...)\n}\n");
        assert_eq!(join(&far("sortedKeys", "", &b), "util/keys.go sortedKeys", "web/b.go names"), Err("TWIN_NO_WAY"));
        assert_eq!(join(&far("SortedKeys", "\nfunc k() {}\n", &b), "util/keys.go SortedKeys", "web/b.go names"), Err("TWIN_OTHER_MEANING"), "`k` is a function there");
        let mut round = far("SortedKeys", "", &b);
        round.insert("util/more.go".into(), "package util\n\nimport \"example.com/shop/web\"\n\nvar X = web.Y\n".into());
        assert_eq!(join(&round, "util/keys.go SortedKeys", "web/b.go names"), Err("TWIN_CIRCLE"));
        for (from, to, why) in [("\t\"sort\"\n", "\tsort \"example.com/other\"\n", "TWIN_OTHER_MEANING"), ("package web", "//go:build linux\n\npackage web", "TWIN_OWN_FILE")] { assert_eq!(join(&far("SortedKeys", "", &b.replace(from, to)), "util/keys.go SortedKeys", "web/b.go names"), Err(why)) }
        assert_eq!(handed("func f(a, b int, c func(x int) int) (n int, err error) {", "f"), Some((String::new(), "a, b, c".into(), true)));
        assert_eq!((handed("func f() {", "f"), handed("func f(int, string) {", "f"), handed("func f(_ int) {", "f")), (Some((String::new(), String::new(), false)), None, None));
        assert_eq!(handed("func f[K comparable, V interface{ A(); B() }](a map[K]V) {", "f"), Some(("[K, V]".into(), "a".into(), false)));
    }
    fn sum(head: &str, items: &str) -> String { format!("    {head} {{\n        let mut sum = add;\n        for n in {items} {{ sum += *n }}\n        sum\n    }}\n") }
    fn cart() -> String { format!("use std::fmt::Debug;\n\npub(crate) struct Cart {{ pub(crate) items: Vec<u64> }}\nimpl Cart {{\n{}\n{}\n{}}}\n", sum("pub fn total(&self, add: u64) -> u64", "&self.items"), sum("fn count(&self, mut add: u64) -> u64", "&self.items").replace("mut add", "add"), sum("fn of<T: AsRef<[u64]> + Debug>(add: u64, list: T) -> u64", "list.as_ref()")) }
    #[test]
    fn copies_of_methods_hand_their_work_to_the_other_one() {
        let shop = "use std::fmt::Debug;\n\npub struct Shop;\nimpl Shop {\n".to_owned() + &sum("pub fn all<T: AsRef<[u64]> + Debug>(add: u64, list: T) -> u64", "list.as_ref()") + "}\n";
        let more = "use super::cart::Cart;\n\nimpl Cart {\n".to_owned() + &sum("pub fn again(&self, add: u64) -> u64", "&self.items") + "}\nstruct Other { items: Vec<u64> }\nimpl Other {\n" + &sum("fn total(&self, add: u64) -> u64", "&self.items") + "}\nimpl Clone for Other {\n    fn clone(&self) -> Self {\n        Other {\n            items: self.items.clone(),\n        }\n    }\n}\n";
        let files = all(&[("src/main.rs", "mod cart;\nmod shop;\nmod more;\nfn main() {}\n"), ("src/cart.rs", &cart()), ("src/shop.rs", &shop), ("src/more.rs", &more)]);
        assert_eq!(methods("src/more.rs", &files["src/more.rs"]).iter().map(|u| (u.name.as_str(), u.line, u.to)).collect::<Vec<_>>(), [("Cart::again", 4, 8), ("Other::total", 12, 16)]);
        // Two methods of one type in one file.
        let (kept, new) = join(&files, "src/cart.rs Cart::total", "src/cart.rs Cart::count").unwrap();
        assert!(kept.is_none() && new == cart().replacen(&sum("fn count(&self, add: u64) -> u64", "&self.items"), "    fn count(&self, add: u64) -> u64 {\n        self.total(add)\n    }\n", 1), "{new}");
        // One type, two files; and one that needs no object, for another type.
        let (kept, new) = join(&files, "src/cart.rs Cart::total", "src/more.rs Cart::again").unwrap();
        assert!(kept.is_none() && new.contains("    pub fn again(&self, add: u64) -> u64 {\n        self.total(add)\n    }\n"), "{new}");
        let (kept, new) = join(&files, "src/cart.rs Cart::of", "src/shop.rs Shop::all").unwrap();
        assert!(kept.unwrap().contains("    pub(crate) fn of<T") && new.contains("{\n        crate::cart::Cart::of(add, list)\n    }"), "{new}");
        // Another type of the same shape keeps its own method.
        assert_eq!(join(&files, "src/cart.rs Cart::total", "src/more.rs Other::total"), Err("TWIN_OTHER_MEANING"));
        let closed = |from: &str, to: &str| { let mut f = files.clone(); f.insert("src/cart.rs".into(), cart().replace(from, to)); join(&f, "src/cart.rs Cart::of", "src/shop.rs Shop::all") };
        for (from, to, why) in [("pub(crate) struct Cart", "struct Cart", "TWIN_NO_WAY"), ("impl Cart {", "impl<'a> Cart {", "TWIN_NO_WAY"), ("    fn of<", "    #[inline]\n    fn of<", "TWIN_OWN_FILE"), ("use std::fmt::Debug", "use other::Debug", "TWIN_OTHER_MEANING")] { assert_eq!(closed(from, to), Err(why), "{from}") }
        for (head, want) in [("fn f(&mut self, mut a: Vec<(u8, u8)>, b: fn(u8) -> u8) -> u8 {", Some((vec!["a", "b"], true, "fn f(&mut self, a: Vec<(u8, u8)>, b: fn(u8) -> u8) -> u8 {"))), ("fn f((a, b): (u8, u8)) {", None), ("fn f<T: Default>() -> T {", None), ("fn f<const N: usize>(a: [u8; N]) {", Some((vec!["a"], false, "fn f<const N: usize>(a: [u8; N]) {"))), ("fn f(", None)] { assert_eq!(given(head, "f"), want.map(|(a, o, h)| (a.into_iter().map(str::to_owned).collect::<Vec<_>>(), o, h.to_owned())), "{head}") }
        // Go: the same object, a function with types, and a method that does not use its object.
        let body = |head: &str, list: &str| format!("{head} {{\n\tsum := add\n\tfor _, n := range {list} {{\n\t\tsum += n\n\t}}\n\treturn sum\n}}\n");
        let go = all(&[("go.mod", "module example.com/shop\n"), ("a.go", &format!("package main\n\ntype Cart struct{{ items []int }}\ntype Bag struct{{ items []int }}\n\n{}\n{}", body("func (c *Cart) Total(add int) int", "c.items"), body("func Sum[K comparable, V ~int](add V, m map[K]V) V", "m"))),
            ("b.go", &format!("package main\n\n{}\n{}\n{}\n{}", body("func (c *Cart) Count(add int) int", "c.items"), body("func (c *Bag) Total(add int) int", "c.items"), body("func add[K comparable, V ~int](add V, m map[K]V) V", "m").replace("func add", "func plus"), body("func (c Bag) Of(add int, l []int) int", "l")))]);
        assert!(join(&go, "a.go Cart.Total", "b.go Cart.Count").unwrap().1.contains("func (c *Cart) Count(add int) int {\n\treturn c.Total(add)\n}\n"));
        assert!(join(&go, "a.go Sum", "b.go plus").unwrap().1.contains("{\n\treturn Sum[K, V](add, m)\n}\n"));
        assert_eq!(join(&go, "a.go Cart.Total", "b.go Bag.Total"), Err("TWIN_OTHER_MEANING"));
        let key = |n: &str| { let u = methods("b.go", &go["b.go"]).into_iter().find(|u| u.name == n).unwrap(); let t = structure::cut(&go["b.go"], &u); alike("go", &go, "b.go", &t, &owner("go", &go["b.go"], &u).unwrap()) };
        assert!(key("Bag.Of").starts_with("func Of(add int") && key("Bag.Total").starts_with(" main *Bag\nfunc (c *Bag)"));
    }
    /// The real compilers accept what was joined. Run by hand.
    #[test]
    #[ignore = "needs cargo and go"]
    fn real_compilers_accept_joined_copies() {
        let dir = std::env::temp_dir().join(format!("dakzo-joined-{}", uuid::Uuid::new_v4()));
        let put = |at: &std::path::Path, all: &All| for (p, t) in all { let f = at.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap() };
        let run = |at: &std::path::Path, cmd: &str, args: &[&str]| { let o = std::process::Command::new(cmd).args(args).current_dir(at).env("GOFLAGS", "-mod=mod").env("CARGO_TARGET_DIR", at.join("target")).output().unwrap(); assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).into_owned() };
        for open in ["", "pub ", "pub(crate) ", "pub(super) "] {
            let at = dir.join(format!("rust{}", open.len()));
            let mut files = all(&[("Cargo.toml", "[package]\nname = \"joined\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"), ("src/main.rs", "mod low;\nmod shop;\nmod b;\nfn main() { println!(\"{} {}\", b::show(), shop::a::first()) }\n"), ("src/low.rs", LOW), ("src/shop/mod.rs", "pub(super) mod a;\n"),
                ("src/shop/a.rs", &format!("use crate::low::clean;\n\npub fn first() -> u64 {{ total(&[1, 2]) }}\n\n{}", total("total"))), ("src/b.rs", &format!("use super::low::clean;\n\npub fn show() -> u64 {{ sum_up(&[clean(500), 7]) }}\n\n{open}{}", total("sum_up")))]);
            put(&at, &files);
            let before = run(&at, "cargo", &["run", "-q", "--offline"]);
            let (kept, new) = join(&files, "src/shop/a.rs total", "src/b.rs sum_up").unwrap();
            if let Some(k) = kept { files.insert("src/shop/a.rs".into(), k); }
            files.insert("src/b.rs".into(), new);
            put(&at, &files);
            assert_eq!((run(&at, "cargo", &["run", "-q", "--offline"]), before.as_str()), (before.clone(), "107 3\n"));
        }
        // Methods: in one file, in two, and for another type.
        let at = dir.join("methods");
        let mut files = all(&[("Cargo.toml", "[package]\nname = \"joined\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"), ("src/main.rs", "mod cart;\nmod shop;\nfn main() { let c = cart::Cart { items: vec![1, 2] }; println!(\"{} {} {}\", c.show(), c.again(1), shop::Shop::all(3, [4u64])) }\n"), ("src/cart.rs", &cart().replacen("impl Cart {\n", "impl Cart {\n    pub fn show(&self) -> u64 { self.total(1) + self.count(2) + Self::of(1, [1u64]) }\n\n", 1)),
            ("src/shop.rs", &format!("use crate::cart::Cart;\nuse std::fmt::Debug;\n\npub struct Shop;\nimpl Shop {{\n{}}}\nimpl Cart {{\n{}}}\n", sum("pub fn all<T: AsRef<[u64]> + Debug>(add: u64, list: T) -> u64", "list.as_ref()"), sum("pub fn again(&self, add: u64) -> u64", "&self.items")))]);
        put(&at, &files);
        let before = run(&at, "cargo", &["run", "-q", "--offline"]);
        for (keep, copy) in [("src/cart.rs Cart::total", "src/cart.rs Cart::count"), ("src/cart.rs Cart::total", "src/shop.rs Cart::again"), ("src/cart.rs Cart::of", "src/shop.rs Shop::all")] {
            let (kept, new) = join(&files, keep, copy).unwrap();
            if let Some(k) = kept { files.insert(keep.split(' ').next().unwrap().into(), k); }
            files.insert(copy.split(' ').next().unwrap().into(), new);
        }
        put(&at, &files);
        assert_eq!((run(&at, "cargo", &["run", "-q", "--offline"]), before.as_str()), (before.clone(), "11 4 7\n"));
        let at = dir.join("gomethods");
        let body = |head: &str, list: &str| format!("{head} {{\n\tsum := add\n\tfor _, n := range {list} {{\n\t\tsum += n\n\t}}\n\treturn sum\n}}\n");
        let mut files = all(&[("go.mod", "module example.com/shop\n\ngo 1.21\n"), ("a.go", &format!("package main\n\nimport \"fmt\"\n\ntype Cart struct{{ items []int }}\n\n{}\n{}\nfunc main() {{\n\tc := &Cart{{[]int{{1, 2}}}}\n\tm := map[string]int{{\"a\": 4}}\n\tfmt.Println(c.Total(1), c.Count(2), Sum(1, m), plus(2, m), c.Of(3, m))\n}}\n", body("func (c *Cart) Total(add int) int", "c.items"), body("func Sum[K comparable, V ~int](add V, m map[K]V) V", "m"))),
            ("b.go", &format!("package main\n\n{}\n{}\n{}\n{}", body("func (c *Cart) Count(add int) int", "c.items"), body("func plus[K comparable, V ~int](add V, m map[K]V) V", "m"), body("func (c Cart) Of(add int, m map[string]int) int", "m"), body("func fromMap(add int, m map[string]int) int", "m")))]);
        put(&at, &files);
        let before = run(&at, "go", &["run", "."]);
        for (keep, copy) in [("a.go Cart.Total", "b.go Cart.Count"), ("a.go Sum", "b.go plus"), ("b.go fromMap", "b.go Cart.Of")] { let new = join(&files, keep, copy).unwrap().1; files.insert("b.go".into(), new); }
        assert!(files["b.go"].contains("return fromMap(add, m)"));
        put(&at, &files);
        assert_eq!((run(&at, "go", &["run", "."]), before.as_str()), (before.clone(), "4 5 5 6 7\n"));
        assert_eq!(run(&at, "gofmt", &["-l", "."]), "");
        run(&at, "go", &["vet", "./..."]);
        let at = dir.join("go");
        let mut files = all(&[("go.mod", "module example.com/shop\n\ngo 1.21\n"), ("util/keys.go", &format!("package util\n\nimport (\n\t\"sort\"\n\t\"strings\"\n)\n\n{}", keys("SortedKeys"))), ("web/b.go", &format!("package web\n\nimport (\n\t\"fmt\"\n\t\"sort\"\n\t\"strings\"\n)\n\n{}\nfunc Show() string {{\n\treturn fmt.Sprint(names(map[string]int{{\"B\": 1, \"A\": 2}}, \"c\"))\n}}\n", keys("names"))), ("web/c.go", &format!("package web\n\nimport (\n\t\"sort\"\n\t\"strings\"\n)\n\n{}\nvar C = others(nil)\n", keys("others"))), ("main.go", "package main\n\nimport (\n\t\"fmt\"\n\n\t\"example.com/shop/util\"\n\t\"example.com/shop/web\"\n)\n\nfunc main() {\n\tfmt.Println(web.Show(), util.SortedKeys(nil))\n}\n")]);
        put(&at, &files);
        let before = run(&at, "go", &["run", "."]);
        for copy in ["web/b.go names", "web/c.go others"] { let new = join(&files, "util/keys.go SortedKeys", copy).unwrap().1; files.insert(copy.split(' ').next().unwrap().into(), new); }
        put(&at, &files);
        assert_eq!((run(&at, "go", &["run", "."]), before.as_str()), (before.clone(), "[a b c] []\n"));
        assert_eq!(run(&at, "gofmt", &["-l", "."]), "", "written the way Go writes it");
        run(&at, "go", &["vet", "./..."]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
