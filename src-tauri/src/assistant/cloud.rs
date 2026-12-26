//! A replaceable interface for cloud AI, and a queue for questions that wait
//! for one. The providers here are simulated: their answers are made on this
//! computer and nothing is sent. The real ones are in `online.rs`. What goes to a provider is only the text the
//! owner read and approved, kept unchanged until then.
use super::{files, ledger, permissions, sharing, store::{self, R}, work, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

pub(super) const SYSTEM: &str = "Answer the question about the given code. Be exact and say what you are not sure of.";
const LONGEST_ANSWER: i64 = 4096;
pub(super) struct Call { pub path: String, pub headers: Vec<(&'static str, String)>, pub body: Value }
#[derive(Debug, PartialEq)]
pub(super) struct Answer { pub text: String, pub cut: bool, pub read: i64, pub written: i64 }
/// What a provider must offer. Adding one means one more of these.
pub(super) trait Provider: Sync {
    fn id(&self) -> &'static str;
    /// The official way to sign in: a key the owner creates with the provider.
    fn sign_in(&self) -> &'static str;
    /// Largest question it takes, in characters.
    fn room(&self) -> usize;
    fn can(&self) -> &'static [&'static str];
    fn call(&self, system: &str, text: &str) -> Call;
    fn read(&self, answer: &Value) -> Option<Answer>;
}
struct Messages;
impl Provider for Messages {
    fn id(&self) -> &'static str { "messages" }
    fn sign_in(&self) -> &'static str { "x-api-key" }
    fn room(&self) -> usize { 400_000 }
    fn can(&self) -> &'static [&'static str] { &["text", "code"] }
    fn call(&self, system: &str, text: &str) -> Call { Call { path: "/v1/messages".into(), headers: vec![("anthropic-version", "2023-06-01".into())], body: json!({"model":"simulated-large","max_tokens":LONGEST_ANSWER,"system":system,"messages":[{"role":"user","content":text}]}) } }
    fn read(&self, a: &Value) -> Option<Answer> {
        message(a)
    }
}
struct Completions;
impl Provider for Completions {
    fn id(&self) -> &'static str { "completions" }
    fn sign_in(&self) -> &'static str { "authorization" }
    fn room(&self) -> usize { 300_000 }
    fn can(&self) -> &'static [&'static str] { &["text", "code"] }
    fn call(&self, system: &str, text: &str) -> Call { Call { path: "/v1/chat/completions".into(), headers: vec![], body: json!({"model":"simulated-large","max_completion_tokens":LONGEST_ANSWER,"messages":[{"role":"system","content":system},{"role":"user","content":text}]}) } }
    fn read(&self, a: &Value) -> Option<Answer> {
        completion(a)
    }
}
pub(super) fn message(a: &Value) -> Option<Answer> {
    let text = a["content"].as_array()?.iter().filter(|c| c["type"] == "text").filter_map(|c| c["text"].as_str()).collect::<String>();
    Some(Answer { text, cut: a["stop_reason"] == "max_tokens", read: a["usage"]["input_tokens"].as_i64()?, written: a["usage"]["output_tokens"].as_i64()? })
}
/// A service may decline a question for safety reasons; that is no error to it.
fn declined(a: &Value) -> bool { let c = &a["choices"][0]; a["promptFeedback"]["blockReason"].is_string() || a["candidates"][0]["finishReason"].as_str().is_some_and(|w| !["stop", "max_tokens"].contains(&w.to_ascii_lowercase().as_str())) || a["stop_reason"] == "refusal" || c["finish_reason"] == "content_filter" || c["message"]["refusal"].as_str().is_some_and(|t| !t.is_empty()) }
/// Most give an error a type and a message; Grok gives only a sentence.
fn said(a: &Value) -> &str { let e = &a["error"]; e.as_str().or(e["message"].as_str()).unwrap_or("") }
/// The money paid in advance is used up; each says so in its own way.
pub(super) fn no_credit(code: u16, a: &Value) -> bool {
    let e = &a["error"];
    code == 402 || e["type"] == "billing_error" || e["code"] == "insufficient_quota" || e["type"] == "insufficient_quota" || (code == 400 && said(a).contains("credit balance is too low"))
        || (code == 429 && said(a).contains("credits are depleted")) || (matches!(code, 403 | 429) && e.is_string() && ["available credits", "spending limit"].iter().any(|w| said(a).contains(w)))
}
pub(super) fn bad_key(code: u16, a: &Value) -> bool { matches!(code, 401 | 403) || (code == 400 && (said(a).starts_with("Incorrect API key") || said(a).contains("valid API key"))) }
pub(super) fn completion(a: &Value) -> Option<Answer> {
    let c = a["choices"].get(0)?;
    Some(Answer { text: c["message"]["content"].as_str()?.to_owned(), cut: ["length", "insufficient_system_resource", "aborted"].iter().any(|w| c["finish_reason"] == *w), read: a["usage"]["prompt_tokens"].as_i64()?, written: a["usage"]["completion_tokens"].as_i64()? })
}
/// Gemini's own form. The thinking is counted apart from the answer.
pub(super) fn candidate(a: &Value) -> Option<Answer> {
    let (c, u) = (a["candidates"].get(0)?, &a["usageMetadata"]);
    let text = c["content"]["parts"].as_array()?.iter().filter(|p| p["thought"] != true).filter_map(|p| p["text"].as_str()).collect::<String>();
    let read = u["promptTokenCount"].as_i64()?;
    let written = u["candidatesTokenCount"].as_i64().unwrap_or(0) + u["thoughtsTokenCount"].as_i64().unwrap_or(0);
    Some(Answer { text, cut: c["finishReason"].as_str().is_some_and(|w| w.eq_ignore_ascii_case("max_tokens")), read, written: written.max(u["totalTokenCount"].as_i64().unwrap_or(0) - read) })
}
pub(super) const ALL: &[&dyn Provider] = &[&Messages, &Completions];

