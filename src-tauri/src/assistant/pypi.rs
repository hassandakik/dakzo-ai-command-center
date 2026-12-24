//! Updates or adds one Python package in a requirements file with exact
//! versions, as pip and pip-tools use it. Nothing is run and pip is not
//! needed: what a package needs comes from the public index, and versions
//! that could only be installed by running their own code are refused.
use super::{checks::Fetch, store::R};
use serde_json::{json, Value};
use std::{cmp::Ordering, collections::{BTreeMap, BTreeSet, VecDeque}};

/// Python's order of versions as one comparable value.
pub(super) type Key = (u64, Vec<u64>, (i8, u64), i64, (i8, u64));
pub(super) fn key(text: &str) -> Option<Key> {
    let t = text.trim().to_ascii_lowercase();
    let t = t.trim_start_matches('v').split('+').next()?.replace(['-', '_'], ".");
    let (epoch, t) = t.split_once('!').map_or((0, t.as_str()), |(e, r)| (e.parse().unwrap_or(0), r));
    let cut = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let mut release: Vec<u64> = t[..cut].trim_matches('.').split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    while release.len() > 1 && release.last() == Some(&0) { release.pop(); }
    let (mut pre, mut post, mut dev) = (None, None, None);
    let mut rest = t[cut..].trim_start_matches('.');
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let (word, tail) = rest.split_at(end);
        let tail = tail.trim_start_matches('.');
        let n = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        let number = tail[..n].parse().unwrap_or(0);
        match word { "a" | "alpha" => pre = Some((0, number)), "b" | "beta" => pre = Some((1, number)), "rc" | "c" | "pre" | "preview" => pre = Some((2, number)), "post" | "rev" | "r" => post = Some(number), "dev" => dev = Some(number), _ => return None }
        rest = tail[n..].trim_start_matches('.');
    }
    let last = pre.unwrap_or(if post.is_none() && dev.is_some() { (-1, 0) } else { (9, 0) });
    Some((epoch, release, last, post.map_or(-1, |n: u64| n as i64), dev.map_or((1, 0), |n| (0, n))))
}
fn early(k: &Key) -> bool { k.2.0 < 9 || k.4.0 == 0 }
/// `>=1.2,<2`, `==1.*`, `~=1.4`, `!=1.5`. Anything unreadable gives `None`.
pub(super) fn meets(spec: &str, v: &str) -> Option<bool> {
    let (have, mut all) = (key(v)?, true);
    for s in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let op: String = s.chars().take_while(|c| "=<>!~".contains(*c)).collect();
        let to = s[op.len()..].trim();
        if op == "===" { all &= to == v; continue }
        if let Some(start) = to.strip_suffix(".*") {
            let want = key(start)?;
            let full: Vec<u64> = start.split('!').next_back()?.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
            let hit = have.0 == want.0 && (0..full.len()).all(|n| have.1.get(n).copied().unwrap_or(0) == full[n]);
            all &= match op.as_str() { "==" => hit, "!=" => !hit, _ => return None };
            continue;
        }
        let want = key(to)?;
        let o = have.cmp(&want);
        all &= match op.as_str() {
            "==" => o.is_eq(), "!=" => o.is_ne(), ">=" => o.is_ge(), "<=" => o.is_le(),
            ">" => o.is_gt() && !(have.1 == want.1 && have.3 > want.3 && want.3 < 0), "<" => o.is_lt() && !(have.1 == want.1 && early(&have) && !early(&want)),
            "~=" => { let n = to.split('!').next_back()?.split('.').take_while(|p| p.chars().all(|c| c.is_ascii_digit())).count(); if n < 2 { return None } let base: Vec<u64> = to.split('!').next_back()?.split('.').take(n - 1).map(|p| p.parse().ok()).collect::<Option<_>>()?; o.is_ge() && (0..base.len()).all(|i| have.1.get(i).copied().unwrap_or(0) == base[i]) }
            _ => return None,
        };
    }
    Some(all)
}
pub(super) fn plain(name: &str) -> String { let mut out = String::new(); for c in name.trim().chars() { let c = if "-_.".contains(c) { '-' } else { c.to_ascii_lowercase() }; if c != '-' || !out.ends_with('-') { out.push(c) } } out }
/// Name, extras, version part and condition of one requirement.
#[derive(Clone, Debug, PartialEq, Default)]
pub(super) struct Need { pub name: String, shown: String, extras: Vec<String>, pub spec: String, marker: String }
pub(super) fn need(line: &str) -> Option<Need> {
    let (head, marker) = line.split_once(';').map_or((line, ""), |(a, b)| (a, b.trim()));
    let head = head.trim();
    let end = head.find(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c))).unwrap_or(head.len());
    let (shown, mut rest) = (head[..end].to_owned(), head[end..].trim());
    if shown.is_empty() || rest.starts_with('@') { return None }
    let mut extras = Vec::new();
    if let Some(r) = rest.strip_prefix('[') { let (e, r) = r.split_once(']')?; extras = e.split(',').map(plain).filter(|e| !e.is_empty()).collect(); rest = r.trim() }
    let spec = rest.trim_start_matches('(').trim_end_matches(')').split_whitespace().collect::<String>();
    if !spec.is_empty() && !spec.starts_with(['=', '<', '>', '!', '~']) { return None }
    Some(Need { name: plain(&shown), shown, extras, spec, marker: marker.into() })
}
/// Whether a condition holds: yes, no, or not known on this computer.
fn holds(marker: &str, extras: &[String], python: Option<&str>) -> Option<bool> {
    fn split<'a>(t: &'a str, word: &str) -> Option<(&'a str, &'a str)> {
        let (mut deep, mut quote) = (0, None);
        for (i, c) in t.char_indices() {
            match (quote, c) { (Some(q), c) if c == q => quote = None, (Some(_), _) => {} (None, '"' | '\'') => quote = Some(c), (None, '(') => deep += 1, (None, ')') => deep -= 1, _ if deep == 0 && t[i..].starts_with(word) => return Some((&t[..i], &t[i + word.len()..])), _ => {} }
        }
        None
    }
    let t = marker.trim();
    if t.is_empty() { return Some(true) }
    if let Some((a, b)) = split(t, " or ") { let (a, b) = (holds(a, extras, python), holds(b, extras, python)); return if a == Some(true) || b == Some(true) { Some(true) } else if a == Some(false) { b } else if b == Some(false) { a } else { None } }
    if let Some((a, b)) = split(t, " and ") { let (a, b) = (holds(a, extras, python), holds(b, extras, python)); return if a == Some(false) || b == Some(false) { Some(false) } else if a == Some(true) { b } else if b == Some(true) { a } else { None } }
    if let Some(i) = t.strip_prefix('(').and_then(|t| t.strip_suffix(')')) { return holds(i, extras, python) }
    let at = t.find(['=', '<', '>', '!', '~'])?;
    let op: String = t[at..].chars().take_while(|c| "=<>!~".contains(*c)).collect();
    let (left, right) = (t[..at].trim(), t[at + op.len()..].trim());
    let value = right.trim_matches(['"', '\'']);
    match left { "extra" => Some((op == "==") == extras.contains(&plain(value))), "python_version" | "python_full_version" => { let p = python?; let p = if left == "python_version" { p.split('.').take(2).collect::<Vec<_>>().join(".") } else { p.to_owned() }; meets(&format!("{op}{value}"), &p) } _ => None }
}

