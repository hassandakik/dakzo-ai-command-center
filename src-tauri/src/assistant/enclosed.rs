//! Files that go with an email. They are copied when they are added, so what
//! the owner approves is exactly what is sent: name, size and check sum of
//! each file belong to the approval, and any change asks again.
use super::{classify::{self, Level}, documents, files, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const MOST: usize = 10;
const EACH: usize = 5 * 1024 * 1024;
const ALL: i64 = 10 * 1024 * 1024;
/// A double click runs these; mail services refuse them as well.
const PROGRAMS: &[&str] = &["exe", "com", "bat", "cmd", "scr", "pif", "msi", "msix", "ps1", "vbs", "vbe", "wsf", "hta", "lnk", "reg", "jar", "cpl", "dll"];

/// A file that was looked at and may go with an email.
pub(super) struct Ready { name: String, bytes: Vec<u8>, level: Level }
/// Looks at the content. `path` is its place in the project, if it has one.
pub(super) fn ready(classes: &classify::Classes, path: &str, name: &str, bytes: Vec<u8>) -> R<Ready> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("").trim().to_owned();
    if name.is_empty() || name.starts_with('.') || name.ends_with('.') || name.chars().count() > 120 || name.chars().any(|c| c.is_control() || super::mail::hidden(c) || "<>:\"|?*".contains(c)) { return Err("EMAIL_FILE_NAME") }
    if name.rsplit_once('.').is_some_and(|(_, e)| PROGRAMS.contains(&e.trim().to_ascii_lowercase().as_str())) || bytes.starts_with(b"MZ") || bytes.starts_with(b"\x7fELF") { return Err("EMAIL_FILE_KIND") }
    if bytes.is_empty() { return Err("ATTACHMENT_EMPTY") }
    if bytes.len() > EACH { return Err("EMAIL_FILES_TOO_LARGE") }
    let text = match std::str::from_utf8(&bytes) { Ok(t) if !t.contains('\0') => Some(t.to_owned()), _ if documents::readable(&name) => documents::text(&name, bytes.clone()).ok(), _ => None };
    let level = classify::file(classes, if path.is_empty() { &name } else { path }, text.as_deref()).0;
    // What it says inside counts, whatever the owner said about files of this name.
    if level == Level::Restricted || text.is_some_and(|t| classify::text(&t).0 == Level::Restricted) { return Err("CLASS_RESTRICTED") }
    Ok(Ready { name, bytes, level })
}
pub(super) fn list(db: &Connection, email: &str) -> R<Vec<Value>> { store::rows(db, "SELECT id,name,size,sha256,level FROM email_files WHERE email_id=?1 ORDER BY rowid", &[&email]) }
/// Adds files to a draft. One with the same name takes the place of the old one.
pub(super) fn add(db: &Connection, email: &str, all: Vec<Ready>) -> R<()> {
    let t = db.unchecked_transaction().map_err(store::db_err)?;
    if store::row(&t, "SELECT status FROM emails WHERE id=?1", &[&email])?["status"] != "draft" { return Err("EMAIL_ALREADY_SENT") }
    for f in all {
        store::exec(&t, "DELETE FROM email_files WHERE email_id=?1 AND name=?2 COLLATE NOCASE", &[&email, &f.name])?;
        store::exec(&t, "INSERT INTO email_files(id,email_id,name,size,sha256,level,data,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", &[&store::id(), &email, &f.name, &(f.bytes.len() as i64), &files::sha(&f.bytes), &json!(f.level).as_str().unwrap_or("confidential"), &f.bytes, &store::now_ms()])?;
    }
    let now = list(&t, email)?;
    if now.len() > MOST || now.iter().filter_map(|f| f["size"].as_i64()).sum::<i64>() > ALL { return Err("EMAIL_FILES_TOO_LARGE") }
    changed(&t, email)?;
    t.commit().map_err(store::db_err)
}
/// The question to the owner no longer fits; it is asked again.
fn changed(db: &Connection, email: &str) -> R<()> { super::mail::withdraw(db, email)?; store::exec(db, "UPDATE emails SET updated_ms=?2 WHERE id=?1", &[&email, &store::now_ms()]).map(|_| ()) }
fn bytes(db: &Connection, email: &str, file: &str) -> R<(String, Vec<u8>)> {
    let (name, sha, data): (String, String, Vec<u8>) = db.query_row("SELECT name,sha256,data FROM email_files WHERE id=?1 AND email_id=?2", [file, email], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(|_| "NOT_FOUND")?;
    if files::sha(&data) != sha { return Err("SERVICE_ACTION_CHANGED") }
    Ok((name, data))
}
/// Every file with its content, each checked again.
pub(super) fn content(db: &Connection, email: &str) -> R<Vec<(String, Vec<u8>)>> { list(db, email)?.iter().map(|f| bytes(db, email, f["id"].as_str().unwrap_or(""))).collect() }
/// Hands every file to the simulated outbox, after checking each again.
pub(super) fn sent(db: &Connection, email: &str) -> R<Vec<Value>> { list(db, email)?.into_iter().map(|f| { let (name, data) = bytes(db, email, f["id"].as_str().unwrap_or(""))?; Ok(json!({"name":name,"size":data.len(),"sha256":files::sha(&data)})) }).collect() }

impl Assistant {
    /// From the owner's computer (`data`), or a file a chat saved (`saved`).
    pub(super) fn attach_email(&self, id: &str, name: &str, data: Option<&str>, saved: Option<&str>) -> R<Value> {
        use base64::Engine as _;
        (self.inner.fence)()?;
        let (classes, project) = { let db = self.inner.db()?; super::permissions::used(&db, "email")?; let e = store::row(&db, "SELECT project_id FROM emails WHERE id=?1", &[&id])?; let p = e["project_id"].as_str().unwrap_or("").to_owned(); (classify::of(&db, &p)?, p) };
        let (name, bytes) = match (data, saved) {
            (Some(d), None) => { if d.len() > EACH / 3 * 4 + 8 { return Err("EMAIL_FILES_TOO_LARGE") } (name.to_owned(), base64::engine::general_purpose::STANDARD.decode(d).map_err(|_| "ATTACHMENT_REJECTED")?) }
            (None, Some(s)) => {
                let row = store::row(&*self.inner.db()?, "SELECT name,sha256 FROM artifacts WHERE id=?1 AND project_id=?2", &[&s, &project])?;
                let bytes = super::vault::read(&self.inner.dir.join("artifacts").join(super::uuid(s)?)).map_err(|_| "FILE_NOT_FOUND")?;
                if row["sha256"].as_str() != Some(files::sha(&bytes).as_str()) { return Err("ATTACHMENT_UNAVAILABLE") }
                (row["name"].as_str().unwrap_or("").to_owned(), bytes)
            }
            _ => return Err("ATTACHMENT_REJECTED"),
        };
        let one = ready(&classes, "", &name, bytes)?;
        let db = self.inner.db()?;
        add(&db, id, vec![one])?;
        Ok(json!({"files":list(&db, id)?}))
    }
    pub(super) fn detach_email(&self, id: &str, file: &str) -> R<Value> {
        let db = self.inner.db()?;
        store::one(&db, "DELETE FROM email_files WHERE id=?2 AND email_id=?1 AND EXISTS(SELECT 1 FROM emails WHERE id=?1 AND status='draft')", &[&id, &file]).map_err(|_| "EMAIL_ALREADY_SENT")?;
        changed(&db, id)?;
        Ok(Value::Null)
    }
    /// What is in a file, so that the owner can read it before approving.
    pub(super) fn email_file(&self, id: &str, file: &str) -> R<Value> {
        let (name, data) = bytes(&*self.inner.db()?, id, file)?;
        super::look(json!({"name":name}), data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::{self, Bench};
    use base64::Engine as _;
    fn code(b: &[u8]) -> String { base64::engine::general_purpose::STANDARD.encode(b) }
    #[test]
    fn files_go_with_an_email_only_as_the_owner_approved_them() {
        let b = Bench::new();
        let id = b.ask(json!({"do":"save_email","project_id":b.project,"id":null,"to":["ann@example.com"],"subject":"Weekly report 1","body":"See the file."})).unwrap()["id"].as_str().unwrap().to_owned();
        let put = |name: &str, bytes: &[u8]| b.ask(json!({"do":"attach_email","id":id,"name":name,"data":code(bytes)}));
        let send = || b.ask(json!({"do":"send_email","id":id})).map(|v| v["action_id"].as_str().map(str::to_owned));
        let decide = |a: &str| b.ask(json!({"do":"decide","id":a,"approve":true}));
        let outbox = || services::simulated(&b.a.inner.db().unwrap(), "outbox").unwrap();
        // Even an advance permission for this address and subject asks.
        b.ask(json!({"do":"grant_email","project_id":b.project,"to":["ann@example.com"],"subject_start":"Weekly report","uses":5,"days":7})).unwrap();
        put("C:\\reports\\report.txt", b"Total 12").unwrap();
        let first = send().unwrap().expect("a file always asks");
        // The same name again takes its place, and the question no longer fits.
        let now = put("report.txt", b"Total 13").unwrap();
        assert_eq!((now["files"].as_array().unwrap().len(), &now["files"][0]["name"], &now["files"][0]["size"], &now["files"][0]["level"]), (1, &json!("report.txt"), &json!(8), &json!("internal")));
        assert_eq!(decide(&first), Err("APPROVAL_NOT_PENDING"));
        let file = now["files"][0]["id"].as_str().unwrap().to_owned();
        assert_eq!(b.ask(json!({"do":"email_file","id":id,"file":file})).unwrap()["text"], "Total 13");
        // Changed behind DAKZO's back: noticed by the list and by the content.
        for (bad, good) in [("sha256='x'", format!("sha256='{}'", files::sha(b"Total 13"))), ("data=x'41'", format!("data=x'{}'", "546f74616c203133"))] {
            let a = send().unwrap().unwrap();
            b.sql(&format!("UPDATE email_files SET {bad}"));
            assert_eq!(decide(&a), Err("SERVICE_ACTION_CHANGED"), "{bad}");
            b.sql(&format!("UPDATE email_files SET {good}"));
        }
        assert!(outbox().is_empty());
        let a = send().unwrap().unwrap();
        decide(&a).unwrap();
        assert_eq!(outbox()[0].1["files"], json!([{"name":"report.txt","size":8,"sha256":files::sha(b"Total 13")}]));
        assert_eq!((put("late.txt", b"x"), b.ask(json!({"do":"detach_email","id":id,"file":file}))), (Err("EMAIL_ALREADY_SENT"), Err("EMAIL_ALREADY_SENT")));
    }
    #[test]
    fn what_may_not_go_out_is_refused_before_it_is_kept() {
        let c = classify::Classes { marks: vec![classify::Mark { path: "plans/*".into(), level: Level::Restricted }], ..Default::default() };
        let go = |path: &str, name: &str, b: &[u8]| ready(&c, path, name, b.to_vec()).map(|r| (r.name, r.level));
        assert_eq!(go("", "a.txt", b"hello"), Ok(("a.txt".into(), Level::Internal)));
        assert_eq!(go("", "a.bin", &[0, 1, 2]), Ok(("a.bin".into(), Level::Confidential)), "nobody could read it");
        for (path, name, b, why) in [("", "setup.exe", &b"x"[..], "EMAIL_FILE_KIND"), ("", "photo.jpg", b"MZ\x90", "EMAIL_FILE_KIND"), ("", "a\u{202e}txt.md", b"x", "EMAIL_FILE_NAME"), ("", ".env", b"x", "EMAIL_FILE_NAME"), ("", "a.txt", b"", "ATTACHMENT_EMPTY"), ("", "a.txt", b"password = \"hunter2hunter2\"", "CLASS_RESTRICTED"), ("plans/a.txt", "a.txt", b"x", "CLASS_RESTRICTED"), ("", "big.txt", &vec![b'a'; EACH + 1], "EMAIL_FILES_TOO_LARGE")] { assert_eq!(go(path, name, b), Err(why), "{name}") }
        // The words inside a Word file count too.
        let word = super::super::office::make("offer.docx", "password = \"hunter2hunter2\"").unwrap();
        assert_eq!(go("", "offer.docx", &word), Err("CLASS_RESTRICTED"));
        let b = Bench::new();
        let id = b.ask(json!({"do":"save_email","project_id":b.project,"id":null,"to":["ann@example.com"],"subject":"Hi","body":"x"})).unwrap()["id"].as_str().unwrap().to_owned();
        let db = b.a.inner.db().unwrap();
        let part = |n: usize, size: usize| Ready { name: format!("{n}.txt"), bytes: vec![b'a'; size], level: Level::Internal };
        assert_eq!(add(&db, &id, (0..3).map(|n| part(n, EACH)).collect()), Err("EMAIL_FILES_TOO_LARGE"));
        assert_eq!(add(&db, &id, (0..11).map(|n| part(n, 1)).collect()), Err("EMAIL_FILES_TOO_LARGE"));
        assert_eq!(list(&db, &id).unwrap().len(), 0, "all or nothing");
        add(&db, &id, (0..10).map(|n| part(n, 1)).collect()).unwrap();
        store::exec(&db, "DELETE FROM emails WHERE id=?1", &[&id]).unwrap();
        assert_eq!(list(&db, &id).unwrap().len(), 0, "a deleted draft leaves no file behind");
    }
}
