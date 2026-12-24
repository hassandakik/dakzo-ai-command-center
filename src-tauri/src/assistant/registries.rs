//! The package updates against the real public registries, judged by the real
//! npm, Cargo and pip. Needs the internet, so it only runs when it is asked for:
//! `cargo test real_ -- --ignored`. Nothing is installed or built.
use super::{crates, pypi, store::R, updates, web};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, process::Command};

/// The app itself connects directly and refuses a proxy; here curl fetches, the rest is the same.
fn fetch(url: &str, body: Option<&Value>) -> R<(u16, Value)> {
    let kind = if url.starts_with("https://registry.npmjs.org/") { "application/vnd.npm.install-v1+json" } else { "application/json" };
    let sent = body.map(Value::to_string);
    let o = Command::new("curl").args(["-sS", "-m", "40", "--retry", "2", "-A", "DAKZO", "-H", &format!("Accept: {kind}"), "-w", "%{http_code}", url]).args(sent.iter().flat_map(|b| ["-H", "Content-Type: application/json", "-d", b.as_str()])).output().map_err(|_| "CHECK_SERVICE_UNREACHABLE")?;
    let at = o.stdout.len().checked_sub(3).ok_or("CHECK_SERVICE_UNREACHABLE")?;
    let status = std::str::from_utf8(&o.stdout[at..]).ok().and_then(|s| s.parse().ok()).ok_or("CHECK_SERVICE_UNREACHABLE")?;
    Ok((status, web::shaped(url, &o.stdout[..at])))
}
fn place(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("dakzo-registry-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(p.join("src")).unwrap();
    p
}
fn run(at: &Path, program: &str, args: &[&str]) -> (bool, String) {
    let o = Command::new(program).current_dir(at).args(args).output().unwrap();
    (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
}
fn read(at: &Path, f: &str) -> String { std::fs::read_to_string(at.join(f)).unwrap() }

#[test]
#[ignore = "needs the internet, cargo and curl"]
fn real_crates_give_a_lock_file_cargo_accepts_unchanged() {
    let at = place("cargo");
    std::fs::write(at.join("src/lib.rs"), "").unwrap();
    let manifest = "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nrand = \"0.8.4\"\nregex = \"1.8.0\"\nserde = { version = \"1.0.150\", features = [\"derive\"] }\nserde_json = \"1.0.90\"\n";
    std::fs::write(at.join("Cargo.toml"), manifest).unwrap();
    assert!(run(&at, "cargo", &["generate-lockfile"]).0);
    for (n, v) in [("regex", "1.8.0"), ("serde_json", "1.0.90"), ("serde", "1.0.150"), ("rand", "0.8.4"), ("itoa", "1.0.5")] { let r = run(&at, "cargo", &["update", "-p", n, "--precise", v]); assert!(r.0, "{n}: {}", r.1); }
    // A compatible one, one that moves a shared package, one to another main version, and one that only came along.
    for (n, v) in [("regex", "1.11.1"), ("serde", "1.0.219"), ("rand", "0.9.1"), ("itoa", "1.0.9")] {
        let (manifest, lock, mut net) = (read(&at, "Cargo.toml"), read(&at, "Cargo.lock"), crates::Net::new(&fetch, &|| false));
        let p = if n == "itoa" { crates::lift(&manifest, &lock, n, "1.0.5", v, &mut net) } else { crates::plan(&manifest, &lock, n, v, v, false, &mut net) }.unwrap();
        std::fs::write(at.join("Cargo.toml"), &p.manifest).unwrap();
        std::fs::write(at.join("Cargo.lock"), &p.lock).unwrap();
        println!("{n} {v}: {} runs {:?} licences {:?}", p.changed.len(), p.runs, p.licences);
        let said = run(&at, "cargo", &["metadata", "--locked", "--format-version", "1"]);
        if !said.0 { std::fs::write(at.join("ours.lock"), &p.lock).unwrap(); run(&at, "cargo", &["metadata", "--format-version", "1"]); panic!("{n} {v}\n{}\n{}", &said.1[..said.1.len().min(900)], run(&at, "diff", &["ours.lock", "Cargo.lock"]).1) }
    }
    std::fs::remove_dir_all(at).unwrap();
}
#[test]
#[ignore = "needs the internet, npm and curl"]
fn real_npm_packages_give_a_lock_file_npm_accepts_unchanged() {
    let at = place("npm");
    let manifest = |e: &str, d: &str| json!({"name":"probe","version":"1.0.0","dependencies":{"express":e},"devDependencies":{"mocha":d}});
    let mut now = manifest("^4.17.1", "^9.0.0");
    // `braces` is named first and then left to those who bring it along, which keeps its old version.
    for extra in [json!({"mocha":"9.0.0","braces":"3.0.2"}), json!({"mocha":"9.0.0"})] {
        std::fs::write(at.join("package.json"), json!({"name":"probe","version":"1.0.0","dependencies":{"express":"4.17.1"},"devDependencies":extra}).to_string()).unwrap();
        let old = run(&at, "npm", &["install", "--package-lock-only", "--ignore-scripts", "--no-audit", "--no-fund"]);
        assert!(old.0, "{}", old.1);
    }
    let mut lock = read(&at, "package-lock.json").replace("\"express\": \"4.17.1\"", "\"express\": \"^4.17.1\"").replace("\"mocha\": \"9.0.0\"", "\"mocha\": \"^9.0.0\"");
    assert!(updates::holds(&lock, "braces", "3.0.2") && updates::leads(&lock, "braces", "3.0.2").unwrap() == ["mocha"]);
    for (n, v, next) in [("braces", "3.0.3", now.clone()), ("express", "4.21.2", manifest("^4.21.2", "^9.0.0")), ("mocha", "10.8.2", manifest("^4.21.2", "^10.8.2")), ("express", "5.1.0", manifest("^5.1.0", "^10.8.2"))] {
        let p = if n == "braces" { updates::lift(&now, &lock, n, "3.0.2", v, &fetch, &|| false) } else { updates::plan(&now, &lock, n, v, &format!("^{v}"), &fetch, &|| false) }.unwrap();
        println!("{n} {v}: {} notes {:?}", p.changed.len(), p.notes);
        std::fs::write(at.join("package.json"), next.to_string()).unwrap();
        std::fs::write(at.join("package-lock.json"), &p.lock).unwrap();
        // `npm ci` refuses a lock file that does not fit; `npm ls` names what is missing or wrong.
        let (ci, ls) = (run(&at, "npm", &["ci", "--dry-run", "--ignore-scripts", "--no-audit", "--no-fund"]), run(&at, "npm", &["ls", "--all", "--package-lock-only"]));
        assert!(ci.0 && ls.0, "{n} {v}\n{}\n{}", ci.1, ls.1);
        // What npm itself would write for the same versions.
        assert!(run(&at, "npm", &["install", "--package-lock-only", "--ignore-scripts", "--no-audit", "--no-fund"]).0);
        let (ours, theirs): (Value, Value) = (serde_json::from_str(&p.lock).unwrap(), serde_json::from_str(&read(&at, "package-lock.json")).unwrap());
        let keys = |v: &Value| v["packages"].as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>();
        let mut odd: Vec<String> = keys(&ours).symmetric_difference(&keys(&theirs)).map(|k| format!("{k}: only in one")).collect();
        for (k, a) in ours["packages"].as_object().unwrap() { let b = &theirs["packages"][k]; for f in ["version", "integrity", "dev", "optional", "peer", "devOptional"] { if !b.is_null() && a[f] != b[f] { odd.push(format!("{k} {f}: {} / {}", a[f], b[f])) } } }
        assert!(odd.is_empty(), "{n} {v}\n{}", odd.join("\n"));
        (now, lock) = (next, p.lock);
    }
    std::fs::remove_dir_all(at).unwrap();
}
#[test]
#[ignore = "needs the internet, pip and curl"]
fn real_python_packages_give_a_list_pip_accepts_with_its_checksums() {
    let at = place("pip");
    let (ok, said) = run(&at, "python3", &["-c", "import sys; print('%d.%d' % sys.version_info[:2])"]);
    assert!(ok);
    let python = said.trim().to_owned();
    let v = fetch("https://pypi.org/pypi/idna/3.4/json", None).unwrap().1;
    let sums: Vec<String> = v["urls"].as_array().unwrap().iter().map(|u| format!("--hash=sha256:{}", u["digests"]["sha256"].as_str().unwrap())).collect();
    let mut list = format!("idna==3.4 \\\n    {}\n", sums.join(" \\\n    "));
    for (n, v) in [("requests", "2.31.0"), ("requests", "2.32.3"), ("flask", "3.0.3"), ("idna", "3.10"), ("urllib3", "2.0.4"), ("urllib3 lifted", "2.2.2")] {
        let mut net = pypi::Net::new(&fetch, &|| false);
        let p = match n.strip_suffix(" lifted") { Some(n) => pypi::lift(None, &list, n, v, Some(&python), &mut net), None => pypi::plan(None, &list, &[(n.to_owned(), v.to_owned())], Some(&python), &mut net) }.unwrap();
        println!("{n} {v}: {} notes {:?} licences {:?}", p.changed.len(), p.notes, p.licences);
        assert!(p.sealed);
        std::fs::write(at.join("requirements.txt"), &p.pins).unwrap();
        // With checksums pip also refuses when a needed package is missing from the list.
        let r = run(&at, "python3", &["-m", "pip", "install", "--dry-run", "--ignore-installed", "--require-hashes", "--only-binary", ":all:", "--disable-pip-version-check", "-r", "requirements.txt"]);
        assert!(r.0, "{n} {v}\n{}\n{}", r.1, p.pins);
        list = p.pins;
    }
    std::fs::remove_dir_all(at).unwrap();
}
#[test]
#[ignore = "needs the internet, npm, cargo and curl"]
fn real_weak_packages_are_found_repaired_and_gone_afterwards() {
    let b = super::services::Bench::new();
    let root = b.dir.join("project");
    std::fs::create_dir_all(root.join("src")).unwrap();
    let write = |f: &str, t: &str| std::fs::write(root.join(f), t).unwrap();
    // `minimist` only comes along with `mkdirp`, which names it exactly.
    write("package.json", "{\n  \"name\": \"probe\",\n  \"version\": \"1.0.0\",\n  \"dependencies\": {\n    \"lodash\": \"4.17.20\",\n    \"mkdirp\": \"0.5.1\"\n  }\n}\n");
    write("src/index.js", "import {pick} from 'lodash';\nexport const one = pick({a: 1}, 'a');\n");
    write("Cargo.toml", "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nsmallvec = \"1.6.0\"\n");
    write("src/lib.rs", "pub fn one() -> smallvec::SmallVec<[u8; 4]> { smallvec::SmallVec::new() }\n");
    write("requirements.txt", "certifi==2024.8.30\ncharset-normalizer==3.3.2\nidna==3.10\nrequests==2.31.0\nurllib3==2.0.4\n");
    assert!(run(&root, "npm", &["install", "--package-lock-only", "--ignore-scripts", "--no-audit", "--no-fund"]).0);
    assert!(run(&root, "cargo", &["generate-lockfile"]).0 && run(&root, "cargo", &["update", "-p", "smallvec", "--precise", "1.6.0"]).0);
    b.a.look_for_updates(&b.project, &fetch).unwrap();
    b.call(json!({"op":"save_check","id":b.project,"every":0,"online":true,"max_lines":800})).unwrap();
    let weak = || -> Vec<Value> { b.a.check(&b.project, false, &fetch).unwrap(); b.a.check_state(&b.project).unwrap()["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == "vulnerable").cloned().collect() };
    let named = |all: &[Value]| all.iter().map(|f| f["path"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let first = weak();
    for f in &first { println!("{} {} {} fixed {} used {} direct {} {}", f["path"], f["severity"], f["certainty"], f["fixed"], f["used"], f["direct"], f["note"]) }
    for (name, uses) in [("lodash 4.17.20", true), ("minimist 0.0.8", false), ("smallvec 1.6.0", true), ("requests 2.31.0", false), ("urllib3 2.0.4", false)] {
        let f = first.iter().find(|f| f["path"] == name).unwrap_or_else(|| panic!("{name} is not among {:?}", named(&first)));
        assert!(f["certainty"] == "confirmed" && f["fixed"].is_string() && f["used"] == uses, "{f}");
    }
    // The owner approves what still fits; what another repair overtook is prepared again.
    for turn in 0..6 {
        let said = b.a.mend(&b.project, &fetch).unwrap();
        println!("{turn}: {said}");
        let open: Vec<Value> = b.a.proposals(&b.project).unwrap().as_array().unwrap().iter().filter(|p| p["state"] == "open").cloned().collect();
        if open.is_empty() { break }
        for p in &open {
            if b.a.proposals(&b.project).unwrap().as_array().unwrap().iter().any(|x| x["id"] == p["id"] && x["stale"] == true) { continue }
            b.a.decide_proposal(p["id"].as_str().unwrap(), true, true).unwrap();
        }
        println!("   left {:?}", named(&weak()));
    }
    let left = weak();
    assert!(left.is_empty(), "{:?}", named(&left));
    assert!(run(&root, "npm", &["ci", "--dry-run", "--ignore-scripts", "--no-audit", "--no-fund"]).0 && run(&root, "cargo", &["metadata", "--locked", "--format-version", "1"]).0);
}
/// One weak package that several others bring along: no single update helps.
/// Works the repair out, says what it moves, and approves it like the owner.
fn together(files: &[(&str, String)], system: &str, name: &str, bad: &str, safe: &str, prepare: &dyn Fn(&Path), expected: &[&str]) -> (super::services::Bench, PathBuf) {
    let b = super::services::Bench::new();
    let root = b.dir.join("project");
    std::fs::create_dir_all(root.join("src")).unwrap();
    for (f, t) in files { std::fs::write(root.join(f), t).unwrap() }
    prepare(&root);
    b.a.look_for_updates(&b.project, &fetch).unwrap();
    let id = b.a.repair(&b.project, system, name, bad, safe, &fetch).unwrap()["id"].as_str().unwrap().to_owned();
    let p = super::store::row(&b.a.inner.db().unwrap(), "SELECT name,data FROM records WHERE id=?1", &[&id]).unwrap();
    let p: Value = serde_json::from_str(p["data"].as_str().unwrap()).unwrap();
    println!("{}", p["why"]);
    let moved = p["why"].as_array().unwrap().iter().find(|w| w["fact"] == "update_together").unwrap()["value"].as_str().unwrap().to_owned();
    for e in expected { assert!(moved.contains(e), "{e} is not in {moved}") }
    b.a.decide_proposal(&id, true, true).unwrap();
    (b, root)
}
#[test]
#[ignore = "needs the internet, npm and curl"]
fn real_npm_packages_that_bring_a_weak_one_are_updated_together() {
    // Both name `qs` 6.7.0 exactly.
    let (_b, root) = together(&[("package.json", "{\n  \"name\": \"probe\",\n  \"version\": \"1.0.0\",\n  \"dependencies\": {\n    \"body-parser\": \"1.19.0\",\n    \"express\": \"4.17.1\"\n  }\n}\n".into())], "npm", "qs", "6.7.0", "6.7.3",
        &|at| assert!(run(at, "npm", &["install", "--package-lock-only", "--ignore-scripts", "--no-audit", "--no-fund"]).0), &["body-parser 1.19.0", "express 4.17.1"]);
    let ls = run(&root, "npm", &["ls", "qs", "--all", "--package-lock-only"]);
    println!("{}", ls.1);
    assert!(ls.0 && ls.1.contains("qs@") && !ls.1.contains("qs@6.7.0"));
    let ci = run(&root, "npm", &["ci", "--dry-run", "--ignore-scripts", "--no-audit", "--no-fund"]);
    assert!(ci.0, "{}", ci.1);
    let before = read(&root, "package-lock.json");
    assert!(run(&root, "npm", &["install", "--package-lock-only", "--ignore-scripts", "--no-audit", "--no-fund"]).0);
    assert_eq!(serde_json::from_str::<Value>(&before).unwrap()["packages"], serde_json::from_str::<Value>(&read(&root, "package-lock.json")).unwrap()["packages"], "npm changes nothing in it");
}
#[test]
#[ignore = "needs the internet, cargo and curl"]
fn real_crates_that_bring_a_weak_one_are_updated_together() {
    // Both ask for `idna` 0.5; the safe one is 1.0.
    let (_b, root) = together(&[("Cargo.toml", "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\ncookie_store = \"0.21\"\nurl = \"2.5\"\n".into()), ("src/lib.rs", String::new())], "crates.io", "idna", "0.5.0", "1.0.0",
        &|at| for (n, v) in [("", ""), ("cookie_store", "0.21.0"), ("url", "2.5.2")] { let r = if n.is_empty() { run(at, "cargo", &["generate-lockfile"]) } else { run(at, "cargo", &["update", "-p", n, "--precise", v]) }; assert!(r.0, "{}", r.1) }, &["cookie_store 0.21.0", "url 2.5.2"]);
    let before = read(&root, "Cargo.lock");
    let r = run(&root, "cargo", &["metadata", "--locked", "--format-version", "1"]);
    if !r.0 { run(&root, "cargo", &["metadata", "--format-version", "1"]); std::fs::write(root.join("before.lock"), &before).unwrap(); println!("{}", run(&root, "diff", &["-U4", "before.lock", "Cargo.lock"]).1) }
    assert!(r.0 && !before.contains("name = \"idna\"\nversion = \"0.5.0\""), "{}", files_tail(&r.1));
    assert_eq!(before, read(&root, "Cargo.lock"));
}
fn files_tail(t: &str) -> String { t.chars().rev().take(1500).collect::<Vec<_>>().into_iter().rev().collect() }
#[test]
#[ignore = "needs the internet, pip and curl"]
fn real_python_packages_that_bring_a_weak_one_are_updated_together() {
    // Both forbid `idna` 3.
    let pins = |at: &Path| {
        let r = run(at, "python3", &["-m", "pip", "install", "--dry-run", "--ignore-installed", "--only-binary", ":all:", "--disable-pip-version-check", "--quiet", "--report", "found.json", "httpx==0.13.3", "requests==2.25.1"]);
        assert!(r.0, "{}", r.1);
        let v: Value = serde_json::from_str(&read(at, "found.json")).unwrap();
        let mut all: Vec<String> = v["install"].as_array().unwrap().iter().map(|p| format!("{}=={}\n", p["metadata"]["name"].as_str().unwrap().to_lowercase(), p["metadata"]["version"].as_str().unwrap())).collect();
        all.sort();
        println!("{}", all.concat());
        std::fs::write(at.join("requirements.txt"), all.concat()).unwrap();
        std::fs::remove_file(at.join("found.json")).unwrap();
    };
    let (_b, root) = together(&[("requirements.in", "httpx\nrequests\n".into())], "PyPI", "idna", "2.10", "3.7", &pins, &["httpx 0.13.3", "requests 2.25.1"]);
    println!("{}", read(&root, "requirements.txt"));
    let r = run(&root, "python3", &["-m", "pip", "install", "--dry-run", "--ignore-installed", "--no-deps", "--only-binary", ":all:", "--disable-pip-version-check", "-r", "requirements.txt"]);
    assert!(r.0, "{}", r.1);
    // With all needs looked at, pip still picks exactly these.
    let r = run(&root, "python3", &["-m", "pip", "install", "--dry-run", "--ignore-installed", "--only-binary", ":all:", "--disable-pip-version-check", "--quiet", "--report", "found.json", "-r", "requirements.txt"]);
    assert!(r.0, "{}", r.1);
    let (v, list) = (serde_json::from_str::<Value>(&read(&root, "found.json")).unwrap(), read(&root, "requirements.txt"));
    for p in v["install"].as_array().unwrap() { let want = format!("{}=={}", p["metadata"]["name"].as_str().unwrap().to_lowercase().replace('_', "-"), p["metadata"]["version"].as_str().unwrap()); assert!(list.to_lowercase().replace('_', "-").contains(&want), "{want} is missing in {list}") }
    assert!(!list.contains("idna==2.10"));
}
