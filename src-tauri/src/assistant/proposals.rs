//! A change to several files that waits for the owner: exact old and new
//! contents, why, and what happens afterwards. Nothing is written before the
//! owner approves; originals are kept so the whole change can be undone. It
//! counts as checked only when a newer test report says so.
use super::{delivery, files, redact, rules, standards, store::{self, R}, work, Assistant, Inner};
use serde_json::{json, Value};
use std::path::Path;

pub(super) const LARGE: u64 = 16 << 20;
/// A file and its new text; `None` removes it.
pub(super) type Change = (String, Option<String>);

/// Keeps Windows line ends in a file that has nothing else.
fn same_ends(before: Option<&str>, after: String) -> String {
    let windows = before.is_some_and(|b| b.contains("\r\n") && !b.replace("\r\n", "").contains('\n'));
    if windows { after.replace("\r\n", "\n").replace('\n', "\r\n") } else { after }
}

/// Records a change for the owner. `why` is shown as facts, never as a claim.
pub(super) fn propose(inner: &Inner, project: &str, kind: &str, title: &str, why: &Value, changes: Vec<Change>) -> R<String> {
    let path: String = store::row(&*inner.db()?, "SELECT path FROM projects WHERE id=?1", &[&project])?["path"].as_str().unwrap_or("").into();
    let root = files::root(&path)?;
    let (protected, wanted) = { let db = inner.db()?; (rules::of(&db, project)?, standards::of(&db, project)?) };
    let mut all = Vec::new();
    let _shortcuts = super::aliases::of(&root);
    for (path, after) in changes {
        if !rules::covering(&root, &protected, &path)?.is_empty() { return Err("RULE_PROTECTED") }
        let before = if files::resolve(&root, &path)?.exists() { Some(String::from_utf8(files::read_upto(&root, &path, LARGE)?).map_err(|_| "NOT_TEXT")?) } else { None };
        let after = after.map(|a| same_ends(before.as_deref(), a));
        if before == after { continue }
        if let Some(text) = &after {
            if text.len() as u64 > LARGE { return Err("FILE_TOO_LARGE") }
            if !standards::added(&wanted, &path, before.as_deref(), text).is_empty() { return Err("STANDARD_BROKEN") }
            if redact::redact(text) != *text && before.as_deref().is_none_or(|b| redact::redact(b) == b) { return Err("PROPOSAL_HAS_SECRET") }
        }
        let diff = redact::redact(&files::diff(before.as_deref().unwrap_or(""), after.as_deref().unwrap_or("")));
        all.push(json!({"path":path,"before":before.as_ref().map(|b| files::sha(b.as_bytes())),"after":after.as_ref().map(|a| files::sha(a.as_bytes())),"text":after,"diff":files::clip(&diff, 60_000)}));
    }
    if all.is_empty() { return Err("PROPOSAL_EMPTY") }
    if all.len() > 200 { return Err("PROPOSAL_TOO_LARGE") }
    let (db, now, id) = (inner.db()?, store::now_ms(), store::id());
    // Only the newest version of the same idea can be approved.
    store::exec(&db, "UPDATE records SET state='replaced',updated_ms=?4 WHERE project_id=?1 AND kind='proposal' AND name=?2 AND state='open' AND json_extract(data,'$.kind')=?3", &[&project, &title, &kind, &now])?;
    store::exec(&db, "INSERT INTO records VALUES(?1,?2,NULL,'proposal',?3,'open',?4,?5,?5)", &[&id, &project, &title, &json!({"kind":kind,"why":why,"level":super::gate::risk(&all),"changes":all}).to_string(), &now])?;
    drop(db);
    (inner.emit)(json!({"type":"changed","conversation_id":null}));
    Ok(id)
}
fn load(inner: &Inner, id: &str) -> R<(String, String, Value, std::path::PathBuf)> {
    let row = store::rows(&*inner.db()?, "SELECT r.state,r.data,r.project_id,p.path FROM records r JOIN projects p ON p.id=r.project_id WHERE r.id=?1 AND r.kind='proposal'", &[&id])?.pop().ok_or("NOT_FOUND")?;
    let get = |k: &str| row[k].as_str().unwrap_or("").to_owned();
    Ok((get("state"), get("project_id"), serde_json::from_str(&get("data")).map_err(|_| "ASSISTANT_STORE_DAMAGED")?, files::root(&get("path"))?))
}
fn state(inner: &Inner, id: &str, from: &str, to: &str, data: &Value) -> R<()> {
    store::one(&*inner.db()?, "UPDATE records SET state=?3,data=?4,updated_ms=?5 WHERE id=?1 AND state=?2", &[&id, &from, &to, &data.to_string(), &store::now_ms()]).map_err(|_| "PROPOSAL_DECIDED")
}
fn now(root: &Path, path: &str) -> R<Option<String>> { if files::resolve(root, path)?.exists() { Ok(Some(files::sha(&files::read_upto(root, path, LARGE)?))) } else { Ok(None) } }
/// Whether another change came first, so that this one can no longer be made.
pub(super) fn stale(root: &Path, data: &Value) -> bool { data["changes"].as_array().into_iter().flatten().any(|c| now(root, c["path"].as_str().unwrap_or("")).is_ok_and(|n| n.as_deref() != c["before"].as_str())) }
/// Puts one file into a wanted state, only if it is exactly as expected.
fn set(root: &Path, path: &str, expected: Option<&str>, to: Option<&[u8]>) -> R<()> {
    match to {
        Some(bytes) => files::write_checked(root, path, expected, bytes),
        None => { if now(root, path)?.as_deref() != expected { return Err("FILE_CHANGED_SINCE_APPROVAL") } std::fs::remove_file(files::resolve(root, path)?).map_err(|_| "FILE_WRITE_FAILED") }
    }
}
/// Writes the whole change or none of it.
pub(super) fn apply(inner: &Inner, id: &str, allowed_by: &str) -> R<()> {
    (inner.fence)()?;
    let (was, project, mut data, root) = load(inner, id)?;
    if was != "open" { return Err("PROPOSAL_DECIDED") }
    let changes = data["changes"].as_array().cloned().ok_or("ASSISTANT_STORE_DAMAGED")?;
    let protected = rules::of(&*inner.db()?, &project)?;
    let dir = inner.dir.join("backups");
    std::fs::create_dir_all(&dir).map_err(|_| "BACKUP_FAILED")?;
    let mut old = Vec::new();
    for (n, c) in changes.iter().enumerate() {
        let path = c["path"].as_str().unwrap_or("");
        if !rules::covering(&root, &protected, path)?.is_empty() { return Err("RULE_PROTECTED") }
        if now(&root, path)?.as_deref() != c["before"].as_str() { return Err("FILE_CHANGED_SINCE_APPROVAL") }
        if c["text"].as_str().map(|t| files::sha(t.as_bytes())).as_deref() != c["after"].as_str() { return Err("ASSISTANT_STORE_DAMAGED") }
        let bytes = if c["before"].is_null() { None } else { Some(files::read_upto(&root, path, LARGE)?) };
        if let Some(b) = &bytes { super::vault::write(&dir.join(format!("{id}-{n}")), b).map_err(|_| "BACKUP_FAILED")? }
        old.push(bytes);
    }
    data["allowed_by"] = allowed_by.into();
    // The intent is on disk first, so an interrupted change can be undone.
    state(inner, id, "open", "applying", &data)?;
    for (n, c) in changes.iter().enumerate() {
        let path = c["path"].as_str().unwrap_or("");
        let done = (inner.fence)().and_then(|()| set(&root, path, c["before"].as_str(), c["text"].as_str().map(str::as_bytes)));
        if let Err(code) = done {
            for (c, old) in changes[..n].iter().zip(&old).rev() { let _ = set(&root, c["path"].as_str().unwrap_or(""), c["after"].as_str(), old.as_deref()); }
            let clean = changes.iter().all(|c| now(&root, c["path"].as_str().unwrap_or("")).ok().flatten().as_deref() == c["before"].as_str());
            data["error"] = code.into();
            state(inner, id, "applying", if clean { "failed" } else { "applying" }, &data)?;
            return Err(code);
        }
    }
    data["applied_ms"] = store::now_ms().into();
    state(inner, id, "applying", "applied", &data)
}

