//! Clones or reads a project and writes down what it is: technologies, how its
//! parts use each other, packages, tests, risks and the business rules its code
//! seems to follow. All of it is counted or quoted from the files; suspected
//! rules stay suspected until the owner confirms them.
use super::{checks, files, stacks, standards, store::R, work, Assistant};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet}, path::{Path, PathBuf}};

const CODE: &[&str] = &["rs", "js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "py", "java", "kt", "cs", "go", "rb", "php", "swift", "scala", "dart", "ex"];
const FRAMEWORKS: &[(&str, &str)] = &[("react", "React"), ("vue", "Vue"), ("svelte", "Svelte"), ("next", "Next.js"), ("@angular/core", "Angular"), ("express", "Express"), ("fastify", "Fastify"), ("vite", "Vite"), ("typescript", "TypeScript"), ("vitest", "Vitest"), ("jest", "Jest"), ("@playwright/test", "Playwright"), ("prisma", "Prisma"), ("pg", "PostgreSQL"),
    ("tauri", "Tauri"), ("axum", "Axum"), ("actix-web", "Actix"), ("tokio", "Tokio"), ("rusqlite", "SQLite"), ("sqlx", "SQLx"), ("django", "Django"), ("flask", "Flask"), ("fastapi", "FastAPI"), ("sqlalchemy", "SQLAlchemy"), ("pytest", "pytest"), ("rails", "Rails"), ("laravel/framework", "Laravel"), ("symfony/framework-bundle", "Symfony"), ("spring-boot-starter", "Spring Boot"), ("junit", "JUnit"), ("gin-gonic/gin", "Gin")];

/// Name and wanted version of everything a manifest asks for.
pub(super) fn dependencies(name: &str, text: &str) -> Vec<(String, String, bool)> {
    let clean = |s: &str| s.trim().trim_matches(['"', '\'', ',']).to_owned();
    let mut out = Vec::new();
    match name {
        "package.json" | "composer.json" => {
            let v: Value = serde_json::from_str(text).unwrap_or_default();
            for (key, dev) in [("dependencies", false), ("require", false), ("devDependencies", true), ("require-dev", true)] { for (n, w) in v[key].as_object().into_iter().flatten() { if n != "php" { out.push((n.clone(), w.as_str().unwrap_or("").into(), dev)) } } }
        }
        "Cargo.toml" | "pyproject.toml" | "Pipfile" => {
            let (mut section, mut list) = (String::new(), false);
            for l in text.lines().map(str::trim) {
                if l.starts_with('[') && !list { section = l.trim_matches(['[', ']']).to_owned(); continue }
                if section == "project" && l.starts_with("dependencies") { list = !l.contains(']'); if !list { for p in l.split('[').nth(1).unwrap_or("").trim_end_matches(']').split(',').filter(|p| !p.trim().is_empty()) { out.push(requirement(&clean(p))) } } continue }
                if list { if l.starts_with(']') { list = false } else if !l.is_empty() { out.push(requirement(&clean(l))) } continue }
                let dev = section.contains("dev");
                if !(section.ends_with("dependencies") || section == "packages" || section == "dev-packages") { continue }
                if let Some((n, w)) = l.split_once('=').filter(|(n, _)| !n.starts_with('#')) {
                    let w = w.trim();
                    let version = if w.starts_with('{') { w.split("version").nth(1).and_then(|v| v.split('"').nth(1)).unwrap_or("").to_owned() } else { clean(w) };
                    if n.trim() != "python" { out.push((clean(n), version, dev)) }
                }
            }
        }
        "go.mod" => for l in text.lines().map(str::trim) { let l = l.trim_start_matches("require ").trim(); let mut w = l.split_whitespace(); if let (Some(n), Some(v)) = (w.next(), w.next()) { if n.contains('.') && v.starts_with('v') { out.push((n.trim_start_matches("github.com/").into(), v.into(), l.contains("// indirect"))) } } },
        "Gemfile" => for l in text.lines().map(str::trim).filter(|l| l.starts_with("gem ")) { let mut q = l.split(['"', '\'']); let n = q.nth(1).unwrap_or(""); out.push((n.into(), q.nth(1).unwrap_or("").into(), false)) },
        "pom.xml" => for d in text.split("<dependency>").skip(1) { let get = |t: &str| d.split(&format!("<{t}>")).nth(1).and_then(|v| v.split('<').next()).unwrap_or("").to_owned(); out.push((get("artifactId"), get("version"), get("scope") == "test")) },
        _ if name.starts_with("requirements") && name.ends_with(".txt") => for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['#', '-'])) { out.push(requirement(l)) },
        _ => {}
    }
    out.retain(|(n, _, _)| !n.is_empty());
    out
}
fn requirement(l: &str) -> (String, String, bool) {
    let l = l.split([';', '#']).next().unwrap_or("").trim();
    let at = l.find(['=', '<', '>', '~', '!', '[', ' ']).unwrap_or(l.len());
    (l[..at].to_owned(), l[at..].trim_start_matches(|c: char| c != '=' && c != '<' && c != '>' && c != '~' && c != '!').trim().to_owned(), false)
}
/// The words of a rule in this line, as a profile keeps them.
pub(super) fn quoted(line: &str) -> Option<String> { rule(line).map(|r| r.1) }
/// A sentence or check that reads like a rule of the business, not of the code.
fn rule(line: &str) -> Option<(&'static str, String)> {
    let l = line.trim();
    let lower = l.to_lowercase();
    let words = |all: &[&str]| all.iter().any(|w| lower.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w));
    if l.len() < 12 || l.len() > 220 { return None }
    if let Some(text) = ["///", "//!", "//", "#", "*", "/*", "--", "- "].iter().find_map(|p| l.strip_prefix(p)) {
        let text = text.trim().trim_end_matches("*/").trim();
        let subject = words(&["customer", "customers", "user", "users", "order", "orders", "price", "prices", "payment", "payments", "discount", "invoice", "invoices", "refund", "refunds", "account", "stock", "staff", "admin", "owner", "tax", "booking", "member", "members", "subscription", "amount", "delivery", "shipping"]);
        return (text.split_whitespace().count() >= 5 && subject && words(&["must", "only", "never", "always", "cannot", "maximum", "minimum", "least", "most", "allowed", "forbidden"])).then(|| ("written", files::clip(text, 200)));
    }
    let money = ["price", "discount", "amount", "total", "quantity", "stock", "balance", "age", "refund", "limit", "tax", "vat", "shipping", "credit"].iter().any(|w| lower.contains(w));
    let compares = ["if ", "if(", "when ", "unless ", "assert"].iter().any(|k| lower.starts_with(k) || lower.contains(&format!("}} {k}"))) && l.split(['<', '>']).nth(1).is_some_and(|r| r.trim_start_matches('=').trim_start().starts_with(|c: char| c.is_ascii_digit())) && !lower.contains(".length") && !lower.contains(".len()");
    (money && compares).then(|| ("checked", files::clip(l, 200)))
}