/// One entry of the file with everything that belongs to it.
#[derive(Clone)]
struct Entry { need: Option<Need>, pin: Option<String>, text: String, tail: String }
pub(super) struct Pins { crlf: bool, entries: Vec<Entry>, hashes: bool, via: bool }
impl Pins {
    pub(super) fn read(text: &str) -> R<Self> {
        let (crlf, text) = (text.contains("\r\n"), text.replace("\r\n", "\n"));
        let mut entries: Vec<Entry> = Vec::new();
        let mut open = false;
        for line in text.split_inclusive('\n') {
            let l = line.trim();
            if open { let e = entries.last_mut().ok_or("UPDATE_PIP_FORMAT")?; e.text.push_str(line); open = l.ends_with('\\'); continue }
            if (l.starts_with('#') && line.starts_with([' ', '\t'])) && entries.last().is_some_and(|e| e.need.is_some()) { if let Some(e) = entries.last_mut() { e.tail.push_str(line) } continue }
            if l.is_empty() || l.starts_with('#') { entries.push(Entry { need: None, pin: None, text: line.into(), tail: String::new() }); continue }
            // Another index may hold private packages with these names; other files are not followed.
            if l.starts_with('-') { if ["--index-url", "-i ", "--extra-index-url", "--find-links", "-f "].iter().any(|o| l.starts_with(o)) && !l.contains("https://pypi.org/simple") { return Err("UPDATE_NOT_PUBLIC") } if ["-r", "--requirement", "-c", "--constraint"].iter().any(|o| l.starts_with(o)) { return Err("UPDATE_PIP_FORMAT") } entries.push(Entry { need: None, pin: None, text: line.into(), tail: String::new() }); open = l.ends_with('\\'); continue }
            open = l.ends_with('\\');
            let need = need(l.split(" #").next().unwrap_or("").split("--hash").next().unwrap_or("").trim_end_matches(['\\', ' ']));
            let pin = need.as_ref().and_then(|n| n.spec.strip_prefix("==")).filter(|v| !v.contains(['*', ',', '='])).map(str::to_owned);
            if need.is_some() && pin.is_none() { return Err("UPDATE_PIP_NOT_PINNED") }
            entries.push(Entry { need, pin, text: line.into(), tail: String::new() });
        }
        Ok(Self { crlf, hashes: entries.iter().any(|e| e.text.contains("--hash=")), via: entries.iter().any(|e| e.tail.contains("# via")), entries })
    }
    fn text(&self) -> String { let t: String = self.entries.iter().map(|e| format!("{}{}", e.text, e.tail)).collect(); if self.crlf { t.replace('\n', "\r\n") } else { t } }
    pub(super) fn all(&self) -> Vec<(String, String)> { self.entries.iter().filter_map(|e| Some((e.need.as_ref()?.name.clone(), e.pin.clone()?))).collect() }
    fn at(&self, name: &str) -> Option<usize> { self.entries.iter().position(|e| e.need.as_ref().is_some_and(|n| n.name == name)) }
}
/// Names the owner asked for, from `requirements.in`.
pub(super) fn asked(text: &str) -> Vec<Need> { text.lines().filter_map(|l| need(l.split(" #").next().unwrap_or("").trim())).filter(|n| !n.name.is_empty()).collect() }