/// The way to a provider. The simulated one stays on this computer.
pub(super) trait Wire { fn send(&self, provider: &dyn Provider, call: &Call) -> R<(u16, Value)>; }
struct Simulated<'a> { db: &'a Connection, state: Value }
impl Wire for Simulated<'_> {
    fn send(&self, p: &dyn Provider, call: &Call) -> R<(u16, Value)> {
        match self.state[p.id()].as_str().unwrap_or("ready") { "limit" => return Ok((429, Value::Null)), "down" => return Ok((503, Value::Null)), "key" => return Ok((401, Value::Null)), _ => {} }
        // It answers only what the real service would understand.
        let b = &call.body;
        let list = b["messages"].as_array().ok_or("CLOUD_ANSWER_UNREADABLE")?;
        let (system, user) = if p.id() == "messages" { (b["system"].as_str(), list.first()) } else { (list.first().and_then(|m| m["content"].as_str()), list.get(1)) };
        let (Some(system), Some(user)) = (system, user.and_then(|m| m["content"].as_str())) else { return Ok((400, Value::Null)) };
        if (p.id() == "messages") != b["max_tokens"].is_i64() || b["model"].as_str().is_none() { return Ok((400, Value::Null)) }
        // Exactly what arrived is kept, so that a person or a test can look at it.
        store::exec(self.db, "INSERT INTO records VALUES(?1,NULL,NULL,'cloud_sent',?2,'',?3,?4,?4)", &[&store::id(), &p.id(), &json!({"path":call.path,"headers":call.headers,"body":b}).to_string(), &store::now_ms()])?;
        let text = format!("Simulated answer. No cloud AI was asked. A provider would have received {} characters and {} file(s).", user.chars().count(), user.lines().filter(|l| l.starts_with("File ") && l.ends_with(':')).count());
        // Asked for changes or for a handover, it shows the form of such an answer, with nothing real in it.
        let text = if system == super::cloudcode::SYSTEM { format!("{text} To show how a change is put before you, it suggests one small new file.\n\nFILE: simulated-change.txt\n<<<<<<< SEARCH\n=======\nThis text comes from a simulation. You can delete this file.\n>>>>>>> REPLACE") }
            else if let Some(block) = user.find("```dakzo-handover").filter(|_| system.contains("```dakzo-handover")).map(|i| &user[i..]) { format!("{text}\n\n{}", block.trim_end()) } else { text };
        let (read, written) = (((system.len() + user.len()) / 4) as i64, (text.len() / 4) as i64);
        Ok((200, if p.id() == "messages" { json!({"content":[{"type":"text","text":text}],"stop_reason":"end_turn","usage":{"input_tokens":read,"output_tokens":written}}) } else { json!({"choices":[{"message":{"role":"assistant","content":text},"finish_reason":"stop"}],"usage":{"prompt_tokens":read,"completion_tokens":written}}) }))
    }
}
/// One question to one provider, with the same errors for all of them.
pub(super) fn ask(p: &dyn Provider, wire: &dyn Wire, text: &str) -> R<Answer> { ask_as(p, wire, SYSTEM, text) }
/// The same with another instruction in front, which the owner was shown.
pub(super) fn ask_as(p: &dyn Provider, wire: &dyn Wire, system: &str, text: &str) -> R<Answer> {
    if text.chars().count() > p.room() { return Err("CLOUD_TOO_LARGE") }
    let (code, answer) = wire.send(p, &p.call(system, text))?;
    if !(200..=299).contains(&code) && no_credit(code, &answer) { return Err("CLOUD_NO_CREDIT") }
    if bad_key(code, &answer) { return Err("CLOUD_KEY_REFUSED") }
    match code { 200..=299 if declined(&answer) => Err("CLOUD_DECLINED"), 200..=299 => p.read(&answer).filter(|a| !a.text.trim().is_empty()).ok_or("CLOUD_ANSWER_UNREADABLE"), 404 => Err("CLOUD_MODEL_GONE"), 413 => Err("CLOUD_TOO_LARGE"), 429 => Err("CLOUD_LIMIT_REACHED"), 500..=599 => Err("CLOUD_NOT_REACHABLE"), 400..=499 => Err("CLOUD_NOT_ACCEPTED"), _ => Err("CLOUD_ANSWER_UNREADABLE") }
}
fn simulation(db: &Connection) -> Value { store::setting(db, "cloud_simulated").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({})) }
/// One text for the simulation, answered at once. Nothing leaves.
pub(super) fn pretend(db: &Connection, system: &str, text: &str) -> R<Answer> { ask_as(&Messages, &Simulated { db, state: simulation(db) }, system, text) }
fn load(db: &Connection, id: &str) -> R<Value> { let mut r = store::row(db, "SELECT id,project_id,name,state,data,created_ms,updated_ms FROM records WHERE id=?1 AND kind='cloud_task'", &[&id])?; work::unpack(&mut r, "data"); Ok(r) }
pub(super) fn keep(db: &Connection, id: &str, state: &str, data: &Value) -> R<()> { store::one(db, "UPDATE records SET state=?2,data=?3,updated_ms=?4 WHERE id=?1 AND kind='cloud_task'", &[&id, &state, &data.to_string(), &store::now_ms()]) }