impl Assistant {
    pub(super) fn proposals(&self, project: &str) -> R<Value> {
        let mut all = store::rows(&*self.inner.db()?, "SELECT id,name,state,data,created_ms,updated_ms FROM records WHERE project_id=?1 AND kind='proposal' AND state<>'replaced' ORDER BY state<>'open',updated_ms DESC,rowid DESC LIMIT 30", &[&project])?;
        let root = self.project_root(project).ok();
        for p in &mut all { work::unpack(p, "data"); if p["state"] == "open" { p["stale"] = root.as_deref().is_some_and(|r| stale(r, &p["data"])).into() } for c in p["data"]["changes"].as_array_mut().into_iter().flatten() { if let Some(o) = c.as_object_mut() { o.remove("text"); } } }
        Ok(all.into())
    }
    pub(super) fn decide_proposal(&self, id: &str, approve: bool, without_review: bool) -> R<Value> {
        if approve {
            let (was, _, mut data, _) = load(&self.inner, id)?;
            let (level, review) = (data["level"].as_str().unwrap_or("").to_owned(), data["review"].clone());
            if was == "open" && !super::gate::open(&*self.inner.db()?, id, &level, &review)? {
                if !without_review { return Err("PROPOSAL_NEEDS_REVIEW") }
                // The owner's decision to go on without it stays on record.
                data["without_review"] = store::now_ms().into();
                state(&self.inner, id, "open", "open", &data)?;
            }
        }
        if approve { apply(&self.inner, id, "owner")? } else { let (_, _, data, _) = load(&self.inner, id)?; state(&self.inner, id, "open", "rejected", &data)? }
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(Value::Null)
    }
    /// Puts every original back, if nothing was changed since.
    pub(super) fn undo_proposal(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let (was, _, data, root) = load(&self.inner, id)?;
        if !["applied", "applying", "verified"].contains(&was.as_str()) { return Err("PROPOSAL_DECIDED") }
        let changes = data["changes"].as_array().cloned().unwrap_or_default();
        let mut back = Vec::new();
        for (n, c) in changes.iter().enumerate() {
            let path = c["path"].as_str().unwrap_or("");
            let at = now(&root, path)?;
            // After an interruption some files may still be untouched.
            if was == "applying" && at.as_deref() == c["before"].as_str() { continue }
            if at.as_deref() != c["after"].as_str() { return Err("FILE_CHANGED_SINCE_EDIT") }
            let old = match c["before"].as_str() { None => None, Some(sha) => Some(super::vault::read(&self.inner.dir.join("backups").join(format!("{id}-{n}"))).ok().filter(|b| files::sha(b) == sha).ok_or("BACKUP_UNAVAILABLE")?) };
            back.push((path.to_owned(), at, old));
        }
        for (path, at, old) in back { set(&root, &path, at.as_deref(), old.as_deref())? }
        state(&self.inner, id, &was, "undone", &data)?;
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(Value::Null)
    }
    /// Reads a test report written after the change. Only that can call it checked.
    pub(super) fn check_proposal(&self, id: &str, report: &str) -> R<Value> {
        let (was, _, mut data, root) = load(&self.inner, id)?;
        if !["applied", "verified"].contains(&was.as_str()) { return Err("PROPOSAL_DECIDED") }
        let report = report.trim().replace('\\', "/");
        let since = data["applied_ms"].as_i64().unwrap_or(i64::MAX);
        let (passed, mut failed) = delivery::tested(&root, &report, since)?;
        // What has to pass now: the same tests as before, or the new ones.
        for t in data["about"]["before"].as_array().or(data["about"]["cases"].as_array()).into_iter().flatten().filter_map(Value::as_str) { if delivery::outcome(&root, &report, since, t)?.is_none() { failed.push(format!("? {t}")) } }
        data["tests"] = json!({"report":report,"passed":passed,"failed":failed.len(),"names":failed.iter().take(20).collect::<Vec<_>>(),"ms":store::now_ms()});
        state(&self.inner, id, &was, if failed.is_empty() && passed > 0 { "verified" } else { "applied" }, &data)?;
        Ok(data["tests"].clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn a_file_with_windows_line_ends_keeps_them() {
        let b = Bench::new();
        let at = b.dir.join("project/a.txt");
        for (before, wanted) in [("one\r\ntwo\r\n", "one\r\nTWO\r\nthree\r\n"), ("one\ntwo\r\n", "one\nTWO\r\nthree\n"), ("one\ntwo\n", "one\nTWO\r\nthree\n")] {
            std::fs::write(&at, before).unwrap();
            let id = propose(&b.a.inner, &b.project, "docs", "Try", &json!([]), vec![("a.txt".into(), Some("one\nTWO\r\nthree\n".into()))]).unwrap();
            b.call(json!({"op":"work","request":{"do":"decide_proposal","id":id,"approve":true}})).unwrap();
            assert_eq!(std::fs::read_to_string(&at).unwrap(), wanted);
        }
    }
    #[test]
    fn a_change_is_written_whole_after_approval_checked_by_a_newer_report_and_undone() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let at = |p: &str| std::fs::read_to_string(root.join(p)).ok();
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        std::fs::write(root.join("b.txt"), "two\n").unwrap();
        std::fs::write(root.join("report.xml"), "<testsuite><testcase name=\"x\"/></testsuite>").unwrap();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let make = || propose(&b.a.inner, &b.project, "docs", "Try", &json!([]), vec![("a.txt".into(), Some("ONE\n".into())), ("b.txt".into(), None), ("new/c.txt".into(), Some("three\n".into()))]).unwrap();
        let first = make();
        let id = make();
        let decide = |id: &str, yes: bool| ask(json!({"do":"decide_proposal","id":id,"approve":yes}));
        assert_eq!(decide(&first, true), Err("PROPOSAL_DECIDED"));
        assert_eq!(at("a.txt").as_deref(), Some("one\n"));
        // A file that changed meanwhile keeps the whole change back.
        std::fs::write(root.join("b.txt"), "other\n").unwrap();
        assert_eq!(decide(&id, true), Err("FILE_CHANGED_SINCE_APPROVAL"));
        assert_eq!((at("a.txt").as_deref(), at("new/c.txt")), (Some("one\n"), None));
        std::fs::write(root.join("b.txt"), "two\n").unwrap();
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(decide(&id, true).is_err() && at("b.txt").is_some());
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        decide(&id, true).unwrap();
        assert_eq!((at("a.txt").as_deref(), at("b.txt"), at("new/c.txt").as_deref()), (Some("ONE\n"), None, Some("three\n")));
        let check = || ask(json!({"do":"check_proposal","id":id,"report":"report.xml"}));
        assert_eq!(check(), Err("PROPOSAL_REPORT_OLD"));
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(root.join("report.xml"), "<testsuite><testcase name=\"x\"><failure/></testcase></testsuite>").unwrap();
        assert_eq!(check().unwrap()["failed"], 1);
        let state = || ask(json!({"do":"proposals","project_id":b.project})).unwrap()[0]["state"].clone();
        assert_eq!(state(), "applied");
        std::fs::write(root.join("report.xml"), "<testsuite><testcase name=\"x\"/></testsuite>").unwrap();
        check().unwrap();
        assert_eq!(state(), "verified");
        ask(json!({"do":"undo_proposal","id":id})).unwrap();
        assert_eq!((at("a.txt").as_deref(), at("b.txt").as_deref(), at("new/c.txt")), (Some("one\n"), Some("two\n"), None));
        assert_eq!(ask(json!({"do":"undo_proposal","id":id})), Err("PROPOSAL_DECIDED"));
    }
    #[test]
    fn protected_files_standards_and_secrets_stop_a_proposal() {
        let b = Bench::new();
        std::fs::write(b.dir.join("project/keep.txt"), "x\n").unwrap();
        b.call(json!({"op":"save_rules","id":b.project,"rules":[{"path":"keep.txt","text":"Never touch"}]})).unwrap();
        b.call(json!({"op":"work","request":{"do":"save_standards","project_id":b.project,"rules":[{"kind":"forbidden","files":"**","value":"TODO"}]}})).unwrap();
        let make = |p: &str, t: &str| propose(&b.a.inner, &b.project, "docs", "Try", &json!([]), vec![(p.into(), Some(t.into()))]).err();
        assert_eq!(make("keep.txt", "y\n"), Some("RULE_PROTECTED"));
        assert_eq!(make("a.txt", "TODO\n"), Some("STANDARD_BROKEN"));
        assert_eq!(make("a.txt", "token ghp_abcdefghijklmnopqrstuvwxyz0123456789\n"), Some("PROPOSAL_HAS_SECRET"));
        assert_eq!(make("../a.txt", "x\n").is_some(), true);
        assert_eq!(make("keep.txt", "x\n"), Some("RULE_PROTECTED"));
        assert_eq!(make("fine.txt", "x\n"), None);
    }
}
