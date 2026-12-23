//! Adds one verified npm package to a project, and keeps software for the
//! computer itself apart: DAKZO never installs that, it only asks the owner.
//! A package is verified when it comes from the public registry with a sha512
//! fingerprint, runs nothing when installed, has no known weakness and a
//! common open licence; the same holds for everything it brings along.
use super::{checks::Fetch, files, proposals, standing, store::{self, R}, updates, work, Assistant};
use serde_json::{json, Map, Value};

const OPEN: &[&str] = &["MIT", "ISC", "0BSD", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0", "Unlicense", "CC0-1.0", "BlueOak-1.0.0", "Python-2.0", "MIT OR Apache-2.0", "(MIT OR Apache-2.0)", "(MIT OR CC0-1.0)"];
/// More than this is looked at by the owner, whatever was allowed.
pub(super) const FEW: usize = 20;
/// Known software, the file that shows it is there, and its winget name.
const SOFTWARE: &[(&str, &str, &str)] = &[("Git", "git", "Git.Git"), ("Node.js", "node", "OpenJS.NodeJS.LTS"), ("Python", "python", "Python.Python.3.13"), ("Rust", "cargo", "Rustlang.Rustup"), ("Go", "go", "GoLang.Go"), (".NET SDK", "dotnet", "Microsoft.DotNet.SDK.9"), ("Java", "java", "EclipseAdoptium.Temurin.21.JDK"), ("Docker Desktop", "docker", "Docker.DockerDesktop"), ("Podman", "podman", "RedHat.Podman"), ("PostgreSQL", "psql", "PostgreSQL.PostgreSQL.17"), ("Ollama", "ollama", "Ollama.Ollama")];

/// Adds `"name": "range"` to one section of a JSON text without touching the rest.
fn insert(text: &str, section: &str, ind: &str, name: &str, range: &str) -> R<String> {
    const BAD: &str = "UPDATE_LOCK_FORMAT";
    if text.contains("\r\n") && !text.replace("\r\n", "").contains(['\r', '\n']) { return insert(&text.replace("\r\n", "\n"), section, ind, name, range).map(|t| t.replace('\n', "\r\n")) }
    if text.contains('\r') { return Err(BAD) }
    let deeper = if ind.starts_with('\t') { format!("{ind}\t") } else { format!("{ind}{}", " ".repeat(if ind.len() == 6 { 2 } else { ind.len() })) };
    let entry = format!("{deeper}{}: {}", json!(name), json!(range));
    let open = format!("\n{ind}{}: {{", json!(section));
    if let Some(at) = text.find(&open).map(|i| i + open.len()) {
        let rest = &text[at..];
        if let Some(rest) = rest.strip_prefix('}') { return Ok(format!("{}\n{entry}\n{ind}}}{rest}", &text[..at])) }
        let end = rest.find(&format!("\n{ind}}}")).ok_or(BAD)?;
        let mut all: Vec<String> = rest[1..end].lines().map(|l| l.trim_end_matches(',').to_owned()).collect();
        // Sorted lists stay sorted; an unsorted one gets the new entry last.
        let spot = if all.is_sorted() { all.iter().position(|l| *l > entry).unwrap_or(all.len()) } else { all.len() };
        all.insert(spot, entry);
        return Ok(format!("{}\n{}{}", &text[..at], all.join(",\n"), &rest[end..]));
    }
    let close = text.rfind('\n').map(|i| if text[i..].trim().is_empty() { text[..i].rfind('\n').unwrap_or(0) } else { i }).filter(|i| text[*i..].trim() == "}").ok_or(BAD)?;
    if text[..close].trim_end().ends_with('{') { return Err(BAD) }
    Ok(format!("{},\n{ind}{}: {{\n{entry}\n{ind}}}{}", &text[..close], json!(section), &text[close..]))
}
pub(super) fn open(licence: &str) -> bool { OPEN.contains(&licence) || !licence.is_empty() && licence.replace('/', " OR ").split(" OR ").any(|l| OPEN.contains(&l.trim().trim_matches(['(', ')']))) }
fn known(name: &str) -> Option<&'static (&'static str, &'static str, &'static str)> { SOFTWARE.iter().find(|(n, p, _)| n.eq_ignore_ascii_case(name) || p.eq_ignore_ascii_case(name)) }
fn there(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|all| std::env::split_paths(&all).any(|d| ["", ".exe", ".cmd"].iter().any(|e| d.join(format!("{program}{e}")).is_file())))
}

