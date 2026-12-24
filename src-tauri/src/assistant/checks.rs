//! Checks a connected project without running any of its code and without AI:
//! leaked secrets, unfinished merges, large, tangled, copied or unused code and
//! dependency risks. With the owner's consent per project it also asks osv.dev
//! about known vulnerabilities and GitHub about public build results.
use super::{files, redact, store::{self, R}, Assistant};
use crate::development::project_access as access;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, hash::{Hash, Hasher}, io::Read, path::Path};

const LOCK_LIMIT: u64 = 24 << 20;
const TEXT_LIMIT: usize = 64 << 20;
/// Equal consecutive lines, ignoring blank and trivial ones, that count as a copy.
const COPY: usize = 10;
const CODE: &[&str] = &["rs", "js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "java", "kt", "cs", "go", "rb", "php", "swift", "c", "h", "cc", "cpp", "hpp", "scala", "dart", "sql", "sh", "ps1"];

/// Asks one of the two fixed services: address, then an optional JSON body.
pub(super) type Fetch<'a> = &'a dyn Fn(&str, Option<&Value>) -> R<(u16, Value)>;

fn finding(kind: &str, level: &str, path: &str, line: Option<usize>, note: &str, link: Option<String>) -> Value {
    // The line may move while the problem stays the same, so it is not in the key.
    json!({"key":files::sha(format!("{kind}\n{path}\n{note}").as_bytes())[..24],"kind":kind,"level":level,"path":path,"line":line,"note":note,"link":link})
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Debug)]
struct Package { ecosystem: &'static str, name: String, version: String }
#[derive(Default)]
struct Locked { public: BTreeSet<Package>, scripts: Vec<String>, foreign: Vec<String> }

fn npm(text: &str, out: &mut Locked) -> Option<()> {
    let lock: Value = serde_json::from_str(text).ok()?;
    for (at, p) in lock["packages"].as_object()? {
        let Some((_, name)) = at.rsplit_once("node_modules/") else { continue };
        if p["link"] == true { continue }
        let (name, from) = (p["name"].as_str().unwrap_or(name), p["resolved"].as_str().unwrap_or(""));
        if p["hasInstallScript"] == true { out.scripts.push(name.into()) }
        // Only names from the public registry may ever leave this computer.
        if from.starts_with("https://registry.npmjs.org/") { if let Some(v) = p["version"].as_str() { out.public.insert(Package { ecosystem: "npm", name: name.into(), version: v.into() }); } }
        else if from.starts_with("git") || from.starts_with("http") { out.foreign.push(name.into()) }
    }
    Some(())
}
/// `[[package]]` tables as written by Cargo, Poetry and uv.
fn tables(text: &str, file: &str, out: &mut Locked) {
    for part in text.split("[[package]]").skip(1) {
        let value = |key: &str| part.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('=').map(str::trim));
        let plain = |key: &str| value(key).map(|v| v.trim_matches('"').to_owned());
        let (Some(name), Some(version), source) = (plain("name"), plain("version"), value("source").unwrap_or("")) else { continue };
        let (ecosystem, public, local) = match file {
            "cargo.lock" => ("crates.io", source.contains("//github.com/rust-lang/crates.io-index") || source.contains("//index.crates.io"), source.is_empty()),
            "uv.lock" => ("PyPI", source.contains("\"https://pypi.org/simple\""), !source.contains("git") && !source.contains("url")),
            _ => ("PyPI", !part.contains("[package.source]"), false),
        };
        if public { out.public.insert(Package { ecosystem, name, version }); } else if !local { out.foreign.push(name) }
    }
}
fn pinned(text: &str, out: &mut Locked) {
    // Another index may hold private packages with these names.
    if text.contains("index-url") || text.contains("find-links") { return }
    for line in text.lines() {
        let line = line.split(['#', ';']).next().unwrap_or("").trim();
        let Some((name, version)) = line.split_once("==") else { continue };
        let (name, version) = (name.split('[').next().unwrap_or("").trim(), version.split_whitespace().next().unwrap_or(""));
        let fine = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-+!".contains(c));
        if fine(name) && fine(version) { out.public.insert(Package { ecosystem: "PyPI", name: name.into(), version: version.into() }); }
    }
}
fn lock_text(path: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(path).ok()?.take(LOCK_LIMIT + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= LOCK_LIMIT).then_some(text)
}

