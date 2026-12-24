//! Repairs that need more than one package of the project at once: each of
//! them alone would leave the weak version in place, or would not fit. They
//! are worked out one after the other on the files the step before left, for
//! Python all at once, and offered as one change.
use super::{checks::Fetch, crates, pypi, store::{self, R}, systems::{self, fact, warn, Place, STUCK}, updates, Assistant};
use serde_json::{json, Value};

/// One package that moves: name, version now, version then.
type Move = (String, String, String);
/// More than this many at once is no repair but a rebuild.
const MOST: usize = 4;
struct Found { moves: Vec<Move>, files: Vec<(String, Option<String>)>, changed: Vec<Value>, why: Vec<Value> }

/// Newest of the same line first, then the newest of all.
fn tries(near: Option<String>, any: Option<String>, now: &str) -> Vec<String> { let mut all: Vec<String> = [near, any].into_iter().flatten().filter(|v| v != now).collect(); all.dedup(); all }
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
fn npm(manifest: &str, lock: &str, name: &str, bad: &str, safe: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Option<Found>> {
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
        for to in tries(updates::best(&info, &[&format!("^{now}")]), updates::best(&info, &["*"]), &now) {
            let (range, after) = updates::renewed(&text, &value, &direct, &to)?;
            if let Some(p) = stuck(updates::plan(&value, &lock, &direct, &to, &range, fetch, stop))? { if !updates::leads(&p.lock, name, bad)?.contains(&direct) { found = Some((to, after, p)); break } }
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
        for to in tries(near, any, &now) {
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
    for far in [false, true] {
        let moves: Vec<Move> = offers.iter().map(|(n, now, near, any)| (n.clone(), now.clone(), if far { any } else { near }.clone())).filter(|m| m.1 != m.2).collect();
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
        let found = match place {
            None => { let (_, _, text, lock) = self.npm_files(project)?; npm(&text, &lock.ok_or("UPDATE_LOCK_FORMAT")?, name, bad, safe, fetch, &stop)? }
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
