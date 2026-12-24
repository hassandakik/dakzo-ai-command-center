//! The one real cloud AI: Groq, with a key the owner made there. A key is
//! checked by asking for the list of models, which carries no text. After
//! that only texts leave that the owner approved for Groq word for word.
use super::{cloud::{self, Answer, Call, Provider, Wire}, files, ledger, permissions, store::{self, R}, web, Assistant};
use serde_json::{json, Value};

pub(super) const ID: &str = "groq";
pub(super) const MODEL: &str = "openai/gpt-oss-120b";
const HOME: &str = "https://api.groq.com/openai";
const NAME: &str = "cloud:groq";

pub(super) struct Groq;
impl Provider for Groq {
    fn id(&self) -> &'static str { ID }
    fn sign_in(&self) -> &'static str { "authorization" }
    // The free plan counts question and answer together, a few thousand tokens a minute.
    fn room(&self) -> usize { 16_000 }
    fn can(&self) -> &'static [&'static str] { &["text", "code"] }
    fn call(&self, system: &str, text: &str) -> Call { Call { path: "/v1/chat/completions", headers: vec![], body: json!({"model":MODEL,"max_completion_tokens":3000,"reasoning_effort":"low","include_reasoning":false,"messages":[{"role":"system","content":system},{"role":"user","content":text}]}) } }
    fn read(&self, a: &Value) -> Option<Answer> { cloud::completion(a) }
}
/// The way out. The key is only in the header and in no error, record or log.
struct Net(String);
impl Wire for Net { fn send(&self, _: &dyn Provider, call: &Call) -> R<(u16, Value)> { web::keyed(&format!("{HOME}{}", call.path), &self.0, Some(&call.body)) } }

fn shaped(key: &str) -> bool { key.strip_prefix("gsk_").is_some_and(|r| (20..200).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric())) }
/// Whether Groq knows the key and still offers the model.
fn check(answer: R<(u16, Value)>) -> R<()> {
    match answer.map_err(|_| "CLOUD_NOT_REACHABLE")? {
        (200, v) => if v["data"].as_array().is_some_and(|l| l.iter().any(|m| m["id"] == MODEL)) { Ok(()) } else { Err("CLOUD_MODEL_GONE") },
        (401 | 403, _) => Err("CLOUD_KEY_REFUSED"),
        (429, _) => Err("CLOUD_LIMIT_REACHED"),
        _ => Err("CLOUD_NOT_REACHABLE"),
    }
}

