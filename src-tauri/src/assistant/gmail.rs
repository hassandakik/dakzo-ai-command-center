//! Sends an approved email through the owner's own Gmail account. DAKZO talks
//! only to Google's mail server, encrypted from the first byte, and signs in
//! with an app password that the owner made for it and can withdraw at Google.
use super::{ledger, permissions, services, store::{self, R}, web, Assistant};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpStream, ToSocketAddrs}, sync::Arc, time::Duration};

const HOST: &str = "smtp.gmail.com";
pub(super) const NAME: &str = "mail:gmail";
/// The address emails come from. It is shown with every approval.
pub(super) const FROM: &str = "mail_from";

/// One email, complete, as it was approved.
pub(super) struct Letter { pub id: String, pub from: String, pub to: Vec<String>, pub subject: String, pub body: String, pub files: Vec<(String, Vec<u8>)>, pub ms: i64, pub answers: Vec<String> }

fn lines(bytes: &[u8]) -> String { STANDARD.encode(bytes).as_bytes().chunks(76).map(|c| String::from_utf8_lossy(c).into_owned() + "\r\n").collect() }
/// Any language in a header, in pieces of whole characters.
fn header(text: &str) -> String {
    if text.is_ascii() && text.len() <= 60 && !text.contains("=?") { return text.into() }
    let (mut out, mut part) = (vec![], String::new());
    for c in text.chars() { if part.len() + c.len_utf8() > 42 { out.push(std::mem::take(&mut part)) } part.push(c) }
    out.push(part);
    out.iter().map(|p| format!("=?UTF-8?B?{}?=", STANDARD.encode(p))).collect::<Vec<_>>().join("\r\n ")
}
fn percent(name: &str) -> String { name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn date(ms: i64) -> String {
    let (days, s) = (ms.div_euclid(86_400_000), ms.div_euclid(1000).rem_euclid(86_400));
    let (z, week) = (days + 719_468, ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize]);
    let e = z.rem_euclid(146_097);
    let y = (e - e / 1460 + e / 36_524 - e / 146_096) / 365;
    let n = e - (365 * y + y / 4 - y / 100);
    let m = (5 * n + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    format!("{week}, {} {} {} {:02}:{:02}:{:02} +0000", n - (153 * m + 2) / 5 + 1, ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][month as usize - 1], y + z.div_euclid(146_097) * 400 + i64::from(month <= 2), s / 3600, s / 60 % 60, s % 60)
}
/// The email as it goes over the wire. Text and files are encoded, so nothing
/// in them can end the message early or add a header.
pub(super) fn written(l: &Letter) -> String {
    let text = format!("Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}", lines(l.body.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes()));
    let head = format!("From: {}\r\nTo: {}\r\nSubject: {}\r\nDate: {}\r\nMessage-ID: <{}@dakzo.invalid>\r\nMIME-Version: 1.0\r\n", l.from, l.to.join(",\r\n "), header(&l.subject), date(l.ms), l.id);
    let head = match l.answers.last() { Some(last) => format!("{head}In-Reply-To: {last}\r\nReferences: {}\r\n", l.answers.join("\r\n ")), None => head };
    if l.files.is_empty() { return head + &text }
    let edge = format!("dakzo-{}", l.id);
    let mut out = format!("{head}Content-Type: multipart/mixed; boundary=\"{edge}\"\r\n\r\n--{edge}\r\n{text}");
    for (name, bytes) in &l.files { out += &format!("--{edge}\r\nContent-Type: application/octet-stream\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename*=UTF-8''{}\r\n\r\n{}", percent(name), lines(bytes)) }
    out + &format!("--{edge}--\r\n")
}