pub(super) fn fail(db: &Connection, id: &str, mut d: Value, why: &str) -> R<()> { d["error"] = why.into(); keep(db, id, "failed", &d) }
/// Cut off while sending: it may have arrived, so it is not sent twice.
pub(super) fn cut_off(db: &Connection) -> R<()> {
    for r in store::rows(db, "SELECT id FROM records WHERE kind='cloud_task' AND state='sending'", &[])? { let id = r["id"].as_str().unwrap_or(""); let d = load(db, id)?["data"].take(); fail(db, id, d, "CLOUD_UNSURE")? }
    Ok(())
}
fn due(db: &Connection, now: i64, most: i64) -> R<Vec<Value>> { store::rows(db, "SELECT id FROM records WHERE kind='cloud_task' AND state='waiting' AND json_extract(data,'$.next_ms')<=?1 ORDER BY created_ms,rowid LIMIT ?2", &[&now, &most]) }
pub(super) fn next(db: &Connection, now: i64) -> R<Option<Value>> { due(db, now, 1)?.first().and_then(|r| r["id"].as_str()).map(|id| load(db, id)).transpose() }
/// Why an approved text may not go after all. An approval is for one recipient.
pub(super) fn unfit(db: &Connection, project: &str, d: &Value, to: Option<&str>) -> R<Option<&'static str>> {
    if d["to"].as_str() != to { return Ok(Some("CLOUD_TARGET_CHANGED")) }
    let private = sharing::private(db, project)?;
    let out = super::privacy::Words { out: super::privacy::Words::of(db, project)?.out, keep: vec![] };
    let text = d["text"].as_str().unwrap_or("");
    // What the owner has made private since then stays here.
    let changed = d["files"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|f| sharing::stays(f, &private).is_some()) || super::privacy::found(text, &out).iter().any(|x| x.1 == "own") || files::sha(text.as_bytes()) != d["digest"].as_str().unwrap_or("");
    Ok(changed.then_some("SHARE_CHANGED"))
}

