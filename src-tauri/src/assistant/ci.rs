//! Watches the checks of a branch, explains a failure from its log alone,
//! prepares the fix, and runs the checks again on the new commit. The service
//! is a practice one: it looks at the files of the commit and runs no project
//! code, so its result is real for what it checks and says nothing about the
//! project's own tests.
use super::{engine, files, proposals, redact::redact, releases, services, store::{self, R}, work, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{collections::BTreeSet, path::Path};

fn git(root: &Path, args: &[&str]) -> R<String> { let o = files::git(root, args, false, &|| false)?; if o.ok { Ok(o.text) } else { Err("CI_GIT_FAILED") } }

/// The practice service: jobs with a log each, made from one commit.
fn practice(root: &Path, commit: &str) -> R<Vec<Value>> {
    let names: Vec<String> = git(root, &["ls-tree", "-r", "--name-only", commit])?.lines().map(str::to_owned).collect();
    let all: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let show = |p: &str| git(root, &["show", &format!("{commit}:{p}")]);
    let job = |name: &str, log: Vec<String>, bad: bool| json!({"name":name,"status":if bad { "failed" } else { "passed" },"log":log});
    let mut out = Vec::new();

    let (mut log, mut bad) = (vec!["Checking data files".to_owned()], false);
    for p in names.iter().filter(|p| p.ends_with(".json") && !p.contains("tsconfig") && !p.contains("node_modules/")).take(200) {
        if let Err(e) = serde_json::from_str::<Value>(&show(p)?) { bad = true; log.push(format!("SyntaxError: Unexpected token in JSON at {p}:{}:{}", e.line(), e.column())) }
    }
    if !bad { log.push("All data files can be read".into()) }
    out.push(job("data files", log, bad));

    let (mut log, mut bad) = (vec!["npm ci".to_owned()], false);
    if all.contains("package.json") && all.contains("package-lock.json") {
        if let (Ok(p), Ok(l)) = (serde_json::from_str::<Value>(&show("package.json")?), serde_json::from_str::<Value>(&show("package-lock.json")?)) {
            for kind in ["dependencies", "devDependencies"] { for (n, v) in p[kind].as_object().into_iter().flatten() { if l["packages"][""][kind][n] != *v { bad = true; log.push(format!("npm error Missing: {n}@{} from lock file", v.as_str().unwrap_or(""))) } } }
        }
        if bad { log.insert(1, "npm error `npm ci` can only install packages when your package.json and package-lock.json are in sync.".into()) }
    }
    if !bad { log.push("Lock file matches".into()) }
    out.push(job("packages", log, bad));

    let (mut log, mut bad) = (vec!["Resolving imports".to_owned()], false);
    for p in names.iter().filter(|p| ["js", "jsx", "ts", "tsx", "mjs", "cjs"].contains(&p.rsplit('.').next().unwrap_or(""))).take(1000) {
        for l in show(p)?.lines() {
            if l.starts_with("<<<<<<< ") { bad = true; log.push(format!("SyntaxError: Merge conflict marker encountered in {p}")) }
            let Some(written) = relative(l) else { continue };
            let Some(to) = super::standards::import(p, l) else { continue };
            if !candidates(&to).iter().any(|c| all.contains(c.as_str())) { bad = true; log.push(format!("Error: Cannot find module '{written}' imported from {p}")) }
        }
    }
    if !bad { log.push("Every import was found".into()) }
    out.push(job("imports", log, bad));
    Ok(out)
}
/// The path as written in an import of a neighbouring file.
fn relative(line: &str) -> Option<&str> {
    let l = line.trim_start();
    if l.starts_with("//") || l.starts_with('*') || !(l.contains("from ") || l.contains("require(") || l.contains("import")) { return None }
    ["'./", "\"./", "'../", "\"../"].iter().find_map(|s| { let i = l.find(s)? + 1; let end = l[i..].find(['\'', '"'])? + i; Some(&l[i..end]) }).filter(|p| !p.contains('?') && !p.contains('$'))
}
fn candidates(to: &str) -> Vec<String> {
    let bare = to.trim_end_matches(".js");
    let mut v = vec![to.to_owned()];
    for e in ["js", "jsx", "ts", "tsx", "mjs", "cjs", "json", "css", "vue"] { v.push(format!("{to}.{e}")); v.push(format!("{bare}.{e}")); v.push(format!("{to}/index.{e}")) }
    v
}

/// Reads the reason of a failure from its log, the same way for any service.
fn diagnose(log: &[String]) -> Value {
    for (n, line) in log.iter().enumerate() {
        let part = |a: &str, b: &str| line.split_once(a).and_then(|(_, r)| r.split_once(b)).map(|(v, _)| v.to_owned());
        let found = if let Some(at) = line.split_once("in JSON at ").map(|(_, r)| r.split(':').next().unwrap_or("").to_owned()) { Some(json!({"kind":"bad_json","path":at})) }
            else if line.contains("package.json and package-lock.json are in sync") { Some(json!({"kind":"lock_behind","path":"package-lock.json"})) }
            else if line.contains("Merge conflict marker") { Some(json!({"kind":"conflict_marker","path":line.rsplit(" in ").next().unwrap_or("")})) }
            else if let (Some(name), Some((_, from))) = (part("Cannot find module '", "'"), line.rsplit_once(" imported from ")) { Some(json!({"kind":"missing_file","name":name,"path":from.trim()})) }
            else { None };
        if let Some(mut v) = found { v["evidence"] = log.iter().skip(n.saturating_sub(1)).take(4).map(|l| redact(l)).collect(); return v }
    }
    releases::cause(log)
}

/// The change that removes the reason, when there is exactly one sure answer.
fn remedy(root: &Path, commit: &str, why: &Value) -> R<Vec<proposals::Change>> {
    let path = why["path"].as_str().unwrap_or("");
    match why["kind"].as_str() {
        Some("bad_json") => {
            let text = files::read_text(root, path)?;
            // The usual reason: a comma before a closing bracket.
            let (mut out, mut inside, mut back) = (String::new(), false, false);
            let chars: Vec<char> = text.chars().collect();
            for (n, c) in chars.iter().enumerate() {
                if inside { if back { back = false } else if *c == '\\' { back = true } else if *c == '"' { inside = false } } else if *c == '"' { inside = true }
                else if *c == ',' && chars[n + 1..].iter().find(|c| !c.is_whitespace()).is_some_and(|c| "]}".contains(*c)) { continue }
                out.push(*c);
            }
            if out == text || serde_json::from_str::<Value>(&out).is_err() { return Err("CI_NO_SURE_FIX") }
            Ok(vec![(path.into(), Some(out))])
        }
        Some("missing_file") => {
            let (name, text) = (why["name"].as_str().unwrap_or(""), files::read_text(root, path)?);
            let last = name.rsplit('/').next().unwrap_or(name).to_lowercase();
            let bare = |p: &str| { let f = p.rsplit('/').next().unwrap_or(p); f.rsplit_once('.').map_or(f, |(a, _)| a).to_lowercase() };
            // The same file name in another place or in other letters.
            let all = git(root, &["ls-tree", "-r", "--name-only", commit])?;
            let same: Vec<&str> = all.lines().filter(|p| *p != path && p.rsplit('.').next().is_some_and(|e| ["js", "jsx", "ts", "tsx", "mjs", "cjs", "json", "css", "vue"].contains(&e)) && (bare(p) == bare(&last) || p.rsplit('/').next().is_some_and(|f| f.to_lowercase() == last))).collect();
            let [there] = same.as_slice() else { return Err("CI_NO_SURE_FIX") };
            let dir: Vec<&str> = path.split('/').collect::<Vec<_>>().split_last().map(|(_, d)| d.to_vec()).unwrap_or_default();
            let to: Vec<&str> = there.split('/').collect();
            let common = dir.iter().zip(&to).take_while(|(a, b)| a == b).count();
            let up = dir.len() - common;
            let mut new = if up == 0 { "./".to_owned() } else { "../".repeat(up) } + &to[common..].join("/");
            if !last.contains('.') { new.truncate(new.rfind('.').unwrap_or(new.len())) }
            let after = text.replace(&format!("'{name}'"), &format!("'{new}'")).replace(&format!("\"{name}\""), &format!("\"{new}\""));
            if after == text { return Err("CI_NO_SURE_FIX") }
            Ok(vec![(path.into(), Some(after))])
        }
        _ => Err("CI_NO_SURE_FIX"),
    }
}

fn service(project: &str) -> String { format!("ci:{project}") }
/// Runs of the practice service, newest first.
fn runs(db: &Connection, project: &str) -> R<Vec<Value>> {
    let mut all: Vec<Value> = services::simulated(db, &service(project))?.into_iter().map(|(id, mut v)| { v["id"] = id.into(); v }).collect();
    all.sort_by_key(|v| std::cmp::Reverse(v["number"].as_i64().unwrap_or(0)));
    Ok(all)
}

impl Assistant {
    pub(super) fn ci(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        if !root.join(".git").exists() { return Ok(json!({"git":false})) }
        let branch = git(&root, &["branch", "--show-current"]).unwrap_or_default();
        let head = git(&root, &["rev-parse", "HEAD"]).unwrap_or_default();
        let db = self.inner.db()?;
        let settings = work::data(&db, project, "ci")?;
        // A fix that was approved but is not committed yet.
        let waiting = store::rows(&db, "SELECT id,name,data FROM records WHERE project_id=?1 AND kind='proposal' AND state IN ('applied','verified') AND json_extract(data,'$.kind')='ci_fix' ORDER BY updated_ms DESC LIMIT 5", &[&project])?;
        let done = settings["committed"].as_array().cloned().unwrap_or_default();
        let fix = waiting.into_iter().find(|r| !done.contains(&r["id"])).map(|mut r| { work::unpack(&mut r, "data"); json!({"id":r["id"],"files":r["data"]["changes"].as_array().into_iter().flatten().map(|c| c["path"].clone()).collect::<Vec<_>>()}) });
        Ok(json!({"git":true,"branch":branch,"head":head,"protected":engine::protected(&branch),"watch":settings["watch"] == true,"runs":runs(&db, project)?.into_iter().take(10).collect::<Vec<_>>(),"fix":fix}))
    }
    pub(super) fn watch_ci(&self, project: &str, on: bool) -> R<Value> {
        let db = self.inner.db()?;
        let mut s = work::data(&db, project, "ci")?;
        if s.is_null() { s = json!({}) }
        s["watch"] = on.into();
        work::put(&db, project, "ci", &s)?;
        Ok(Value::Null)
    }
    /// Lets the practice service check the current commit of the branch.
    pub(super) fn run_ci(&self, project: &str) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        let (branch, commit) = (git(&root, &["branch", "--show-current"])?, git(&root, &["rev-parse", "HEAD"])?);
        let jobs = practice(&root, &commit)?;
        let bad = jobs.iter().find(|j| j["status"] == "failed");
        let why = bad.map(|j| { let mut w = diagnose(&serde_json::from_value::<Vec<String>>(j["log"].clone()).unwrap_or_default()); w["job"] = j["name"].clone(); w });
        let db = self.inner.db()?;
        let before = runs(&db, project)?;
        let number = before.first().and_then(|r| r["number"].as_i64()).unwrap_or(0) + 1;
        let run = json!({"number":number,"branch":branch,"commit":commit,"status":if bad.is_some() { "failed" } else { "passed" },"jobs":jobs,"why":why,"ms":store::now_ms()});
        services::simulate(&db, &service(project), &format!("{number:06}"), &run)?;
        // Told once per change of state, not after every run.
        let last = before.iter().find(|r| r["branch"] == run["branch"]).and_then(|r| r["status"].as_str());
        if bad.is_some() && last != Some("failed") { store::notify(&db, "warning", "The checks of a branch failed", &format!("{branch}: {}", run["why"]["job"].as_str().unwrap_or("")), None)? }
        if bad.is_none() && last == Some("failed") { store::notify(&db, "info", "The checks of a branch pass again", &branch, None)? }
        drop(db);
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(run)
    }
    pub(super) fn fix_ci(&self, project: &str, number: i64) -> R<Value> {
        let root = self.project_root(project)?;
        let run = runs(&*self.inner.db()?, project)?.into_iter().find(|r| r["number"] == number).ok_or("NOT_FOUND")?;
        let branch = git(&root, &["branch", "--show-current"])?;
        if engine::protected(&branch) { return Err("CI_BRANCH_PROTECTED") }
        if run["branch"] != branch.as_str() || run["commit"] != git(&root, &["rev-parse", "HEAD"])?.as_str() { return Err("CI_OUTDATED") }
        let changes = remedy(&root, run["commit"].as_str().unwrap_or(""), &run["why"])?;
        let evidence: Vec<&str> = run["why"]["evidence"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let id = proposals::propose(&self.inner, project, "ci_fix", "Fix the failed checks", &json!([{"fact":"ci_run","value":format!("#{number}, {branch}")},{"fact":"ci_log","value":evidence.join("\n")}]), changes)?;
        Ok(json!({"id":id}))
    }
    /// Commits exactly the approved fix on this branch and checks it again.
    /// The owner presses this after seeing branch and files.
    pub(super) fn rerun_ci(&self, project: &str, id: &str, branch: &str) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        let state = self.ci(project)?;
        if state["branch"] != branch { return Err("CI_OUTDATED") }
        if engine::protected(branch) { return Err("CI_BRANCH_PROTECTED") }
        if state["fix"]["id"] != id { return Err("NOT_FOUND") }
        let mut row = store::row(&*self.inner.db()?, "SELECT data FROM records WHERE id=?1 AND project_id=?2", &[&id, &project])?;
        work::unpack(&mut row, "data");
        let mut args = self.inner.author(&root)?;
        args.extend(["commit".to_owned(), "--quiet".into(), "--no-verify".into(), "-m".into(), "Fix the failed checks".into(), "--only".into(), "--".into()]);
        for c in row["data"]["changes"].as_array().into_iter().flatten() {
            let path = c["path"].as_str().unwrap_or("");
            if Some(files::sha(&files::read_bytes(&root, path)?).as_str()) != c["after"].as_str() { return Err("FILE_CHANGED_SINCE_EDIT") }
            args.push(format!(":(top,literal){path}"));
        }
        git(&root, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
        {
            let db = self.inner.db()?;
            let mut s = work::data(&db, project, "ci")?;
            if s.is_null() { s = json!({}) }
            let mut done = s["committed"].as_array().cloned().unwrap_or_default();
            done.push(id.into());
            s["committed"] = done.into_iter().rev().take(50).collect();
            work::put(&db, project, "ci", &s)?;
        }
        self.run_ci(project)
    }
    /// Checks branches the owner lets DAKZO follow, once per new commit.
    pub(super) fn follow_ci(&self) -> R<()> {
        let all = store::rows(&*self.inner.db()?, "SELECT project_id FROM project_data WHERE kind='ci' AND json_extract(data,'$.watch')=1", &[])?;
        for p in all.iter().filter_map(|r| r["project_id"].as_str()) {
            let Ok(s) = self.ci(p) else { continue };
            let known = s["runs"].as_array().into_iter().flatten().any(|r| r["commit"] == s["head"] && r["branch"] == s["branch"]);
            if s["git"] == true && s["branch"] != "" && !known { let _ = self.run_ci(p); }
        }
        Ok(())
    }
}

/// What the chat may read about the checks.
pub(super) fn told(inner: &super::Inner, project: &str) -> R<String> {
    let Some(r) = runs(&*inner.db()?, project)?.into_iter().next() else { return Ok("No checks have run yet.".into()) };
    let logs: String = r["jobs"].as_array().into_iter().flatten().map(|j| format!("\n[{}] {}\n{}", j["status"].as_str().unwrap_or(""), j["name"].as_str().unwrap_or(""), j["log"].as_array().into_iter().flatten().filter_map(Value::as_str).map(redact).collect::<Vec<_>>().join("\n"))).collect();
    Ok(files::clip(&format!("Practice checks #{} on {} at {}: {}{logs}\nDiagnosis: {}", r["number"], r["branch"].as_str().unwrap_or(""), r["commit"].as_str().unwrap_or(""), r["status"].as_str().unwrap_or(""), r["why"]), 20_000))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn a_failed_check_is_explained_fixed_on_the_branch_and_run_again() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |p: &str, t: &str| { std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap(); std::fs::write(root.join(p), t).unwrap() };
        let g = |args: &[&str]| { let o = std::process::Command::new("git").current_dir(&root).args(args).output().unwrap(); assert!(o.status.success(), "{args:?}"); String::from_utf8_lossy(&o.stdout).trim().to_owned() };
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let p = &b.project;
        g(&["init", "-q", "-b", "main"]); g(&["config", "user.name", "t"]); g(&["config", "user.email", "t@example.invalid"]);
        write("src/Cart.js", "export const c = 1;\n"); write("src/app/main.js", "import {c} from './cart';\n"); write("settings.json", "{\"a\": \"1,}\",}\n");
        g(&["add", "-A"]); g(&["commit", "-qm", "x"]);
        let main = g(&["rev-parse", "HEAD"]);
        assert_eq!(ask(json!({"do":"run_ci","project_id":p})).unwrap()["why"]["kind"], "bad_json");
        assert_eq!(ask(json!({"do":"fix_ci","project_id":p,"number":1})), Err("CI_BRANCH_PROTECTED"));
        g(&["checkout", "-qb", "work"]);
        ask(json!({"do":"watch_ci","project_id":p,"on":true})).unwrap();
        b.a.follow_ci().unwrap(); b.a.follow_ci().unwrap();
        let state = || ask(json!({"do":"ci","project_id":p})).unwrap();
        assert_eq!(state()["runs"][0]["number"], 2, "one run per commit");
        for (number, file, text) in [(2, "settings.json", "{\"a\": \"1,}\"}\n"), (3, "src/app/main.js", "import {c} from '../Cart';\n")] {
            let id = ask(json!({"do":"fix_ci","project_id":p,"number":number})).unwrap()["id"].clone();
            assert!(state()["fix"].is_null(), "nothing to commit before the approval");
            ask(json!({"do":"decide_proposal","id":id,"approve":true})).unwrap();
            assert_eq!(std::fs::read_to_string(root.join(file)).unwrap(), text);
            assert_eq!(ask(json!({"do":"rerun_ci","project_id":p,"id":id,"branch":"other"})), Err("CI_OUTDATED"));
            ask(json!({"do":"rerun_ci","project_id":p,"id":id,"branch":"work"})).unwrap();
            assert_eq!(g(&["show", "--format=", "--name-only", "HEAD"]), file);
        }
        let s = state();
        assert_eq!((s["runs"][0]["status"].clone(), s["runs"][0]["number"].clone(), g(&["rev-parse", "main"])), (json!("passed"), json!(4), main));
        let told = b.call(json!({"op":"notifications"})).unwrap().to_string();
        assert!(told.contains("The checks of a branch failed") && told.contains("The checks of a branch pass again"));
        assert_eq!(ask(json!({"do":"fix_ci","project_id":p,"number":2})), Err("CI_OUTDATED"));
    }
    #[test]
    fn an_unknown_failure_stays_unknown_and_ambiguous_fixes_are_not_guessed() {
        assert_eq!(diagnose(&["boom".into()])["kind"], "unknown");
        assert_eq!(diagnose(&["npm error `npm ci` can only install packages when your package.json and package-lock.json are in sync.".into()])["kind"], "lock_behind");
        assert_eq!(relative("import a from \"./b.js\";"), Some("./b.js"));
        assert_eq!(relative("// import a from './b'"), None);
        let b = Bench::new();
        assert_eq!(remedy(&b.dir.join("project"), "HEAD", &json!({"kind":"lock_behind"})).err(), Some("CI_NO_SURE_FIX"));
    }
}