/// The server's answer: its number and its words, which are never shown.
fn answer(s: &mut impl BufRead) -> R<(u16, String)> {
    let mut all = String::new();
    for _ in 0..60 {
        let mut line = Vec::new();
        s.by_ref().take(2000).read_until(b'\n', &mut line).map_err(|_| "EMAIL_NOT_REACHABLE")?;
        let line = String::from_utf8_lossy(&line).into_owned();
        let code = line.get(..3).and_then(|c| c.parse().ok()).ok_or("EMAIL_NOT_REACHABLE")?;
        all.push_str(line.get(4..).unwrap_or(""));
        if line.as_bytes().get(3) != Some(&b'-') { return Ok((code, all)) }
    }
    Err("EMAIL_NOT_REACHABLE")
}
fn say<S: Read + Write>(s: &mut BufReader<S>, line: &str) -> R<(u16, String)> { s.get_mut().write_all(format!("{line}\r\n").as_bytes()).and_then(|_| s.get_mut().flush()).map_err(|_| "EMAIL_NOT_REACHABLE")?; answer(s) }
fn refused(code: u16, words: &str, usual: &'static str) -> &'static str { if words.contains("5.4.5") || words.contains("4.7.28") { "EMAIL_LIMIT_REACHED" } else if (400..500).contains(&code) { "EMAIL_TRY_LATER" } else { usual } }
/// Signs in and, if there is one, hands over a letter. Every error except
/// `EMAIL_UNSURE` means that nobody got it.
fn talk<S: Read + Write>(stream: S, user: &str, pass: &str, letter: Option<&Letter>, go: &dyn Fn() -> R<()>) -> R<()> {
    let mut s = BufReader::new(stream);
    let want = |(code, words): (u16, String), good: u16, usual: &'static str| if code == good { Ok(()) } else { Err(refused(code, &words, usual)) };
    want(answer(&mut s)?, 220, "EMAIL_REFUSED")?;
    want(say(&mut s, "EHLO localhost")?, 250, "EMAIL_REFUSED")?;
    want(say(&mut s, &format!("AUTH PLAIN {}", STANDARD.encode(format!("\0{user}\0{pass}"))))?, 235, "EMAIL_KEY_REFUSED")?;
    if let Some(l) = letter {
        want(say(&mut s, &format!("MAIL FROM:<{}>", l.from))?, 250, "EMAIL_REFUSED")?;
        // One wrong address and nobody gets it: that is not what was approved.
        for to in &l.to { want(say(&mut s, &format!("RCPT TO:<{to}>"))?, 250, "EMAIL_RECIPIENT_REFUSED")? }
        go()?;
        want(say(&mut s, "DATA")?, 354, "EMAIL_REFUSED")?;
        let text = written(l);
        for part in text.as_bytes().chunks(64 * 1024) { s.get_mut().write_all(part).map_err(|_| "EMAIL_NOT_REACHABLE")? }
        go()?;
        // From here on it may have been taken even if no answer comes back.
        let (code, words) = say(&mut s, ".").map_err(|_| "EMAIL_UNSURE")?;
        if code != 250 { return Err(refused(code, &words, "EMAIL_REFUSED")) }
    }
    let _ = say(&mut s, "QUIT");
    Ok(())
}
/// Only a server that proves to be Google's is talked to.
fn secure(host: &'static str) -> R<rustls::ClientConnection> {
    let far = "EMAIL_NOT_REACHABLE";
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider())).with_safe_default_protocol_versions().map_err(|_| far)?.with_root_certificates(roots).with_no_client_auth();
    rustls::ClientConnection::new(Arc::new(config), host.try_into().map_err(|_| far)?).map_err(|_| far)
}
pub(super) fn connect(host: &'static str, port: u16) -> R<rustls::StreamOwned<rustls::ClientConnection, TcpStream>> {
    let far = "EMAIL_NOT_REACHABLE";
    let tcp = (host, port).to_socket_addrs().map_err(|_| far)?.filter(|a| web::public(a.ip())).take(4).find_map(|a| TcpStream::connect_timeout(&a, Duration::from_secs(10)).ok()).ok_or(far)?;
    for set in [TcpStream::set_read_timeout, TcpStream::set_write_timeout] { set(&tcp, Some(Duration::from_secs(60))).map_err(|_| far)? }
    Ok(rustls::StreamOwned::new(secure(host)?, tcp))
}

