//! Updates or adds one Rust crate: works out the new Cargo.lock itself from the
//! public index, so neither Cargo nor any package code runs. Every new file is
//! compared with its published checksum and looked into: code that will
//! run when the project is built is named, so the owner decides knowing it.
use super::{checks::Fetch, store::R, updates::{best, order, satisfies, version, Version}};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const SOURCE: &str = "registry+https://github.com/rust-lang/crates.io-index";
const BAD: &str = "UPDATE_LOCK_FORMAT";

/// A dependency as the manifest writes it, and where its version text is.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Wanted { pub name: String, pub req: String, pub dev: bool, features: Vec<String>, default: bool, at: (usize, usize) }
fn quoted(t: &str, key: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(i) = t[from..].find(key).map(|i| i + from) {
        from = i + key.len();
        if t[..i].ends_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_') { continue }
        let rest = &t[from..];
        let Some(r) = rest.trim_start().strip_prefix('=').map(str::trim_start) else { continue };
        let q = r.chars().next().filter(|c| "\"'".contains(*c))?;
        let start = t.len() - r.len() + 1;
        return Some((start, start + r[1..].find(q)?));
    }
    None
}
/// Which kind of dependency table a header opens, and a crate named in it.
fn table(head: &str) -> Option<(bool, Option<String>)> {
    let h = head.trim().trim_start_matches('[').split(']').next()?.trim();
    let h = if h.starts_with("target.") { h.rsplit_once(".dev-dependencies").map(|x| format!("dev-dependencies{}", x.1)).or_else(|| h.rsplit_once(".build-dependencies").map(|x| format!("build-dependencies{}", x.1))).or_else(|| h.rsplit_once(".dependencies").map(|x| format!("dependencies{}", x.1)))? } else { h.to_owned() };
    let (kind, name) = h.split_once('.').map_or((h.as_str(), None), |(k, n)| (k, Some(n.trim_matches('"').to_owned())));
    match kind { "dependencies" | "build-dependencies" => Some((false, name)), "dev-dependencies" => Some((true, name)), _ => None }
}
pub(super) fn wanted(text: &str) -> Vec<Wanted> {
    let (mut out, mut at, mut now) = (Vec::new(), 0, None::<(bool, Option<String>)>);
    let mut open: Option<(String, usize, bool)> = None;
    let mut push = |name: &str, body: &str, base: usize, dev: bool, whole: bool| {
        // Paths, other places and shared versions are not looked up.
        if ["path", "git", "registry", "workspace", "package"].iter().any(|k| body.lines().flat_map(|l| l.split([',', '{'])).any(|p| p.trim().split('=').next().map(str::trim) == Some(k)) || body.contains(".workspace")) { return }
        let Some((a, b)) = (if whole { let q = body.find(['"', '\'']); q.and_then(|i| { let c = body[i..].chars().next()?; Some((i + 1, i + 1 + body[i + 1..].find(c)?)) }) } else { quoted(body, "version") }) else { return };
        let features = body.match_indices("features").map(|x| x.0).find(|i| !body[..*i].ends_with('-')).and_then(|i| { let r = &body[i..]; Some(r[r.find('[')? + 1..r.find(']')?].split(',').map(|f| f.trim().trim_matches(['"', '\'']).to_owned()).filter(|f| !f.is_empty()).collect()) }).unwrap_or_default();
        let squeezed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        out.push(Wanted { name: name.into(), req: body[a..b].into(), dev, features, default: !squeezed.contains("default-features=false"), at: (base + a, base + b) });
    };
    let mut named: Option<(String, usize, bool)> = None;
    for line in text.split_inclusive('\n') {
        let (from, l) = (at, line.trim());
        at += line.len();
        if let Some((name, start, dev)) = open.take() {
            if text[start..at].matches('{').count() > text[start..at].matches('}').count() { open = Some((name, start, dev)); } else { push(&name, &text[start..at], start, dev, false); }
            continue;
        }
        if l.starts_with('[') {
            if let Some((name, start, dev)) = named.take() { push(&name, &text[start..from], start, dev, false); }
            now = table(l);
            if let Some((dev, Some(name))) = &now { named = Some((name.clone(), at, *dev)); }
            continue;
        }
        let Some((dev, None)) = &now else { continue };
        let Some((name, value)) = line.split_once('=').filter(|_| !l.starts_with('#')) else { continue };
        let (start, name) = (from + name.len() + 1, name.trim().trim_matches('"'));
        if name.contains('.') { continue }
        if value.trim_start().starts_with('{') {
            if value.matches('{').count() > value.matches('}').count() { open = Some((name.into(), start, *dev)) } else { push(name, value, start, *dev, false) }
        } else { push(name, value, start, *dev, true) }
    }
    if let Some((name, start, dev)) = named { push(&name, &text[start..], start, dev, false); }
    out
}
/// The manifest with one version replaced, or one crate added in its order.
pub(super) fn changed_manifest(text: &str, name: &str, req: &str, dev: bool) -> R<String> {
    if let Some(w) = wanted(text).into_iter().find(|w| w.name == name) { return Ok(format!("{}{req}{}", &text[..w.at.0], &text[w.at.1..])) }
    let crlf = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let head = if dev { "[dev-dependencies]" } else { "[dependencies]" };
    let line = format!("{name} = {}", json!(req));
    let mut lines: Vec<&str> = text.lines().collect();
    let Some(at) = lines.iter().position(|l| l.trim() == head) else { return Ok(format!("{}{crlf}{crlf}{head}{crlf}{line}{crlf}", text.trim_end())) };
    let mut end = lines[at + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |n| at + 1 + n);
    while end > at + 1 && lines[end - 1].trim().is_empty() { end -= 1 }
    let own = &lines[at + 1..end];
    let sorted = own.iter().all(|l| l.contains('=') && !l.starts_with([' ', '#', '}'])) && own.is_sorted();
    let spot = if sorted { at + 1 + own.iter().position(|l| **l > *line).unwrap_or(own.len()) } else { end };
    lines.insert(spot, &line);
    Ok(lines.join(crlf) + if text.ends_with('\n') { crlf } else { "" })
}
fn cargo_range(req: &str) -> String { req.split(',').map(str::trim).map(|p| if p.starts_with(|c: char| c.is_ascii_digit()) && !p.contains('*') { format!("^{p}") } else { p.to_owned() }).collect::<Vec<_>>().join(" ") }
pub(super) fn fits(req: &str, v: &str) -> bool { version(v).is_some_and(|v| satisfies(&cargo_range(req), &v) == Some(true)) }