pub(super) struct Scan { findings: Vec<Value>, files: usize, packages: BTreeSet<Package>, cut: bool }
pub(super) fn scan(root: &Path, max_lines: usize, stop: &dyn Fn() -> bool) -> R<Scan> {
    let (mut found, mut read, mut total) = (Vec::new(), 0usize, 0usize);
    let (mut locked, mut manifests, mut lock_dirs) = (Locked::default(), Vec::<(String, String)>::new(), BTreeSet::<String>::new());
    let mut seen: HashMap<u64, (usize, usize)> = HashMap::new();
    let (mut names, mut copies) = (Vec::<String>::new(), BTreeMap::<(usize, usize), (usize, usize)>::new());
    // One unread file may hold the only use of a name, so then nothing is called unused.
    let (mut used, mut complete) = (super::unused::Names::default(), true);
    let cut = files::walk(root, stop, &mut |relative, path, size| {
        let (dir, name) = relative.rsplit_once('/').unwrap_or(("", relative));
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "package-lock.json" | "cargo.lock" | "poetry.lock" | "uv.lock" => {
                lock_dirs.insert(dir.into());
                match lock_text(path) {
                    Some(t) if name == "package-lock.json" => { if npm(&t, &mut locked).is_none() { found.push(finding("lock_unreadable", "low", relative, None, "", None)) } }
                    Some(t) => tables(&t, &name, &mut locked),
                    None => found.push(finding("lock_unreadable", "low", relative, None, "", None)),
                }
                return true;
            }
            "yarn.lock" | "pnpm-lock.yaml" | "bun.lock" | "bun.lockb" => { lock_dirs.insert(dir.into()); return true }
            _ => {}
        }
        if size > files::MAX_READ || [".map", ".min.js", ".min.css", ".svg", ".lock"].iter().any(|e| name.ends_with(e)) {
            if size > files::MAX_READ && name.rsplit_once('.').is_some_and(|(_, e)| CODE.contains(&e)) { complete = false }
            return true;
        }
        if total > TEXT_LIMIT { return false }
        let Some(text) = std::fs::read(path).ok().filter(|b| !b.contains(&0)).and_then(|b| String::from_utf8(b).ok()) else { return true };
        (read, total) = (read + 1, total + text.len());
        if name.starts_with("requirements") && name.ends_with(".txt") { pinned(&text, &mut locked) }
        if name == "package.json" && serde_json::from_str::<Value>(&text).is_ok_and(|v| ["dependencies", "devDependencies"].iter().any(|k| v[k].as_object().is_some_and(|d| !d.is_empty()))) { manifests.push((dir.into(), relative.into())) }

        used.read(relative, name.rsplit_once('.').map_or("", |(_, e)| e), &text);

        let clean = redact::redact(&text);
        if clean != text {
            // Key blocks shorten the text, so later line numbers are not used.
            let line = text.lines().zip(clean.lines()).position(|(a, b)| a != b).map(|n| n + 1);
            found.push(finding("secret", "high", relative, line, "", None));
        }
        let mark = |m: &str| text.lines().position(|l| l.starts_with(m));
        if let (Some(at), Some(_)) = (mark("<<<<<<< "), mark(">>>>>>> ")) { found.push(finding("merge_marker", "high", relative, Some(at + 1), "", None)) }

        if !name.rsplit_once('.').is_some_and(|(_, e)| CODE.contains(&e)) { return true }
        let (lines, branches) = (text.lines().count(), text.lines().map(branches).sum::<usize>());
        if lines > max_lines { found.push(finding("large_file", "low", relative, None, "", None)); let last = found.len() - 1; found[last]["count"] = lines.into() }
        // Long and full of decisions; a long plain table of data is not flagged.
        if branches > 120 && branches * 5 > lines { found.push(finding("complex_file", "low", relative, None, "", None)); let last = found.len() - 1; found[last]["count"] = branches.into() }

        let me = names.len();
        names.push(relative.into());
        let kept: Vec<(usize, &str)> = text.lines().enumerate().map(|(n, l)| (n + 1, l.trim())).filter(|(_, l)| l.chars().filter(|c| c.is_alphanumeric()).count() > 3 && !["import ", "use ", "from ", "#include", "using ", "//", "#", "*"].iter().any(|p| l.starts_with(p))).collect();
        for w in kept.windows(COPY) {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for (_, l) in w { l.hash(&mut h) }
            match seen.get(&h.finish()) {
                Some(&(other, _)) if other == me => {}
                Some(&(other, line)) => { copies.entry((other, me)).or_insert((0, line)).0 += 1 }
                None => { seen.insert(h.finish(), (me, w[0].0)); }
            }
        }
        true
    })?;
    if stop() { return Err("CANCELLED") }
    for ((a, b), (windows, line)) in copies {
        let count = windows + COPY - 1;
        if count >= 25 { let mut f = finding("duplicate_code", "low", &names[a], Some(line), &names[b], None); f["count"] = count.into(); found.push(f) }
    }
    if complete && !cut {
        for (path, line, name, shared) in used.unused().into_iter().take(100) { found.push(finding(if shared { "unused_export" } else { "unused_code" }, "low", &path, Some(line), &name, None)) }
    }
    for (dir, path) in manifests { if !lock_dirs.contains(&dir) && !lock_dirs.contains("") { found.push(finding("no_lockfile", "medium", &path, None, "", None)) } }
    let mut group = |kind: &str, mut list: Vec<String>| { list.sort(); list.dedup(); if !list.is_empty() { let mut f = finding(kind, "low", "", None, &list.iter().take(12).cloned().collect::<Vec<_>>().join(", "), None); f["count"] = list.len().into(); found.push(f) } };
    group("install_scripts", locked.scripts);
    group("other_source", locked.foreign);
    if root.join(".git").exists() {
        // File names only. Examples such as .env.example are meant to be shared.
        let listed = files::git(root, &["ls-files", "--", ":(icase,glob)**/.env*", ":(icase,glob)**/*.pem", ":(icase,glob)**/*.key", ":(icase,glob)**/id_*", ":(icase,glob)**/*credentials*", ":(icase,glob)**/secrets.json", ":(icase,glob)**/.npmrc", ":(icase,glob)**/.pypirc", ":(icase,glob)**/.netrc"], false, stop)?;
        for path in listed.text.lines().filter(|_| listed.ok) {
            let name = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
            if access::secret_name(&name) && ![".example", ".sample", ".template"].iter().any(|e| name.ends_with(e)) { found.push(finding("secret_file", "high", path, None, "", None)) }
        }
    }
    Ok(Scan { findings: found, files: read, packages: locked.public, cut })
}
pub(super) fn branches(line: &str) -> usize {
    let line = line.trim();
    if line.starts_with("//") || line.starts_with('#') || line.starts_with('*') { return 0 }
    line.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| matches!(*w, "if" | "elif" | "for" | "while" | "case" | "catch" | "except" | "match" | "switch")).count() + line.matches("&&").count() + line.matches("||").count()
}

