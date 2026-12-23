//! Most of the wait for a first answer is the AI model being read from the
//! disk. DAKZO starts that when the owner begins to type, sends no text for
//! it, and measures loading, reading and writing apart, so a slow disk is not
//! taken for a slow model.
use super::{chat_http, store::{self, R}, Assistant, Inner};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

fn key(model: &str) -> String { format!("speed:{model}") }
/// What Ollama says about its own answer, in milliseconds.
fn times(last: &Value) -> (i64, i64, i64) { let ms = |k: &str| last[k].as_i64().unwrap_or(0).max(0) / 1_000_000; (ms("load_duration"), ms("prompt_eval_duration"), ms("eval_duration")) }
pub(super) fn told(last: &Value) -> String {
    let (load, read, write) = times(last);
    if load + read + write == 0 { return String::new() }
    let s = |ms: i64| format!("{}.{} s", ms / 1000, ms % 1000 / 100);
    format!(" · loading {} · reading {} · writing {}", s(load), s(read), s(write))
}
/// Keeps the pace of recent answers; older ones fade.
pub(super) fn measured(db: &Connection, model: &str, last: &Value) -> R<()> {
    let ((_, _, ms), tokens) = (times(last), last["eval_count"].as_i64().unwrap_or(0));
    // A few words say nothing about the pace.
    if ms < 200 || tokens < 8 { return Ok(()) }
    let old: Value = store::setting(db, &key(model)).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let sum = |k: &str, new: i64| old[k].as_i64().unwrap_or(0) * 4 / 5 + new;
    store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key(model), &json!({"tokens":sum("tokens", tokens),"ms":sum("ms", ms)}).to_string()]).map(|_| ())
}
/// Tokens a second while writing, once enough is known.
pub(super) fn rate(db: &Connection, model: &str) -> Option<i64> {
    let v: Value = serde_json::from_str(&store::setting(db, &key(model))?).ok()?;
    let (tokens, ms) = (v["tokens"].as_i64()?, v["ms"].as_i64()?);
    (tokens >= 40 && ms > 0).then(|| tokens * 1000 / ms)
}
impl Inner {
    /// The context a chat asks for. Another size would load the model again.
    pub(super) fn context(&self, most: usize) -> usize { self.db().ok().and_then(|db| store::setting(&db, "context_tokens")).and_then(|v| v.parse().ok()).unwrap_or(8192usize).clamp(2048, 131_072).min(most) }
}
impl Assistant {
    /// Loads the model the next message will most likely use.
    pub(super) fn warm(&self, model: &str) -> R<Value> {
        (self.inner.fence)()?;
        let no = Ok(json!({"loading":null}));
        if self.inner.warming.load(std::sync::atomic::Ordering::SeqCst) || !self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty() || self.defer_background()?.is_some() { return no }
        let model: String = {
            let db = self.inner.db()?;
            if store::setting(&db, "warm").as_deref() == Some("0") { return no }
            if model.is_empty() { db.query_row("SELECT model FROM runs WHERE status='completed' AND model<>'' ORDER BY ended_ms DESC LIMIT 1", [], |r| r.get(0)).optional().map_err(store::db_err)?.unwrap_or_default() } else { model.into() }
        };
        if model.is_empty() || !self.inner.models()?.iter().any(|m| m.name == model) { return no }
        let context = self.inner.context(self.inner.capabilities(&model)?.1);
        if self.inner.warming.swap(true, std::sync::atomic::Ordering::SeqCst) { return no }
        let (inner, name) = (self.inner.clone(), model.clone());
        let started = std::thread::Builder::new().name("dakzo-warm".into()).spawn(move || {
            // Without messages Ollama only loads; nothing is asked or answered.
            let _ = chat_http::stream(inner.endpoint, &inner.paced(json!({"model":name,"messages":[],"stream":true,"keep_alive":inner.stay(&name),"options":{"num_ctx":context}})), &|| (inner.fence)().err(), &mut |_| {});
            inner.warming.store(false, std::sync::atomic::Ordering::SeqCst);
        });
        if started.is_err() { self.inner.warming.store(false, std::sync::atomic::Ordering::SeqCst); return no }
        Ok(json!({"loading":model}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loading_does_not_count_against_the_pace_of_a_model() {
        let b = super::super::services::Bench::new();
        let db = b.a.inner.db().unwrap();
        // As on a real laptop: long loading and reading, then normal writing.
        let last = json!({"load_duration":60_000_000_000i64,"prompt_eval_duration":50_000_000_000i64,"eval_duration":3_000_000_000i64,"eval_count":21});
        measured(&db, "m", &last).unwrap();
        assert_eq!(rate(&db, "m"), None, "too little to judge");
        for _ in 0..3 { measured(&db, "m", &last).unwrap() }
        assert_eq!((rate(&db, "m"), told(&last).as_str(), told(&json!({})).as_str()), (Some(6), " · loading 60.0 s · reading 50.0 s · writing 3.0 s", ""));
    }
}
