//! Repairs that need more than one package of the project at once: each of
//! them alone would leave the weak version in place, or would not fit. They
//! are worked out one after the other on the files the step before left, for
//! Python all at once, and offered as one change.
use super::{checks::Fetch, crates, pypi, store::{self, R}, systems::{self, fact, warn, Place, STUCK}, updates, Assistant};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::BTreeMap};

/// One package that moves: name, version now, version then.
type Move = (String, String, String);
/// More than this many at once is no repair but a rebuild.
const MOST: usize = 12;
struct Found { moves: Vec<Move>, files: Vec<(String, Option<String>)>, changed: Vec<Value>, why: Vec<Value> }

/// Newest of the same line first, then the newest of all, then what is between.
fn tries(near: Option<String>, any: Option<String>, now: &str, between: Vec<String>) -> Vec<String> { let mut all: Vec<String> = Vec::new(); for v in [near, any].into_iter().flatten().chain(between) { if v != now && !all.contains(&v) { all.push(v) } } all }
/// Asks for each address once; the same packages are looked at again and again.
pub(super) fn asked_once<'a>(fetch: Fetch<'a>, known: &'a RefCell<BTreeMap<String, (u16, Value)>>) -> impl Fn(&str, Option<&Value>) -> R<(u16, Value)> + 'a {
    move |url, body| {
        if body.is_some() { return fetch(url, body) }
        if let Some(v) = known.borrow().get(url) { return Ok(v.clone()) }
        let v = fetch(url, None)?;
        known.borrow_mut().insert(url.to_owned(), v.clone());
        Ok(v)
    }
}
fn stuck<T>(r: R<T>) -> R<Option<T>> { match r { Ok(v) => Ok(Some(v)), Err(c) if STUCK.contains(&c) => Ok(None), Err(c) => Err(c) } }
/// What really differs in the end; a later step can take back an earlier one.
fn merged(all: Vec<Value>, holds: &dyn Fn(&str, &str) -> bool, any: &dyn Fn(&str) -> bool) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for c in all {
        let name = c["name"].as_str().unwrap_or("").to_owned();
        if match c["version"].as_str() { Some(v) => holds(&name, v), None => !any(&name) } && !out.contains(&c) { out.push(c) }
    }
    out
}
/// With `careful`, a version all others accept goes before a newer one.
#[allow(clippy::too_many_arguments)]
fn npm(manifest: &str, lock: &str, name: &str, bad: &str, safe: &str, careful: bool, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Option<Found>> {
    let (mut text, mut lock) = (manifest.to_owned(), lock.to_owned());
    let (mut moves, mut changed, mut notes): (Vec<Move>, Vec<Value>, Vec<Value>) = Default::default();
    let mut known = Default::default();
    while updates::holds(&lock, name, bad) {
        let value: Value = serde_json::from_str(&text).map_err(|_| "UPDATE_NO_MANIFEST")?;
        // With one of them gone, the rest may accept a safe version already.
        if !moves.is_empty() { if let Some(p) = stuck(updates::lift(&value, &lock, name, bad, safe, fetch, stop))? { notes.retain(|n: &Value| !n["kind"].as_str().unwrap_or("").starts_with("peer")); notes.extend(p.notes); changed.extend(p.changed); lock = p.lock; break } }
        let Some(direct) = updates::leads(&lock, name, bad)?.into_iter().next().filter(|d| moves.len() < MOST && moves.iter().all(|m| m.0 != *d)) else { return Ok(None) };
        let now = serde_json::from_str::<Value>(&lock).map_err(|_| "UPDATE_LOCK_FORMAT")?["packages"][format!("node_modules/{direct}")]["version"].as_str().unwrap_or("").to_owned();
        let info = match updates::ask(&direct, fetch, &mut known) { Ok(i) => i, Err("UPDATE_NOT_PUBLIC") => return Ok(None), Err(c) => return Err(c) };
        let mut found = None;
        for to in tries(updates::best(&info, &[&format!("^{now}")]), updates::best(&info, &["*"]), &now, updates::between(&info, &now)) {
            let (range, after) = updates::renewed(&text, &value, &direct, &to)?;
            if let Some(p) = stuck(updates::plan(&value, &lock, &direct, &to, &range, fetch, stop))? { if !updates::leads(&p.lock, name, bad)?.contains(&direct) {
                let fits = !p.notes.iter().any(|n| n["kind"] == "peer");
                if found.is_none() || fits { found = Some((to, after, p)); }
                if fits || !careful { break }
            } }
        }
        let Some((to, after, p)) = found else { return Ok(None) };
        // Only the last look at the whole tree says what does not fit beside what.
        notes.retain(|n| !n["kind"].as_str().unwrap_or("").starts_with("peer"));
        notes.extend(p.notes);
        changed.extend(p.changed);
        moves.push((direct, now, to));
        (text, lock) = (after, p.lock);
    }
    let any = |n: &str| serde_json::from_str::<Value>(&lock).is_ok_and(|l| l["packages"].as_object().is_some_and(|p| p.keys().any(|k| k.rsplit("node_modules/").next() == Some(n))));
    let changed = merged(changed, &|n, v| updates::holds(&lock, n, v), &any);
    if moves.is_empty() || !updates::known_problems(&changed, fetch)?.is_empty() { return Ok(None) }
    notes.dedup();
    let mut why = vec![fact("safe", "")];
    why.extend(notes.iter().map(|n| warn(n["kind"].as_str().unwrap_or(""), &format!("{} → {}", n["package"].as_str().unwrap_or(""), n["needs"].as_str().or(n["wants"].as_str()).unwrap_or("")))));
    Ok(Some(Found { moves, files: vec![("package.json".into(), Some(text)), ("package-lock.json".into(), Some(lock))], changed, why }))
}
fn cargo(p: &Place, name: &str, bad: &str, safe: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Option<Found>> {
    let mut p = p.clone();
    let (mut moves, mut changed, mut why): (Vec<Move>, Vec<Value>, Vec<Value>) = Default::default();
    // A step gives back only the files it changed.
    let take = |p: &mut Place, r: &systems::Ready| for (path, t) in &r.files { if let Some(t) = t { if path.ends_with("Cargo.toml") { p.manifest = t.clone() } else { p.lock = Some(t.clone()) } } };
    while p.still(&[], name, bad) {
        if !moves.is_empty() { if let Some(r) = stuck(systems::work_out(&p, name, safe, safe, false, Some(bad), &[], fetch, stop))? { take(&mut p, &r); changed.extend(r.changed); why.extend(r.why); break } }
        let leads = |p: &Place| -> R<Vec<String>> { Ok(crates::Lock::read(p.lock.as_deref().unwrap_or(""))?.leads(&crates::own(&p.manifest)?.0, name, bad)) };
        let Some(direct) = leads(&p)?.into_iter().find(|d| moves.iter().all(|m| m.0 != *d)).filter(|_| moves.len() < MOST) else { return Ok(None) };
        let Some((_, _, now, dev)) = p.direct()?.into_iter().find(|d| d.0 == direct) else { return Ok(None) };
        let (near, any) = match p.newest(&direct, &now, fetch, stop) { Ok(x) => x, Err("UPDATE_NOT_PUBLIC") => return Ok(None), Err(c) => return Err(c) };
        let mut found = None;
        for to in tries(near, any, &now, p.between(&direct, &now, fetch, stop)?) {
            let Some(r) = stuck(systems::work_out(&p, &direct, &to, &to, dev, None, &[], fetch, stop))? else { continue };
            let mut next = p.clone();
            take(&mut next, &r);
            if !leads(&next)?.contains(&direct) { found = Some((to, r, next)); break }
        }
        let Some((to, r, next)) = found else { return Ok(None) };
        changed.extend(r.changed);
        why.extend(r.why);
        moves.push((direct, now, to));
        p = next;
    }
    let lock = crates::Lock::read(p.lock.as_deref().unwrap_or(""))?;
    let changed = merged(changed, &|n, v| lock.has(n, v), &|n| lock.holds(n));
    // The list of packages is made anew; everything else is said once.
    why.retain(|w| w["fact"] != "update_packages");
    let mut once: Vec<Value> = Vec::new();
    for w in why { if !once.contains(&w) { once.push(w) } }
    if moves.is_empty() { return Ok(None) }
    Ok(Some(Found { moves, files: vec![(p.at("Cargo.toml"), Some(p.manifest.clone())), (p.at("Cargo.lock"), p.lock.clone())], changed, why: once }))
}
/// In Python each package has one version, so all of them move in one step.
fn pip(p: &Place, name: &str, bad: &str, safe: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Option<Found>> {
    let Some(own) = &p.inner else { return Ok(None) };
    let leads = pypi::leads(own, &p.manifest, name, &mut pypi::Net::new(fetch, stop))?;
    if !(2..=MOST).contains(&leads.len()) { return Ok(None) }
    let mut offers = Vec::new();
    for d in &leads {
        let Some(now) = p.direct()?.into_iter().find(|x| x.0 == *d).map(|x| x.2) else { return Ok(None) };
        let (near, any) = match p.newest(d, &now, fetch, stop) { Ok(x) => x, Err("UPDATE_NOT_PUBLIC") => return Ok(None), Err(c) => return Err(c) };
        offers.push((d.clone(), now.clone(), near.unwrap_or_else(|| now.clone()), any.unwrap_or(now)));
    }
    // All to the newest of their line, all to the newest; then one of them
    // to a version between, while the others stay at one of these.
    let mut ways: Vec<Vec<Move>> = [false, true].iter().map(|far| offers.iter().map(|(n, now, near, any)| (n.clone(), now.clone(), if *far { any } else { near }.clone())).collect()).collect();
    for (i, (n, now, near, _)) in offers.iter().enumerate() {
        let mut more = vec![near.clone()];
        more.extend(p.between(n, now, fetch, stop)?);
        for v in more { for far in [1, 0] { let mut w = ways[far].clone(); w[i].2 = v.clone(); if !ways.contains(&w) { ways.push(w) } } }
    }
    for moves in ways.into_iter().take(24) {
        let moves: Vec<Move> = moves.into_iter().filter(|m| m.1 != m.2).collect();
        let Some(((first, _, to), rest)) = moves.split_first().filter(|m| !m.1.is_empty()) else { continue };
        let rest: Vec<(String, String)> = rest.iter().map(|m| (m.0.clone(), m.2.clone())).collect();
        let Some(mut r) = stuck(systems::work_out(p, first, to, to, false, None, &rest, fetch, stop))? else { continue };
        if p.still(&r.files, name, bad) {
            // They all accept a safe one now, but pip keeps what still fits.
            let mut next = p.clone();
            for (path, t) in &r.files { if path.ends_with(".in") { next.inner = t.clone() } else if let Some(t) = t { next.manifest = t.clone() } }
            let Some(l) = stuck(systems::work_out(&next, name, safe, safe, false, Some(bad), &[], fetch, stop))? else { continue };
            for f in l.files { match r.files.iter_mut().find(|x| x.0 == f.0) { Some(x) => *x = f, None => r.files.push(f) } }
            let new: Vec<&Value> = l.changed.iter().map(|c| &c["name"]).collect();
            r.changed.retain(|c| !new.contains(&&c["name"]));
            r.changed.extend(l.changed.iter().cloned());
            for w in l.why { if !r.why.contains(&w) { r.why.push(w) } }
            if p.still(&r.files, name, bad) { continue }
        }
        r.why.retain(|w| w["fact"] != "update_packages");
        return Ok(Some(Found { moves, files: r.files, changed: r.changed, why: r.why }));
    }
    Ok(None)
}

impl Assistant {
    /// The last way to a repair; `None` for `place` means npm.
    pub(super) fn repair_together(&self, project: &str, place: Option<&Place>, name: &str, bad: &str, safe: &str, fetch: Fetch) -> R<Value> {
        let stop = || (self.inner.fence)().is_err();
        let known = RefCell::default();
        let once = asked_once(fetch, &known);
        let fetch: Fetch = &once;
        let found = match place {
            None => { let (_, _, text, lock) = self.npm_files(project)?; 
                let lock = lock.ok_or("UPDATE_LOCK_FORMAT")?;
                let first = npm(&text, &lock, name, bad, safe, false, fetch, &stop)?;
                // Something would no longer fit beside the others: look for a way without that.
                let peer = |f: &Found| f.why.iter().any(|w| w.to_string().contains("update_peer"));
                match first { Some(f) if !peer(&f) => Some(f), first => npm(&text, &lock, name, bad, safe, true, fetch, &stop)?.filter(|f| !peer(f)).or(first) }
            }
            Some(p) if p.system == "cargo" => cargo(p, name, bad, safe, fetch, &stop)?,
            Some(p) => pip(p, name, bad, safe, fetch, &stop)?,
        };
        let Some(f) = found else { return Err("UPDATE_DEEP_STUCK") };
        let same = |m: &Move| match place { Some(p) => systems::same_line(p.system, &m.1, &m.2), None => systems::same_line("cargo", &m.1, &m.2) };
        let mut why = vec![fact("within", &format!("{name} {bad}")), fact("together", &f.moves.iter().map(|m| format!("{} {} → {}", m.0, m.1, m.2)).collect::<Vec<_>>().join(", ")), fact(if f.moves.iter().all(same) { "compatible" } else { "breaking" }, ""), fact("packages", &systems::shown(&f.changed))];
        why.extend(f.why);
        let names: Vec<&str> = f.moves.iter().map(|m| m.0.as_str()).collect();
        let title = match names.split_last() { Some((last, rest)) if !rest.is_empty() => format!("Update {} together with {last}", rest.join(", ")), _ => format!("Update {} to {}", f.moves[0].0, f.moves[0].2) };
        self.offer(project, name, bad, &title, why, f.files)
    }
    /// A repair for the owner, with what the check knows about the weak
    /// version. A critical one is looked at by others first.
    pub(super) fn offer(&self, project: &str, name: &str, bad: &str, title: &str, mut why: Vec<Value>, files: Vec<(String, Option<String>)>) -> R<Value> {
        let check = self.check_state(project)?;
        let found = check["findings"].as_array().into_iter().flatten().find(|f| f["kind"] == "vulnerable" && f["path"] == format!("{name} {bad}")).cloned();
        if let Some(f) = &found { why.insert(0, fact("repairs", &format!("{} · {}", f["severity"].as_str().unwrap_or("unknown"), f["note"].as_str().unwrap_or("")))) }
        let id = super::proposals::propose(&self.inner, project, "update", title, &json!(why), files)?;
        if found.is_some_and(|f| f["severity"] == "critical") { store::one(&*self.inner.db()?, "UPDATE records SET data=json_set(data,'$.level','critical') WHERE id=?1", &[&id])?; }
        Ok(json!({"id":id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{services::Bench, updates::tests as npms};
    fn row(b: &Bench, id: &Value) -> Value { let r = store::row(&b.a.inner.db().unwrap(), "SELECT name,data FROM records WHERE id=?1", &[&id.as_str()]).unwrap(); json!({"name":r["name"],"data":serde_json::from_str::<Value>(r["data"].as_str().unwrap()).unwrap()}) }
    #[test]
    fn two_npm_packages_that_bring_a_weak_one_are_updated_together() {
        // `view` 4 no longer needs the old `base`; `list` 2 needs the new one.
        let newer = |url: &str, body: Option<&Value>| { let mut r = npms::registry(url, body)?; if url.ends_with("/view") { let mut v = r.1["versions"]["3.0.0"].clone(); v["peerDependencies"] = json!({"list":"^2.0.0"}); r.1["versions"]["4.0.0"] = v } Ok(r) };
        let b = Bench::new();
        let root = b.dir.join("project");
        let manifest = "{\n  \"dependencies\": {\n    \"list\": \"^1.0.0\",\n    \"view\": \"^3.0.0\"\n  }\n}\n";
        std::fs::write(root.join("package.json"), manifest).unwrap();
        std::fs::write(root.join("package-lock.json"), npms::lock()).unwrap();
        b.a.look_for_updates(&b.project, &newer).unwrap();
        let id = b.a.repair(&b.project, "npm", "base", "1.0.0", "2.0.0", &newer).unwrap()["id"].clone();
        let r = row(&b, &id);
        assert_eq!(r["name"], "Update list together with view");
        let why = r["data"]["why"].to_string();
        assert!(why.contains("list 1.0.0 → 2.0.0, view 3.0.0 → 4.0.0") && why.contains("update_breaking") && !why.contains("update_peer"), "{r:#}");
        assert_eq!(std::fs::read_to_string(root.join("package.json")).unwrap(), manifest, "nothing before the owner agrees");
        b.a.decide_proposal(id.as_str().unwrap(), true, false).unwrap();
        let lock = std::fs::read_to_string(root.join("package-lock.json")).unwrap();
        assert!(!updates::holds(&lock, "base", "1.0.0") && updates::holds(&lock, "base", "2.3.0") && updates::holds(&lock, "view", "4.0.0"), "{lock}");
        let now: Value = serde_json::from_str(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap();
        assert_eq!(now["dependencies"], json!({"list":"^2.0.0","view":"^4.0.0"}));
        b.a.undo_proposal(id.as_str().unwrap()).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("package.json")).unwrap(), manifest);
    }
    #[test]
    fn many_packages_at_once_and_versions_between_are_found() {
        // Six packages bring `base` 1. Version 3 of each wants a `host` that does not
        // exist here, version 1.9 still brings `base` 1; only the one between fits.
        let names = ["aa", "bb", "cc", "dd", "ee", "ff"];
        let v = |deps: Value, peer: Value| json!({"dependencies":deps,"peerDependencies":peer,"dist":{"tarball":"https://registry.npmjs.org/x.tgz","integrity":"sha512-new"}});
        let site = |url: &str, body: Option<&Value>| -> R<(u16, Value)> {
            if body.is_some() { return npms::registry(url, body) }
            let name = url.rsplit('/').next().unwrap();
            let old = || v(json!({"base":"^1.0.0"}), json!({}));
            Ok((200, match name {
                "base" => json!({"versions":{"1.0.0":v(json!({}), json!({})),"2.3.0":v(json!({}), json!({}))}}),
                "host" => json!({"versions":{"1.0.0":v(json!({}), json!({})),"9.0.0":v(json!({}), json!({}))}}),
                n if names.contains(&n) => json!({"versions":{"1.0.0":old(),"1.9.0":old(),"2.0.0":old(),"2.4.0":v(json!({"base":"^2.0.0"}), json!({"host":"^1.0.0"})),"3.0.0":v(json!({"base":"^2.0.0"}), json!({"host":"^9.0.0"}))}}),
                _ => return Ok((404, Value::Null)),
            }))
        };
        let b = Bench::new();
        let root = b.dir.join("project");
        let entry = |n: &str, more: &str| format!("    \"node_modules/{n}\": {{\n      \"version\": \"1.0.0\",\n      \"resolved\": \"https://registry.npmjs.org/{n}/-/{n}-1.0.0.tgz\",\n      \"integrity\": \"sha512-old\"{more}\n    }}");
        let make = |names: &[&str]| {
            let list = names.iter().chain(&["host"]).map(|n| format!("\"{n}\": \"^1.0.0\"")).collect::<Vec<_>>();
            std::fs::write(root.join("package.json"), format!("{{\n  \"dependencies\": {{\n    {}\n  }}\n}}\n", list.join(",\n    "))).unwrap();
            let mut all = vec![entry("base", "")];
            all.extend(names.iter().map(|n| entry(n, ",\n      \"dependencies\": {\n        \"base\": \"^1.0.0\"\n      }")));
            all.push(entry("host", ""));
            std::fs::write(root.join("package-lock.json"), format!("{{\n  \"name\": \"shop\",\n  \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {{\n    \"\": {{\n      \"name\": \"shop\",\n      \"dependencies\": {{\n        {}\n      }}\n    }},\n{}\n  }}\n}}\n", list.join(",\n        "), all.join(",\n"))).unwrap();
        };
        let now = || serde_json::from_str::<Value>(&std::fs::read_to_string(root.join("package.json")).unwrap()).unwrap()["dependencies"].clone();
        make(&names);
        b.a.look_for_updates(&b.project, &site).unwrap();
        let id = b.a.repair(&b.project, "npm", "base", "1.0.0", "2.0.0", &site).unwrap()["id"].clone();
        let r = row(&b, &id);
        assert!(r["name"].as_str().unwrap().contains("aa") && r["data"]["why"].to_string().contains("ff 1.0.0 → 2.4.0") && !r["data"]["why"].to_string().contains("update_peer"), "{r:#}");
        b.a.decide_proposal(id.as_str().unwrap(), true, false).unwrap();
        assert_eq!(now(), json!({"aa":"^2.4.0","bb":"^2.4.0","cc":"^2.4.0","dd":"^2.4.0","ee":"^2.4.0","ff":"^2.4.0","host":"^1.0.0"}));
        assert!(!updates::holds(&std::fs::read_to_string(root.join("package-lock.json")).unwrap(), "base", "1.0.0"));
        // One package alone, the same way.
        make(&["aa"]);
        let id = b.a.repair(&b.project, "npm", "base", "1.0.0", "2.0.0", &site).unwrap()["id"].clone();
        b.a.decide_proposal(id.as_str().unwrap(), true, false).unwrap();
        assert_eq!(now(), json!({"aa":"^2.4.0","host":"^1.0.0"}));
        // The newest of each line between, newest first, then older ones of the same line.
        let all: Vec<_> = ["1.2.0", "1.3.0", "1.4.0", "2.0.0", "2.5.0", "3.1.0", "4.0.0"].iter().map(|v| (updates::line(v).unwrap(), (*v).to_owned())).collect();
        assert_eq!(updates::middle(&all, Some((1, 0))), ["3.1.0", "2.5.0", "1.4.0", "1.3.0", "1.2.0"]);
    }
    #[test]
    fn python_packages_meet_at_a_version_between() {
        // `web` 3 and `other` 3 do not go together; `web` 2 goes with `other` 3.
        let site = |url: &str, body: Option<&Value>| -> R<(u16, Value)> {
            if body.is_some() { return npms::registry(url, body) }
            let Some(path) = url.strip_prefix("https://pypi.org/pypi/").and_then(|u| u.strip_suffix("/json")) else { return Ok((404, Value::Null)) };
            let (name, v) = path.split_once('/').map_or((path, None), |(n, v)| (n, Some(v)));
            let needs = match (name, v) { ("web", Some("1.0")) | ("other", Some("1.0")) => json!(["parts<2"]), ("web", Some("2.0")) => json!(["parts>=2,<3"]), ("web", Some("3.0")) => json!(["parts>=3"]), ("other", Some("3.0")) => json!(["parts>=2,<3"]), _ => Value::Null };
            let file = |v: &str| json!([{"packagetype":"bdist_wheel","yanked":false,"url":"https://files.pythonhosted.org/x","digests":{"sha256":"a".repeat(64)}}]);
            let list = match name { "web" => vec!["1.0", "2.0", "3.0"], "other" => vec!["1.0", "3.0"], "parts" => vec!["1.5", "2.1", "3.0"], _ => return Ok((404, Value::Null)) };
            Ok((200, json!({"info":{"name":name,"version":v.unwrap_or(list[list.len() - 1]),"requires_dist":needs,"requires_python":null,"license":"MIT"},"releases":list.iter().map(|x| ((*x).to_owned(), file(x))).collect::<serde_json::Map<_, _>>(),"urls":file(v.unwrap_or("0")),"vulnerabilities":[]})))
        };
        let b = Bench::new();
        let root = b.dir.join("project");
        std::fs::write(root.join("requirements.in"), "other\nweb\n").unwrap();
        std::fs::write(root.join("requirements.txt"), "other==1.0\nparts==1.5\nweb==1.0\n").unwrap();
        b.a.look_for_updates(&b.project, &site).unwrap();
        let id = b.a.repair(&b.project, "PyPI", "parts", "1.5", "2.0", &site).unwrap()["id"].clone();
        b.a.decide_proposal(id.as_str().unwrap(), true, false).unwrap();
        let pins = pypi::Pins::read(&std::fs::read_to_string(root.join("requirements.txt")).unwrap()).unwrap().all();
        assert_eq!(pins, [("other", "3.0"), ("parts", "2.1"), ("web", "2.0")].map(|(a, b)| (a.to_owned(), b.to_owned())));
    }
    #[test]
    fn rust_and_python_packages_that_bring_a_weak_one_are_updated_together() {
        let b = systems::tests::bench();
        let root = b.dir.join("project");
        // Rust: `user` 1.0.0 keeps `list` 1; only `user` 2 and `list` 2 together let `tiny` go.
        let newer = |url: &str, body: Option<&Value>| {
            let mut r = systems::tests::both(url, body)?;
            if url.ends_with("/li/st/list") { if let Some(all) = r.1.as_array_mut() { all.retain(|v| v["vers"] != "1.4.0" && v["vers"] != "1.9.0") } }
            if url.ends_with("/us/er/user") { let mut v = r.1[0].clone(); v["vers"] = "2.0.0".into(); v["cksum"] = crates::tests::sum("user", "2.0.0").into(); v["deps"][0]["req"] = "^2.0".into(); r.1.as_array_mut().unwrap().push(v) }
            // Python: `other` 2.0 goes with `parts` 2, as `web` 2.0 does.
            if url.ends_with("/pypi/other/json") { let f = r.1["releases"]["1.0"].clone(); r.1["releases"]["2.0"] = f }
            Ok(r)
        };
        let two = |url: &str, body: Option<&Value>| if url.ends_with("/other/2.0/json") { let mut r = systems::tests::both("https://pypi.org/pypi/other/1.0/json", None)?; r.1["info"]["requires_dist"] = json!(["parts>=2"]); Ok(r) } else { newer(url, body) };
        std::fs::write(root.join("tools/requirements.in"), "other\nweb\n").unwrap();
        std::fs::write(root.join("tools/requirements.txt"), "other==1.0\nparts==1.5\nweb==1.0\n").unwrap();
        b.a.look_for_updates(&b.project, &two).unwrap();
        let id = b.a.repair(&b.project, "crates.io", "tiny", "0.1.5", "0.2.0", &two).unwrap()["id"].clone();
        assert_eq!(row(&b, &id)["name"], "Update list together with user", "{:#}", row(&b, &id));
        b.a.decide_proposal(id.as_str().unwrap(), true, false).unwrap();
        let lock = crates::Lock::read(&std::fs::read_to_string(root.join("Cargo.lock")).unwrap()).unwrap();
        assert!(!lock.holds("tiny") && lock.has("list", "2.0.0") && lock.has("user", "2.0.0") && !lock.has("list", "1.0.0"));
        let id = b.a.repair(&b.project, "PyPI", "parts", "1.5", "2.0", &two).unwrap()["id"].clone();
        assert_eq!(row(&b, &id)["name"], "Update other together with web");
        b.a.decide_proposal(id.as_str().unwrap(), true, false).unwrap();
        let pins = pypi::Pins::read(&std::fs::read_to_string(root.join("tools/requirements.txt")).unwrap()).unwrap().all();
        // `web` 2.0 needs `colour` on Windows, which its line says.
        assert_eq!(pins, [("colour", "0.4"), ("other", "2.0"), ("parts", "2.1.post1"), ("web", "2.0")].map(|(a, b)| (a.to_owned(), b.to_owned())));
    }
}