pub(super) fn profile(root: &Path, adapters: &[stacks::Stack], stop: &dyn Fn() -> bool) -> R<Value> {
    let _shortcuts = super::aliases::of(root);
    let found = stacks::detect(root, adapters, stop)?;
    let (mut parts, mut uses, mut packages): (BTreeMap<String, (usize, usize)>, BTreeMap<(String, String), usize>, Vec<Value>) = Default::default();
    let (mut entries, mut tests, mut rules, mut frameworks, mut code) = (Vec::<String>::new(), Vec::<String>::new(), Vec::<Value>::new(), BTreeSet::<&str>::new(), Vec::<(String, String)>::new());
    let (mut total, mut readme, mut ci, mut lines) = (0usize, false, false, 0usize);
    // The folder that tells parts apart: `src/ui/list.ts` belongs to `src/ui`.
    let part = |path: &str| -> String { let mut p: Vec<&str> = path.split('/').collect(); p.pop(); let deep = p.first().is_some_and(|f| ["src", "lib", "app", "packages", "apps", "crates", "internal", "cmd"].contains(f)); p.truncate(if deep { 2 } else { 1 }); if p.is_empty() { ".".into() } else { p.join("/") } };
    let cut = files::walk(root, stop, &mut |path, full, size| {
        let name = path.rsplit('/').next().unwrap_or("");
        readme |= !path.contains('/') && name.to_lowercase().starts_with("readme");
        ci |= path.starts_with(".github/workflows/") || [".gitlab-ci.yml", "Jenkinsfile", "azure-pipelines.yml"].contains(&path) || path.starts_with(".circleci/");
        if size > files::MAX_READ || total > 48 << 20 { return total <= 48 << 20 }
        let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
        let (is_code, manifest) = (CODE.contains(&ext), ["package.json", "composer.json", "Cargo.toml", "pyproject.toml", "Pipfile", "go.mod", "Gemfile", "pom.xml"].contains(&name) || name.starts_with("requirements") && ext == "txt");
        if !is_code && !manifest && ext != "md" { return true }
        let Some(text) = std::fs::read(full).ok().and_then(|b| String::from_utf8(b).ok()) else { return true };
        total += text.len();
        if manifest {
            let all = dependencies(name, &text);
            for (n, _, _) in &all { if let Some((_, shown)) = FRAMEWORKS.iter().find(|(k, _)| k == n) { frameworks.insert(shown); } }
            if !all.is_empty() { packages.push(json!({"file":path,"count":all.len(),"direct":all.iter().filter(|d| !d.2).take(40).map(|(n, v, _)| format!("{n} {v}").trim().to_owned()).collect::<Vec<_>>()})) }
            return true;
        }
        let test = is_code && stacks::is_test(adapters, path);
        if !test && rules.len() < 80 { for (n, l) in text.lines().enumerate() { if let Some((how, quote)) = rule(l) { rules.push(json!({"id":files::sha(format!("{path}\n{quote}").as_bytes())[..16],"path":path,"line":n + 1,"how":how,"text":quote})) } } }
        if !is_code { return true }
        let count = text.lines().count();
        lines += count;
        if test || ext == "rs" && text.contains("#[cfg(test)]") { tests.push(path.into()) }
        if test { return true }
        let p = parts.entry(part(path)).or_default();
        *p = (p.0 + 1, p.1 + count);
        let stem = name.split('.').next().unwrap_or("");
        if ["main", "server", "manage", "app", "Program"].contains(&stem) && path.matches('/').count() <= 3 || stem == "index" && ["", "src", "app"].contains(&path.rsplit_once('/').map_or("", |(d, _)| d)) || ["fn main(", "func main(", "if __name__ == \"__main__\"", "static void main("].iter().any(|m| text.contains(m)) { entries.push(path.into()) }
        code.push((path.into(), text.lines().filter(|l| ["import", "export", "from", "use ", "pub use", "using", "require", "}"].iter().any(|k| l.contains(k))).take(200).collect::<Vec<_>>().join("\n")));
        true
    })?;
    for (path, text) in &code {
        for to in text.lines().filter_map(|l| standards::import(path, l)) {
            let target = [part(&format!("{to}/x")), part(&to)].into_iter().find(|p| p != "." && parts.contains_key(p)).or_else(|| Some(part(&format!("src/{to}/x"))).filter(|p| parts.contains_key(p)));
            if let Some(t) = target.filter(|t| *t != part(path)) { *uses.entry((part(path), t)).or_default() += 1 }
        }
    }
    let scan = checks::risks(root, stop)?;
    let mut risks: Vec<Value> = scan.into_iter().take(40).collect();
    let mut miss = |kind: &str, level: &str| risks.push(json!({"kind":kind,"level":level,"path":"","line":null,"note":""}));
    if tests.is_empty() { miss("no_tests", "high") }
    if !ci { miss("no_ci", "low") }
    if !readme { miss("no_readme", "low") }
    if !root.join(".git").exists() { miss("no_git", "medium") }
    let (tables, calls) = (super::schema::tables(root, adapters, stop)?, super::schema::calls(root, adapters, stop)?);
    let head = files::git(root, &["rev-parse", "HEAD"], false, stop).ok().filter(|o| o.ok).map(|o| o.text);
    tests.sort(); entries.sort(); entries.dedup();
    Ok(json!({"revision":head,"cut":cut,"lines":lines,"stacks":found,"frameworks":frameworks,"parts":parts.iter().map(|(n, (f, l))| json!({"name":n,"files":f,"lines":l})).collect::<Vec<_>>(),
        "uses":uses.iter().map(|((a, b), n)| json!({"from":a,"to":b,"count":n})).collect::<Vec<_>>(),"entries":entries.into_iter().take(20).collect::<Vec<_>>(),"packages":packages,"tables":tables,"calls":calls,
        "tests":{"count":tests.len(),"files":tests.into_iter().take(30).collect::<Vec<_>>()},"risks":risks,"rules":rules.into_iter().take(60).collect::<Vec<_>>()}))
}
/// The part a chat should know from the start.
pub(super) fn prompt(db: &rusqlite::Connection, project: &str) -> R<String> {
    let p = work::data(db, project, "profile")?;
    if p.is_null() { return Ok(String::new()) }
    let list = |v: &Value, key: &str| v.as_array().into_iter().flatten().filter_map(|x| if key.is_empty() { x.as_str() } else { x[key].as_str() }).take(12).collect::<Vec<_>>().join(", ");
    let commands: String = p["stacks"].as_array().into_iter().flatten().take(6).map(|s| format!("- {} in {}: build `{}`, test `{}`\n", s["name"].as_str().unwrap_or(""), s["folder"].as_str().filter(|f| !f.is_empty()).unwrap_or("the project folder"), s["build"].as_str().unwrap_or(""), s["test"].as_str().unwrap_or(""))).collect();
    let confirmed: String = p["confirmed"].as_array().into_iter().flatten().filter_map(|r| Some(format!("- {} ({})\n", r["text"].as_str()?, r["path"].as_str()?))).take(30).collect();
    Ok(format!("Project profile, made by reading the files{}:\n{commands}- Frameworks: {}\n- Parts: {}\n- Starts in: {}\n{}{}", p["revision"].as_str().map(|r| format!(" at commit {}", &r[..r.len().min(10)])).unwrap_or_default(), list(&p["frameworks"], ""), list(&p["parts"], "name"), list(&p["entries"], ""), if p["tables"].as_array().is_some_and(|t| !t.is_empty()) { format!("- Database tables: {}\n", list(&p["tables"], "name")) } else { String::new() }, if confirmed.is_empty() { String::new() } else { format!("Business rules the owner confirmed. Keep them:\n{confirmed}") }))
}

