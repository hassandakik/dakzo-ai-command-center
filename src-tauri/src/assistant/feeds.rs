//! Calendars that live somewhere else, such as Google or Apple, shown here.
//! The owner gives the private address the service offers for this. DAKZO only
//! ever fetches that address; it cannot change anything there. The address
//! opens the calendar for anyone who has it, so it is kept like a key.
use super::{calendar::Event, ledger, permissions, store::{self, R}, web, Assistant};
use serde_json::{json, Value};

const LIST: &str = "calendar_feeds";
fn slot(id: &str) -> String { format!("feed:{id}") }
/// The address as it is fetched, or why it is none.
fn address(text: &str) -> R<String> {
    let t = text.trim();
    let t = t.strip_prefix("webcal://").or_else(|| t.strip_prefix("webcals://")).map_or(t.to_owned(), |r| format!("https://{r}"));
    // Pages for people look similar, but are no calendars.
    if t.starts_with("https://calendar.google.com/") && !(t.starts_with("https://calendar.google.com/calendar/ical/") && t.ends_with(".ics")) { return Err("FEED_ADDRESS_WRONG") }
    let host = t.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("");
    if t.len() > 2000 || !host.contains('.') || host.contains('@') || t.chars().any(|c| c.is_control() || c.is_whitespace()) { return Err("FEED_ADDRESS_WRONG") }
    Ok(t)
}
pub(super) fn list(db: &rusqlite::Connection) -> Vec<Value> { store::setting(db, LIST).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn save(db: &rusqlite::Connection, l: &[Value]) -> R<()> { store::exec(db, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&LIST, &json!(l).to_string()]).map(|_| ()) }
fn note(db: &rusqlite::Connection, id: &str, put: &dyn Fn(&mut Value)) -> R<()> { let mut l = list(db); put(l.iter_mut().find(|f| f["id"] == id).ok_or("NOT_FOUND")?); save(db, &l) }

