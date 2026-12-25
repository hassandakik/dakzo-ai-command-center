//! A short message to the owner's phone when something finished or waits. It
//! goes through ntfy.sh, a free service without an account: whoever knows the
//! channel's name can read it, so the name is long and random, and a message
//! says only that something happened unless the owner wants the names as well.
//! Nothing can be answered or approved from there.
use super::{files, ledger, redact::redact, store::{self, R}, web, Assistant};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

const SLOT: &str = "phone";
const KINDS: [&str; 4] = ["approval", "done", "problem", "event"];
type Post<'a> = &'a dyn Fn(&Value) -> R<u16>;

/// What kind of news a notification is; the rest stays on this computer.
fn kind(n: &Value) -> Option<&'static str> {
    match (n["severity"].as_str()?, n["title"].as_str()?) {
        ("approval", _) => Some("approval"),
        (_, "An event starts soon") => Some("event"),
        (_, "Roadmap needs you") => Some("approval"),
        (_, "Task finished" | "Roadmap finished" | "Work done overnight" | "Task ended without its evidence" | "A model was downloaded" | "A waiting question has an answer") => Some("done"),
        ("error", _) | (_, "Something DAKZO depends on changed") => Some("problem"),
        _ => None,
    }
}
fn state(db: &rusqlite::Connection) -> Value { store::setting(db, SLOT).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({})) }
fn save(db: &rusqlite::Connection, v: &Value) -> R<()> { store::exec(db, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&SLOT, &v.to_string()]).map(|_| ()) }
fn newest(db: &rusqlite::Connection) -> R<i64> { db.query_row("SELECT COALESCE(MAX(id),0) FROM notifications", [], |r| r.get(0)).map_err(store::db_err) }

