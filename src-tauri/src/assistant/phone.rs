//! A short message to the owner's phone when something finished or waits. It
//! goes through ntfy.sh, a free service without an account: whoever knows the
//! channel's name can read it, so the name is long and random, and a message
//! says only that something happened unless the owner wants the names as well.
//! Once a day it can also say what the day brings. Nothing can be answered or approved from there.
use super::{files, ledger, permissions, redact::redact, store::{self, R}, web, Assistant};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

const SLOT: &str = "phone";
const KINDS: [&str; 4] = ["approval", "done", "problem", "event"];
/// The words of the morning message; `{n}` is a number.
const MORNING: [&str; 5] = ["hello", "events", "finished", "waiting", "calm"];
type Post<'a> = &'a dyn Fn(&Value) -> R<u16>;

/// What kind of news a notification is; the rest stays on this computer.
fn kind(n: &Value) -> Option<&'static str> {
    match (n["severity"].as_str()?, n["title"].as_str()?) {
        ("approval", _) => Some("approval"),
        (_, "An event starts soon") => Some("event"),
        (_, "Roadmap needs you") => Some("approval"),
        (_, "Task finished" | "Roadmap finished" | "Work done overnight" | "Task ended without its evidence" | "A model was downloaded" | "A waiting question has an answer" | "A change is online") => Some("done"),
        ("error", _) | (_, "Something DAKZO depends on changed" | "A real application changed") => Some("problem"),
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
        Ok(json!({"on":s["on"] == true && channel.is_some(),"channel":channel,"kinds":s["kinds"].as_array().cloned().unwrap_or_else(|| KINDS.iter().map(|k| json!(k)).collect()),"names":s["names"] == true,"morning":s["morning"],"sent_ms":s["sent_ms"],"error":s["error"]}))
    }
    /// `words`: how each kind is said, in the owner's language.
    pub(super) fn phone_set(&self, on: bool, kinds: &[String], names: bool, words: &Value, renew: bool, morning: Option<&str>) -> R<Value> {
        let fine = |k: &str| words[k].as_str().is_some_and(|w| !w.trim().is_empty() && w.chars().count() <= 120 && !w.chars().any(char::is_control));
        if kinds.iter().any(|k| !KINDS.contains(&k.as_str())) || on && !KINDS.iter().all(|k| fine(k)) { return Err("PHONE_REJECTED") }
        if let Some(at) = morning {
            let time = at.split_once(':').filter(|(h, m)| h.len() == 2 && m.len() == 2 && h.parse::<u8>().is_ok_and(|h| h < 24) && m.parse::<u8>().is_ok_and(|m| m < 60));
            if time.is_none() || on && !MORNING.iter().all(|k| fine(k)) { return Err("PHONE_REJECTED") }
        }
        let was = self.phone()?;
        if on && (renew || was["channel"].is_null()) { self.keys().set_secret(SLOT, None, &format!("dakzo-{}", store::id().replace('-', "")))? }
        let db = self.inner.db()?;
        // Only what happens from now on.
        let since = if was["on"] == true { state(&db)["seen"].as_i64().unwrap_or(0) } else { newest(&db)? };
        // A time that has passed today counts from tomorrow on.
        let said = if was["on"] == true && was["morning"].as_str() == morning { state(&db)["said"].clone() } else { morning.map(|at| clock(&db, store::now_ms()).map(|(day, time)| (time.as_str() >= at).then_some(day))).transpose()?.flatten().into() };
        save(&db, &json!({"morning":morning,"said":said,"on":on,"kinds":kinds,"names":names,"words":words,"seen":since,"sent_ms":state(&db)["sent_ms"],"error":Value::Null}))?;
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
        if std::thread::Builder::new().name("dakzo-phone".into()).spawn(move || { let _ = a.tell_phone_by(store::now_ms(), &web::ntfy); let _ = a.tell_morning_by(store::now_ms(), &web::ntfy); BUSY.store(false, Ordering::SeqCst); }).is_err() { BUSY.store(false, Ordering::SeqCst) }
    }
    /// What today brings and what is waiting, once a day at the chosen time. If
    /// the computer was off then, up to six hours later; after that not at all.
    fn tell_morning_by(&self, now: i64, post: Post) -> R<bool> {
        (self.inner.fence)()?;
        let Some(channel) = self.keys().secret(SLOT, None) else { return Ok(false) };
        let (day, text) = {
            let db = self.inner.db()?;
            let s = state(&db);
            let (day, time) = clock(&db, now)?;
            let Some(at) = s["morning"].as_str().filter(|_| s["on"] == true && s["said"] != *day) else { return Ok(false) };
            let minutes = |t: &str| t.split_once(':').and_then(|(h, m)| Some(h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?)).unwrap_or(0);
            if !(0..360).contains(&(minutes(&time) - minutes(at))) { return Ok(false) }
            (day, morning(&db, &s, now)?)
        };
        let outcome = post(&json!({"topic":channel,"title":"DAKZO","message":text,"priority":3})).and_then(sent);
        let db = self.inner.db()?;
        let mut s = state(&db);
        if outcome != Err("PHONE_NOT_REACHABLE") { s["said"] = day.into() }
        s["error"] = outcome.err().map_or(Value::Null, Value::from);
        if outcome.is_ok() { s["sent_ms"] = now.into() }
        save(&db, &s)?;
        outcome.map(|()| true)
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
/// The day and the time on this computer's clock.
fn clock(db: &rusqlite::Connection, ms: i64) -> R<(String, String)> { db.query_row("SELECT date(?1/1000,'unixepoch','localtime'),strftime('%H:%M',?1/1000,'unixepoch','localtime')", [ms], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store::db_err) }
/// Numbers only, unless the owner allowed names. Then at most six events, with their time.
fn morning(db: &rusqlite::Connection, s: &Value, now: i64) -> R<String> {
    let count = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> R<i64> { db.query_row(sql, p, |r| r.get(0)).map_err(store::db_err) };
    let word = |k: &str, n: i64| s["words"][k].as_str().unwrap_or("DAKZO").replace("{n}", &n.to_string());
    let mut lines = vec![word("hello", 0)];
    if permissions::on(db, "calendar") {
        let (from, to): (i64, i64) = db.query_row("SELECT CAST(strftime('%s',d,'utc') AS INTEGER)*1000,CAST(strftime('%s',datetime(d,'+1 day'),'utc') AS INTEGER)*1000 FROM (SELECT datetime(?1/1000,'unixepoch','localtime','start of day') AS d)", [now], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store::db_err)?;
        let today = super::calendar::between(db, from, to)?;
        if !today.is_empty() { lines.push(word("events", today.len() as i64)) }
        if s["names"] == true {
            for e in today.iter().take(6) {
                let at = e["at_ms"].as_i64().unwrap_or(from);
                let time = if e["event"]["all_day"] == true || at < from { String::new() } else { clock(db, at)?.1 + " " };
                lines.push(format!("• {time}{}", files::clip(redact(e["event"]["title"].as_str().unwrap_or("")).lines().next().unwrap_or(""), 80)));
            }
        }
    }
    let done = count("SELECT COUNT(*) FROM runs WHERE status='completed' AND ended_ms>?1 AND ended_ms<=?2", &[&(now - 86_400_000), &now])?;
    if done > 0 { lines.push(word("finished", done)) }
    let waits = count("SELECT (SELECT COUNT(*) FROM approvals WHERE status='pending')+(SELECT COUNT(*) FROM service_actions WHERE status='pending')", &[])?;
    if waits > 0 { lines.push(word("waiting", waits)) }
    if lines.len() == 1 { lines.push(word("calm", 0)) }
    Ok(lines.join("\n"))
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
        let on = |kinds: &[&str], names: bool, renew: bool| b.a.phone_set(true, &kinds.iter().map(|k| k.to_string()).collect::<Vec<_>>(), names, &words, renew, None).unwrap();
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
        assert_eq!(b.a.phone_set(true, &["all".into()], false, &words, false, None), Err("PHONE_REJECTED"));
    }
    #[test]
    fn the_morning_message_comes_once_a_day_and_names_events_only_if_allowed() {
        let b = Bench::new();
        let words = json!({"approval":"a","done":"d","problem":"p","event":"e","hello":"Good morning.","events":"Events today: {n}","finished":"Tasks finished since yesterday: {n}","waiting":"Waiting for you: {n}","calm":"Nothing is waiting for you."});
        let all = Mutex::new(vec![]);
        let post = |v: &Value| -> R<u16> { all.lock().unwrap().push(v["message"].as_str().unwrap().to_owned()); Ok(200) };
        let set = |names: bool, at: Option<&str>| b.a.phone_set(true, &[], names, &words, false, at);
        for wrong in ["7:30", "24:00", "07:60", "early"] { assert_eq!(set(false, Some(wrong)), Err("PHONE_REJECTED"), "{wrong}") }
        assert_eq!(b.a.phone_set(true, &[], false, &json!({"approval":"a","done":"d","problem":"p","event":"e"}), false, Some("07:30")), Err("PHONE_REJECTED"), "without its words");
        // A morning far enough ahead that nothing of today counts.
        let at = |day: i64, time: &str| -> i64 { b.a.inner.db().unwrap().query_row("SELECT CAST(strftime('%s',date(?1/1000,'unixepoch','localtime',?2)||' '||?3,'utc') AS INTEGER)*1000", rusqlite::params![store::now_ms(), format!("+{day} days"), time], |r| r.get(0)).unwrap() };
        set(false, None).unwrap();
        assert_eq!(b.a.tell_morning_by(at(2, "08:00"), &|_| panic!("sent")), Ok(false), "off at first");
        assert_eq!(set(false, Some("07:30")).unwrap()["morning"], "07:30");
        assert_eq!((b.a.tell_morning_by(at(2, "07:29"), &post), b.a.tell_morning_by(at(2, "07:31"), &post), b.a.tell_morning_by(at(2, "07:32"), &post)), (Ok(false), Ok(true), Ok(false)));
        assert_eq!(all.lock().unwrap().pop().unwrap(), "Good morning.\nNothing is waiting for you.");
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"calendar","on":true}})).unwrap();
        let event = |title: &str, from: i64, whole: bool| { let e = serde_json::from_value(json!({"uid":null,"title":title,"start_ms":from,"end_ms":from + if whole { 86_400_000 } else { 3_600_000 },"all_day":whole,"place":"","note":"","remind":null,"repeat":null,"except":[]})).unwrap(); b.a.save_event(None, e).unwrap(); };
        event("Dentist", at(3, "14:15"), false); event("Anna's birthday", at(3, "00:00"), true); event("Next day", at(4, "09:00"), false);
        b.sql("INSERT INTO service_actions(id,project_id,kind,subject,title,detail,sha256,status,created_ms) VALUES('w',NULL,'email','x','x','{}','x','pending',1)");
        // Not reached: tried again the same morning. Six hours late it is no morning any more.
        assert_eq!(b.a.tell_morning_by(at(3, "07:40"), &|_| Err("PHONE_NOT_REACHABLE")), Err("PHONE_NOT_REACHABLE"));
        assert_eq!(b.a.tell_morning_by(at(3, "13:31"), &|_| panic!("sent")), Ok(false));
        assert_eq!(b.a.tell_morning_by(at(3, "09:00"), &post), Ok(true));
        assert_eq!(all.lock().unwrap().pop().unwrap(), "Good morning.\nEvents today: 2\nWaiting for you: 1");
        set(true, Some("07:30")).unwrap();
        event("Call sam, password=\"hunter2hunter2\"", at(4, "10:00"), false);
        assert_eq!(b.a.tell_morning_by(at(4, "07:30"), &post), Ok(true));
        let said = all.lock().unwrap().pop().unwrap();
        assert!(said.starts_with("Good morning.\nEvents today: 2\n• 09:00 Next day\n• 10:00 Call sam") && !said.contains("hunter2"), "{said}");
        // What the phone service may have got is not sent twice.
        assert!(b.a.tell_morning_by(at(5, "07:30"), &|_| Ok(500)).is_err());
        assert_eq!(b.a.tell_morning_by(at(5, "07:31"), &|_| panic!("sent")), Ok(false));
        b.stop.store(true, Ordering::SeqCst);
        assert!(b.a.tell_morning_by(at(6, "07:30"), &|_| panic!("sent")).is_err());
    }
}
