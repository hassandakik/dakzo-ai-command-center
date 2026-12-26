//! The real cloud AIs: Groq, Claude, ChatGPT, Grok, DeepSeek and Gemini, each with a key the owner made
//! there. A key is checked by asking about the model, which carries no text.
//! After that only texts leave that the owner approved word for word, for this
//! one service and this one model. All but Groq cost money, so before
//! each question the most it can cost is taken off the monthly limit, and only
//! afterwards replaced by what was really used.
//!
//! No other model takes over a declined question: that would be neither the
//! model nor the price the owner approved.
use super::{cloud::{self, Answer, Call, Provider, Wire}, files, ledger, permissions, store::{self, R}, web, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::cell::RefCell;

#[derive(PartialEq, Clone, Copy)]
enum Speech { Messages, Completions, Gemini }
/// Prices are billionths of a dollar for one token: 4_000 is $4 for a million.
/// `longest`: the most tokens it can write, thinking included.
/// `long`: a question above so many tokens costs these prices instead.
/// `grade`: 1 for small work, 2 for most, 3 for the hardest. That is DAKZO's own
/// estimate from what the makers say; the owner's ratings move it.
/// `sees`: takes pictures, by the documents of its maker.
pub(super) struct Model { pub id: &'static str, name: &'static str, read: i64, write: i64, longest: i64, long: Option<(i64, i64, i64)>, grade: u8, sees: bool }
pub(super) struct Service { pub id: &'static str, name: &'static str, home: &'static str, slot: &'static str, room: usize, speech: Speech, models: &'static [Model] }
/// When the prices below were read from the lists of the makers.
const PRICES_FROM: &str = "2026-12-25";
const LONGEST: i64 = 16_000;
/// More tokens than any of them counts for a picture of the size DAKZO lets through.
const PICTURE: i64 = 8_000;
/// Questions that may be on their way at once: in all, and to one service.
const LANES: usize = 4;
const EACH: usize = 2;
/// A longer pause than this is not waited for.
const PATIENCE: i64 = 120_000;
const DOLLAR: i64 = 1_000_000_000;
const FIRST_LIMIT: i64 = 5;
/// The first model of a service is the one it starts with.
pub(super) const ALL: &[Service] = &[
    // The free plan of Groq counts question and answer together, a few thousand tokens a minute.
    Service { id: "groq", name: "Groq", home: "https://api.groq.com/openai/v1/", slot: "cloud:groq", room: 16_000, speech: Speech::Completions, models: &[Model { id: "openai/gpt-oss-120b", name: "gpt-oss-120b", read: 0, write: 0, longest: LONGEST, long: None, grade: 2, sees: false }] },
    Service { id: "claude", name: "Claude", home: "https://api.anthropic.com/v1/", slot: "cloud:claude", room: 100_000, speech: Speech::Messages, models: &[
        Model { id: "claude-opus-5-6", name: "Claude Opus 5.6", read: 4_000, write: 20_000, longest: LONGEST, long: None, grade: 3, sees: true },
        Model { id: "claude-sonnet-5-6", name: "Claude Sonnet 5.6", read: 2_000, write: 10_000, longest: LONGEST, long: None, grade: 2, sees: true },
        Model { id: "claude-haiku-5-5", name: "Claude Haiku 5.5", read: 100, write: 500, longest: LONGEST, long: Some((100_000, 500, 2_500)), grade: 1, sees: true },
    ] },
    // OpenAI may bill a question as written to its cache, which costs a quarter more; that is in these prices.
    Service { id: "chatgpt", name: "ChatGPT", home: "https://api.openai.com/v1/", slot: "cloud:chatgpt", room: 100_000, speech: Speech::Completions, models: &[
        Model { id: "gpt-6.2-sol", name: "GPT-6.2 Sol", read: 2_500, write: 10_000, longest: LONGEST, long: Some((272_000, 5_000, 15_000)), grade: 3, sees: true },
        Model { id: "gpt-6.3-astra", name: "GPT-6.3 Astra", read: 10_000, write: 40_000, longest: LONGEST, long: Some((272_000, 20_000, 60_000)), grade: 3, sees: true },
        Model { id: "gpt-6-luna", name: "GPT-6 Luna", read: 125, write: 500, longest: LONGEST, long: Some((272_000, 250, 750)), grade: 1, sees: true },
    ] },
    // xAI's documents name api.x.ai and no other address for its keys.
    // Grok limits only the visible answer, not the thinking. 4.3 can answer without
    // thinking; for 4.7 only its whole room of 500,000 tokens is a sure limit.
    Service { id: "grok", name: "Grok (xAI)", home: "https://api.x.ai/v1/", slot: "cloud:grok", room: 100_000, speech: Speech::Completions, models: &[
        Model { id: "grok-4.3", name: "Grok 4.3", read: 1_250, write: 2_500, longest: LONGEST, long: Some((199_999, 2_500, 5_000)), grade: 2, sees: true },
        Model { id: "grok-4.7", name: "Grok 4.7", read: 2_000, write: 6_000, longest: 500_000, long: Some((199_999, 4_000, 12_000)), grade: 3, sees: true },
    ] },
    // The prices of the busy hours; at other times DeepSeek takes half.
    Service { id: "deepseek", name: "DeepSeek", home: "https://api.deepseek.com/", slot: "cloud:deepseek", room: 100_000, speech: Speech::Completions, models: &[
        Model { id: "deepseek-v4-pro", name: "DeepSeek V4 Pro", read: 1_320, write: 3_960, longest: 32_000, long: None, grade: 2, sees: false },
        Model { id: "deepseek-flash", name: "DeepSeek Flash", read: 300, write: 1_200, longest: 32_000, long: None, grade: 1, sees: false },
    ] },
    // Counted with the paid prices, also where the free plan would cost nothing.
    // Google's limit for an answer includes the thinking.
    Service { id: "gemini", name: "Gemini", home: "https://generativelanguage.googleapis.com/v1beta/", slot: "cloud:gemini", room: 100_000, speech: Speech::Gemini, models: &[
        Model { id: "gemini-helium", name: "Gemini Helium", read: 1_500, write: 7_500, longest: LONGEST, long: None, grade: 2, sees: true },
        Model { id: "gemini-4-neon", name: "Gemini Neon", read: 3_000, write: 15_000, longest: LONGEST, long: None, grade: 3, sees: true },
        Model { id: "gemini-4-carbon", name: "Gemini Carbon", read: 4_000, write: 20_000, longest: LONGEST, long: None, grade: 3, sees: true },
    ] },
];
fn service(id: &str) -> R<&'static Service> { ALL.iter().find(|s| s.id == id).ok_or("NOT_FOUND") }
impl Model {
    fn cost(&self, read: i64, written: i64) -> i64 {
        let (r, w) = match self.long { Some((above, r, w)) if read > above => (r, w), _ => (self.read, self.write) };
        read.max(0).saturating_mul(r).saturating_add(written.max(0).saturating_mul(w))
    }
    /// The most a question can cost. A token is at least one byte, and the answer is cut at its longest.
    fn most(&self, text: &str) -> i64 { self.most_with(text, 0) }
    fn most_with(&self, text: &str, pictures: usize) -> i64 { self.cost((text.len() + 1200) as i64 + pictures as i64 * PICTURE, self.longest) }
}
/// One service with the model the owner approved.
struct To<'a> { s: &'static Service, m: &'static Model, pictures: &'a [Picture] }
/// A picture the owner saw and approved, already checked and without hidden data.
pub(super) struct Picture { pub data: String, pub sha: String }
const PICTURE_KIND: &str = "image/jpeg";
impl Provider for To<'_> {
    fn id(&self) -> &'static str { self.s.id }
    fn sign_in(&self) -> &'static str { "authorization" }
    fn room(&self) -> usize { self.s.room }
    fn can(&self) -> &'static [&'static str] { &["text", "code"] }
    fn call(&self, system: &str, text: &str) -> Call {
        let with = !self.pictures.is_empty();
        // Without a picture the question stays a plain text.
        let parts = |picture: &dyn Fn(&Picture) -> Value, words: Value| -> Value { if with { self.pictures.iter().map(picture).chain([words]).collect() } else { text.into() } };
        let both = json!([{"role":"system","content":system},{"role":"user","content":parts(&|p| json!({"type":"image_url","image_url":{"url":format!("data:{PICTURE_KIND};base64,{}", p.data),"detail":"high"}}), json!({"type":"text","text":text}))}]);
        let shown = parts(&|p| json!({"type":"image","source":{"type":"base64","media_type":PICTURE_KIND,"data":p.data}}), json!({"type":"text","text":text}));
        let seen: Vec<Value> = self.pictures.iter().map(|p| json!({"inlineData":{"mimeType":PICTURE_KIND,"data":p.data}})).chain([json!({"text":text})]).collect();
        let (path, body) = match (self.s.id, self.s.speech) {
            (_, Speech::Gemini) => return Call { path: format!("models/{}:generateContent", self.m.id), headers: vec![], body: json!({"systemInstruction":{"parts":[{"text":system}]},"contents":[{"role":"user","parts":seen}],"generationConfig":{"maxOutputTokens":self.m.longest,"thinkingConfig":{"thinkingLevel":"medium"}}}) },
            (_, Speech::Messages) => ("messages", json!({"model":self.m.id,"max_tokens":LONGEST,"output_config":{"effort":"medium"},"system":system,"messages":[{"role":"user","content":shown}]})),
            ("groq", _) => ("chat/completions", json!({"model":self.m.id,"max_completion_tokens":3000,"reasoning_effort":"low","include_reasoning":false,"messages":both})),
            ("grok", _) => ("chat/completions", json!({"model":self.m.id,"max_completion_tokens":LONGEST,"reasoning_effort":if self.m.id == "grok-4.3" { "none" } else { "medium" },"messages":both})),
            ("deepseek", _) => ("chat/completions", json!({"model":self.m.id,"max_tokens":self.m.longest,"thinking":{"type":"enabled"},"reasoning_effort":"high","messages":both})),
            _ => ("chat/completions", json!({"model":self.m.id,"max_completion_tokens":LONGEST,"reasoning_effort":"medium","store":false,"messages":both})),
        };
        Call { path: path.into(), headers: vec![], body }
    }
    fn read(&self, a: &Value) -> Option<Answer> { match self.s.speech { Speech::Messages => cloud::message(a), Speech::Completions => cloud::completion(a), Speech::Gemini => cloud::candidate(a) } }
}
/// The way out. The key is only in the header and in no error, record or log.
struct Net { home: &'static str, key: String }
impl Wire for Net { fn send(&self, _: &dyn Provider, call: &Call) -> R<(u16, Value)> { web::keyed(&format!("{}{}", self.home, call.path), &self.key, Some(&call.body)) } }
/// Remembers what came back, to know what it cost.
struct Meter<'a> { wire: &'a dyn Wire, back: RefCell<Option<R<(u16, Value)>>> }
impl Wire for Meter<'_> { fn send(&self, p: &dyn Provider, call: &Call) -> R<(u16, Value)> { let r = self.wire.send(p, call); *self.back.borrow_mut() = Some(r.clone()); r } }
impl Meter<'_> {
    /// The pause a busy service asked for by itself.
    fn told(&self) -> Option<i64> { match &*self.back.borrow() { Some(Ok((429, v))) if v["retry_after"].is_number() => Some(pause(v, 0)), _ => None } }
    fn pause(&self, tries: i64) -> i64 { match &*self.back.borrow() { Some(Ok((_, v))) => pause(v, tries), _ => pause(&Value::Null, tries) } }
    /// What was used; where that is not certain, the most it can have been.
    fn cost(&self, m: &Model, most: i64) -> i64 {
        let back = self.back.borrow();
        // Grok names the price itself, in ten-billionths of a dollar, also for a text it declined.
        if let Some(t) = back.as_ref().and_then(|b| b.as_ref().ok()).and_then(|(_, v)| v["usage"]["cost_in_usd_ticks"].as_i64()).filter(|t| *t > 0) { return t.saturating_add(9) / 10 }
        match &*back {
            Some(Ok((200..=299, v))) if v["usageMetadata"].is_object() => {
                let u = &v["usageMetadata"];
                let n = |k: &str| u[k].as_i64().unwrap_or(0);
                match u["promptTokenCount"].as_i64() { Some(r) => m.cost(r, (n("candidatesTokenCount") + n("thoughtsTokenCount")).max(n("totalTokenCount") - r)), None => most }
            }
            Some(Ok((200..=299, v))) => {
                let u = &v["usage"];
                let n = |a: &str, b: &str| u[a].as_i64().or(u[b].as_i64());
                match (n("input_tokens", "prompt_tokens"), n("output_tokens", "completion_tokens")) { // Some count the thinking only in the total.
                    (Some(r), Some(w)) => m.cost(r, w.max(u["total_tokens"].as_i64().unwrap_or(0) - r)), _ => most }
            }
            Some(Err("CLOUD_UNSURE")) => most,
            _ => 0,
        }
    }
}

