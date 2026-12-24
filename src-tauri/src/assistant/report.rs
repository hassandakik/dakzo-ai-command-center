//! The report of one task: what was asked, what really changed, which tests
//! and reviews there are, where the work can be merged and what is still open.
//! Every line is read from records or from Git; nothing is written by a model,
//! and what is missing is listed as missing.
use super::{checks::Fetch, delivery, engine, files, proof, store::{self, R}, work, Assistant};
use serde_json::{json, Value};

/// The open or merged pull request of a branch, if GitHub shows one to anyone.
fn request_of(owner: &str, name: &str, branch: &str, fetch: Fetch) -> Option<Value> {
    if !branch.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)) { return None }
    let (status, all) = fetch(&format!("https://api.github.com/repos/{owner}/{name}/pulls?state=all&head={owner}:{branch}&per_page=1"), None).ok()?;
    let p = all.as_array().filter(|_| status == 200)?.first()?;
    let (number, link) = (p["number"].as_i64()?, p["html_url"].as_str()?);
    (link == format!("https://github.com/{owner}/{name}/pull/{number}")).then(|| json!({"address":link,"state":if p["merged_at"].is_string() { "merged" } else { p["state"].as_str().unwrap_or("open") },"title":files::clip(p["title"].as_str().unwrap_or(""), 200)}))
}
impl Assistant {
    /// `online` asks GitHub for a pull request; only on the owner's click.
    pub(super) fn task_report(&self, id: &str, online: Option<Fetch>) -> R<Value> {
        let db = self.inner.db()?;
        let chat = store::row(&db, "SELECT c.id,c.title,c.project_id,p.name AS project,p.path FROM conversations c LEFT JOIN projects p ON p.id=c.project_id WHERE c.id=?1", &[&id])?;
        let runs = store::rows(&db, "SELECT id,mode,model,status,error,created_ms,started_ms,ended_ms FROM runs WHERE conversation_id=?1 ORDER BY created_ms,rowid", &[&id])?;
        if runs.is_empty() { return Err("REPORT_NOTHING_DONE") }
        let asked: Vec<Value> = store::rows(&db, "SELECT content FROM messages WHERE conversation_id=?1 AND role='user' ORDER BY created_ms,rowid LIMIT 30", &[&id])?.into_iter().map(|m| json!(files::clip(m["content"].as_str().unwrap_or("").trim(), 600))).collect();
        let edits = store::rows(&db, "SELECT e.path,e.diff,e.state,e.created_ms FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1 AND e.state IN('applied','undone') ORDER BY e.created_ms,e.rowid", &[&id])?;
        let steps = store::rows(&db, "SELECT a.kind,a.tool,a.title,a.detail,a.status,a.result,a.error,a.ended_ms,a.run_id FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 ORDER BY a.id", &[&id])?;
        let mut approvals = store::rows(&db, "SELECT id,kind,title,status,detail,decided_ms FROM approvals WHERE conversation_id=?1 ORDER BY created_ms,rowid", &[&id])?;
        for a in &mut approvals { work::unpack(a, "detail") }
        let settled = store::rows(&db, "SELECT data FROM records WHERE conversation_id=?1 AND kind='settled'", &[&id])?;
        let own = store::rows(&db, "SELECT data FROM records WHERE conversation_id=?1 AND kind='task_tests' ORDER BY updated_ms", &[&id])?;
        let made = store::rows(&db, "SELECT id,name,version,size FROM artifacts WHERE conversation_id=?1 ORDER BY created_ms", &[&id])?;
        drop(db);
        let read = |r: &Value| r["data"].as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()).unwrap_or_default();
        let project = chat["project_id"].as_str();
        let mut open: Vec<Value> = Vec::new();
        let mut miss = |code: &str, text: String| if open.len() < 100 { open.push(json!({"code":code,"text":text})) };

        // The work itself.
        let last = runs.last().cloned().unwrap_or_default();
        if last["status"] != "completed" { miss("run", last["error"].as_str().or(last["status"].as_str()).unwrap_or("").into()) }
        let mut paths: Vec<&str> = edits.iter().filter(|e| e["state"] == "applied").filter_map(|e| e["path"].as_str()).collect();
        paths.sort_unstable();
        paths.dedup();
        let changed: Vec<Value> = paths.iter().map(|p| json!({"path":p,"diffs":edits.iter().filter(|e| e["path"] == *p && e["state"] == "applied").map(|e| e["diff"].clone()).collect::<Vec<_>>()})).collect();
        let done = |a: &&Value, title: &str| a["kind"] == "git" && a["status"] == "done" && a["title"].as_str().is_some_and(|t| t.starts_with(title));
        let commits: Vec<Value> = steps.iter().filter(|a| done(a, "Committing to ")).map(|a| json!({"text":a["result"],"ms":a["ended_ms"]})).collect();
        let pushed: Vec<&Value> = steps.iter().filter(|a| done(a, "Pushing ")).collect();

