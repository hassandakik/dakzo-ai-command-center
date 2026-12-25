//! Standing permissions for small, repeated work in one project: certain files,
//! few lines, a number of times, until a day. They cover edits and local
//! commits only, never a push, a message, a deployment or a sensitive file,
//! and nothing at all once a chat has read text from outside.
use super::{broker, files, redact::redact, review, store::{self, R}, work, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};

pub(super) const END: &str = "UPDATE records SET state='revoked' WHERE kind='standing' AND state='active'";
/// Files that decide what runs, or what may be done, always need the owner.
fn sensitive(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    let name = low.rsplit('/').next().unwrap_or("");
    low.split('/').any(|p| p.starts_with('.') && !super::fixer::leftover(p) || matches!(p, "node_modules" | "target" | "dist" | "scripts" | "bin")) || ["package.json", "cargo.toml", "pyproject.toml", "setup.py", "build.rs", "makefile", "dockerfile", "jenkinsfile", "agents.md", "claude.md"].contains(&name)
        || name.contains("lock") || name.contains(".config.") || [".sh", ".bat", ".cmd", ".ps1", ".yml", ".yaml", ".toml", ".sql"].iter().any(|e| name.ends_with(e)) || review::level(&[path.into()], "") == "critical"
}
/// `docs/` is a folder with all below it, `src/*.md` one level, anything else one file.
fn matches(pattern: &str, path: &str) -> bool {
    if pattern.ends_with('/') { return path.starts_with(pattern) }
    let Some((before, after)) = pattern.split_once('*') else { return pattern == path };
    path.len() >= before.len() + after.len() && path.starts_with(before) && path.ends_with(after) && !path[before.len()..path.len() - after.len()].contains('/')
}
fn narrow(pattern: &str) -> bool {
    let p = pattern.trim_end_matches('/');
    !p.is_empty() && p.len() < 200 && pattern.matches('*').count() <= 1 && !pattern.starts_with(['/', '*', '.']) && !pattern.contains("..") && !pattern.contains(['\\', ':', '?', '[', '{']) && (pattern.contains('*') || pattern.ends_with('/') || !sensitive(pattern))
}
fn lines(diff: &str) -> i64 { diff.lines().filter(|l| (l.starts_with('+') || l.starts_with('-')) && !l.starts_with("+++") && !l.starts_with("---")).count() as i64 }