/// An address that Git may clone: public HTTPS without credentials, or a
/// repository folder on this computer.
fn source(text: &str) -> R<(String, bool, String)> {
    let text = text.trim();
    let name = |t: &str| t.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("").trim_end_matches(".git").to_owned();
    if text.starts_with("https://") { let url = super::web::address(text).map_err(|_| "CLONE_ADDRESS_REJECTED")?; return Ok((url.clone(), true, name(&url))) }
    let path = files::root(text).map_err(|_| "CLONE_ADDRESS_REJECTED")?;
    if !path.join(".git").exists() && !path.join("HEAD").is_file() { return Err("CLONE_ADDRESS_REJECTED") }
    let shown = super::plain(&path);
    Ok((shown.clone(), false, name(&shown)))
}

impl Assistant {
    pub(super) fn clone_project(&self, from: &str, into: &str, user: Option<&str>) -> R<Value> {
        (self.inner.fence)()?;
        let (url, network, name) = source(from)?;
        let sign_in = super::accounts::for_address(&url, user)?;
        let parent = files::root(into)?;
        if name.is_empty() || name.starts_with(['.', '-']) || name.len() > 100 || !name.chars().all(|c| c.is_alphanumeric() || "-_. ".contains(c)) { return Err("CLONE_ADDRESS_REJECTED") }
        let target: PathBuf = parent.join(&name);
        // `create_dir` fails on anything that exists, so cleaning up removes only our own folder.
        std::fs::create_dir(&target).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "CLONE_FOLDER_EXISTS" } else { "FOLDER_UNAVAILABLE" })?;
        let shown = super::plain(&target);
        let allow = if network { "protocol.https.allow=always" } else { "protocol.file.allow=always" };
        let mut args = vec!["-c", "protocol.allow=never", "-c", allow, "-c", "core.symlinks=false"];
        args.extend(sign_in.iter().map(String::as_str));
        args.extend(["clone", "--quiet", "--no-local", "--template=", "--no-recurse-submodules", "--", &url, &shown]);
        let done = files::git(&parent, &args, network, &|| (self.inner.fence)().is_err());
        if !done.as_ref().is_ok_and(|o| o.ok) { let _ = std::fs::remove_dir_all(&target); return Err(done.err().unwrap_or("CLONE_FAILED")) }
        let project = self.call(super::Request::AddProject { path: shown, name: Some(name) })?;
        self.make_profile(project["id"].as_str().unwrap_or(""))?;
        // Later uploads use the same sign-in, unless the policy forbids uploads.
        if !sign_in.is_empty() && super::policy::may(&*self.inner.db()?, "push") { self.allow_repository(project["id"].as_str().unwrap_or(""), "origin", user, true)?; }
        Ok(project)
    }
    pub(super) fn make_profile(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let adapters = stacks::all(&*self.inner.db()?)?;
        let mut new = profile(&root, &adapters, &|| false)?;
        let db = self.inner.db()?;
        let old = work::data(&db, project, "profile")?;
        for key in ["confirmed", "dismissed"] { new[key] = if old[key].is_array() { old[key].clone() } else { json!([]) } }
        new["made_ms"] = super::store::now_ms().into();
        work::put(&db, project, "profile", &new)?;
        drop(db);
        self.project_profile(project)
    }
    pub(super) fn project_profile(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let mut p = work::data(&*self.inner.db()?, project, "profile")?;
        if p.is_null() { return Ok(p) }
        let head = files::git(&root, &["rev-parse", "HEAD"], false, &|| false).ok().filter(|o| o.ok).map(|o| o.text);
        p["outdated"] = (head.is_some() && p["revision"].as_str() != head.as_deref()).into();
        let known = |key: &str, id: &Value| p[key].as_array().into_iter().flatten().any(|r| r["id"] == *id || r == id);
        let open: Vec<Value> = p["rules"].as_array().into_iter().flatten().filter(|r| !known("confirmed", &r["id"]) && !known("dismissed", &r["id"])).cloned().collect();
        p["rules"] = open.into();
        Ok(p)
    }
    /// The owner says whether a suspected rule really is one.
    pub(super) fn judge_rule(&self, project: &str, id: &str, real: Option<bool>) -> R<Value> {
        {
            let db = self.inner.db()?;
            let mut p = work::data(&db, project, "profile")?;
            let found = p["rules"].as_array().into_iter().flatten().chain(p["confirmed"].as_array().into_iter().flatten()).find(|r| r["id"] == id).cloned().ok_or("NOT_FOUND")?;
            for key in ["confirmed", "dismissed"] { if let Some(a) = p[key].as_array_mut() { a.retain(|r| r["id"] != id && r != id) } }
            match real { Some(true) => p["confirmed"].as_array_mut().ok_or("NOT_FOUND")?.push(found), Some(false) => p["dismissed"].as_array_mut().ok_or("NOT_FOUND")?.push(id.into()), None => {} }
            work::put(&db, project, "profile", &p)?;
        }
        self.project_profile(project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn write(root: &Path, path: &str, text: &str) { let p = root.join(path); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, text).unwrap() }
    fn fixture(root: &Path) {
        write(root, "package.json", r#"{"scripts":{"test":"vitest","dev":"vite"},"dependencies":{"react":"^19.0.0","express":"4.18.0"},"devDependencies":{"vitest":"1"}}"#);
        write(root, "src/main.ts", "import {list} from './ui/list';\nlist();\n");
        write(root, "src/ui/list.ts", "import {orders} from '../data/orders';\nexport const list = () => orders;\n");
        write(root, "src/data/orders.ts", "// An order must have at least one item before payment.\nexport function check(order) {\n  if (order.discount > 30) throw Error('too much');\n  if (order.items.length > 3) return 1;\n}\n");
        write(root, "src/data/orders.test.ts", "// Orders must never be tested twice in production.\ntest('x', () => {});\n");
        write(root, "worker/requirements.txt", "fastapi==0.110\n# note\nhttpx>=0.27\n");
        write(root, "worker/main.py", "import os\nif __name__ == \"__main__\":\n    print(os.name)\n");
    }
    #[test]
    fn a_profile_names_the_known_structure_tests_risks_and_rules() {
        let b = Bench::new();
        let root = b.dir.join("fixture");
        fixture(&root);
        let p = profile(&root, &stacks::built_in(), &|| false).unwrap();
        let names = |v: &Value, k: &str| v.as_array().unwrap().iter().map(|x| if k.is_empty() { x.as_str().unwrap().to_owned() } else { x[k].as_str().unwrap().to_owned() }).collect::<Vec<_>>();
        assert_eq!(names(&p["stacks"], "name"), ["Node.js", "Python"]);
        assert_eq!((p["stacks"][0]["test"].as_str(), p["stacks"][0]["build"].as_str(), p["stacks"][0]["run"].as_str()), (Some("npm test"), Some(""), Some("npm run dev")));
        assert_eq!(names(&p["frameworks"], ""), ["Express", "FastAPI", "React", "Vitest"]);
        assert_eq!(names(&p["parts"], "name"), ["src", "src/data", "src/ui", "worker"]);
        assert_eq!(p["uses"], json!([{"from":"src","to":"src/ui","count":1},{"from":"src/ui","to":"src/data","count":1}]));
        assert_eq!(names(&p["entries"], ""), ["src/main.ts", "worker/main.py"]);
        assert_eq!(p["tests"]["files"], json!(["src/data/orders.test.ts"]));
        assert_eq!(names(&p["rules"], "text"), ["An order must have at least one item before payment.", "if (order.discount > 30) throw Error('too much');"]);
        let risks = names(&p["risks"], "kind");
        assert!(["no_lockfile", "no_ci", "no_readme", "no_git"].iter().all(|k| risks.iter().any(|r| r == k)) && !risks.iter().any(|r| r == "no_tests"), "{risks:?}");
    }
    #[test]
    fn manifests_of_several_ecosystems_are_read() {
        assert_eq!(dependencies("Cargo.toml", "[package]\nname=\"x\"\n[dependencies]\nserde = \"1\"\nureq = { version = \"3.1\", features = [] }\n[dev-dependencies]\ntempfile = \"3\"\n"), [("serde".into(), "1".into(), false), ("ureq".into(), "3.1".into(), false), ("tempfile".into(), "3".into(), true)]);
        assert_eq!(dependencies("pyproject.toml", "[project]\ndependencies = [\n  \"flask>=3\",\n  \"rich[all]==13; python_version>'3'\",\n]\nname='x'\n").iter().map(|d| (d.0.as_str(), d.1.as_str())).collect::<Vec<_>>(), [("flask", ">=3"), ("rich", "==13")]);
        assert_eq!(dependencies("go.mod", "module x\nrequire (\n\tgithub.com/gin-gonic/gin v1.9.0\n)\n")[0].0, "gin-gonic/gin");
    }
    #[test]
    fn a_repository_is_cloned_profiled_and_never_overwrites_a_folder() {
        let b = Bench::new();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let (from, into) = (b.dir.join("origin/shop"), b.dir.join("copies"));
        fixture(&from);
        std::fs::create_dir_all(&into).unwrap();
        let git = |args: &[&str]| assert!(std::process::Command::new("git").current_dir(&from).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).output().unwrap().status.success());
        git(&["init", "-q"]); git(&["add", "-A"]); git(&["commit", "-qm", "x"]);
        let clone = |url: &str| ask(json!({"do":"clone","from":url,"into":into}));
        for bad in ["http://example.com/a", "https://user:pw@example.com/a", "https://localhost/a", "ext::sh -c x", "git@github.com:a/b", "/", into.to_str().unwrap()] { assert_eq!(clone(bad), Err("CLONE_ADDRESS_REJECTED"), "{bad}") }
        let p = clone(from.to_str().unwrap()).unwrap();
        assert!(into.join("shop/src/main.ts").is_file());
        assert_eq!(clone(from.to_str().unwrap()), Err("CLONE_FOLDER_EXISTS"));
        assert!(into.join("shop/src/main.ts").is_file());
        let seen = ask(json!({"do":"profile","project_id":p["id"]})).unwrap();
        assert_eq!((seen["outdated"].clone(), seen["rules"].as_array().unwrap().len()), (json!(false), 2));
        let id = &seen["rules"][0]["id"];
        let judged = ask(json!({"do":"judge_rule","project_id":p["id"],"id":id,"real":true})).unwrap();
        assert_eq!((judged["rules"].as_array().unwrap().len(), judged["confirmed"][0]["id"].clone()), (1, id.clone()));
        // The owner's word survives a new profile and reaches the chats.
        ask(json!({"do":"make_profile","project_id":p["id"]})).unwrap();
        assert!(prompt(&b.a.inner.db().unwrap(), p["id"].as_str().unwrap()).unwrap().contains("Keep them:\n- An order must have"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(clone(from.to_str().unwrap()).is_err());
    }
}