#[derive(Clone, Debug, PartialEq)]
struct Pack { name: String, version: String, source: Option<String>, checksum: Option<String>, deps: Vec<(String, String)> }
pub(super) struct Lock { crlf: bool, head: String, packs: Vec<Pack> }
fn sorted(v: &str) -> Version { version(v).unwrap_or((0, 0, 0, v.into())) }
impl Lock {
    pub(super) fn read(text: &str) -> R<Self> {
        let (whole, crlf) = (text, text.contains("\r\n"));
        let text = text.replace("\r\n", "\n");
        let start = text.find("[[package]]").ok_or(BAD)?;
        if !["version = 3", "version = 4"].iter().any(|v| text[..start].lines().any(|l| l == *v)) { return Err(BAD) }
        let mut raw = Vec::new();
        for part in text[start..].split("[[package]]\n").skip(1) {
            let get = |k: &str| part.lines().find_map(|l| l.strip_prefix(&format!("{k} = \""))?.strip_suffix('"')).map(str::to_owned);
            let deps: Vec<String> = part.split_once("dependencies = [\n").map(|(_, r)| r.lines().take_while(|l| *l != "]").map(|l| l.trim().trim_end_matches(',').trim_matches('"').to_owned()).collect()).unwrap_or_default();
            raw.push((Pack { name: get("name").ok_or(BAD)?, version: get("version").ok_or(BAD)?, source: get("source"), checksum: get("checksum"), deps: vec![] }, deps));
        }
        let all: Vec<(String, String)> = raw.iter().map(|(p, _)| (p.name.clone(), p.version.clone())).collect();
        let mut packs = Vec::new();
        for (mut p, deps) in raw {
            for d in deps {
                let mut w = d.split(' ');
                let (name, v) = (w.next().unwrap_or(""), w.next());
                let mut hits = all.iter().filter(|(n, x)| n == name && v.is_none_or(|v| x == v));
                p.deps.push(hits.next().cloned().ok_or(BAD)?);
                if hits.next().is_some() { return Err(BAD) }
            }
            packs.push(p);
        }
        let lock = Self { crlf, head: text[..start].into(), packs };
        if lock.text() == whole { Ok(lock) } else { Err(BAD) }
    }
    fn text(&self) -> String {
        let mut all: Vec<&Pack> = self.packs.iter().collect();
        let rank = |a: &str, x: &str, b: &str, y: &str| a.cmp(b).then_with(|| order(&sorted(x), &sorted(y)));
        all.sort_by(|a, b| rank(&a.name, &a.version, &b.name, &b.version));
        let parts: Vec<String> = all.iter().map(|p| {
            let mut out = format!("[[package]]\nname = \"{}\"\nversion = \"{}\"\n", p.name, p.version);
            for (k, v) in [("source", &p.source), ("checksum", &p.checksum)] { if let Some(v) = v { out.push_str(&format!("{k} = \"{v}\"\n")) } }
            let mut deps = p.deps.clone();
            deps.sort_by(|a, b| rank(&a.0, &a.1, &b.0, &b.1));
            deps.dedup();
            if !deps.is_empty() { out.push_str(&format!("dependencies = [\n{}]\n", deps.iter().map(|(n, v)| if self.packs.iter().filter(|p| p.name == *n).count() > 1 { format!(" \"{n} {v}\",\n") } else { format!(" \"{n}\",\n") }).collect::<String>())) }
            out
        }).collect();
        let text = format!("{}{}", self.head, parts.join("\n"));
        if self.crlf { text.replace('\n', "\r\n") } else { text }
    }
    fn find(&self, name: &str, v: &str) -> Option<usize> { self.packs.iter().position(|p| p.name == name && p.version == v) }
    /// The version of a direct dependency of the package named here.
    pub(super) fn installed(&self, own: &str, name: &str, req: &str) -> Option<String> {
        let me = self.packs.iter().find(|p| p.name == own && p.source.is_none())?;
        me.deps.iter().filter(|(n, v)| n == name && fits(req, v)).max_by(|a, b| order(&sorted(&a.1), &sorted(&b.1))).map(|(_, v)| v.clone())
    }
    pub(super) fn holds(&self, name: &str) -> bool { self.packs.iter().any(|p| p.name == name) }
}
/// Name and oldest supported Rust of the package a manifest describes.
pub(super) fn own(text: &str) -> R<(String, Option<String>)> {
    let part = text.split("\n[").find(|p| p.trim_start_matches('[').starts_with("package]")).ok_or("UPDATE_NO_MANIFEST")?;
    let get = |k: &str| part.lines().find(|l| l.split('=').next().map(str::trim) == Some(k)).and_then(|l| quoted(l, k).map(|(a, b)| l[a..b].to_owned()));
    Ok((get("name").ok_or("UPDATE_NO_MANIFEST")?, get("rust-version")))
}

