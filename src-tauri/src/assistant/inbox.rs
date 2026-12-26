//! Shows and sums up what is in the owner's Gmail inbox and prepares answers.
//! The mailbox is opened in the way that allows no change: nothing is deleted,
//! moved or even marked as read. A mail is fetched when it is looked at and
//! not kept; only a local model sees it, as untrusted text without any tool.
//! An answer is a draft like any other: the owner approves its exact words.
use super::{asking, files, gmail, mail, permissions, redact, store::{self, R}, web, work, Assistant};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};

const FAR: &str = "INBOX_NOT_REACHABLE";
const SHOWN: usize = 40;
/// So much of one mail is read, text and files together.
const MOST: usize = 400_000;
/// So many are summed up at once; more would take a slow computer too long.
const SUMMED: usize = 10;

pub(super) trait Wire: Read + Write {}
impl<T: Read + Write> Wire for T {}
pub(super) type Open<'a> = &'a dyn Fn() -> R<Box<dyn Wire>>;

/// One answer of the server; what it sent as counted bytes stands apart.
struct Reply { line: String, parts: Vec<Vec<u8>> }
struct Box_ { s: BufReader<Box<dyn Wire>>, n: u32 }
impl Box_ {
    fn reply(&mut self) -> R<Reply> {
        let (mut r, mut whole) = (Reply { line: String::new(), parts: vec![] }, 0);
        loop {
            let mut line = Vec::new();
            self.s.by_ref().take(100_000).read_until(b'\n', &mut line).map_err(|_| FAR)?;
            if !line.ends_with(b"\n") { return Err(FAR) }
            let text = String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_owned();
            r.line.push_str(&text);
            let Some(size) = text.strip_suffix('}').and_then(|t| t.rsplit_once('{')).and_then(|(_, n)| n.parse::<usize>().ok()) else { return Ok(r) };
            whole += size;
            if whole > 2 * MOST { return Err("INBOX_ANSWER_ODD") }
            let mut part = vec![0; size];
            self.s.read_exact(&mut part).map_err(|_| FAR)?;
            r.parts.push(part);
        }
    }
    /// Everything the server said to one command, and whether it agreed.
    fn say(&mut self, words: &str) -> R<(bool, String, Vec<Reply>)> {
        self.n += 1;
        let tag = format!("d{}", self.n);
        self.s.get_mut().write_all(format!("{tag} {words}\r\n").as_bytes()).and_then(|_| self.s.get_mut().flush()).map_err(|_| FAR)?;
        let mut all = vec![];
        for _ in 0..5000 {
            let r = self.reply()?;
            if let Some(end) = r.line.strip_prefix(&tag).and_then(|l| l.strip_prefix(' ')) { return Ok((end.starts_with("OK"), end.to_owned(), all)) }
            all.push(r);
        }
        Err("INBOX_ANSWER_ODD")
    }
    fn want(&mut self, words: &str) -> R<Vec<Reply>> { let (ok, _, all) = self.say(words)?; if ok { Ok(all) } else { Err("INBOX_REFUSED") } }
    /// Signs in and opens the inbox for looking only.
    fn open(open: Open, user: &str, pass: &str) -> R<(Self, usize, u64)> {
        let mut b = Box_ { s: BufReader::new(open()?), n: 0 };
        if !b.reply()?.line.starts_with("* OK") { return Err("INBOX_REFUSED") }
        let (ok, words, _) = b.say(&format!("LOGIN \"{user}\" \"{pass}\""))?;
        if !ok { return Err(if words.contains("AUTHENTICATIONFAILED") || words.contains("ALERT") { "EMAIL_KEY_REFUSED" } else { "INBOX_REFUSED" }) }
        let all = b.want("EXAMINE INBOX")?;
        let count = all.iter().find_map(|r| r.line.strip_prefix("* ")?.strip_suffix(" EXISTS")?.parse().ok()).unwrap_or(0);
        let valid = all.iter().find_map(|r| r.line.split_once("[UIDVALIDITY ")?.1.split(']').next()?.parse().ok()).unwrap_or(0);
        Ok((b, count, valid))
    }
}
fn after<'a>(line: &'a str, word: &str) -> Option<&'a str> { line.find(word).map(|n| &line[n + word.len()..]) }
fn number(line: &str, word: &str) -> Option<u64> { after(line, word)?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok() }