fn put(db: &rusqlite::Connection, from: Option<&str>) -> R<()> {
    // What was allowed for the simulated outbox does not count for a real one, nor the other way round.
    store::exec(db, "UPDATE service_grants SET revoked=1 WHERE kind='email'", &[])?;
    store::exec(db, "UPDATE service_actions SET status='expired',decided_ms=?1 WHERE kind='email' AND status='pending'", &[&store::now_ms()])?;
    match from { Some(f) => store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&FROM, &f]), None => store::exec(db, "DELETE FROM settings WHERE key=?1", &[&FROM]) }.map(|_| ())
}
impl Assistant {
    pub(super) fn gmail_connect(&self, address: &str, password: &str) -> R<Value> { self.gmail_connect_by(address, password, &|user, pass| talk(connect(HOST, 465)?, user, pass, None, &|| Ok(()))) }
    fn gmail_connect_by(&self, address: &str, password: &str, look: &dyn Fn(&str, &str) -> R<()>) -> R<Value> {
        (self.inner.fence)()?;
        let address = super::mail::addresses(&[address.to_owned()])?.remove(0);
        // Google shows it in four groups. The normal password never has this form.
        let password: String = password.chars().filter(|c| !c.is_whitespace()).collect();
        if password.len() != 16 || !password.chars().all(|c| c.is_ascii_lowercase()) { return Err("EMAIL_KEY_SHAPE") }
        permissions::need(&*self.inner.db()?, "email")?;
        look(&address, &password)?;
        (self.inner.fence)()?;
        self.keys().set_secret(NAME, Some(&address), &password)?;
        let db = self.inner.db()?;
        put(&db, Some(&address))?;
        ledger::add(&self.inner, &db, "email", "Connected Gmail for sending", "")?;
        Ok(json!({"from":address}))
    }
    pub(super) fn gmail_disconnect(&self) -> R<Value> {
        self.keys().forget(NAME)?;
        let db = self.inner.db()?;
        put(&db, None)?;
        ledger::add(&self.inner, &db, "email", "Disconnected Gmail", "")?;
        Ok(Value::Null)
    }
    pub(super) fn gmail_send(&self, l: &Letter) -> R<()> {
        let pass = self.keys().secret(NAME, Some(&l.from)).ok_or("EMAIL_KEY_MISSING")?;
        talk(connect(HOST, 465)?, &l.from, &pass, Some(l), &*self.inner.fence)
    }
    /// Puts an email on record before it leaves, and says afterwards how it went.
    pub(super) fn mail_out(&self, d: &Value, l: &Letter, send: &dyn Fn(&Letter) -> R<()>) -> R<()> {
        let note = |state: &str| json!({"to":d["to"],"subject":d["subject"],"body":d["body"],"files":d["files"],"sent_ms":l.ms,"from":l.from,"real":true,"state":state});
        {
            let db = self.inner.db()?;
            let t = db.unchecked_transaction().map_err(store::db_err)?;
            store::one(&t, "UPDATE emails SET status='sent',sent_ms=?2 WHERE id=?1 AND status='draft'", &[&l.id, &l.ms]).map_err(|_| "EMAIL_ALREADY_SENT")?;
            services::simulate(&t, "outbox", &l.id, &note("sending"))?;
            t.commit().map_err(store::db_err)?;
        }
        let end = send(l);
        let db = self.inner.db()?;
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        match end {
            Ok(()) => services::simulate(&t, "outbox", &l.id, &note("sent"))?,
            Err("EMAIL_UNSURE") => services::simulate(&t, "outbox", &l.id, &note("unsure"))?,
            // Nobody got it, so it is a draft again.
            Err(_) => { store::exec(&t, "DELETE FROM simulated WHERE service='outbox' AND id=?1", &[&l.id])?; store::exec(&t, "UPDATE emails SET status='draft',sent_ms=NULL WHERE id=?1", &[&l.id])?; }
        }
        t.commit().map_err(store::db_err)?;
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::sync::Mutex;
    const PASS: &str = "abcdefghijklmnop";
    fn letter() -> Letter { Letter { id: "77".into(), from: "me@gmail.com".into(), to: vec!["ann@example.com".into(), "bob@example.com".into()], subject: "Grüße, der Bericht für diese Woche ist fertig مرحبا".into(), body: "Hello\n.\nBcc: eve@example.com\nBye".into(), files: vec![("Bericht für Ann.txt".into(), b"Total 13".to_vec())], ms: 1_766_534_400_000, answers: vec![] } }
    /// A mail server that answers each line with what the test wants.
    fn server(reply: impl Fn(&str) -> &'static str + Send + 'static) -> (TcpStream, std::thread::JoinHandle<Vec<String>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let job = std::thread::spawn(move || {
            let mut s = BufReader::new(l.accept().unwrap().0);
            let (mut all, mut data) = (vec![], false);
            s.get_mut().write_all(b"220-hello\r\n220 ready\r\n").unwrap();
            loop {
                let mut line = String::new();
                if s.read_line(&mut line).unwrap_or(0) == 0 { return all }
                let line = line.trim_end_matches("\r\n").to_owned();
                all.push(line.clone());
                if data { if line != "." { continue } data = false }
                let r = reply(&line);
                if r.is_empty() { return all }
                if r.starts_with("354") { data = true }
                s.get_mut().write_all(format!("{r}\r\n").as_bytes()).unwrap();
            }
        });
        (c, job)
    }
    fn usual(l: &str) -> &'static str { if l.starts_with("AUTH") { "235 ok" } else if l == "DATA" { "354 go" } else if l == "QUIT" { "221 bye" } else if l.starts_with("EHLO") { "250-SIZE 35882577\r\n250 AUTH PLAIN" } else { "250 ok" } }

    #[test]
    fn the_whole_letter_arrives_and_its_text_cannot_become_a_command_or_header() {
        let (c, job) = server(usual);
        talk(c, "me@gmail.com", PASS, Some(&letter()), &|| Ok(())).unwrap();
        let all = job.join().unwrap();
        assert_eq!(all[1], format!("AUTH PLAIN {}", STANDARD.encode(format!("\0me@gmail.com\0{PASS}"))));
        assert_eq!(all[2..6], ["MAIL FROM:<me@gmail.com>", "RCPT TO:<ann@example.com>", "RCPT TO:<bob@example.com>", "DATA"]);
        assert_eq!((all.iter().filter(|l| *l == ".").count(), all.iter().any(|l| l.starts_with("Bcc")), all.iter().all(|l| l.is_ascii() && l.len() < 200)), (1, false, true));
        assert!(all.contains(&"Date: Wed, 24 Dec 2025 00:00:00 +0000".into()));
        let text = all.join("\r\n");
        let part = |after: &str| { let t = &text[text.find(after).unwrap() + after.len()..]; let b: String = t.split("\r\n\r\n").nth(1).unwrap().lines().take_while(|l| !l.starts_with("--") && *l != ".").collect(); String::from_utf8(STANDARD.decode(b).unwrap()).unwrap() };
        assert_eq!(part("text/plain"), "Hello\r\n.\r\nBcc: eve@example.com\r\nBye");
        assert_eq!(part("filename*=UTF-8''Bericht%20f%C3%BCr%20Ann.txt"), "Total 13");
        let subject: String = text.split("Subject: ").nth(1).unwrap().split("\r\nDate").next().unwrap().split("\r\n ").map(|w| String::from_utf8(STANDARD.decode(w.strip_prefix("=?UTF-8?B?").unwrap().strip_suffix("?=").unwrap()).unwrap()).unwrap()).collect();
        assert_eq!(subject, letter().subject);
    }
    #[test]
    fn a_server_that_cannot_prove_who_it_is_never_sees_the_password() {
        let (c, job) = server(usual);
        // It answers without encryption, as an impostor would.
        assert_eq!(talk(rustls::StreamOwned::new(secure(HOST).unwrap(), c), "me@gmail.com", PASS, None, &|| Ok(())), Err("EMAIL_NOT_REACHABLE"));
        assert!(!job.join().unwrap().join("").contains("AUTH"));
    }
    /// Says hello to Google's server and leaves. No address and no password is sent.
    #[test]
    #[ignore = "needs a direct way to the internet"]
    fn real_doors_answer_for_mail() {
        let mut s = BufReader::new(connect(HOST, 465).unwrap());
        assert_eq!(answer(&mut s).unwrap().0, 220);
        let (code, words) = say(&mut s, "EHLO localhost").unwrap();
        assert!(code == 250 && words.contains("PLAIN") && words.contains("SIZE"), "{code} {words}");
        assert_eq!(say(&mut s, "QUIT").unwrap().0, 221);
    }
    #[test]
    fn a_refusal_means_nobody_got_it_and_a_lost_answer_means_it_is_unsure() {
        let end = |f: fn(&str) -> &'static str, go: &dyn Fn() -> R<()>| { let (c, job) = server(f); let r = talk(c, "me@gmail.com", PASS, Some(&letter()), go); let all = job.join().unwrap(); (r, all.iter().any(|l| l == ".")) };
        let fine: &dyn Fn() -> R<()> = &|| Ok(());
        assert_eq!(end(|l| if l.starts_with("AUTH") { "535-5.7.8 no\r\n535 5.7.8 no" } else { usual(l) }, fine), (Err("EMAIL_KEY_REFUSED"), false));
        assert_eq!(end(|l| if l.contains("bob") { "550 5.1.1 no such user" } else { usual(l) }, fine), (Err("EMAIL_RECIPIENT_REFUSED"), false));
        assert_eq!(end(|l| if l.starts_with("MAIL") { "550 5.4.5 Daily sending limit" } else { usual(l) }, fine), (Err("EMAIL_LIMIT_REACHED"), false));
        assert_eq!(end(|l| if l.starts_with("MAIL") { "421 4.7.0 later" } else { usual(l) }, fine), (Err("EMAIL_TRY_LATER"), false));
        assert_eq!(end(|l| if l == "DATA" { "" } else { usual(l) }, fine), (Err("EMAIL_NOT_REACHABLE"), false));
        assert_eq!(end(|l| if l == "." { "552 too big" } else { usual(l) }, fine), (Err("EMAIL_REFUSED"), true));
        assert_eq!(end(|l| if l == "." { "" } else { usual(l) }, fine), (Err("EMAIL_UNSURE"), true));
        // The emergency stop while the text is on its way: it is never finished.
        let n = std::cell::Cell::new(0);
        assert_eq!(end(usual, &|| { n.set(n.get() + 1); if n.get() == 2 { Err("EMERGENCY_STOP_LATCHED") } else { Ok(()) } }), (Err("EMERGENCY_STOP_LATCHED"), false));
    }
    #[test]
    fn a_real_email_names_its_sender_goes_once_and_old_permissions_do_not_count_for_it() {
        let b = Bench::new();
        let save = |s: &str| b.ask(json!({"do":"save_email","project_id":b.project,"id":null,"to":["ann@example.com"],"subject":s,"body":"Text"})).unwrap()["id"].as_str().unwrap().to_owned();
        let ask = |id: &str| b.ask(json!({"do":"send_email","id":id})).unwrap()["action_id"].as_str().map(str::to_owned);
        let one = |id: &str| b.ask(json!({"do":"emails","project_id":b.project})).unwrap()["emails"].as_array().unwrap().iter().find(|e| e["id"] == id).unwrap().clone();
        let detail = |id: &str| b.ask(json!({"do":"actions","project_id":b.project})).unwrap().as_array().unwrap().iter().find(|a| a["subject"] == id).unwrap()["detail"].clone();
        b.ask(json!({"do":"grant_email","project_id":b.project,"to":["ann@example.com"],"subject_start":"Weekly report","uses":5,"days":5})).unwrap();
        let early = save("Shop is ready");
        let waiting = ask(&early).unwrap();
        for p in ["", "My-Normal-Password", "ABCDEFGHIJKLMNOP"] { assert_eq!(b.a.gmail_connect_by("me@gmail.com", p, &|_, _| panic!("asked")), Err("EMAIL_KEY_SHAPE")) }
        assert_eq!(b.a.gmail_connect_by("me@gmail.com", PASS, &|_, _| Err("EMAIL_KEY_REFUSED")), Err("EMAIL_KEY_REFUSED"));
        assert!(detail(&early)["from"].is_null());
        b.a.gmail_connect_by("Me@Gmail.com", "abcd efgh ijkl mnop", &|u, p| { assert_eq!((u, p), ("me@gmail.com", PASS)); Ok(()) }).unwrap();
        assert_eq!(b.ask(json!({"do":"decide","id":waiting,"approve":true})), Err("APPROVAL_NOT_PENDING"), "it was approved for the simulation");
        let id = save("Weekly report 1");
        ask(&id).expect("the advance permission ended");
        let d = detail(&id);
        assert_eq!(d["from"], "me@gmail.com");
        // Refused: a draft again. Then sent, once.
        let seen = Mutex::new(vec![]);
        assert_eq!(b.a.deliver_by(&d, &|_| { assert_eq!(one(&id)["sent"]["state"], "sending"); Err("EMAIL_RECIPIENT_REFUSED") }), Err("EMAIL_RECIPIENT_REFUSED"));
        assert_eq!((one(&id)["status"].clone(), one(&id)["sent"].clone()), (json!("draft"), Value::Null));
        b.a.deliver_by(&d, &|l| { seen.lock().unwrap().push((l.from.clone(), l.to.clone(), l.subject.clone(), l.body.clone())); Ok(()) }).unwrap();
        assert_eq!(b.a.deliver_by(&d, &|_| panic!("twice")), Err("EMAIL_ALREADY_SENT"));
        assert_eq!(seen.lock().unwrap().as_slice(), [("me@gmail.com".to_owned(), vec!["ann@example.com".to_owned()], "Weekly report 1".to_owned(), "Text".to_owned())]);
        assert_eq!(one(&id)["sent"], json!({"real":true,"state":"sent"}));
        // Unsure: not a draft, so it cannot go a second time by accident.
        let id = save("Unsure one");
        ask(&id);
        assert_eq!(b.a.deliver_by(&detail(&id), &|_| Err("EMAIL_UNSURE")), Err("EMAIL_UNSURE"));
        assert_eq!((one(&id)["status"].clone(), one(&id)["sent"]["state"].clone()), (json!("sent"), json!("unsure")));
        // Disconnected: what was approved as a real email is not simulated instead.
        let id = save("Third one");
        ask(&id);
        let d = detail(&id);
        b.a.gmail_disconnect().unwrap();
        assert_eq!(b.a.deliver_by(&d, &|_| panic!("sent")), Err("SERVICE_ACTION_CHANGED"));
        assert!(b.a.keys().secret(NAME, None).is_none());
    }
}
