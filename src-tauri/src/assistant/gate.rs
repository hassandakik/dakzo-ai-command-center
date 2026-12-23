//! Changes that need an independent review before they can be approved. The
//! reviewers are other local models that see only the reason and the change.
//! Without them the owner can still decide, but has to say so explicitly.
use super::{files, store::{self, R}, work, Assistant, Inner};
use serde_json::{json, Value};
use std::time::Instant;

/// How many independent reviews without a problem a change needs.
pub(super) fn needed(level: &str) -> usize { match level { "critical" => 2, "significant" => 1, _ => 0 } }
fn good(review: &Value) -> usize { review["reviews"].as_array().into_iter().flatten().filter(|r| r["independent"] == true && r["ok"] == true).count() }
fn bad(review: &Value) -> bool { review["reviews"].as_array().into_iter().flatten().any(|r| r["ok"] == false) }
/// Whether the required reviews are there and none reported a problem.
pub(super) fn passed(level: &str, review: &Value) -> bool { needed(level) == 0 || good(review) >= needed(level) && !bad(review) }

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
}