pub(super) struct Net<'a> { pub fetch: Fetch<'a>, pub stop: &'a dyn Fn() -> bool, known: BTreeMap<String, Value> }
impl<'a> Net<'a> {
    pub(super) fn new(fetch: Fetch<'a>, stop: &'a dyn Fn() -> bool) -> Self { Self { fetch, stop, known: BTreeMap::new() } }
    fn ask(&mut self, path: String) -> R<Value> {
        if let Some(v) = self.known.get(&path) { return Ok(v.clone()) }
        if (self.stop)() { return Err("CANCELLED") }
        if !path.chars().all(|c| c.is_ascii_alphanumeric() || "-_./!+".contains(c)) || path.contains("..") || path.starts_with('/') { return Err("UPDATE_NOT_PUBLIC") }
        let (status, v) = (self.fetch)(&format!("https://pypi.org/pypi/{path}/json"), None)?;
        if status == 404 { return Err("UPDATE_NOT_PUBLIC") }
        if status != 200 || !v["info"].is_object() { return Err("CHECK_SERVICE_UNREACHABLE") }
        self.known.insert(path, v.clone());
        Ok(v)
    }
    fn release(&mut self, name: &str, v: &str) -> R<Value> { self.ask(format!("{name}/{v}")) }
    /// Versions between now and the newest, for when that one does not fit.
    pub(super) fn between(&mut self, name: &str, now: &str) -> R<Vec<String>> {
        let v = self.ask(name.to_owned())?;
        let Some(old) = key(now) else { return Ok(vec![]) };
        let mut all: Vec<_> = v["releases"].as_object().into_iter().flatten().filter(|(_, f)| f.as_array().is_some_and(|f| f.iter().any(|f| f["yanked"] != true && f["packagetype"] == "bdist_wheel"))).filter_map(|(n, _)| Some((key(n)?, n))).filter(|(k, _)| !early(k) && *k > old).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(super::updates::middle(&all.into_iter().filter_map(|(_, n)| Some((major(n)?, n.clone()))).collect::<Vec<_>>(), major(now)))
    }
    /// The newest version all of these accept that can be installed without running code.
    pub(super) fn newest(&mut self, name: &str, specs: &[String]) -> R<Option<String>> {
        let v = self.ask(name.to_owned())?;
        let early_ok = specs.iter().any(|s| s.split(',').any(|p| key(p.trim_start_matches(['=', '<', '>', '!', '~'])).is_some_and(|k| early(&k))));
        Ok(v["releases"].as_object().into_iter().flatten().filter(|(_, f)| f.as_array().is_some_and(|f| f.iter().any(|f| f["yanked"] != true && f["packagetype"] == "bdist_wheel"))).filter_map(|(n, _)| Some((key(n)?, n))).filter(|(k, n)| (early_ok || !early(k)) && specs.iter().all(|s| meets(s, n) == Some(true))).max_by(|a, b| a.0.cmp(&b.0)).map(|(_, n)| n.clone()))
    }
}
pub(super) struct Plan { pub asked: Option<String>, pub pins: String, pub changed: Vec<Value>, pub notes: Vec<Value>, pub licences: Vec<(String, String)>, pub sealed: bool }
/// The owner's own list with this package at the new version.
fn changed_list(text: &str, name: &str, to: &str) -> R<String> {
    let crlf = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if let Some(at) = lines.iter().position(|l| need(l.split(" #").next().unwrap_or("")).is_some_and(|n| n.name == name)) {
        let n = need(lines[at].split(" #").next().unwrap_or("")).ok_or("UPDATE_UNRESOLVED")?;
        if meets(&n.spec, to) == Some(true) { return Ok(text.into()) }
        if n.spec.contains(',') { return Err("UPDATE_UNRESOLVED") }
        let old = n.spec.trim_start_matches(['=', '<', '>', '!', '~']);
        let new = if n.spec.starts_with("==") || n.spec.starts_with("~=") { lines[at].replacen(old, to, 1) } else { return Err("UPDATE_UNRESOLVED") };
        lines[at] = new;
    } else {
        let sorted = lines.iter().all(|l| need(l).is_some()) && lines.is_sorted_by_key(|l| l.to_lowercase());
        let spot = if sorted { lines.iter().position(|l| l.to_lowercase().as_str() > name).unwrap_or(lines.len()) } else { lines.len() };
        lines.insert(spot, format!("{name}>={to}"));
    }
    Ok(lines.join(crlf) + crlf)
}
fn licence(info: &Value) -> String {
    if let Some(l) = info["license_expression"].as_str().filter(|l| !l.is_empty()) { return l.into() }
    let class = info["classifiers"].as_array().into_iter().flatten().filter_map(Value::as_str).find_map(|c| c.strip_prefix("License :: OSI Approved :: ")).unwrap_or("");
    for (c, l) in [("MIT License", "MIT"), ("Apache Software License", "Apache-2.0"), ("BSD License", "BSD-3-Clause"), ("ISC License (ISCL)", "ISC"), ("The Unlicense (Unlicense)", "Unlicense")] { if class == c { return l.into() } }
    if !class.is_empty() { return class.into() }
    match info["license"].as_str().unwrap_or("").trim() { "" => "?".into(), "Apache 2.0" | "Apache License 2.0" | "Apache Software License" => "Apache-2.0".into(), "BSD" | "BSD-3" => "BSD-3-Clause".into(), "MIT License" => "MIT".into(), l => super::files::clip(l.lines().next().unwrap_or("?"), 60) }
}
pub(super) fn plan(asked_text: Option<&str>, text: &str, goals: &[(String, String)], python: Option<&str>, net: &mut Net) -> R<Plan> {
    let mut list = asked_text.map(str::to_owned);
    for (name, to) in goals { list = list.map(|t| changed_list(&t, &plain(name), to)).transpose()? }
    settle(list, text, goals, python, net)
}
/// Packages of the list that ask for `name`, with what they accept.
fn users(pins: &Pins, name: &str, net: &mut Net) -> R<Vec<(String, String)>> {
    let mut out = Vec::new();
    for (n, v) in pins.all() { if n == name { continue } for d in net.release(&n, &v)?["info"]["requires_dist"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(need) { if d.name == name && !d.marker.contains("extra") { out.push((n.clone(), d.spec)) } } }
    Ok(out)
}
/// Lifts a package that came along with others; the owner's own list stays.
pub(super) fn lift(asked_text: Option<&str>, text: &str, name: &str, safe: &str, python: Option<&str>, net: &mut Net) -> R<Plan> {
    let name = plain(name);
    let mut specs: Vec<String> = users(&Pins::read(text)?, &name, net)?.into_iter().map(|u| u.1).collect();
    specs.push(format!(">={safe}"));
    let to = net.newest(&name, &specs)?.ok_or("UPDATE_UNRESOLVED")?;
    settle(asked_text.map(str::to_owned), text, &[(name, to)], python, net)
}
/// Packages of the owner's own list that lead to `name`.
pub(super) fn leads(asked_text: &str, text: &str, name: &str, net: &mut Net) -> R<Vec<String>> {
    let (pins, name) = (Pins::read(text)?, plain(name));
    let (mut seen, mut walk) = (BTreeSet::from([name.clone()]), vec![name.clone()]);
    while let Some(n) = walk.pop() { for (u, _) in users(&pins, &n, net)? { if seen.insert(u.clone()) { walk.push(u) } } }
    Ok(asked(asked_text).into_iter().map(|n| n.name).filter(|n| *n != name && seen.contains(n)).collect())
}
fn settle(list: Option<String>, text: &str, goals: &[(String, String)], python: Option<&str>, net: &mut Net) -> R<Plan> {
    let mut pins = Pins::read(text)?;
    let goals: Vec<(String, String)> = goals.iter().map(|(n, v)| (plain(n), v.clone())).collect();
    let direct = list.as_deref().map(asked).unwrap_or_default();
    let before: BTreeMap<String, String> = pins.all().into_iter().collect();
    let mut now = before.clone();
    // Extras somebody asked for, by package.
    let mut extras: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for n in direct.iter().chain(pins.entries.iter().filter_map(|e| e.need.as_ref())) { extras.entry(n.name.clone()).or_default().extend(n.extras.iter().cloned()) }
    now.extend(goals.iter().cloned());
    let of = |net: &mut Net, n: &str, v: &str, extras: &BTreeMap<String, BTreeSet<String>>| -> R<Vec<(Need, bool)>> {
        let m = net.release(n, v)?;
        let on: Vec<String> = extras.get(n).into_iter().flatten().cloned().collect();
        Ok(m["info"]["requires_dist"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(need).filter_map(|x| match holds(&x.marker, &on, python) { Some(false) => None, Some(true) => Some((x, true)), None => Some((x, false)) }).collect())
    };
    let (mut open, mut turns, mut markers) = (goals.iter().map(|g| g.0.clone()).collect::<VecDeque<_>>(), 0, BTreeMap::<String, String>::new());
    if now.len() > 300 { return Err("UPDATE_TOO_LARGE") }
    while let Some(n) = open.pop_front() {
        turns += 1;
        if turns > 400 { return Err("UPDATE_TOO_LARGE") }
        let v = now.get(&n).cloned().ok_or("UPDATE_UNRESOLVED")?;
        for (d, sure) in of(net, &n, &v, &extras)? {
            let set = extras.entry(d.name.clone()).or_default();
            let more = d.extras.iter().any(|e| !set.contains(e));
            set.extend(d.extras.iter().cloned());
            let have = now.get(&d.name).cloned();
            if have.as_deref().is_some_and(|h| meets(&d.spec, h) == Some(true)) { if more { open.push_back(d.name) } continue }
            // Everyone who needs it must be able to live with the new version.
            let mut specs: Vec<String> = direct.iter().filter(|x| x.name == d.name).map(|x| x.spec.clone()).collect();
            if goals.iter().any(|g| g.0 == d.name) { return Err("UPDATE_UNRESOLVED") }
            for (o, ov) in now.clone() { for (x, _) in of(net, &o, &ov, &extras)? { if x.name == d.name { specs.push(x.spec) } } }
            let pick = net.newest(&d.name, &specs)?.ok_or("UPDATE_UNRESOLVED")?;
            if have.is_none() && !sure && !d.marker.contains("extra") { markers.insert(d.name.clone(), d.marker.clone()); }
            now.insert(d.name.clone(), pick);
            open.push_back(d.name);
        }
    }
    // The whole list must fit, not only what changed.
    let mut needed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // A list may name only some packages; what it leaves out was so before.
    let mut left_out = BTreeSet::new();
    for (n, v) in &now { for (d, sure) in of(net, n, v, &extras)? { match now.get(&d.name) { Some(h) if meets(&d.spec, h) == Some(true) => { needed.entry(d.name).or_default().insert(n.clone()); } None if !sure => {} None if before.get(n) == Some(v) => { left_out.insert(d.name); } _ => return Err("UPDATE_UNRESOLVED") } } }
    if !left_out.is_empty() && pins.hashes { return Err("UPDATE_UNRESOLVED") }
    for d in &direct { if now.get(&d.name).is_some_and(|h| meets(&d.spec, h) != Some(true)) { return Err("UPDATE_UNRESOLVED") } }
    // Without the owner's own list nobody can tell what is no longer needed.
    if list.is_some() {
        let (mut used, mut walk) = (BTreeSet::new(), direct.iter().map(|d| d.name.clone()).collect::<Vec<_>>());
        while let Some(n) = walk.pop() { if now.contains_key(&n) && used.insert(n.clone()) { walk.extend(needed.iter().filter(|(_, by)| by.contains(&n)).map(|(d, _)| d.clone())) } }
        now.retain(|n, _| used.contains(n));
    }
    let (mut changed, mut notes, mut licences) = (Vec::new(), Vec::new(), Vec::new());
    if !left_out.is_empty() { notes.push(json!({"kind":"left_out","package":left_out.into_iter().collect::<Vec<_>>().join(", "),"wants":""})) }
    for (n, v) in now.iter().filter(|(n, v)| before.get(*n) != Some(v)) {
        if changed.len() > 150 { return Err("UPDATE_TOO_LARGE") }
        let m = net.release(n, v)?;
        let good: Vec<&Value> = m["urls"].as_array().into_iter().flatten().filter(|u| u["yanked"] != true).collect();
        if !good.iter().any(|u| u["packagetype"] == "bdist_wheel") { return Err(if good.is_empty() { "UPDATE_UNRESOLVED" } else { "UPDATE_INSTALL_SCRIPT" }) }
        let mut sums: Vec<&str> = good.iter().filter_map(|u| u["digests"]["sha256"].as_str()).filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())).collect();
        if sums.len() != good.len() || good.iter().any(|u| !u["url"].as_str().is_some_and(|u| u.starts_with("https://files.pythonhosted.org/"))) { return Err("UPDATE_UNVERIFIED_FILE") }
        sums.sort_unstable();
        if let (Some(want), Some(p)) = (m["info"]["requires_python"].as_str().filter(|w| !w.is_empty()), python) { if meets(want, p) == Some(false) { notes.push(json!({"kind":"python","package":n,"wants":want})) } }
        licences.push((n.clone(), licence(&m["info"])));
        let at = pins.at(n);
        let old = at.and_then(|i| pins.entries[i].need.clone()).unwrap_or_else(|| Need { name: n.clone(), shown: n.clone(), marker: markers.get(n).cloned().unwrap_or_default(), ..Default::default() });
        let mut head = format!("{}{}=={v}", old.shown, if old.extras.is_empty() { String::new() } else { format!("[{}]", old.extras.join(",")) });
        if !old.marker.is_empty() { head.push_str(&format!(" ; {}", old.marker)) }
        if pins.hashes { for s in &sums { head.push_str(&format!(" \\\n    --hash=sha256:{s}")) } }
        head.push('\n');
        match at {
            Some(i) => pins.entries[i].text = head,
            None => {
                let by = needed.get(n).map(|b| b.iter().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_else(|| "-r requirements.in".into());
                let e = Entry { need: Some(old), pin: Some(v.clone()), text: head, tail: if pins.via { format!("    # via {by}\n") } else { String::new() } };
                if let Some(l) = pins.entries.last_mut() { if !l.text.ends_with('\n') { l.text.push('\n') } }
                let spot = pins.entries.iter().position(|x| x.need.as_ref().is_some_and(|x| x.name > *n)).unwrap_or(pins.entries.len());
                pins.entries.insert(spot, e);
            }
        }
        changed.push(json!({"name":n,"version":v,"ecosystem":"PyPI"}));
    }
    for n in before.keys().filter(|n| !now.contains_key(*n)) { changed.push(json!({"name":n,"version":null})); if let Some(i) = pins.at(n) { pins.entries.remove(i); } }
    let text = pins.text();
    if Pins::read(&text)?.all().into_iter().collect::<BTreeMap<_, _>>() != now { return Err("UPDATE_PIP_FORMAT") }
    Ok(Plan { asked: list, sealed: pins.hashes, pins: text, changed, notes, licences })
}
/// Order of two versions, for showing what is newer.
pub(super) fn newer(a: &str, b: &str) -> bool { key(a).zip(key(b)).is_some_and(|(a, b)| a.cmp(&b) == Ordering::Greater) }
pub(super) fn major(v: &str) -> Option<(u64, u64)> { key(v).map(|k| if k.1[0] == 0 { (0, k.1.get(1).copied().unwrap_or(0)) } else { (k.1[0], 0) }) }

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    fn sha(t: &str) -> String { super::super::files::sha(t.as_bytes()) }
    pub(in super::super) fn index(url: &str, body: Option<&Value>) -> R<(u16, Value)> {
        if let Some(b) = body { return Ok((200, json!({"results":b["queries"].as_array().unwrap().iter().map(|q| if q["package"]["name"] == "weak" { json!({"vulns":[{"id":"X"}]}) } else { json!({}) }).collect::<Vec<_>>()}))) }
        let all: &[(&str, &str, &[&str], bool)] = &[("web", "1.0", &["parts>=1,<2"], true), ("web", "2.0", &["parts>=2", "colour ; sys_platform == \"win32\"", "speed>=1 ; extra == \"fast\"", "old ; python_version < \"3.8\""], true), ("web", "3.0rc1", &[], true), ("parts", "1.5", &[], true), ("parts", "2.1.post1", &[], true), ("parts", "2.0", &[], true), ("colour", "0.4", &[], true), ("speed", "1.1", &[], true), ("other", "1.0", &["parts<2"], true), ("sdist", "1.0", &[], false), ("weak", "1.0", &[], true)];
        let path = url.strip_prefix("https://pypi.org/pypi/").unwrap().strip_suffix("/json").unwrap();
        let (name, version) = path.split_once('/').map_or((path, None), |(n, v)| (n, Some(v)));
        let file = |v: &str, wheel: bool| json!([{"packagetype":if wheel { "bdist_wheel" } else { "sdist" },"yanked":false,"url":"https://files.pythonhosted.org/x","digests":{"sha256":sha(&format!("{name}{v}"))}}]);
        let mine: Vec<_> = all.iter().filter(|a| a.0 == name && version.is_none_or(|v| v == a.1)).collect();
        let Some(m) = mine.last() else { return Ok((404, Value::Null)) };
        Ok((200, json!({"info":{"requires_dist":m.2,"license":"MIT","requires_python":">=3.9"},"urls":file(m.1, m.3),"releases":mine.iter().map(|a| (a.1.to_owned(), file(a.1, a.3))).collect::<serde_json::Map<_, _>>()})))
    }
    pub(in super::super) fn pinned() -> String { format!("#\n# made by pip-compile\n#\nparts==1.5 \\\n    --hash=sha256:{}\n    # via web\nweb==1.0 \\\n    --hash=sha256:{}\n    # via -r requirements.in\n", sha("parts1.5"), sha("web1.0")) }
    fn go(asked: Option<&str>, text: &str, name: &str, to: &str) -> R<Plan> { plan(asked, text, &[(name.to_owned(), to.to_owned())], Some("3.12"), &mut Net::new(&index, &|| false)) }
    #[test]
    fn versions_and_ranges_mean_what_python_means() {
        let sorted = ["1.0.dev1", "1.0a1", "1.0b2", "1.0rc1", "1.0", "1.0.post1", "1.1.dev1", "1.1", "1!0.5"];
        for w in sorted.windows(2) { assert!(key(w[0]) < key(w[1]), "{w:?}") }
        assert_eq!((key("1.0"), key("v1.0.0-RC.1")), (key("1.0.0"), key("1.0rc1")));
        for (s, yes, no) in [(">=1.2,<2", "1.2 1.9.1", "2.0 1.1 2.0rc1"), ("==1.4.*", "1.4 1.4.9", "1.5"), ("~=1.4.2", "1.4.5", "1.5 1.4.1"), ("~=1.4", "1.9", "2.0"), ("!=1.5", "1.4", "1.5.0"), (">1.7", "1.7.1", "1.7 1.7.post1"), ("", "9", "x")] {
            for v in yes.split(' ') { assert_eq!(meets(s, v), Some(true), "{s} {v}") }
            for v in no.split(' ') { assert_ne!(meets(s, v), Some(true), "{s} {v}") }
        }
        assert_eq!(need("Flask_Login[a, B] (>=1.0, <2) ; python_version > '3'").unwrap(), Need { name: "flask-login".into(), shown: "Flask_Login".into(), extras: vec!["a".into(), "b".into()], spec: ">=1.0,<2".into(), marker: "python_version > '3'".into() });
        assert_eq!(holds("(python_version < '3.8' or sys_platform == 'win32') and extra == 'x'", &[], Some("3.12")), Some(false));
        assert_eq!(holds("python_version < '3.8' or sys_platform == 'win32'", &[], Some("3.12")), None);
    }
    #[test]
    fn a_requirements_file_fits_together_after_an_update() {
        let p = go(Some("web~=1.0\n"), &pinned(), "web", "2.0").unwrap();
        assert_eq!(p.asked.as_deref(), Some("web~=2.0\n"));
        assert_eq!(p.pins, format!("#\n# made by pip-compile\n#\ncolour==0.4 ; sys_platform == \"win32\" \\\n    --hash=sha256:{}\n    # via web\nparts==2.1.post1 \\\n    --hash=sha256:{}\n    # via web\nweb==2.0 \\\n    --hash=sha256:{}\n    # via -r requirements.in\n", sha("colour0.4"), sha("parts2.1.post1"), sha("web2.0")));
        // Another package that cannot live with it stops the update.
        assert_eq!(go(None, "other==1.0\nparts==1.5\nweb==1.0\n", "web", "2.0").err(), Some("UPDATE_UNRESOLVED"));
        let p = go(None, "web==1.0\n", "speed", "1.1").unwrap();
        assert_eq!((p.pins.as_str(), p.notes[0]["package"].as_str()), ("speed==1.1\nweb==1.0\n", Some("parts")), "what the list left out before is named");
        assert_eq!(go(None, "parts==1.5\n", "sdist", "1.0").err(), Some("UPDATE_INSTALL_SCRIPT"));
        let p = go(None, "parts==1.5\r\n", "web", "1.0").unwrap();
        assert_eq!((p.pins.as_str(), p.sealed), ("parts==1.5\r\nweb==1.0\r\n", false));
        // Extras bring more; going back to the older one takes it away again.
        let p = go(Some("web[fast]==1.0\n"), &pinned().replace("web==", "web[fast]=="), "web", "2.0").unwrap();
        assert!(p.pins.contains("speed==1.1 \\") && p.asked.as_deref() == Some("web[fast]==2.0\n"));
        let p = go(Some(p.asked.as_deref().unwrap()), &p.pins, "web", "1.0").unwrap();
        assert!(!p.pins.contains("speed") && !p.pins.contains("colour") && p.pins.contains("parts==1.5"), "{}", p.pins);
        for (t, code) in [("web>=1\n", "UPDATE_PIP_NOT_PINNED"), ("-r other.txt\n", "UPDATE_PIP_FORMAT"), ("--index-url https://private.example/simple\nweb==1.0\n", "UPDATE_NOT_PUBLIC")] { assert_eq!(Pins::read(t).err(), Some(code), "{t}") }
    }
}
