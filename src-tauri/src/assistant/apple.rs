//! The owner's own Apple calendar, over the open way CalDAV that Apple offers
//! for other programs, with a password made only for this. Reading works like
//! any calendar from elsewhere. Writing is one event at a time: the owner sees
//! exactly what changes and approves it, and what somebody changed there in
//! the meantime is never overwritten. Events with guests are not touched,
//! because Apple would write to the guests.
use super::{calendar::Event, feeds, files, ledger, permissions, services, store::{self, R}, web, Assistant};
use quick_xml::events::Event as Xml;
use serde_json::{json, Value};

pub(super) const HOME: &str = "https://caldav.icloud.com/";
const SLOT: &str = "calendar:apple";
const DAY: i64 = 86_400_000;

pub(super) struct Ask<'a> { pub way: &'static str, pub url: &'a str, pub depth: Option<&'static str>, pub kind: &'static str, pub only_if: Option<(&'static str, &'a str)>, pub body: String }
pub(super) struct Said { pub code: u16, pub mark: String, pub text: String }
pub(super) type Dav<'a> = &'a dyn Fn(&Ask) -> R<Said>;

/// Only Apple's own calendar servers, whatever an answer names.
pub(super) fn own(url: &str) -> R<String> {
    let u: tauri::Url = url.parse().map_err(|_| "APPLE_ANSWER_ODD")?;
    let host = u.host_str().unwrap_or("");
    let part = host.strip_suffix("-caldav.icloud.com").and_then(|p| p.strip_prefix('p')).is_some_and(|n| !n.is_empty() && n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit()));
    if u.scheme() != "https" || !(host == "caldav.icloud.com" || part) || !matches!(u.port_or_known_default(), Some(443)) || !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() || url.len() > 1000 { return Err("APPLE_ANSWER_ODD") }
    Ok(u.into())
}
fn join(base: &str, to: &str) -> R<String> { own(base.parse::<tauri::Url>().map_err(|_| "APPLE_ANSWER_ODD")?.join(to.trim()).map_err(|_| "APPLE_ANSWER_ODD")?.as_str()) }

