//! Updates, new packages and repairs for Rust (cargo) and Python (pip), with
//! the same consent, checks, approval and undo as npm. The two resolvers are
//! in `crates.rs` and `pypi.rs`; neither tool is started.
use super::{checks::Fetch, crates, files, packages, proposals, pypi, standing, store::{self, R}, updates, work, Assistant};
use serde_json::{json, Map, Value};
use std::path::Path;

/// One place in the project where packages are named.
#[derive(Clone)]
pub(super) struct Place { pub system: &'static str, pub folder: String, pub manifest: String, pub lock: Option<String>, pub inner: Option<String>, python: Option<String> }
impl Place {
    pub(super) fn id(&self) -> String { if self.folder.is_empty() { self.system.into() } else { format!("{}:{}", self.system, self.folder) } }
    pub(super) fn at(&self, file: &str) -> String { if self.folder.is_empty() { file.into() } else { format!("{}/{file}", self.folder) } }
    /// Direct packages: name, what is asked for, the installed version, development only.
    pub(super) fn direct(&self) -> R<Vec<(String, String, String, bool)>> {
        let text = files_text(&self.lock);
        if self.system == "cargo" {
            let (me, _) = crates::own(&self.manifest)?;
            let lock = crates::Lock::read(text)?;
            return Ok(crates::wanted(&self.manifest).into_iter().map(|w| { let v = lock.installed(&me, &w.name, &w.req).unwrap_or_default(); (w.name, w.req, v, w.dev) }).collect());
        }
        let pins = pypi::Pins::read(&self.manifest)?.all();
        Ok(match &self.inner {
            Some(i) => pypi::asked(i).into_iter().map(|n| { let v = pins.iter().find(|p| p.0 == n.name).map(|p| p.1.clone()).unwrap_or_default(); (n.name, n.spec, v, false) }).collect(),
            None => pins.into_iter().map(|(n, v)| (n, format!("=={v}"), v, false)).collect(),
        })
    }
}
fn files_text(lock: &Option<String>) -> &str { lock.as_deref().unwrap_or("") }
/// The oldest Python the project names, else nothing: then no condition on it is decided.
fn python(root: &Path, folder: &str) -> Option<String> {
    for f in [folder, ""] {
        let read = |n: &str| files::read_text(root, &if f.is_empty() { n.to_owned() } else { format!("{f}/{n}") }).ok();
        if let Some(v) = read(".python-version").and_then(|t| t.lines().next().map(|l| l.trim().to_owned())).filter(|v| pypi::key(v).is_some()) { return Some(v) }
        if let Some(v) = read("pyproject.toml").and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("requires-python")?.split_once(">=").map(|x| x.1.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>()))).filter(|v| pypi::key(v).is_some()) { return Some(v) }
    }
    None
}
/// The main folder and the folders directly below it.
pub(super) fn places(root: &Path) -> Vec<Place> {
    let mut folders = vec![String::new()];
    let mut below: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.') && !["node_modules", "target", "dist", "build", "vendor", "venv", "env"].contains(&n.as_str())).collect();
    below.sort();
    folders.extend(below);
    let mut out = Vec::new();
    for folder in folders.into_iter().take(60) {
        let at = |f: &str| if folder.is_empty() { f.to_owned() } else { format!("{folder}/{f}") };
        let big = |f: &str| root.join(f).is_file().then(|| files::read_upto(root, f, proposals::LARGE).ok().and_then(|b| String::from_utf8(b).ok())).flatten();
        if let Some(m) = big(&at("Cargo.toml")).filter(|m| crates::own(m).is_ok()) { out.push(Place { system: "cargo", lock: big(&at("Cargo.lock")), folder: folder.clone(), manifest: m, inner: None, python: None }) }
        if let Some(m) = big(&at("requirements.txt")) { out.push(Place { system: "pip", lock: Some(String::new()), inner: big(&at("requirements.in")), python: python(root, &folder), folder: folder.clone(), manifest: m }) }
    }
    out.truncate(8);
    out
}
fn sort_of(system: &str) -> &'static str { if system == "cargo" { "crates.io" } else { "PyPI" } }
pub(super) fn same_line(system: &str, a: &str, b: &str) -> bool { if system == "cargo" { let m = |v: &str| updates::version(v).map(|v| if v.0 == 0 { (0, v.1) } else { (v.0, 0) }); m(a) == m(b) } else { pypi::major(a) == pypi::major(b) } }
/// What changes, worked out and verified.
pub(super) struct Ready { pub files: Vec<(String, Option<String>)>, pub changed: Vec<Value>, pub why: Vec<Value>, plain: bool }
pub(super) fn fact(k: &str, v: &str) -> Value { json!({"fact":format!("update_{k}"),"value":v}) }
pub(super) fn warn(k: &str, v: &str) -> Value { let mut f = fact(k, v); f["warn"] = true.into(); f }
/// With `deep`, the version to replace of a package that came along with others.
/// `more` are packages of a Python project that move in the same step.
#[allow(clippy::too_many_arguments)]
pub(super) fn work_out(p: &Place, name: &str, to: &str, req: &str, dev: bool, deep: Option<&str>, more: &[(String, String)], fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Ready> {
    let (files, changed, licences, notes, mut why);
    if p.system == "cargo" {
        let (lock, mut net) = (p.lock.as_deref().ok_or("UPDATE_CARGO_LOCK")?, crates::Net::new(fetch, stop));
        let r = match deep { Some(bad) => crates::lift(&p.manifest, lock, name, bad, to, &mut net)?, None => crates::plan(&p.manifest, lock, name, to, req, dev, &mut net)? };
        why = vec![fact("safe_cargo", "")];
        if !r.runs.is_empty() { why.push(warn("builds", &r.runs.join(", "))) }
        files = vec![(p.at("Cargo.toml"), Some(r.manifest)), (p.at("Cargo.lock"), Some(r.lock))];
        (changed, licences, notes) = (r.changed, r.licences, r.notes);
    } else {
        let mut net = pypi::Net::new(fetch, stop);
        let r = if deep.is_some() { pypi::lift(p.inner.as_deref(), &p.manifest, name, to, p.python.as_deref(), &mut net)? } else { pypi::plan(p.inner.as_deref(), &p.manifest, &[&[(name.to_owned(), to.to_owned())], more].concat(), p.python.as_deref(), &mut net)? };
        why = vec![fact("safe_pip", "")];
        if !r.sealed { why.push(warn("unsealed", "")) }
        let mut f = vec![(p.at("requirements.txt"), Some(r.pins))];
        if let Some(t) = r.asked.filter(|t| Some(t.as_str()) != p.inner.as_deref()) { f.insert(0, (p.at("requirements.in"), Some(t))) }
        files = f;
        (changed, licences, notes) = (r.changed, r.licences, r.notes);
    }
    if changed.is_empty() { return Err("UPDATE_UNRESOLVED") }
    if !updates::known_problems(&changed, fetch)?.is_empty() { return Err("UPDATE_VULNERABLE") }
    let odd: Vec<String> = licences.iter().filter(|(_, l)| !packages::open(l)).map(|(n, l)| format!("{n}: {l}")).collect();
    if !odd.is_empty() { why.push(warn("licence", &odd.join(", "))) }
    for n in &notes { why.push(warn(n["kind"].as_str().unwrap_or(""), &[&n["package"], &n["wants"]].iter().filter_map(|v| v.as_str()).filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" → "))) }
    let plain = !why.iter().any(|w| w["warn"] == true) && changed.len() <= packages::FEW;
    let list = changed.iter().map(|c| match c["version"].as_str() { Some(v) => format!("{} {v}", c["name"].as_str().unwrap_or("")), None => format!("− {}", c["name"].as_str().unwrap_or("")) }).collect::<Vec<_>>().join(", ");
    why.insert(0, fact("packages", &list));
    let files = files.into_iter().filter(|(path, t)| !(t.as_deref() == Some(p.manifest.as_str()) && path.ends_with("Cargo.toml"))).collect::<Vec<_>>();
    Ok(Ready { files, changed, why, plain })
}

