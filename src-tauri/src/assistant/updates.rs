//! Updates one npm package at a time: works out the new lock file itself, so no
//! package code runs, checks that everything still fits together, refuses
//! packages that run scripts when installed or have known vulnerabilities, and
//! hands the exact change to the owner.
use super::{checks::Fetch, files, proposals, store::R, work, Assistant};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) type Version = (u64, u64, u64, String);
pub(super) fn version(text: &str) -> Option<Version> {
    let t = text.trim().trim_start_matches(['v', '=']).split('+').next()?;
    let (core, pre) = t.split_once('-').map_or((t, ""), |(a, b)| (a, b));
    let mut p = core.split('.').map(|n| n.parse::<u64>().ok());
    let v = (p.next()??, p.next()??, p.next()??, pre.to_owned());
    p.next().is_none().then_some(v)
}
/// Order of versions; a pre-release comes before its release.
pub(super) fn order(a: &Version, b: &Version) -> std::cmp::Ordering { (a.0, a.1, a.2, a.3.is_empty(), &a.3).cmp(&(b.0, b.1, b.2, b.3.is_empty(), &b.3)) }
/// npm's ranges: `^1.2`, `~1.2.3`, `1.x`, `>=1 <3`, `1 - 2`, `a || b`.
/// Anything else (addresses, tags) is not understood and gives `None`.
pub(super) fn satisfies(range: &str, v: &Version) -> Option<bool> {
    let mut any = false;
    for part in range.split("||") {
        let part = part.trim().replace(" - ", " ~TO~ ");
        let mut words: Vec<String> = Vec::new();
        for w in part.split_whitespace() { if words.last().is_some_and(|l| l.chars().all(|c| "<>=^~".contains(c))) { let l = words.pop()?; words.push(l + w) } else { words.push(w.into()) } }
        let (mut all, mut pre_ok) = (true, v.3.is_empty());
        let mut i = 0;
        while i < words.len() {
            let mut rules: Vec<(&str, Version)> = Vec::new();
            let part = |w: &str| -> Option<(Vec<u64>, String)> {
                let t = w.trim_start_matches(['v', '=']);
                if ["", "*", "x", "X", "latest"].contains(&t) { return if t == "latest" { None } else { Some((vec![], String::new())) } }
                let t = t.split('+').next()?;
                let (core, pre) = t.split_once('-').map_or((t, ""), |(a, b)| (a, b));
                let mut n = Vec::new();
                for x in core.split('.') { if ["x", "X", "*"].contains(&x) { break } n.push(x.parse().ok()?) }
                (n.len() <= 3).then_some((n, pre.to_owned()))
            };
            let full = |n: &[u64], pre: &str| (n.first().copied().unwrap_or(0), n.get(1).copied().unwrap_or(0), n.get(2).copied().unwrap_or(0), pre.to_owned());
            // The first version above everything the written part stands for.
            let above = |n: &[u64]| match n { [] => (u64::MAX, 0, 0, String::new()), [a] => (a + 1, 0, 0, "0".into()), [a, b] => (*a, b + 1, 0, "0".into()), [a, b, c, ..] => (*a, *b, c + 1, "0".into()) };
            let w = &words[i];
            if words.get(i + 1).is_some_and(|x| x == "~TO~") {
                let (a, b) = (part(w)?, part(words.get(i + 2)?)?);
                rules.push((">=", full(&a.0, &a.1)));
                if b.0.len() == 3 { rules.push(("<=", full(&b.0, &b.1))) } else { rules.push(("<", above(&b.0))) }
                i += 2;
            } else {
                let op: String = w.chars().take_while(|c| "<>=^~".contains(*c)).collect();
                let (n, pre) = part(&w[op.len()..])?;
                let low = full(&n, &pre);
                match op.as_str() {
                    ">" => if n.len() == 3 { rules.push((">", low)) } else { rules.push((">=", { let mut a = above(&n); a.3.clear(); a })) },
                    ">=" => rules.push((">=", low)),
                    "<" => rules.push(("<", low)),
                    "<=" => if n.len() == 3 { rules.push(("<=", low)) } else { rules.push(("<", above(&n))) },
                    "" | "=" => { rules.push((">=", low.clone())); if n.len() == 3 { rules.push(("<=", low)) } else { rules.push(("<", above(&n))) } }
                    "~" => { rules.push((">=", low)); rules.push(("<", above(&n[..n.len().min(2)]))) }
                    "^" => { rules.push((">=", low)); let zeros = n.iter().take_while(|x| **x == 0).count(); let keep = if zeros >= n.len() { n.len() } else { zeros + 1 }; rules.push(("<", above(&n[..keep.min(n.len())]))) }
                    _ => return None,
                }
            }
            for (op, r) in rules {
                let o = order(v, &r);
                all &= match op { ">" => o.is_gt(), ">=" => o.is_ge(), "<" => o.is_lt(), _ => o.is_le() };
                // A pre-release only counts where the range itself names one of the same version.
                pre_ok |= !r.3.is_empty() && r.3 != "0" && (r.0, r.1, r.2) == (v.0, v.1, v.2);
            }
            i += 1;
        }
        any |= all && pre_ok;
    }
    Some(any)
}