/// Known vulnerabilities by name and version. Nothing else is sent.
fn vulnerabilities(packages: &BTreeSet<Package>, fetch: Fetch) -> R<Vec<Value>> {
    let (all, mut out) = (packages.iter().collect::<Vec<_>>(), Vec::new());
    for part in all.chunks(500) {
        let ask = json!({"queries":part.iter().map(|p| json!({"package":{"name":p.name,"ecosystem":p.ecosystem},"version":p.version})).collect::<Vec<_>>()});
        let (status, answer) = fetch("https://api.osv.dev/v1/querybatch", Some(&ask))?;
        let results = answer["results"].as_array().filter(|r| status == 200 && r.len() == part.len()).ok_or("CHECK_SERVICE_UNREACHABLE")?;
        for (p, r) in part.iter().zip(results) {
            let ids: Vec<&str> = r["vulns"].as_array().into_iter().flatten().filter_map(|v| v["id"].as_str()).filter(|id| id.len() < 60 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).collect();
            if let Some(first) = ids.first() { let mut f = finding("vulnerable", "high", &format!("{} {}", p.name, p.version), None, &ids.iter().take(5).copied().collect::<Vec<_>>().join(", "), Some(format!("https://osv.dev/vulnerability/{first}"))); f["ecosystem"] = p.ecosystem.into(); out.push(f) }
        }
    }
    Ok(out)
}
/// Important findings for a project profile.
pub(super) fn risks(root: &Path, stop: &dyn Fn() -> bool) -> R<Vec<Value>> { Ok(scan(root, 800, stop)?.findings.into_iter().filter(|f| f["level"] != "low" || f["kind"] == "install_scripts").collect()) }
/// Failed checks on the last pushed commit of a public GitHub repository.
fn builds(root: &Path, fetch: Fetch, stop: &dyn Fn() -> bool) -> R<Vec<Value>> {
    let git = |args: &[&str]| files::git(root, args, false, stop).ok().filter(|o| o.ok).map(|o| o.text.trim().to_owned());
    let Some((owner, name)) = git(&["remote", "get-url", "origin"]).as_deref().and_then(super::engine::github) else { return Ok(Vec::new()) };
    let Some(sha) = git(&["rev-parse", "@{upstream}"]).filter(|s| s.len() >= 40 && s.chars().all(|c| c.is_ascii_hexdigit())) else { return Ok(Vec::new()) };
    let (status, answer) = fetch(&format!("https://api.github.com/repos/{owner}/{name}/commits/{sha}/check-runs?per_page=100"), None)?;
    match status {
        200 => {}
        // A token for chosen repositories cannot read checks, but it can read runs of GitHub Actions.
        403 | 404 => {
            let (status, answer) = fetch(&format!("https://api.github.com/repos/{owner}/{name}/actions/runs?head_sha={sha}&per_page=100"), None)?;
            if status != 200 { return Err("CHECK_BUILDS_NOT_PUBLIC") }
            return Ok(failed(&answer["workflow_runs"], &owner, &name, &sha));
        }
        422 => return Err("CHECK_BUILDS_NOT_PUBLIC"), _ => return Err("CHECK_SERVICE_UNREACHABLE") }
    Ok(failed(&answer["check_runs"], &owner, &name, &sha))
}
fn failed(runs: &Value, owner: &str, name: &str, sha: &str) -> Vec<Value> {
    let base = format!("https://github.com/{owner}/{name}/");
    runs.as_array().into_iter().flatten().filter(|c| matches!(c["conclusion"].as_str(), Some("failure" | "timed_out" | "startup_failure")))
        .map(|c| finding("build_failed", "high", &files::clip(c["name"].as_str().unwrap_or("?"), 100), None, &sha[..10], c["html_url"].as_str().filter(|u| u.starts_with(&base)).map(str::to_owned))).collect()
}