impl Assistant {
    pub(super) fn groq_connected(&self) -> bool { self.keys().secret(NAME, None).is_some() }
    pub(super) fn groq_connect(&self, key: &str) -> R<Value> { self.groq_connect_by(key, &|k| web::keyed(&format!("{HOME}/v1/models"), k, None)) }
    fn groq_connect_by(&self, key: &str, look: &dyn Fn(&str) -> R<(u16, Value)>) -> R<Value> {
        (self.inner.fence)()?;
        let key = key.trim();
        if !shaped(key) { return Err("CLOUD_KEY_SHAPE") }
        permissions::need(&*self.inner.db()?, "cloud")?;
        check(look(key))?;
        (self.inner.fence)()?;
        self.keys().set_secret(NAME, None, key)?;
        ledger::add(&self.inner, &*self.inner.db()?, "cloud", "Connected Groq as a cloud AI", MODEL)?;
        Ok(json!({"connected":true}))
    }
    pub(super) fn groq_disconnect(&self) -> R<Value> {
        self.keys().forget(NAME)?;
        ledger::add(&self.inner, &*self.inner.db()?, "cloud", "Disconnected Groq", "")?;
        Ok(json!({"connected":false}))
    }
    /// Sends in the background, so that nothing waits for the network.
    pub(super) fn groq_later(&self) {
        // Tests give their own way out and never use the network.
        if cfg!(test) { return }
        let me = Assistant { inner: self.inner.clone() };
        std::thread::spawn(move || { if let Some(key) = me.keys().secret(NAME, None) { let _ = me.groq_send(store::now_ms(), &Net(key)); } });
    }
    fn groq_send(&self, now: i64, wire: &dyn Wire) -> R<()> {
        // One at a time: what is being sent now must not look like cut off.
        let Ok(_one) = self.inner.sending.try_lock() else { return Ok(()) };
        cloud::cut_off(&*self.inner.db()?)?;
        for _ in 0..5 {
            (self.inner.fence)()?;
            let (id, name, mut d) = {
                let db = self.inner.db()?;
                if !permissions::on(&db, "cloud") { return Ok(()) }
                let Some(mut t) = cloud::next(&db, now)? else { return Ok(()) };
                let (id, name, d) = (t["id"].as_str().unwrap_or("").to_owned(), t["name"].as_str().unwrap_or("").to_owned(), t["data"].take());
                if let Some(why) = cloud::unfit(&db, t["project_id"].as_str().unwrap_or(""), &d, Some(ID))? { cloud::fail(&db, &id, d, why)?; continue }
                // Written down before it leaves.
                ledger::add(&self.inner, &db, "cloud", "Sent approved text to Groq", d["digest"].as_str().unwrap_or(""))?;
                permissions::used(&db, "cloud")?;
                cloud::keep(&db, &id, "sending", &d)?;
                (id, name, d)
            };
            (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
            // The key may have been taken back a moment ago.
            let end = if self.groq_connected() { cloud::ask(&Groq, wire, d["text"].as_str().unwrap_or("")) } else { Err("CLOUD_TARGET_CHANGED") };
            let db = self.inner.db()?;
            let more = end.is_ok();
            match end {
                Ok(a) => {
                    d["answer"] = json!({"by":ID,"model":MODEL,"text":super::redact::redact(&a.text),"cut":a.cut,"read":a.read,"written":a.written,"simulated":false,"cloud":true});
                    d["tried"] = json!([]);
                    cloud::keep(&db, &id, "done", &d)?;
                    store::notify(&db, "info", "A waiting question has an answer", &files::clip(&name, 120), None)?;
                }
                // These pass by themselves; the others need the owner.
                Err(why @ ("CLOUD_LIMIT_REACHED" | "CLOUD_NOT_REACHABLE")) => { d["tried"] = json!([{"provider":ID,"why":why}]); d["next_ms"] = (now + 5 * 60_000).into(); cloud::keep(&db, &id, "waiting", &d)? }
                Err(why) => cloud::fail(&db, &id, d, why)?,
            }
            drop(db);
            (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
            if !more { return Ok(()) }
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
    fn fake(f: impl Fn() -> R<(u16, Value)> + Send + Sync + 'static) -> Fake { Fake(Mutex::default(), Box::new(f)) }
    fn good() -> R<(u16, Value)> { Ok((200, json!({"choices":[{"message":{"content":"Looks right."},"finish_reason":"stop"}],"usage":{"prompt_tokens":9,"completion_tokens":3}}))) }
    const KEY: &str = "gsk_0123456789abcdefghijABCDEFGHIJ";

    #[test]
    fn a_key_is_checked_kept_apart_and_can_be_taken_back() {
        let b = Bench::new();
        let models = |id: &str| { let v = json!({"data":[{"id":id}]}); move |_: &str| Ok((200, v.clone())) };
        assert_eq!(b.a.groq_connect_by(KEY, &models(MODEL)), Err("PERMISSION_OFF"));
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"cloud","project_id":null,"on":true}})).unwrap();
        for k in ["", "gsk_short", "sk-0123456789abcdefghijABCDEFGHIJ", "gsk_0123456789abcdefghij\r\nHost: x"] { assert_eq!(b.a.groq_connect_by(k, &|_| panic!("asked")), Err("CLOUD_KEY_SHAPE")) }
        for (code, why) in [(401, "CLOUD_KEY_REFUSED"), (429, "CLOUD_LIMIT_REACHED"), (500, "CLOUD_NOT_REACHABLE")] { assert_eq!(b.a.groq_connect_by(KEY, &|_| Ok((code, Value::Null))), Err(why)) }
        assert_eq!(b.a.groq_connect_by(KEY, &models("other")), Err("CLOUD_MODEL_GONE"));
        assert!(!b.a.groq_connected());
        b.a.groq_connect_by(&format!(" {KEY}\n"), &models(MODEL)).unwrap();
        let shown = b.call(json!({"op":"work","request":{"do":"cloud","project_id":b.project}})).unwrap();
        assert!(shown["connected"] == true && !shown.to_string().contains(KEY));
        b.call(json!({"op":"create_backup"})).unwrap();
        let mut places = vec![b.dir.join("data/assistant.sqlite"), b.dir.join("data/assistant.sqlite-wal")];
        places.extend(std::fs::read_dir(b.dir.join("data/saves")).unwrap().map(|f| f.unwrap().path()));
        for p in places { let t = std::fs::read(&p).unwrap_or_default(); assert!(!t.windows(KEY.len()).any(|w| w == KEY.as_bytes()), "{}", p.display()) }
        assert!(!super::super::redact::redact(KEY).contains(KEY));
        b.a.groq_disconnect().unwrap();
        assert!(!b.a.groq_connected());
    }
    /// A made-up key must be refused, by Groq itself.
    #[test]
    #[ignore = "needs a direct way to the internet"]
    fn real_doors_answer_for_groq() {
        let b = Bench::new();
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"cloud","project_id":null,"on":true}})).unwrap();
        assert_eq!(b.a.groq_connect(KEY), Err("CLOUD_KEY_REFUSED"));
    }
    #[test]
    fn only_text_approved_for_groq_goes_there_and_once() {
        let b = Bench::new();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let queue = |q: &str| { let d = ask(json!({"do":"cloud_preview","project_id":b.project,"question":q,"files":[]})).unwrap()["digest"].clone(); ask(json!({"do":"cloud_queue","project_id":b.project,"question":q,"files":[],"digest":d})).map(|v| v["id"].clone()) };
        let task = |id: &Value| ask(json!({"do":"cloud","project_id":b.project})).unwrap()["tasks"].as_array().unwrap().iter().find(|t| t["id"] == *id).unwrap().clone();
        ask(json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        // Approved while everything was simulated: it never goes to the real one.
        for x in ["messages", "completions"] { ask(json!({"do":"cloud_simulate","provider":x,"state":"limit"})).unwrap(); }
        let old = queue("Said to a simulation").unwrap();
        b.a.groq_connect_by(KEY, &|_| Ok((200, json!({"data":[{"id":MODEL}]})))).unwrap();
        assert_eq!(queue(&"long ".repeat(4000)), Err("CLOUD_TOO_LARGE"));
        let new = queue("Is seven prime?").unwrap();
        assert_eq!(task(&new)["state"], "waiting");
        let wire = fake(good);
        b.a.groq_send(store::now_ms() + 3_600_000, &wire).unwrap();
        b.a.groq_send(store::now_ms() + 7_200_000, &wire).unwrap();
        assert_eq!((task(&old)["state"].clone(), task(&old)["data"]["error"].clone()), (json!("failed"), json!("CLOUD_TARGET_CHANGED")));
        let sent = wire.0.lock().unwrap().clone();
        assert_eq!((sent.len(), sent[0]["messages"][1]["content"].clone(), sent[0]["model"].clone()), (1, json!("Is seven prime?"), json!(MODEL)));
        let t = task(&new);
        assert_eq!((t["state"].clone(), t["data"]["answer"]["text"].clone(), t["data"]["answer"]["cloud"].clone(), t["data"]["answer"]["simulated"].clone()), (json!("done"), json!("Looks right."), json!(true), json!(false)));
        // A used-up plan is waited for; an unclear end and a refused key are not tried again.
        for (code, state, why) in [(429, "waiting", ""), (401, "failed", "CLOUD_KEY_REFUSED"), (404, "failed", "CLOUD_MODEL_GONE"), (413, "failed", "CLOUD_TOO_LARGE"), (0, "failed", "CLOUD_UNSURE")] {
            let id = queue(&format!("Case {code}")).unwrap();
            b.a.groq_send(store::now_ms(), &fake(move || if code == 0 { Err("CLOUD_UNSURE") } else { Ok((code, Value::Null)) })).unwrap();
            let t = task(&id);
            assert_eq!((t["state"].as_str().unwrap(), t["data"]["error"].as_str().unwrap_or("")), (state, why), "{code}");
            if state == "waiting" { ask(json!({"do":"cloud_cancel","id":id})).unwrap(); }
        }
        // The emergency stop, the permission and a key taken back each keep it here.
        let id = queue("Held back").unwrap();
        let wire = fake(|| panic!("sent"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(b.a.groq_send(store::now_ms(), &wire), Err("EMERGENCY_STOP_LATCHED"));
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        ask(json!({"do":"set_permission","key":"cloud","project_id":null,"on":false})).unwrap();
        b.a.groq_send(store::now_ms(), &wire).unwrap();
        assert_eq!(task(&id)["state"], "waiting");
        ask(json!({"do":"set_permission","key":"cloud","project_id":null,"on":true})).unwrap();
        b.a.groq_disconnect().unwrap();
        b.a.cloud_tick(store::now_ms() + 3_600_000).unwrap();
        assert_eq!(task(&id)["data"]["error"], "CLOUD_TARGET_CHANGED", "nor does the simulation answer it");
    }
}