/// Reasons to try the next way; anything else ends the search.
pub(super) const STUCK: &[&str] = &["UPDATE_UNRESOLVED", "UPDATE_STILL_THERE", "UPDATE_VULNERABLE", "UPDATE_INSTALL_SCRIPT", "UPDATE_NOT_PUBLIC", "UPDATE_UNVERIFIED_FILE", "UPDATE_TOO_LARGE"];
pub(super) fn shown(changed: &[Value]) -> String { changed.iter().map(|c| match c["version"].as_str() { Some(v) => format!("{} {v}", c["name"].as_str().unwrap_or("")), None => format!("− {}", c["name"].as_str().unwrap_or("")) }).collect::<Vec<_>>().join(", ") }
impl Place {
    /// Whether this version is still in the lock file, as it would be then.
    pub(super) fn still(&self, files: &[(String, Option<String>)], name: &str, v: &str) -> bool {
        let new = |end: &str| files.iter().find(|f| f.0.ends_with(end)).and_then(|f| f.1.as_deref());
        if self.system == "cargo" { crates::Lock::read(new("Cargo.lock").unwrap_or(files_text(&self.lock))).is_ok_and(|l| l.has(name, v)) }
        else { pypi::Pins::read(new("requirements.txt").unwrap_or(&self.manifest)).is_ok_and(|p| p.all().iter().any(|(n, x)| *n == pypi::plain(name) && x == v)) }
    }
    /// The newest version of the same line, and the newest of all.
    pub(super) fn newest(&self, name: &str, now: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<(Option<String>, Option<String>)> {
        if self.system == "cargo" { let mut net = crates::Net::new(fetch, stop); return Ok((net.newest(name, &format!("^{now}"))?, net.newest(name, "*")?)) }
        let near = pypi::major(now).map_or(String::new(), |(a, b)| if a == 0 { format!(">={now},<0.{}", b + 1) } else { format!(">={now},<{}", a + 1) });
        let mut net = pypi::Net::new(fetch, stop);
        Ok((net.newest(name, &[near])?, net.newest(name, &[String::new()])?))
    }
    /// Versions between now and the newest, to be tried when that one does not fit.
    pub(super) fn between(&self, name: &str, now: &str, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Vec<String>> { if self.system == "cargo" { crates::Net::new(fetch, stop).between(name, now) } else { pypi::Net::new(fetch, stop).between(name, now) } }
}

impl Assistant {
    pub(super) fn package_place(&self, project: &str, id: &str) -> R<Place> { places(&self.project_root(project)?).into_iter().find(|p| p.id() == id).ok_or("NOT_FOUND") }
    /// Where a chat's package belongs; empty is npm.
    pub(super) fn package_kind(&self, project: &str, system: &str) -> String {
        let Ok(root) = self.project_root(project) else { return String::new() };
        if system == "npm" || system.is_empty() && root.join("package.json").is_file() { return String::new() }
        places(&root).iter().find(|p| system.is_empty() || p.system == system).map(Place::id).unwrap_or_else(|| system.into())
    }
    /// The answer to "Look for updates" names the services; an older one named only npm's.
    fn agreed(&self, project: &str) -> R<()> { let d = work::data(&*self.inner.db()?, project, "updates")?; if d["online"] == true && d["also"] == true { Ok(()) } else { Err("UPDATE_NEEDS_CONSENT") } }
    pub(super) fn other_updates(&self, project: &str) -> R<Vec<Value>> {
        let root = self.project_root(project)?;
        let saved = work::data(&*self.inner.db()?, project, "updates")?;
        let check = self.check_state(project)?;
        Ok(places(&root).iter().map(|p| {
            let (id, eco) = (p.id(), sort_of(p.system));
            let (all, bad) = match p.direct() { _ if p.lock.is_none() => (vec![], Some("UPDATE_CARGO_LOCK")), Ok(a) => (a, None), Err(code) => (vec![], Some(code)) };
            let newer = |v: &Value, now: &str| if v.as_str().is_some_and(|v| if p.system == "cargo" { updates::version(v).zip(updates::version(now)).is_some_and(|(a, b)| updates::order(&a, &b).is_gt()) } else { pypi::newer(v, now) }) { v.clone() } else { Value::Null };
            let mut all: Vec<Value> = all.into_iter().map(|(name, wanted, now, dev)| {
                let found = &saved["others"][&id][&name];
                let risky = check["findings"].as_array().into_iter().flatten().any(|f| f["kind"] == "vulnerable" && f["ecosystem"] == eco && f["path"].as_str().and_then(|p| p.rsplit_once(' ')).is_some_and(|(n, v)| pypi::plain(n) == pypi::plain(&name) && v == now));
                json!({"name":name,"wanted":wanted,"installed":now,"dev":dev,"scripts":false,"vulnerable":risky,"compatible":newer(&found["compatible"], &now),"newest":newer(&found["newest"], &now),"error":found["error"]})
            }).collect();
            all.sort_by_key(|p| (p["vulnerable"] != true, p["compatible"].is_null() && p["newest"].is_null(), p["name"].as_str().unwrap_or("").to_owned()));
            json!({"system":p.system,"id":id,"file":p.at(if p.system == "cargo" { "Cargo.toml" } else { "requirements.txt" }),"problem":bad,"packages":all})
        }).collect())
    }
    /// Newer versions of what comes from the public indexes.
    pub(super) fn look_for_others(&self, project: &str, fetch: Fetch) -> R<Value> {
        let root = self.project_root(project)?;
        let stop = || (self.inner.fence)().is_err();
        let mut out = Map::new();
        for p in places(&root) {
            let mut found = Map::new();
            let (mut rust, mut py) = (crates::Net::new(fetch, &stop), pypi::Net::new(fetch, &stop));
            for (name, _, now, _) in p.direct().unwrap_or_default().into_iter().take(200) {
                let mut newest = |spec: String| if p.system == "cargo" { rust.newest(&name, &spec) } else { py.newest(&name, &[spec]) };
                let near = if p.system == "cargo" { format!("^{now}") } else { pypi::major(&now).map_or(String::new(), |(a, b)| if a == 0 { format!(">={now},<0.{}", b + 1) } else { format!(">={now},<{}", a + 1) }) };
                let any = if p.system == "cargo" { "*".to_owned() } else { String::new() };
                let got = if now.is_empty() { Err("UPDATE_NOT_PUBLIC") } else { newest(near).and_then(|a| Ok((a, newest(any)?))) };
                match got { Ok((a, b)) => { found.insert(name, json!({"compatible":a,"newest":b})); } Err("UPDATE_NOT_PUBLIC") => { found.insert(name, json!({"error":"UPDATE_NOT_PUBLIC"})); } Err(code) => return Err(code) }
            }
            out.insert(p.id(), found.into());
        }
        Ok(out.into())
    }
    pub(super) fn prepare_other(&self, project: &str, place: &str, name: &str, to: &str, fetch: Fetch) -> R<Value> { self.prepare_for(project, place, name, to, None, fetch) }
    /// With `goal`, a package and version that must be gone afterwards.
    pub(super) fn prepare_for(&self, project: &str, place: &str, name: &str, to: &str, goal: Option<(&str, &str)>, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        self.agreed(project)?;
        let p = self.package_place(project, place)?;
        let (name, _, old, dev) = p.direct()?.into_iter().find(|d| d.0 == name || p.system == "pip" && d.0 == pypi::plain(name)).ok_or("NOT_FOUND")?;
        if (if p.system == "cargo" { updates::version(to).is_none() } else { pypi::key(to).is_none() }) || to.len() > 60 { return Err("NOT_FOUND") }
        let mut r = work_out(&p, &name, to, to, dev, None, &[], fetch, &|| (self.inner.fence)().is_err())?;
        if goal.is_some_and(|(n, v)| p.still(&r.files, n, v)) { return Err("UPDATE_STILL_THERE") }
        r.why.splice(0..0, [fact("from", &old), fact("to", to), fact(if same_line(p.system, &old, to) { "compatible" } else { "breaking" }, "")]);
        let check = self.check_state(project)?;
        let bad = check["findings"].as_array().into_iter().flatten().find(|f| f["kind"] == "vulnerable" && f["ecosystem"] == sort_of(p.system) && f["path"].as_str().and_then(|x| x.rsplit_once(' ')).is_some_and(|(n, v)| { let (name, old) = goal.unwrap_or((&name, &old)); pypi::plain(n) == pypi::plain(name) && v == old })).cloned();
        if let Some((n, v)) = goal { r.why.insert(0, fact("within", &format!("{n} {v}"))) }
        if let Some(f) = &bad { r.why.insert(0, fact("repairs", &format!("{} · {}", f["severity"].as_str().unwrap_or("unknown"), f["note"].as_str().unwrap_or("")))) }
        let id = proposals::propose(&self.inner, project, "update", &format!("Update {name} to {to}"), &json!(r.why), r.files)?;
        if bad.is_some_and(|f| f["severity"] == "critical") { store::one(&*self.inner.db()?, "UPDATE records SET data=json_set(data,'$.level','critical') WHERE id=?1", &[&id])?; }
        Ok(json!({"id":id}))
    }
    /// The same rules as for npm; a standing permission names `cargo:serde` or `pip:flask`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_other(&self, project: &str, conversation: Option<&str>, place: &str, name: &str, wanted: &str, dev: bool, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        self.agreed(project)?;
        let p = self.package_place(project, place)?;
        let name = if p.system == "pip" { pypi::plain(name) } else { name.trim().to_owned() };
        if p.direct()?.iter().any(|d| d.0 == name) { return Err("PACKAGE_THERE") }
        let stop = || (self.inner.fence)().is_err();
        let wanted = wanted.trim();
        let to = if p.system == "cargo" { crates::Net::new(fetch, &stop).newest(&name, if wanted.is_empty() { "*" } else { wanted })? } else { pypi::Net::new(fetch, &stop).newest(&name, &[if wanted.starts_with(|c: char| c.is_ascii_digit()) { format!("=={wanted}") } else { wanted.into() }])? }.ok_or("UPDATE_UNRESOLVED")?;
        let mut r = work_out(&p, &name, &to, &to, dev, None, &[], fetch, &stop)?;
        r.why.insert(0, fact("to", &to));
        let plain = r.plain && r.changed.iter().all(|c| c["version"].is_string());
        let id = proposals::propose(&self.inner, project, "update", &format!("Add the package {name} {to}"), &json!(r.why), r.files)?;
        if plain { if let Some(g) = standing::cover(&self.inner, project, conversation, "package", &[format!("{}:{name}", p.system)], "", None)? { proposals::apply(&self.inner, &id, &format!("standing:{g}"))?; return Ok(json!({"id":id,"applied":true})) } }
        Ok(json!({"id":id,"applied":false}))
    }
    /// Where a known weakness of this kind can be repaired.
    pub(super) fn repair(&self, project: &str, ecosystem: &str, name: &str, version: &str, to: &str, fetch: Fetch) -> R<Value> {
        if ecosystem == "npm" {
            let (_, manifest, _, lock) = self.npm_files(project)?;
            let top = lock.as_deref().and_then(|l| serde_json::from_str::<Value>(l).ok()).map(|l| l["packages"][format!("node_modules/{name}")]["version"].clone()).unwrap_or_default();
            if ["dependencies", "devDependencies"].iter().any(|k| manifest[k][name].is_string()) && top == version { return self.prepare_update(project, name, to, fetch) }
            return self.repair_npm(project, name, version, to, fetch);
        }
        let all = places(&self.project_root(project)?);
        if let Some(hit) = all.iter().find(|p| sort_of(p.system) == ecosystem && p.direct().is_ok_and(|d| d.iter().any(|d| pypi::plain(&d.0) == pypi::plain(name) && d.2 == version))) { return self.prepare_other(project, &hit.id(), name, to, fetch) }
        let hit = all.into_iter().find(|p| sort_of(p.system) == ecosystem && p.still(&[], name, version)).ok_or("NOT_FOUND")?;
        self.repair_deep(project, &hit, name, version, to, fetch)
    }
    fn offer_repair(&self, project: &str, name: &str, bad: &str, to: &str, mut why: Vec<Value>, files: Vec<(String, Option<String>)>) -> R<Value> {
        why.splice(0..0, [fact("within", &format!("{name} {bad}")), fact("from", bad), fact("to", to), fact("lifted", "")]);
        self.offer(project, name, bad, &format!("Update {name} to {to}"), why, files)
    }
    /// First the package alone, if everyone who uses it accepts a safe
    /// version; else the package of the project that brings it along.
    fn repair_npm(&self, project: &str, name: &str, bad: &str, safe: &str, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        let (_, manifest, _, lock) = self.npm_files(project)?;
        if work::data(&*self.inner.db()?, project, "updates")?["online"] != true { return Err("UPDATE_NEEDS_CONSENT") }
        let known = Default::default();
        let once = super::together::asked_once(fetch, &known);
        let fetch: Fetch = &once;
        let stop = || (self.inner.fence)().is_err();
        let lock = lock.ok_or("UPDATE_LOCK_FORMAT")?;
        match updates::lift(&manifest, &lock, name, bad, safe, fetch, &|| (self.inner.fence)().is_err()) {
            Ok(p) if !updates::holds(&p.lock, name, bad) && updates::known_problems(&p.changed, fetch)?.is_empty() => {
                let mut why = vec![fact("packages", &shown(&p.changed)), fact("safe", "")];
                for n in &p.notes { why.push(warn(n["kind"].as_str().unwrap_or(""), &format!("{} → {}", n["package"].as_str().unwrap_or(""), n["needs"].as_str().or(n["wants"].as_str()).unwrap_or("")))) }
                return self.offer_repair(project, name, bad, &p.to, why, vec![("package-lock.json".into(), Some(p.lock))]);
            }
            Err(code) if !STUCK.contains(&code) => return Err(code),
            _ => {}
        }
        let locked: Value = serde_json::from_str(&lock).map_err(|_| "UPDATE_LOCK_FORMAT")?;
        for direct in updates::leads(&lock, name, bad)?.iter().take(3) {
            let now = locked["packages"][format!("node_modules/{direct}")]["version"].as_str().unwrap_or("").to_owned();
            let info = match updates::ask(direct, fetch, &mut Default::default()) { Ok(i) => i, Err("UPDATE_NOT_PUBLIC") => continue, Err(code) => return Err(code) };
            let mut tries: Vec<String> = [format!("^{now}"), "*".into()].iter().filter_map(|r| updates::best(&info, &[r])).filter(|v| *v != now).collect();
            tries.extend(updates::between(&info, &now));
            let mut once = Vec::new();
            for t in tries { if !once.contains(&t) { once.push(t) } }
            // The first that every other package accepts, before one that only helps.
            let (_, _, text, _) = self.npm_files(project)?;
            let fits = |to: &String| -> R<bool> { let (range, _) = updates::renewed(&text, &manifest, direct, to)?; match updates::plan(&manifest, &lock, direct, to, &range, fetch, &stop) { Ok(p) => Ok(!updates::holds(&p.lock, name, bad) && !p.notes.iter().any(|n| n["kind"] == "peer")), Err(c) if STUCK.contains(&c) => Ok(false), Err(c) => Err(c) } };
            let mut good = None;
            for t in &once { if fits(t)? { good = Some(t.clone()); break } }
            if let Some(g) = good { once.retain(|t| *t != g); once.insert(0, g) }
            for to in once { match self.prepare_npm(project, direct, &to, Some((name, bad)), fetch) { Ok(v) => return Ok(v), Err(code) if STUCK.contains(&code) => {} Err(code) => return Err(code) } }
        }
        self.repair_together(project, None, name, bad, safe, fetch)
    }
    fn repair_deep(&self, project: &str, p: &Place, name: &str, bad: &str, safe: &str, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        self.agreed(project)?;
        let stop = || (self.inner.fence)().is_err();
        match work_out(p, name, safe, safe, false, Some(bad), &[], fetch, &stop) {
            Ok(r) if !p.still(&r.files, name, bad) => { let to = r.changed.iter().find(|c| c["name"].as_str().is_some_and(|n| pypi::plain(n) == pypi::plain(name))).and_then(|c| c["version"].as_str()).unwrap_or(safe).to_owned(); return self.offer_repair(project, name, bad, &to, r.why, r.files) }
            Err(code) if !STUCK.contains(&code) => return Err(code),
            _ => {}
        }
        let mut net = pypi::Net::new(fetch, &stop);
        let leads = if p.system == "cargo" { crates::Lock::read(files_text(&p.lock))?.leads(&crates::own(&p.manifest)?.0, name, bad) } else { match &p.inner { Some(i) => pypi::leads(i, &p.manifest, name, &mut net)?, None => vec![] } };
        for direct in leads.iter().take(3) {
            let Some(now) = p.direct()?.into_iter().find(|d| d.0 == *direct).map(|d| d.2) else { continue };
            let (near, any) = match p.newest(direct, &now, fetch, &stop) { Ok(x) => x, Err("UPDATE_NOT_PUBLIC") => continue, Err(code) => return Err(code) };
            let mut tries: Vec<String> = [near, any].into_iter().flatten().filter(|v| *v != now).collect();
            tries.dedup();
            for t in p.between(direct, &now, fetch, &stop)? { if !tries.contains(&t) { tries.push(t) } }
            for to in tries { match self.prepare_for(project, &p.id(), direct, &to, Some((name, bad)), fetch) { Ok(v) => return Ok(v), Err(code) if STUCK.contains(&code) => {} Err(code) => return Err(code) } }
        }
        self.repair_together(project, Some(p), name, bad, safe, fetch)
    }
}
/// Direct packages of the other systems, for the vulnerability check: (kind, plain name) → development only.
pub(super) fn direct(root: &Path) -> std::collections::BTreeMap<(String, String), bool> {
    let mut out = std::collections::BTreeMap::new();
    for p in places(root) { for (n, _, _, dev) in p.direct().unwrap_or_default() { let d = out.entry((sort_of(p.system).to_owned(), pypi::plain(&n))).or_insert(true); *d &= dev } }
    out
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use super::super::services::Bench;
    pub(in super::super) fn both(url: &str, body: Option<&Value>) -> R<(u16, Value)> {
        if url.starts_with("https://pypi.org/") || body.is_some_and(|b| b["queries"][0]["package"]["ecosystem"] == "PyPI") { pypi::tests::index(url, body) } else { crates::tests::index(url, body) }
    }
    pub(in super::super) fn bench() -> Bench {
        let b = Bench::new();
        let root = b.dir.join("project");
        std::fs::create_dir_all(root.join("tools")).unwrap();
        for (f, t) in [("Cargo.toml", crates::tests::MANIFEST.to_owned()), ("Cargo.lock", crates::tests::locked()), ("tools/requirements.in", "web~=1.0\n".into()), ("tools/requirements.txt", pypi::tests::pinned()), ("tools/.python-version", "3.12\n".into())] { std::fs::write(root.join(f), t).unwrap() }
        b
    }
    #[test]
    fn rust_and_python_packages_are_updated_and_added_with_approval_and_undone() {
        let b = bench();
        let read = |f: &str| std::fs::read_to_string(b.dir.join("project").join(f)).unwrap();
        assert_eq!(b.a.prepare_other(&b.project, "cargo", "list", "1.4.0", &both).err(), Some("UPDATE_NEEDS_CONSENT"));
        let s = b.a.updates(&b.project).unwrap();
        assert_eq!((s["others"][0]["id"].clone(), s["others"][1]["id"].clone(), s["packages"].clone()), (json!("cargo"), json!("pip:tools"), json!([])));
        let s = b.a.look_for_updates(&b.project, &both).unwrap();
        let row = |s: &Value, n: usize, name: &str| s["others"][n]["packages"].as_array().unwrap().iter().find(|p| p["name"] == name).cloned().unwrap();
        let l = row(&s, 0, "list");
        assert_eq!((l["installed"].clone(), l["compatible"].clone(), l["newest"].clone()), (json!("1.0.0"), json!("1.4.0"), json!("2.0.0")));
        assert_eq!(row(&s, 1, "web")["newest"], "2.0", "an early version is not offered");
        let id = b.a.prepare_other(&b.project, "cargo", "list", "1.4.0", &both).unwrap()["id"].as_str().unwrap().to_owned();
        assert_eq!(read("Cargo.toml"), crates::tests::MANIFEST, "nothing changes before the approval");
        b.a.decide_proposal(&id, true, false).unwrap();
        assert!(read("Cargo.toml").contains("\"1.4.0\"") && read("Cargo.lock").contains("tiny\"\nversion = \"0.2.1\""));
        b.a.undo_proposal(&id).unwrap();
        assert_eq!((read("Cargo.toml"), read("Cargo.lock")), (crates::tests::MANIFEST.into(), crates::tests::locked()));
        let id = b.a.prepare_other(&b.project, "pip:tools", "web", "2.0", &both).unwrap()["id"].as_str().unwrap().to_owned();
        b.a.decide_proposal(&id, true, false).unwrap();
        assert!(read("tools/requirements.in") == "web~=2.0\n" && read("tools/requirements.txt").contains("parts==2.1.post1 \\\n    --hash=sha256:"));
        // New packages: the same doors as npm.
        for (place, name, code) in [("cargo", "weak", "UPDATE_VULNERABLE"), ("cargo", "forged", "UPDATE_UNVERIFIED_FILE"), ("cargo", "list", "PACKAGE_THERE"), ("cargo", "../x", "UPDATE_NOT_PUBLIC"), ("pip:tools", "weak", "UPDATE_VULNERABLE"), ("pip:tools", "sdist", "UPDATE_UNRESOLVED"), ("pip", "speed", "NOT_FOUND")] { assert_eq!(b.a.add_other(&b.project, None, place, name, "", false, &both).err(), Some(code), "{name}") }
        // A standing permission counts only for its own system, and never for code that runs while building.
        b.a.grant_standing(&b.project, "package", &["speed".into(), "cargo:macro".into(), "cargo:extra".into()], "", 100, 5, 1).unwrap();
        assert_eq!(b.a.add_other(&b.project, None, "pip:tools", "Speed", "", false, &both).unwrap()["applied"], false);
        assert_eq!(b.a.add_other(&b.project, None, "cargo", "macro", "", false, &both).unwrap()["applied"], false);
        assert_eq!(b.a.add_other(&b.project, None, "cargo", "extra", "1", true, &both).unwrap()["applied"], true);
        assert!(read("Cargo.toml").contains("[dev-dependencies]\nextra = \"1.2.0\""));
    }
    #[test]
    fn known_weaknesses_of_rust_and_python_packages_get_a_prepared_repair() {
        let b = bench();
        let osv = |url: &str, body: Option<&Value>| {
            if let Some(q) = body { return Ok((200, json!({"results":q["queries"].as_array().unwrap().iter().map(|q| match (q["package"]["name"].as_str().unwrap(), q["version"].as_str().unwrap()) { ("list", "1.0.0") => json!({"vulns":[{"id":"R-1"}]}), ("web", "1.0") => json!({"vulns":[{"id":"P-1"}]}), _ => json!({}) }).collect::<Vec<_>>()}))) }
            match url.rsplit('/').next().unwrap() {
                "R-1" => Ok((200, json!({"id":"R-1","database_specific":{"severity":"CRITICAL"},"affected":[{"package":{"name":"list","ecosystem":"crates.io"},"ranges":[{"type":"SEMVER","events":[{"introduced":"0.0.0-0"},{"fixed":"1.4.0"}]}]}]}))),
                "P-1" => Ok((200, json!({"id":"P-1","database_specific":{"severity":"HIGH"},"affected":[{"package":{"name":"Web","ecosystem":"PyPI"},"ranges":[{"type":"ECOSYSTEM","events":[{"introduced":"0"},{"fixed":"2.0"}]}]}]}))),
                _ => both(url, None),
            }
        };
        b.a.look_for_updates(&b.project, &osv).unwrap();
        b.call(json!({"op":"save_check","id":b.project,"every":0,"online":true,"max_lines":800})).unwrap();
        b.a.check(&b.project, false, &osv).unwrap();
        let s = b.a.check_state(&b.project).unwrap();
        let bad: Vec<&Value> = s["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == "vulnerable").collect();
        assert_eq!(bad.iter().map(|f| (f["path"].as_str().unwrap(), f["certainty"].as_str().unwrap(), f["fixed"].as_str().unwrap(), f["direct"] == true)).collect::<Vec<_>>(), [("list 1.0.0", "confirmed", "1.4.0", true), ("web 1.0", "confirmed", "2.0", true)]);
        let r = b.a.mend(&b.project, &osv).unwrap();
        assert_eq!(r["proposed"], json!(["Update list to 1.4.0", "Update web to 2.0"]), "{r}");
        let all = store::rows(&*b.a.inner.db().unwrap(), "SELECT data FROM records WHERE kind='proposal' AND state='open' ORDER BY name", &[]).unwrap();
        let d: Value = serde_json::from_str(all[0]["data"].as_str().unwrap()).unwrap();
        assert!(d["level"] == "critical" && all[0]["data"].as_str().unwrap().contains("update_repairs"));
        // The same repair is not proposed a second time.
        assert_eq!(b.a.mend(&b.project, &osv).unwrap()["proposed"], json!([]));
    }
    #[test]
    fn weak_crates_and_python_packages_that_came_along_are_repaired_too() {
        let b = bench();
        let root = b.dir.join("project");
        b.a.look_for_updates(&b.project, &both).unwrap();
        let row = |id: &Value| store::row(&b.a.inner.db().unwrap(), "SELECT name,data FROM records WHERE id=?1", &[&id.as_str()]).unwrap();
        // `tiny` 0.1 cannot become 0.2 below `list` 1.0.0; a newer `list` brings the safe one.
        let newer = |url: &str, body: Option<&Value>| { let mut r = both(url, body)?; if url.ends_with("/li/st/list") { if let Some(all) = r.1.as_array_mut() { all.retain(|v| v["vers"] == "1.0.0" || v["vers"] == "1.4.0") } } if url.ends_with("/ti/ny/tiny") { let mut v = r.1[0].clone(); v["vers"] = "0.1.9".into(); v["cksum"] = crates::tests::sum("tiny", "0.1.9").into(); r.1.as_array_mut().unwrap().push(v) } Ok(r) };
        let id = b.a.repair(&b.project, "crates.io", "tiny", "0.1.5", "0.1.8", &newer).unwrap()["id"].clone();
        let r = row(&id);
        assert!(r["name"] == "Update tiny to 0.1.9" && r["data"].as_str().unwrap().contains("update_lifted") && r["data"].as_str().unwrap().contains("tiny 0.1.5"), "{r}");
        let id = b.a.repair(&b.project, "crates.io", "tiny", "0.1.5", "0.2.0", &newer).unwrap()["id"].clone();
        assert_eq!(row(&id)["name"], "Update list to 1.4.0");
        assert_eq!(b.a.repair(&b.project, "crates.io", "tiny", "9.9.9", "10.0.0", &newer), Err("NOT_FOUND"));
        // Python: `parts` below 2 is what `web` 1.0 asks for.
        let id = b.a.repair(&b.project, "PyPI", "parts", "1.5", "2.0", &newer).unwrap()["id"].clone();
        assert_eq!(row(&id)["name"], "Update web to 2.0");
        let more = |url: &str, body: Option<&Value>| if url.ends_with("/parts/1.9/json") || url.ends_with("/pypi/parts/json") { let mut r = both("https://pypi.org/pypi/parts/1.5/json", None)?; if url.ends_with("/pypi/parts/json") { r = both(url, None)?; let f = r.1["releases"]["1.5"].clone(); r.1["releases"]["1.9"] = f } Ok(r) } else { both(url, body) };
        let id = b.a.repair(&b.project, "PyPI", "parts", "1.5", "1.8", &more).unwrap()["id"].clone();
        assert!(row(&id)["name"] == "Update parts to 1.9" && std::fs::read_to_string(root.join("tools/requirements.in")).unwrap() == "web~=1.0\n");
    }
}
