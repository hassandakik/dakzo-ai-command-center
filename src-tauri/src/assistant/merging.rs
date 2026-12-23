//! Brings two branches together from start to finish: solves what can keep
//! both changes, hands the rest to the owner, checks that nothing of either
//! side got lost, and commits only when the owner says so. Test results are
//! read from a report; DAKZO does not run the project.
use super::{conflicts::{self, Outcome}, delivery, files, proposals, redact, store::{self, R}, unused, within, work, Assistant};
use serde_json::{json, Value};
use std::{collections::{BTreeSet, HashMap}, path::Path};

fn git(root: &Path, args: &[&str]) -> R<String> { let o = files::git(root, args, false, &|| false)?; if o.ok { Ok(o.text) } else { Err("MERGE_GIT_FAILED") } }
fn version(root: &Path, at: &str, path: &str) -> Option<String> { files::git(root, &["show", &format!("{at}:{path}")], false, &|| false).ok().filter(|o| o.ok).map(|o| o.text) }
fn listed(text: &str) -> Vec<String> { text.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect() }

/// Lines one side added that the result does not have, counted, so a line
/// that belongs there twice must be there twice.
fn lost(base: &str, side: &str, merged: &str) -> Vec<String> {
    let count = |t: &str| { let mut m: HashMap<String, i32> = HashMap::new(); for l in t.lines().map(str::trim).filter(|l| l.chars().any(char::is_alphanumeric)) { *m.entry(l.to_owned()).or_default() += 1 } m };
    let (b, s, m) = (count(base), count(side), count(merged));
    let mut out: Vec<String> = s.iter().filter(|(l, n)| **n > b.get(*l).copied().unwrap_or(0) && m.get(*l).copied().unwrap_or(0) < **n).map(|(l, _)| l.clone()).collect();
    out.sort();
    out
}
/// Names defined twice although neither side did that.
fn doubled(path: &str, ours: &str, theirs: &str, merged: &str) -> Vec<String> {
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
    let names = |t: &str| { let mut m: HashMap<String, i32> = HashMap::new(); for l in t.lines().filter(|l| !l.starts_with(char::is_whitespace)) { if let Some((n, _)) = unused::definition(l, ext) { *m.entry(n.to_owned()).or_default() += 1 } } m };
    let (a, b) = (names(ours), names(theirs));
    let mut out: Vec<String> = names(merged).into_iter().filter(|(n, c)| *c > 1 && a.get(n).copied().unwrap_or(0) < *c && b.get(n).copied().unwrap_or(0) < *c).map(|(n, _)| n).collect();
    out.sort();
    out
}