fn charset(name: &str, bytes: &[u8]) -> String { encoding_rs::Encoding::for_label(name.trim().as_bytes()).unwrap_or(encoding_rs::UTF_8).decode(bytes).0.into_owned() }
/// Base64 as mails hold it: broken into lines, and perhaps cut at the end.
fn base64(bytes: &[u8]) -> Vec<u8> {
    let mut clean: Vec<u8> = bytes.iter().copied().filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/')).collect();
    while clean.len() % 4 == 1 { clean.pop(); }
    while clean.len() % 4 != 0 { clean.push(b'=') }
    STANDARD.decode(&clean).or_else(|_| STANDARD.decode(&clean[..clean.len().saturating_sub(4)])).unwrap_or_default()
}
/// `space`: in a header an underscore stands for a space.
fn quoted(bytes: &[u8], space: bool) -> Vec<u8> {
    let (mut out, mut i) = (vec![], 0);
    let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
    while i < bytes.len() {
        match bytes[i] {
            b'=' => {
                if let (Some(a), Some(b)) = (hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) { out.push((a * 16 + b) as u8); i += 3; continue }
                // A line that goes on in the next one.
                let end = bytes[i + 1..].iter().position(|b| *b == b'\n').filter(|n| bytes[i + 1..i + 1 + n].iter().all(u8::is_ascii_whitespace));
                match end { Some(n) => i += n + 2, None => { out.push(b'='); i += 1 } }
            }
            b'_' if space => { out.push(b' '); i += 1 }
            b => { out.push(b); i += 1 }
        }
    }
    out
}
/// A header line in any language. Pieces of one character set belong together,
/// because a letter can be split between two of them.
fn words(text: &str) -> String {
    let (mut out, mut rest, mut open): (String, &str, Option<(String, Vec<u8>)>) = (String::new(), text, None);
    while let Some(at) = rest.find("=?") {
        let found = (|| {
            let mut p = rest[at + 2..].splitn(3, '?');
            let (set, way, body) = (p.next()?, p.next()?, p.next()?);
            let end = body.find("?=")?;
            let bytes = match way { "B" | "b" => base64(body[..end].as_bytes()), "Q" | "q" => quoted(body[..end].as_bytes(), true), _ => return None };
            Some((set.split('*').next().unwrap_or("").to_ascii_lowercase(), bytes, at + 2 + set.len() + 1 + way.len() + 1 + end + 2))
        })();
        let Some((set, bytes, next)) = found else { if let Some((s, b)) = open.take() { out += &charset(&s, &b) } out += &rest[..at + 2]; rest = &rest[at + 2..]; continue };
        let between = &rest[..at];
        match &mut open {
            Some((s, b)) if *s == set && between.trim().is_empty() => b.extend(bytes),
            _ => { if let Some((s, b)) = open.take() { out += &charset(&s, &b); if !between.trim().is_empty() { out += between } } else { out += between } open = Some((set, bytes)) }
        }
        rest = &rest[next..];
    }
    if let Some((s, b)) = open { out += &charset(&s, &b) }
    out + rest
}
/// One line without anything that changes what the reader sees.
fn plain(text: &str, most: usize) -> String { text.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !mail::hidden(*c)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect() }