        // Tests: only results DAKZO read or produced itself.
        let mut tests: Vec<Value> = own.iter().map(read).collect();
        for s in &settled { let s = read(s); if s["by"] == "test" { let good = s["result"] == "passed"; tests.push(json!({"source":"report","name":s["test"],"path":s["report"],"passed":i32::from(good),"failed":if good { json!([]) } else { json!([s["test"]]) },"ms":s["ms"]})) } }
        // Finishing is not passing: the recorded result decides. A test that could not run is an open step.
        for (a, good) in steps.iter().filter_map(|a| Some((a, proof::outcome(a)?))) {
            let failed = if good { json!([]) } else { json!([if a["kind"] == "browser" { a["detail"].as_str().and_then(|d| d.lines().next()) } else { a["title"].as_str() }]) };
            tests.push(json!({"source":if a["kind"] == "browser" { "browser" } else { "database" },"name":a["title"],"what":a["detail"],"passed":i32::from(good),"failed":failed,"ms":a["ended_ms"]}));
        }
        let edited = edits.iter().filter(|e| e["state"] == "applied").filter_map(|e| e["created_ms"].as_i64()).max().unwrap_or(0);
        if !paths.is_empty() {
            if tests.is_empty() { miss("no_tests", String::new()) }
            else if tests.iter().filter_map(|t| t["ms"].as_i64()).max().unwrap_or(0) < edited { miss("tests_old", String::new()) }
        }
        // The newest result of a test counts; an earlier failure may be repaired.
        let mut newest: std::collections::BTreeMap<String, &Value> = Default::default();
        tests.sort_by_key(|t| t["ms"].as_i64());
        for t in &tests { newest.insert(format!("{}{}{}{}", t["source"], t["path"], t["what"], if t["source"] == "report" && t["path"].is_string() { &Value::Null } else { &t["name"] }), t); }
        for t in newest.values() { for f in t["failed"].as_array().into_iter().flatten() { miss("test_failed", f.as_str().unwrap_or("").into()) } }

        for c in self.inner.verdict(id)?["criteria"].as_array().into_iter().flatten().filter(|c| c["state"] != "met" && c["id"] != "tests") { miss("criterion", c["text"].as_str().unwrap_or("").into()) }

        // Reviews of the commits and what the project check says about these files.
        let mut findings: Vec<Value> = Vec::new();
        for a in approvals.iter().filter(|a| a["kind"] == "commit") {
            let r = &a["detail"]["review"];
            for x in r["checks"].as_array().into_iter().flatten() { findings.push(json!({"source":"check","code":x})) }
            for one in r["reviews"].as_array().into_iter().flatten() {
                if one["ok"].is_null() { miss("review_failed", one["model"].as_str().unwrap_or("").into()) }
                for p in one["problems"].as_array().into_iter().flatten() { findings.push(json!({"source":"review","by":one["model"],"text":p})) }
            }
            let answer = self.settlement(a["id"].as_str().unwrap_or(""))?;
            if a["status"] == "approved" && !super::gate::open(&*self.inner.db()?, a["id"].as_str().unwrap_or(""), r["level"].as_str().unwrap_or("critical"), r)? { miss("no_review", a["title"].as_str().unwrap_or("").into()) }
            if answer["result"] == "failed" { miss("doubt", answer["test"].as_str().unwrap_or("").into()) }
            if answer["result"] == "kept" { findings.push(json!({"source":"owner","text":answer["answer"]})) }
        }
        if let Some(p) = project {
            for f in self.check_state(p)?["findings"].as_array().into_iter().flatten().filter(|f| f["path"].as_str().is_some_and(|p| paths.contains(&p))) { findings.push(json!({"source":"project","code":f["kind"],"text":format!("{}{}", f["path"].as_str().unwrap_or(""), f["line"].as_i64().map(|l| format!(":{l}")).unwrap_or_default()),"note":f["note"]})); miss("finding", format!("{}: {}", f["path"].as_str().unwrap_or(""), f["note"].as_str().unwrap_or(""))) }
        }
        for a in &approvals { match a["status"].as_str() { Some("pending") => miss("waiting", a["title"].as_str().unwrap_or("").into()), Some("rejected") => miss("rejected", a["title"].as_str().unwrap_or("").into()), _ => {} } }
        for a in steps.iter().filter(|a| a["status"] == "failed" && a["run_id"] == last["id"] && proof::outcome(a).is_none()).take(20) { miss("step", format!("{}: {}", a["title"].as_str().unwrap_or(""), files::clip(a["error"].as_str().unwrap_or(""), 200))) }