impl Assistant {
    /// The channel's name is shown, because it has to be typed into the phone.
    pub(super) fn phone(&self) -> R<Value> {
        let s = state(&*self.inner.db()?);
        let channel = self.keys().secret(SLOT, None);
        Ok(json!({"on":s["on"] == true && channel.is_some(),"channel":channel,"kinds":s["kinds"].as_array().cloned().unwrap_or_else(|| KINDS.iter().map(|k| json!(k)).collect()),"names":s["names"] == true,"sent_ms":s["sent_ms"],"error":s["error"]}))
    }
    /// `words`: how each kind is said, in the owner's language.
    pub(super) fn phone_set(&self, on: bool, kinds: &[String], names: bool, words: &Value, renew: bool) -> R<Value> {
        let fine = |k: &str| words[k].as_str().is_some_and(|w| !w.trim().is_empty() && w.chars().count() <= 120 && !w.chars().any(char::is_control));
        if kinds.iter().any(|k| !KINDS.contains(&k.as_str())) || on && !KINDS.iter().all(|k| fine(k)) { return Err("PHONE_REJECTED") }
        let was = self.phone()?;
        if on && (renew || was["channel"].is_null()) { self.keys().set_secret(SLOT, None, &format!("dakzo-{}", store::id().replace('-', "")))? }
        let db = self.inner.db()?;
        // Only what happens from now on.
        let since = if was["on"] == true { state(&db)["seen"].as_i64().unwrap_or(0) } else { newest(&db)? };
        save(&db, &json!({"on":on,"kinds":kinds,"names":names,"words":words,"seen":since,"sent_ms":state(&db)["sent_ms"],"error":Value::Null}))?;
        if was["on"] != on { ledger::add(&self.inner, &db, "phone", if on { "Switched on messages to the phone" } else { "Switched off messages to the phone" }, "")? }
        drop(db);
        self.phone()
    }
    pub(super) fn phone_test(&self, text: &str) -> R<Value> { self.phone_test_by(text, &web::ntfy) }
    fn phone_test_by(&self, text: &str, post: Post) -> R<Value> {
        (self.inner.fence)()?;
        if state(&*self.inner.db()?)["on"] != true { return Err("PHONE_OFF") }
        let channel = self.keys().secret(SLOT, None).ok_or("PHONE_OFF")?;
        sent(post(&json!({"topic":channel,"title":"DAKZO","message":files::clip(text, 200)}))?)?;
        Ok(Value::Null)
    }
    /// Sends what is new as one message. Called from the clock; it never waits for the network there.
    pub(super) fn tell_phone(&self) {
        static BUSY: AtomicBool = AtomicBool::new(false);
        if !self.inner.db().is_ok_and(|db| state(&db)["on"] == true) || BUSY.swap(true, Ordering::SeqCst) { return }
        let a = Assistant { inner: self.inner.clone() };
        if std::thread::Builder::new().name("dakzo-phone".into()).spawn(move || { let _ = a.tell_phone_by(store::now_ms(), &web::ntfy); BUSY.store(false, Ordering::SeqCst); }).is_err() { BUSY.store(false, Ordering::SeqCst) }
    }
    fn tell_phone_by(&self, now: i64, post: Post) -> R<bool> {
        (self.inner.fence)()?;
        let Some(channel) = self.keys().secret(SLOT, None) else { return Ok(false) };
        let (s, new) = {
            let db = self.inner.db()?;
            let s = state(&db);
            if s["on"] != true { return Ok(false) }
            // What could not be sent for an hour is no news any more.
            let new = store::rows(&db, "SELECT id,severity,title,body,created_ms FROM notifications WHERE id>?1 AND created_ms>?2 ORDER BY id", &[&s["seen"].as_i64().unwrap_or(0), &(now - 3_600_000)])?;
            (s, new)
        };
        let Some(last) = new.last().and_then(|n| n["id"].as_i64()) else { return Ok(false) };
        let wanted = |k: &str| s["kinds"].as_array().is_some_and(|l| l.iter().any(|x| x == k));
        let mut lines: Vec<String> = vec![];
        let mut urgent = false;
        for n in &new {
            let Some(k) = kind(n).filter(|k| wanted(k)) else { continue };
            urgent |= k == "approval" || k == "event";
            let mut line = s["words"][k].as_str().unwrap_or("DAKZO").to_owned();
            if s["names"] == true { if let Some(b) = n["body"].as_str().filter(|b| !b.trim().is_empty()) { line = format!("{line}: {}", files::clip(redact(b).lines().next().unwrap_or(""), 100)) } }
            if !lines.contains(&line) { lines.push(line) }
        }
        lines.truncate(6);
        let outcome = if lines.is_empty() { Ok(()) } else { post(&json!({"topic":channel,"title":"DAKZO","message":lines.join("\n"),"priority":if urgent { 4 } else { 3 }})).and_then(sent) };
        let db = self.inner.db()?;
        let mut s = state(&db);
        // Not reached: tried again. It may have arrived: not again, or it would ring twice.
        if outcome != Err("PHONE_NOT_REACHABLE") { s["seen"] = last.into() }
        if !lines.is_empty() { s["error"] = outcome.err().map_or(Value::Null, Value::from); if outcome.is_ok() { s["sent_ms"] = now.into() } }
        save(&db, &s)?;
        outcome.map(|()| !lines.is_empty())
    }
}
fn sent(code: u16) -> R<()> { match code { 200..=299 => Ok(()), 429 => Err("PHONE_BUSY"), _ => Err("PHONE_REFUSED") } }

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::sync::Mutex;
    #[test]
    fn the_phone_hears_once_what_was_chosen_and_nothing_private() {
        let b = Bench::new();
        let words = json!({"approval":"DAKZO needs you","done":"A task finished","problem":"Something went wrong","event":"An event starts soon"});
        let all = Mutex::new(vec![]);
        let post = |v: &Value| -> R<u16> { all.lock().unwrap().push(v.clone()); Ok(200) };
        let tell = |s: &str, t: &str, body: &str| store::notify(&b.a.inner.db().unwrap(), s, t, body, None).unwrap();
        let now = store::now_ms;
        tell("info", "Task finished", "Old");
        assert_eq!(b.a.tell_phone_by(now(), &post), Ok(false), "off at first");
        assert_eq!(b.a.phone_test_by("Hello", &post), Err("PHONE_OFF"));
        let on = |kinds: &[&str], names: bool, renew: bool| b.a.phone_set(true, &kinds.iter().map(|k| k.to_string()).collect::<Vec<_>>(), names, &words, renew).unwrap();
        let channel = on(&["approval", "done"], false, false)["channel"].as_str().unwrap().to_owned();
        assert!(channel.starts_with("dakzo-") && channel.len() == 38);
        assert_eq!(b.a.tell_phone_by(now(), &post), Ok(false), "nothing from before");
        tell("info", "Task finished", "Letter to Anna"); tell("info", "Task finished", "Another"); tell("approval", "Approval needed", "Edit x"); tell("error", "Task failed", "Third"); tell("info", "Daily summary", "Private");
        assert_eq!(b.a.tell_phone_by(now(), &post), Ok(true));
        assert_eq!(b.a.tell_phone_by(now(), &post), Ok(false));
        assert_eq!(*all.lock().unwrap(), [json!({"topic":channel,"title":"DAKZO","message":"A task finished\nDAKZO needs you","priority":4})]);
        // With names, but still without what looks like a secret. Not reached is tried again, for an hour.
        on(&["done"], true, false);
        tell("info", "Task finished", "Write to sam, password=\"hunter2hunter2\"");
        assert_eq!(b.a.tell_phone_by(now(), &|_| Err("PHONE_NOT_REACHABLE")), Err("PHONE_NOT_REACHABLE"));
        assert_eq!(b.a.phone().unwrap()["error"], "PHONE_NOT_REACHABLE");
        assert_eq!(b.a.tell_phone_by(now(), &post), Ok(true));
        let last = all.lock().unwrap().last().unwrap()["message"].as_str().unwrap().to_owned();
        assert!(last.starts_with("A task finished: Write to sam") && !last.contains("hunter2"), "{last}");
        tell("info", "Task finished", "Late");
        assert_eq!(b.a.tell_phone_by(now() + 3_700_000, &post), Ok(false));
        // A new channel shuts out whoever knew the old one; the name is in no backup.
        assert_ne!(on(&["done"], false, true)["channel"], channel.as_str());
        assert!(!store::setting(&b.a.inner.db().unwrap(), "phone").unwrap().contains("dakzo-"));
        b.stop.store(true, Ordering::SeqCst);
        tell("info", "Task finished", "Stopped");
        assert!(b.a.tell_phone_by(now(), &|_| panic!("sent")).is_err());
        assert_eq!(b.a.phone_set(true, &["all".into()], false, &words, false), Err("PHONE_REJECTED"));
    }
}