/// The text of a lock file as separate entries, so that untouched ones keep
/// every byte.
struct Lock { crlf: bool, head: String, entries: BTreeMap<String, (usize, String)>, tail: String, order: Vec<String> }
impl Lock {
    fn read(text: &str) -> R<Self> {
        const BAD: &str = "UPDATE_LOCK_FORMAT";
        let v: Value = serde_json::from_str(text).map_err(|_| BAD)?;
        if v["lockfileVersion"] != 3 || !v["packages"].is_object() { return Err(BAD) }
        // Git for Windows writes Windows line ends by default; they come back at the end.
        let (whole, crlf) = (text, text.contains("\r\n"));
        let text = &whole.replace("\r\n", "\n");
        let start = text.find("\n  \"packages\": {\n").ok_or(BAD)? + "\n  \"packages\": {\n".len();
        let (mut entries, mut order, mut at) = (BTreeMap::new(), Vec::new(), start);
        loop {
            let rest = &text[at..];
            if rest.starts_with("  }") { break }
            // npm writes each entry as `    "key": {` … `    }`.
            let open = rest.find("\": {").ok_or(BAD)?;
            let key: String = serde_json::from_str(&format!("{}\"", rest[..open].trim_start())).map_err(|_| BAD)?;
            let end = if rest[open..].starts_with("\": {}") { open + 5 } else { rest.find("\n    }").ok_or(BAD)? + 6 };
            entries.insert(key.clone(), (order.len(), rest[..end].to_owned()));
            order.push(key);
            at += end;
            let next = &text[at..];
            if next.starts_with(",\n") { at += 2 } else if next.starts_with('\n') { at += 1 } else { return Err(BAD) }
        }
        let lock = Self { crlf, head: text[..start].into(), entries, tail: text[at..].into(), order };
        if lock.text() == whole { Ok(lock) } else { Err(BAD) }
    }
    fn text(&self) -> String {
        // Known entries keep their place; new ones go where npm's sorting puts them.
        let mut keys = self.order.clone();
        keys.retain(|k| self.entries.contains_key(k));
        for k in self.entries.keys().filter(|k| !self.order.contains(k)) { let at = keys.iter().position(|o| o.as_str() > k.as_str()).unwrap_or(keys.len()); keys.insert(at, k.clone()) }
        let text = format!("{}{}\n{}", self.head, keys.iter().map(|k| self.entries[k].1.as_str()).collect::<Vec<_>>().join(",\n"), self.tail);
        if self.crlf { text.replace('\n', "\r\n") } else { text }
    }
    fn get(&self, key: &str) -> Value { self.entries.get(key).and_then(|(_, t)| serde_json::from_str::<Value>(&format!("{{{}}}", t)).ok()).map(|v| v[key].clone()).unwrap_or_default() }
}
fn at_top(name: &str) -> String { format!("node_modules/{name}") }
/// Where a package at `from` finds `name`, as Node.js looks it up.
fn place(lock: &Lock, from: &str, name: &str) -> Option<String> {
    let mut base = from.to_owned();
    loop {
        let key = if base.is_empty() { at_top(name) } else { format!("{base}/{}", at_top(name)) };
        if lock.entries.contains_key(&key) { return Some(key) }
        if base.is_empty() { return None }
        base = base.rfind("/node_modules/").map_or(String::new(), |i| base[..i].to_owned());
    }
}
/// What npm notes about a package: only for development, optional, one of both, only wanted by others beside them.
const MARKS: [&str; 4] = ["dev", "optional", "devOptional", "peer"];
/// Worked out from every way that leads to a package. Packages no way leads to are not in it.
fn marks(lock: &Lock) -> BTreeMap<String, [bool; 4]> {
    let mut ways: BTreeMap<String, Vec<(String, bool, bool, bool)>> = BTreeMap::new();
    for key in lock.entries.keys() {
        let e = lock.get(key);
        let mut out = Vec::new();
        if e["link"] == true { if let Some(to) = e["resolved"].as_str() { out.push((to.to_owned(), false, false, false)) } }
        for (kind, dev, optional, peer) in [("dependencies", false, false, false), ("optionalDependencies", false, true, false), ("devDependencies", true, false, false), ("peerDependencies", false, false, true)] {
            if dev && key.contains("node_modules/") { continue }
            for (n, _) in pairs(&e[kind]) {
                if kind == "dependencies" && !e["optionalDependencies"][&n].is_null() { continue }
                if let Some(to) = place(lock, key, &n) { out.push((to, dev, optional || peer && e["peerDependenciesMeta"][&n]["optional"] == true, peer)) }
            }
        }
        ways.insert(key.clone(), out);
    }
    let reach = |allowed: &dyn Fn(&(String, bool, bool, bool)) -> bool| {
        let (mut seen, mut walk) = (BTreeSet::from([String::new()]), vec![String::new()]);
        while let Some(k) = walk.pop() { for w in ways.get(&k).into_iter().flatten().filter(|w| allowed(w)) { if seen.insert(w.0.clone()) { walk.push(w.0.clone()) } } }
        seen
    };
    let (all, no_dev, no_optional, neither, no_peer) = (reach(&|_| true), reach(&|w| !w.1), reach(&|w| !w.2), reach(&|w| !w.1 && !w.2), reach(&|w| !w.3));
    all.into_iter().filter(|k| k.contains("node_modules/")).map(|k| { let (d, o) = (!no_dev.contains(&k), !no_optional.contains(&k)); let m = [d, o, !d && !o && !neither.contains(&k), !no_peer.contains(&k)]; (k, m) }).collect()
}
/// The entry with exactly these marks, each where npm writes it; everything else stays as it is.
fn marked(entry: &str, marks: [bool; 4]) -> String {
    let lines: Vec<&str> = entry.lines().collect();
    if lines.len() < 3 { return entry.into() }
    let mut parts: Vec<String> = Vec::new();
    for l in &lines[1..lines.len() - 1] { if l.starts_with("      \"") || parts.is_empty() { parts.push((*l).into()) } else if let Some(p) = parts.last_mut() { p.push('\n'); p.push_str(l) } }
    let name = |p: &str| p.trim_start().split('"').nth(1).unwrap_or("").to_owned();
    let mut parts: Vec<String> = parts.into_iter().map(|p| p.strip_suffix(',').map(str::to_owned).unwrap_or(p)).filter(|p| !MARKS.contains(&name(p).as_str())).collect();
    for (mark, on) in MARKS.iter().zip(marks) {
        if !on { continue }
        let at = parts.iter().position(|p| { let n = name(p); !["name", "version", "resolved", "integrity"].contains(&n.as_str()) && (n.as_str() > *mark || p.ends_with(['}', ']'])) }).unwrap_or(parts.len());
        parts.insert(at, format!("      \"{mark}\": true"));
    }
    format!("{}\n{}\n{}", lines[0], parts.join(",\n"), lines[lines.len() - 1])
}
fn pairs(v: &Value) -> Vec<(String, String)> { v.as_object().into_iter().flatten().map(|(k, w)| (k.clone(), w.as_str().unwrap_or("").to_owned())).collect() }

