//! Which AI models are in memory. One is loaded when a task needs it, stays
//! for the next one as long as the owner likes, and goes at once when this
//! computer runs short of memory and nothing uses it. Only models that DAKZO
//! asked for are let go by themselves; another program may use the others.
use super::{chat_http, meaning, store::{self, R}, upkeep, Assistant, Inner};
use crate::model_http::{self, Route};
use serde_json::{json, Value};
use std::{sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant}};

const SHORT: u64 = 3 << 29; // 1.5 GB
impl Inner {
    /// How long Ollama should keep this model after the answer. Every request
    /// says the same, or a short side question would send away the model the
    /// next message needs. Not to be called while the database is held.
    pub(super) fn stay(&self, model: &str) -> String {
        self.ours.lock().unwrap_or_else(|e| e.into_inner()).insert(model.to_owned());
        let minutes = self.db().ok().and_then(|db| store::setting(&db, "keep_minutes")).filter(|v| ["2", "30", "60"].contains(&v.as_str())).unwrap_or_else(|| "10".into());
        format!("{minutes}m")
    }
    fn loaded(&self) -> R<Vec<Value>> {
        let v = model_http::request_at(self.endpoint, Route::Running, None, &AtomicBool::new(false), Instant::now() + Duration::from_secs(3), None).map_err(|f| f.code())?;
        let ours = self.ours.lock().unwrap_or_else(|e| e.into_inner());
        Ok(v["models"].as_array().into_iter().flatten().take(20).filter_map(|m| { let name = m["name"].as_str()?; Some(json!({"name":name,"size":m["size"].as_u64().unwrap_or(0),"ours":ours.contains(name),"answers":!meaning::reads_only(name)})) }).collect())
    }
    fn let_go(&self, model: &str) -> R<()> {
        // Without messages and without time to stay, Ollama only unloads.
        chat_http::stream(self.endpoint, &json!({"model":model,"messages":[],"stream":true,"keep_alive":0}), &|| None, &mut |_| {})?;
        self.ours.lock().unwrap_or_else(|e| e.into_inner()).remove(model);
        Ok(())
    }
    fn at_work(&self) -> bool { !self.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty() || self.warming.load(Ordering::SeqCst) || self.summing.load(Ordering::SeqCst) || self.reading.load(Ordering::SeqCst) || self.bench.lock().unwrap_or_else(|e| e.into_inner()).is_some() }
}
impl Assistant {
    pub(super) fn resident(&self) -> R<Value> { Ok(self.inner.loaded()?.into()) }
    /// The owner wants the memory back now.
    pub(super) fn unload(&self, model: &str) -> R<Value> {
        if self.inner.at_work() { return Err("TASKS_RUNNING") }
        if !self.inner.loaded()?.iter().any(|m| m["name"] == model && m["answers"] == true) { return Err("NOT_FOUND") }
        self.inner.let_go(model)?;
        self.resident()
    }
    pub(super) fn watch_memory(&self) { let _ = self.make_room(upkeep::machine().memory_free); }
    /// Returns how many models went.
    pub(super) fn make_room(&self, free: Option<u64>) -> R<usize> {
        if !free.is_some_and(|f| f < SHORT) || self.inner.ours.lock().unwrap_or_else(|e| e.into_inner()).is_empty() || self.inner.at_work() { return Ok(0) }
        let mut gone = 0;
        for m in self.inner.loaded()? {
            if m["ours"] == true && m["answers"] == true && !self.inner.at_work() && self.inner.let_go(m["name"].as_str().unwrap_or("")).is_ok() { gone += 1 }
        }
        Ok(gone)
    }
}
