//! Emails. Writing a draft is free; sending one is a recorded change that the
//! owner approves word for word, or that a narrow standing permission covers.
//! Until the owner connects a mail account the outbox is simulated: then no
//! email leaves this computer.
use super::{enclosed, files, redact::redact, services, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

const DAY: i64 = 24 * 3_600_000;

/// Plain addresses only: no display names, lists or line breaks that could hide a second recipient.
pub(super) fn addresses(to: &[String]) -> R<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for a in to {
        let a = a.trim();
        let (name, host) = a.split_once('@').ok_or("EMAIL_ADDRESS_REJECTED")?;
        let part = |s: &str, extra: &str| !s.is_empty() && !s.starts_with('.') && !s.ends_with('.') && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
        if a.len() > 254 || !part(name, "._+-") || !part(host, ".-") || !host.contains('.') { return Err("EMAIL_ADDRESS_REJECTED") }
        let a = a.to_ascii_lowercase();
        if !out.contains(&a) { out.push(a) }
    }
    if out.is_empty() || out.len() > 10 { return Err("EMAIL_ADDRESS_REJECTED") }
    Ok(out)
}
/// Characters that change what the reader sees without being visible.
pub(super) fn hidden(c: char) -> bool { matches!(c, '\u{200b}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}') }
fn line(text: &str) -> R<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 200 || text.chars().any(|c| c.is_control() || hidden(c)) { return Err("EMAIL_TEXT_REJECTED") }
    Ok(text.into())
}
fn email(db: &Connection, id: &str) -> R<Value> {
    let mut e = store::rows(db, "SELECT * FROM emails WHERE id=?1", &[&id])?.pop().ok_or("NOT_FOUND")?;
    e["recipients"] = e["recipients"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
    e["files"] = enclosed::list(db, id)?.into();
    e["from"] = store::setting(db, super::gmail::FROM).into();
    e["answers"] = super::inbox::answered(db, id)?;
    Ok(e)
}
/// Exactly what an approval covers.
fn detail(e: &Value) -> Value {
    let text = format!("{}\n{}", e["subject"].as_str().unwrap_or(""), e["body"].as_str().unwrap_or(""));
    let mut d = json!({"email_id":e["id"],"to":e["recipients"],"subject":e["subject"],"body":e["body"],"looks_secret":redact(&text) != text});
    if e["files"].as_array().is_some_and(|f| !f.is_empty()) { d["files"] = e["files"].clone() }
    // A real email: the owner sees from whom it comes.
    if !e["from"].is_null() { d["from"] = e["from"].clone() }
    if !e["answers"].is_null() { d["answers"] = e["answers"].clone() }
    d
}
pub(super) fn state(db: &Connection, project: &str) -> R<Value> {
    let mut emails = vec![];
    for r in store::rows(db, "SELECT id FROM emails WHERE project_id=?1 ORDER BY status<>'draft',updated_ms DESC,rowid DESC LIMIT 100", &[&project])? {
        let id = r["id"].as_str().unwrap_or("");
        let mut e = email(db, id)?;
        let out = store::rows(db, "SELECT data FROM simulated WHERE service='outbox' AND id=?1", &[&id])?.pop().and_then(|o| serde_json::from_str::<Value>(o["data"].as_str()?).ok());
        e["sent"] = out.map_or(Value::Null, |o| json!({"real":o["real"] == true,"state":o["state"]}));
        emails.push(e);
    }
    // Files chats saved for this project, the newest version of each.
    let saved = store::rows(db, "SELECT a.id,a.name,a.size FROM artifacts a WHERE a.project_id=?1 AND NOT EXISTS(SELECT 1 FROM artifacts b WHERE b.project_id=a.project_id AND b.name=a.name AND b.conversation_id IS a.conversation_id AND b.version>a.version) ORDER BY a.created_ms DESC LIMIT 50", &[&project])?;
    Ok(json!({"emails":emails,"saved":saved,"from":store::setting(db, super::gmail::FROM),"on":super::permissions::on(db, "email")}))
}
/// Writes or changes a draft. A changed draft needs a new approval.
pub(super) fn save(db: &Connection, project: &str, conversation: Option<&str>, id: Option<&str>, to: &[String], subject: &str, body: &str) -> R<String> {
    super::permissions::used(db, "email")?;
    let (to, subject, now) = (json!(addresses(to)?).to_string(), line(subject)?, store::now_ms());
    if body.trim().is_empty() || body.len() > 50_000 || body.chars().any(|c| (c.is_control() && c != '\n' && c != '\t') || hidden(c)) { return Err("EMAIL_TEXT_REJECTED") }
    if let Some(id) = id {
        withdraw(db, id)?;
        store::one(db, "UPDATE emails SET recipients=?2,subject=?3,body=?4,updated_ms=?5 WHERE id=?1 AND status='draft'", &[&id, &to, &subject, &body, &now]).map_err(|_| "EMAIL_ALREADY_SENT")?;
        return Ok(id.into());
    }
    let id = store::id();
    store::exec(db, "INSERT INTO emails(id,project_id,conversation_id,recipients,subject,body,status,created_ms,updated_ms) VALUES(?1,?2,?3,?4,?5,?6,'draft',?7,?7)", &[&id, &project, &conversation, &to, &subject, &body, &now])?;
    Ok(id)
}
pub(super) fn withdraw(db: &Connection, id: &str) -> R<()> { store::exec(db, "UPDATE service_actions SET status='expired',decided_ms=?2 WHERE kind='email' AND subject=?1 AND status='pending'", &[&id, &store::now_ms()]).map(|_| ()) }
pub(super) fn delete(db: &Connection, id: &str) -> R<()> {
    withdraw(db, id)?;
    store::one(db, "DELETE FROM emails WHERE id=?1 AND status='draft'", &[&id]).map_err(|_| "EMAIL_ALREADY_SENT")
}
/// A standing permission names every address and how the subject begins.
pub(super) fn grant(db: &Connection, project: &str, to: &[String], subject: &str, uses: i64, days: i64) -> R<()> {
    super::permissions::need(db, "email")?;
    let (to, subject) = (addresses(to)?, line(subject)?);
    if subject.chars().count() < 5 || !(1..=20).contains(&uses) || !(1..=30).contains(&days) { return Err("EMAIL_GRANT_REJECTED") }
    super::policy::advance(db, "advance", uses, days)?;
    let now = store::now_ms();
    store::exec(db, "INSERT INTO service_grants(id,project_id,kind,scope,uses,until_ms,created_ms) VALUES(?1,?2,'email',?3,?4,?5,?6)", &[&store::id(), &project, &json!({"to":to,"subject_start":subject}).to_string(), &uses, &(now + days * DAY), &now]).map(|_| ())
}
/// The standing permissions that cover this exact email now.
fn covering(db: &Connection, e: &Value) -> R<Vec<String>> {
    if detail(e)["looks_secret"] == true { return Ok(vec![]) }
    // Nobody has read a file in advance.
    if !detail(e)["files"].is_null() { return Ok(vec![]) }
    // A chat that opened confidential files always asks the owner.
    if let (Some(p), Some(c)) = (e["project_id"].as_str(), e["conversation_id"].as_str()) { if super::broker::tainted(db, c)? || super::classify::touched(db, p, c)? >= super::classify::Level::Confidential { return Ok(vec![]) } }
    if super::classify::value(&detail(e)) >= super::classify::Level::Confidential { return Ok(vec![]) }
    let (to, subject) = (e["recipients"].as_array().cloned().unwrap_or_default(), e["subject"].as_str().unwrap_or(""));
    Ok(store::rows(db, "SELECT id,scope FROM service_grants WHERE kind='email' AND project_id=?1 AND revoked=0 AND used<uses AND until_ms>?2 ORDER BY until_ms", &[&e["project_id"].as_str(), &store::now_ms()])?.into_iter().filter(|g| {
        let s: Value = g["scope"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
        let allowed = s["to"].as_array().cloned().unwrap_or_default();
        !to.is_empty() && to.iter().all(|a| allowed.contains(a)) && s["subject_start"].as_str().is_some_and(|p| subject.starts_with(p))
    }).filter_map(|g| g["id"].as_str().map(str::to_owned)).collect())
}
impl Assistant {
    /// Asks the owner, or sends at once when a standing permission covers it.
    pub(super) fn send_email(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        let (action, grant) = {
            let db = self.inner.db()?;
            super::permissions::need(&db, "email")?;
            let e = email(&db, id)?;
            if e["status"] != "draft" { return Err("EMAIL_ALREADY_SENT") }
            let to: Vec<&str> = e["recipients"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            (services::propose(&db, e["project_id"].as_str(), "email", id, &format!("Send an email to {}", files::clip(&to.join(", "), 120)), &detail(&e))?, covering(&db, &e)?.into_iter().next())
        };
        match grant { Some(g) => self.carry_out(&action, &format!("grant:{g}")).map(|_| json!({"action_id":null})), None => Ok(json!({"action_id":action})) }
    }
    /// A draft from a chat. It is sent only if the task may act and a standing permission covers it.
    pub(super) fn draft_email(&self, project: &str, conversation: &str, may_send: bool, to: &[String], subject: &str, body: &str, with: Vec<enclosed::Ready>) -> R<String> {
        let (id, covered) = { let db = self.inner.db()?; let id = save(&db, project, Some(conversation), None, to, subject, body)?; if !with.is_empty() { if let Err(code) = enclosed::add(&db, &id, with) { delete(&db, &id)?; return Err(code) } } let c = !covering(&db, &email(&db, &id)?)?.is_empty(); (id, c) };
        if may_send && covered { self.send_email(&id)?; return Ok(if store::setting(&*self.inner.db()?, super::gmail::FROM).is_some() { "Sent from the owner's address under a standing permission of the owner." } else { "Sent to the simulated outbox under a standing permission of the owner." }.into()) }
        Ok("Saved as a draft. It was not sent: the owner reads, changes and sends it under Online services.".into())
    }
    pub(super) fn use_email_grant(&self, grant: &str, d: &Value) -> R<()> {
        let db = self.inner.db()?;
        let e = email(&db, d["email_id"].as_str().unwrap_or(""))?;
        if detail(&e) != *d || !covering(&db, &e)?.iter().any(|g| g == grant) { return Err("GRANT_NOT_VALID") }
        store::one(&db, "UPDATE service_grants SET used=used+1 WHERE id=?1 AND revoked=0 AND used<uses AND until_ms>?2", &[&grant, &store::now_ms()]).map_err(|_| "GRANT_NOT_VALID")
    }
    /// Puts the approved words into the outbox. The email's own number is its
    /// key there, so it can never be in it twice.
    pub(super) fn deliver(&self, d: &Value) -> R<Value> { self.deliver_by(d, &|l| self.gmail_send(l)) }
    pub(super) fn deliver_by(&self, d: &Value, send: &dyn Fn(&super::gmail::Letter) -> R<()>) -> R<Value> {
        let db = self.inner.db()?;
        // Also an approval given earlier ends with the permission.
        super::permissions::used(&db, "email")?;
        let id = d["email_id"].as_str().unwrap_or("");
        let e = email(&db, id)?;
        if e["status"] != "draft" { return Err("EMAIL_ALREADY_SENT") }
        if detail(&e) != *d { return Err("SERVICE_ACTION_CHANGED") }
        if let Some(from) = d["from"].as_str() {
            let text = |k: &str| d[k].as_str().unwrap_or("").to_owned();
            let l = super::gmail::Letter { id: id.into(), from: from.into(), to: d["to"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(), subject: text("subject"), body: text("body"), files: enclosed::content(&db, id)?, ms: store::now_ms(), answers: d["answers"]["all"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect() };
            drop(db);
            self.mail_out(d, &l, send)?;
            return Ok(json!({"email_id":id}));
        }
        let (t, now) = (db.unchecked_transaction().map_err(store::db_err)?, store::now_ms());
        let mut out = json!({"to":d["to"],"subject":d["subject"],"body":d["body"],"sent_ms":now});
        let with = enclosed::sent(&t, id)?;
        if !with.is_empty() { out["files"] = with.into() }
        services::simulate(&t, "outbox", id, &out)?;
        store::one(&t, "UPDATE emails SET status='sent',sent_ms=?2 WHERE id=?1", &[&id, &now])?;
        t.commit().map_err(store::db_err)?;
        Ok(json!({"email_id":id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::services::Bench;
    fn draft(b: &Bench, to: &[&str], subject: &str, body: &str) -> R<String> { b.ask(json!({"do":"save_email","project_id":b.project,"id":null,"to":to,"subject":subject,"body":body})).map(|v| v["id"].as_str().unwrap().into()) }
    fn send(b: &Bench, id: &str) -> R<Option<String>> { b.ask(json!({"do":"send_email","id":id})).map(|v| v["action_id"].as_str().map(str::to_owned)) }
    fn decide(b: &Bench, id: &str) -> R<Value> { b.ask(json!({"do":"decide","id":id,"approve":true})) }
    fn outbox(b: &Bench) -> Vec<(String, Value)> { services::simulated(&b.a.inner.db().unwrap(), "outbox").unwrap() }
    fn allow(b: &Bench, to: &[&str], start: &str, uses: i64) -> R<Value> { b.ask(json!({"do":"grant_email","project_id":b.project,"to":to,"subject_start":start,"uses":uses,"days":7})) }
    #[test]
    fn an_email_is_sent_once_and_only_in_the_words_the_owner_approved() {
        let b = Bench::new();
        let id = draft(&b, &["Ann@Example.com", "ann@example.com"], "Hello", "First text").unwrap();
        assert!(outbox(&b).is_empty());
        let old = send(&b, &id).unwrap().unwrap();
        assert!(outbox(&b).is_empty());
        // Changing any word withdraws the question; a change behind its back is noticed.
        b.ask(json!({"do":"save_email","project_id":b.project,"id":id,"to":["ann@example.com"],"subject":"Hello","body":"Second text"})).unwrap();
        assert_eq!(decide(&b, &old), Err("APPROVAL_NOT_PENDING"));
        let next = send(&b, &id).unwrap().unwrap();
        b.sql("UPDATE emails SET recipients='[\"eve@example.com\"]'");
        assert_eq!(decide(&b, &next), Err("SERVICE_ACTION_CHANGED"));
        b.sql("UPDATE emails SET recipients='[\"ann@example.com\"]'");
        let good = send(&b, &id).unwrap().unwrap();
        decide(&b, &good).unwrap();
        let sent = outbox(&b);
        assert_eq!((sent.len(), &sent[0].1["to"], &sent[0].1["body"]), (1, &json!(["ann@example.com"]), &json!("Second text")));
        assert_eq!(send(&b, &id), Err("EMAIL_ALREADY_SENT"));
        assert_eq!(b.ask(json!({"do":"delete_email","id":id})), Err("EMAIL_ALREADY_SENT"));
        assert_eq!(b.ask(json!({"do":"save_email","project_id":b.project,"id":id,"to":["ann@example.com"],"subject":"Hello","body":"x"})), Err("EMAIL_ALREADY_SENT"));
    }
    #[test]
    fn a_standing_permission_covers_only_its_addresses_subject_number_and_time() {
        let b = Bench::new();
        for (to, start, uses) in [(vec!["not an address"], "Weekly report", 1), (vec!["ann@example.com"], "We", 1), (vec!["ann@example.com"], "Weekly report", 21), (vec![], "Weekly report", 1)] { assert!(allow(&b, &to, start, uses).is_err()) }
        allow(&b, &["ann@example.com", "bo@example.com"], "Weekly report", 2).unwrap();
        let go = |to: &[&str], subject: &str, body: &str| send(&b, &draft(&b, to, subject, body).unwrap()).unwrap().is_none();
        assert!(!go(&["ann@example.com", "eve@example.com"], "Weekly report 1", "text"));
        assert!(!go(&["ann@example.com"], "Invoice", "text"));
        assert_eq!(send(&b, &draft(&b, &["ann@example.com"], "Weekly report 1", "password = \"hunter2hunter2\"").unwrap()), Err("CLASS_RESTRICTED"), "not even with the owner's approval");
        assert!(!go(&["ann@example.com"], "Weekly report 1", "name,phone\nAnna,123"), "confidential words always ask");
        assert!(outbox(&b).is_empty());
        // Emergency stop is stronger than any permission.
        let waiting = draft(&b, &["bo@example.com"], "Weekly report 1", "text").unwrap();
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(send(&b, &waiting), Err("EMERGENCY_STOP_LATCHED"));
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(send(&b, &waiting), Ok(None));
        assert!(go(&["ann@example.com"], "Weekly report 2", "text"));
        assert!(!go(&["ann@example.com"], "Weekly report 3", "text"));
        assert_eq!(outbox(&b).len(), 2);
        // Withdrawn, ended, or meant for a different project.
        for undo in ["UPDATE service_grants SET revoked=1", "UPDATE service_grants SET until_ms=1", "UPDATE service_grants SET project_id=NULL", services::AFTER_RESTORE] {
            allow(&b, &["ann@example.com"], "Weekly report", 5).unwrap();
            b.sql(undo);
            assert!(!go(&["ann@example.com"], "Weekly report 4", "text"), "{undo}");
        }
        assert_eq!(b.a.carry_out(&send(&b, &draft(&b, &["ann@example.com"], "Other", "text").unwrap()).unwrap().unwrap(), "automatic"), Err("GRANT_NOT_VALID"));
    }
    #[test]
    fn hidden_recipients_and_characters_are_refused() {
        let b = Bench::new();
        for to in ["a@b.com\nBcc: eve@example.com", "Ann <ann@example.com>", "a@b.com,eve@example.com", "a@localhost", "аnn@example.com", "@example.com", "a..b@example.com"] { assert_eq!(draft(&b, &[to], "Hi", "x"), Err("EMAIL_ADDRESS_REJECTED"), "{to}") }
        for subject in ["", "Hi\r\nBcc: eve@example.com", "Hi \u{202e}txt"] { assert_eq!(draft(&b, &["a@b.com"], subject, "x"), Err("EMAIL_TEXT_REJECTED")) }
        assert_eq!(draft(&b, &["a@b.com"], "Hi", "text\u{200b}"), Err("EMAIL_TEXT_REJECTED"));
    }
}
