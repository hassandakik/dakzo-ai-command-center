//! Several local models answer one question, each without seeing the others.
//! One of them then compares the answers, which it gets without names. What it
//! says is an opinion: the answers stay readable next to it, and numbers that
//! differ are found here, not by a model. Only models on this computer take part.
use super::{files, redact, store::{self, R}, work, Assistant, Inner};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, sync::{atomic::{AtomicBool, Ordering}, Arc, LazyLock, Mutex}, time::Instant};

/// Questions being worked on, with the owner's wish to stop. A question that is
/// recorded as running but missing here was cut off when the app closed.
static RUNNING: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = LazyLock::new(Mutex::default);
const LONGEST: u64 = 10 * 60;
fn running() -> std::sync::MutexGuard<'static, HashMap<String, Arc<AtomicBool>>> { RUNNING.lock().unwrap_or_else(|e| e.into_inner()) }
fn load(db: &rusqlite::Connection, id: &str) -> R<Value> { let mut r = store::row(db, "SELECT id,name,state,data,created_ms FROM records WHERE id=?1 AND kind='council'", &[&id])?; work::unpack(&mut r, "data"); Ok(r) }
/// Numbers that one answer has and another lacks; a small, certain hint.
fn numbers(answers: &[&str]) -> Vec<String> {
    let of = |t: &str| -> BTreeSet<String> { t.split(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').map(|w| w.trim_matches(['.', ','])).filter(|w| w.len() > 1).map(str::to_owned).collect() };
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for a in answers { for n in of(a) { *seen.entry(n).or_default() += 1 } }
    seen.into_iter().filter(|(_, n)| *n < answers.len()).map(|(n, _)| n).take(20).collect()
}
impl Inner {
    fn council(&self, id: &str, models: &[(String, usize)], question: &str, cancel: &AtomicBool) {
        let keep = |state: &str, data: &Value| { let _ = self.db().and_then(|db| store::exec(&db, "UPDATE records SET state=?2,data=?3,updated_ms=?4 WHERE id=?1", &[&id, &state, &data.to_string(), &store::now_ms()])); (self.emit)(json!({"type":"changed","conversation_id":null})) };
        let names: Vec<&str> = models.iter().map(|m| m.0.as_str()).collect();
        let mut data = json!({"question":question,"models":names,"answers":[],"now":names[0]});
        let halted = || if cancel.load(Ordering::SeqCst) { Some("CANCELLED") } else { (self.fence)().err() };
        for (model, max) in models {
            data["now"] = model.as_str().into();
            keep("running", &data);
            let began = Instant::now();
            let stop = || halted().or((began.elapsed().as_secs() > LONGEST).then_some("JOB_TOO_SLOW"));
            let said = self.say_model(model, *max, "Answer the question. Be exact and short. Say what you are not sure of.", question, &stop);
            if let Some(code) = halted() { data["error"] = code.into(); return keep("stopped", &data) }
            let one = match said { Ok(t) if !t.trim().is_empty() => json!({"model":model,"text":redact::redact(t.trim()),"ms":began.elapsed().as_millis() as i64}), Ok(_) => json!({"model":model,"error":"ANSWER_UNREADABLE"}), Err(code) => json!({"model":model,"error":code}) };
            if let Some(a) = data["answers"].as_array_mut() { a.push(one) }
        }
        let good: Vec<(String, String)> = data["answers"].as_array().into_iter().flatten().filter_map(|a| Some((a["model"].as_str()?.to_owned(), a["text"].as_str()?.to_owned()))).collect();
        data["now"] = Value::Null;
        if good.len() < 2 { data["error"] = "COUNCIL_TOO_FEW_ANSWERS".into(); return keep("failed", &data) }
        data["numbers"] = json!(numbers(&good.iter().map(|g| g.1.as_str()).collect::<Vec<_>>()));
        // The strongest one that answered compares; it does not learn which answer is its own.
        let judge = models.iter().find(|m| m.0 == good[0].0).cloned().unwrap_or_else(|| models[0].clone());
        data["now"] = judge.0.as_str().into();
        keep("running", &data);
        let room = judge.1.min(16_384) * 3 / 2 / good.len();
        let part = good.iter().any(|g| g.1.len() > room);
        let text = format!("Question: {}\n\n{}", files::clip(question, 4000), good.iter().enumerate().map(|(n, g)| format!("Answer {}:\n{}", (b'A' + n as u8) as char, files::clip(&g.1, room))).collect::<Vec<_>>().join("\n\n"));
        let began = Instant::now();
        let stop = || halted().or((began.elapsed().as_secs() > LONGEST).then_some("JOB_TOO_SLOW"));
        let strings = json!({"type":"array","items":{"type":"string"}});
        let compared = self.ask_model(&judge.0, judge.1, "Compare these answers to one question. agree: points all share. differ: points where they contradict, naming the letters. joint: the best short answer; say what stays unsure. Use the language of the question.", &text, &json!({"agree":strings,"differ":strings,"joint":{"type":"string"}}), &stop);
        if let Some(code) = halted() { data["error"] = code.into(); return keep("stopped", &data) }
        let list = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|t| !t.trim().is_empty()).take(12).map(|t| files::clip(&redact::redact(t), 600)).collect() };
        data["compared"] = match compared { Ok(v) => json!({"by":judge.0,"agree":list(&v["agree"]),"differ":list(&v["differ"]),"joint":files::clip(&redact::redact(v["joint"].as_str().unwrap_or("")), 8000),"part":part}), Err(code) => json!({"by":judge.0,"error":code}) };
        data["now"] = Value::Null;
        keep("done", &data)
    }
}
impl Assistant {
    pub(super) fn councils(&self) -> R<Value> {
        let able: Vec<Value> = match self.inner.models() { Ok(l) => l.iter().filter(|m| !super::meaning::reads_only(&m.name)).map(|m| json!({"name":m.name,"size":m.size})).collect(), Err(code) => return Err(code) };
        let mut rows = store::rows(&*self.inner.db()?, "SELECT id,name,state,data,created_ms FROM records WHERE kind='council' ORDER BY created_ms DESC,rowid DESC LIMIT 30", &[])?;
        let live = running();
        for r in &mut rows {
            work::unpack(r, "data");
            if r["state"] == "running" && !r["id"].as_str().is_some_and(|id| live.contains_key(id)) { r["state"] = "stopped".into(); r["data"]["error"] = "JOB_INTERRUPTED".into() }
        }
        Ok(json!({"models":able,"questions":rows}))
    }
    pub(super) fn ask_council(&self, question: &str, models: &[String]) -> R<Value> {
        (self.inner.fence)()?;
        let question = question.trim();
        if question.is_empty() || question.len() > 8000 { return Err("COUNCIL_REJECTED") }
        if models.iter().collect::<BTreeSet<_>>().len() != models.len() || !(2..=4).contains(&models.len()) { return Err("COUNCIL_NEEDS_MODELS") }
        // Installed here, able to answer, and without a remote part.
        let mut installed = self.inner.models()?;
        installed.sort_by_key(|m| std::cmp::Reverse(m.size));
        let mut chosen = Vec::new();
        for m in installed.iter().filter(|m| models.contains(&m.name)) {
            let (can, max) = self.inner.capabilities(&m.name)?;
            if !can.iter().any(|c| c == "completion") { return Err("MODEL_UNAVAILABLE") }
            chosen.push((m.name.clone(), max));
        }
        if chosen.len() != models.len() { return Err("MODEL_UNAVAILABLE") }
        let (id, cancel, now) = (store::id(), Arc::new(AtomicBool::new(false)), store::now_ms());
        {
            let mut live = running();
            if live.values().any(|c| !c.load(Ordering::SeqCst)) { return Err("JOB_RUNNING") }
            live.insert(id.clone(), cancel.clone());
        }
        let begin = || -> R<()> {
            store::exec(&*self.inner.db()?, "INSERT INTO records VALUES(?1,NULL,NULL,'council',?2,'running',?3,?4,?4)", &[&id, &files::clip(&redact::redact(question.lines().next().unwrap_or("")), 120), &json!({"question":redact::redact(question),"models":models,"answers":[]}).to_string(), &now])?;
            let (inner, id, question) = (self.inner.clone(), id.clone(), redact::redact(question));
            std::thread::Builder::new().name("dakzo-council".into()).spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inner.council(&id, &chosen, &question, &cancel)));
                running().remove(&id);
                (inner.emit)(json!({"type":"changed","conversation_id":null}));
            }).map(|_| ()).map_err(|_| "WORKER_START_FAILED")
        };
        if let Err(code) = begin() { running().remove(&id); return Err(code) }
        Ok(json!({"id":id}))
    }
    pub(super) fn stop_council(&self, id: &str) -> R<Value> { if let Some(c) = running().get(id) { c.store(true, Ordering::SeqCst) } Ok(Value::Null) }
    /// The owner's own judgement: which answer was best.
    pub(super) fn best_answer(&self, id: &str, model: &str) -> R<Value> {
        let db = self.inner.db()?;
        let mut r = load(&db, id)?;
        if !r["data"]["answers"].as_array().is_some_and(|a| a.iter().any(|a| a["model"] == model && a["text"].is_string())) { return Err("NOT_FOUND") }
        r["data"]["best"] = model.into();
        store::exec(&db, "UPDATE records SET data=?2 WHERE id=?1", &[&id, &r["data"].to_string()])?;
        Ok(Value::Null)
    }
    pub(super) fn forget_council(&self, id: &str) -> R<Value> {
        if running().contains_key(id) { return Err("JOB_RUNNING") }
        store::exec(&*self.inner.db()?, "DELETE FROM records WHERE id=?1 AND kind='council'", &[&id])?;
        Ok(Value::Null)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn only_numbers_that_an_answer_lacks_are_named() {
        assert_eq!(super::numbers(&["In 1998, 2,277 m.", "It is 2,277 m long, built 1996."]), ["1996", "1998"]);
        assert!(super::numbers(&["12 and 13", "13, 12"]).is_empty());
    }
}
