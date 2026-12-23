//! When a task in a chat counts as done. The owner names what must be shown;
//! without that, changed files need a passed test. Each point is judged from
//! recorded results, never from what an answer claims, and a later change
//! takes earlier evidence back.
use super::{delivery, files, gate, proof, store::{self, R}, work, Assistant, Inner};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Proof {
    /// Tests DAKZO ran itself in this chat.
    Tests,
    /// A JUnit report the owner's own tool wrote after the last change.
    Report,
    /// A file that must be there.
    File,
    /// The last commit has the independent reviews its risk asks for.
    Review,
    /// The owner looks and says so.
    Owner,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Criterion { #[serde(default)] pub id: String, pub text: String, pub proof: Proof, #[serde(default)] pub path: String }

fn key(conversation: &str) -> String { format!("criteria-{conversation}") }
fn load(db: &Connection, conversation: &str) -> R<Value> {
    Ok(match store::rows(db, "SELECT data FROM records WHERE id=?1", &[&key(conversation)])?.pop() { Some(r) => r["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).ok_or("ASSISTANT_STORE_DAMAGED")?, None => json!({"criteria":[],"confirmed":{},"history":[]}) })
}
fn store_it(db: &Connection, conversation: &str, data: &Value) -> R<()> {
    let now = store::now_ms();
    store::exec(db, "INSERT INTO records SELECT ?1,project_id,id,'criteria','','',?3,?4,?4 FROM conversations WHERE id=?2 ON CONFLICT(id) DO UPDATE SET data=?3,updated_ms=?4", &[&key(conversation), &conversation, &data.to_string(), &now]).and_then(|n| if n == 1 { Ok(()) } else { Err("NOT_FOUND") })
}
/// Forgets what belonged to deleted chats.
pub(super) fn tidy(db: &Connection) -> R<()> { store::exec(db, "DELETE FROM records WHERE kind IN('criteria','handover') AND conversation_id IS NULL", &[]).map(|_| ()) }

pub(super) fn save(db: &Connection, conversation: &str, mut all: Vec<Criterion>) -> R<()> {
    if all.len() > 12 { return Err("CRITERIA_REJECTED") }
    for c in &mut all {
        (c.text, c.path) = (c.text.trim().to_owned(), c.path.trim().replace('\\', "/"));
        if c.text.is_empty() || c.text.len() > 600 || c.path.len() > 400 || matches!(c.proof, Proof::Report | Proof::File) == c.path.is_empty() { return Err("CRITERIA_REJECTED") }
        if c.id.is_empty() || c.id.len() > 40 { c.id = store::id() }
    }
    let mut data = load(db, conversation)?;
    let new = json!(all);
    if data["criteria"] == new { return Ok(()) }
    if let (Some(h), true) = (data["history"].as_array_mut().map(std::mem::take), data["criteria"] != json!([])) {
        let mut h = h;
        h.push(json!({"ms":data["set_ms"],"criteria":data["criteria"]}));
        let from = h.len().saturating_sub(20);
        data["history"] = h[from..].into();
    }
    // A confirmation belongs to the exact words that were confirmed.
    let old = data["criteria"].as_array().cloned().unwrap_or_default();
    if let Some(c) = data["confirmed"].as_object_mut() { c.retain(|id, _| old.iter().any(|o| o["id"] == id.as_str() && new.as_array().is_some_and(|n| n.contains(o)))) }
    (data["criteria"], data["set_ms"]) = (new, store::now_ms().into());
    store_it(db, conversation, &data)
}
/// One short part of the prompt: what the task is measured by.
pub(super) fn prompt(db: &Connection, conversation: &str) -> R<String> {
    let data = load(db, conversation)?;
    let all: Vec<&str> = data["criteria"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
    Ok(if all.is_empty() { String::new() } else { format!("The owner calls this task done only when:\n- {}\n", all.join("\n- ")) })
}
/// Whether this chat must name its points before it may change files.
pub(super) fn first(db: &Connection, conversation: &str) -> bool {
    let Ok(row) = store::row(db, "SELECT project_id FROM conversations WHERE id=?1", &[&conversation]) else { return false };
    row["project_id"].as_str().is_some_and(|p| work::data(db, p, "points").is_ok_and(|d| d["first"] == true)) && load(db, conversation).is_ok_and(|d| d["criteria"] == json!([]))
}
/// Points a model suggests; the owner reads them before anything is changed.
pub(super) fn suggested(args: &Value) -> R<Vec<Criterion>> {
    let mut all: Vec<Criterion> = args["points"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|t| !t.trim().is_empty()).take(6).map(|t| Criterion { id: String::new(), text: files::clip(t.trim(), 300), proof: Proof::Owner, path: String::new() }).collect();
    if all.is_empty() { return Err("CRITERIA_REJECTED") }
    // What the model promises is looked at by the owner; its tests are run.
    all.push(Criterion { id: "changed-files".into(), text: "The changed files have passed a test".into(), proof: Proof::Tests, path: String::new() });
    Ok(all)
}
/// The points of a chat as the owner wrote them.
pub(super) fn set(db: &Connection, conversation: &str) -> R<Value> { Ok(load(db, conversation)?["criteria"].take()) }
impl Inner {
    /// What is shown and what is missing, or null if there is nothing to show.
    pub(super) fn verdict(&self, conversation: &str) -> R<Value> {
        let db = self.db()?;
        let mut data = load(&db, conversation)?;
        let edits = store::rows(&db, "SELECT e.state,e.created_ms FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1", &[&conversation])?;
        let last = edits.iter().filter(|e| e["state"] == "applied").filter_map(|e| e["created_ms"].as_i64()).max();
        if data["criteria"] == json!([]) {
            if last.is_none() { return Ok(Value::Null) }
            data["criteria"] = json!([{"id":"tests","text":"","proof":"tests","path":""}]);
        }
        let chat = store::row(&db, "SELECT c.created_ms,p.path,(SELECT MIN(created_ms) FROM runs WHERE conversation_id=c.id) AS began FROM conversations c LEFT JOIN projects p ON p.id=c.project_id WHERE c.id=?1", &[&conversation])?;
        let since = last.or(chat["created_ms"].as_i64()).unwrap_or(0);
        let activities = store::rows(&db, "SELECT a.kind,a.title,a.detail,a.status,a.result,a.error,a.started_ms FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 AND a.kind IN('browser','test') ORDER BY a.id", &[&conversation])?;
        let mut commit = store::rows(&db, "SELECT id,detail FROM approvals WHERE conversation_id=?1 AND kind='commit' AND status='approved' AND created_ms>=?2 ORDER BY created_ms DESC,rowid DESC LIMIT 1", &[&conversation, &since])?.pop();
        let reviewed = match &mut commit { Some(c) => { work::unpack(c, "detail"); let r = &c["detail"]["review"]; Some(gate::open(&db, c["id"].as_str().unwrap_or(""), r["level"].as_str().unwrap_or("critical"), r)?) } None => None };
        drop(db);
        let root = chat["path"].as_str().and_then(|p| files::root(p).ok());
        let mut out = Vec::new();
        for c in data["criteria"].as_array().into_iter().flatten() {
            let Ok(c) = serde_json::from_value::<Criterion>(c.clone()) else { return Err("ASSISTANT_STORE_DAMAGED") };
            let said = &data["confirmed"][&c.id];
            let (mut state, mut why, mut by) = match c.proof {
                Proof::Tests => match proof::of(&activities, &if last.is_some() { edits.clone() } else { vec![json!({"state":"applied","created_ms":0})] }).as_str() { Some("passed") => ("met", "", "tests"), Some("failed") => ("failed", "TESTS_FAILED", ""), Some("older") => ("open", "TESTS_OLD", ""), _ => ("open", "TESTS_MISSING", "") },
                Proof::Report => match root.as_deref().ok_or("CONNECT_A_PROJECT").and_then(|r| delivery::tested(r, &c.path, since)) { Ok((1.., f)) if f.is_empty() => ("met", "", "report"), Ok((_, f)) if !f.is_empty() => ("failed", "TESTS_FAILED", ""), Ok(_) => ("open", "TESTS_MISSING", ""), Err(code) => ("open", code, "") },
                Proof::File => match root.as_deref().ok_or("CONNECT_A_PROJECT").and_then(|r| files::resolve(r, &c.path)) { Ok(p) if p.is_file() && p.metadata().is_ok_and(|m| m.len() > 0) => ("met", "", "file"), Ok(_) => ("open", "CRITERION_NO_FILE", ""), Err(code) => ("open", code, "") },
                Proof::Review => match reviewed { Some(true) => ("met", "", "review"), Some(false) => ("open", "COMMIT_NEEDS_REVIEW", ""), None => ("open", "CRITERION_NO_COMMIT", "") },
                Proof::Owner => ("open", "CRITERION_NOT_CONFIRMED", ""),
            };
            // The owner may vouch for what nobody could test, not against a failure.
            if state == "open" && said["ms"].as_i64().is_some_and(|ms| ms >= since) { (state, why, by) = ("met", "", "owner") }
            out.push(json!({"id":c.id,"text":c.text,"proof":c.proof,"path":c.path,"state":state,"why":why,"by":by,"note":if by == "owner" { said["note"].clone() } else { Value::Null }}));
        }
        let is = |s: &str| out.iter().any(|c| c["state"] == s);
        let state = if is("failed") { "failed" } else if is("open") { "open" } else { "done" };
        Ok(json!({"state":state,"criteria":out,"own":data["set_ms"].is_i64() && data["criteria"][0]["id"] != "tests","set_ms":data["set_ms"],"before":data["set_ms"].as_i64().zip(chat["began"].as_i64()).map(|(s, b)| s <= b),"changed":data["history"].as_array().map_or(0, Vec::len)}))
    }
}
impl Assistant {
    pub(super) fn points_first(&self, project: &str) -> R<Value> { Ok(json!({"on":work::data(&*self.inner.db()?, project, "points")?["first"] == true})) }
    pub(super) fn save_points_first(&self, project: &str, on: bool) -> R<Value> { work::put(&*self.inner.db()?, project, "points", &json!({"first":on}))?; self.points_first(project) }
    /// A chat that knows its points before its first task starts.
    pub(super) fn chat_with(&self, conversation: Option<String>, project: Option<&str>, mode: &str, model: &str, text: &str, all: Vec<Criterion>) -> R<String> {
        (self.inner.fence)()?;
        super::valid_mode(mode)?;
        if model.len() > 64 || text.len() > 200_000 { return Err("MESSAGE_TOO_LARGE") }
        if let Some(c) = &conversation { self.idle(c)? }
        let project = if conversation.is_none() { self.own_workspace(project.map(str::to_owned), mode, text)? } else { None };
        let db = self.inner.db()?;
        let t = db.unchecked_transaction().map_err(store::db_err)?;
        let c = match conversation { Some(c) => c, None => store::new_conversation(&t, project.as_deref(), mode, model)? };
        save(&t, &c, all)?;
        t.commit().map_err(store::db_err)?;
        Ok(c)
    }
    pub(super) fn save_criteria(&self, conversation: &str, all: Vec<Criterion>) -> R<Value> {
        self.idle(conversation)?;
        save(&*self.inner.db()?, conversation, all)?;
        (self.inner.emit)(json!({"type":"changed","conversation_id":conversation}));
        self.inner.verdict(conversation)
    }
    pub(super) fn confirm_criterion(&self, conversation: &str, id: &str, note: &str) -> R<Value> {
        self.idle(conversation)?;
        let now = self.inner.verdict(conversation)?;
        let c = now["criteria"].as_array().into_iter().flatten().find(|c| c["id"] == id).ok_or("NOT_FOUND")?;
        if c["state"] == "failed" { return Err("CRITERION_FAILED") }
        // Vouching for something that should have been tested needs a reason.
        let note = note.trim();
        if note.len() > 1000 || c["proof"] != "owner" && note.is_empty() { return Err("CRITERION_NEEDS_REASON") }
        let db = self.inner.db()?;
        let mut data = load(&db, conversation)?;
        data["confirmed"][id] = json!({"note":super::redact::redact(note),"ms":store::now_ms()});
        store_it(&db, conversation, &data)?;
        drop(db);
        (self.inner.emit)(json!({"type":"changed","conversation_id":conversation}));
        self.inner.verdict(conversation)
    }
}