pub(super) struct Net<'a> { pub fetch: Fetch<'a>, pub stop: &'a dyn Fn() -> bool, known: BTreeMap<String, Vec<Value>> }
impl<'a> Net<'a> {
    pub(super) fn new(fetch: Fetch<'a>, stop: &'a dyn Fn() -> bool) -> Self { Self { fetch, stop, known: BTreeMap::new() } }
    /// Every published version. Only the name leaves this computer.
    pub(super) fn index(&mut self, name: &str) -> R<&Vec<Value>> {
        if !self.known.contains_key(name) {
            if (self.stop)() { return Err("CANCELLED") }
            if name.is_empty() || name.len() > 64 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Err("UPDATE_NOT_PUBLIC") }
            let n = name.to_ascii_lowercase();
            let place = match n.len() { 1 => format!("1/{n}"), 2 => format!("2/{n}"), 3 => format!("3/{}/{n}", &n[..1]), _ => format!("{}/{}/{n}", &n[..2], &n[2..4]) };
            let (status, v) = (self.fetch)(&format!("https://index.crates.io/{place}"), None)?;
            if status == 404 { return Err("UPDATE_NOT_PUBLIC") }
            let all = v.as_array().filter(|_| status == 200).ok_or("CHECK_SERVICE_UNREACHABLE")?.clone();
            self.known.insert(name.into(), all);
        }
        self.known.get(name).ok_or("CHECK_SERVICE_UNREACHABLE")
    }
    pub(super) fn newest(&mut self, name: &str, req: &str) -> R<Option<String>> {
        let list: serde_json::Map<String, Value> = self.index(name)?.iter().filter(|v| v["yanked"] != true).filter_map(|v| Some((v["vers"].as_str()?.to_owned(), json!({})))).collect();
        Ok(best(&json!({"versions":list}), &[&cargo_range(req)]))
    }
    pub(super) fn between(&mut self, name: &str, now: &str) -> R<Vec<String>> {
        let list: serde_json::Map<String, Value> = self.index(name)?.iter().filter(|v| v["yanked"] != true).filter_map(|v| Some((v["vers"].as_str()?.to_owned(), json!({})))).collect();
        Ok(super::updates::between(&json!({"versions":list}), now))
    }
    fn release(&mut self, name: &str, v: &str) -> R<Value> { self.index(name)?.iter().find(|x| x["vers"] == v).cloned().ok_or("UPDATE_UNRESOLVED") }
}
struct Need { key: String, name: String, req: String, features: BTreeSet<String>, optional: bool }
/// What one release needs with these features. `dep:x` asks for an optional one by name.
fn needs(m: &Value, features: &BTreeSet<String>) -> Vec<Need> {
    let list = |f: &str| ["features2", "features"].iter().find_map(|k| m[*k][f].as_array()).map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>());
    let deps = m["deps"].as_array().cloned().unwrap_or_default();
    let (mut on, mut extra, mut seen) = (BTreeSet::new(), BTreeMap::<String, BTreeSet<String>>::new(), BTreeSet::new());
    let mut open: Vec<String> = features.iter().cloned().collect();
    while let Some(f) = open.pop() {
        if !seen.insert(f.clone()) { continue }
        if let Some(d) = f.strip_prefix("dep:") { on.insert(d.to_owned()); continue }
        if let Some((d, x)) = f.split_once('/') {
            let weak = d.ends_with('?');
            let d = d.trim_end_matches('?');
            // Cargo writes a package into the lock file even when it is only named weakly.
            on.insert(d.to_owned());
            if !weak && list(d).is_some() { open.push(d.into()) }
            extra.entry(d.into()).or_default().insert(x.into());
            continue;
        }
        match list(&f) { Some(more) => open.extend(more), None => { on.insert(f); } }
    }
    deps.iter().filter(|d| d["kind"] != "dev").filter_map(|d| {
        let key = d["name"].as_str()?.to_owned();
        let optional = d["optional"] == true;
        if optional && !on.contains(&key) { return None }
        let mut features: BTreeSet<String> = d["features"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        if d["default_features"] != false { features.insert("default".into()); }
        features.extend(extra.get(&key).into_iter().flatten().cloned());
        Some(Need { name: d["package"].as_str().unwrap_or(&key).to_owned(), key, req: d["req"].as_str().unwrap_or("*").to_owned(), features, optional })
    }).collect()
}
/// Versions Cargo never keeps side by side.
fn class(v: &str) -> (u64, u64, u64) { let v = sorted(v); if v.0 > 0 { (v.0, 0, 0) } else if v.1 > 0 { (0, v.1, 0) } else { (0, 0, v.2) } }