/// Uses one permission if it covers exactly this. The count goes up first, so
/// two tasks can never share the last use.
pub(super) fn cover(inner: &Inner, project: &str, conversation: Option<&str>, what: &str, paths: &[String], diff: &str, branch: Option<&str>) -> R<Option<String>> {
    (inner.fence)()?;
    let db = inner.db()?;
    if paths.is_empty() || what != "package" && paths.iter().any(|p| sensitive(p)) || redact(diff) != diff { return Ok(None) }
    if let Some(c) = conversation { if broker::tainted(&db, c)? { return Ok(None) } }
    for g in store::rows(&db, "SELECT id,data FROM records WHERE kind='standing' AND state='active' AND project_id=?1 ORDER BY created_ms", &[&project])? {
        let d: Value = g["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        let all: Vec<&str> = d["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if d["what"] != what || lines(diff) > d["most_lines"].as_i64().unwrap_or(0) || !paths.iter().all(|p| all.iter().any(|a| matches(a, p))) || what == "commit" && (branch.is_none() || d["branch"].as_str() != branch) { continue }
        let id = g["id"].as_str().unwrap_or("").to_owned();
        let taken = store::exec(&db, "UPDATE records SET data=json_set(data,'$.used',json_extract(data,'$.used')+1),updated_ms=?2 WHERE id=?1 AND state='active' AND json_extract(data,'$.used')<json_extract(data,'$.uses') AND json_extract(data,'$.until_ms')>?2", &[&id, &store::now_ms()])?;
        if taken == 1 { return Ok(Some(id)) }
    }
    Ok(None)
}
/// The question a task is about to ask, answered by a standing permission.
pub(super) fn answers(inner: &Inner, conversation: &str, kind: &str, detail: &Value) -> R<Option<String>> {
    if !["edit", "commit"].contains(&kind) { return Ok(None) }
    // A commit that reaches into other repositories is always asked for.
    if detail["submodules"].is_string() { return Ok(None) }
    let project = store::rows(&*inner.db()?, "SELECT project_id FROM conversations WHERE id=?1", &[&conversation])?.pop().and_then(|r| r["project_id"].as_str().map(str::to_owned));
    let Some(project) = project else { return Ok(None) };
    let paths: Vec<String> = if kind == "edit" { detail["path"].as_str().map(|p| p.replace('\\', "/")).into_iter().collect() } else { detail["files"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect() };
    let review = &detail["review"];
    if kind == "commit" && (review["checks"].as_array().is_some_and(|c| !c.is_empty()) || !super::gate::passed(review["level"].as_str().unwrap_or("critical"), review)) { return Ok(None) }
    // A branch that would only be made now is not the one that was named.
    let branch = detail["branch"].as_str().filter(|b| detail["from"] == *b);
    cover(inner, &project, Some(conversation), kind, &paths, detail["diff"].as_str().unwrap_or(""), branch)
}
fn list(db: &Connection, project: Option<&str>) -> R<Value> {
    let mut all = store::rows(db, "SELECT r.id,r.project_id,p.name AS project,r.state,r.data,r.created_ms FROM records r JOIN projects p ON p.id=r.project_id WHERE r.kind='standing' AND (?1 IS NULL OR r.project_id=?1) ORDER BY r.state<>'active',r.created_ms DESC,r.rowid DESC LIMIT 50", &[&project])?;
    for g in &mut all {
        work::unpack(g, "data");
        let (d, now) = (&g["data"], store::now_ms());
        let state = if g["state"] != "active" { "revoked" } else if d["until_ms"].as_i64() <= Some(now) { "expired" } else if d["used"].as_i64() >= d["uses"].as_i64() { "used_up" } else { "active" };
        g["state"] = state.into();
    }
    Ok(all.into())
}
impl Assistant {
    pub(super) fn standing(&self, project: Option<&str>) -> R<Value> { list(&*self.inner.db()?, project) }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn grant_standing(&self, project: &str, what: &str, paths: &[String], branch: &str, most_lines: i64, uses: i64, days: i64) -> R<Value> {
        (self.inner.fence)()?;
        self.project_root(project)?;
        let paths: Vec<String> = paths.iter().map(|p| p.trim().replace('\\', "/")).filter(|p| !p.is_empty()).collect();
        if paths.is_empty() || paths.len() > 10 || !paths.iter().all(|p| if what == "package" { super::packages::named(p) } else { narrow(p) }) { return Err("STANDING_TOO_WIDE") }
        if !(1..=100).contains(&most_lines) || !(1..=20).contains(&uses) || !(1..=14).contains(&days) { return Err("STANDING_LIMITS") }
        super::policy::advance(&*self.inner.db()?, "standing", uses, days)?;
        let branch = branch.trim();
        match what { "edit" | "package" if branch.is_empty() => {} "commit" if !branch.is_empty() && branch.len() < 200 && !super::engine::protected(branch) => {} "commit" => return Err("STANDING_BRANCH"), _ => return Err("STANDING_TOO_WIDE") }
        let now = store::now_ms();
        let data = json!({"what":what,"paths":paths,"branch":branch,"most_lines":most_lines,"uses":uses,"used":0,"until_ms":now + days * 86_400_000});
        let id = store::id();
        store::exec(&*self.inner.db()?, "INSERT INTO records VALUES(?1,?2,NULL,'standing',?3,'active',?4,?5,?5)", &[&id, &project, &files::clip(&paths.join(", "), 200), &data.to_string(), &now])?;
        Ok(json!({"id":id}))
    }
    pub(super) fn revoke_standing(&self, id: &str) -> R<Value> {
        store::one(&*self.inner.db()?, "UPDATE records SET state='revoked',updated_ms=?2 WHERE id=?1 AND kind='standing' AND state='active'", &[&id, &store::now_ms()])?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn only_narrow_places_and_harmless_files_can_be_named() {
        for p in ["docs/", "src/*.md", "README.md", "src/text/*"] { assert!(narrow(p), "{p}") }
        for p in ["", "*", "*.js", "/", "../x/", ".github/", "src/**", "C:/x", "package.json", "deploy.sh", "src/auth.js", "/etc/"] { assert!(!narrow(p), "{p}") }
        assert!(matches("docs/", "docs/a/b.md") && matches("src/*.md", "src/a.md") && !matches("src/*.md", "src/a/b.md") && !matches("docs/", "docsx/a") && !matches("README.md", "docs/README.md"));
        for p in ["docs/.env", "docs/ci.yml", "docs/login.js", "docs/package-lock.json", "docs/scripts/a.js"] { assert!(sensitive(p), "{p}") }
        assert!(!sensitive("docs/guide.md"));
    }
    #[test]
    fn a_permission_ends_by_number_time_withdrawal_stop_and_restore() {
        let b = Bench::new();
        let give = |uses: i64| b.a.grant_standing(&b.project, "edit", &["docs/".into()], "", 5, uses, 1).unwrap()["id"].as_str().unwrap().to_owned();
        let may = |path: &str, diff: &str| cover(&b.a.inner, &b.project, None, "edit", &[path.into()], diff, None);
        assert_eq!(may("docs/a.md", "+x"), Ok(None));
        let id = give(2);
        // What it does not cover costs nothing.
        for (p, d) in [("src/a.md", "+x"), ("docs/a.md", "+1\n+2\n+3\n+4\n-5\n+6"), ("docs/deploy.sh", "+x"), ("docs/a.md", "+password=hunter2-very-secret")] { assert_eq!(may(p, d), Ok(None), "{p} {d}") }
        assert_eq!(cover(&b.a.inner, &b.project, None, "commit", &["docs/a.md".into()], "+x", Some("dev")), Ok(None));
        assert_eq!(cover(&b.a.inner, "other", None, "edit", &["docs/a.md".into()], "+x", None), Ok(None));
        assert_eq!((may("docs/a.md", "+x"), may("docs/a.md", "+x"), may("docs/a.md", "+x")), (Ok(Some(id.clone())), Ok(Some(id)), Ok(None)));
        for undo in ["UPDATE records SET data=json_set(data,'$.until_ms',1) WHERE kind='standing'", super::super::services::AFTER_RESTORE] {
            give(3);
            assert!(may("docs/a.md", "+x").unwrap().is_some());
            b.a.inner.db().unwrap().execute_batch(undo).unwrap();
            assert_eq!(may("docs/a.md", "+x"), Ok(None), "{undo}");
        }
        let id = give(3);
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(may("docs/a.md", "+x").is_err());
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        b.a.revoke_standing(&id).unwrap();
        assert_eq!(may("docs/a.md", "+x"), Ok(None));
        for (what, branch, lines, uses, days) in [("edit", "", 0, 1, 1), ("edit", "", 5, 21, 1), ("edit", "", 5, 1, 15), ("commit", "main", 5, 1, 1), ("commit", "", 5, 1, 1), ("push", "", 5, 1, 1)] { assert!(b.a.grant_standing(&b.project, what, &["docs/".into()], branch, lines, uses, days).is_err()) }
    }
}