impl Assistant {
    pub(super) fn cloud(&self, project: &str) -> R<Value> {
        let open = self.online();
        let db = self.inner.db()?;
        let state = simulation(&db);
        // An answer that was cut off when the app closed waits again.
        let job = super::asking::job(&db, project, "cloud")?;
        if !job["running"].is_i64() { store::exec(&db, "UPDATE records SET state='waiting' WHERE kind='cloud_task' AND project_id=?1 AND state='local'", &[&project])?; }
        let mut tasks = store::rows(&db, "SELECT id,name,state,data,created_ms,updated_ms FROM records WHERE kind='cloud_task' AND project_id=?1 ORDER BY created_ms DESC,rowid DESC LIMIT 50", &[&project])?;
        for t in &mut tasks { work::unpack(t, "data") }
        let words = super::privacy::Words::of(&db, project)?;
        Ok(json!({"job":job,"connected":!open.is_empty(),"online":self.online_state(&open, &db)?,"on":permissions::on(&db, "cloud"),"providers":ALL.iter().map(|p| json!({"id":p.id(),"sign_in":p.sign_in(),"room":p.room(),"can":p.can(),"state":state[p.id()].as_str().unwrap_or("ready")})).collect::<Vec<_>>(),"private":sharing::private(&db, project)?,"out":words.out,"keep":words.keep,"look":super::asking::job(&db, project, "look")?,"tasks":tasks}))
    }
    /// How a simulated provider behaves, so that waiting can be tried out.
    pub(super) fn cloud_simulate(&self, provider: &str, state: &str) -> R<Value> {
        if !ALL.iter().any(|p| p.id() == provider) || !["ready", "limit", "down", "key"].contains(&state) { return Err("NOT_FOUND") }
        let db = self.inner.db()?;
        let mut all = simulation(&db);
        all[provider] = state.into();
        store::exec(&db, "INSERT INTO settings VALUES('cloud_simulated',?1) ON CONFLICT(key) DO UPDATE SET value=?1", &[&all.to_string()])?;
        // A changed provider is worth another try at once.
        store::exec(&db, "UPDATE records SET data=json_set(data,'$.next_ms',0) WHERE kind='cloud_task' AND state='waiting'", &[])?;
        drop(db);
        self.cloud_tick(store::now_ms())?;
        Ok(Value::Null)
    }
    /// The approval belongs to exactly the text that was shown.
    pub(super) fn cloud_queue(&self, project: &str, question: &str, wanted: &[String], digest: &str, to: &[String]) -> R<Value> {
        (self.inner.fence)()?;
        permissions::need(&*self.inner.db()?, "cloud")?;
        let p = self.packet(project, question, wanted)?;
        if p.digest != digest { return Err("SHARE_CHANGED") }
        let (open, now) = (self.online(), store::now_ms());
        let mut ids = vec![];
        {
            let db = self.inner.db()?;
            let title = files::clip(p.text.lines().next().unwrap_or(""), 120);
            // The approval names who gets it, and with which model. Each has its own question.
            let to = super::online::recipients(&db, &open, to, &p.text)?;
            let pair = (to.len() > 1).then(store::id);
            for one in if to.is_empty() { vec![None] } else { to.into_iter().map(Some).collect() } {
                let id = store::id();
                store::exec(&db, "INSERT INTO records VALUES(?1,?2,NULL,'cloud_task',?3,'waiting',?4,?5,?5)", &[&id, &project, &title, &json!({"text":p.text,"digest":p.digest,"files":p.files,"to":one.map(|o| o.0),"model":one.map(|o| o.1),"pair":pair,"tried":[],"next_ms":0}).to_string(), &now])?;
                ids.push(id);
            }
            ledger::add(&self.inner, &db, "cloud", "Approved a text for a cloud AI", &format!("{}\n{}", p.digest, p.files.join("\n")))?;
        }
        self.cloud_tick(now)?;
        Ok(json!({"id":ids[0],"ids":ids}))
    }
    /// Sends what may go now; what cannot go keeps waiting.
    pub(super) fn cloud_tick(&self, now: i64) -> R<()> {
        (self.inner.fence)()?;
        if !self.online().is_empty() { self.online_later(); return Ok(()) }
        // Still under way to the real one, whose key was just taken back.
        let Ok(_one) = self.inner.sending.try_lock() else { return Ok(()) };
        let db = self.inner.db()?;
        if !permissions::on(&db, "cloud") { return Ok(()) }
        cut_off(&db)?;
        let due = due(&db, now, 5)?;
        let mut changed = false;
        for id in due.iter().filter_map(|r| r["id"].as_str()) {
            changed = true;
            let mut t = load(&db, id)?;
            let mut d = t["data"].take();
            let text = d["text"].as_str().unwrap_or("").to_owned();
            if let Some(why) = unfit(&db, t["project_id"].as_str().unwrap_or(""), &d, None)? { fail(&db, id, d, why)?; continue }
            let (wire, mut tried) = (Simulated { db: &db, state: simulation(&db) }, Vec::new());
            keep(&db, id, "sending", &d)?;
            let mut end = None;
            for p in ALL {
                // Stopped before anything went out: it simply keeps waiting.
                if let Err(why) = (self.inner.fence)() { tried.push(json!({"provider":p.id(),"why":why})); break }
                match ask(*p, &wire, &text) { Ok(a) => { end = Some((p.id(), a)); break } Err(why) => tried.push(json!({"provider":p.id(),"why":why})) }
            }
            d["tried"] = json!(tried);
            match end {
                Some((by, a)) => {
                    d["answer"] = json!({"by":by,"text":super::redact::redact(&a.text),"cut":a.cut,"read":a.read,"written":a.written,"simulated":true});
                    permissions::used(&db, "cloud")?;
                    ledger::add(&self.inner, &db, "cloud", "Gave approved text to a simulated cloud AI", &format!("{by}\n{}", d["digest"].as_str().unwrap_or("")))?;
                    keep(&db, id, "done", &d)?;
                    store::notify(&db, "info", "A waiting question has an answer", t["name"].as_str().unwrap_or(""), None)?;
                }
                None => { d["next_ms"] = (now + 5 * 60_000).into(); keep(&db, id, "waiting", &d)? }
            }
        }
        drop(db);
        if changed { (self.inner.emit)(json!({"type":"changed","conversation_id":null})) }
        Ok(())
    }
    pub(super) fn cloud_cancel(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        let mut t = load(&db, id)?;
        if t["state"] != "waiting" { return Err("NOT_FOUND") }
        keep(&db, id, "cancelled", &t["data"].take())?;
        Ok(Value::Null)
    }
    pub(super) fn cloud_forget(&self, id: &str) -> R<Value> { store::one(&*self.inner.db()?, "DELETE FROM records WHERE id=?1 AND kind='cloud_task' AND state NOT IN ('waiting','sending','local')", &[&id])?; Ok(Value::Null) }
    /// A local model answers instead; then nothing has to leave.
    pub(super) fn cloud_here(&self, id: &str) -> R<Value> {
        let (project, name) = {
            let db = self.inner.db()?;
            let t = load(&db, id)?;
            if t["state"] == "sending" || t["state"] == "done" { return Err("NOT_FOUND") }
            (t["project_id"].as_str().unwrap_or("").to_owned(), t["name"].as_str().unwrap_or("").to_owned())
        };
        let id = id.to_owned();
        let begun = id.clone();
        // It no longer waits for a provider while it is answered here.
        store::exec(&*self.inner.db()?, "UPDATE records SET state='local' WHERE id=?1 AND kind='cloud_task'", &[&id])?;
        let r = self.draft_later(&project, "cloud", &name, move |me, stop| {
            let mut d = { let db = me.inner.db()?; load(&db, &id)?["data"].take() };
            let said = me.inner.writer(true).and_then(|(m, max)| {
                let text = d["text"].as_str().unwrap_or("");
                let part = text.len() > max.min(16_384) * 2;
                me.inner.say_model(&m, max, SYSTEM, text, stop).map(|t| (m, t, part))
            }).and_then(|x| if x.1.trim().is_empty() { Err("ANSWER_UNREADABLE") } else { Ok(x) });
            let db = me.inner.db()?;
            match said {
                Ok((m, t, part)) => { d["answer"] = json!({"by":m,"text":super::redact::redact(t.trim()),"part":part,"simulated":false}); d["error"] = Value::Null; keep(&db, &id, "done", &d)?; Ok(Value::Null) }
                Err(why) => { d["error"] = why.into(); d["next_ms"] = 0.into(); keep(&db, &id, "waiting", &d)?; Err(why) }
            }
        });
        if r.is_err() { store::exec(&*self.inner.db()?, "UPDATE records SET state='waiting' WHERE id=?1 AND state='local'", &[&begun])?; }
        r
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_provider_keeps_the_same_contract_and_can_be_swapped() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE records(id,project_id,conversation_id,kind,name,state,data,created_ms,updated_ms)").unwrap();
        for p in ALL {
            let wire = |s: &str| Simulated { db: &db, state: json!({p.id():s}) };
            let a = ask(*p, &wire("ready"), "What is this?\n\nFile a.js:\nlet a = 1").unwrap();
            assert!(a.text.contains("Simulated answer") && a.text.contains("1 file(s)") && !a.cut && a.read > 0 && a.written > 0);
            for (state, code) in [("limit", "CLOUD_LIMIT_REACHED"), ("down", "CLOUD_NOT_REACHABLE"), ("key", "CLOUD_KEY_REFUSED")] { assert_eq!(ask(*p, &wire(state), "x").err(), Some(code)) }
            assert_eq!(ask(*p, &wire("ready"), &"x".repeat(p.room() + 1)).err(), Some("CLOUD_TOO_LARGE"));
            assert!(p.read(&json!({})).is_none() && p.can().contains(&"code"));
            // A key belongs in the header its provider names, never in what is kept or shown.
            let c = p.call("s", "t");
            assert!(!c.headers.iter().any(|h| h.0 == p.sign_in()) && c.path.starts_with("/v1/"));
        }
        assert_eq!(store::rows(&db, "SELECT name FROM records", &[]).unwrap().len(), ALL.len());
    }
}