impl Assistant {
    pub(super) fn check_state(&self, project: &str) -> R<Value> {
        let db = self.inner.db()?;
        let mut v = db.query_row("SELECT every,online,max_lines,checked_ms,files,findings,ignored,error,online_error,next_ms FROM checks WHERE project_id=?1", [project], |r| Ok(json!({
            "every":r.get::<_, i64>(0)?,"online":r.get::<_, bool>(1)?,"max_lines":r.get::<_, i64>(2)?,"checked_ms":r.get::<_, Option<i64>>(3)?,"files":r.get::<_, i64>(4)?,
            "findings":r.get::<_, String>(5)?,"ignored":r.get::<_, String>(6)?,"error":r.get::<_, Option<String>>(7)?,"online_error":r.get::<_, Option<String>>(8)?,"next_ms":r.get::<_, Option<i64>>(9)?}))).optional().map_err(store::db_err)?
            .unwrap_or_else(|| json!({"every":0,"online":false,"max_lines":800,"checked_ms":null,"files":0,"findings":"[]","ignored":"[]","error":null,"online_error":null,"next_ms":null}));
        for k in ["findings", "ignored"] { v[k] = v[k].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(json!([])) }
        v["running"] = self.inner.checking.try_lock().is_err().into();
        Ok(v)
    }
    pub(super) fn save_check(&self, project: &str, every: i64, online: bool, max_lines: i64) -> R<Value> {
        if ![0, 60, 1440, 10_080].contains(&every) || !(100..=20_000).contains(&max_lines) { return Err("SETTING_REJECTED") }
        let next = (every > 0).then(|| store::now_ms() + every * 60_000);
        let db = self.inner.db()?;
        store::row(&db, "SELECT id FROM projects WHERE id=?1", &[&project])?;
        store::exec(&db, "INSERT INTO checks(project_id,every,online,max_lines,next_ms) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(project_id) DO UPDATE SET every=?2,online=?3,max_lines=?4,next_ms=CASE WHEN every=?2 THEN next_ms ELSE ?5 END", &[&project, &every, &online, &max_lines, &next])?;
        Ok(Value::Null)
    }
    pub(super) fn ignore_finding(&self, project: &str, key: &str, on: bool) -> R<Value> {
        if key.len() != 24 { return Err("NOT_FOUND") }
        let state = self.check_state(project)?;
        let mut list: Vec<&str> = state["ignored"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|k| *k != key).collect();
        if on { list.push(key) }
        store::one(&*self.inner.db()?, "UPDATE checks SET ignored=?2 WHERE project_id=?1", &[&project, &json!(list).to_string()])?;
        Ok(Value::Null)
    }
    /// Checks one project and records the result. In the background it stops
    /// with the safety controller and announces only problems that are new.
    pub(super) fn check(&self, project: &str, background: bool, fetch: Fetch) -> R<Value> {
        let _one = self.inner.checking.try_lock().map_err(|_| "CHECK_RUNNING")?;
        let stop = || background && (self.inner.fence)().is_err();
        let signed = |url: &str, body: Option<&Value>| self.signed(url, body, fetch);
        let before = self.check_state(project)?;
        let outcome = self.project_root(project).and_then(|root| {
            let mut s = scan(&root, before["max_lines"].as_u64().unwrap_or(800) as usize, &stop)?;
            let mut online_error = None;
            if before["online"] == true {
                for (kind, part) in [("vulnerable", vulnerabilities(&s.packages, fetch)), ("build_failed", builds(&root, &signed, &stop))] {
                    match part {
                        Ok(more) => { let more = if kind == "vulnerable" { super::triage::verify(&root, more, fetch, &stop)? } else { more }; s.findings.extend(more) }
                        // An unanswered question does not mean the problem is gone.
                        Err(code) => { online_error = Some(code); s.findings.extend(before["findings"].as_array().into_iter().flatten().filter(|f| f["kind"] == kind).cloned()) }
                    }
                }
            }
            let (adapters, standards, rules) = { let db = self.inner.db()?; (super::stacks::all(&db)?, super::standards::of(&db, project)?, super::work::data(&db, project, "profile")?["confirmed"].as_array().cloned().unwrap_or_default()) };
            s.findings.extend(super::audit::scan(&root, &rules, &adapters, &stop)?);
            // A document DAKZO cannot read is no reason to stop the whole check.
            if let Ok(Some(what)) = super::docs::outdated(&root, &adapters, &stop) { s.findings.push(finding("docs_outdated", "medium", "docs/API.md", None, &what, None)) }
            for b in super::fixer::broken(&root, &stop)? { s.findings.push(finding("docs_link", "medium", &b.path, Some(b.line), &b.to, None)) }
            for v in super::standards::check(&root, &standards, &stop)?.0.into_iter().take(100) { s.findings.push(finding("standard", "medium", &v.path, (v.line > 0).then_some(v.line), &format!("{}: {}", v.rule, v.note), None)) }
            if s.cut { online_error = online_error.or(Some("CHECK_TOO_MANY_FILES")) }
            // Says for every finding whether the files prove it or a person must look.
            for f in &mut s.findings { if f["certainty"].is_null() { f["certainty"] = if matches!(f["kind"].as_str(), Some("secret" | "secret_file" | "unused_code" | "unused_export" | "complex_file")) { "suspected" } else { "confirmed" }.into() } }
            let rank = |f: &Value| match f["level"].as_str() { Some("high") => 0, Some("medium") => 1, _ => 2 };
            s.findings.sort_by_key(|f| (f["severity"] != "critical", rank(f), f["kind"].to_string(), std::cmp::Reverse(f["order"].as_u64()), std::cmp::Reverse(f["count"].as_u64()), f["path"].to_string()));
            s.findings.truncate(500);
            Ok((s, online_error))
        });
        let (now, db) = (store::now_ms(), self.inner.db()?);
        store::exec(&db, "INSERT OR IGNORE INTO checks(project_id) VALUES(?1)", &[&project])?;
        let (s, online_error) = match outcome {
            Ok(v) => v,
            // The earlier findings stay visible next to the reason.
            Err(code) => { store::exec(&db, "UPDATE checks SET error=?2 WHERE project_id=?1", &[&project, &code])?; return Err(code) }
        };
        store::exec(&db, "UPDATE checks SET checked_ms=?2,files=?3,findings=?4,error=NULL,online_error=?5 WHERE project_id=?1", &[&project, &now, &(s.files as i64), &json!(s.findings).to_string(), &online_error])?;
        if background {
            let known: BTreeSet<&str> = before["findings"].as_array().into_iter().flatten().filter_map(|f| f["key"].as_str()).chain(before["ignored"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
            let new = s.findings.iter().filter(|f| f["level"] != "low" && !known.contains(f["key"].as_str().unwrap_or(""))).count();
            if new > 0 {
                let name: String = db.query_row("SELECT name FROM projects WHERE id=?1", [project], |r| r.get(0)).map_err(store::db_err)?;
                store::notify(&db, "warning", "Project check", &format!("New problems in {name}: {new}"), None)?;
            }
        }
        drop(db);
        // Only what the owner switched on for this project; a failure is kept in its result.
        if background && self.mending(project)?["on"] == true { self.mend(project, fetch)?; }
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(Value::Null)
    }
    /// Starts at most one due check. The next time is stored before it starts.
    pub(super) fn check_if_due(&self, now: i64) -> R<bool> {
        let id: Option<String> = {
            let db = self.inner.db()?;
            let due = db.query_row("SELECT c.project_id FROM checks c JOIN projects p ON p.id=c.project_id WHERE c.every>0 AND c.next_ms<=?1 AND p.archived=0 ORDER BY c.next_ms LIMIT 1", [now], |r| r.get(0)).optional().map_err(store::db_err)?;
            if self.inner.checking.try_lock().is_err() { return Ok(false) }
            if let Some(id) = &due { store::one(&db, "UPDATE checks SET next_ms=?2+every*60000 WHERE project_id=?1", &[id, &now])? }
            due
        };
        let Some(id) = id else { return Ok(false) };
        let me = Assistant { inner: self.inner.clone() };
        std::thread::Builder::new().name("dakzo-check".into()).spawn(move || { let _ = me.check(&id, true, &super::web::service); }).map_err(|_| "WORKER_START_FAILED")?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("dakzo-check-{}", store::id()));
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::canonicalize(p).unwrap()
    }
    #[test]
    fn only_public_packages_are_collected_for_the_online_check() {
        let mut l = Locked::default();
        npm(&json!({"packages":{"":{"name":"app"},"node_modules/a":{"version":"1.0.0","resolved":"https://registry.npmjs.org/a/-/a-1.0.0.tgz","hasInstallScript":true},"node_modules/a/node_modules/@s/b":{"version":"2.0.0","resolved":"https://registry.npmjs.org/@s/b/-/b.tgz"},
            "node_modules/@corp/secret":{"version":"1.0.0","resolved":"https://npm.corp.example/secret.tgz"},"node_modules/local":{"link":true},"node_modules/unknown":{"version":"1.0.0"}}}).to_string(), &mut l).unwrap();
        tables("version = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.1\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n[[package]]\nname = \"mine\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"forked\"\nversion = \"0.2.0\"\nsource = \"git+https://example.com/x\"\n", "cargo.lock", &mut l);
        pinned("requests[socks]==2.0.0 ; python_version > '3'\nflask>=1\n# old==1\n", &mut l);
        pinned("--extra-index-url https://corp.example\ncorp-tool==1.0\n", &mut l);
        let names: Vec<_> = l.public.iter().map(|p| format!("{}:{}@{}", p.ecosystem, p.name, p.version)).collect();
        assert_eq!(names, ["PyPI:requests@2.0.0", "crates.io:serde@1.0.1", "npm:@s/b@2.0.0", "npm:a@1.0.0"]);
        assert_eq!((l.scripts, l.foreign), (vec!["a".to_owned()], vec!["@corp/secret".to_owned(), "forked".to_owned()]));
    }
    #[test]
    fn a_scan_finds_real_problems_and_never_repeats_a_secret() {
        let root = temp();
        let block: String = (0..40).map(|n| format!("  const value{n} = compute({n});\n")).collect();
        std::fs::write(root.join("src/a.js"), format!("{block}// a\n")).unwrap();
        std::fs::write(root.join("src/b.js"), format!("// b\n{block}")).unwrap();
        std::fs::write(root.join("src/key.js"), "// x\nconst apiKey = 1;\nconst password = \"hunter2hunter2\";\n").unwrap();
        std::fs::write(root.join("src/merge.js"), "<<<<<<< HEAD\na\n=======\nb\n>>>>>>> other\n").unwrap();
        std::fs::write(root.join("src/long.js"), (0..150).map(|n| format!("row{n}\n")).collect::<String>()).unwrap();
        std::fs::write(root.join("package.json"), r#"{"dependencies":{"a":"1"}}"#).unwrap();
        let s = scan(&root, 100, &|| false).unwrap();
        let get = |kind: &str| s.findings.iter().filter(|f| f["kind"] == kind).cloned().collect::<Vec<_>>();
        assert_eq!((get("secret")[0]["path"].clone(), get("secret")[0]["line"].clone()), (json!("src/key.js"), json!(3)));
        assert_eq!((get("merge_marker").len(), get("no_lockfile").len(), get("large_file")[0]["count"].clone()), (1, 1, json!(150)));
        assert_eq!(get("unused_code").iter().map(|f| f["note"].as_str().unwrap()).collect::<Vec<_>>(), ["apiKey", "password"]);
        assert_eq!((get("duplicate_code").len(), get("duplicate_code")[0]["count"].clone()), (1, json!(40)));
        assert!(!json!(s.findings).to_string().contains("hunter2"));
        assert_eq!(scan(&root, 100, &|| true).err(), Some("CANCELLED"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