impl Assistant {
    /// Prepares the exact change. It is written only by the owner's approval,
    /// or by a standing permission that names this very package.
    pub(super) fn add_package(&self, project: &str, conversation: Option<&str>, name: &str, wanted: &str, dev: bool, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        if work::data(&*self.inner.db()?, project, "updates")?["online"] != true { return Err("UPDATE_NEEDS_CONSENT") }
        let name = name.trim();
        let (_, manifest, text, lock) = self.npm_files(project)?;
        if ["dependencies", "devDependencies", "optionalDependencies"].iter().any(|k| !manifest[k][name].is_null()) { return Err("PACKAGE_THERE") }
        let lock = lock.ok_or("UPDATE_LOCK_FORMAT")?;
        let info = updates::ask(name, fetch, &mut Default::default())?;
        let to = updates::best(&info, &[if wanted.trim().is_empty() { "*" } else { wanted.trim() }]).ok_or("UPDATE_UNRESOLVED")?;
        let (range, section) = (format!("^{to}"), if dev { "devDependencies" } else { "dependencies" });
        let ind: String = text.lines().nth(1).map(|l| l.chars().take_while(|c| c.is_whitespace()).collect()).filter(|i: &String| !i.is_empty()).ok_or("UPDATE_LOCK_FORMAT")?;
        let after = insert(&text, section, &ind, name, &range)?;
        let new: Value = serde_json::from_str(&after).map_err(|_| "UPDATE_LOCK_FORMAT")?;
        let mut same = new.clone();
        if let Some(o) = same[section].as_object_mut() { o.remove(name); if o.is_empty() && manifest[section].is_null() { same.as_object_mut().unwrap_or(&mut Map::new()).remove(section); } }
        if same != manifest { return Err("UPDATE_LOCK_FORMAT") }
        let start = updates::with(&lock, name, &to, dev, &|t| insert(t, section, "      ", name, &range))?;
        let p = updates::plan(&new, &start, name, &to, &range, fetch, &|| (self.inner.fence)().is_err())?;
        if !updates::known_problems(&p.changed, fetch)?.is_empty() { return Err("UPDATE_VULNERABLE") }
        let tree: Value = serde_json::from_str(&p.lock).map_err(|_| "UPDATE_LOCK_FORMAT")?;
        let mut odd = Vec::new();
        for c in p.changed.iter().filter(|c| c["version"].is_string()) {
            let hit = tree["packages"].as_object().into_iter().flatten().find(|(k, v)| k.rsplit("node_modules/").next() == c["name"].as_str() && v["version"] == c["version"]).map(|(_, v)| v["license"].as_str().unwrap_or("?").to_owned()).unwrap_or("?".into());
            if !open(&hit) { odd.push(format!("{}: {hit}", c["name"].as_str().unwrap_or(""))) }
        }
        let fact = |k: &str, v: &str| json!({"fact":format!("update_{k}"),"value":v});
        let list = p.changed.iter().filter_map(|c| Some(format!("{} {}", c["name"].as_str()?, c["version"].as_str()?))).collect::<Vec<_>>().join(", ");
        let mut why = vec![fact("to", &to), fact("packages", &list), fact("safe", "")];
        if !odd.is_empty() { let mut f = fact("licence", &odd.join(", ")); f["warn"] = true.into(); why.push(f) }
        for n in &p.notes { let mut f = fact(n["kind"].as_str().unwrap_or(""), &format!("{} → {}", n["package"].as_str().unwrap_or(""), n["needs"].as_str().or(n["wants"].as_str()).unwrap_or(""))); f["warn"] = true.into(); why.push(f) }
        let id = proposals::propose(&self.inner, project, "update", &format!("Add the package {name} {to}"), &json!(why), vec![("package.json".into(), Some(after)), ("package-lock.json".into(), Some(p.lock))])?;
        let plain = odd.is_empty() && p.notes.is_empty() && p.changed.len() <= FEW;
        if plain { if let Some(g) = standing::cover(&self.inner, project, conversation, "package", &[name.into()], "", None)? { proposals::apply(&self.inner, &id, &format!("standing:{g}"))?; return Ok(json!({"id":id,"applied":true})) } }
        Ok(json!({"id":id,"applied":false}))
    }
    /// Notes that software is missing. Nothing is installed.
    pub(super) fn request_software(&self, project: &str, conversation: Option<&str>, name: &str, why: &str) -> R<Value> {
        let name = name.trim();
        if name.is_empty() || name.len() > 80 || why.len() > 1000 || name.chars().any(char::is_control) { return Err("MESSAGE_TOO_LARGE") }
        let hit = known(name);
        let db = self.inner.db()?;
        let name = hit.map_or(name, |h| h.0);
        if let Some(old) = store::rows(&db, "SELECT id FROM records WHERE project_id=?1 AND kind='software' AND name=?2 AND state='open'", &[&project, &name])?.pop() { return Ok(json!({"id":old["id"],"new":false})) }
        let (id, now) = (store::id(), store::now_ms());
        store::exec(&db, "INSERT INTO records VALUES(?1,?2,?3,'software',?4,'open',?5,?6,?6)", &[&id, &project, &conversation, &name, &json!({"why":super::redact::redact(why),"program":hit.map(|h| h.1),"winget":hit.map(|h| h.2)}).to_string(), &now])?;
        store::notify(&db, "approval", "A task needs software on this computer", name, conversation)?;
        Ok(json!({"id":id,"new":true}))
    }
    pub(super) fn software(&self, project: &str) -> R<Value> {
        let mut all = store::rows(&*self.inner.db()?, "SELECT id,name,state,data,created_ms FROM records WHERE project_id=?1 AND kind='software' ORDER BY state<>'open',state<>'approved',updated_ms DESC LIMIT 30", &[&project])?;
        for s in &mut all { work::unpack(s, "data"); s["there"] = s["data"]["program"].as_str().map(there).into() }
        Ok(all.into())
    }
    /// The owner's answer. An approval shows the command; the owner runs it.
    pub(super) fn decide_software(&self, id: &str, state: &str) -> R<Value> {
        let from = match state { "approved" | "refused" => "open", "installed" => "approved", _ => return Err("SETTING_REJECTED") };
        let row = store::rows(&*self.inner.db()?, "SELECT data FROM records WHERE id=?1 AND kind='software' AND state=?2", &[&id, &from])?.pop().ok_or("PROPOSAL_DECIDED")?;
        if state == "approved" { (self.inner.fence)()? }
        let data: Value = row["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        if state == "installed" && data["program"].as_str().is_some_and(|p| !there(p)) { return Err("SOFTWARE_NOT_FOUND") }
        store::one(&*self.inner.db()?, "UPDATE records SET state=?3,updated_ms=?4 WHERE id=?1 AND state=?2", &[&id, &from, &state, &store::now_ms()])?;
        Ok(Value::Null)
    }
}
/// A package name as npm allows it, or `cargo:` or `pip:` and a name there; without a version.
pub(super) fn named(name: &str) -> bool {
    if let Some(n) = name.strip_prefix("cargo:").or(name.strip_prefix("pip:")) { return !n.is_empty() && n.len() < 100 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' && name.starts_with("cargo:")) }
    let plain = name.strip_prefix('@').unwrap_or(name);
    !plain.is_empty() && files::clip(name, 200) == name && plain.matches('/').count() == usize::from(name.starts_with('@')) && plain.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    const MANIFEST: &str = "{\n  \"name\": \"shop\",\n  \"dependencies\": {\n    \"list\": \"^1.0.0\"\n  }\n}\n";
    fn lock() -> String { "{\n  \"name\": \"shop\",\n  \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {\n    \"\": {\n      \"name\": \"shop\",\n      \"dependencies\": {\n        \"list\": \"^1.0.0\"\n      }\n    },\n    \"node_modules/list\": {\n      \"version\": \"1.0.0\",\n      \"resolved\": \"https://registry.npmjs.org/list/-/list-1.0.0.tgz\",\n      \"integrity\": \"sha512-a\"\n    }\n  }\n}\n".into() }
    fn registry(url: &str, body: Option<&Value>) -> R<(u16, Value)> {
        let v = |deps: Value, licence: &str, script: bool, sum: &str| json!({"dependencies":deps,"license":licence,"hasInstallScript":script,"dist":{"tarball":"https://registry.npmjs.org/x.tgz","integrity":sum}});
        if let Some(b) = body { return Ok((200, json!({"results":b["queries"].as_array().unwrap().iter().map(|q| if q["package"]["name"] == "weak" { json!({"vulns":[{"id":"X"}]}) } else { json!({}) }).collect::<Vec<_>>()}))) }
        Ok((200, match url.rsplit('/').next().unwrap() {
            "dates" => json!({"versions":{"2.0.0":v(json!({"tiny":"^1.0.0"}), "MIT", false, "sha512-b"),"3.0.0-rc.1":v(json!({}), "MIT", false, "sha512-b")}}),
            "tiny" => json!({"versions":{"1.2.0":v(json!({}), "ISC", false, "sha512-c")}}),
            "script" => json!({"versions":{"1.0.0":v(json!({}), "MIT", true, "sha512-c")}}),
            "weak" => json!({"versions":{"1.0.0":v(json!({}), "MIT", false, "sha512-c")}}),
            "unsealed" => json!({"versions":{"1.0.0":v(json!({}), "MIT", false, "sha1-c")}}),
            "strict" => json!({"versions":{"1.0.0":v(json!({}), "AGPL-3.0", false, "sha512-c")}}),
            _ => return Ok((404, Value::Null)),
        }))
    }
    #[test]
    fn a_verified_package_waits_for_the_owner_unless_it_was_named_in_advance() {
        let b = Bench::new();
        let root = b.dir.join("project");
        for (f, t) in [("package.json", MANIFEST.to_owned()), ("package-lock.json", lock())] { std::fs::write(root.join(f), t).unwrap() }
        let read = |f: &str| std::fs::read_to_string(root.join(f)).unwrap();
        let add = |name: &str| b.a.add_package(&b.project, None, name, "", false, &registry);
        assert_eq!(add("dates"), Err("UPDATE_NEEDS_CONSENT"));
        work::put(&b.a.inner.db().unwrap(), &b.project, "updates", &json!({"online":true})).unwrap();
        for (n, code) in [("script", "UPDATE_INSTALL_SCRIPT"), ("weak", "UPDATE_VULNERABLE"), ("unsealed", "UPDATE_UNVERIFIED_FILE"), ("missing", "UPDATE_NOT_PUBLIC"), ("list", "PACKAGE_THERE")] { assert_eq!(add(n), Err(code), "{n}") }
        let made = add("dates").unwrap();
        assert_eq!((made["applied"].clone(), read("package.json").as_str()), (json!(false), MANIFEST));
        // Named in advance: written at once, and the next one asks again.
        for (names, uses) in [("dates", 1), ("strict", 1)] { b.a.grant_standing(&b.project, "package", &[names.into()], "", 1, uses, 1).unwrap(); }
        let made = add("dates").unwrap();
        assert_eq!(made["applied"], true);
        assert_eq!(read("package.json"), MANIFEST.replace("    \"list\"", "    \"dates\": \"^2.0.0\",\n    \"list\""));
        let now: Value = serde_json::from_str(&read("package-lock.json")).unwrap();
        assert_eq!((now["packages"]["node_modules/tiny"]["version"].clone(), now["packages"][""]["dependencies"]["dates"].clone(), now["packages"]["node_modules/list"]["integrity"].clone()), (json!("1.2.0"), json!("^2.0.0"), json!("sha512-a")));
        assert_eq!(add("tiny").unwrap()["applied"], false);
        // An unusual licence always goes to the owner.
        assert_eq!(add("strict").unwrap()["applied"], false);
        b.a.undo_proposal(made["id"].as_str().unwrap()).unwrap();
        assert_eq!((read("package.json").as_str(), read("package-lock.json")), (MANIFEST, lock()));
        for wide in ["*", "@scope/*", "../x", "Upper"] { assert!(b.a.grant_standing(&b.project, "package", &[wide.into()], "", 1, 1, 1).is_err()) }
    }
    #[test]
    fn sections_are_added_without_changing_the_rest() {
        assert_eq!(insert("{\n  \"name\": \"a\"\n}\n", "devDependencies", "  ", "x", "^1").unwrap(), "{\n  \"name\": \"a\",\n  \"devDependencies\": {\n    \"x\": \"^1\"\n  }\n}\n");
        assert_eq!(insert("{\n  \"dependencies\": {},\n  \"a\": 1\n}\n", "dependencies", "  ", "x", "^1").unwrap(), "{\n  \"dependencies\": {\n    \"x\": \"^1\"\n  },\n  \"a\": 1\n}\n");
    }
    #[test]
    fn software_for_the_computer_is_only_asked_for() {
        let b = Bench::new();
        let first = b.a.request_software(&b.project, None, "node", "To run the tests").unwrap();
        assert_eq!(b.a.request_software(&b.project, None, "Node.js", "again").unwrap()["new"], false);
        let other = b.a.request_software(&b.project, None, "Strange Tool", "?").unwrap();
        let id = |v: &Value| v["id"].as_str().unwrap().to_owned();
        assert_eq!(b.a.decide_software(&id(&first), "installed"), Err("PROPOSAL_DECIDED"), "not without approval");
        b.a.decide_software(&id(&other), "refused").unwrap();
        assert_eq!(b.a.decide_software(&id(&other), "approved"), Err("PROPOSAL_DECIDED"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.decide_software(&id(&first), "approved").is_err());
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        b.a.decide_software(&id(&first), "approved").unwrap();
        let all = b.a.software(&b.project).unwrap();
        assert_eq!((all[0]["state"].clone(), all[0]["data"]["winget"].clone(), all[1]["data"]["winget"].clone()), (json!("approved"), json!("OpenJS.NodeJS.LTS"), Value::Null));
    }
}
