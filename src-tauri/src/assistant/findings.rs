//! Problems with a number, from the first note to a closed case: severity,
//! evidence, the requirements they touch, disputes, the repair and a check by
//! someone else. A repair counts only when a test carrying the number failed
//! before and passed after it, or the owner says in writing why there is no
//! test. Closing needs a second look that did not come from the repairing model.
use super::{criteria::{Criterion, Proof}, delivery, files, redact, store::{self, R}, structure, unused, web, work, Assistant};
use serde_json::{json, Value};

const LEVELS: [&str; 4] = ["critical", "high", "medium", "low"];
struct Case { project: String, state: String, name: String, chat: String, data: Value }
fn load(db: &rusqlite::Connection, id: &str) -> R<Case> {
    let mut r = store::rows(db, "SELECT project_id,conversation_id,state,name,data FROM records WHERE id=?1 AND kind='finding'", &[&id])?.pop().ok_or("NOT_FOUND")?;
    work::unpack(&mut r, "data");
    let get = |k: &str| r[k].as_str().unwrap_or("").to_owned();
    Ok(Case { project: get("project_id"), state: get("state"), name: get("name"), chat: get("conversation_id"), data: r["data"].clone() })
}
/// Every step is written down with its time; nothing is taken out again.
fn put(db: &rusqlite::Connection, id: &str, was: &str, to: &str, data: &mut Value, what: &str, note: &str) -> R<()> {
    let (now, line) = (store::now_ms(), json!({"ms":store::now_ms(),"what":what,"note":redact::redact(note)}));
    match data["history"].as_array_mut() { Some(h) => { h.push(line); if h.len() > 100 { h.remove(1); } } None => data["history"] = json!([line]) }
    store::one(db, "UPDATE records SET state=?3,data=?4,updated_ms=?5 WHERE id=?1 AND state=?2", &[&id, &was, &to, &data.to_string(), &now]).map_err(|_| "FINDING_MOVED_ON")
}
/// All cases that are not closed, worst first; for reports and pull requests.
pub(super) fn open(db: &rusqlite::Connection, project: &str) -> R<Vec<Value>> {
    let mut all = store::rows(db, "SELECT id,name,state,data FROM records WHERE project_id=?1 AND kind='finding' AND state NOT IN('closed','dismissed') ORDER BY created_ms", &[&project])?;
    for f in &mut all { work::unpack(f, "data") }
    all.sort_by_key(|f| LEVELS.iter().position(|l| f["data"]["severity"] == *l));
    Ok(all)
}
impl Assistant {
    pub(super) fn findings(&self, project: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let check = self.check_state(project)?;
        let db = self.inner.db()?;
        let here = |key: &Value| key.is_string() && check["findings"].as_array().into_iter().flatten().any(|f| f["key"] == *key);
        // What the project check sees again is not closed, whatever was said.
        for mut r in store::rows(&db, "SELECT id,data,updated_ms FROM records WHERE project_id=?1 AND kind='finding' AND state='closed'", &[&project])? {
            work::unpack(&mut r, "data");
            if here(&r["data"]["key"]) && check["checked_ms"].as_i64() > r["updated_ms"].as_i64() { let mut d = r["data"].take(); d["recheck"] = Value::Null; d["passed"] = Value::Null; put(&db, r["id"].as_str().unwrap_or(""), "closed", "open", &mut d, "came_back", "")? }
        }
        let mut all = store::rows(&db, "SELECT id,name,state,conversation_id,data,created_ms,updated_ms FROM records WHERE project_id=?1 AND kind='finding' ORDER BY state IN('closed','dismissed'),created_ms DESC,rowid DESC LIMIT 200", &[&project])?;
        let known: Vec<Value> = store::rows(&db, "SELECT json_extract(data,'$.key') AS key FROM records WHERE project_id=?1 AND kind='finding'", &[&project])?.into_iter().map(|r| r["key"].clone()).collect();
        let job = super::asking::job(&db, project, "finding")?;
        drop(db);
        let mut tests: Vec<String> = Vec::new();
        if all.iter().any(|f| f["state"] == "repairing") { files::each_text(&root, &|| false, &mut |p, t| { let ext = p.rsplit_once('.').map_or("", |(_, e)| e); if unused::tested(p) || ext == "rs" { tests.extend(structure::cases(t, ext)) } })?; }
        for f in &mut all {
            work::unpack(f, "data");
            let number = f["data"]["number"].as_str().unwrap_or("").to_owned();
            f["tests"] = tests.iter().filter(|t| carries(t, &number)).cloned().collect();
        }
        all.sort_by_key(|f| (matches!(f["state"].as_str(), Some("closed" | "dismissed")), LEVELS.iter().position(|l| f["data"]["severity"] == *l)));
        let from: Vec<Value> = check["findings"].as_array().into_iter().flatten().filter(|f| f["level"] != "low" && !known.contains(&f["key"]) && !check["ignored"].as_array().is_some_and(|i| i.contains(&f["key"]))).take(30).cloned().collect();
        Ok(json!({"findings":all,"from_check":from,"job":job}))
    }
    pub(super) fn save_finding(&self, project: &str, name: &str, severity: &str, detail: &str, steps: &str, requirements: &[String], key: Option<&str>) -> R<Value> {
        let (name, detail, steps) = (redact::redact(name.trim()), redact::redact(detail.trim()), redact::redact(steps.trim()));
        if name.is_empty() || name.len() > 300 || name.chars().any(char::is_control) || detail.len() > 8000 || steps.len() > 4000 || !LEVELS.contains(&severity) || requirements.len() > 20 { return Err("FINDING_REJECTED") }
        let mut source = Value::Null;
        if let Some(k) = key {
            source = self.check_state(project)?["findings"].as_array().into_iter().flatten().find(|f| f["key"] == k).cloned().ok_or("NOT_FOUND")?;
        }
        let db = self.inner.db()?;
        let known = delivery::register(&db, project)?;
        if requirements.iter().any(|r| !known.iter().any(|k| k["id"] == r.as_str())) { return Err("FINDING_UNKNOWN_REQUIREMENT") }
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        if key.is_some() && !store::rows(&t, "SELECT id FROM records WHERE project_id=?1 AND kind='finding' AND json_extract(data,'$.key')=?2", &[&project, &key])?.is_empty() { return Err("FINDING_EXISTS") }
        // Numbers are never given twice.
        let next = work::data(&t, project, "finding-number")?["next"].as_i64().unwrap_or(1);
        work::put(&t, project, "finding-number", &json!({"next":next + 1}))?;
        let (id, now) = (store::id(), store::now_ms());
        let mut data = json!({"number":format!("FIND-{next:03}"),"severity":severity,"detail":detail,"steps":steps,"requirements":requirements,"key":key,"evidence":[],"history":[{"ms":now,"what":"noted","note":""}]});
        if !source.is_null() { data["evidence"] = json!([{"ms":now,"text":format!("{} {}{}", source["kind"].as_str().unwrap_or(""), source["path"].as_str().unwrap_or(""), source["line"].as_i64().map(|l| format!(":{l}")).unwrap_or_default()),"by":"check"}]) }
        store::exec(&t, "INSERT INTO records VALUES(?1,?2,NULL,'finding',?3,'open',?4,?5,?5)", &[&id, &project, &name, &data.to_string(), &now])?;
        t.commit().map_err(store::db_err)?;
        Ok(json!({"id":id,"number":data["number"]}))
    }
    /// A sentence, or a file of the project whose exact content is remembered.
    pub(super) fn add_evidence(&self, id: &str, text: &str, path: &str) -> R<Value> {
        let mut c = load(&*self.inner.db()?, id)?;
        let (text, path) = (redact::redact(text.trim()), path.trim().replace('\\', "/"));
        if text.is_empty() && path.is_empty() || text.len() > 4000 { return Err("FINDING_REJECTED") }
        let sha = if path.is_empty() { Value::Null } else { json!(files::sha(&files::read_upto(&self.project_root(&c.project)?, &path, 16 << 20)?)) };
        let line = json!({"ms":store::now_ms(),"text":text,"path":path,"sha256":sha,"by":"owner"});
        match c.data["evidence"].as_array_mut() { Some(e) if e.len() < 50 => e.push(line), Some(_) => return Err("FINDING_REJECTED"), None => c.data["evidence"] = json!([line]) }
        put(&*self.inner.db()?, id, &c.state, &c.state, &mut c.data, "evidence", &path)?;
        Ok(Value::Null)
    }
    /// Someone says it is no problem; it stays visible until the owner answers.
    pub(super) fn dispute(&self, id: &str, reason: &str) -> R<Value> {
        let mut c = load(&*self.inner.db()?, id)?;
        if c.state != "open" { return Err("FINDING_MOVED_ON") }
        if reason.trim().chars().count() < 5 || reason.len() > 2000 { return Err("FINDING_NEEDS_REASON") }
        c.data["dispute"] = json!({"reason":redact::redact(reason.trim()),"ms":store::now_ms()});
        put(&*self.inner.db()?, id, "open", "disputed", &mut c.data, "disputed", reason.trim())?;
        Ok(Value::Null)
    }
    pub(super) fn answer_dispute(&self, id: &str, stands: bool, answer: &str) -> R<Value> {
        let mut c = load(&*self.inner.db()?, id)?;
        if c.state != "disputed" { return Err("FINDING_MOVED_ON") }
        if answer.trim().chars().count() < 5 || answer.len() > 2000 { return Err("FINDING_NEEDS_REASON") }
        (c.data["dispute"]["answer"], c.data["dispute"]["stands"]) = (redact::redact(answer.trim()).into(), stands.into());
        put(&*self.inner.db()?, id, "disputed", if stands { "open" } else { "dismissed" }, &mut c.data, if stands { "stands" } else { "dismissed" }, answer.trim())?;
        Ok(Value::Null)
    }
    /// Opens a chat for the repair with what has to be shown at its end.
    pub(super) fn repair_finding(&self, id: &str, report: &str) -> R<Value> {
        let mut c = load(&*self.inner.db()?, id)?;
        if c.state != "open" { return Err("FINDING_MOVED_ON") }
        let report = report.trim().replace('\\', "/");
        files::resolve(&self.project_root(&c.project)?, &report)?;
        let number = c.data["number"].as_str().unwrap_or("").to_owned();
        let all = vec![Criterion { id: "code".into(), text: format!("A test named {number} passes"), proof: Proof::Report, path: report.clone() }];
        let chat = self.chat_with(None, Some(&c.project), "execute", "", &c.name, all)?;
        let db = self.inner.db()?;
        store::exec(&db, "UPDATE conversations SET title=?2 WHERE id=?1", &[&chat, &files::clip(&format!("{number} {}", c.name), 120)])?;
        store::one(&db, "UPDATE records SET conversation_id=?2 WHERE id=?1", &[&id, &chat])?;
        (c.data["report"], c.data["failed_first"], c.data["passed"], c.data["recheck"]) = (report.into(), Value::Null, Value::Null, Value::Null);
        put(&db, id, "open", "repairing", &mut c.data, "repairing", "")?;
        Ok(json!({"conversation_id":chat}))
    }
    /// Reads the tests with this number: first they must fail, then pass.
    pub(super) fn finding_tests(&self, id: &str) -> R<Value> {
        let mut c = load(&*self.inner.db()?, id)?;
        if c.state != "repairing" { return Err("FINDING_MOVED_ON") }
        let root = self.project_root(&c.project)?;
        let (number, report) = (c.data["number"].as_str().unwrap_or("").to_owned(), c.data["report"].as_str().unwrap_or("").to_owned());
        let began = c.data["history"].as_array().into_iter().flatten().rev().find(|h| h["what"] == "repairing").and_then(|h| h["ms"].as_i64()).unwrap_or(0);
        let edited = store::row(&*self.inner.db()?, "SELECT COALESCE(MAX(e.created_ms),0) AS ms FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1", &[&c.chat])?["ms"].as_i64().unwrap_or(0);
        let results = delivery::results(&root, &report, began.max(edited).max(c.data["failed_first"].as_i64().unwrap_or(0)))?;
        let mine: Vec<bool> = results.iter().filter(|(n, _)| carries(n, &number)).map(|(_, ok)| *ok).collect();
        if mine.is_empty() { return Err("FINDING_NO_TEST") }
        let (to, what) = if mine.iter().all(|ok| *ok) {
            // A test that never failed shows nothing about this problem.
            if c.data["failed_first"].is_null() { return Err("FINDING_TEST_NEVER_FAILED") }
            if results.iter().any(|(_, ok)| !ok) { return Err("TESTS_FAILED") }
            c.data["passed"] = store::now_ms().into();
            ("repaired", "test_passed")
        } else { c.data["failed_first"] = store::now_ms().into(); ("repairing", "test_failed") };
        put(&*self.inner.db()?, id, "repairing", to, &mut c.data, what, &report)?;
        Ok(json!({"passed":to == "repaired"}))
    }
    /// The owner says why this repair has no test; that stays readable.
    pub(super) fn repaired_without_test(&self, id: &str, reason: &str) -> R<Value> {
        let mut c = load(&*self.inner.db()?, id)?;
        if c.state != "repairing" { return Err("FINDING_MOVED_ON") }
        if reason.trim().chars().count() < 10 || reason.len() > 2000 { return Err("FINDING_NEEDS_REASON") }
        c.data["no_test"] = redact::redact(reason.trim()).into();
        put(&*self.inner.db()?, id, "repairing", "repaired", &mut c.data, "no_test", reason.trim())?;
        Ok(Value::Null)
    }
    /// The second look: the project check itself, or a model that did not repair it.
    pub(super) fn recheck_finding(&self, id: &str) -> R<Value> {
        let c = load(&*self.inner.db()?, id)?;
        if c.state != "repaired" { return Err("FINDING_MOVED_ON") }
        let author = store::rows(&*self.inner.db()?, "SELECT model FROM runs WHERE conversation_id=?1 ORDER BY created_ms DESC LIMIT 1", &[&c.chat])?.pop().and_then(|r| r["model"].as_str().map(str::to_owned)).unwrap_or_default();
        let by_check = c.data["key"].is_string();
        let reviewer = if by_check { None } else { Some(self.inner.reviewers(&author)?.into_iter().next().ok_or("REVIEW_NO_MODEL")?) };
        let diff = store::rows(&*self.inner.db()?, "SELECT e.path,e.diff FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1 AND e.state='applied' ORDER BY e.created_ms,e.rowid", &[&c.chat])?.iter().map(|e| format!("File {}\n{}", e["path"].as_str().unwrap_or(""), e["diff"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
        if !by_check && diff.is_empty() { return Err("FINDING_NOTHING_CHANGED") }
        let (id, project, number) = (id.to_owned(), c.project.clone(), c.data["number"].as_str().unwrap_or("").to_owned());
        self.draft_later(&project.clone(), "finding", &number, move |me, stop| {
            let (by, ok, text) = match reviewer {
                None => {
                    me.check(&project, false, &web::service)?;
                    let gone = !me.check_state(&project)?["findings"].as_array().into_iter().flatten().any(|f| f["key"] == c.data["key"]);
                    ("check".to_owned(), gone, String::new())
                }
                Some((model, max)) => {
                    let request = format!("This problem was reported and the change below shall repair it. Report a problem if it is not fully repaired or the change breaks something else.\n{}\n{}\n{}", c.name, c.data["detail"].as_str().unwrap_or(""), c.data["steps"].as_str().unwrap_or(""));
                    let (result, part, _) = me.inner.judge(&model, max, &request, &diff, stop);
                    if part { return Err("REVIEW_PART_ONLY") }
                    let (ok, found) = result?;
                    (model, ok, found.join("\n"))
                }
            };
            let db = me.inner.db()?;
            let mut now = load(&db, &id)?;
            now.data["recheck"] = json!({"by":by,"ok":ok,"text":text,"ms":store::now_ms()});
            // A repair that did not hold is open again, with everything kept.
            put(&db, &id, "repaired", if ok { "closed" } else { "open" }, &mut now.data, if ok { "recheck_ok" } else { "recheck_failed" }, &by)?;
            Ok(json!({"ok":ok}))
        })
    }
}
/// `FIND-004`, `find_4` and `find 004 …` in a test name mean the same case.
fn carries(name: &str, number: &str) -> bool {
    let low = name.to_ascii_lowercase();
    let want: Option<u32> = number.strip_prefix("FIND-").and_then(|n| n.parse().ok());
    want.is_some() && low.match_indices("find").any(|(at, _)| !low[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()) && { let rest = low[at + 4..].trim_start_matches(['-', '_', ' ']); let digits: String = rest.chars().take_while(char::is_ascii_digit).collect(); digits.parse().ok() == want })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_test_with_this_number_belongs_to_a_case() {
        for (name, yes) in [("FIND-004 total", true), ("test_find_4_total", true), ("find 0004", true), ("FIND-040", false), ("refind-4", false), ("finds 4", false), ("total", false)] { assert_eq!(carries(name, "FIND-004"), yes, "{name}") }
    }
}