type Heads = Vec<(String, String)>;
fn split(bytes: &[u8]) -> (Heads, &[u8]) {
    let (mut heads, mut at): (Heads, usize) = (vec![], 0);
    while at < bytes.len() {
        let end = bytes[at..].iter().position(|b| *b == b'\n').map_or(bytes.len(), |n| at + n + 1);
        let line = String::from_utf8_lossy(&bytes[at..end]).trim_end_matches(['\r', '\n']).to_owned();
        at = end;
        if line.is_empty() { break }
        if line.starts_with([' ', '\t']) { if let Some(h) = heads.last_mut() { h.1.push(' '); h.1.push_str(line.trim_start()) } }
        else if let Some((k, v)) = line.split_once(':') { heads.push((k.trim().to_ascii_lowercase(), v.trim().to_owned())) }
        if heads.len() > 500 { break }
    }
    (heads, &bytes[at..])
}
fn head<'a>(heads: &'a Heads, name: &str) -> &'a str { heads.iter().find(|h| h.0 == name).map_or("", |h| h.1.as_str()) }
/// A value such as `boundary="x"` inside a header.
fn inside(text: &str, name: &str) -> Option<String> {
    text.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        let k = k.trim().to_ascii_lowercase();
        (k == name || k == format!("{name}*") || k == format!("{name}*0")).then(|| v.trim().trim_matches('"').to_owned())
    })
}
#[derive(Default)]
struct Found { text: Option<String>, html: Option<String>, files: Vec<String> }
fn take(heads: &Heads, body: &[u8], depth: usize, out: &mut Found) {
    let kind = head(heads, "content-type");
    let low = kind.to_ascii_lowercase();
    if low.starts_with("multipart/") {
        let Some(edge) = inside(kind, "boundary").filter(|e| !e.is_empty() && depth < 8) else { return };
        let mark = format!("--{edge}").into_bytes();
        let mut starts: Vec<(usize, usize)> = vec![];
        let mut at = 0;
        while at < body.len() {
            let end = body[at..].iter().position(|b| *b == b'\n').map_or(body.len(), |n| at + n + 1);
            if body[at..end].starts_with(&mark) { starts.push((at, end)); if body[at..end][mark.len()..].starts_with(b"--") { break } }
            at = end;
        }
        for (n, (_, from)) in starts.iter().enumerate().take(60) {
            let to = starts.get(n + 1).map_or(body.len(), |s| s.0);
            if *from < to { let (h, b) = split(&body[*from..to]); take(&h, b, depth + 1, out) }
        }
        return;
    }
    let place = head(heads, "content-disposition");
    let name = inside(place, "filename").or_else(|| inside(kind, "name"));
    if place.to_ascii_lowercase().starts_with("attachment") || name.is_some() || !(low.is_empty() || low.starts_with("text/")) {
        // Names can be written with the character set before them.
        let name = name.map(|n| match n.split_once("''") { Some((_, r)) => String::from_utf8_lossy(&quoted(r.replace('%', "=").as_bytes(), false)).into_owned(), None => words(&n) });
        if out.files.len() < 30 { out.files.push(plain(&name.unwrap_or_else(|| low.split(';').next().unwrap_or("").to_owned()), 120)) }
        return;
    }
    let bytes = match head(heads, "content-transfer-encoding").to_ascii_lowercase().as_str() { "base64" => base64(body), "quoted-printable" => quoted(body, false), _ => body.to_vec() };
    let text = charset(&inside(kind, "charset").unwrap_or_default(), &bytes);
    let slot = if low.starts_with("text/html") { &mut out.html } else { &mut out.text };
    if slot.is_none() { *slot = Some(text) }
}
/// What a person reads in this mail.
fn readable(f: &Found) -> String {
    let text = match (&f.text, &f.html) { (Some(t), _) if !t.trim().is_empty() => t.replace("\r\n", "\n"), (_, Some(h)) => web::plain(h), _ => String::new() };
    let text: String = text.chars().filter(|c| !mail::hidden(*c) && (!c.is_control() || *c == '\n' || *c == '\t')).collect();
    let (mut out, mut empty) = (String::new(), 0);
    for l in text.lines() { if l.trim().is_empty() { empty += 1; if empty > 1 { continue } } else { empty = 0 } out += l.trim_end(); out.push('\n') }
    out.trim().to_owned()
}
/// Name and address; an address DAKZO could not write to is left out.
fn person(text: &str) -> (String, Option<String>) {
    let text = words(text);
    let (name, at) = match text.rfind('<') { Some(n) => (text[..n].trim().trim_matches('"').to_owned(), text[n + 1..].split('>').next().unwrap_or("").to_owned()), None => (String::new(), text.clone()) };
    let at = mail::addresses(&[at]).ok().and_then(|mut l| l.pop());
    (plain(if name.is_empty() { at.as_deref().unwrap_or(&text) } else { &name }, 100), at)
}
fn shown(uid: u64, line: &str, heads: &Heads) -> Value {
    let (name, from) = person(head(heads, "from"));
    let answer = Some(head(heads, "reply-to")).filter(|t| !t.is_empty()).and_then(|t| person(t).1).or(from.clone());
    let day = after(line, "INTERNALDATE \"").and_then(|t| t.split('"').next()).unwrap_or("").trim().to_owned();
    json!({"uid":uid,"name":name,"from":from,"answer_to":answer,"elsewhere":answer.is_some() && answer != from,"subject":plain(&words(head(heads, "subject")), 300),"at_ms":moment(&day),
        "seen":line.contains("\\Seen"),"answered":line.contains("\\Answered"),"many":!head(heads, "list-unsubscribe").is_empty() || !head(heads, "list-id").is_empty()})
}
/// `26-Dec-2026 09:00:00 +0100` in milliseconds.
fn moment(text: &str) -> Option<i64> {
    let mut p = text.split_whitespace();
    let (mut d, mut t, z) = (p.next()?.split('-'), p.next()?.split(':'), p.next().unwrap_or("+0000"));
    let (day, month, year): (i64, &str, i64) = (d.next()?.parse().ok()?, d.next()?, d.next()?.parse().ok()?);
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|m| *m == month)? as i64 + 1;
    let mut n = || t.next()?.parse::<i64>().ok();
    let secs = n()? * 3600 + n()? * 60 + n()?;
    let zone: i64 = z.get(1..)?.parse().ok()?;
    let zone = (zone / 100 * 3600 + zone % 100 * 60) * if z.starts_with('-') { -1 } else { 1 };
    Some((super::calendar::civil(year, month, day) * 86_400 + secs - zone) * 1000)
}