impl Assistant {
    pub(super) fn feeds(&self) -> R<Value> { Ok(list(&*self.inner.db()?).into()) }
    /// Remembers a calendar and hands over what it says now, to be read.
    pub(super) fn feed_add(&self, name: &str, text: &str) -> R<Value> { self.feed_add_by(name, text, &web::calendar) }
    fn feed_add_by(&self, name: &str, text: &str, get: &dyn Fn(&str) -> R<String>) -> R<Value> {
        (self.inner.fence)()?;
        permissions::used(&*self.inner.db()?, "calendar")?;
        let (name, url) = (name.trim(), address(text)?);
        if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) { return Err("TITLE_REJECTED") }
        let keys = self.keys();
        if list(&*self.inner.db()?).iter().any(|f| f["id"].as_str().and_then(|i| keys.secret(&slot(i), None)).as_deref() == Some(&url)) { return Err("FEED_ALREADY") }
        if list(&*self.inner.db()?).len() >= 10 { return Err("FEED_TOO_MANY") }
        let said = get(&url)?;
        (self.inner.fence)()?;
        let id = self.feed_keep(name, &url, json!({}))?;
        Ok(json!({"id":id,"text":said}))
    }
    /// Writes a calendar into the list; its address goes to the keys.
    pub(super) fn feed_keep(&self, name: &str, url: &str, more: Value) -> R<String> {
        (self.inner.fence)()?;
        let keys = self.keys();
        if list(&*self.inner.db()?).iter().any(|f| f["id"].as_str().and_then(|i| keys.secret(&slot(i), None)).as_deref() == Some(url)) { return Err("FEED_ALREADY") }
        let id = store::id();
        keys.set_secret(&slot(&id), None, url)?;
        let db = self.inner.db()?;
        let mut l = list(&db);
        if l.len() >= 10 { drop(db); keys.forget(&slot(&id))?; return Err("FEED_TOO_MANY") }
        let mut one = json!({"id":id,"name":name,"read_ms":Value::Null,"error":Value::Null});
        for (k, v) in more.as_object().into_iter().flatten() { one[k] = v.clone() }
        l.push(one);
        save(&db, &l)?;
        ledger::add(&self.inner, &db, "calendar", "Subscribed to a calendar", name)?;
        Ok(id)
    }
    pub(super) fn feed_address(&self, id: &str) -> R<String> { self.keys().secret(&slot(id), None).ok_or("FEED_ADDRESS_GONE") }
    /// The calendars that should be looked at again: an hour after they were
    /// read, a quarter of an hour after a look failed. The window asks once a
    /// minute, whichever page it shows and also while it is hidden.
    pub(super) fn feeds_due(&self, now: i64) -> R<Value> {
        (self.inner.fence)()?;
        let db = self.inner.db()?;
        if !permissions::on(&db, "calendar") { return Ok(json!([])) }
        let (mut l, mut due) = (list(&db), vec![]);
        for f in &mut l {
            let wait = if f["error"].is_null() { 3_600_000 } else { 900_000 };
            let last = f["read_ms"].as_i64().unwrap_or(0).max(f["tried_ms"].as_i64().unwrap_or(0));
            // A clock that was set back must not stop this for years.
            if (0..wait).contains(&(now - last)) { continue }
            f["tried_ms"] = now.into();
            due.push(f["id"].clone());
        }
        if !due.is_empty() { save(&db, &l)? }
        Ok(due.into())
    }
    pub(super) fn feed_get(&self, id: &str) -> R<Value> {
        let apple = list(&*self.inner.db()?).iter().any(|f| f["id"] == id && f["apple"] == true);
        if apple { self.feed_get_by(id, &|url| self.apple_read(url)) } else { self.feed_get_by(id, &web::calendar) }
    }
    fn feed_get_by(&self, id: &str, get: &dyn Fn(&str) -> R<String>) -> R<Value> {
        (self.inner.fence)()?;
        permissions::used(&*self.inner.db()?, "calendar")?;
        let url = self.keys().secret(&slot(id), None).ok_or("FEED_ADDRESS_GONE")?;
        // What was read before stays, with the reason why it is not newer.
        get(&url).map(|t| json!({"text":t})).inspect_err(|code| { if let Ok(db) = self.inner.db() { let _ = note(&db, id, &|f| f["error"] = json!(code)); } })
    }
    /// The events as the window read them, all in the place of those before.
    pub(super) fn feed_events(&self, id: &str, events: Vec<Event>, left_out: i64) -> R<Value> {
        let db = self.inner.db()?;
        permissions::need(&db, "calendar")?;
        if events.len() > 5000 { return Err("EVENT_REJECTED") }
        let (all, now) = (events.len(), store::now_ms());
        let good: Vec<Event> = events.into_iter().filter_map(|e| e.checked().ok()).collect();
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        note(&t, id, &|f| { f["read_ms"] = now.into(); f["error"] = Value::Null; f["events"] = good.len().into(); f["left_out"] = (left_out.max(0) + (all - good.len()) as i64).into() })?;
        store::exec(&t, "DELETE FROM records WHERE kind='feed_event' AND state=?1", &[&id])?;
        for e in &good { store::exec(&t, "INSERT INTO records VALUES(?1,NULL,NULL,'feed_event',?2,?3,?4,?5,?5)", &[&store::id(), &e.title(), &id, &serde_json::to_string(e).map_err(|_| "EVENT_REJECTED")?, &now])?; }
        t.commit().map_err(store::db_err)?;
        Ok(json!({"events":good.len()}))
    }
    pub(super) fn feed_remove(&self, id: &str) -> R<Value> {
        self.keys().forget(&slot(id))?;
        let db = self.inner.db()?;
        let mut l = list(&db);
        l.retain(|f| f["id"] != id);
        save(&db, &l)?;
        store::exec(&db, "DELETE FROM records WHERE kind='feed_event' AND state=?1", &[&id])?;
        ledger::add(&self.inner, &db, "calendar", "Removed a subscribed calendar", "")?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    #[test]
    fn a_calendar_from_elsewhere_is_shown_and_never_changed_here() {
        let b = Bench::new();
        let secret = "https://calendar.google.com/calendar/ical/sam%40shop.example/private-0123/basic.ics";
        let get = |_: &str| -> R<String> { Ok("BEGIN:VCALENDAR".into()) };
        assert_eq!(b.a.feed_add_by("Work", secret, &get), Err("PERMISSION_OFF"));
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"calendar","on":true}})).unwrap();
        for wrong in ["", "calendar", "http://example.com/a.ics", "https://user@example.com/a.ics", "https://calendar.google.com/calendar/u/0/r", "https://localhost/a.ics", "https://example.com/a b.ics"] { assert_eq!(b.a.feed_add_by("Work", wrong, &|_| panic!("asked")), Err("FEED_ADDRESS_WRONG"), "{wrong}") }
        assert_eq!(address("webcal://p01-caldav.icloud.com/published/2/abc").unwrap(), "https://p01-caldav.icloud.com/published/2/abc");
        let id = b.a.feed_add_by("Work", secret, &|u| { assert_eq!(u, secret); get(u) }).unwrap()["id"].as_str().unwrap().to_owned();
        assert_eq!(b.a.feed_add_by("Again", secret, &get), Err("FEED_ALREADY"));
        let e = |title: &str| -> Event { serde_json::from_value(json!({"uid":"u1","title":title,"start_ms":1_798_000_000_000i64,"end_ms":1_798_000_600_000i64,"all_day":false,"place":"","note":"","remind":null,"repeat":null,"except":[]})).unwrap() };
        b.a.feed_events(&id, vec![e("Meeting"), e("")], 1).unwrap();
        b.a.feed_events(&id, vec![e("Meeting at ten")], 0).unwrap();
        let week = b.a.calendar(1_797_900_000_000, 1_798_100_000_000).unwrap();
        assert_eq!((week["events"].as_array().unwrap().len(), week["events"][0]["event"]["title"].clone(), week["events"][0]["feed"].clone(), week["total"].clone()), (1, json!("Meeting at ten"), json!(id), json!(0)));
        // It is not the owner's event: no change, no deletion, not in the owner's file, and its address in no answer.
        let one = week["events"][0]["id"].as_str().unwrap();
        assert!(b.a.save_event(Some(one), e("Mine")).is_err() && b.a.delete_event(one).is_err());
        assert_eq!(b.a.all_events().unwrap(), json!([]));
        assert!(!b.a.feeds().unwrap().to_string().contains("private-0123"));
        // Each is looked at again after an hour, whichever page is open, and never by two askers at once.
        let now = store::now_ms();
        assert_eq!((b.a.feeds_due(now), b.a.feeds_due(now + 3_700_000), b.a.feeds_due(now + 3_700_001)), (Ok(json!([])), Ok(json!([id])), Ok(json!([]))));
        assert_eq!(b.a.feeds_due(now - 400 * 86_400_000), Ok(json!([id])), "the clock was set back");
        // A failed look keeps what was read and says so.
        assert_eq!(b.a.feed_get_by(&id, &|_| Err("FEED_NOT_REACHABLE")), Err("FEED_NOT_REACHABLE"));
        assert_eq!(b.a.feeds().unwrap()[0]["error"], "FEED_NOT_REACHABLE");
        assert_eq!((b.a.feeds_due(now + 1_000_000), b.a.feeds_due(now + 1_000_001)), (Ok(json!([id])), Ok(json!([]))), "sooner again after a failure");
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"calendar","on":false}})).unwrap();
        assert_eq!(b.a.feeds_due(now + 90_000_000), Ok(json!([])), "not without the permission");
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"calendar","on":true}})).unwrap();
        assert_eq!(b.a.calendar(1_797_900_000_000, 1_798_100_000_000).unwrap()["events"].as_array().unwrap().len(), 1);
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.feed_get_by(&id, &|_| panic!("asked")).is_err() && b.a.feeds_due(now + 90_000_000).is_err());
        b.a.feed_remove(&id).unwrap();
        assert_eq!((b.a.feeds().unwrap(), b.a.calendar(1_797_900_000_000, 1_798_100_000_000).unwrap()["events"].clone()), (json!([]), json!([])));
        assert!(b.a.keys().secret(&slot(&id), None).is_none());
    }
}