fn shaped(id: &str, key: &str) -> R<()> {
    let plain = |r: &str| (20..300).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric() || (id != "groq" && matches!(c, '-' | '_')));
    let (ok, why) = match id {
        "groq" => (key.strip_prefix("gsk_").is_some_and(plain), "CLOUD_KEY_SHAPE"),
        // A key for managing the account can do far more than ask questions.
        "claude" => (key.strip_prefix("sk-ant-").is_some_and(|r| !r.starts_with("admin") && plain(r)), "CLOUD_KEY_SHAPE_CLAUDE"),
        "grok" => (key.strip_prefix("xai-").is_some_and(plain), "CLOUD_KEY_SHAPE_GROK"),
        "gemini" => (web::gemini(key), "CLOUD_KEY_SHAPE_GEMINI"),
        // These two look alike, and a key must not end up at the other company.
        "deepseek" => (web::deepseek(key), "CLOUD_KEY_SHAPE_DEEPSEEK"),
        _ => (key.strip_prefix("sk-").is_some_and(|r| !r.starts_with("ant-") && !r.starts_with("admin") && plain(r)) && !web::deepseek(key), "CLOUD_KEY_SHAPE_CHATGPT"),
    };
    if ok { Ok(()) } else { Err(why) }
}
/// Whether the service knows the key and still offers the model.
fn check(answer: R<(u16, Value)>, model: &str) -> R<()> {
    match answer.map_err(|_| "CLOUD_NOT_REACHABLE")? {
        (200, v) => if v["id"] == model || v["name"].as_str().and_then(|n| n.strip_prefix("models/")) == Some(model) || v["data"].as_array().is_some_and(|l| l.iter().any(|m| m["id"] == model)) { Ok(()) } else { Err("CLOUD_MODEL_GONE") },
        (code, v) if cloud::no_credit(code, &v) => Err("CLOUD_NO_CREDIT"),
        (code, v) if cloud::bad_key(code, &v) => Err("CLOUD_KEY_REFUSED"),
        (404, _) => Err("CLOUD_MODEL_GONE"),
        (429, _) => Err("CLOUD_LIMIT_REACHED"),
        _ => Err("CLOUD_NOT_REACHABLE"),
    }
}
fn question(s: &Service, model: &str) -> String { if matches!(s.id, "groq" | "grok" | "deepseek") { format!("{}models", s.home) } else { format!("{}models/{model}", s.home) } }

fn put(db: &Connection, key: &str, value: &str) -> R<()> { store::exec(db, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key, &value]).map(|_| ()) }
fn chosen(db: &Connection, s: &'static Service) -> &'static Model { let id = store::setting(db, &format!("cloud_model_{}", s.id)); s.models.iter().find(|m| Some(m.id) == id.as_deref()).unwrap_or(&s.models[0]) }
/// What DAKZO may spend in a month, for all services together.
pub(super) fn limit(db: &Connection) -> i64 { store::setting(db, "cloud_limit").and_then(|t| t.parse().ok()).unwrap_or(FIRST_LIMIT) * DOLLAR }
fn month(db: &Connection, now: i64) -> R<String> { Ok(store::row(db, "SELECT strftime('%Y-%m',?1/1000,'unixepoch') AS m", &[&now])?["m"].as_str().unwrap_or("").to_owned()) }
fn book(db: &Connection) -> Value { store::setting(db, "cloud_spent").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({})) }
pub(super) fn spent(db: &Connection, now: i64) -> R<i64> { Ok(book(db)[month(db, now)?].as_object().map_or(0, |o| o.values().filter_map(Value::as_i64).sum())) }
/// The same sums once more by project; an empty name stands for none.
fn projects(db: &Connection) -> Value { store::setting(db, "cloud_spent_projects").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({})) }
fn spend(db: &Connection, month: &str, project: &str, id: &str, more: i64) -> R<()> {
    let mut b = book(db);
    let was = b[month][id].as_i64().unwrap_or(0);
    b[month][id] = (was + more).max(0).into();
    let mut p = projects(db);
    let was = p[month][project][id].as_i64().unwrap_or(0);
    p[month][project][id] = (was + more).max(0).into();
    let t = db.unchecked_transaction().map_err(store::db_err)?;
    put(&t, "cloud_spent", &b.to_string())?;
    put(&t, "cloud_spent_projects", &p.to_string())?;
    t.commit().map_err(store::db_err)
}
/// Four fifths of the limit are used: one word about it, once for this limit and month.
fn near(spent: i64, limit: i64) -> bool { limit > 0 && spent.saturating_mul(5) >= limit.saturating_mul(4) }
fn warn(db: &Connection, now: i64) -> R<()> {
    let (s, l) = (spent(db, now)?, limit(db));
    let mark = format!("{} {l}", month(db, now)?);
    if !near(s, l) || store::setting(db, "cloud_warned").as_deref() == Some(&mark) { return Ok(()) }
    put(db, "cloud_warned", &mark)?;
    store::notify(db, "warning", "Cloud AI has almost reached your monthly limit", &format!("${:.2} / ${:.2}", s as f64 / DOLLAR as f64, l as f64 / DOLLAR as f64), None)
}
/// The most each service would cost for this text, with the model chosen now.
pub(super) fn costs(db: &Connection, text: &str) -> Value { ALL.iter().map(|s| (s.id.to_owned(), json!(chosen(db, s).most(text)))).collect::<serde_json::Map<_, _>>().into() }