        // Where it can be merged. The repository says what is still only here.
        let (mut branch, mut merge) = (Value::Null, Value::Null);
        if let Some(root) = chat["path"].as_str().and_then(|p| files::root(p).ok()) {
            let git = |args: &[&str]| files::git(&root, args, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text.trim().to_owned());
            if let Some(b) = git(&["symbolic-ref", "--short", "HEAD"]) {
                let mut args = vec!["status", "--porcelain", "--"];
                args.extend(paths.iter().copied());
                if !paths.is_empty() && git(&args).is_some_and(|t| !t.is_empty()) { miss("uncommitted", String::new()) }
                if !commits.is_empty() && pushed.is_empty() { miss("unpushed", b.clone()) }
                if let Some(sent) = pushed.last().and_then(|a| a["title"].as_str()?.strip_prefix("Pushing ").map(str::to_owned)) {
                    let to = git(&["remote", "get-url", "origin"]);
                    if let Some((owner, name)) = to.as_deref().and_then(engine::github) {
                        let found = online.and_then(|f| request_of(&owner, &name, &sent, f));
                        if found.is_none() { miss("no_request", sent.clone()) }
                        merge = json!({"branch":sent,"request":found,"create":format!("https://github.com/{owner}/{name}/pull/new/{sent}"),"asked":online.is_some()});
                    } else { merge = json!({"branch":sent,"request":null,"create":null,"asked":false}) }
                }
                branch = b.into();
            }
        }
        Ok(json!({"id":id,"title":chat["title"],"project":chat["project"],"asked":asked,"status":last["status"],"error":last["error"],
            "started_ms":runs[0]["created_ms"],"ended_ms":last["ended_ms"],"runs":runs.len(),"changed":changed,"undone":edits.iter().filter(|e| e["state"] == "undone").count(),
            "commits":commits,"branch":branch,"merge":merge,"tests":tests,"findings":findings,"open":open,"files":made,"now":store::now_ms()}))
    }
    /// Reads the test report the owner had written after the last change.
    pub(super) fn task_tests(&self, id: &str, path: &str) -> R<Value> {
        let (project, since) = {
            let db = self.inner.db()?;
            let c = store::row(&db, "SELECT project_id,(SELECT COALESCE(MAX(e.created_ms),0) FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1 AND e.state='applied') AS at FROM conversations WHERE id=?1", &[&id])?;
            (c["project_id"].as_str().ok_or("CONNECT_A_PROJECT")?.to_owned(), c["at"].as_i64().unwrap_or(0))
        };
        let (root, path) = (self.project_root(&project)?, path.trim().replace('\\', "/"));
        let (passed, failed) = delivery::tested(&root, &path, since)?;
        let now = store::now_ms();
        let result = json!({"source":"report","path":path,"passed":passed,"failed":failed.iter().take(50).map(|f| super::redact::redact(f)).collect::<Vec<_>>(),"sha256":files::sha(&files::read_upto(&root, &path, 16 << 20)?),"ms":now});
        store::exec(&*self.inner.db()?, "INSERT INTO records VALUES(?1,?2,?3,'task_tests',?4,'',?5,?6,?6)", &[&store::id(), &project, &id, &path, &result.to_string(), &now])?;
        Ok(result)
    }
    /// Keeps the written report as a file of the chat.
    pub(super) fn save_report(&self, id: &str, name: &str, text: &str) -> R<Value> {
        if text.trim().is_empty() || text.len() > 4 << 20 { return Err("REPORT_REJECTED") }
        self.inner.save_artifact(id, None, &format!("{}.md", files::clip(&name.replace(|c: char| !c.is_alphanumeric() && c != ' ' && c != '-', " "), 80).trim()), super::redact::redact(text).as_bytes())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_real_pull_request_of_that_repository_is_linked() {
        let ok = |url: &str, _: Option<&Value>| { assert_eq!(url, "https://api.github.com/repos/o/r/pulls?state=all&head=o:dakzo/ab&per_page=1"); Ok((200, json!([{"number":7,"html_url":"https://github.com/o/r/pull/7","state":"closed","merged_at":"2026-01-01","title":"T"}]))) };
        assert_eq!(request_of("o", "r", "dakzo/ab", &ok).unwrap()["state"], "merged");
        for answer in [json!([]), json!({"message":"x"}), json!([{"number":7,"html_url":"https://example.com/o/r/pull/7"}])] { assert!(request_of("o", "r", "dakzo/ab", &move |_: &str, _: Option<&Value>| Ok((200, answer.clone()))).is_none()) }
        assert!(request_of("o", "r", "a&b", &|_: &str, _: Option<&Value>| panic!("never asked")).is_none());
    }
}