pub(super) struct Plan { pub to: String, pub lock: String, pub changed: Vec<Value>, pub notes: Vec<Value> }
/// A lock file that already names a package, so that `plan` can fill it in.
pub(super) fn with(text: &str, name: &str, to: &str, dev: bool, root: &dyn Fn(&str) -> R<String>) -> R<String> {
    let mut lock = Lock::read(text)?;
    let old = lock.entries.get("").map(|e| e.1.clone()).ok_or("UPDATE_LOCK_FORMAT")?;
    if let Some(e) = lock.entries.get_mut("") { e.1 = root(&old)? }
    // Something else may already bring it along; then it is only named as well.
    if lock.entries.contains_key(&at_top(name)) { return Ok(lock.text()) }
    let mark = if dev { ",\n      \"dev\": true" } else { "" };
    lock.entries.insert(at_top(name), (0, format!("    {}: {{\n      \"version\": {},\n      \"resolved\": \"https://registry.npmjs.org/\"{mark}\n    }}", json!(at_top(name)), json!(to))));
    Ok(lock.text())
}
/// Asks the registry for one package. Only its name leaves this computer.
pub(super) fn ask(name: &str, fetch: Fetch, known: &mut BTreeMap<String, Value>) -> R<Value> {
    if let Some(v) = known.get(name) { return Ok(v.clone()) }
    let plain = name.strip_prefix('@').unwrap_or(name);
    if name.len() > 214 || plain.is_empty() || !plain.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)) || name.contains("..") || plain.matches('/').count() > usize::from(name.starts_with('@')) { return Err("UPDATE_NOT_PUBLIC") }
    let (status, answer) = fetch(&format!("https://registry.npmjs.org/{}", name.replace('/', "%2F")), None)?;
    if status == 404 { return Err("UPDATE_NOT_PUBLIC") }
    if status != 200 || !answer["versions"].is_object() { return Err("CHECK_SERVICE_UNREACHABLE") }
    known.insert(name.into(), answer.clone());
    Ok(answer)
}
pub(super) fn best(info: &Value, ranges: &[&str]) -> Option<String> { pick(info, ranges, false) }
fn pick(info: &Value, ranges: &[&str], retired: bool) -> Option<String> {
    let mut all: Vec<(Version, &String)> = info["versions"].as_object()?.iter().filter(|(_, m)| retired || m["deprecated"].is_null()).filter_map(|(k, _)| Some((version(k)?, k))).filter(|(v, _)| ranges.iter().all(|r| satisfies(r, v) == Some(true))).collect();
    all.sort_by(|a, b| order(&a.0, &b.0));
    all.pop().map(|(_, k)| k.clone())
}
/// Versions to try when neither the newest of this line nor the newest of all
/// fits: the newest of each line between them, then a few older ones of this
/// line. `all` is in order, each with its line; nothing older than now.
pub(super) fn middle(all: &[((u64, u64), String)], line: Option<(u64, u64)>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (n, (l, v)) in all.iter().enumerate().rev() { if all.get(n + 1).is_none_or(|x| x.0 != *l) { out.push(v.clone()) } }
    let own: Vec<&String> = all.iter().filter(|x| Some(x.0) == line).map(|x| &x.1).collect();
    let newest: Vec<String> = out.drain(..).skip(1).take(6).collect();
    out.extend(newest);
    for v in own.iter().rev().skip(1).take(4) { if !out.contains(v) { out.push((*v).clone()) } }
    out
}
pub(super) fn line(v: &str) -> Option<(u64, u64)> { version(v).map(|v| if v.0 == 0 { (0, v.1) } else { (v.0, 0) }) }
/// The same for a list of versions as npm and crates.io give it.
pub(super) fn between(info: &Value, now: &str) -> Vec<String> {
    let Some(old) = version(now) else { return vec![] };
    let mut all: Vec<(Version, &String)> = info["versions"].as_object().into_iter().flatten().filter(|(_, m)| m["deprecated"].is_null()).filter_map(|(k, _)| Some((version(k)?, k))).filter(|(v, _)| v.3.is_empty() && order(v, &old).is_gt()).collect();
    all.sort_by(|a, b| order(&a.0, &b.0));
    middle(&all.into_iter().filter_map(|(_, k)| Some((line(k)?, k.clone()))).collect::<Vec<_>>(), line(now))
}
/// The range for a new version in the way the owner wrote it, and the manifest with it.
pub(super) fn renewed(text: &str, manifest: &Value, name: &str, to: &str) -> R<(String, String)> {
    let was = ["dependencies", "devDependencies"].iter().find_map(|k| manifest[k][name].as_str()).ok_or("NOT_FOUND")?;
    let sign = if was.starts_with('~') { "~" } else if was.starts_with(|c: char| c.is_ascii_digit()) { "" } else { "^" };
    let range = format!("{sign}{to}");
    let quoted = |v: &str| (format!("{}: {}", json!(name), json!(v)), format!("{}:{}", json!(name), json!(v)));
    let (spaced, tight) = quoted(was);
    let (new_spaced, new_tight) = quoted(&range);
    let after = match (text.matches(&spaced).count(), text.matches(&tight).count()) { (1, 0) => text.replacen(&spaced, &new_spaced, 1), (0, 1) => text.replacen(&tight, &new_tight, 1), _ => return Err("UPDATE_NO_MANIFEST") };
    Ok((range, after))
}
/// Works out the new lock file for `name` at version `to`.
pub(super) fn plan(manifest: &Value, lock_text: &str, name: &str, to: &str, range: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Plan> {
    let mut lock = Lock::read(lock_text)?;
    let known = BTreeMap::new();
    let top = at_top(name);
    let old = lock.get(&top);
    if !old["resolved"].as_str().is_some_and(|r| r.starts_with("https://registry.npmjs.org/")) { return Err("UPDATE_NOT_PUBLIC") }
    // Everything nested below the old version belongs to it.
    let nested: Vec<String> = lock.entries.keys().filter(|k| k.starts_with(&format!("{top}/"))).cloned().collect();
    lock.entries.retain(|k, _| *k != top && !nested.contains(k));
    let root_text = lock.entries.get("").map(|e| e.1.clone()).ok_or("UPDATE_LOCK_FORMAT")?;
    let mut root = lock.get("");
    for key in ["dependencies", "devDependencies", "optionalDependencies"] { if let Some(v) = root[key].get_mut(name) { *v = range.into() } }
    let line = |v: &str| format!("\"{name}\": {}", json!(v));
    let was = ["dependencies", "devDependencies", "optionalDependencies"].iter().find_map(|k| manifest[k][name].as_str()).ok_or("NOT_FOUND")?;
    if root_text.matches(&line(was)).count() != 1 { return Err("UPDATE_LOCK_FORMAT") }
    if let Some(e) = lock.entries.get_mut("") { e.1 = root_text.replacen(&line(was), &line(range), 1) }
    finish(manifest, lock_text, lock, VecDeque::from([(top, name.to_owned(), to.to_owned())]), nested, known, to, fetch, stop)
}
/// A new lock file for a package that came along with others: the manifest
/// stays, and everyone who uses this copy must accept the new version.
pub(super) fn lift(manifest: &Value, lock_text: &str, name: &str, bad: &str, safe: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Plan> {
    let mut lock = Lock::read(lock_text)?;
    let mut known = BTreeMap::new();
    let end = at_top(name);
    let copies: Vec<String> = lock.entries.keys().filter(|k| (**k == end || k.ends_with(&format!("/{end}"))) && lock.get(k)["version"] == bad).cloned().collect();
    if copies.is_empty() { return Err("NOT_FOUND") }
    let (mut todo, mut below, mut last) = (VecDeque::new(), Vec::new(), String::new());
    for key in &copies {
        let old = lock.get(key);
        if !old["resolved"].as_str().is_some_and(|r| r.starts_with("https://registry.npmjs.org/")) || old["inBundle"] == true { return Err("UPDATE_NOT_PUBLIC") }
        let mut ranges = vec![format!(">={safe}")];
        for k in lock.entries.keys() {
            let e = lock.get(k);
            for part in ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"] { if part != "devDependencies" || k.is_empty() { if let Some(w) = e[part][name].as_str() { if place(&lock, k, name).as_ref() == Some(key) { ranges.push(w.into()) } } } }
        }
        let pick = best(&ask(name, fetch, &mut known)?, &ranges.iter().map(String::as_str).collect::<Vec<_>>()).ok_or("UPDATE_UNRESOLVED")?;
        last = pick.clone();
        todo.push_back((key.clone(), name.to_owned(), pick));
        below.extend(lock.entries.keys().filter(|k| k.starts_with(&format!("{key}/"))).cloned());
    }
    lock.entries.retain(|k, _| !below.contains(k));
    for (key, _, v) in &todo { lock.entries.insert(key.clone(), (0, format!("    {}: {{\n      \"version\": {}\n    }}", json!(key), json!(v)))); }
    finish(manifest, lock_text, lock, todo, below, known, &last, fetch, stop)
}
/// Whether any copy of a package has this version.
pub(super) fn holds(lock_text: &str, name: &str, v: &str) -> bool { serde_json::from_str::<Value>(lock_text).ok().and_then(|l| l["packages"].as_object().map(|p| p.iter().any(|(k, e)| k.rsplit("node_modules/").next() == Some(name) && e["version"] == v))).unwrap_or(false) }
/// Packages the project names itself that lead to this version of another. One
/// that gets there only through another of them is not the one to change.
pub(super) fn leads(lock_text: &str, name: &str, v: &str) -> R<Vec<String>> {
    let lock = Lock::read(lock_text)?;
    let root = lock.get("");
    let mut out = Vec::new();
    let named: Vec<(String, String)> = ["dependencies", "devDependencies", "optionalDependencies"].iter().flat_map(|k| pairs(&root[*k])).collect();
    let own: BTreeSet<String> = named.iter().filter_map(|(n, _)| place(&lock, "", n)).collect();
    for (direct, _) in named {
        let (mut seen, mut walk) = (BTreeSet::new(), place(&lock, "", &direct).into_iter().collect::<Vec<_>>());
        while let Some(k) = walk.pop() {
            if !seen.insert(k.clone()) { continue }
            let e = lock.get(&k);
            if k.rsplit("node_modules/").next() == Some(name) && e["version"] == v { out.push(direct.clone()); break }
            if seen.len() > 1 && own.contains(&k) { continue }
            for part in ["dependencies", "optionalDependencies", "peerDependencies"] { walk.extend(pairs(&e[part]).iter().filter_map(|(n, _)| place(&lock, &k, n))) }
        }
    }
    Ok(out)
}
type Todo = VecDeque<(String, String, String)>;
/// Whoever still needs the version that was shared until now gets it as its
/// own copy, as npm does.
fn stranded(before: &Lock, lock: &mut Lock) -> Option<(String, String, String)> {
    let (mut seen, mut walk) = (BTreeSet::from([String::new()]), vec![String::new()]);
    while let Some(key) = walk.pop() {
        let e = lock.get(&key);
        for part in ["dependencies", "optionalDependencies", "peerDependencies"] {
            for (n, want) in pairs(&e[part]) {
                let Some(at) = place(lock, &key, &n) else { continue };
                let fits = |l: &Lock, k: &str| version(l.get(k)["version"].as_str().unwrap_or("")).and_then(|v| satisfies(&want, &v));
                if part == "dependencies" && !key.is_empty() && fits(lock, &at) == Some(false) {
                    if let Some(old) = place(before, &key, &n).filter(|k| fits(before, k) == Some(true)) {
                        let (spot, v) = (format!("{key}/{}", at_top(&n)), before.get(&old)["version"].as_str().unwrap_or("").to_owned());
                        if spot != at { lock.entries.insert(spot.clone(), (0, format!("    {}: {{\n      \"version\": {}\n    }}", json!(spot), json!(v)))); return Some((spot, n, v)) }
                    }
                }
                if seen.insert(at.clone()) { walk.push(at) }
            }
        }
        if key.is_empty() { for (n, _) in pairs(&e["devDependencies"]) { if let Some(at) = place(lock, "", &n) { if seen.insert(at.clone()) { walk.push(at) } } } }
    }
    None
}
#[allow(clippy::too_many_arguments)]
fn finish(manifest: &Value, lock_text: &str, mut lock: Lock, mut todo: Todo, nested: Vec<String>, mut known: BTreeMap<String, Value>, goal: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Plan> {
    let (mut changed, mut notes) = (Vec::new(), Vec::new());
    // Marks that were not as npm would set them are left alone.
    let before = Lock::read(lock_text)?;
    let known_marks: BTreeSet<String> = marks(&before).into_iter().filter(|(k, m)| { let e = before.get(k); MARKS.iter().zip(m).all(|(n, on)| (e[*n] == true) == *on) }).map(|(k, _)| k).collect();
    loop {
        let Some((key, name, to)) = todo.pop_front().or_else(|| stranded(&before, &mut lock)) else { break };
        if stop() { return Err("CANCELLED") }
        if changed.len() > 150 { return Err("UPDATE_TOO_LARGE") }
        let info = ask(&name, fetch, &mut known)?;
        let m = info["versions"][&to].clone();
        let (tarball, integrity) = (m["dist"]["tarball"].as_str().unwrap_or(""), m["dist"]["integrity"].as_str().unwrap_or(""));
        if !tarball.starts_with("https://registry.npmjs.org/") || !integrity.starts_with("sha512-") { return Err("UPDATE_UNVERIFIED_FILE") }
        if m["hasInstallScript"] == true { return Err("UPDATE_INSTALL_SCRIPT") }
        // Written in the order npm uses.
        let mut e = vec![("version", json!(to)), ("resolved", json!(tarball)), ("integrity", json!(integrity))];
        for k in ["license", "bin", "cpu", "dependencies", "engines", "optionalDependencies", "os", "peerDependencies", "peerDependenciesMeta"] { if !m[k].is_null() && m[k] != json!({}) { e.push((k, m[k].clone())) } }
        let body = e.iter().map(|(k, v)| format!("      {}: {}", json!(k), serde_json::to_string_pretty(v).unwrap_or_default().replace('\n', "\n      "))).collect::<Vec<_>>().join(",\n");
        lock.entries.insert(key.clone(), (0, format!("    {}: {{\n{body}\n    }}", json!(key))));
        changed.push(json!({"name":name,"version":to}));
        if let Some(node) = manifest["engines"]["node"].as_str().and_then(|n| version(&n.trim_start_matches(['>', '=', '^', '~', ' ']).split([' ', '|']).next().unwrap_or("").split('.').chain(["0", "0"]).take(3).collect::<Vec<_>>().join("."))) {
            if let Some(want) = m["engines"]["node"].as_str() { if satisfies(want, &node) == Some(false) { notes.push(json!({"kind":"node","package":name,"wants":want})) } }
        }
        for (dep, want) in pairs(&m["dependencies"]) {
            let there = place(&lock, &key, &dep);
            let fits = there.as_ref().and_then(|k| version(lock.get(k)["version"].as_str()?)).and_then(|v| satisfies(&want, &v));
            if fits == Some(true) { continue }
            // Like npm: one its authors gave up only when nothing else fits, and that is said.
            let offer = ask(&dep, fetch, &mut known)?;
            let pick = match best(&offer, &[&want]) { Some(v) => v, None => { let v = pick(&offer, &[&want], true).ok_or("UPDATE_UNRESOLVED")?; notes.push(json!({"kind":"retired","package":format!("{dep} {v}"),"wants":name})); v } };
            // The first free place, or below the package that needs another version.
            let spot = if there.is_none() { at_top(&dep) } else { format!("{key}/{}", at_top(&dep)) };
            // Reserved at once, so that two packages do not both claim it.
            lock.entries.insert(spot.clone(), (0, format!("    {}: {{\n      \"version\": {}\n    }}", json!(spot), json!(pick))));
            todo.push_back((spot, dep, pick));
        }
    }
    // Whatever nothing needs any more goes; whatever is needed must fit.
    let (mut used, mut walk) = (BTreeSet::from([String::new()]), vec![String::new()]);
    while let Some(key) = walk.pop() {
        let e = lock.get(&key);
        let optional = |n: &str| e["peerDependenciesMeta"][n]["optional"] == true;
        let mut needs: Vec<(String, String, bool, bool)> = Vec::new();
        for (k, must, peer) in [("dependencies", true, false), ("devDependencies", key.is_empty(), false), ("optionalDependencies", false, false), ("peerDependencies", true, true)] { for (n, w) in pairs(&e[k]) { let must = must && !optional(&n); needs.push((n, w, must, peer)) } }
        for (n, want, must, peer) in needs {
            let Some(at) = place(&lock, &key, &n) else { if must && peer { notes.push(json!({"kind":"peer_missing","package":key.rsplit("node_modules/").next().unwrap_or(""),"needs":format!("{n} {want}")})) } else if must { return Err("UPDATE_UNRESOLVED") } continue };
            if let Some(false) = version(lock.get(&at)["version"].as_str().unwrap_or("")).and_then(|v| satisfies(&want, &v)) {
                if peer { notes.push(json!({"kind":"peer","package":key.rsplit("node_modules/").next().unwrap_or(""),"needs":format!("{n} {want}")})) } else if must { return Err("UPDATE_UNRESOLVED") }
            }
            if used.insert(at.clone()) { walk.push(at) }
        }
    }
    let mut gone: Vec<String> = lock.entries.keys().filter(|k| k.starts_with("node_modules/") && !used.contains(*k) && lock.get(k)["link"].is_null() && lock.get(k)["extraneous"].is_null()).cloned().collect();
    for k in &gone { lock.entries.remove(k); }
    gone.extend(nested.into_iter().filter(|k| !lock.entries.contains_key(k)));
    for k in gone { changed.push(json!({"name":k.rsplit("node_modules/").next().unwrap_or(""),"version":null})) }
    let fresh: BTreeSet<String> = changed.iter().filter_map(|c| Some(c["name"].as_str().filter(|_| c["version"].is_string())?.to_owned())).collect();
    for (k, m) in marks(&lock) {
        let new = fresh.contains(k.rsplit("node_modules/").next().unwrap_or(""));
        if new || known_marks.contains(&k) { if let Some(e) = lock.entries.get_mut(&k) { e.1 = marked(&e.1, m) } }
    }
    let text = lock.text();
    let before: Value = serde_json::from_str(lock_text).map_err(|_| "UPDATE_LOCK_FORMAT")?;
    let after: Value = serde_json::from_str(&text).map_err(|_| "UPDATE_LOCK_FORMAT")?;
    // The old and new trees must agree on everything outside the plan.
    let names: BTreeSet<&str> = changed.iter().filter_map(|c| c["name"].as_str()).collect();
    let bare = |v: &Value| { let mut v = v.clone(); if let Some(o) = v.as_object_mut() { for m in MARKS { o.remove(m); } } v };
    for (k, v) in before["packages"].as_object().into_iter().flatten() { if !k.is_empty() && !names.contains(k.rsplit("node_modules/").next().unwrap_or("")) && bare(&after["packages"][k]) != bare(v) { return Err("UPDATE_LOCK_FORMAT") } }
    Ok(Plan { to: goal.into(), lock: text, changed, notes })
}

/// Asks osv.dev about exactly the versions that would come in.
pub(super) fn known_problems(changed: &[Value], fetch: Fetch) -> R<Vec<String>> {
    let all: Vec<&Value> = changed.iter().filter(|c| c["version"].is_string()).collect();
    let (status, answer) = fetch("https://api.osv.dev/v1/querybatch", Some(&json!({"queries":all.iter().map(|c| json!({"package":{"name":c["name"],"ecosystem":c["ecosystem"].as_str().unwrap_or("npm")},"version":c["version"]})).collect::<Vec<_>>()})))?;
    let results = answer["results"].as_array().filter(|r| status == 200 && r.len() == all.len()).ok_or("CHECK_SERVICE_UNREACHABLE")?;
    Ok(all.iter().zip(results).filter(|(_, r)| r["vulns"].as_array().is_some_and(|v| !v.is_empty())).map(|(c, _)| format!("{} {}", c["name"].as_str().unwrap_or(""), c["version"].as_str().unwrap_or(""))).collect())
}

impl Assistant {
    pub(super) fn npm_files(&self, project: &str) -> R<(std::path::PathBuf, Value, String, Option<String>)> {
        let root = self.project_root(project)?;
        let manifest = files::read_text(&root, "package.json").map_err(|_| "UPDATE_NO_MANIFEST")?;
        let lock = if root.join("package-lock.json").is_file() { Some(String::from_utf8(files::read_upto(&root, "package-lock.json", proposals::LARGE)?).map_err(|_| "UPDATE_LOCK_FORMAT")?) } else { None };
        Ok((root, serde_json::from_str(&manifest).map_err(|_| "UPDATE_NO_MANIFEST")?, manifest, lock))
    }
    /// Direct packages with their installed version, the riskiest first.
    pub(super) fn updates(&self, project: &str) -> R<Value> {
        let others = self.other_updates(project)?;
        let (npm, manifest, lock) = match self.npm_files(project) { Ok((_, m, _, l)) => (true, m, l), Err("UPDATE_NO_MANIFEST") if others.is_empty() => return Ok(Value::Null), Err("UPDATE_NO_MANIFEST") => (false, Value::Null, None), Err(code) => return Err(code) };
        let locked: Value = lock.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        let saved = work::data(&*self.inner.db()?, project, "updates")?;
        let check = self.check_state(project)?;
        let risky = |n: &str, v: &str| check["findings"].as_array().into_iter().flatten().any(|f| f["kind"] == "vulnerable" && f["path"] == format!("{n} {v}"));
        let mut all = Vec::new();
        for (key, dev) in [("dependencies", false), ("devDependencies", true)] {
            for (name, wanted) in pairs(&manifest[key]) {
                let p = &locked["packages"][at_top(&name)];
                let now = p["version"].as_str().unwrap_or("");
                let found = &saved["found"][&name];
                let newer = |v: &Value| v.as_str().and_then(version).zip(version(now)).is_some_and(|(a, b)| order(&a, &b).is_gt());
                all.push(json!({"name":name,"wanted":wanted,"installed":now,"dev":dev,"scripts":p["hasInstallScript"] == true,"vulnerable":risky(&name, now),"compatible":if newer(&found["compatible"]) { found["compatible"].clone() } else { Value::Null },"newest":if newer(&found["newest"]) { found["newest"].clone() } else { Value::Null },"error":found["error"]}));
            }
        }
        all.sort_by_key(|p| (p["vulnerable"] != true, p["compatible"].is_null() && p["newest"].is_null(), p["name"].as_str().unwrap_or("").to_owned()));
        Ok(json!({"packages":all,"others":others,"npm":npm,"online":saved["online"] == true && (saved["also"] == true || others.is_empty()),"looked_ms":saved["looked_ms"],"lock":match (&lock, Lock::read(lock.as_deref().unwrap_or(""))) { (None, _) => json!("missing"), (_, Err(_)) => json!("unsupported"), _ => json!("ok") }}))
    }
    /// Looks up newer versions. The owner agreed that package names are sent.
    pub(super) fn look_for_updates(&self, project: &str, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        let (manifest, lock) = match self.npm_files(project) { Ok((_, m, _, l)) => (m, l), Err("UPDATE_NO_MANIFEST") if !super::systems::places(&self.project_root(project)?).is_empty() => (Value::Null, None), Err(code) => return Err(code) };
        let locked: Value = lock.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        let (mut found, mut known) = (Map::new(), BTreeMap::new());
        for key in ["dependencies", "devDependencies"] {
            for (name, _) in pairs(&manifest[key]).into_iter().take(200) {
                let p = &locked["packages"][at_top(&name)];
                // Only packages that came from the public registry are named there.
                if !p["resolved"].as_str().is_some_and(|r| r.starts_with("https://registry.npmjs.org/")) { found.insert(name, json!({"error":"UPDATE_NOT_PUBLIC"})); continue }
                match ask(&name, fetch, &mut known) {
                    Ok(info) => { let now = p["version"].as_str().unwrap_or("0.0.0"); found.insert(name, json!({"compatible":best(&info, &[&format!("^{now}")]),"newest":best(&info, &["*"])})); }
                    Err("UPDATE_NOT_PUBLIC") => { found.insert(name, json!({"error":"UPDATE_NOT_PUBLIC"})); }
                    Err(code) => return Err(code),
                }
            }
        }
        let others = self.look_for_others(project, fetch)?;
        work::put(&*self.inner.db()?, project, "updates", &json!({"online":true,"also":true,"others":others,"found":found,"looked_ms":super::store::now_ms()}))?;
        self.updates(project)
    }
    /// Prepares the exact change of manifest and lock file for approval.
    pub(super) fn prepare_update(&self, project: &str, name: &str, to: &str, fetch: Fetch) -> R<Value> { self.prepare_npm(project, name, to, None, fetch) }
    /// With `goal`, a package and version that must be gone afterwards.
    pub(super) fn prepare_npm(&self, project: &str, name: &str, to: &str, goal: Option<(&str, &str)>, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        let (_, manifest, text, lock) = self.npm_files(project)?;
        let saved = work::data(&*self.inner.db()?, project, "updates")?;
        if saved["online"] != true { return Err("UPDATE_NEEDS_CONSENT") }
        let lock = lock.ok_or("UPDATE_LOCK_FORMAT")?;
        if version(to).is_none() { return Err("NOT_FOUND") }
        let (range, after) = renewed(&text, &manifest, name, to)?;
        let p = plan(&manifest, &lock, name, to, &range, fetch, &|| (self.inner.fence)().is_err())?;
        if goal.is_some_and(|(n, v)| holds(&p.lock, n, v)) { return Err("UPDATE_STILL_THERE") }
        if !known_problems(&p.changed, fetch)?.is_empty() { return Err("UPDATE_VULNERABLE") }
        let old = serde_json::from_str::<Value>(&lock).unwrap_or_default()["packages"][at_top(name)]["version"].as_str().unwrap_or("").to_owned();
        let major = |v: &str| version(v).map(|v| if v.0 == 0 { (0, v.1) } else { (v.0, 0) });
        let fact = |k: &str, v: &str| json!({"fact":format!("update_{k}"),"value":v});
        let list = p.changed.iter().map(|c| match c["version"].as_str() { Some(v) => format!("{} {v}", c["name"].as_str().unwrap_or("")), None => format!("− {}", c["name"].as_str().unwrap_or("")) }).collect::<Vec<_>>().join(", ");
        let mut why = vec![fact("from", &old), fact("to", &p.to), fact(if major(&old) == major(to) { "compatible" } else { "breaking" }, ""), fact("packages", &list), fact("safe", "")];
        for n in &p.notes { let mut f = fact(n["kind"].as_str().unwrap_or(""), &format!("{} → {}", n["package"].as_str().unwrap_or(""), n["needs"].as_str().or(n["wants"].as_str()).unwrap_or(""))); f["warn"] = true.into(); why.push(f) }
        // What the last check found out about the version being replaced.
        let check = self.check_state(project)?;
        let bad = check["findings"].as_array().into_iter().flatten().find(|f| f["kind"] == "vulnerable" && f["path"] == goal.map_or(format!("{name} {old}"), |(n, v)| format!("{n} {v}"))).cloned();
        if let Some((n, v)) = goal { why.insert(0, fact("within", &format!("{n} {v}"))) }
        if let Some(f) = &bad { why.insert(0, fact("repairs", &format!("{} · {}", f["severity"].as_str().unwrap_or("unknown"), f["note"].as_str().unwrap_or("")))) }
        let why = json!(why);
        let id = proposals::propose(&self.inner, project, "update", &format!("Update {name} to {to}"), &why, vec![("package.json".into(), Some(after)), ("package-lock.json".into(), Some(p.lock))])?;
        // The repair of a critical weakness is looked at by others first.
        if bad.is_some_and(|f| f["severity"] == "critical") { super::store::one(&*self.inner.db()?, "UPDATE records SET data=json_set(data,'$.level','critical') WHERE id=?1", &[&id])?; }
        Ok(json!({"id":id}))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn ranges_mean_what_npm_means() {
        for (r, yes, no) in [("^1.2.3", "1.9.0 1.2.3", "2.0.0 1.2.2 2.0.0-beta.1"), ("^0.2.3", "0.2.9", "0.3.0"), ("^0.0.3", "0.0.3", "0.0.4"), ("~1.2", "1.2.9", "1.3.0"), ("1.x || >=3 <4", "1.0.0 3.9.9", "2.0.0 4.0.0"), ("*", "7.0.0", "7.0.0-rc.1"), ("1 - 2", "2.9.9", "3.0.0"), (">= 1.0.0-rc.1", "1.0.0-rc.2 1.0.0", "1.1.0-rc.1"), (">1.2", "1.3.0", "1.2.9"), ("<=2", "2.5.0", "3.0.0"), ("2.1.0", "2.1.0", "2.1.1"), ("^0", "0.9.0", "1.0.0"), ("", "1.0.0", "1.0.0-a")] {
            for v in yes.split(' ') { assert_eq!(satisfies(r, &version(v).unwrap()), Some(true), "{r} {v}") }
            for v in no.split(' ') { assert_eq!(satisfies(r, &version(v).unwrap()), Some(false), "{r} {v}") }
        }
        for odd in ["latest", "git+ssh://x", "file:../a", "npm:a@1"] { assert_eq!(satisfies(odd, &version("1.0.0").unwrap()), None, "{odd}") }
    }
    fn entry(name: &str, v: &str, more: &str) -> String { format!("    \"node_modules/{name}\": {{\n      \"version\": \"{v}\",\n      \"resolved\": \"https://registry.npmjs.org/{name}/-/{name}-{v}.tgz\",\n      \"integrity\": \"sha512-old\"{more}\n    }}") }
    pub(in super::super) fn lock() -> String {
        format!("{{\n  \"name\": \"shop\",\n  \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {{\n    \"\": {{\n      \"name\": \"shop\",\n      \"dependencies\": {{\n        \"list\": \"^1.0.0\",\n        \"view\": \"^3.0.0\"\n      }}\n    }},\n{},\n{},\n{},\n{}\n  }}\n}}\n",
            entry("base", "1.0.0", ""), entry("list", "1.0.0", ",\n      \"dependencies\": {\n        \"base\": \"^1.0.0\",\n        \"old\": \"^1.0.0\"\n      }"), entry("old", "1.0.0", ""), entry("view", "3.0.0", ",\n      \"dependencies\": {\n        \"base\": \"^1.0.0\"\n      },\n      \"peerDependencies\": {\n        \"list\": \"^1.0.0\"\n      }"))
    }
    pub(in super::super) fn registry(url: &str, body: Option<&Value>) -> R<(u16, Value)> {
        let v = |deps: Value, script: bool| json!({"dependencies":deps,"hasInstallScript":script,"dist":{"tarball":"https://registry.npmjs.org/x.tgz","integrity":"sha512-new"},"engines":{"node":">=18"}});
        if let Some(b) = body { return Ok((200, json!({"results":vec![json!({}); b["queries"].as_array().unwrap().len()]}))) }
        Ok((200, match url {
            "https://registry.npmjs.org/list" => json!({"versions":{"1.0.0":v(json!({}), false),"1.4.0":v(json!({"base":"^1.0.0","fresh":"^2.0.0"}), false),"2.0.0":v(json!({"base":"^2.0.0"}), false),"1.5.0":v(json!({"evil":"1.0.0"}), false),"3.0.0-beta.1":v(json!({}), false)}}),
            "https://registry.npmjs.org/base" => json!({"versions":{"1.0.0":v(json!({}), false),"2.3.0":v(json!({}), false)}}),
            "https://registry.npmjs.org/fresh" => json!({"versions":{"2.0.0":v(json!({}), false),"2.1.0":v(json!({}), false)}}),
            "https://registry.npmjs.org/evil" => json!({"versions":{"1.0.0":v(json!({}), true)}}),
            "https://registry.npmjs.org/view" => json!({"versions":{"3.0.0":v(json!({}), false)}}),
            _ => return Ok((404, Value::Null)),
        }))
    }
    #[test]
    fn a_new_lock_file_fits_together_and_scripts_are_refused() {
        let manifest = json!({"dependencies":{"list":"^1.0.0","view":"^3.0.0"},"engines":{"node":">=16"}});
        let make = |to: &str| plan(&manifest, &lock(), "list", to, &format!("^{to}"), &registry, &|| false);
        let p = make("1.4.0").unwrap();
        let v: Value = serde_json::from_str(&p.lock).unwrap();
        let has = |k: &str| v["packages"][format!("node_modules/{k}")]["version"].as_str().map(str::to_owned);
        assert_eq!((has("list").as_deref(), has("fresh").as_deref(), has("base").as_deref(), has("old")), (Some("1.4.0"), Some("2.1.0"), Some("1.0.0"), None));
        assert_eq!(v["packages"][""]["dependencies"]["list"], "^1.4.0");
        assert!(p.lock.contains(&entry("view", "3.0.0", "")[..60]) && p.notes.iter().any(|n| n["kind"] == "node") && !p.notes.iter().any(|n| n["kind"] == "peer"));
        // Windows line ends stay, and nothing else differs.
        assert_eq!(plan(&manifest, &lock().replace('\n', "\r\n"), "list", "1.4.0", "^1.4.0", &registry, &|| false).unwrap().lock, p.lock.replace('\n', "\r\n"));
        // Two versions of one package live side by side; a peer that no longer fits is named.
        let p = make("2.0.0").unwrap();
        let v: Value = serde_json::from_str(&p.lock).unwrap();
        assert_eq!((v["packages"]["node_modules/base"]["version"].clone(), v["packages"]["node_modules/list/node_modules/base"]["version"].clone()), (json!("1.0.0"), json!("2.3.0")));
        assert!(p.notes.iter().any(|n| n["kind"] == "peer" && n["package"] == "view"));
        assert_eq!(make("1.5.0").err(), Some("UPDATE_INSTALL_SCRIPT"));
        assert_eq!(plan(&manifest, &lock().replace("\"lockfileVersion\": 3", "\"lockfileVersion\": 1"), "list", "1.4.0", "^1.4.0", &registry, &|| false).err(), Some("UPDATE_LOCK_FORMAT"));
    }
    #[test]
    fn marks_follow_who_needs_a_package_and_a_retired_one_is_named() {
        let dev = |deps: &str| format!(",\n      \"dev\": true,\n      \"license\": \"MIT\"{deps}");
        let text = format!("{{\n  \"name\": \"shop\",\n  \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {{\n    \"\": {{\n      \"name\": \"shop\",\n      \"dependencies\": {{\n        \"list\": \"^1.0.0\"\n      }},\n      \"devDependencies\": {{\n        \"check\": \"^1.0.0\"\n      }}\n    }},\n{},\n{},\n{},\n{}\n  }}\n}}\n",
            entry("base", "1.0.0", &dev("")), entry("check", "1.0.0", &dev(",\n      \"dependencies\": {\n        \"base\": \"^1.0.0\",\n        \"only\": \"^1.0.0\"\n      }")), entry("list", "1.0.0", ""), entry("only", "1.0.0", &dev("")));
        let release = |deps: Value| json!({"dependencies":deps,"optionalDependencies":{"extra":"*"},"dist":{"tarball":"https://registry.npmjs.org/x.tgz","integrity":"sha512-new"}});
        let net = |u: &str, b: Option<&Value>| if u.ends_with("/list") { Ok((200, json!({"versions":{"1.1.0":release(json!({"base":"^1.0.0","worn":"^1.0.0"}))}}))) } else if u.ends_with("/worn") { let mut v = release(json!({})); v["deprecated"] = "Use another".into(); Ok((200, json!({"versions":{"1.2.0":v}}))) } else { registry(u, b) };
        let manifest = json!({"dependencies":{"list":"^1.0.0"},"devDependencies":{"check":"^1.0.0"}});
        let p = plan(&manifest, &text, "list", "1.1.0", "^1.1.0", &net, &|| false).unwrap();
        let v: Value = serde_json::from_str(&p.lock).unwrap();
        let only = |k: &str| v["packages"][format!("node_modules/{k}")]["dev"] == true;
        assert_eq!((only("base"), only("only"), only("check"), only("list"), only("worn")), (false, true, true, false, false), "a program that needs it now is not left without it");
        assert_eq!((p.notes.len(), p.notes[0]["kind"].as_str(), p.notes[0]["package"].as_str()), (1, Some("retired"), Some("worn 1.2.0")));
        // Where a mark was missing before, DAKZO does not know why and leaves it so.
        let odd = text.replace(&entry("only", "1.0.0", &dev("")), &entry("only", "1.0.0", ""));
        let v: Value = serde_json::from_str(&plan(&manifest, &odd, "list", "1.1.0", "^1.1.0", &net, &|| false).unwrap().lock).unwrap();
        assert_eq!((v["packages"]["node_modules/only"]["dev"].clone(), v["packages"]["node_modules/base"]["dev"].clone()), (Value::Null, Value::Null));
        // Marks come and go without changing another byte.
        let e = entry("only", "1.0.0", &dev(",\n      \"engines\": {\n        \"node\": \">=1\"\n      }"));
        assert_eq!(marked(&marked(&e, [false, true, false, true]), [true, false, false, false]), e);
        assert!(marked(&e, [false, true, false, true]).contains("\"license\": \"MIT\",\n      \"optional\": true,\n      \"peer\": true,\n      \"engines\": {\n        \"node\": \">=1\"\n      }\n    }"));
    }
    #[test]
    fn an_update_needs_consent_then_approval_and_is_undone() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let manifest = "{\n  \"dependencies\": {\n    \"list\": \"^1.0.0\",\n    \"view\": \"^3.0.0\"\n  }\n}\n";
        std::fs::write(root.join("package.json"), manifest).unwrap();
        std::fs::write(root.join("package-lock.json"), lock()).unwrap();
        assert_eq!(b.a.prepare_update(&b.project, "list", "1.4.0", &registry), Err("UPDATE_NEEDS_CONSENT"));
        let seen = b.a.look_for_updates(&b.project, &registry).unwrap();
        assert_eq!((seen["packages"][0]["name"].clone(), seen["packages"][0]["compatible"].clone(), seen["packages"][0]["newest"].clone()), (json!("list"), json!("1.5.0"), json!("2.0.0")));
        assert_eq!(b.a.prepare_update(&b.project, "list", "1.5.0", &registry), Err("UPDATE_INSTALL_SCRIPT"));
        let bad = |u: &str, body: Option<&Value>| if u.contains("osv") { Ok((200, json!({"results":[{"vulns":[{"id":"X"}]},{}]}))) } else { registry(u, body) };
        assert_eq!(b.a.prepare_update(&b.project, "list", "1.4.0", &bad), Err("UPDATE_VULNERABLE"));
        let id = b.a.prepare_update(&b.project, "list", "1.4.0", &registry).unwrap()["id"].as_str().unwrap().to_owned();
        assert_eq!(std::fs::read_to_string(root.join("package.json")).unwrap(), manifest);
        b.a.decide_proposal(&id, true, false).unwrap();
        assert!(std::fs::read_to_string(root.join("package.json")).unwrap().contains("\"list\": \"^1.4.0\""));
        assert_eq!(b.a.updates(&b.project).unwrap()["packages"].as_array().unwrap().iter().find(|p| p["name"] == "list").unwrap()["installed"], "1.4.0");
        b.a.undo_proposal(&id).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("package-lock.json")).unwrap(), lock());
    }
    #[test]
    fn this_repositorys_own_lock_file_is_read_without_losing_a_byte() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../package-lock.json")).unwrap();
        let l = Lock::read(&text).unwrap();
        assert!(l.entries.len() > 50 && l.text() == text);
    }
    #[test]
    fn a_weak_package_that_came_along_is_lifted_or_leaves_with_the_one_that_brought_it() {
        let safer = |url: &str, body: Option<&Value>| { let mut r = registry(url, body)?; if url.ends_with("/base") { let v = r.1["versions"]["1.0.0"].clone(); r.1["versions"]["1.2.0"] = v } Ok(r) };
        let project = |lock: &str, manifest: &str| { let b = Bench::new(); let root = b.dir.join("project"); std::fs::write(root.join("package.json"), manifest).unwrap(); std::fs::write(root.join("package-lock.json"), lock).unwrap(); (b, root) };
        let both = "{\n  \"dependencies\": {\n    \"list\": \"^1.0.0\",\n    \"view\": \"^3.0.0\"\n  }\n}\n";
        let (b, root) = project(&lock(), both);
        assert_eq!(b.a.repair(&b.project, "npm", "base", "1.0.0", "1.1.0", &safer), Err("UPDATE_NEEDS_CONSENT"));
        b.a.look_for_updates(&b.project, &safer).unwrap();
        let name = |b: &Bench, id: &Value| super::super::store::row(&b.a.inner.db().unwrap(), "SELECT name,data FROM records WHERE id=?1", &[&id.as_str()]).unwrap();
        let id = b.a.repair(&b.project, "npm", "base", "1.0.0", "1.1.0", &safer).unwrap()["id"].clone();
        let r = name(&b, &id);
        assert!(r["name"] == "Update base to 1.2.0" && r["data"].as_str().unwrap().contains("update_lifted"), "{r}");
        b.a.decide_proposal(id.as_str().unwrap(), true, false).unwrap();
        let now = std::fs::read_to_string(root.join("package-lock.json")).unwrap();
        assert!(!holds(&now, "base", "1.0.0") && holds(&now, "base", "1.2.0") && holds(&now, "old", "1.0.0"));
        assert_eq!(std::fs::read_to_string(root.join("package.json")).unwrap(), both, "the owner's list is not touched");
        b.a.undo_proposal(id.as_str().unwrap()).unwrap();
        // `view` accepts no safe version, so nothing is offered.
        assert_eq!(leads(&lock(), "base", "1.0.0").unwrap(), ["list", "view"]);
        assert_eq!(b.a.repair(&b.project, "npm", "base", "1.0.0", "2.0.0", &safer), Err("UPDATE_DEEP_STUCK"));
        // Without it the package that brings it along is updated instead.
        let alone = lock().replace(&format!(",\n{}", entry("view", "3.0.0", ",\n      \"dependencies\": {\n        \"base\": \"^1.0.0\"\n      },\n      \"peerDependencies\": {\n        \"list\": \"^1.0.0\"\n      }")), "").replace(",\n        \"view\": \"^3.0.0\"", "");
        let (b, _root) = project(&alone, "{\n  \"dependencies\": {\n    \"list\": \"^1.0.0\"\n  }\n}\n");
        b.a.look_for_updates(&b.project, &safer).unwrap();
        let id = b.a.repair(&b.project, "npm", "base", "1.0.0", "2.0.0", &safer).unwrap()["id"].clone();
        let r = name(&b, &id);
        assert!(r["name"] == "Update list to 2.0.0" && r["data"].as_str().unwrap().contains("base 1.0.0"), "{r}");
    }
    /// Seen with the real `express` and `body-parser`.
    #[test]
    fn who_still_needs_the_shared_version_keeps_its_own_copy() {
        let sha = "sha512-AAAA";
        let one = |n: &str, v: &str, deps: Value| json!({"version":v,"dist":{"tarball":format!("https://registry.npmjs.org/{n}/-/{n}-{v}.tgz"),"integrity":sha},"dependencies":deps});
        let net = |url: &str, _: Option<&Value>| -> R<(u16, Value)> { Ok((200, json!({"versions":match url.rsplit('/').next().unwrap() {
            "inner" => json!({"1.0.0":one("inner", "1.0.0", json!({})),"2.0.0":one("inner", "2.0.0", json!({}))}),
            _ => json!({"1.0.0":one("outer", "1.0.0", json!({"inner":"1.0.0"}))}),
        }}))) };
        let entry = |n: &str, deps: &str| format!("    \"node_modules/{n}\": {{\n      \"version\": \"1.0.0\",\n      \"resolved\": \"https://registry.npmjs.org/{n}/-/{n}-1.0.0.tgz\",\n      \"integrity\": \"{sha}\"{deps}\n    }}");
        let root = "{\n  \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {\n    \"\": {\n      \"dependencies\": {\n        \"inner\": \"^1.0.0\",\n        \"outer\": \"^1.0.0\"\n      }\n    },\n";
        let lock = format!("{root}{},\n{}\n  }}\n}}\n", entry("inner", ""), entry("outer", ",\n      \"dependencies\": {\n        \"inner\": \"1.0.0\"\n      }"));
        assert_eq!(leads(&lock, "inner", "1.0.0").unwrap(), ["inner", "outer"]);
        let p = plan(&json!({"dependencies":{"inner":"^1.0.0","outer":"^1.0.0"}}), &lock, "inner", "2.0.0", "^2.0.0", &net, &|| false).unwrap();
        let v: Value = serde_json::from_str(&p.lock).unwrap();
        assert_eq!((v["packages"]["node_modules/inner"]["version"].clone(), v["packages"]["node_modules/outer/node_modules/inner"]["version"].clone()), (json!("2.0.0"), json!("1.0.0")));
        assert_eq!(leads(&p.lock, "inner", "1.0.0").unwrap(), ["outer"]);
    }
}