/// Who gets a question: `(service, model, most it can cost)`.
pub(super) fn recipients(db: &Connection, open: &[&'static str], wanted: &[String], text: &str) -> R<Vec<(&'static str, &'static str, i64)>> {
    if open.is_empty() { return if wanted.is_empty() { Ok(vec![]) } else { Err("CLOUD_TARGET_CHANGED") } }
    let ids: Vec<&str> = if wanted.is_empty() && open.len() == 1 { open.to_vec() } else { wanted.iter().map(String::as_str).collect() };
    if ids.is_empty() { return Err("CLOUD_PICK") }
    let mut out: Vec<(&'static str, &'static str, i64)> = vec![];
    for id in ids {
        let s = service(id)?;
        if !open.contains(&s.id) { return Err("CLOUD_TARGET_CHANGED") }
        if text.chars().count() > s.room { return Err("CLOUD_TOO_LARGE") }
        let m = chosen(db, s);
        if !out.iter().any(|o| o.0 == s.id) { out.push((s.id, m.id, m.most(text))) }
    }
    let most: i64 = out.iter().map(|o| o.2).sum();
    if most > 0 && spent(db, store::now_ms())? + most > limit(db) { return Err("CLOUD_BUDGET") }
    Ok(out)
}

/// A text the owner approved a moment ago, for one service and one model.
pub(super) struct Once { pub to: String, pub model: String, pub system: &'static str, pub text: String, pub digest: String, pub project: String, pub pictures: Vec<Picture> }
/// Stands in for a service while none is connected. Nothing leaves.
pub(super) const TRIAL: &str = "simulated";
/// Opens the way to a service, with its key.
pub(super) type Way = std::sync::Arc<dyn Fn(&'static Service) -> Option<Box<dyn Wire>> + Send + Sync>;
/// What is known before one text goes to one service: its model and the most it can cost.
/// `model`: another one than the chosen one, for this text only.
pub(super) fn offer(db: &Connection, open: &[&'static str], to: &str, model: Option<&str>, text: &str, pictures: usize) -> R<Value> {
    if to == TRIAL { return if pictures > 0 { Err("CLOUD_BLIND") } else if open.is_empty() { Ok(json!({"model":"","model_name":"","most":0,"room":400_000})) } else { Err("CLOUD_TARGET_CHANGED") } }
    let s = service(to)?;
    if !open.contains(&s.id) { return Err("CLOUD_TARGET_CHANGED") }
    let m = match model { Some(id) => s.models.iter().find(|m| m.id == id).ok_or("NOT_FOUND")?, None => chosen(db, s) };
    if pictures > 0 && !m.sees { return Err("CLOUD_BLIND") }
    Ok(json!({"model":m.id,"model_name":m.name,"most":m.most_with(text, pictures),"room":s.room}))
}
/// One model that could answer now: what it is good for and the most it would cost.
pub(super) struct Able { pub to: &'static str, pub name: &'static str, pub model: &'static str, pub model_name: &'static str, pub grade: u8, pub most: i64, pub sees: bool, pub fits: bool, pub chosen: bool }
pub(super) fn able(db: &Connection, open: &[&'static str], text: &str, pictures: usize) -> R<Vec<Able>> {
    let left = limit(db) - spent(db, store::now_ms())?;
    Ok(ALL.iter().filter(|s| open.contains(&s.id)).flat_map(|s| s.models.iter().map(move |m| (s, m))).map(|(s, m)| {
        let most = m.most_with(text, pictures);
        Able { to: s.id, name: s.name, model: m.id, model_name: m.name, grade: m.grade, most, sees: m.sees, fits: text.chars().count() <= s.room && (most == 0 || most <= left), chosen: chosen(db, s).id == m.id }
    }).collect())
}
pub(super) fn room(to: &str) -> R<usize> { if to == TRIAL { Ok(400_000) } else { Ok(service(to)?.room) } }
/// A service or its model by the names the owner knows.
pub(super) fn named(to: &str, model: &str) -> (String, String) { match service(to) { Ok(s) => (s.name.into(), s.models.iter().find(|m| m.id == model).map_or(model, |m| m.name).into()), Err(_) => (to.into(), model.into()) } }

/// What is on its way now, and services that asked for a pause.
#[derive(Default)]
pub(super) struct Lanes { busy: std::collections::HashMap<String, usize>, until: std::collections::HashMap<String, i64>, /* Reserved for answers on their way; part of it comes back. */ held: i64 }
/// How many may go at once. Waiting for an answer needs little, but a small
/// computer, a low battery or a nearly used limit is no time for many.
fn wide(tight: bool, near: bool, free: usize) -> usize { if near { 1 } else if tight { free.min(2) } else { free } }
/// Held while a text is with a service.
struct Lane<'a> { inner: &'a super::Inner, to: String }
impl Drop for Lane<'_> { fn drop(&mut self) { let mut l = self.inner.lanes.lock().unwrap_or_else(|e| e.into_inner()); if let Some(n) = l.busy.get_mut(&self.to) { *n = n.saturating_sub(1) } } }
/// How long a busy service wants to be left alone, in thousandths of a second.
fn pause(answer: &Value, tries: i64) -> i64 { answer["retry_after"].as_f64().filter(|s| (0.0..86_400.0).contains(s)).map_or(20_000 * (tries + 1), |s| (s * 1000.0) as i64) }
impl super::Inner {
    /// Memory, battery and processor are short right now.
    pub(super) fn strained(&self) -> bool {
        let (m, used) = (self.machine(), self.load.lock().unwrap_or_else(|e| e.into_inner()).used);
        m.memory_free.is_some_and(|f| f < 3 << 29) || m.plugged == Some(false) && m.battery.is_some_and(|b| b < 20) || used.is_some_and(|u| u >= 90)
    }
    pub(super) fn wide(&self) -> usize {
        let tight = self.strained();
        self.db().map_or(1, |db| wide(tight, spent(&db, store::now_ms()).is_ok_and(|s| near(s, limit(&db))), LANES))
    }
    fn lane(&self, to: &str, wide: usize) -> Option<Lane<'_>> {
        let mut l = self.lanes.lock().unwrap_or_else(|e| e.into_inner());
        let all: usize = l.busy.values().sum();
        // The free plan of Groq counts so little a minute that two would only disturb each other.
        if all >= wide || l.busy.get(to).is_some_and(|n| *n >= if to == "groq" { 1 } else { EACH }) || l.until.get(to).is_some_and(|t| *t > store::now_ms()) { return None }
        *l.busy.entry(to.to_owned()).or_default() += 1;
        Some(Lane { inner: self, to: to.to_owned() })
    }
    fn hold(&self, most: i64) { self.lanes.lock().unwrap_or_else(|e| e.into_inner()).held += most }
    fn held(&self) -> i64 { self.lanes.lock().unwrap_or_else(|e| e.into_inner()).held }
    fn paused(&self, to: &str) -> i64 { self.lanes.lock().unwrap_or_else(|e| e.into_inner()).until.get(to).map_or(0, |t| (t - store::now_ms()).max(0)) }
    fn rest(&self, to: &str, ms: i64) { self.lanes.lock().unwrap_or_else(|e| e.into_inner()).until.insert(to.to_owned(), store::now_ms() + ms); }
}

impl Assistant {
    /// The real way out. Tests give their own and never use the network.
    pub(super) fn door(&self) -> Way {
        let me = Assistant { inner: self.inner.clone() };
        std::sync::Arc::new(move |s| if cfg!(test) { None } else { me.keys().secret(s.slot, None).map(|key| Box::new(Net { home: s.home, key }) as Box<dyn Wire>) })
    }
    /// Sends one text now and waits for the answer. `stop` counts only until it leaves:
    /// afterwards the answer is awaited, because it is paid for. A service that is
    /// busy took nothing, so the same text waits as long as it asks and goes again.
    pub(super) fn online_once(&self, o: &Once, way: &Way, stop: &dyn Fn() -> Option<&'static str>) -> (R<Answer>, i64) {
        let mut tries = 0;
        loop {
            let room = std::cell::Cell::new(false);
            let (end, cost, busy) = self.online_try(o, way, stop, tries, &room);
            // Only what others have reserved is in the way: wait for what they give back.
            if room.get() { std::thread::sleep(std::time::Duration::from_millis(100)); continue }
            tries += 1;
            if end.as_ref().err() != Some(&"CLOUD_LIMIT_REACHED") || !busy || tries > 2 || self.inner.paused(&o.to) > PATIENCE { return (end, cost) }
        }
    }
    /// One try. The last part says whether the service was asked and too busy.
    fn online_try(&self, o: &Once, way: &Way, stop: &dyn Fn() -> Option<&'static str>, tries: i64, room: &std::cell::Cell<bool>) -> (R<Answer>, i64, bool) {
        let _one = loop {
            if let Some(why) = stop().or((self.inner.fence)().err()) { return (Err(why), 0, false) }
            if self.inner.paused(&o.to) > PATIENCE { return (Err("CLOUD_LIMIT_REACHED"), 0, false) }
            match self.inner.lane(&o.to, self.inner.wide()) { Some(l) => break l, None => std::thread::sleep(std::time::Duration::from_millis(100)) }
        };
        let before = || -> R<Option<(To<'_>, i64, String)>> {
            if let Some(why) = stop() { return Err(why) }
            let open = self.online();
            let db = self.inner.db()?;
            permissions::need(&db, "cloud")?;
            if files::sha(o.text.as_bytes()) != o.digest { return Err("SHARE_CHANGED") }
            if o.to == TRIAL {
                if !open.is_empty() { return Err("CLOUD_TARGET_CHANGED") }
                ledger::add(&self.inner, &db, "cloud", "Gave approved text to a simulated cloud AI", &o.digest)?;
                permissions::used(&db, "cloud")?;
                return Ok(None);
            }
            let s = service(&o.to)?;
            let to = To { s, m: s.models.iter().find(|m| m.id == o.model).filter(|_| open.contains(&s.id)).ok_or("CLOUD_TARGET_CHANGED")?, pictures: &o.pictures };
            if !o.pictures.is_empty() && !to.m.sees { return Err("CLOUD_BLIND") }
            let (most, now) = (to.m.most_with(&o.text, o.pictures.len()), store::now_ms());
            let used = spent(&db, now)?;
            if most > 0 && used + most > limit(&db) { room.set(used - self.inner.held() + most <= limit(&db)); return Err("CLOUD_BUDGET") }
            let month = month(&db, now)?;
            ledger::add(&self.inner, &db, "cloud", &format!("Sent approved text to {}", s.name), &o.digest)?;
            permissions::used(&db, "cloud")?;
            spend(&db, &month, &o.project, s.id, most)?;
            self.inner.hold(most);
            Ok(Some((to, most, month)))
        };
        match before() {
            Err(why) => (Err(why), 0, false),
            Ok(None) => (self.inner.db().and_then(|db| cloud::pretend(&db, o.system, &o.text)), 0, false),
            Ok(Some((to, most, month))) => {
                // The key may have been taken back a moment ago.
                let (end, cost) = match way(to.s).filter(|_| self.online().contains(&to.s.id)) {
                    Some(wire) => { let m = Meter { wire: &*wire, back: RefCell::new(None) }; let end = cloud::ask_as(&to, &m, o.system, &o.text); let cost = m.cost(to.m, most); if end == Err("CLOUD_LIMIT_REACHED") { self.inner.rest(to.s.id, m.pause(tries)) } (end, cost) }
                    None => (Err("CLOUD_TARGET_CHANGED"), 0),
                };
                let settled = self.inner.db().and_then(|db| { let end = spend(&db, &month, &o.project, to.s.id, cost - most); self.inner.hold(-most); end?; warn(&db, store::now_ms()) });
                let busy = end == Err("CLOUD_LIMIT_REACHED");
                (settled.and(end), cost, busy)
            }
        }
    }
    /// All services and what they cost, without a project.
    pub(super) fn online_accounts(&self) -> R<Value> {
        let (open, wide) = (self.online(), self.inner.wide());
        let on_way: usize = self.inner.lanes.lock().unwrap_or_else(|e| e.into_inner()).busy.values().sum();
        let db = self.inner.db()?;
        let now = store::now_ms();
        let names: std::collections::HashMap<String, String> = store::rows(&db, "SELECT id,name FROM projects", &[])?.iter().filter_map(|r| Some((r["id"].as_str()?.to_owned(), r["name"].as_str()?.to_owned()))).collect();
        let by = |list: &Value| -> Vec<Value> { list.as_object().into_iter().flatten().filter_map(|(id, n)| n.as_i64().filter(|n| *n > 0).map(|n| json!({"id":id,"name":named(id, "").0,"cost":n}))).collect() };
        let (book, projects, month) = (book(&db), projects(&db), month(&db, now)?);
        let mut each: Vec<Value> = projects[&month].as_object().into_iter().flatten().filter_map(|(p, n)| { let s = by(n); let sum: i64 = s.iter().filter_map(|x| x["cost"].as_i64()).sum(); (sum > 0).then(|| json!({"project_id":p,"name":names.get(p),"cost":sum,"services":s})) }).collect();
        each.sort_by_key(|x| std::cmp::Reverse(x["cost"].as_i64()));
        let mut months: Vec<Value> = book.as_object().into_iter().flatten().map(|(m, n)| json!({"month":m,"cost":n.as_object().into_iter().flatten().filter_map(|x| x.1.as_i64()).sum::<i64>()})).collect();
        months.sort_by(|a, b| b["month"].as_str().cmp(&a["month"].as_str()));
        months.truncate(6);
        Ok(json!({"on":permissions::on(&db, "cloud"),"connected":!open.is_empty(),"online":self.online_state(&open, &db)?,"month":month,"by_service":by(&book[&month]),"by_project":each,"months":months,"near":near(spent(&db, now)?, limit(&db)),"wide":wide,"on_way":on_way,"advice":store::setting(&db, "cloud_advice").as_deref() != Some("0")}))
    }
    pub(super) fn online(&self) -> Vec<&'static str> { let k = self.keys(); ALL.iter().filter(|s| k.secret(s.slot, None).is_some()).map(|s| s.id).collect() }
    pub(super) fn online_state(&self, open: &[&str], db: &Connection) -> R<Value> {
        Ok(json!({"limit":limit(db),"spent":spent(db, store::now_ms())?,"prices_from":PRICES_FROM,"services":ALL.iter().map(|s| json!({"id":s.id,"name":s.name,"connected":open.contains(&s.id),"model":chosen(db, s).id,"room":s.room,
            "models":s.models.iter().map(|m| json!({"id":m.id,"name":m.name,"read":m.read,"write":m.write,"sees":m.sees})).collect::<Vec<_>>()})).collect::<Vec<_>>()}))
    }
    pub(super) fn online_connect(&self, id: &str, key: &str) -> R<Value> { self.online_connect_by(id, key, &|url, k| web::keyed(url, k, None)) }
    pub(super) fn online_connect_by(&self, id: &str, key: &str, look: &dyn Fn(&str, &str) -> R<(u16, Value)>) -> R<Value> {
        (self.inner.fence)()?;
        let (s, key) = (service(id)?, key.trim());
        shaped(id, key)?;
        let model = { let db = self.inner.db()?; permissions::need(&db, "cloud")?; chosen(&db, s).id };
        check(look(&question(s, model), key), model)?;
        (self.inner.fence)()?;
        self.keys().set_secret(s.slot, None, key)?;
        ledger::add(&self.inner, &*self.inner.db()?, "cloud", &format!("Connected {} as a cloud AI", s.name), model)?;
        Ok(json!({"connected":true}))
    }
    pub(super) fn online_disconnect(&self, id: &str) -> R<Value> {
        let s = service(id)?;
        self.keys().forget(s.slot)?;
        ledger::add(&self.inner, &*self.inner.db()?, "cloud", &format!("Disconnected {}", s.name), "")?;
        Ok(json!({"connected":false}))
    }
    /// Another model for the next questions. What is approved keeps its model.
    pub(super) fn online_model(&self, id: &str, model: &str) -> R<Value> {
        let s = service(id)?;
        if !s.models.iter().any(|m| m.id == model) { return Err("NOT_FOUND") }
        let db = self.inner.db()?;
        put(&db, &format!("cloud_model_{id}"), model)?;
        ledger::add(&self.inner, &db, "cloud", "Chose a cloud model", model)?;
        Ok(Value::Null)
    }
    pub(super) fn online_limit(&self, dollars: i64) -> R<Value> {
        if !(0..=1000).contains(&dollars) { return Err("CLOUD_LIMIT_RANGE") }
        {
            let db = self.inner.db()?;
            put(&db, "cloud_limit", &dollars.to_string())?;
            ledger::add(&self.inner, &db, "cloud", "Changed the monthly limit for cloud AI", &format!("${dollars}"))?;
            store::exec(&db, "UPDATE records SET data=json_set(data,'$.next_ms',0) WHERE kind='cloud_task' AND state='waiting'", &[])?;
        }
        self.cloud_tick(store::now_ms())?;
        Ok(Value::Null)
    }
    /// Sends in the background, so that nothing waits for the network.
    pub(super) fn online_later(&self) {
        // Tests give their own way out and never use the network.
        if cfg!(test) { return }
        let me = Assistant { inner: self.inner.clone() };
        std::thread::spawn(move || { let keys = me.keys(); let _ = me.online_send(store::now_ms(), &|s| keys.secret(s.slot, None).map(|key| Box::new(Net { home: s.home, key }) as Box<dyn Wire>)); });
    }
    fn online_send(&self, now: i64, way: &dyn Fn(&'static Service) -> Option<Box<dyn Wire>>) -> R<()> {
        // One at a time: what is being sent now must not look like cut off.
        let Ok(_one) = self.inner.sending.try_lock() else { return Ok(()) };
        cloud::cut_off(&*self.inner.db()?)?;
        // A service that is busy is left alone for the rest of this round.
        let mut busy: Vec<(&str, &str)> = vec![];
        for _ in 0..20 {
            (self.inner.fence)()?;
            let (open, wide) = (self.online(), self.inner.wide());
            let (id, name, mut d, to, most, month, project, _lane) = {
                let db = self.inner.db()?;
                if !permissions::on(&db, "cloud") { return Ok(()) }
                let Some(mut t) = cloud::next(&db, now)? else { return Ok(()) };
                let (id, name, mut d) = (t["id"].as_str().unwrap_or("").to_owned(), t["name"].as_str().unwrap_or("").to_owned(), t["data"].take());
                let s = d["to"].as_str().and_then(|x| service(x).ok()).filter(|s| open.contains(&s.id));
                // Approved for one service and one model; an older approval was for the only one there was.
                let to = s.and_then(|s| match d["model"].as_str() { Some(m) => s.models.iter().find(|x| x.id == m), None => Some(&s.models[0]) }.map(|m| To { s, m, pictures: &[] }));
                if let Some(why) = cloud::unfit(&db, t["project_id"].as_str().unwrap_or(""), &d, Some(to.as_ref().map_or("", |t| t.s.id)))? { cloud::fail(&db, &id, d, why)?; continue }
                let Some(to) = to else { cloud::fail(&db, &id, d, "CLOUD_TARGET_CHANGED")?; continue };
                let (most, month) = (to.m.most(d["text"].as_str().unwrap_or("")), month(&db, store::now_ms())?);
                let why = busy.iter().find(|b| b.0 == to.s.id).map(|b| b.1).or((most > 0 && spent(&db, store::now_ms())? + most > limit(&db)).then_some("CLOUD_BUDGET"));
                // Questions the owner waits for in a chat go first.
                let lane = if why.is_none() { self.inner.lane(to.s.id, wide) } else { None };
                let why = why.or(lane.is_none().then_some("CLOUD_LIMIT_REACHED"));
                if let Some(why) = why { d["tried"] = json!([{"provider":to.s.id,"why":why}]); d["next_ms"] = (now + if why == "CLOUD_LIMIT_REACHED" && !busy.iter().any(|b| b.0 == to.s.id) { 60_000 } else { 5 * 60_000 }).into(); cloud::keep(&db, &id, "waiting", &d)?; continue }
                // Written down before it leaves, with the most it can cost.
                ledger::add(&self.inner, &db, "cloud", &format!("Sent approved text to {}", to.s.name), d["digest"].as_str().unwrap_or(""))?;
                permissions::used(&db, "cloud")?;
                spend(&db, &month, t["project_id"].as_str().unwrap_or(""), to.s.id, most)?;
                cloud::keep(&db, &id, "sending", &d)?;
                (id, name, d, to, most, month, t["project_id"].as_str().unwrap_or("").to_owned(), lane)
            };
            (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
            // The key may have been taken back a moment ago.
            let (end, cost) = match way(to.s).filter(|_| self.online().contains(&to.s.id)) {
                Some(wire) => { let m = Meter { wire: &*wire, back: RefCell::new(None) }; let end = cloud::ask(&to, &m, d["text"].as_str().unwrap_or("")); let cost = m.cost(to.m, most); if let Some(ms) = m.told() { self.inner.rest(to.s.id, ms) } (end, cost) }
                None => (Err("CLOUD_TARGET_CHANGED"), 0),
            };
            let db = self.inner.db()?;
            spend(&db, &month, &project, to.s.id, cost - most)?;
            warn(&db, store::now_ms())?;
            if cost > 0 { d["cost"] = cost.into() }
            match end {
                Ok(a) => {
                    d["answer"] = json!({"by":to.s.id,"model":to.m.name,"text":super::redact::redact(&a.text),"cut":a.cut,"read":a.read,"written":a.written,"simulated":false,"cloud":true});
                    d["tried"] = json!([]);
                    cloud::keep(&db, &id, "done", &d)?;
                    store::notify(&db, "info", "A waiting question has an answer", &files::clip(&name, 120), None)?;
                }
                // These pass by themselves or with a new payment; the others need the owner.
                Err(why @ ("CLOUD_LIMIT_REACHED" | "CLOUD_NOT_REACHABLE" | "CLOUD_NO_CREDIT")) => { busy.push((to.s.id, why)); d["tried"] = json!([{"provider":to.s.id,"why":why}]); d["next_ms"] = (now + 5 * 60_000).into(); cloud::keep(&db, &id, "waiting", &d)? }
                Err(why) => cloud::fail(&db, &id, d, why)?,
            }
            drop(db);
            (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::sync::Mutex;
    struct Fake(Mutex<Vec<Value>>, Box<dyn Fn() -> R<(u16, Value)> + Send + Sync>);
    impl Wire for Fake { fn send(&self, _: &dyn Provider, c: &Call) -> R<(u16, Value)> { self.0.lock().unwrap().push(c.body.clone()); (self.1)() } }
    fn fake(f: impl Fn() -> R<(u16, Value)> + Send + Sync + 'static) -> std::sync::Arc<Fake> { std::sync::Arc::new(Fake(Mutex::default(), Box::new(f))) }
    fn good() -> R<(u16, Value)> { Ok((200, json!({"choices":[{"message":{"content":"Looks right."},"finish_reason":"stop"}],"usage":{"prompt_tokens":9,"completion_tokens":3}}))) }
    const KEY: &str = "gsk_0123456789abcdefghijABCDEFGHIJ";
    const CLAUDE: &str = concat!("sk-", "ant-api03-0123456789_abcdefghij-ABCDEFGHIJ");
    const CHATGPT: &str = concat!("sk-", "proj-0123456789_abcdefghij-ABCDEFGHIJ");
    const GROK: &str = concat!("xai", "-0123456789abcdefghijABCDEFGHIJ");
    const DEEPSEEK: &str = concat!("sk-", "0123456789abcdef0123456789abcdef");
    const GEMINI: &str = concat!("AQ", ".Ab8R0123456789_abcdefghij-ABCDEFGHIJ");
    const MODEL: &str = "openai/gpt-oss-120b";
    /// Every service gets the same way out.
    fn send(b: &Bench, now: i64, wire: &std::sync::Arc<Fake>) -> R<()> { b.a.online_send(now, &|_| Some(Box::new(Shared(wire.clone())) as Box<dyn Wire>)) }
    struct Shared(std::sync::Arc<Fake>);
    impl Wire for Shared { fn send(&self, p: &dyn Provider, c: &Call) -> R<(u16, Value)> { self.0.send(p, c) } }

    #[test]
    fn a_key_is_checked_kept_apart_and_can_be_taken_back() {
        let b = Bench::new();
        let models = |id: &str| { let v = json!({"data":[{"id":id}]}); move |_: &str, _: &str| Ok((200, v.clone())) };
        assert_eq!(b.a.online_connect_by("groq", KEY, &models(MODEL)), Err("PERMISSION_OFF"));
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"cloud","project_id":null,"on":true}})).unwrap();
        for k in ["", "gsk_short", concat!("sk-", "0123456789abcdefghijABCDEFGHIJ"), "gsk_0123456789abcdefghij\r\nHost: x"] { assert_eq!(b.a.online_connect_by("groq", k, &|_, _| panic!("asked")), Err("CLOUD_KEY_SHAPE")) }
        for (code, why) in [(401, "CLOUD_KEY_REFUSED"), (429, "CLOUD_LIMIT_REACHED"), (500, "CLOUD_NOT_REACHABLE")] { assert_eq!(b.a.online_connect_by("groq", KEY, &|_, _| Ok((code, Value::Null))), Err(why)) }
        assert_eq!(b.a.online_connect_by("groq", KEY, &models("other")), Err("CLOUD_MODEL_GONE"));
        assert!(b.a.online().is_empty());
        b.a.online_connect_by("groq", &format!(" {KEY}\n"), &models(MODEL)).unwrap();
        let shown = b.call(json!({"op":"work","request":{"do":"cloud","project_id":b.project}})).unwrap();
        assert!(shown["connected"] == true && !shown.to_string().contains(KEY));
        b.call(json!({"op":"create_backup"})).unwrap();
        let mut places = vec![b.dir.join("data/assistant.sqlite"), b.dir.join("data/assistant.sqlite-wal")];
        places.extend(std::fs::read_dir(b.dir.join("data/saves")).unwrap().map(|f| f.unwrap().path()));
        for p in places { let t = std::fs::read(&p).unwrap_or_default(); assert!(!t.windows(KEY.len()).any(|w| w == KEY.as_bytes()), "{}", p.display()) }
        assert!(!super::super::redact::redact(KEY).contains(KEY));
        b.a.online_disconnect("groq").unwrap();
        assert!(b.a.online().is_empty());
    }
    /// A made-up key must be refused, by each service itself.
    #[test]
    #[ignore = "needs a direct way to the internet"]
    fn real_doors_answer_for_each_cloud_ai() {
        let b = Bench::new();
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"cloud","project_id":null,"on":true}})).unwrap();
        for (id, key) in [("groq", KEY), ("claude", CLAUDE), ("chatgpt", CHATGPT), ("grok", GROK), ("deepseek", DEEPSEEK), ("gemini", GEMINI)] { assert_eq!(b.a.online_connect(id, key), Err("CLOUD_KEY_REFUSED"), "{id}") }
    }
    #[test]
    fn only_text_approved_for_a_service_goes_there_and_once() {
        let b = Bench::new();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let queue = |q: &str| { let d = ask(json!({"do":"cloud_preview","project_id":b.project,"question":q,"files":[]})).unwrap()["digest"].clone(); ask(json!({"do":"cloud_queue","project_id":b.project,"question":q,"files":[],"digest":d})).map(|v| v["id"].clone()) };
        let task = |id: &Value| ask(json!({"do":"cloud","project_id":b.project})).unwrap()["tasks"].as_array().unwrap().iter().find(|t| t["id"] == *id).unwrap().clone();
        ask(json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        // Approved while everything was simulated: it never goes to the real one.
        for x in ["messages", "completions"] { ask(json!({"do":"cloud_simulate","provider":x,"state":"limit"})).unwrap(); }
        let old = queue("Said to a simulation").unwrap();
        b.a.online_connect_by("groq", KEY, &|_, _| Ok((200, json!({"data":[{"id":MODEL}]})))).unwrap();
        assert_eq!(queue(&"long ".repeat(4000)), Err("CLOUD_TOO_LARGE"));
        let new = queue("Is seven prime?").unwrap();
        assert_eq!(task(&new)["state"], "waiting");
        let wire = fake(good);
        send(&b, store::now_ms() + 3_600_000, &wire).unwrap();
        send(&b, store::now_ms() + 7_200_000, &wire).unwrap();
        assert_eq!((task(&old)["state"].clone(), task(&old)["data"]["error"].clone()), (json!("failed"), json!("CLOUD_TARGET_CHANGED")));
        let sent = wire.0.lock().unwrap().clone();
        assert_eq!((sent.len(), sent[0]["messages"][1]["content"].clone(), sent[0]["model"].clone()), (1, json!("Is seven prime?"), json!(MODEL)));
        let t = task(&new);
        assert_eq!((t["state"].clone(), t["data"]["answer"]["text"].clone(), t["data"]["answer"]["cloud"].clone(), t["data"]["answer"]["simulated"].clone()), (json!("done"), json!("Looks right."), json!(true), json!(false)));
        // A used-up plan is waited for; an unclear end and a refused key are not tried again.
        for (code, state, why) in [(429, "waiting", ""), (401, "failed", "CLOUD_KEY_REFUSED"), (404, "failed", "CLOUD_MODEL_GONE"), (413, "failed", "CLOUD_TOO_LARGE"), (0, "failed", "CLOUD_UNSURE")] {
            let id = queue(&format!("Case {code}")).unwrap();
            send(&b, store::now_ms(), &fake(move || if code == 0 { Err("CLOUD_UNSURE") } else { Ok((code, Value::Null)) })).unwrap();
            let t = task(&id);
            assert_eq!((t["state"].as_str().unwrap(), t["data"]["error"].as_str().unwrap_or("")), (state, why), "{code}");
            if state == "waiting" { ask(json!({"do":"cloud_cancel","id":id})).unwrap(); }
        }
        // The emergency stop, the permission and a key taken back each keep it here.
        let id = queue("Held back").unwrap();
        let wire = fake(|| panic!("sent"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(send(&b, store::now_ms(), &wire), Err("EMERGENCY_STOP_LATCHED"));
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        ask(json!({"do":"set_permission","key":"cloud","project_id":null,"on":false})).unwrap();
        send(&b, store::now_ms(), &wire).unwrap();
        assert_eq!(task(&id)["state"], "waiting");
        ask(json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        b.a.online_disconnect("groq").unwrap();
        b.a.cloud_tick(store::now_ms() + 3_600_000).unwrap();
        assert_eq!(task(&id)["data"]["error"], "CLOUD_TARGET_CHANGED", "nor does the simulation answer it");
    }
    fn ready() -> Bench {
        let b = Bench::new();
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"cloud","project_id":null,"on":true}})).unwrap();
        for (id, key) in [("claude", CLAUDE), ("chatgpt", CHATGPT)] { b.a.online_connect_by(id, key, &|url, _| Ok((200, json!({"id":url.rsplit('/').next()})))).unwrap(); }
        b
    }
    fn ask(b: &Bench, v: Value) -> R<Value> { b.call(json!({"op":"work","request":v})) }
    fn queue(b: &Bench, q: &str, to: &[&str]) -> R<Vec<String>> {
        let d = ask(b, json!({"do":"cloud_preview","project_id":b.project,"question":q,"files":[]}))?["digest"].clone();
        Ok(ask(b, json!({"do":"cloud_queue","project_id":b.project,"question":q,"files":[],"digest":d,"to":to}))?["ids"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_owned()).collect())
    }
    fn state(b: &Bench) -> Value { ask(b, json!({"do":"cloud","project_id":b.project})).unwrap() }
    fn task(b: &Bench, id: &str) -> Value { state(b)["tasks"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone() }
    fn claude() -> R<(u16, Value)> { Ok((200, json!({"content":[{"type":"thinking","thinking":""},{"type":"text","text":"Yes."}],"stop_reason":"end_turn","usage":{"input_tokens":1000,"output_tokens":100}}))) }

    #[test]
    fn a_key_of_another_service_or_for_the_whole_account_is_not_taken() {
        const OLD_OPENAI: &str = concat!("sk-", "0123456789abcdefghijT3BlbkFJ0123456789abcdefghij");
        let b = Bench::new();
        ask(&b, json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        for (id, key, why) in [("claude", CHATGPT, "CLOUD_KEY_SHAPE_CLAUDE"), ("claude", concat!("sk-", "ant-admin01-0123456789abcdefghijABCDEF"), "CLOUD_KEY_SHAPE_CLAUDE"), ("claude", concat!("sk-", "ant-api03-0123456789abcdefghij\r\nHost: x"), "CLOUD_KEY_SHAPE_CLAUDE"), ("chatgpt", CLAUDE, "CLOUD_KEY_SHAPE_CHATGPT"), ("chatgpt", concat!("sk-", "admin-0123456789abcdefghijABCDEF"), "CLOUD_KEY_SHAPE_CHATGPT"), ("chatgpt", KEY, "CLOUD_KEY_SHAPE_CHATGPT"), ("chatgpt", DEEPSEEK, "CLOUD_KEY_SHAPE_CHATGPT"), ("deepseek", CHATGPT, "CLOUD_KEY_SHAPE_DEEPSEEK"), ("deepseek", CLAUDE, "CLOUD_KEY_SHAPE_DEEPSEEK"), ("deepseek", OLD_OPENAI, "CLOUD_KEY_SHAPE_DEEPSEEK"), ("deepseek", concat!("sk-", "0123456789abcdef01234567\r\nHost: x"), "CLOUD_KEY_SHAPE_DEEPSEEK"), ("grok", KEY, "CLOUD_KEY_SHAPE_GROK"), ("grok", DEEPSEEK, "CLOUD_KEY_SHAPE_GROK"), ("groq", GROK, "CLOUD_KEY_SHAPE"), ("gemini", KEY, "CLOUD_KEY_SHAPE_GEMINI"), ("gemini", concat!("AIza", "Sy0123456789"), "CLOUD_KEY_SHAPE_GEMINI"), ("gemini", concat!("AQ", ".0123456789abcdefghijABCDEFGHIJ\r\nHost: x"), "CLOUD_KEY_SHAPE_GEMINI"), ("claude", GEMINI, "CLOUD_KEY_SHAPE_CLAUDE"), ("chatgpt", GEMINI, "CLOUD_KEY_SHAPE_CHATGPT"), ("copilot", KEY, "NOT_FOUND")] {
            assert_eq!(b.a.online_connect_by(id, key, &|_, _| panic!("asked")), Err(why), "{id} {key}");
        }
        // A key only ever goes to the service that made it.
        for (url, key) in [("https://api.openai.com/v1/models", CLAUDE), ("https://api.anthropic.com/v1/models", CHATGPT), ("https://api.anthropic.com.example.com/v1/models", CLAUDE), ("http://api.openai.com/v1/models", CHATGPT), ("https://api.openai.com/v1/models", DEEPSEEK), ("https://api.deepseek.com/models", CHATGPT), ("https://api.deepseek.com/models", OLD_OPENAI), ("https://api.deepseek.com/models", CLAUDE), ("https://api.groq.com/openai/v1/models", GROK), ("https://api.x.ai/v1/models", KEY), ("https://api.grok.com/v1/models", GROK), ("https://api.x.ai.example.com/v1/models", GROK)] { assert_eq!(web::keyed(url, key, None), Err("WEB_ADDRESS_REJECTED"), "{url}") }
        for key in [CLAUDE, CHATGPT, GROK, DEEPSEEK] { assert!(!super::super::redact::redact(&format!("key {key}.")).contains(&key[key.len() - 10..])) }
        assert!(b.a.online().is_empty());
    }
    #[test]
    fn one_question_goes_to_claude_and_chatgpt_each_in_its_own_format() {
        let b = ready();
        assert_eq!(queue(&b, "Is seven prime?", &[]), Err("CLOUD_PICK"));
        assert_eq!(queue(&b, "Is seven prime?", &["groq"]), Err("CLOUD_TARGET_CHANGED"));
        let ids = queue(&b, "Is seven prime?", &["claude", "chatgpt"]).unwrap();
        assert_eq!(ids.len(), 2);
        // Another model chosen afterwards does not change what was approved.
        ask(&b, json!({"do":"cloud_model","service":"claude","model":"claude-haiku-5-5"})).unwrap();
        assert_eq!(ask(&b, json!({"do":"cloud_model","service":"claude","model":"gpt-6-luna"})), Err("NOT_FOUND"));
        let (a, c) = (fake(claude), fake(good));
        b.a.online_send(store::now_ms(), &|s| Some(Box::new(Shared(if s.id == "claude" { a.clone() } else { c.clone() })))).unwrap();
        let (a, c) = (a.0.lock().unwrap().clone(), c.0.lock().unwrap().clone());
        assert_eq!((a.len(), c.len()), (1, 1));
        assert_eq!((a[0]["model"].clone(), a[0]["messages"].clone(), a[0]["system"].clone(), a[0]["max_tokens"].clone()), (json!("claude-opus-5-6"), json!([{"role":"user","content":"Is seven prime?"}]), json!(cloud::SYSTEM), json!(LONGEST)));
        assert_eq!((c[0]["model"].clone(), c[0]["messages"][1]["content"].clone(), c[0]["store"].clone(), c[0]["max_completion_tokens"].clone()), (json!("gpt-6.2-sol"), json!("Is seven prime?"), json!(false), json!(LONGEST)));
        assert!(["temperature", "top_p", "thinking"].iter().all(|k| a[0].get(k).is_none()));
        let (x, y) = (task(&b, &ids[0]), task(&b, &ids[1]));
        assert_eq!((x["data"]["answer"]["text"].clone(), y["data"]["answer"]["text"].clone()), (json!("Yes."), json!("Looks right.")));
        assert!(x["data"]["pair"].is_string() && x["data"]["pair"] == y["data"]["pair"]);
        // $4 and $20 for a million tokens of Claude; $2.50 and $10 of ChatGPT.
        assert_eq!((x["data"]["cost"].clone(), y["data"]["cost"].clone()), (json!(1000 * 4_000 + 100 * 20_000), json!(9 * 2_500 + 3 * 10_000)));
        assert_eq!(state(&b)["online"]["spent"], 6_000_000 + 52_500);
        // The sum stays when the question is deleted.
        ask(&b, json!({"do":"cloud_forget","id":ids[0]})).unwrap();
        assert_eq!(state(&b)["online"]["spent"], 6_000_000 + 52_500);
    }
    #[test]
    fn grok_and_deepseek_are_asked_in_their_way_and_counted_with_their_thinking() {
        let b = Bench::new();
        ask(&b, json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        let bad = json!({"code":"invalid-argument","error":"Incorrect API key provided. You can obtain an API key from https://console.x.ai."});
        assert_eq!(b.a.online_connect_by("grok", GROK, &|_, _| Ok((400, bad.clone()))), Err("CLOUD_KEY_REFUSED"), "xAI says it with 400");
        assert_eq!(b.a.online_connect_by("grok", GROK, &|_, _| Ok((400, json!({"error":"Bad data"})))), Err("CLOUD_NOT_REACHABLE"));
        for (id, key, url, model) in [("grok", GROK, "https://api.x.ai/v1/models", "grok-4.3"), ("deepseek", DEEPSEEK, "https://api.deepseek.com/models", "deepseek-v4-pro")] {
            b.a.online_connect_by(id, key, &|u, _| { assert_eq!(u, url); Ok((200, json!({"object":"list","data":[{"id":"other"},{"id":model}]}))) }).unwrap();
        }
        let once = |q: &str, to: &str, back: (u16, Value)| {
            let id = queue(&b, q, &[to]).unwrap().remove(0);
            let (wire, before) = (fake(move || Ok(back.clone())), state(&b)["online"]["spent"].as_i64().unwrap());
            send(&b, store::now_ms(), &wire).unwrap();
            let (t, body) = (task(&b, &id), wire.0.lock().unwrap()[0].clone());
            if t["state"] == "waiting" { ask(&b, json!({"do":"cloud_cancel","id":id})).unwrap(); }
            (t, body, state(&b)["online"]["spent"].as_i64().unwrap() - before)
        };
        let answer = |usage: Value| (200, json!({"choices":[{"message":{"content":"Yes.","reasoning_content":"hidden thought"},"finish_reason":"stop"}],"usage":usage}));
        // Without thinking the length of the answer is a sure limit.
        let (t, body, cost) = once("First", "grok", answer(json!({"prompt_tokens":100,"completion_tokens":10,"total_tokens":110})));
        assert_eq!((t["data"]["answer"]["text"].clone(), body["model"].clone(), body["reasoning_effort"].clone(), body["max_completion_tokens"].clone()), (json!("Yes."), json!("grok-4.3"), json!("none"), json!(LONGEST)));
        assert_eq!(cost, 100 * 1_250 + 10 * 2_500);
        // 4.7 always thinks, and only the total tells how much.
        ask(&b, json!({"do":"cloud_model","service":"grok","model":"grok-4.7"})).unwrap();
        let (_, body, cost) = once("Second", "grok", answer(json!({"prompt_tokens":32,"completion_tokens":9,"total_tokens":135})));
        assert_eq!((body["reasoning_effort"].clone(), cost), (json!("medium"), 32 * 2_000 + 103 * 6_000));
        // Its own price goes before ours, also for a text it declined.
        assert_eq!(once("Third", "grok", answer(json!({"prompt_tokens":32,"completion_tokens":9,"total_tokens":135,"cost_in_usd_ticks":5_000_001}))).2, 500_001);
        assert_eq!(once("Fourth", "grok", (400, json!({"error":"Declined","usage":{"cost_in_usd_ticks":500_000_000}}))).2, 50_000_000);
        // What cannot be limited is counted with all it could be: three dollars, and twice that is more than five.
        assert_eq!(queue(&b, "Fifth", &["grok"]).map(|v| v.len()), Ok(1));
        send(&b, store::now_ms(), &fake(|| Err("CLOUD_UNSURE"))).unwrap();
        let spent = state(&b)["online"]["spent"].as_i64().unwrap();
        assert!(spent > 3 * DOLLAR && spent < 4 * DOLLAR, "{spent}");
        assert_eq!(queue(&b, "Sixth", &["grok"]), Err("CLOUD_BUDGET"));
        // DeepSeek: thinking has its own switch, and empty lines or a cut answer are told.
        let (t, body, cost) = once("Seventh", "deepseek", answer(json!({"prompt_tokens":100,"completion_tokens":50,"total_tokens":150,"completion_tokens_details":{"reasoning_tokens":40}})));
        assert_eq!((t["data"]["answer"]["text"].clone(), t["data"]["answer"]["cut"].clone(), body["thinking"]["type"].clone(), body["max_tokens"].clone()), (json!("Yes."), json!(false), json!("enabled"), json!(32_000)));
        assert!(!t.to_string().contains("hidden thought") && body.get("store").is_none());
        assert_eq!(cost, 100 * 1_320 + 50 * 3_960);
        let (t, ..) = once("Eighth", "deepseek", (200, json!({"choices":[{"message":{"content":"Half"},"finish_reason":"insufficient_system_resource"}],"usage":{"prompt_tokens":1,"completion_tokens":1}})));
        assert_eq!(t["data"]["answer"]["cut"], true);
        for (to, code, v, why) in [("deepseek", 402, json!({"error":{"message":"Insufficient Balance"}}), "CLOUD_NO_CREDIT"), ("deepseek", 503, Value::Null, "CLOUD_NOT_REACHABLE")] {
            let (t, _, cost) = once(&format!("Case {to} {code}"), to, (code, v));
            assert_eq!((t["data"]["tried"][0]["why"].clone(), cost), (json!(why), 0));
        }
        ask(&b, json!({"do":"cloud_model","service":"grok","model":"grok-4.3"})).unwrap();
        let (t, ..) = once("Ninth", "grok", (403, json!({"code":"x","error":"Your team has used all available credits."})));
        assert_eq!(t["data"]["tried"][0]["why"], "CLOUD_NO_CREDIT");
        let (t, ..) = once("Tenth", "grok", (400, bad.clone()));
        assert_eq!(t["data"]["error"], "CLOUD_KEY_REFUSED");
    }
    #[test]
    fn the_monthly_limit_holds_before_anything_is_sent() {
        let b = ready();
        assert_eq!(state(&b)["online"]["limit"], 5 * DOLLAR);
        for wrong in [-1, 1001] { assert_eq!(ask(&b, json!({"do":"cloud_limit","dollars":wrong})), Err("CLOUD_LIMIT_RANGE")) }
        ask(&b, json!({"do":"cloud_limit","dollars":0})).unwrap();
        assert_eq!(queue(&b, "Too dear", &["claude"]), Err("CLOUD_BUDGET"));
        // One question to Claude can cost at most a little over 32 cents; the second no longer fits into a dollar after an unclear end of three.
        ask(&b, json!({"do":"cloud_limit","dollars":1})).unwrap();
        let ids: Vec<String> = (0..4).map(|i| queue(&b, &format!("Question {i}"), &["claude"]).unwrap().remove(0)).collect();
        let wire = fake(|| Err("CLOUD_UNSURE"));
        send(&b, store::now_ms(), &wire).unwrap();
        assert_eq!(wire.0.lock().unwrap().len(), 3, "what may have arrived counts in full");
        let last = task(&b, &ids[3]);
        assert_eq!((last["state"].clone(), last["data"]["tried"][0]["why"].clone()), (json!("waiting"), json!("CLOUD_BUDGET")));
        let spent = state(&b)["online"]["spent"].as_i64().unwrap();
        assert!(spent > 960_000_000 && spent <= DOLLAR, "{spent}");
        // A higher limit lets it go; what was really used replaces the most it could be.
        ask(&b, json!({"do":"cloud_limit","dollars":2})).unwrap();
        send(&b, store::now_ms(), &fake(claude)).unwrap();
        assert_eq!(task(&b, &ids[3])["state"], "done");
        assert_eq!(state(&b)["online"]["spent"], spent + 6_000_000);
        // A new month starts from nothing.
        assert_eq!(super::spent(&b.a.inner.db().unwrap(), store::now_ms() + 32 * 86_400_000).unwrap(), 0);
    }
    #[test]
    fn a_declined_question_used_up_credit_and_a_busy_service_are_told_apart() {
        let b = ready();
        let end = |to: &str, code: u16, v: Value| {
            let id = queue(&b, &format!("Case {code} {v}"), &[to]).unwrap().remove(0);
            send(&b, store::now_ms(), &fake(move || Ok((code, v.clone())))).unwrap();
            let t = task(&b, &id);
            if t["state"] == "waiting" { ask(&b, json!({"do":"cloud_cancel","id":id})).unwrap(); }
            (t["state"].as_str().unwrap().to_owned(), t["data"]["error"].as_str().or(t["data"]["tried"][0]["why"].as_str()).unwrap_or("").to_owned())
        };
        let is = |s: &str, w: &str| (s.to_owned(), w.to_owned());
        assert_eq!(end("claude", 200, json!({"content":[],"stop_reason":"refusal","usage":{"input_tokens":9,"output_tokens":0}})), is("failed", "CLOUD_DECLINED"));
        assert_eq!(end("chatgpt", 200, json!({"choices":[{"message":{"content":null,"refusal":"No."},"finish_reason":"stop"}],"usage":{"prompt_tokens":9,"completion_tokens":3}})), is("failed", "CLOUD_DECLINED"));
        assert_eq!(end("claude", 400, json!({"error":{"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API."}})), is("waiting", "CLOUD_NO_CREDIT"));
        assert_eq!(end("chatgpt", 429, json!({"error":{"code":"insufficient_quota"}})), is("waiting", "CLOUD_NO_CREDIT"));
        assert_eq!(end("chatgpt", 429, json!({"error":{"code":"rate_limit_exceeded"}})), is("waiting", "CLOUD_LIMIT_REACHED"));
        assert_eq!(end("claude", 529, json!({"error":{"type":"overloaded_error"}})), is("waiting", "CLOUD_NOT_REACHABLE"));
        assert_eq!(end("claude", 400, json!({"error":{"type":"invalid_request_error","message":"no"}})), is("failed", "CLOUD_NOT_ACCEPTED"));
        // One busy service does not hold up the other, and is asked only once in a round.
        let ids: Vec<String> = [["claude"], ["claude"], ["chatgpt"]].iter().map(|to| queue(&b, "Again", to).unwrap().remove(0)).collect();
        let (busy, fine) = (fake(|| Ok((529, Value::Null))), fake(good));
        b.a.online_send(store::now_ms(), &|s| Some(Box::new(Shared(if s.id == "claude" { busy.clone() } else { fine.clone() })))).unwrap();
        assert_eq!((busy.0.lock().unwrap().len(), fine.0.lock().unwrap().len()), (1, 1));
        assert_eq!(ids.iter().map(|i| task(&b, i)["state"].as_str().unwrap().to_owned()).collect::<Vec<_>>(), ["waiting", "waiting", "done"]);
        // One service taken back: its questions end, the others stay.
        b.a.online_disconnect("claude").unwrap();
        send(&b, store::now_ms() + 3_600_000, &fake(|| panic!("sent"))).unwrap();
        assert_eq!(task(&b, &ids[0])["data"]["error"], "CLOUD_TARGET_CHANGED");
        assert_eq!(b.a.online(), ["chatgpt"]);
    }

    #[test]
    fn gemini_is_asked_in_its_own_form_and_its_thinking_is_paid_for() {
        let b = Bench::new();
        ask(&b, json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        // Google says 400 for a wrong older key and 401 for a wrong newer one.
        for code in [400, 401] { assert_eq!(b.a.online_connect_by("gemini", GEMINI, &|_, _| Ok((code, json!({"error":{"code":code,"message":"API key not valid. Please pass a valid API key."}})))), Err("CLOUD_KEY_REFUSED")) }
        b.a.online_connect_by("gemini", GEMINI, &|url, _| { assert_eq!(url, "https://generativelanguage.googleapis.com/v1beta/models/gemini-helium"); Ok((200, json!({"name":"models/gemini-helium"}))) }).unwrap();
        let id = queue(&b, "Is seven prime?", &["gemini"]).unwrap().remove(0);
        let wire = fake(|| Ok((200, json!({"candidates":[{"content":{"parts":[{"text":"Hm.","thought":true},{"text":"Yes."}]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":100,"candidatesTokenCount":10,"thoughtsTokenCount":90,"totalTokenCount":200}}))));
        send(&b, store::now_ms(), &wire).unwrap();
        let sent = wire.0.lock().unwrap().clone();
        assert_eq!((sent[0]["contents"][0]["parts"][0]["text"].clone(), sent[0]["generationConfig"]["maxOutputTokens"].clone()), (json!("Is seven prime?"), json!(16_000)));
        let t = task(&b, &id);
        assert_eq!((t["data"]["answer"]["text"].clone(), t["data"]["cost"].clone()), (json!("Yes."), json!(100 * 1_500 + 100 * 7_500)));
        for (answer, why) in [(json!({"promptFeedback":{"blockReason":"SAFETY"},"usageMetadata":{"promptTokenCount":9}}), "CLOUD_DECLINED"), (json!({"candidates":[{"finishReason":"SAFETY"}],"usageMetadata":{"promptTokenCount":9}}), "CLOUD_DECLINED")] {
            let id = queue(&b, "Again?", &["gemini"]).unwrap().remove(0);
            send(&b, store::now_ms(), &fake(move || Ok((200, answer.clone())))).unwrap();
            assert_eq!(task(&b, &id)["data"]["error"], why);
        }
        let id = queue(&b, "No money?", &["gemini"]).unwrap().remove(0);
        send(&b, store::now_ms(), &fake(|| Ok((429, json!({"error":{"message":"Your prepayment credits are depleted."}}))))).unwrap();
        assert_eq!(task(&b, &id)["data"]["tried"][0]["why"], "CLOUD_NO_CREDIT");
    }
    #[test]
    fn the_overview_names_each_project_and_service_and_warns_once_near_the_limit() {
        let b = ready();
        let other = b.dir.join("other"); std::fs::create_dir(&other).unwrap();
        let second = b.call(json!({"op":"add_project","path":other,"name":"Second"})).unwrap()["id"].as_str().unwrap().to_owned();
        let db = b.a.inner.db().unwrap();
        let now = month(&db, store::now_ms()).unwrap();
        for (p, s, n) in [(b.project.as_str(), "claude", 2 * DOLLAR), (&second, "chatgpt", DOLLAR), ("", "claude", DOLLAR / 2), ("gone", "claude", 0)] { spend(&db, &now, p, s, n).unwrap() }
        warn(&db, store::now_ms()).unwrap();
        let told = |db: &Connection| store::rows(db, "SELECT body FROM notifications WHERE title LIKE 'Cloud AI has almost%'", &[]).unwrap();
        assert!(told(&db).is_empty());
        drop(db);
        let v = ask(&b, json!({"do":"cloud_accounts"})).unwrap();
        let each: Vec<_> = v["by_project"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap_or(""), p["cost"].as_i64().unwrap() * 10 / DOLLAR)).collect();
        assert_eq!(each, [("P", 20), ("Second", 10), ("", 5)]);
        assert_eq!((v["near"].clone(), v["months"][0]["cost"].clone(), v["by_service"].as_array().unwrap().len()), (json!(false), json!(3 * DOLLAR + DOLLAR / 2), 2));
        // The next answer crosses four fifths of $5: one warning, not one for each answer.
        for _ in 0..2 {
            queue(&b, "Is seven prime?", &["claude"]).unwrap();
            send(&b, store::now_ms(), &fake(|| Ok((200, json!({"content":[{"type":"text","text":"Yes."}],"usage":{"input_tokens":10,"output_tokens":27_500}}))))).unwrap();
        }
        assert_eq!(told(&b.a.inner.db().unwrap()), [json!({"body":"$4.05 / $5.00"})]);
        assert_eq!(ask(&b, json!({"do":"cloud_accounts"})).unwrap()["near"], true);
        // Another limit is another warning.
        ask(&b, json!({"do":"cloud_limit","dollars":6})).unwrap();
        let db = b.a.inner.db().unwrap();
        warn(&db, store::now_ms()).unwrap();
        assert_eq!(told(&db).len(), 1, "$4.05 is not near $6");
        spend(&db, &now, "", "claude", DOLLAR).unwrap();
        for _ in 0..2 { warn(&db, store::now_ms()).unwrap() }
        assert_eq!(told(&db).len(), 2);
    }
    #[test]
    fn several_questions_go_at_once_within_the_limits_and_a_busy_service_is_waited_for() {
        assert_eq!([wide(false, false, LANES), wide(true, false, LANES), wide(false, true, LANES), wide(true, true, LANES)], [4, 2, 1, 1]);
        assert_eq!([pause(&json!({"retry_after":7.5}), 0), pause(&Value::Null, 0), pause(&json!({"retry_after":"x"}), 1), pause(&json!({"retry_after":-1}), 0)], [7500, 20_000, 40_000, 20_000]);
        let b = ready();
        let once = |to: &str, model: &str| Once { to: to.into(), model: model.into(), system: "s", text: "Is seven prime?".into(), digest: files::sha(b"Is seven prime?"), project: String::new(), pictures: vec![] };
        // Three for Claude and two for ChatGPT: never more than two at one service and four in all.
        let (now, high): (std::sync::Arc<Mutex<Vec<String>>>, std::sync::Arc<Mutex<(usize, usize)>>) = Default::default();
        struct Slow(std::sync::Arc<Mutex<Vec<String>>>, std::sync::Arc<Mutex<(usize, usize)>>, String);
        impl Wire for Slow { fn send(&self, _: &dyn Provider, _: &Call) -> R<(u16, Value)> {
            { let mut n = self.0.lock().unwrap(); n.push(self.2.clone()); let mut h = self.1.lock().unwrap(); h.0 = h.0.max(n.len()); h.1 = h.1.max(n.iter().filter(|x| **x == self.2).count()) }
            std::thread::sleep(std::time::Duration::from_millis(400));
            let mut n = self.0.lock().unwrap(); let at = n.iter().position(|x| *x == self.2).unwrap(); n.remove(at);
            if self.2 == "claude" { claude() } else { good() }
        } }
        let way: Way = { let (n, h) = (now.clone(), high.clone()); std::sync::Arc::new(move |s| Some(Box::new(Slow(n.clone(), h.clone(), s.id.into())) as Box<dyn Wire>)) };
        std::thread::scope(|t| {
            let all: Vec<_> = [("claude", "claude-sonnet-5-6"), ("claude", "claude-sonnet-5-6"), ("claude", "claude-sonnet-5-6"), ("chatgpt", "gpt-6-luna"), ("chatgpt", "gpt-6-luna")].into_iter().map(|(to, m)| { let (o, way, b) = (once(to, m), way.clone(), &b); t.spawn(move || b.a.online_once(&o, &way, &|| None).0.map(|a| a.text)) }).collect();
            for x in all { x.join().unwrap().unwrap(); }
        });
        let h = *high.lock().unwrap();
        assert!(h.1 == 2 && (2..=4).contains(&h.0), "{h:?}");
        assert!(b.a.inner.lanes.lock().unwrap().busy.values().all(|n| *n == 0));
        // Reserved before each, and settled to what was used.
        assert_eq!(spent(&b.a.inner.db().unwrap(), store::now_ms()).unwrap(), 3 * (1000 * 2000 + 100 * 10_000) + 2 * (9 * 125 + 3 * 500));
        // Two that do not fit together into what is left: one goes, the other is refused, never both.
        ask(&b, json!({"do":"cloud_limit","dollars":1})).unwrap();
        { let db = b.a.inner.db().unwrap(); let (m, now) = (month(&db, store::now_ms()).unwrap(), store::now_ms()); let left = limit(&db) - spent(&db, now).unwrap(); spend(&db, &m, "", "claude", left - 400_000_000).unwrap(); }
        let got: Vec<_> = std::thread::scope(|t| { let all: Vec<_> = (0..2).map(|_| { let (o, way, b) = (once("claude", "claude-opus-5-6"), way.clone(), &b); t.spawn(move || b.a.online_once(&o, &way, &|| None).0.map(|a| a.text)) }).collect(); all.into_iter().map(|x| x.join().unwrap()).collect() });
        // Near the limit they go one after the other, so the second still finds what the first gave back.
        assert!(got.iter().all(|g| g.is_ok()), "{got:?}");
        assert_eq!(b.a.inner.held(), 0);
        // Both already on their way when the money is counted: the second waits for what is only reserved.
        { let db = b.a.inner.db().unwrap(); let (m, now) = (month(&db, store::now_ms()).unwrap(), store::now_ms()); let left = limit(&db) - spent(&db, now).unwrap(); spend(&db, &m, "", "claude", left - 10_000_000).unwrap(); b.a.inner.hold(1_000_000_000); }
        std::thread::scope(|t| { let (o, way, a) = (once("claude", "claude-opus-5-6"), way.clone(), &b.a); let one = t.spawn(move || a.online_once(&o, &way, &|| None).0.map(|x| x.text)); std::thread::sleep(std::time::Duration::from_millis(300)); assert!(!one.is_finished());
            { let db = a.inner.db().unwrap(); let m = month(&db, store::now_ms()).unwrap(); spend(&db, &m, "", "claude", -400_000_000).unwrap(); a.inner.hold(-1_000_000_000); } assert!(one.join().unwrap().is_ok()); });
        // Too busy: the same text waits as long as it is told and goes again. Nothing is paid for the refusals.
        ask(&b, json!({"do":"cloud_limit","dollars":50})).unwrap();
        let tries = std::sync::Arc::new(Mutex::new(0));
        let before = spent(&b.a.inner.db().unwrap(), store::now_ms()).unwrap();
        let busy: Way = { let tries = tries.clone(); std::sync::Arc::new(move |_| { let tries = tries.clone(); Some(Box::new(Shared(fake(move || { let mut n = tries.lock().unwrap(); *n += 1; if *n < 3 { Ok((429, json!({"retry_after":0.2}))) } else { claude() } }))) as Box<dyn Wire>) }) };
        let (end, cost) = b.a.online_once(&once("claude", "claude-sonnet-5-6"), &busy, &|| None);
        assert_eq!((end.map(|a| a.text), cost, *tries.lock().unwrap()), (Ok("Yes.".into()), 3_000_000, 3));
        assert_eq!(spent(&b.a.inner.db().unwrap(), store::now_ms()).unwrap() - before, 3_000_000);
        // A pause of an hour is told at once, also to the next question, and other services go on.
        let hour: Way = std::sync::Arc::new(|_| Some(Box::new(Shared(fake(|| Ok((429, json!({"retry_after":3600})))))) as Box<dyn Wire>));
        assert_eq!(b.a.online_once(&once("claude", "claude-sonnet-5-6"), &hour, &|| None).0, Err("CLOUD_LIMIT_REACHED"));
        assert_eq!(b.a.online_once(&once("claude", "claude-sonnet-5-6"), &way, &|| None).0, Err("CLOUD_LIMIT_REACHED"));
        assert!(b.a.online_once(&once("chatgpt", "gpt-6-luna"), &way, &|| None).0.is_ok());
        // A small computer at work, or a low battery, lets fewer go.
        *b.a.inner.pretend.lock().unwrap() = super::super::upkeep::Machine { battery: Some(9), plugged: Some(false), memory_total: Some(8 << 30), memory_free: Some(4 << 30) };
        assert_eq!((b.a.inner.wide(), ask(&b, json!({"do":"cloud_accounts"})).unwrap()["wide"].clone()), (2, json!(2)));
    }
}