/// XML as a tree; the prefix of a name says nothing here.
#[derive(Default, Debug)]
struct Node { name: String, attr: Vec<String>, text: String, kids: Vec<Node> }
impl Node {
    fn read(text: &str) -> R<Node> {
        let odd = "APPLE_ANSWER_ODD";
        let mut reader = quick_xml::Reader::from_reader(text.as_bytes());
        let mut open = vec![Node::default()];
        let node = |e: &quick_xml::events::BytesStart| Node { name: e.local_name().as_ref().to_ascii_lowercase(), attr: e.attributes().flatten().map(|a| a.value.to_string()).collect(), ..Node::default() };
        let mut count = 0;
        loop {
            count += 1;
            if count > 400_000 || open.len() > 60 { return Err(odd) }
            match reader.read_event().map_err(|_| odd)? {
                Xml::Start(e) => open.push(node(&e)),
                Xml::Empty(e) => { let n = node(&e); open.last_mut().ok_or(odd)?.kids.push(n) }
                Xml::End(_) => { let n = open.pop().ok_or(odd)?; open.last_mut().ok_or(odd)?.kids.push(n) }
                Xml::Text(t) => open.last_mut().ok_or(odd)?.text.push_str(&t),
                Xml::CData(t) => open.last_mut().ok_or(odd)?.text.push_str(&t),
                Xml::GeneralRef(r) => { let c = super::documents::entity(&r); open.last_mut().ok_or(odd)?.text.push_str(&c) }
                Xml::Eof => return if open.len() == 1 { open.pop().ok_or(odd) } else { Err(odd) },
                _ => {}
            }
        }
    }
    fn all<'a>(&'a self, name: &str, out: &mut Vec<&'a Node>) { for k in &self.kids { if k.name == name { out.push(k) } k.all(name, out) } }
    fn find(&self, name: &str) -> Option<&Node> { let mut v = vec![]; self.all(name, &mut v); v.into_iter().next() }
    fn href(&self, inside: &str) -> Option<&str> { Some(self.find(inside)?.find("href")?.text.trim()) }
}
fn why(code: u16) -> &'static str { match code { 401 => "APPLE_KEY_REFUSED", 403 => "APPLE_NO_RIGHT", 404 | 410 => "APPLE_GONE", 412 => "APPLE_CHANGED", 429 | 503 => "APPLE_BUSY", _ => "APPLE_NOT_REACHABLE" } }
fn look(dav: Dav, way: &'static str, url: &str, depth: &'static str, body: &str) -> R<Node> {
    let s = dav(&Ask { way, url, depth: Some(depth), kind: "application/xml; charset=utf-8", only_if: None, body: format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>{body}") })?;
    if s.code != 207 { return Err(if s.code == 200 { "APPLE_ANSWER_ODD" } else { why(s.code) }) }
    Node::read(&s.text)
}
/// The calendars the owner can write to.
fn calendars(dav: Dav) -> R<Vec<Value>> {
    let who = look(dav, "PROPFIND", HOME, "0", r#"<d:propfind xmlns:d="DAV:"><d:prop><d:current-user-principal/></d:prop></d:propfind>"#)?;
    let who = join(HOME, who.href("current-user-principal").ok_or("APPLE_ANSWER_ODD")?)?;
    let home = look(dav, "PROPFIND", &who, "0", r#"<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><c:calendar-home-set/></d:prop></d:propfind>"#)?;
    let home = join(&who, home.href("calendar-home-set").ok_or("APPLE_ANSWER_ODD")?)?;
    let all = look(dav, "PROPFIND", &home, "1", r#"<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:displayname/><d:resourcetype/><d:current-user-privilege-set/><c:supported-calendar-component-set/></d:prop></d:propfind>"#)?;
    let (mut found, mut out) = (vec![], vec![]);
    all.all("response", &mut found);
    for r in found.into_iter().take(200) {
        let kind = r.find("resourcetype");
        if !kind.is_some_and(|k| k.find("calendar").is_some()) || kind.is_some_and(|k| k.find("subscribed").is_some()) { continue }
        // Lists of reminders look the same, but hold no events.
        let mut holds = vec![];
        if let Some(c) = r.find("supported-calendar-component-set") { c.all("comp", &mut holds) }
        if !holds.is_empty() && !holds.iter().any(|c| c.attr.iter().any(|a| a == "VEVENT")) { continue }
        let write = r.find("current-user-privilege-set").is_none_or(|p| ["write", "write-content", "all"].iter().any(|w| p.find(w).is_some()));
        let Some(url) = r.kids.iter().find(|k| k.name == "href").and_then(|h| join(&home, &h.text).ok()) else { continue };
        let name: String = r.find("displayname").map(|n| n.text.trim().chars().filter(|c| !c.is_control() && !super::mail::hidden(*c)).take(60).collect()).unwrap_or_default();
        out.push(json!({"url":url,"name":if name.is_empty() { "iCloud".into() } else { name },"write":write}));
    }
    Ok(out)
}
const OPEN: &str = r#"<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:getetag/><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT">"#;
const SHUT: &str = "</c:comp-filter></c:comp-filter></c:filter></c:calendar-query>";
/// The events of a time as one calendar file, for the window to read.
fn events(dav: Dav, url: &str, from: &str, to: &str) -> R<String> {
    let all = look(dav, "REPORT", url, "1", &format!("{OPEN}<c:time-range start=\"{from}\" end=\"{to}\"/>{SHUT}"))?;
    let mut found = vec![];
    all.all("calendar-data", &mut found);
    let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    for d in found {
        for l in d.text.lines() {
            let l = l.trim_end_matches('\r');
            if l.is_empty() || ["BEGIN:VCALENDAR", "END:VCALENDAR", "VERSION:", "PRODID:", "CALSCALE:", "METHOD:"].iter().any(|h| l.starts_with(h)) { continue }
            out += l;
            out += "\r\n";
        }
        if out.len() > 10 << 20 { return Err("FEED_TOO_LARGE") }
    }
    Ok(out + "END:VCALENDAR\r\n")
}
fn xml(t: &str) -> String { t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
/// One event as it stands there: where, its mark, and its whole text.
fn one(dav: Dav, url: &str, uid: &str) -> R<(String, String, String)> {
    let all = look(dav, "REPORT", url, "1", &format!("{OPEN}<c:prop-filter name=\"UID\"><c:text-match collation=\"i;octet\">{}</c:text-match></c:prop-filter>{SHUT}", xml(uid)))?;
    let mut found = vec![];
    all.all("response", &mut found);
    // The server may look for a part of the mark only.
    found.into_iter().find_map(|r| {
        let text = r.find("calendar-data")?.text.trim().to_owned();
        let same = lines(&text).iter().any(|l| l.0 == "UID" && l.2 == uid);
        same.then(|| Some((join(url, &r.kids.iter().find(|k| k.name == "href")?.text).ok()?, r.find("getetag")?.text.trim().to_owned(), text)))?
    }).ok_or("APPLE_GONE")
}
/// Name, whole line and value of each line, with folded ones put together.
fn lines(text: &str) -> Vec<(String, String, String)> {
    let mut all: Vec<String> = vec![];
    for l in text.lines() { let l = l.trim_end_matches('\r'); if l.starts_with([' ', '\t']) { if let Some(p) = all.last_mut() { p.push_str(&l[1..]) } } else if !l.is_empty() { all.push(l.to_owned()) } }
    all.into_iter().map(|l| {
        // A colon inside quotes belongs to a parameter.
        let (mut quoted, mut at) = (false, l.len());
        for (i, c) in l.char_indices() { match c { '"' => quoted = !quoted, ':' if !quoted => { at = i; break } _ => {} } }
        let name = l[..at].split(';').next().unwrap_or("").to_ascii_uppercase();
        let value = l.get(at + 1..).unwrap_or("").to_owned();
        (name, l, value)
    }).collect()
}
fn escaped(t: &str) -> String { t.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace("\r\n", "\n").replace('\n', "\\n") }
/// At most 75 bytes in a line, never inside a character.
fn folded(l: &str) -> String {
    let (mut out, mut n) = (String::new(), 0);
    for c in l.chars() { if n + c.len_utf8() > 73 { out += "\r\n "; n = 1 } out.push(c); n += c.len_utf8() }
    out + "\r\n"
}
/// What the owner sees and approves, and what is written.
fn face(db: &rusqlite::Connection, e: &Value) -> R<Vec<String>> {
    let (from, to) = (e["start_ms"].as_i64().ok_or("EVENT_REJECTED")?, e["end_ms"].as_i64().ok_or("EVENT_REJECTED")?);
    let text = |k: &str| escaped(e[k].as_str().unwrap_or(""));
    let at = |ms: i64| -> R<String> { db.query_row(if e["all_day"] == true { "SELECT strftime('%Y%m%d',?1/1000,'unixepoch','localtime')" } else { "SELECT strftime('%Y%m%dT%H%M%SZ',?1/1000,'unixepoch')" }, [ms], |r| r.get(0)).map_err(store::db_err) };
    let kind = if e["all_day"] == true { ";VALUE=DATE" } else { "" };
    let mut out = vec![format!("SUMMARY:{}", text("title")), format!("DTSTART{kind}:{}", at(from)?), format!("DTEND{kind}:{}", at(if e["all_day"] == true { to.max(from + 1) } else { to })?)];
    for (k, name) in [("place", "LOCATION"), ("note", "DESCRIPTION")] { if !text(k).is_empty() { out.push(format!("{name}:{}", text(k))) } }
    Ok(out)
}
const FACE: [&str; 6] = ["SUMMARY", "DTSTART", "DTEND", "DURATION", "LOCATION", "DESCRIPTION"];
fn stamp(db: &rusqlite::Connection) -> R<String> { db.query_row("SELECT strftime('%Y%m%dT%H%M%SZ','now')", [], |r| r.get(0)).map_err(store::db_err) }
fn fresh(db: &rusqlite::Connection, uid: &str, e: &Value) -> R<String> {
    let mut out = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//DAKZO//EN\r\nBEGIN:VEVENT\r\n");
    for l in [format!("UID:{uid}"), format!("DTSTAMP:{}", stamp(db)?)].into_iter().chain(face(db, e)?) { out += &folded(&l) }
    if let Some(m) = e["remind"].as_i64() { out += &format!("BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:{}\r\nTRIGGER:-PT{m}M\r\nEND:VALARM\r\n", "DAKZO") }
    Ok(out + "END:VEVENT\r\nEND:VCALENDAR\r\n")
}
/// Why this event cannot be changed from here.
fn fixed(text: &str) -> R<()> {
    let all = lines(text);
    if all.iter().any(|l| l.0 == "ATTENDEE" || l.0 == "ORGANIZER") { return Err("APPLE_HAS_GUESTS") }
    if all.iter().filter(|l| l.1 == "BEGIN:VEVENT").count() != 1 || all.iter().any(|l| ["RRULE", "RDATE", "RECURRENCE-ID"].contains(&l.0.as_str())) { return Err("APPLE_REPEATS") }
    Ok(())
}
/// The same event with other words and times; everything else in it stays.
fn changed(db: &rusqlite::Connection, text: &str, e: &Value) -> R<String> {
    fixed(text)?;
    let (mut out, mut within, mut depth, now) = (String::new(), false, 0, stamp(db)?);
    let number = lines(text).iter().find(|l| l.0 == "SEQUENCE").and_then(|l| l.2.trim().parse::<i64>().ok()).unwrap_or(0);
    for (name, line, _) in lines(text) {
        if line == "BEGIN:VEVENT" { within = true; out += "BEGIN:VEVENT\r\n"; for l in face(db, e)?.into_iter().chain([format!("DTSTAMP:{now}"), format!("LAST-MODIFIED:{now}"), format!("SEQUENCE:{}", number + 1)]) { out += &folded(&l) } continue }
        if line == "END:VEVENT" { within = false }
        // An alarm has a description of its own.
        if within && name == "BEGIN" { depth += 1 }
        if !within || depth > 0 || !(FACE.contains(&name.as_str()) || ["DTSTAMP", "LAST-MODIFIED", "SEQUENCE"].contains(&name.as_str())) { out += &folded(&line) }
        if within && name == "END" { depth -= 1 }
    }
    Ok(out)
}
fn short(e: &Event) -> Value { let v = json!(e); json!({"title":v["title"],"start_ms":v["start_ms"],"end_ms":v["end_ms"],"all_day":v["all_day"],"place":v["place"],"note":v["note"],"remind":v["remind"]}) }

impl Assistant {
    fn apple_ask(&self) -> R<impl Fn(&Ask) -> R<Said>> {
        (self.inner.fence)()?;
        permissions::used(&*self.inner.db()?, "calendar")?;
        let all = self.keys().all();
        let (user, key) = (all[SLOT]["user"].as_str().unwrap_or("").to_owned(), all[SLOT]["key"].as_str().ok_or("APPLE_KEY_MISSING")?.to_owned());
        Ok(move |a: &Ask| web::dav(&user, &key, a))
    }
    pub(super) fn apple(&self) -> R<Value> { Ok(json!({"user":self.keys().all()[SLOT]["user"]})) }
    pub(super) fn apple_connect(&self, address: &str, key: &str) -> R<Value> { self.apple_connect_by(address, key, &|user, key, a| web::dav(user, key, a)) }
    fn apple_connect_by(&self, address: &str, key: &str, way: &dyn Fn(&str, &str, &Ask) -> R<Said>) -> R<Value> {
        (self.inner.fence)()?;
        permissions::need(&*self.inner.db()?, "calendar")?;
        let address = super::mail::addresses(&[address.to_owned()])?.remove(0);
        let letters: String = key.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
        // Apple shows four groups of four letters. The normal password is refused here.
        if letters.len() != 16 || !letters.chars().all(|c| c.is_ascii_lowercase()) { return Err("APPLE_KEY_SHAPE") }
        let key = [&letters[..4], &letters[4..8], &letters[8..12], &letters[12..]].join("-");
        let list = calendars(&|a| way(&address, &key, a))?;
        (self.inner.fence)()?;
        self.keys().set_secret(SLOT, Some(&address), &key)?;
        ledger::add(&self.inner, &*self.inner.db()?, "calendar", "Connected the Apple calendar", "")?;
        Ok(json!({"user":address,"calendars":list}))
    }
    pub(super) fn apple_disconnect(&self) -> R<Value> {
        self.keys().forget(SLOT)?;
        let gone: Vec<String> = feeds::list(&*self.inner.db()?).iter().filter(|f| f["apple"] == true).filter_map(|f| f["id"].as_str().map(str::to_owned)).collect();
        for id in gone { self.feed_remove(&id)?; }
        store::exec(&*self.inner.db()?, "UPDATE service_actions SET status='expired',decided_ms=?1 WHERE kind='apple_event' AND status='pending'", &[&store::now_ms()])?;
        ledger::add(&self.inner, &*self.inner.db()?, "calendar", "Disconnected the Apple calendar", "")?;
        Ok(Value::Null)
    }
    pub(super) fn apple_calendars(&self) -> R<Value> { let ask = self.apple_ask()?; Ok(calendars(&ask)?.into()) }
    /// Shows one of the calendars here, like any calendar from elsewhere.
    pub(super) fn apple_show(&self, url: &str, name: &str, write: bool) -> R<Value> { let ask = self.apple_ask()?; self.apple_show_by(url, name, write, &ask) }
    fn apple_show_by(&self, url: &str, name: &str, write: bool, dav: Dav) -> R<Value> {
        let url = own(url)?;
        let (from, to) = self.apple_span()?;
        let said = events(dav, &url, &from, &to)?;
        let id = self.feed_keep(name, &url, json!({"apple":true,"write":write}))?;
        Ok(json!({"id":id,"text":said}))
    }
    fn apple_span(&self) -> R<(String, String)> {
        let now = store::now_ms();
        self.inner.db()?.query_row("SELECT strftime('%Y%m%dT000000Z',?1/1000,'unixepoch'),strftime('%Y%m%dT000000Z',?2/1000,'unixepoch')", [now - 90 * DAY, now + 400 * DAY], |r| Ok((r.get(0)?, r.get(1)?))).map_err(store::db_err)
    }
    pub(super) fn apple_read(&self, url: &str) -> R<String> { let ask = self.apple_ask()?; let (from, to) = self.apple_span()?; events(&ask, &own(url)?, &from, &to) }
    /// Puts a new or changed event before the owner. Nothing is written yet.
    pub(super) fn apple_plan(&self, feed: &str, uid: Option<&str>, event: Event) -> R<Value> { let ask = self.apple_ask()?; self.apple_plan_by(feed, uid, event, &ask) }
    fn apple_plan_by(&self, feed: &str, uid: Option<&str>, event: Event, dav: Dav) -> R<Value> {
        (self.inner.fence)()?;
        let e = event.checked()?;
        if !json!(e)["repeat"].is_null() { return Err("APPLE_REPEATS") }
        let place = { let db = self.inner.db()?; permissions::need(&db, "calendar")?; feeds::list(&db).into_iter().find(|f| f["id"] == feed && f["apple"] == true).ok_or("NOT_FOUND")? };
        if place["write"] != true { return Err("APPLE_NO_RIGHT") }
        let url = self.feed_address(feed)?;
        let (before, mark, target) = match uid {
            None => (Value::Null, String::new(), String::new()),
            Some(uid) => {
                let (at, mark, text) = one(dav, &url, uid)?;
                fixed(&text)?;
                let row = store::rows(&*self.inner.db()?, "SELECT data FROM records WHERE kind='feed_event' AND state=?1", &[&feed])?.into_iter().filter_map(|r| serde_json::from_str::<Event>(r["data"].as_str()?).ok()).find(|x| json!(x)["uid"] == uid).ok_or("APPLE_GONE")?;
                (short(&row), mark, at)
            }
        };
        let after = short(&e);
        if before == after { return Err("NOTHING_CHANGED") }
        let new = uid.map_or_else(|| format!("{}@dakzo", store::id()), str::to_owned);
        let title = if uid.is_some() { "Change an event in the Apple calendar" } else { "Add an event to the Apple calendar" };
        // The mark of what stands there now goes along: something newer is not overwritten.
        let id = services::propose(&*self.inner.db()?, None, "apple_event", &new, title, &json!({"feed":feed,"calendar":place["name"],"uid":new,"at":target,"mark":mark,"before":before,"after":after}))?;
        Ok(json!({"action_id":id,"calendar":place["name"],"before":before,"after":after}))
    }
    /// Writes exactly what was approved. Only `carry_out` calls this.
    pub(super) fn apple_write(&self, d: &Value) -> R<Value> { let ask = self.apple_ask()?; self.apple_write_by(d, &ask) }
    fn apple_write_by(&self, d: &Value, dav: Dav) -> R<Value> {
        let (feed, uid) = (d["feed"].as_str().unwrap_or(""), d["uid"].as_str().unwrap_or(""));
        let url = self.feed_address(feed)?;
        let (at, text) = if d["before"].is_null() { (join(&url, &format!("{}.ics", uid.trim_end_matches("@dakzo")))?, fresh(&*self.inner.db()?, uid, &d["after"])?) } else {
            let (at, mark, text) = one(dav, &url, uid)?;
            if d["mark"] != mark || d["at"] != at { return Err("APPLE_CHANGED") }
            (at, changed(&*self.inner.db()?, &text, &d["after"])?)
        };
        (self.inner.fence)()?;
        let mark = d["mark"].as_str().unwrap_or("");
        let s = dav(&Ask { way: "PUT", url: &at, depth: None, kind: "text/calendar; charset=utf-8", only_if: Some(if d["before"].is_null() { ("If-None-Match", "*") } else { ("If-Match", mark) }), body: text })?;
        if !(200..300).contains(&s.code) { return Err(if s.code >= 500 && s.code != 503 { "APPLE_UNSURE" } else { why(s.code) }) }
        // Shown here at once; the next look brings what the server made of it.
        let db = self.inner.db()?;
        let _ = store::exec(&db, "DELETE FROM records WHERE kind='feed_event' AND state=?1 AND json_extract(data,'$.uid')=?2", &[&feed, &uid]);
        let mut e = d["after"].clone();
        (e["uid"], e["repeat"], e["except"]) = (uid.into(), Value::Null, json!([]));
        store::exec(&db, "INSERT INTO records VALUES(?1,NULL,NULL,'feed_event',?2,?3,?4,?5,?5)", &[&store::id(), &d["after"]["title"].as_str(), &feed, &e.to_string(), &store::now_ms()])?;
        ledger::add(&self.inner, &db, "calendar", "Wrote to the Apple calendar", &files::clip(d["after"]["title"].as_str().unwrap_or(""), 100))?;
        Ok(json!({"uid":uid}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::cell::RefCell;
    const PRIVATE: &str = "https://p34-caldav.icloud.com:443/123/calendars/";
    /// A small calendar server: one calendar, one list of reminders, one shared for reading.
    struct Server { asked: RefCell<Vec<String>>, there: RefCell<Vec<(String, u32, String)>> }
    impl Server {
        fn answer(&self, a: &Ask) -> R<Said> {
            own(a.url)?;
            self.asked.borrow_mut().push(format!("{} {} {:?}", a.way, a.url, a.only_if));
            let many = |t: String| Ok(Said { code: 207, mark: String::new(), text: format!("<?xml version='1.0'?><multistatus xmlns='DAV:'>{t}</multistatus>") });
            if a.way == "PUT" {
                let mut all = self.there.borrow_mut();
                let had = all.iter().position(|x| x.0 == a.url);
                let fits = match (a.only_if, had) { (Some(("If-None-Match", "*")), None) => true, (Some(("If-Match", m)), Some(n)) => m == format!("\"{}\"", all[n].1), _ => false };
                if !fits { return Ok(Said { code: 412, mark: String::new(), text: String::new() }) }
                match had { Some(n) => { all[n].1 += 1; all[n].2 = a.body.clone() } None => all.push((a.url.into(), 1, a.body.clone())) }
                return Ok(Said { code: 201, mark: String::new(), text: String::new() });
            }
            if a.way == "REPORT" {
                return many(self.there.borrow().iter().filter(|x| !a.body.contains("UID") || lines(&x.2).iter().any(|l| l.0 == "UID" && a.body.contains(&xml(&l.2)))).map(|x| format!("<response><href>{}</href><propstat><prop><getetag>\"{}\"</getetag><C:calendar-data xmlns:C='urn:ietf:params:xml:ns:caldav'>{}</C:calendar-data></prop></propstat></response>", x.0.split_once(".com").unwrap().1.trim_start_matches(":443"), x.1, xml(&x.2))).collect());
            }
            if a.body.contains("current-user-principal") { return many("<response><href>/</href><propstat><prop><current-user-principal><href>/123/principal/</href></current-user-principal></prop></propstat></response>".into()) }
            if a.body.contains("home-set") { return many(format!("<response><href>/123/principal/</href><propstat><prop><calendar-home-set xmlns='c'><href xmlns='DAV:'>{PRIVATE}</href></calendar-home-set></prop></propstat></response>")) }
            let one = |id: &str, name: &str, comp: &str, right: &str| format!("<response><href>/123/calendars/{id}/</href><propstat><prop><displayname>{name}</displayname><resourcetype><collection/><calendar xmlns='c'/></resourcetype><current-user-privilege-set><privilege><{right}/></privilege></current-user-privilege-set><supported-calendar-component-set xmlns='c'><comp name='{comp}'/></supported-calendar-component-set></prop></propstat></response>");
            many(format!("<response><href>/123/calendars/</href><propstat><prop><resourcetype><collection/></resourcetype></prop></propstat></response>{}{}{}", one("home", "Home &amp; family", "VEVENT", "write"), one("todo", "Reminders", "VTODO", "write"), one("club", "Club", "VEVENT", "read")))
        }
    }
    fn event(title: &str, from: i64, repeat: Value) -> Event { serde_json::from_value(json!({"uid":null,"title":title,"start_ms":from,"end_ms":from + 3_600_000,"all_day":false,"place":"Main street 1, top","note":"","remind":15,"repeat":repeat,"except":[]})).unwrap() }
    fn row(b: &Bench, id: &str) -> Value { serde_json::from_str(store::row(&b.a.inner.db().unwrap(), "SELECT detail FROM service_actions WHERE id=?1", &[&id]).unwrap()["detail"].as_str().unwrap()).unwrap() }
    #[test]
    fn an_event_reaches_the_apple_calendar_only_as_approved_and_never_over_a_newer_one() {
        let b = Bench::new();
        let s = Server { asked: RefCell::default(), there: RefCell::default() };
        let dav = |a: &Ask| s.answer(a);
        let way = |user: &str, key: &str, a: &Ask| { assert_eq!((user, key), ("sam@shop.example", "abcd-efgh-ijkl-mnop")); s.answer(a) };
        assert_eq!(b.a.apple_connect_by("sam@shop.example", "abcd-efgh-ijkl-mnop", &way).err(), Some("PERMISSION_OFF"));
        b.call(json!({"op":"work","request":{"do":"set_permission","key":"calendar","on":true}})).unwrap();
        assert_eq!(b.a.apple_connect_by("sam@shop.example", "My normal password", &way).err(), Some("APPLE_KEY_SHAPE"));
        let c = b.a.apple_connect_by("sam@shop.example", "abcd efgh ijkl mnop", &way).unwrap();
        assert_eq!(c["calendars"], json!([{"url":"https://p34-caldav.icloud.com/123/calendars/home/","name":"Home & family","write":true},{"url":"https://p34-caldav.icloud.com/123/calendars/club/","name":"Club","write":false}]));
        let show = |n: usize| b.a.apple_show_by(c["calendars"][n]["url"].as_str().unwrap(), c["calendars"][n]["name"].as_str().unwrap(), c["calendars"][n]["write"] == true, &dav).unwrap()["id"].as_str().unwrap().to_owned();
        let (home, club) = (show(0), show(1));
        assert!(!b.a.feeds().unwrap().to_string().contains("icloud.com") && !b.a.feeds().unwrap().to_string().contains("/123/"));
        let at = 1_798_272_000_000i64;
        assert_eq!(b.a.apple_plan_by(&club, None, event("Dentist", at, Value::Null), &dav).err(), Some("APPLE_NO_RIGHT"));
        assert_eq!(b.a.apple_plan_by(&home, None, event("Dentist", at, json!({"every":"day","interval":1,"count":null,"until_ms":null,"days":[]})), &dav).err(), Some("APPLE_REPEATS"));
        // Added: nothing is there before the yes, and it is there once.
        let plan = b.a.apple_plan_by(&home, None, event("Dentist; Dr. Müller, a very long title so that the line has to be folded somewhere äöü", at, Value::Null), &dav).unwrap();
        assert!(s.there.borrow().is_empty() && plan["before"].is_null());
        let d = row(&b, plan["action_id"].as_str().unwrap());
        b.a.apple_write_by(&d, &dav).unwrap();
        assert_eq!(b.a.apple_write_by(&d, &dav).err(), Some("APPLE_CHANGED"));
        let text = s.there.borrow()[0].2.clone();
        assert!(text.contains("DTSTART:20261226T080000Z\r\n") && text.contains("DTEND:20261226T090000Z\r\n") && text.contains("LOCATION:Main street 1\\, top\r\n") && text.contains("TRIGGER:-PT15M") && text.lines().all(|l| l.len() <= 75), "{text}");
        let uid = d["uid"].as_str().unwrap();
        let shown = b.a.calendar(at - 1, at + 1).unwrap()["events"].clone();
        assert_eq!((shown.as_array().unwrap().len(), shown[0]["feed"].clone(), shown[0]["event"]["uid"].clone()), (1, json!(home), json!(uid)));
        // Changed: what DAKZO does not know stays, an alarm's own words too.
        s.there.borrow_mut()[0].2 = text.replace("END:VEVENT", "X-APPLE-TRAVEL;VALUE=URI:geo:1\r\nEND:VEVENT").replace("DESCRIPTION:DAKZO", "DESCRIPTION:Ring");
        let plan = b.a.apple_plan_by(&home, Some(uid), event("Dentist", at + 7_200_000, Value::Null), &dav).unwrap();
        assert!(plan["before"]["title"].as_str().unwrap().starts_with("Dentist; Dr."));
        let d = row(&b, plan["action_id"].as_str().unwrap());
        // Somebody moved it on the phone meanwhile.
        s.there.borrow_mut()[0].1 = 9;
        assert_eq!(b.a.apple_write_by(&d, &dav).err(), Some("APPLE_CHANGED"));
        let plan = b.a.apple_plan_by(&home, Some(uid), event("Dentist", at + 7_200_000, Value::Null), &dav).unwrap();
        b.a.apple_write_by(&row(&b, plan["action_id"].as_str().unwrap()), &dav).unwrap();
        let text = s.there.borrow()[0].2.clone();
        assert!(text.contains("SUMMARY:Dentist\r\n") && text.contains("DTSTART:20261226T100000Z") && text.contains("X-APPLE-TRAVEL;VALUE=URI:geo:1") && text.contains("DESCRIPTION:Ring") && text.contains("SEQUENCE:1") && text.matches("DTSTART").count() == 1 && text.matches("SUMMARY").count() == 1, "{text}");
        // Guests would get letters from Apple, and repeats are left alone.
        s.there.borrow_mut()[0].2 = text.replace("SEQUENCE:1", "ATTENDEE:mailto:ann@example.com");
        assert_eq!(b.a.apple_plan_by(&home, Some(uid), event("Other", at, Value::Null), &dav).err(), Some("APPLE_HAS_GUESTS"));
        s.there.borrow_mut()[0].2 = text.replace("SEQUENCE:1", "RRULE:FREQ=DAILY");
        assert_eq!(b.a.apple_plan_by(&home, Some(uid), event("Other", at, Value::Null), &dav).err(), Some("APPLE_REPEATS"));
        assert!(!s.asked.borrow().iter().any(|l| l.starts_with("DELETE")));
        let plan = b.a.apple_plan_by(&home, None, event("Late", at, Value::Null), &dav).unwrap();
        let d = row(&b, plan["action_id"].as_str().unwrap());
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.apple_write_by(&d, &|a| { assert_ne!(a.way, "PUT"); s.answer(a) }).is_err());
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        // With the account everything of it goes, and what waited can no longer be approved.
        b.a.apple_disconnect().unwrap();
        assert_eq!((b.a.feeds().unwrap(), b.a.keys().secret(SLOT, None)), (json!([]), None));
        assert_eq!(b.ask(json!({"do":"decide","id":plan["action_id"],"approve":true})).err(), Some("APPROVAL_NOT_PENDING"));
    }
    #[test]
    fn only_apples_own_servers_are_asked_whatever_an_answer_says() {
        for bad in ["https://evil.example/", "http://caldav.icloud.com/", "https://p3-caldav.icloud.com.evil.example/", "https://pa-caldav.icloud.com/", "https://user@caldav.icloud.com/", "https://caldav.icloud.com:8443/", "https://caldav.icloud.com/?a=1"] { assert_eq!(own(bad).err(), Some("APPLE_ANSWER_ODD"), "{bad}") }
        let lead = |a: &Ask| -> R<Said> { assert_eq!(a.url, HOME); Ok(Said { code: 207, mark: String::new(), text: "<m><current-user-principal><href>https://evil.example/x/</href></current-user-principal></m>".into() }) };
        assert_eq!(calendars(&lead).err(), Some("APPLE_ANSWER_ODD"));
        assert_eq!(calendars(&|_| Ok(Said { code: 401, mark: String::new(), text: String::new() })).err(), Some("APPLE_KEY_REFUSED"));
        for odd in ["", "<a>", "</a>", "<a></b>"] { let _ = Node::read(odd); }
        assert!(Node::read("<a><b></a>").is_err());
    }
}