const HEADS: &str = "BODY.PEEK[HEADER.FIELDS (FROM REPLY-TO SUBJECT MESSAGE-ID REFERENCES LIST-ID LIST-UNSUBSCRIBE)]";
/// The newest mails, or only the unread ones of the last month.
fn list(open: Open, user: &str, pass: &str, unread: bool, since: &str) -> R<Value> {
    let (mut b, count, valid) = Box_::open(open, user, pass)?;
    let mut uids: Vec<u64> = vec![];
    let which = if unread {
        for r in b.want(&format!("UID SEARCH UNSEEN SINCE {since}"))? { if let Some(l) = r.line.strip_prefix("* SEARCH") { uids.extend(l.split_whitespace().filter_map(|n| n.parse::<u64>().ok())) } }
        uids.sort_unstable();
        let from = uids.len().saturating_sub(SHOWN);
        uids[from..].iter().map(u64::to_string).collect::<Vec<_>>().join(",")
    } else if count > 0 { format!("{}:{count}", count.saturating_sub(SHOWN - 1).max(1)) } else { String::new() };
    let mut mails = vec![];
    if !which.is_empty() {
        for r in b.want(&format!("{}FETCH {which} (UID FLAGS INTERNALDATE {HEADS})", if unread { "UID " } else { "" }))? {
            let (Some(uid), Some(h)) = (number(&r.line, "UID "), r.parts.first()) else { continue };
            mails.push(shown(uid, &r.line, &split(h).0));
        }
    }
    let _ = b.say("LOGOUT");
    mails.sort_by_key(|m| std::cmp::Reverse((m["at_ms"].as_i64(), m["uid"].as_u64())));
    Ok(json!({"valid":valid,"mails":mails,"more":if unread { uids.len() } else { count }.saturating_sub(SHOWN)}))
}
/// Whole mails by number, each as `{…, text, files, cut}` with the marks an answer needs.
fn fetch(open: Open, user: &str, pass: &str, valid: u64, uids: &[u64], go: &dyn Fn() -> R<()>) -> R<Vec<Value>> {
    let (mut b, _, now) = Box_::open(open, user, pass)?;
    // The mailbox was made anew: the same number means another mail.
    if now != valid { return Err("INBOX_MOVED_ON") }
    let mut out = vec![];
    for uid in uids {
        go()?;
        for r in b.want(&format!("UID FETCH {uid} (UID FLAGS INTERNALDATE BODY.PEEK[]<0.{MOST}>)"))? {
            if number(&r.line, "UID ") != Some(*uid) { continue }
            let Some(bytes) = r.parts.first() else { continue };
            let (heads, body) = split(bytes);
            let mut f = Found::default();
            take(&heads, body, 0, &mut f);
            let (mut v, text) = (shown(*uid, &r.line, &heads), readable(&f));
            let id = |t: &str| t.split_whitespace().filter(|w| w.len() <= 250 && w.starts_with('<') && w.ends_with('>') && w.is_ascii() && w.matches('<').count() == 1).map(str::to_owned).collect::<Vec<_>>();
            (v["id"], v["before"]) = (id(head(&heads, "message-id")).pop().into(), json!(id(head(&heads, "references")).into_iter().rev().take(10).rev().collect::<Vec<_>>()));
            (v["cut"], v["files"], v["text"]) = ((bytes.len() >= MOST || text.len() > 60_000).into(), json!(f.files), files::clip(&text, 60_000).into());
            out.push(v);
        }
    }
    let _ = b.say("LOGOUT");
    if out.is_empty() { Err("INBOX_GONE") } else { Ok(out) }
}
/// The mail as the local model gets it.
fn told(m: &Value, most: usize) -> String { format!("From: {}\nSubject: {}\n\n{}", m["name"].as_str().unwrap_or(""), m["subject"].as_str().unwrap_or(""), files::clip(m["text"].as_str().unwrap_or(""), most)) }