struct Merge { head: String, other: String, base: String, open: Vec<String>, both: Vec<String> }
fn current(root: &Path) -> R<Option<Merge>> {
    let Some(other) = files::git(root, &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"], false, &|| false).ok().filter(|o| o.ok).map(|o| o.text) else { return Ok(None) };
    let head = git(root, &["rev-parse", "HEAD"])?;
    let base = git(root, &["merge-base", "HEAD", "MERGE_HEAD"])?;
    let open = listed(&git(root, &["diff", "--name-only", "--diff-filter=U"])?);
    let side = |to: &str| -> R<BTreeSet<String>> { Ok(listed(&git(root, &["diff", "--name-only", &base, to])?).into_iter().collect()) };
    let mut both: Vec<String> = side("HEAD")?.intersection(&side("MERGE_HEAD")?).cloned().collect();
    for p in &open { if !both.contains(p) { both.push(p.clone()) } }
    Ok(Some(Merge { head, other, base, open, both }))
}
/// Works on several files at once, in their order: every file needs Git a few
/// times, and starting a program is slow on Windows.
fn each<T: Send>(paths: &[String], f: impl Fn(&String) -> T + Sync) -> Vec<T> {
    let at_once = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    std::thread::scope(|s| {
        let parts: Vec<_> = paths.chunks(paths.len().div_ceil(at_once).max(1)).map(|c| s.spawn(|| c.iter().map(&f).collect::<Vec<T>>())).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}
/// One look at every file both sides changed. `seal` names what was seen.
fn look(root: &Path, m: &Merge) -> R<Value> {
    let out = each(&m.both, |path| {
        let text = files::read_text(root, path).ok();
        let marked = text.as_deref().is_some_and(|t| t.lines().any(|l| l.starts_with("<<<<<<< ")) && t.lines().any(|l| l.starts_with(">>>>>>> ")));
        if marked {
            let (state, note, count) = match conflicts::solve(root, path, &|| false) { Ok(Outcome::Solved { count, .. }) => ("solvable", String::new(), count), Ok(Outcome::Owner(why)) => ("choose", redact::redact(&why), 0), Err(code) => ("choose", code.to_owned(), 0) };
            return json!({"path":path,"state":state,"note":note,"count":count});
        }
        let get = |at: &str| version(root, at, path);
        let (base, ours, theirs) = (get(&m.base), get("HEAD"), get("MERGE_HEAD"));
        // Deleted on one side and changed on the other is always a decision.
        if text.is_none() || ours.is_none() || theirs.is_none() { return json!({"path":path,"state":if text.is_none() { "removed" } else { "kept" },"note":"","lost_ours":[],"lost_theirs":[],"doubled":[]}) }
        let (text, base, ours, theirs) = (text.unwrap_or_default(), base.unwrap_or_default(), ours.unwrap_or_default(), theirs.unwrap_or_default());
        let short = |v: Vec<String>| v.into_iter().take(20).map(|l| redact::redact(&files::clip(&l, 200))).collect::<Vec<_>>();
        let (mut a, mut b) = (lost(&base, &ours, &text), lost(&base, &theirs, &text));
        within::found_again(path, &base, &text, &mut a, &mut b);
        let (a, b, d) = (short(a), short(b), doubled(path, &ours, &theirs, &text));
        json!({"path":path,"state":if a.is_empty() && b.is_empty() && d.is_empty() { "whole" } else { "doubt" },"note":"","lost_ours":a,"lost_theirs":b,"doubled":d})
    });
    let content: String = m.both.iter().map(|p| format!("{p} {}\n", files::read_bytes(root, p).map(|b| files::sha(&b)).unwrap_or_default())).collect();
    Ok(json!({"files":out,"seal":files::sha(format!("{}\n{}\n{content}", m.head, m.other).as_bytes())}))
}

impl Assistant {
    pub(super) fn merge_state(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        if !root.join(".git").exists() { return Ok(json!({"git":false})) }
        let branch = git(&root, &["branch", "--show-current"]).unwrap_or_default();
        let branches: Vec<String> = listed(&git(&root, &["for-each-ref", "--format=%(refname:short)", "refs/heads"]).unwrap_or_default()).into_iter().filter(|b| *b != branch).collect();
        let last = work::data(&*self.inner.db()?, project, "merge")?;
        Ok(match current(&root)? {
            None => json!({"git":true,"branch":branch,"branches":branches,"merging":null,"last":last}),
            Some(m) => { let mut seen = look(&root, &m)?; seen["open"] = m.open.len().into(); seen["other"] = m.other[..10].into(); json!({"git":true,"branch":branch,"branches":branches,"merging":seen,"last":last}) }
        })
    }
    /// Starts a merge in the project folder without committing anything.
    pub(super) fn start_merge(&self, project: &str, branch: &str) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        if current(&root)?.is_some() { return Err("MERGE_RUNNING") }
        git(&root, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")]).map_err(|_| "NOT_FOUND")?;
        if !git(&root, &["status", "--porcelain", "--untracked-files=no"])?.is_empty() { return Err("MERGE_UNCOMMITTED") }
        // It ends with an error when there are conflicts, which is expected.
        let _ = files::git(&root, &["merge", "--no-commit", "--no-ff", "--no-edit", &format!("refs/heads/{branch}")], false, &|| (self.inner.fence)().is_err())?;
        if current(&root)?.is_none() { return Err("MERGE_NOTHING") }
        self.merge_state(project)
    }
    /// Prepares every file where both changes can stay, as one approval.
    pub(super) fn solve_merge(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let m = current(&root)?.ok_or("MERGE_NONE")?;
        let (mut changes, mut count) = (Vec::new(), 0);
        for (path, solved) in m.open.iter().zip(each(&m.open, |p| conflicts::solve(&root, p, &|| false))) { if let Ok(Outcome::Solved { after, count: n, .. }) = solved { count += n; changes.push((path.clone(), Some(after))) } }
        if changes.is_empty() { return Err("MERGE_NOTHING_SOLVABLE") }
        let id = proposals::propose(&self.inner, project, "merge", "Solve merge conflicts", &json!([{"fact":"merge_both","value":count.to_string()}]), changes)?;
        Ok(json!({"id":id}))
    }
    pub(super) fn abandon_merge(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        current(&root)?.ok_or("MERGE_NONE")?;
        git(&root, &["merge", "--abort"])?;
        self.merge_state(project)
    }
    /// Commits the merge the owner looked at. `seal` is what they saw,
    /// `accept_doubts` that they accept named lines being gone.
    pub(super) fn finish_merge(&self, project: &str, seal: &str, accept_doubts: bool, report: &str) -> R<Value> {
        (self.inner.fence)()?;
        let root = self.project_root(project)?;
        let m = current(&root)?.ok_or("MERGE_NONE")?;
        let seen = look(&root, &m)?;
        if seen["seal"] != seal { return Err("MERGE_CHANGED") }
        let is = |s: &[&str]| seen["files"].as_array().into_iter().flatten().any(|f| s.contains(&f["state"].as_str().unwrap_or("")));
        if is(&["solvable", "choose"]) { return Err("MERGE_OPEN") }
        if is(&["doubt"]) && !accept_doubts { return Err("MERGE_DOUBT") }
        let mut tests = Value::Null;
        if !report.trim().is_empty() {
            let newest = m.both.iter().filter_map(|p| std::fs::metadata(root.join(p)).and_then(|x| x.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).max().unwrap_or(0);
            let (passed, failed) = delivery::tested(&root, report.trim(), newest)?;
            if !failed.is_empty() || passed == 0 { return Err("MERGE_TESTS_FAILED") }
            tests = json!({"report":report.trim(),"passed":passed});
        }
        for path in &m.both { git(&root, &["add", "--all", "--", &format!(":(top,literal){path}")])?; }
        git(&root, &self.inner.author(&root)?.iter().map(String::as_str).chain(["commit", "--quiet", "--no-edit", "--no-verify"]).collect::<Vec<_>>())?;
        let made = git(&root, &["rev-parse", "HEAD", "HEAD^1", "HEAD^2"])?;
        let made = listed(&made);
        if made.get(1) != Some(&m.head) || made.get(2) != Some(&m.other) { return Err("MERGE_GIT_FAILED") }
        // Read again from the commit itself.
        let whole = m.both.iter().all(|p| version(&root, "HEAD", p).is_none_or(|t| !t.lines().any(|l| l.starts_with("<<<<<<< "))));
        if !whole { return Err("MERGE_GIT_FAILED") }
        work::put(&*self.inner.db()?, project, "merge", &json!({"commit":made[0],"files":m.both.len(),"doubts":is(&["doubt"]),"tests":tests,"ms":store::now_ms()}))?;
        self.merge_state(project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn a_merge_keeps_both_sides_escalates_the_rest_and_is_verified_before_the_commit() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let write = |p: &str, t: &str| std::fs::write(root.join(p), t).unwrap();
        let g = |args: &[&str]| { let o = std::process::Command::new("git").current_dir(&root).args(args).output().unwrap(); assert!(o.status.success(), "{args:?} {}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).trim().to_owned() };
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        g(&["init", "-q", "-b", "work"]); g(&["config", "user.name", "t"]); g(&["config", "user.email", "t@example.invalid"]);
        write("list.js", "export const a = 1;\n"); write("tax.js", "export const tax = 0.1;\n"); write("one.js", "import { a, b } from './x.js';\nexport const set = { size: 1, name: 'n' };\n");
        g(&["add", "-A"]); g(&["commit", "-qm", "base"]);
        g(&["checkout", "-qb", "other"]);
        write("list.js", "export const a = 1;\nexport const theirs = 3;\n"); write("tax.js", "export const tax = 0.3;\n"); write("one.js", "import { a, b, d } from './x.js';\nexport const set = { size: 1, name: 'm' };\n"); g(&["commit", "-qam", "theirs"]);
        g(&["checkout", "-q", "work"]);
        write("list.js", "export const a = 1;\nexport const ours = 2;\n"); write("tax.js", "export const tax = 0.2;\n"); write("one.js", "import { a, b, c } from './x.js';\nexport const set = { size: 2, name: 'n' };\n"); g(&["commit", "-qam", "ours"]);
        let before = g(&["rev-parse", "HEAD"]);
        write("tax.js", "dirty\n");
        assert_eq!(ask(json!({"do":"start_merge","project_id":b.project,"branch":"other"})), Err("MERGE_UNCOMMITTED"));
        g(&["checkout", "-q", "tax.js"]);
        let s = ask(json!({"do":"start_merge","project_id":b.project,"branch":"other"})).unwrap();
        let state = |s: &Value, p: &str| s["merging"]["files"].as_array().unwrap().iter().find(|f| f["path"] == p).unwrap()["state"].as_str().unwrap().to_owned();
        assert_eq!((state(&s, "list.js").as_str(), state(&s, "tax.js").as_str(), state(&s, "one.js").as_str()), ("solvable", "choose", "solvable"));
        let id = ask(json!({"do":"solve_merge","project_id":b.project})).unwrap()["id"].clone();
        ask(json!({"do":"decide_proposal","id":id,"approve":true})).unwrap();
        let look = || ask(json!({"do":"merge","project_id":b.project})).unwrap();
        let s = look();
        assert_eq!((state(&s, "list.js"), state(&s, "one.js")), ("whole".into(), "whole".into()));
        // Git for Windows writes its own line endings, and they are kept.
        assert_eq!(std::fs::read_to_string(root.join("one.js")).unwrap().replace("\r\n", "\n"), "import { a, b, c, d } from './x.js';\nexport const set = { size: 2, name: 'm' };\n");
        let finish = |doubts: bool, report: &str| { let seal = look()["merging"]["seal"].clone(); ask(json!({"do":"finish_merge","project_id":b.project,"seal":seal,"accept_doubts":doubts,"report":report})) };
        assert_eq!(finish(true, ""), Err("MERGE_OPEN"));
        // The owner takes our tax rate: their line is named as gone, never silently dropped.
        write("tax.js", "export const tax = 0.2;\n");
        assert_eq!(look()["merging"]["files"].as_array().unwrap().iter().find(|f| f["path"] == "tax.js").unwrap()["lost_theirs"], json!(["export const tax = 0.3;"]));
        assert_eq!(ask(json!({"do":"finish_merge","project_id":b.project,"seal":s["merging"]["seal"],"accept_doubts":true,"report":""})), Err("MERGE_CHANGED"));
        assert_eq!(finish(false, ""), Err("MERGE_DOUBT"));
        std::thread::sleep(std::time::Duration::from_millis(20));
        write("r.xml", "<testsuite><testcase name=\"x\"><failure/></testcase></testsuite>");
        assert_eq!(finish(true, "r.xml"), Err("MERGE_TESTS_FAILED"));
        write("r.xml", "<testsuite><testcase name=\"x\"/></testsuite>");
        assert_eq!(g(&["rev-parse", "HEAD"]), before);
        let done = finish(true, "r.xml").unwrap();
        assert_eq!((done["merging"].clone(), done["last"]["tests"]["passed"].clone()), (Value::Null, json!(1)));
        assert_eq!(g(&["rev-parse", "HEAD^1"]), before);
        let text = g(&["show", "HEAD:list.js"]);
        assert!(text.contains("ours = 2") && text.contains("theirs = 3"));
    }
    #[test]
    fn every_file_of_a_very_large_merge_is_looked_at() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let g = |args: &[&str]| { let o = std::process::Command::new("git").current_dir(&root).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).output().unwrap(); assert!(o.status.success(), "{args:?}"); };
        let all = |t: &str, n: usize| for i in 0..n { std::fs::write(root.join(format!("f{i:03}.txt")), t).unwrap() };
        all("1\n", 203);
        g(&["init", "-q", "-b", "work"]); g(&["add", "-A"]); g(&["commit", "-qm", "x"]); g(&["checkout", "-qb", "o"]);
        all("2\n", 203); g(&["commit", "-qam", "y"]); g(&["checkout", "-q", "work"]);
        all("3\n", 203); g(&["commit", "-qam", "z"]);
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        ask(json!({"do":"start_merge","project_id":b.project,"branch":"o"})).unwrap();
        all("3\n", 202);
        let s = ask(json!({"do":"merge","project_id":b.project})).unwrap();
        assert_eq!(s["merging"]["files"].as_array().unwrap().len(), 203);
        assert_eq!(ask(json!({"do":"finish_merge","project_id":b.project,"seal":s["merging"]["seal"],"accept_doubts":true,"report":""})), Err("MERGE_OPEN"), "one conflict is left in the last file");
    }
    #[test]
    fn a_merge_can_be_given_up_without_a_trace() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let g = |args: &[&str]| { let o = std::process::Command::new("git").current_dir(&root).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).output().unwrap(); assert!(o.status.success(), "{args:?}"); String::from_utf8_lossy(&o.stdout).trim().to_owned() };
        std::fs::write(root.join("a"), "1\n").unwrap();
        g(&["init", "-q", "-b", "work"]); g(&["add", "-A"]); g(&["commit", "-qm", "x"]); g(&["checkout", "-qb", "o"]);
        std::fs::write(root.join("a"), "2\n").unwrap(); g(&["commit", "-qam", "y"]); g(&["checkout", "-q", "work"]);
        std::fs::write(root.join("a"), "3\n").unwrap(); g(&["commit", "-qam", "z"]);
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        ask(json!({"do":"start_merge","project_id":b.project,"branch":"o"})).unwrap();
        assert_eq!(ask(json!({"do":"start_merge","project_id":b.project,"branch":"o"})), Err("MERGE_RUNNING"));
        assert_eq!(ask(json!({"do":"abandon_merge","project_id":b.project})).unwrap()["merging"], Value::Null);
        assert_eq!((std::fs::read_to_string(root.join("a")).unwrap().as_str(), g(&["status", "--porcelain"]).as_str()), (if cfg!(windows) { "3\r\n" } else { "3\n" }, ""));
        assert_eq!(lost("a\n", "a\nb\nb\n", "a\nb\n"), ["b"]);
        assert_eq!(doubled("x.js", "function load() {}\n", "function load() {}\n", "function load() {}\nfunction load() {}\n"), ["load"]);
    }
}
