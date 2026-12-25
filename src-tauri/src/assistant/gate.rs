//! Changes that need an independent review before they can be approved. The
//! reviewers are other local models that see only the reason and the change.
//! Without them the owner can still decide, but has to say so explicitly.
use super::{files, store::{self, R}, work, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::time::Instant;

/// How many independent reviews without a problem a change needs.
pub(super) fn needed(level: &str) -> usize { match level { "critical" => 2, "significant" => 1, _ => 0 } }
/// Different models that saw the whole change and gave a verdict. The same
/// model twice, or one that saw a part, does not make a review complete.
fn whole(review: &Value, good: bool) -> usize {
    review["reviews"].as_array().into_iter().flatten().filter(|r| r["independent"] == true && r["part"] != true && r["error"].is_null() && (r["ok"] == true || !good && r["ok"] == false)).filter_map(|r| r["model"].as_str().map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty())).collect::<std::collections::BTreeSet<_>>().len()
}
fn bad(review: &Value) -> bool { review["reviews"].as_array().into_iter().flatten().any(|r| r["ok"] == false) }
/// Whether the required reviews are there and none reported a problem.
pub(super) fn passed(level: &str, review: &Value) -> bool { needed(level) == 0 || whole(review, true) >= needed(level) && !bad(review) }

/// Whether every needed reviewer answered, whatever they said.
fn heard(level: &str, review: &Value) -> bool { whole(review, false) >= needed(level) }
/// How a disagreement about this change was settled, if it was.
fn settled(db: &Connection, id: &str) -> R<Value> { Ok(store::rows(db, "SELECT data FROM records WHERE id=?1 AND kind='settled'", &[&format!("settled-{id}")])?.pop().and_then(|r| serde_json::from_str(r["data"].as_str()?).ok()).unwrap_or(Value::Null)) }
/// Reviews that passed, or reported problems that a test or the owner answered.
pub(super) fn open(db: &Connection, id: &str, level: &str, review: &Value) -> R<bool> {
    if passed(level, review) { return Ok(true) }
    Ok(heard(level, review) && matches!(settled(db, id)?["result"].as_str(), Some("passed" | "kept")))
}
/// A commit that needs reviews waits for them, unless the owner says otherwise.
pub(super) fn commit(db: &Connection, approval: &str, without_review: bool) -> R<()> {
    let detail: Value = store::rows(db, "SELECT detail FROM approvals WHERE id=?1", &[&approval])?.pop().and_then(|r| serde_json::from_str(r["detail"].as_str()?).ok()).unwrap_or_default();
    let review = &detail["review"];
    if without_review || open(db, approval, review["level"].as_str().unwrap_or("critical"), review)? { Ok(()) } else { Err("COMMIT_NEEDS_REVIEW") }
}
/// What a proposal asks for: lock files are worked out and checked by DAKZO itself.
pub(super) fn risk(changes: &[Value]) -> &'static str {
    let own: Vec<&Value> = changes.iter().filter(|c| c["path"].as_str().is_some_and(|p| !p.ends_with("package-lock.json") && !p.ends_with("Cargo.lock") && !(p.ends_with("requirements.txt") && c["diff"].as_str().is_some_and(|d| d.contains("--hash=sha256:"))))).collect();
    let paths: Vec<String> = own.iter().filter_map(|c| c["path"].as_str().map(str::to_owned)).collect();
    super::review::level(&paths, &own.iter().filter_map(|c| c["diff"].as_str()).collect::<Vec<_>>().join("\n"))
}