impl Assistant {
    fn inbox_key(&self) -> R<(String, String)> {
        (self.inner.fence)()?;
        let db = self.inner.db()?;
        permissions::need(&db, "inbox")?;
        let user = store::setting(&db, gmail::FROM).ok_or("EMAIL_KEY_MISSING")?;
        permissions::used(&db, "inbox")?;
        drop(db);
        let pass = self.keys().secret(gmail::NAME, Some(&user)).ok_or("EMAIL_KEY_MISSING")?;
        Ok((user, pass))
    }
    /// What the page needs before anything is fetched.
    pub(super) fn inbox_state(&self, project: &str) -> R<Value> {
        let db = self.inner.db()?;
        Ok(json!({"on":permissions::on(&db, "inbox"),"user":store::setting(&db, gmail::FROM),"job":asking::job(&db, project, "inbox")?,"most":SUMMED}))
    }
    pub(super) fn inbox(&self, unread: bool) -> R<Value> { self.inbox_by(unread, &door) }
    fn inbox_by(&self, unread: bool, open: Open) -> R<Value> {
        let (user, pass) = self.inbox_key()?;
        let since: (String, String, String) = self.inner.db()?.query_row("SELECT strftime('%d',d),strftime('%m',d),strftime('%Y',d) FROM (SELECT date(?1/1000,'unixepoch','-30 days') AS d)", [store::now_ms()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(store::db_err)?;
        let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][since.1.parse::<usize>().unwrap_or(1).clamp(1, 12) - 1];
        list(open, &user, &pass, unread, &format!("{}-{month}-{}", since.0, since.2))
    }
    pub(super) fn inbox_mail(&self, valid: u64, uid: u64) -> R<Value> { self.inbox_mail_by(valid, uid, &door) }
    fn inbox_mail_by(&self, valid: u64, uid: u64, open: Open) -> R<Value> { let (user, pass) = self.inbox_key()?; fetch(open, &user, &pass, valid, &[uid], &*self.inner.fence)?.pop().ok_or("INBOX_GONE") }
    /// Each mail in one or two sentences, and whether it waits for an answer.
    pub(super) fn inbox_sum(&self, project: &str, valid: u64, uids: Vec<u64>) -> R<Value> { self.inbox_sum_by(project, valid, uids, Box::new(|| door())) }
    fn inbox_sum_by(&self, project: &str, valid: u64, uids: Vec<u64>, open: Box<dyn Fn() -> R<Box<dyn Wire>> + Send>) -> R<Value> {
        if uids.is_empty() || uids.len() > SUMMED { return Err("INBOX_TOO_MANY") }
        let (user, pass) = self.inbox_key()?;
        let language = store::setting(&*self.inner.db()?, "language").unwrap_or_default();
        self.draft_later(project, "inbox", "sum", move |me, stop| {
            let (model, max) = me.inner.writer(false)?;
            let mut out = vec![];
            for m in fetch(&*open, &user, &pass, valid, &uids, &*me.inner.fence)? {
                if let Some(why) = stop() { return Err(why) }
                let v = me.inner.ask_model(&model, max, &format!("Tell the owner of a mailbox what one mail is about. about: one or two short sentences in {}. wants: what it asks the owner to do and until when, or empty. reply: true only if a person waits for an answer.", tongue(&language)), &told(&m, 6000), &json!({"about":{"type":"string"},"wants":{"type":"string"},"reply":{"type":"boolean"}}), stop);
                // One mail the model could not read does not spoil the others.
                let v = match v { Ok(v) => v, Err("ANSWER_UNREADABLE") => json!({"about":"","wants":"","reply":false}), Err(e) => return Err(e) };
                let say = |k: &str| plain(&redact::redact(v[k].as_str().unwrap_or("")), 400);
                out.push(json!({"uid":m["uid"],"about":say("about"),"wants":say("wants"),"reply":v["reply"] == true && m["many"] != true}));
            }
            Ok(json!({"valid":valid,"model":model,"mails":out}))
        })
    }
    pub(super) fn inbox_forget(&self, project: &str) -> R<Value> { let db = self.inner.db()?; if asking::job(&db, project, "inbox")?["running"].is_i64() { return Err("JOB_RUNNING") } work::put(&db, project, "job-inbox", &json!({}))?; Ok(Value::Null) }
    /// Writes an answer as a draft. `wish`: what it should say, in the owner's words.
    pub(super) fn inbox_reply(&self, project: &str, valid: u64, uid: u64, wish: &str) -> R<Value> { self.inbox_reply_by(project, valid, uid, wish, Box::new(|| door())) }
    fn inbox_reply_by(&self, project: &str, valid: u64, uid: u64, wish: &str, open: Box<dyn Fn() -> R<Box<dyn Wire>> + Send>) -> R<Value> {
        permissions::need(&*self.inner.db()?, "email")?;
        let wish = wish.trim().to_owned();
        if wish.is_empty() || wish.len() > 4000 { return Err("INBOX_WISH_MISSING") }
        let ((user, pass), id) = (self.inbox_key()?, project.to_owned());
        self.draft_later(project, "inbox", "reply", move |me, stop| {
            let m = fetch(&*open, &user, &pass, valid, &[uid], &*me.inner.fence)?.pop().ok_or("INBOX_GONE")?;
            let to = m["answer_to"].as_str().ok_or("INBOX_NO_ADDRESS")?.to_owned();
            let (model, max) = me.inner.writer(false)?;
            let v = me.inner.ask_model(&model, max, "Write the answer to a mail for the owner of the mailbox. Say what the owner wants said and nothing else: promise nothing, invent no facts, dates or names. Write in the language of the mail. text: the whole answer with greeting and ending, without subject and without quoting the mail.", &format!("THE OWNER WANTS SAID:\n{wish}\n\nTHE MAIL:\n{}", told(&m, 8000)), &json!({"text":{"type":"string"}}), stop)?;
            let text = v["text"].as_str().unwrap_or("").trim().to_owned();
            if text.is_empty() { return Err("ANSWER_UNREADABLE") }
            let subject = m["subject"].as_str().unwrap_or("");
            let subject = files::clip(&if subject.to_lowercase().starts_with("re:") { subject.to_owned() } else { format!("Re: {subject}") }, 190).to_owned();
            let db = me.inner.db()?;
            let draft = mail::save(&db, &id, None, None, &[to], &subject, &text)?;
            if let Some(mark) = m["id"].as_str() { answers(&db, &id, &draft, mark, &m["before"])? }
            Ok(json!({"draft":draft,"elsewhere":m["elsewhere"]}))
        })
    }
}
fn tongue(code: &str) -> &'static str { match code { "ar" => "Arabic", "fr" => "French", _ => "English" } }
fn door() -> R<Box<dyn Wire>> { Ok(Box::new(gmail::connect("imap.gmail.com", 993).map_err(|_| FAR)?)) }
/// Which mail a draft answers, so that both stand together in every mail program.
fn answers(db: &rusqlite::Connection, project: &str, draft: &str, mark: &str, before: &Value) -> R<()> {
    let mut all: Vec<Value> = before.as_array().cloned().unwrap_or_default();
    all.push(mark.into());
    store::exec(db, "INSERT OR REPLACE INTO records VALUES(?1,?2,NULL,'mail_reply','','',?3,?4,?4)", &[&format!("reply-{draft}"), &project, &json!({"to":mark,"all":all}).to_string(), &store::now_ms()]).map(|_| ())
}
pub(super) fn answered(db: &rusqlite::Connection, draft: &str) -> R<Value> { Ok(store::rows(db, "SELECT data FROM records WHERE id=?1 AND kind='mail_reply'", &[&format!("reply-{draft}")])?.pop().and_then(|r| serde_json::from_str(r["data"].as_str()?).ok()).unwrap_or(Value::Null)) }

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::sync::{Arc, Mutex};
    /// A mail server in a box: it answers what was asked and remembers it.
    struct Server { asked: Arc<Mutex<Vec<String>>>, out: Vec<u8>, mails: Vec<(u64, bool, Vec<u8>)>, pass: &'static str }
    impl Read for Server { fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> { let n = self.out.len().min(to.len()).min(97); to[..n].copy_from_slice(&self.out[..n]); self.out.drain(..n); Ok(n) } }
    impl Write for Server {
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            let line = String::from_utf8_lossy(b).trim_end().to_owned();
            let (tag, words) = line.split_once(' ').unwrap();
            self.asked.lock().unwrap().push(words.to_owned());
            let mut say = |t: String| self.out.extend(t.into_bytes());
            if words.starts_with("LOGIN") { say(if words.contains(self.pass) { format!("{tag} OK in\r\n") } else { format!("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n") }) }
            else if words == "EXAMINE INBOX" { say(format!("* FLAGS (\\Seen)\r\n* OK [UIDVALIDITY 7] ok\r\n* {} EXISTS\r\n{tag} OK [READ-ONLY] done\r\n", self.mails.len())) }
            else if words.starts_with("UID SEARCH") { say(format!("* SEARCH{}\r\n{tag} OK done\r\n", self.mails.iter().filter(|m| !m.1).map(|m| format!(" {}", m.0)).collect::<String>())) }
            else if words.contains("FETCH") {
                let which = words.split_whitespace().nth(if words.starts_with("UID") { 2 } else { 1 }).unwrap().to_owned();
                for (n, (uid, seen, mail)) in self.mails.clone().into_iter().enumerate() {
                    if words.starts_with("UID") && !which.split(',').any(|w| w == uid.to_string()) { continue }
                    let part = if words.contains("HEADER.FIELDS") { let end = mail.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4; mail[..end].to_vec() } else { mail };
                    self.out.extend(format!("* {} FETCH (UID {uid} FLAGS ({}) INTERNALDATE \"26-Dec-2026 09:00:0{n} +0100\" BODY[] {{{}}}\r\n", n + 1, if seen { "\\Seen" } else { "" }, part.len()).into_bytes());
                    self.out.extend(part);
                    self.out.extend(b")\r\n");
                }
                self.out.extend(format!("{tag} OK done\r\n").into_bytes());
            } else { self.out.extend(format!("* BYE\r\n{tag} OK bye\r\n").into_bytes()) }
            Ok(b.len())
        }
    }
    const FIRST: &str = "From: =?UTF-8?B?QW5uYSBNw7xsbGVy?= <Anna@shop.example>\r\nReply-To: office@other.example\r\nSubject: =?UTF-8?Q?Rechnung_f=C3?=\r\n =?UTF-8?Q?=BCr_Mai?=\r\nMessage-ID: <1@shop.example>\r\nReferences: <0@shop.example>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"edge\"\r\n\r\nPreamble\r\n--edge\r\nContent-Type: multipart/alternative; boundary=in\r\n\r\n--in\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nPlease pay the bill of f=FCnf euros un=\r\ntil Friday.\r\n--in\r\nContent-Type: text/html\r\n\r\n<p>Other</p>\r\n--in--\r\n--edge\r\nContent-Type: application/pdf; name=\"bill.pdf\"\r\nContent-Disposition: attachment; filename=\"bill.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0=\r\n--edge--\r\n";
    const SECOND: &str = "From: news@list.example\r\nSubject: Offers\r\nMessage-ID: <2@list.example>\r\nList-Unsubscribe: <https://list.example>\r\nContent-Type: text/html; charset=windows-1256\r\nContent-Transfer-Encoding: base64\r\n\r\nPHA+PHN0eWxlPng8L3N0eWxlPsfh0+HH4yDa4e3f4zwvcD4=\r\n";
    fn ready() -> (Bench, Arc<Mutex<Vec<String>>>) {
        let b = Bench::new();
        b.a.keys().set_secret(gmail::NAME, Some("sam@shop.example"), "abcdabcdabcdabcd").unwrap();
        store::exec(&b.a.inner.db().unwrap(), "INSERT INTO settings VALUES(?1,'sam@shop.example')", &[&gmail::FROM]).unwrap();
        (b, Arc::default())
    }
    fn allow(b: &Bench) { b.call(json!({"op":"work","request":{"do":"set_permission","key":"inbox","on":true}})).unwrap(); }
    fn server(asked: &Arc<Mutex<Vec<String>>>, pass: &'static str) -> impl Fn() -> R<Box<dyn Wire>> + Send + 'static {
        let asked = asked.clone();
        move || Ok(Box::new(Server { asked: asked.clone(), out: b"* OK Gimap ready\r\n".to_vec(), mails: vec![(11, false, FIRST.into()), (12, true, SECOND.into())], pass }) as Box<dyn Wire>)
    }
    #[test]
    fn mails_are_shown_without_changing_anything_in_the_mailbox() {
        let (b, asked) = ready();
        assert_eq!(b.a.inbox_by(false, &|| panic!("asked")).err(), Some("PERMISSION_OFF"));
        allow(&b);
        let all = b.a.inbox_by(false, &server(&asked, "abcdabcdabcdabcd")).unwrap();
        assert_eq!(all["mails"].as_array().unwrap().len(), 2);
        let m = &all["mails"][1];
        assert_eq!((m["name"].clone(), m["from"].clone(), m["answer_to"].clone(), m["elsewhere"].clone(), m["subject"].clone(), m["seen"].clone(), m["many"].clone(), m["at_ms"].clone()), (json!("Anna Müller"), json!("anna@shop.example"), json!("office@other.example"), json!(true), json!("Rechnung für Mai"), json!(false), json!(false), json!(1_798_272_000_000i64)));
        assert_eq!((all["mails"][0]["many"].clone(), all["mails"][0]["seen"].clone()), (json!(true), json!(true)));
        let new = b.a.inbox_by(true, &server(&asked, "abcdabcdabcdabcd")).unwrap();
        assert_eq!((new["mails"].as_array().unwrap().len(), new["mails"][0]["uid"].clone(), new["valid"].clone()), (1, json!(11), json!(7)));
        let one = b.a.inbox_mail_by(7, 11, &server(&asked, "abcdabcdabcdabcd")).unwrap();
        assert_eq!((one["text"].clone(), one["files"].clone(), one["id"].clone(), one["before"].clone(), one["cut"].clone()), (json!("Please pay the bill of fünf euros until Friday."), json!(["bill.pdf"]), json!("<1@shop.example>"), json!(["<0@shop.example>"]), json!(false)));
        let two = b.a.inbox_mail_by(7, 12, &server(&asked, "abcdabcdabcdabcd")).unwrap();
        assert_eq!(two["text"], "السلام عليكم");
        // Nothing that could change the mailbox was ever said.
        let said = asked.lock().unwrap().join("\n");
        for word in ["SELECT", "STORE", "DELETE", "MOVE", "COPY", "EXPUNGE", "APPEND", " BODY["] { assert!(!said.contains(word), "{word}: {said}") }
        assert_eq!(b.a.inbox_mail_by(8, 11, &server(&asked, "abcdabcdabcdabcd")).err(), Some("INBOX_MOVED_ON"));
        assert_eq!(b.a.inbox_mail_by(7, 99, &server(&asked, "abcdabcdabcdabcd")).err(), Some("INBOX_GONE"));
        assert_eq!(b.a.inbox_by(false, &server(&asked, "another")).err(), Some("EMAIL_KEY_REFUSED"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.inbox_by(false, &|| panic!("asked")).is_err());
    }
    #[test]
    fn headers_and_bodies_in_odd_forms_are_read_or_left_out_but_never_break() {
        assert_eq!(words("=?utf-8?B?2YXYsdit2Kg=?= and =?x?Z?a?= =?utf-8?Q?a_b?="), "مرحب and =?x?Z?a?= a b");
        assert_eq!(words("=?iso-8859-1?Q?caf=E9?= =?utf-8?Q?_au_lait?="), "café au lait");
        assert_eq!(person("\"Doe, Jo\" <jo@x.example>"), ("Doe, Jo".into(), Some("jo@x.example".into())));
        assert_eq!(person("nobody"), ("nobody".into(), None));
        assert_eq!((moment("26-Dec-2026 09:00:00 +0100"), moment(" 1-Jan-1970 00:00:00 +0000"), moment("x")), (Some(1_798_272_000_000), Some(0), None));
        assert_eq!(base64(b"SGVs\r\nbG8hIQ"), b"Hello!!");
        assert_eq!(plain("a\u{202e}b\r\nc", 9), "ab c");
        assert_eq!(quoted(b"a=3D=\r\nb=ZZ", false), b"a=b=ZZ");
        // Cut in the middle, nested without end, without a boundary.
        for bytes in [&FIRST.as_bytes()[..620], b"Content-Type: multipart/mixed\r\n\r\nx".as_slice(), b"\r\n", b"", b"Content-Type: multipart/mixed; boundary=a\r\n\r\n--a\r\n--a\r\n--a"] { let (h, body) = split(bytes); let mut f = Found::default(); take(&h, body, 0, &mut f); let _ = readable(&f); }
        assert_eq!(list(&|| Ok(Box::new(std::io::Cursor::new(Vec::new())) as Box<dyn Wire>), "a", "b", false, "").err(), Some(FAR));
    }
    #[test]
    fn an_answer_is_a_draft_that_names_the_mail_it_answers() {
        let (b, _) = ready();
        let db = b.a.inner.db().unwrap();
        let id = mail::save(&db, &b.project, None, None, &["office@other.example".into()], "Re: Bill", "Thank you.").unwrap();
        answers(&db, &b.project, &id, "<1@shop.example>", &json!(["<0@shop.example>"])).unwrap();
        drop(db);
        let action = b.a.send_email(&id).unwrap()["action_id"].as_str().unwrap().to_owned();
        let row = store::row(&b.a.inner.db().unwrap(), "SELECT detail FROM service_actions WHERE id=?1", &[&action]).unwrap();
        let d: Value = serde_json::from_str(row["detail"].as_str().unwrap()).unwrap();
        assert_eq!(d["answers"]["to"], "<1@shop.example>");
        let seen = Mutex::new(String::new());
        b.a.deliver_by(&d, &|l| { *seen.lock().unwrap() = gmail::written(l); Ok(()) }).unwrap();
        let sent = seen.lock().unwrap().clone();
        assert!(sent.contains("\r\nIn-Reply-To: <1@shop.example>\r\nReferences: <0@shop.example>\r\n <1@shop.example>\r\n"), "{sent}");
        // A wish is needed, and at most ten are summed up at once.
        allow(&b);
        assert_eq!(b.a.inbox_reply(&b.project, 7, 11, " ").err(), Some("INBOX_WISH_MISSING"));
        assert_eq!(b.a.inbox_sum(&b.project, 7, (1..12).collect()).err(), Some("INBOX_TOO_MANY"));
    }
}