pub(super) struct Plan { pub manifest: String, pub lock: String, pub changed: Vec<Value>, pub notes: Vec<Value>, pub runs: Vec<String>, pub licences: Vec<(String, String)> }
/// Works out manifest and lock file for `name` at `to`.
pub(super) fn plan(manifest: &str, lock_text: &str, name: &str, to: &str, req: &str, dev: bool, net: &mut Net) -> R<Plan> {
    let mut lock = Lock::read(lock_text)?;
    let before = lock.packs.clone();
    let (me, rust) = own(manifest)?;
    let after = changed_manifest(manifest, name, req, dev)?;
    let direct = wanted(&after);
    let want = direct.iter().find(|w| w.name == name).ok_or("UPDATE_NO_MANIFEST")?.clone();
    let old = wanted(manifest).iter().find(|w| w.name == name).and_then(|w| lock.installed(&me, name, &w.req));
    let root = lock.packs.iter().position(|p| p.name == me && p.source.is_none()).ok_or(BAD)?;
    if let Some(o) = &old { lock.packs[root].deps.retain(|(n, v)| !(n == name && v == o)) }
    lock.packs[root].deps.push((name.into(), to.into()));
    let mut features: BTreeSet<String> = want.features.iter().cloned().collect();
    if want.default { features.insert("default".into()); }
    settle(after, direct, me, rust, before, lock, (name.to_owned(), to.to_owned(), features), net)
}
/// Lifts a package that came along with others to a version all of them
/// accept. The manifest stays as it is.
pub(super) fn lift(manifest: &str, lock_text: &str, name: &str, bad: &str, safe: &str, net: &mut Net) -> R<Plan> {
    let lock = Lock::read(lock_text)?;
    lock.find(name, bad).filter(|at| lock.packs[*at].source.is_some()).ok_or("NOT_FOUND")?;
    let ((me, rust), direct) = (own(manifest)?, wanted(manifest));
    // Cargo swaps a version only for one that can stand in for it.
    let (mut reqs, mut features) = (vec![format!("^{bad}"), format!(">={safe}")], BTreeSet::new());
    for p in lock.packs.iter().filter(|p| p.deps.iter().any(|d| d.0 == name && d.1 == bad)) {
        if p.source.is_none() {
            if p.name != me { return Err("UPDATE_UNRESOLVED") }
            for w in direct.iter().filter(|w| w.name == name) { reqs.push(w.req.clone()); features.extend(w.features.iter().cloned()); if w.default { features.insert("default".into()); } }
            continue;
        }
        for d in net.release(&p.name, &p.version)?["deps"].as_array().into_iter().flatten().filter(|d| d["kind"] != "dev" && d["package"].as_str().or(d["name"].as_str()) == Some(name)) {
            reqs.push(d["req"].as_str().unwrap_or("*").into());
            features.extend(d["features"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
            if d["default_features"] != false { features.insert("default".into()); }
        }
    }
    let to = net.newest(name, &reqs.join(", "))?.ok_or("UPDATE_UNRESOLVED")?;
    let p = settle(manifest.into(), direct, me, rust, lock.packs.clone(), lock, (name.into(), to, features), net)?;
    if Lock::read(&p.lock)?.find(name, bad).is_some() { return Err("UPDATE_STILL_THERE") }
    Ok(p)
}
impl Lock {
    pub(super) fn has(&self, name: &str, v: &str) -> bool { self.find(name, v).is_some() }
    /// Packages the manifest names that lead to this version of another.
    pub(super) fn leads(&self, me: &str, name: &str, v: &str) -> Vec<String> {
        let Some(root) = self.packs.iter().find(|p| p.name == me && p.source.is_none()) else { return vec![] };
        // One that gets there only through another of them is not the one to change.
        root.deps.iter().filter(|d| {
            let (mut seen, mut walk) = (BTreeSet::new(), vec![(*d).clone()]);
            while let Some(k) = walk.pop() { if k.0 == name && k.1 == v { return true } if k != **d && root.deps.contains(&k) { continue } if seen.insert(k.clone()) { if let Some(at) = self.find(&k.0, &k.1) { walk.extend(self.packs[at].deps.iter().cloned()) } } }
            false
        }).map(|d| d.0.clone()).collect()
    }
}
/// Everything the other packages switch on in this one. A lock file does not
/// say it, so it is followed from the project down to the package.
fn switched(lock: &Lock, direct: &[Wanted], me: &str, target: &(String, String), net: &mut Net) -> R<BTreeSet<String>> {
    let mut above = BTreeSet::from([target.clone()]);
    loop {
        let more: Vec<(String, String)> = lock.packs.iter().map(|p| (p.name.clone(), p.version.clone(), p)).filter(|(n, v, p)| !above.contains(&(n.clone(), v.clone())) && p.deps.iter().any(|d| above.contains(d))).map(|(n, v, _)| (n, v)).collect();
        if more.is_empty() { break }
        above.extend(more);
        // Too many to look at; the usual switches have to do.
        if above.len() > 150 { return Ok(BTreeSet::new()) }
    }
    let mut on: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    let mut open: Vec<((String, String), BTreeSet<String>)> = Vec::new();
    for d in lock.packs.iter().filter(|p| p.source.is_none() && p.name == me).flat_map(|p| &p.deps).filter(|d| above.contains(*d)) {
        for w in direct.iter().filter(|w| w.name == d.0 && fits(&w.req, &d.1)) { open.push((d.clone(), w.features.iter().cloned().chain(w.default.then(|| "default".to_owned())).collect())) }
    }
    while let Some((key, more)) = open.pop() {
        let known = on.contains_key(&key);
        let all = on.entry(key.clone()).or_default();
        let count = all.len();
        all.extend(more);
        if known && all.len() == count || key == *target { continue }
        let all = all.clone();
        let Some(at) = lock.find(&key.0, &key.1).filter(|at| lock.packs[*at].source.is_some()) else { continue };
        for d in needs(&net.release(&key.0, &key.1)?, &all) {
            if let Some(to) = lock.packs[at].deps.iter().find(|(x, y)| *x == d.name && fits(&d.req, y) && above.contains(&(x.clone(), y.clone()))) { open.push((to.clone(), d.features)) }
        }
    }
    Ok(on.remove(target).unwrap_or_default())
}
#[allow(clippy::too_many_arguments)]
fn settle(after: String, direct: Vec<Wanted>, me: String, rust: Option<String>, before: Vec<Pack>, mut lock: Lock, first: (String, String, BTreeSet<String>), net: &mut Net) -> R<Plan> {
    let mut open = VecDeque::from([first]);
    let mut done: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    let mut fresh: BTreeSet<(String, String)> = BTreeSet::new();
    while let Some((n, v, mut features)) = open.pop_front() {
        if fresh.len() > 150 || done.len() > 2000 { return Err("UPDATE_TOO_LARGE") }
        let key = (n.clone(), v.clone());
        if lock.find(&n, &v).is_none() {
            let m = net.release(&n, &v)?;
            let sum = m["cksum"].as_str().filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())).ok_or("UPDATE_UNVERIFIED_FILE")?;
            if m["yanked"] == true { return Err("UPDATE_UNRESOLVED") }
            // Cargo keeps one of all versions that can stand in for each other.
            for at in (0..lock.packs.len()).rev().filter(|at| { let p = &lock.packs[*at]; p.name == n && p.source.is_some() && class(&p.version) == class(&v) }).collect::<Vec<_>>() {
                let gone = lock.packs.remove(at);
                for p in &mut lock.packs { for d in &mut p.deps { if d.0 == n && d.1 == gone.version { d.1 = v.clone() } } }
                // What was switched on before stays on.
                for d in m["deps"].as_array().into_iter().flatten().filter(|d| d["optional"] == true) { let real = d["package"].as_str().or(d["name"].as_str()).unwrap_or(""); if gone.deps.iter().any(|g| g.0 == real) { features.insert(format!("dep:{}", d["name"].as_str().unwrap_or(""))); } }
            }
            lock.packs.push(Pack { name: n.clone(), version: v.clone(), source: Some(SOURCE.into()), checksum: Some(sum.into()), deps: vec![] });
            features.extend(switched(&lock, &direct, &me, &key, net)?);
            fresh.insert(key.clone());
        }
        let all = done.entry(key.clone()).or_default();
        let count = all.len();
        all.extend(features.iter().cloned());
        if all.len() == count && count > 0 { continue }
        let all = all.clone();
        let new = fresh.contains(&key);
        // A package that was there keeps what it has; only more than usual is looked at.
        if !new && all.iter().all(|f| f == "default") { continue }
        let m = net.release(&n, &v)?;
        for d in needs(&m, &all) {
            let at = lock.find(&n, &v).ok_or(BAD)?;
            let has = lock.packs[at].deps.iter().find(|(x, y)| *x == d.name && fits(&d.req, y)).cloned();
            let pick = match has {
                Some((_, y)) => { if !new && !d.features.iter().any(|f| f != "default") { continue } y }
                None => {
                    if !new && !d.optional { continue }
                    let there = lock.packs.iter().filter(|p| p.name == d.name && p.source.is_some() && fits(&d.req, &p.version)).map(|p| p.version.clone()).max_by(|a, b| order(&sorted(a), &sorted(b)));
                    let y = match there { Some(y) => y, None => net.newest(&d.name, &d.req)?.ok_or("UPDATE_UNRESOLVED")? };
                    lock.packs[at].deps.push((d.name.clone(), y.clone()));
                    y
                }
            };
            let _ = &d.key;
            open.push_back((d.name, pick, d.features));
        }
    }
    // Everything that leads to a new version must accept it.
    let packs = lock.packs.clone();
    for p in &packs {
        for (n, v) in p.deps.iter().filter(|d| fresh.contains(*d)) {
            let ok = if p.source.is_none() { if p.name != me { return Err("UPDATE_UNRESOLVED") } direct.iter().any(|w| w.name == *n && fits(&w.req, v)) }
                else { net.release(&p.name, &p.version)?["deps"].as_array().into_iter().flatten().any(|d| d["package"].as_str().or(d["name"].as_str()) == Some(n) && fits(d["req"].as_str().unwrap_or("*"), v)) };
            if !ok { return Err("UPDATE_UNRESOLVED") }
        }
    }
    // What nothing needs any more goes.
    let mut used: BTreeSet<(String, String)> = BTreeSet::new();
    let mut walk: Vec<(String, String)> = packs.iter().filter(|p| p.source.is_none()).map(|p| (p.name.clone(), p.version.clone())).collect();
    while let Some(k) = walk.pop() { if used.insert(k.clone()) { if let Some(at) = lock.find(&k.0, &k.1) { walk.extend(lock.packs[at].deps.iter().cloned()) } } }
    lock.packs.retain(|p| used.contains(&(p.name.clone(), p.version.clone())));
    fresh.retain(|f| used.contains(f));
    let (mut notes, mut runs, mut licences) = (Vec::new(), Vec::new(), Vec::new());
    for (n, v) in &fresh {
        if (net.stop)() { return Err("CANCELLED") }
        let m = net.release(n, v)?;
        let (status, file) = (net.fetch)(&format!("https://static.crates.io/crates/{n}/{n}-{}.crate", v.replace('+', "%2B")), None)?;
        if status != 200 || file["sha256"].is_null() { return Err("CHECK_SERVICE_UNREACHABLE") }
        if file["sha256"] != m["cksum"] { return Err("UPDATE_UNVERIFIED_FILE") }
        if file["runs"] == true { runs.push(format!("{n} {v}")) }
        licences.push((n.clone(), file["license"].as_str().unwrap_or("?").to_owned()));
        let pad = |t: &str| version(&t.split('.').chain(["0", "0"]).take(3).collect::<Vec<_>>().join("."));
        if let (Some(have), Some(need)) = (rust.as_deref().and_then(pad), m["rust_version"].as_str().and_then(pad)) { if order(&need, &have).is_gt() { notes.push(json!({"kind":"rust","package":n,"wants":m["rust_version"]})) } }
    }
    let mut changed: Vec<Value> = fresh.iter().map(|(n, v)| json!({"name":n,"version":v,"ecosystem":"crates.io"})).collect();
    for p in &before { if lock.find(&p.name, &p.version).is_none() && !fresh.iter().any(|f| f.0 == p.name) { changed.push(json!({"name":p.name,"version":null})) } }
    let text = lock.text();
    Lock::read(&text)?;
    Ok(Plan { manifest: after, lock: text, changed, notes, runs, licences })
}
/// Looks into a crate file: its checksum, its licence, and whether building it runs its code.
pub(super) fn inside(bytes: &[u8]) -> Value {
    use std::io::Read;
    let mut tar = Vec::new();
    let read = flate2::read::GzDecoder::new(bytes).take(64 << 20).read_to_end(&mut tar);
    let (mut at, mut build, mut manifest) = (0, false, String::new());
    while read.is_ok() && at + 512 <= tar.len() && tar[at] != 0 {
        let part = |a: usize, b: usize| String::from_utf8_lossy(&tar[at + a..at + b]).trim_end_matches('\0').trim().to_owned();
        let (name, size) = (part(0, 100), usize::from_str_radix(part(124, 136).trim_end_matches('\0').trim(), 8).unwrap_or(usize::MAX));
        let Some(end) = size.checked_add(at + 512).filter(|e| *e <= tar.len()) else { break };
        let own = name.split_once('/').map_or("", |x| x.1);
        if own == "build.rs" { build = true }
        if own == "Cargo.toml" { manifest = String::from_utf8_lossy(&tar[at + 512..end]).into_owned() }
        at = at + 512 + size.div_ceil(512) * 512;
    }
    if manifest.is_empty() { return Value::Null }
    let line = |k: &str| manifest.lines().find(|l| l.split('=').next().map(str::trim) == Some(k)).map(str::to_owned);
    let off = line("build").is_some_and(|l| l.contains("false"));
    let runs = !off && (build || line("build").is_some()) || line("proc-macro").or_else(|| line("proc_macro")).is_some_and(|l| l.contains("true"));
    json!({"sha256":super::files::sha(bytes),"runs":runs,"license":line("license").and_then(|l| quoted(&l, "license").map(|(a, b)| l[a..b].to_owned()))})
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(in super::super) fn sum(name: &str, v: &str) -> String { super::super::files::sha(format!("{name}{v}").as_bytes()) }
    /// A made-up index. `macro` runs code while building.
    pub(in super::super) fn index(url: &str, body: Option<&Value>) -> R<(u16, Value)> {
        if let Some(b) = body { return Ok((200, json!({"results":b["queries"].as_array().unwrap().iter().map(|q| if q["package"]["name"] == "weak" { assert_eq!(q["package"]["ecosystem"], "crates.io"); json!({"vulns":[{"id":"X"}]}) } else { json!({}) }).collect::<Vec<_>>()}))) }
        let v = |name: &str, v: &str, deps: Value, features: Value| json!({"name":name,"vers":v,"deps":deps,"cksum":sum(name, v),"features":features,"yanked":v == "1.9.0"});
        let dep = |name: &str, req: &str, optional: bool| json!({"name":name,"req":req,"features":[],"optional":optional,"default_features":true,"target":null,"kind":"normal"});
        if let Some(file) = url.strip_prefix("https://static.crates.io/crates/") {
            let (name, rest) = file.split_once('/').unwrap();
            let ver = rest.strip_prefix(&format!("{name}-")).unwrap().strip_suffix(".crate").unwrap();
            return Ok((200, json!({"sha256":if name == "forged" { sum("x", "y") } else { sum(name, ver) },"runs":name == "macro","license":"MIT"})));
        }
        Ok((200, match url.rsplit('/').next().unwrap() {
            "list" => json!([v("list", "1.0.0", json!([dep("tiny", "^0.1", false)]), json!({})), v("list", "1.4.0", json!([dep("tiny", "^0.2", false), dep("extra", "1", true), dep("dates", "1", true)]), json!({"default":["dep:extra"],"time":["dep:dates"]})), v("list", "1.9.0", json!([]), json!({})), v("list", "2.0.0", json!([]), json!({}))]),
            "tiny" => json!([v("tiny", "0.1.5", json!([]), json!({})), v("tiny", "0.2.1", json!([]), json!({}))]),
            "extra" => json!([v("extra", "1.2.0", json!([]), json!({}))]),
            "dates" => json!([v("dates", "1.0.0", json!([]), json!({}))]),
            "user" => json!([v("user", "1.0.0", json!([dep("list", "^1.0", false)]), json!({}))]),
            n @ ("weak" | "macro" | "forged") => json!([v(n, "1.0.0", json!([]), json!({}))]),
            _ => return Ok((404, Value::Null)),
        }))
    }
    pub(in super::super) const MANIFEST: &str = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[dependencies]\n# The list.\nlist = { version = \"1.0\", features = [\"time\"] }\nuser = \"1\"\n\n[profile.dev]\nopt-level = 1\n";
    pub(in super::super) fn locked() -> String {
        let p = |n: &str, v: &str, deps: &str| format!("[[package]]\nname = \"{n}\"\nversion = \"{v}\"\nsource = \"{SOURCE}\"\nchecksum = \"{}\"\n{deps}", sum(n, v));
        ["# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n".to_owned(), p("list", "1.0.0", "dependencies = [\n \"tiny\",\n]\n"), "[[package]]\nname = \"shop\"\nversion = \"0.1.0\"\ndependencies = [\n \"list\",\n \"user\",\n]\n".into(), p("tiny", "0.1.5", ""), p("user", "1.0.0", "dependencies = [\n \"list\",\n]\n")].join("\n")
    }
    fn go(name: &str, to: &str, req: &str) -> R<Plan> { plan(MANIFEST, &locked(), name, to, req, false, &mut Net::new(&index, &|| false)) }
    #[test]
    fn what_another_package_switches_on_stays_on() {
        // Seen with the real `url` and `cookie_store`: Cargo wanted another lock file.
        let net = |url: &str, body: Option<&Value>| { let mut r = index(url, body)?; if url.ends_with("/user") { r.1[0]["features"] = json!({"default":["dated"],"dated":["list/time"]}) } Ok(r) };
        let quiet = MANIFEST.replace(", features = [\"time\"]", "");
        let with = |f: &dyn Fn(&str, Option<&Value>) -> R<(u16, Value)>| plan(&quiet, &locked(), "list", "1.4.0", "1.4.0", false, &mut Net::new(f, &|| false)).unwrap().lock;
        assert!(with(&net).contains("\"dates\"") && !with(&index).contains("\"dates\""));
    }
    #[test]
    fn a_new_cargo_lock_fits_together_and_every_file_is_checked() {
        let p = go("list", "1.4.0", "1.4.0").unwrap();
        assert_eq!(p.manifest, MANIFEST.replace("\"1.0\"", "\"1.4.0\""));
        let names: Vec<String> = p.changed.iter().map(|c| format!("{} {}", c["name"].as_str().unwrap(), c["version"].as_str().unwrap_or("-"))).collect();
        // The asked feature, the usual one and the moved package are all there; the old ones are gone.
        assert_eq!(names, ["dates 1.0.0", "extra 1.2.0", "list 1.4.0", "tiny 0.2.1"]);
        assert!(p.lock.contains("dependencies = [\n \"dates\",\n \"extra\",\n \"tiny\",\n]") && !p.lock.contains("0.1.5"));
        // Another main version stands beside the old one that `user` still needs.
        let p = go("list", "2.0.0", "2.0.0").unwrap();
        assert!(p.lock.contains(" \"list 2.0.0\",\n \"user\",") && p.lock.contains(" \"list 1.0.0\",\n]"), "{}", p.lock);
        assert_eq!(go("list", "1.9.0", "1.9.0").err(), Some("UPDATE_UNRESOLVED"), "withdrawn by its author");
        assert_eq!(go("forged", "1.0.0", "1.0.0").err(), Some("UPDATE_UNVERIFIED_FILE"));
        assert_eq!(go("macro", "1.0.0", "1.0.0").unwrap().runs, ["macro 1.0.0"]);
        assert_eq!(go("missing", "1.0.0", "1.0.0").err(), Some("UPDATE_NOT_PUBLIC"));
        assert!(Lock::read(&locked().replace("version = 4", "version = 2")).is_err());
        assert_eq!(Lock::read(&locked().replace('\n', "\r\n")).unwrap().text(), locked().replace('\n', "\r\n"));
    }
    #[test]
    fn manifests_are_read_and_changed_in_place() {
        let t = "[package]\nname = \"a\"\n[dependencies]\na = \"1\"\nb = { version = \"2\", default-features = false,\n  features = [\"x\"] }\nc = { path = \"../c\" }\nd = { git = \"https://x\", version = \"1\" }\ne.workspace = true\n[dependencies.f]\nversion = \"3\"\nfeatures = [\"y\", \"z\"]\n[target.'cfg(windows)'.dev-dependencies]\ng = '0.4'\n[features]\nh = [\"b\"]\n";
        let w = wanted(t);
        assert_eq!(w.iter().map(|w| format!("{} {} {} {} {:?}", w.name, w.req, w.dev, w.default, w.features)).collect::<Vec<_>>(), ["a 1 false true []", "b 2 false false [\"x\"]", "f 3 false true [\"y\", \"z\"]", "g 0.4 true true []"]);
        assert!(w.iter().all(|w| &t[w.at.0..w.at.1] == w.req));
        assert_eq!(changed_manifest("[dependencies]\na = \"1\"\nc = \"1\"\n\n[x]\n", "b", "2.0", false).unwrap(), "[dependencies]\na = \"1\"\nb = \"2.0\"\nc = \"1\"\n\n[x]\n");
        assert_eq!(changed_manifest("[package]\n", "b", "2.0", true).unwrap(), "[package]\n\n[dev-dependencies]\nb = \"2.0\"\n");
        assert!(fits("1.2", "1.9.0") && !fits("1.2", "2.0.0") && fits(">=1, <1.5", "1.4.0") && !fits("=1.4.0", "1.4.1") && fits("0.3", "0.3.9") && !fits("0.3", "0.4.0"));
    }
    #[test]
    fn a_crate_file_tells_whether_building_runs_its_code() {
        use std::io::Write;
        let pack = |files: &[(&str, &str)]| {
            let mut tar = Vec::new();
            for (n, t) in files { let mut h = [0u8; 512]; h[..n.len()].copy_from_slice(n.as_bytes()); let s = format!("{:011o}\0", t.len()); h[124..136].copy_from_slice(s.as_bytes()); tar.extend(h); tar.extend(t.as_bytes()); tar.resize(tar.len().div_ceil(512) * 512, 0); }
            tar.resize(tar.len() + 1024, 0);
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            z.write_all(&tar).unwrap(); z.finish().unwrap()
        };
        let toml = "[package]\nname = \"a\"\nlicense = \"MIT\"\n";
        let plain = inside(&pack(&[("a-1/Cargo.toml", toml), ("a-1/src/build.rs", "")]));
        assert_eq!((plain["runs"].clone(), plain["license"].clone()), (json!(false), json!("MIT")));
        for f in [vec![("a-1/Cargo.toml", toml), ("a-1/build.rs", "")], vec![("a-1/Cargo.toml", "[lib]\nproc-macro = true\n")]] { assert_eq!(inside(&pack(&f))["runs"], true) }
        assert_eq!(inside(b"not a file"), Value::Null);
    }
}
