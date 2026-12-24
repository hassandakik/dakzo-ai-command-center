//! A better wording for a saved prompt, drafted from what its earlier uses led
//! to. A model writes the draft; it is used only after the owner compared both
//! versions and agreed, and the old one stays among the earlier versions.
use super::{files, ledger, proof, redact, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const FEWEST: usize = 2;
fn key(id: &str) -> String { format!("better-{id}") }
fn load(db: &Connection, id: &str) -> R<Value> { Ok(store::rows(db, "SELECT data FROM records WHERE id=?1 AND kind='better'", &[&key(id)])?.pop().and_then(|r| serde_json::from_str(r["data"].as_str()?).ok()).unwrap_or_default()) }
fn keep(db: &Connection, id: &str, data: &Value) -> R<()> {
    store::exec(db, "INSERT INTO records VALUES(?1,NULL,NULL,'better','','',?2,?3,?3) ON CONFLICT(id) DO UPDATE SET data=?2,updated_ms=?3", &[&key(id), &data.to_string(), &store::now_ms()]).map(|_| ())
}
/// What happened each time the owner sent this text, newest first.
fn uses(db: &Connection, content: &str) -> R<Vec<Value>> {
    let mut all = store::rows(db, "SELECT r.id,r.message_id,r.status,r.error,r.feedback,r.created_ms,m.content AS sent,a.content AS answer FROM messages m JOIN messages a ON a.parent_id=m.id JOIN runs r ON r.message_id=a.id WHERE m.role='user' AND instr(m.content,?1)>0 AND r.ended_ms IS NOT NULL ORDER BY r.created_ms DESC LIMIT 20", &[&content])?;
    for u in &mut all {
        // What the owner wrote next often says what was missing.
        let next = store::rows(db, "SELECT content FROM messages WHERE parent_id=?1 AND role='user' ORDER BY created_ms LIMIT 1", &[&u["message_id"].as_str()])?.pop();
        u["next"] = next.map_or(Value::Null, |n| n["content"].clone());
        let tests: Vec<bool> = store::rows(db, "SELECT kind,status,result,error FROM activities WHERE run_id=?1", &[&u["id"].as_str()])?.iter().filter_map(proof::outcome).collect();
        u["tests"] = match tests.last() { Some(true) => "passed", Some(false) => "failed", None => "none" }.into();
    }
    Ok(all)
}
fn count(all: &[Value]) -> Value {
    let n = |f: &dyn Fn(&Value) -> bool| all.iter().filter(|u| f(u)).count();
    json!({"used":all.len(),"liked":n(&|u| u["feedback"].as_i64() > Some(0)),"disliked":n(&|u| u["feedback"].as_i64().is_some_and(|f| f < 0)),"unfinished":n(&|u| u["status"] != "completed"),"failed_tests":n(&|u| u["tests"] == "failed"),"followed":n(&|u| !u["next"].is_null())})
}
/// Places the owner fills in, such as {name}, must survive.
fn places(text: &str) -> Vec<&str> {
    let mut all: Vec<&str> = text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).filter(|n| !n.is_empty() && n.len() <= 40 && n.chars().all(|c| c.is_alphanumeric() || "_- ".contains(c))).collect();
    all.sort_unstable();
    all.dedup();
    all
}
fn check(old: &str, new: &str) -> R<()> {
    let plain = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if new.len() > 20_000 || new.len() > old.len() * 4 + 800 || new.contains("[redacted") || places(old) != places(new) { return Err("BETTER_UNUSABLE") }
    if plain(old) == plain(new) || new.is_empty() { Err("BETTER_NOTHING_FOUND") } else { Ok(()) }
}
impl Assistant {
    pub(super) fn better(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        let p = store::row(&db, "SELECT name,content FROM prompts WHERE id=?1", &[&id])?;
        let content = p["content"].as_str().unwrap_or("");
        let (all, mut data) = (uses(&db, content)?, load(&db, id)?);
        if data["running"].as_i64().is_some_and(|t| store::now_ms() - t > 15 * 60_000) { data = json!({"error":"JOB_INTERRUPTED"}) }
        if data["draft"].is_object() && data["draft"]["of"] != files::sha(content.as_bytes()) { data["draft"] = Value::Null }
        // Nothing is suggested again until there are new results to learn from.
        let newer = all.iter().filter(|u| u["created_ms"].as_i64() > data["refused_ms"].as_i64()).count();
        Ok(json!({"results":count(&all),"enough":all.len() >= FEWEST && (data["refused_ms"].is_null() || newer > 0),"fewest":FEWEST,"content":content,"draft":data["draft"],"running":data["running"].is_i64(),"error":data["error"]}))
    }
    pub(super) fn draft_better(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let state = self.better(id)?;
        if state["running"] == true { return Err("JOB_RUNNING") }
        if state["enough"] != true { return Err("BETTER_TOO_FEW_RESULTS") }
        let content = state["content"].as_str().unwrap_or("").to_owned();
        let (told, refused) = {
            let db = self.inner.db()?;
            let refused = load(&db, id)?["refused_ms"].clone();
            keep(&db, id, &json!({"running":store::now_ms(),"refused_ms":refused}))?;
            let told: Vec<String> = uses(&db, &content)?.iter().take(6).map(|u| format!("Use: {}, tests {}, rating {}\nAnswer began: {}\nOwner wrote next: {}", if u["status"] == "completed" { "finished" } else { "not finished" }, u["tests"].as_str().unwrap_or(""), match u["feedback"].as_i64() { Some(1) => "good", Some(-1) => "bad", _ => "none" }, files::clip(u["answer"].as_str().unwrap_or(""), 500), files::clip(u["next"].as_str().unwrap_or("(nothing)"), 500))).collect();
            (told.join("\n\n"), refused)
        };
        let (me, id) = (Assistant { inner: self.inner.clone() }, id.to_owned());
        let gone = id.clone();
        let work = move || {
            let began = std::time::Instant::now();
            let stop = || if began.elapsed().as_secs() > 14 * 60 { Some("JOB_TOO_SLOW") } else { (me.inner.fence)().err() };
            let end = me.inner.writer(false).and_then(|(model, max)| {
                let v = me.inner.ask_model(&model, max, "Improve a saved prompt so that its next answers need fewer corrections. Keep its purpose, its language and every {placeholder}. Change only what the results give a reason for. If nothing does, return it unchanged. why: one or two sentences naming the result.", &format!("PROMPT:\n{content}\n\nRESULTS:\n{told}"), &json!({"content":{"type":"string"},"why":{"type":"string"}}), &stop)?;
                let new = v["content"].as_str().unwrap_or("").trim().to_owned();
                check(&content, &new)?;
                Ok(json!({"of":files::sha(content.as_bytes()),"content":new,"why":files::clip(&redact::redact(v["why"].as_str().unwrap_or("").trim()), 600),"model":model}))
            });
            let data = match end { Ok(d) => json!({"draft":d,"refused_ms":refused}), Err(code) => json!({"error":code,"refused_ms":refused}) };
            // A prompt deleted meanwhile gets no draft.
            let _ = me.inner.db().and_then(|db| store::row(&db, "SELECT id FROM prompts WHERE id=?1", &[&id]).and_then(|_| keep(&db, &id, &data)));
            (me.inner.emit)(json!({"type":"changed","conversation_id":null}));
        };
        if std::thread::Builder::new().name("dakzo-job".into()).spawn(work).is_err() { keep(&*self.inner.db()?, &gone, &json!({"error":"WORKER_START_FAILED"}))?; return Err("WORKER_START_FAILED") }
        Ok(Value::Null)
    }
    /// The yes belongs to exactly the two texts that were compared.
    pub(super) fn decide_better(&self, id: &str, sha: &str, accept: bool) -> R<Value> {
        let state = self.better(id)?;
        let new = state["draft"]["content"].as_str().ok_or("BETTER_MOVED_ON")?;
        if files::sha(new.as_bytes()) != sha { return Err("BETTER_MOVED_ON") }
        if accept {
            let name = store::row(&*self.inner.db()?, "SELECT name FROM prompts WHERE id=?1", &[&id])?["name"].as_str().unwrap_or("").to_owned();
            self.call(super::Request::SavePrompt { id: Some(id.into()), name: name.clone(), content: new.into() })?;
            ledger::add(&self.inner, &*self.inner.db()?, "prompt", "Approved a better wording for a saved prompt", &format!("{name}\n{sha}"))?;
        }
        keep(&*self.inner.db()?, id, &json!({"refused_ms":if accept { Value::Null } else { store::now_ms().into() }}))?;
        Ok(Value::Null)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_draft_keeps_the_places_to_fill_in_and_is_really_different() {
        assert_eq!(places("Dear {name}, {name} owes {the sum} {} {a.b()}"), ["name", "the sum"]);
        assert_eq!(check("Write to {name}", "Write a short letter to {name}"), Ok(()));
        for (new, code) in [("Write to them", "BETTER_UNUSABLE"), ("Write to {name} and {other}", "BETTER_UNUSABLE"), ("write  to {name}", "BETTER_NOTHING_FOUND")] { assert_eq!(check("Write to {name}", new), Err(code), "{new}") }
    }
}