fn put(inner: &Inner, id: &str, review: &Value) -> R<()> {
    let row = store::rows(&*inner.db()?, "SELECT data FROM records WHERE id=?1 AND kind='proposal' AND state='open'", &[&id])?.pop().ok_or("PROPOSAL_DECIDED")?;
    let mut data: Value = row["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).ok_or("ASSISTANT_STORE_DAMAGED")?;
    data["review"] = review.clone();
    store::one(&*inner.db()?, "UPDATE records SET data=?2 WHERE id=?1 AND state='open'", &[&id, &data.to_string()]).map_err(|_| "PROPOSAL_DECIDED")?;
    (inner.emit)(json!({"type":"changed","conversation_id":null}));
    Ok(())
}
impl Assistant {
    /// Asks the other local models about a waiting change, in the background.
    pub(super) fn review_proposal(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let mut row = store::rows(&*self.inner.db()?, "SELECT name,data FROM records WHERE id=?1 AND kind='proposal' AND state='open'", &[&id])?.pop().ok_or("PROPOSAL_DECIDED")?;
        work::unpack(&mut row, "data");
        let data = &row["data"];
        if data["review"]["running"].as_i64().is_some_and(|t| store::now_ms() - t < 25 * 60_000) { return Err("REVIEW_RUNNING") }
        let author = data["author"].as_str().unwrap_or("").to_owned();
        let wanted = needed(data["level"].as_str().unwrap_or("")).max(1);
        let models: Vec<_> = self.inner.reviewers(&author)?.into_iter().take(wanted).collect();
        if models.is_empty() { return Err("REVIEW_NO_MODEL") }
        let why = data["why"].as_array().into_iter().flatten().map(|f| format!("{}: {}", f["fact"].as_str().unwrap_or(""), f["value"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
        let diff = data["changes"].as_array().into_iter().flatten().map(|c| format!("File {}\n{}", c["path"].as_str().unwrap_or(""), c["diff"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
        let request = files::clip(&format!("{}\n{why}", row["name"].as_str().unwrap_or("")), 4000);
        put(&self.inner, id, &json!({"running":store::now_ms(),"reviews":[]}))?;
        let (inner, id) = (self.inner.clone(), id.to_owned());
        std::thread::Builder::new().name("dakzo-review".into()).spawn(move || {
            let mut reviews = Vec::new();
            for (model, max) in models {
                let began = Instant::now();
                let stop = || if began.elapsed().as_secs() > 600 { Some("REVIEW_TOO_SLOW") } else { (inner.fence)().err() };
                let (result, part, _) = inner.judge(&model, max, &request, &diff, &stop);
                reviews.push(json!({"model":model,"independent":true,"part":part,"ok":result.as_ref().ok().map(|r| r.0),"problems":result.as_ref().map(|r| r.1.clone()).unwrap_or_default(),"error":result.as_ref().err()}));
            }
            let says = |want: bool| reviews.iter().any(|r| r["ok"] == want);
            let (disagree, missing) = (says(true) && says(false), wanted.saturating_sub(reviews.iter().filter(|r| !r["ok"].is_null()).count()));
            let _ = put(&inner, &id, &json!({"reviews":reviews,"disagree":disagree,"missing":missing,"ms":store::now_ms()}));
        }).map_err(|_| "WORKER_START_FAILED")?;
        Ok(Value::Null)
    }
    /// Settles what reviewers disagree about: by a test that anyone can repeat,
    /// or, where no test can tell, by a decision of the owner.
    pub(super) fn settle_review(&self, id: &str, test: &str, report: &str, answer: &str) -> R<Value> {
        let (test, answer) = (test.trim(), answer.trim());
        let db = self.inner.db()?;
        let row = store::rows(&db, "SELECT a.detail AS data,c.project_id,a.conversation_id FROM approvals a JOIN conversations c ON c.id=a.conversation_id WHERE a.id=?1 AND a.status='pending' AND a.kind='commit' UNION ALL SELECT data,project_id,NULL FROM records WHERE id=?1 AND kind='proposal' AND state='open'", &[&id])?.pop().ok_or("PROPOSAL_DECIDED")?;
        let data: Value = row["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        if !bad(&data["review"]) { return Err("REVIEW_NOTHING_TO_SETTLE") }
        let project = row["project_id"].as_str().unwrap_or("").to_owned();
        let now = store::now_ms();
        drop(db);
        let result = if test.is_empty() {
            if answer.chars().count() < 5 || answer.len() > 2000 { return Err("REVIEW_ANSWER_MISSING") }
            json!({"result":"kept","by":"owner","answer":super::redact::redact(answer),"ms":now})
        } else {
            // A prepared change is not in the files yet, so no test can have seen it.
            let chat = row["conversation_id"].as_str().ok_or("REVIEW_TEST_LATER")?;
            let since = store::row(&*self.inner.db()?, "SELECT COALESCE(MAX(e.created_ms),0) AS at FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1 AND e.state='applied'", &[&chat])?["at"].as_i64().unwrap_or(0);
            let root = self.project_root(&project)?;
            let report = report.trim().replace('\\', "/");
            let ok = super::delivery::outcome(&root, &report, since, test)?.ok_or("REVIEW_TEST_MISSING")?;
            // The test must be part of the project, so that it can be run again.
            let mut found = false;
            files::each_text(&root, &|| false, &mut |path, text| found |= path != report && !path.ends_with(".xml") && text.contains(test))?;
            if !found { return Err("REVIEW_TEST_UNKNOWN") }
            json!({"result":if ok { "passed" } else { "failed" },"by":"test","test":test,"report":report,"sha256":files::sha(&files::read_upto(&root, &report, 16 << 20)?),"ms":now})
        };
        store::exec(&*self.inner.db()?, "INSERT INTO records VALUES(?1,?2,?3,'settled','','',?4,?5,?5) ON CONFLICT(id) DO UPDATE SET data=?4,updated_ms=?5", &[&format!("settled-{id}"), &project, &row["conversation_id"].as_str(), &result.to_string(), &now])?;
        (self.inner.emit)(json!({"type":"changed","conversation_id":row["conversation_id"]}));
        Ok(result)
    }
    pub(super) fn settlement(&self, id: &str) -> R<Value> { settled(&*self.inner.db()?, id) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_enough_good_independent_reviews_open_the_gate() {
        let r = |all: &[(bool, Value)]| json!({"reviews":all.iter().enumerate().map(|(n, (i, ok))| json!({"model":format!("m{n}"),"independent":i,"ok":ok,"part":false,"error":null})).collect::<Vec<_>>()});
        assert!(passed("simple", &Value::Null) && !passed("significant", &Value::Null));
        assert!(passed("significant", &r(&[(true, json!(true))])) && !passed("significant", &r(&[(false, json!(true))])));
        assert!(!passed("critical", &r(&[(true, json!(true))])) && passed("critical", &r(&[(true, json!(true)), (true, json!(true))])));
        assert!(!passed("significant", &r(&[(true, json!(true)), (true, json!(false))])) && !passed("significant", &r(&[(true, Value::Null)])));
        let one = |model: &str, part: bool| json!({"model":model,"independent":true,"ok":true,"part":part,"error":null});
        assert!(!passed("significant", &json!({"reviews":[one("a:7b", true)]})), "saw only a part");
        assert!(!passed("critical", &json!({"reviews":[one("a:7b", false), one("A:7b ", false)]})), "the same model twice");
        assert!(passed("critical", &json!({"reviews":[one("a:7b", false), one("b:7b", false)]})));
        assert_eq!(risk(&[json!({"path":"package.json","diff":"+a"}), json!({"path":"package-lock.json","diff":"+b\n".repeat(90)})]), "simple");
        assert_eq!(risk(&[json!({"path":"src/login.js","diff":"+a"})]), "critical");
    }
}
