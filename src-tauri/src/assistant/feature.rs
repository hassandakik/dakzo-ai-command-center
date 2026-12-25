//! One requirement on one path: requirement, plan, tests, code, documents,
//! review. Each stage is open until its own evidence exists, so the path shows
//! the next step and never skips one. The work itself happens in one chat of
//! the feature with the usual approvals; this module only prepares and judges.
use super::{criteria::{self, Criterion, Proof}, delivery, docs, files, onboard, redact, stacks, standards, store::{self, R}, structure, unused, work, Assistant};
use serde_json::{json, Value};
use std::path::Path;

pub(super) const STAGES: [&str; 6] = ["requirement", "plan", "tests", "code", "documents", "review"];
fn load(db: &rusqlite::Connection, id: &str) -> R<(String, String, String, Value)> {
    let mut r = store::rows(db, "SELECT project_id,conversation_id,name,data FROM records WHERE id=?1 AND kind='feature'", &[&id])?.pop().ok_or("NOT_FOUND")?;
    work::unpack(&mut r, "data");
    let get = |k: &str| r[k].as_str().unwrap_or("").to_owned();
    Ok((get("project_id"), get("conversation_id"), get("name"), r["data"].clone()))
}
fn put(db: &rusqlite::Connection, id: &str, data: &Value) -> R<()> { store::one(db, "UPDATE records SET data=?2,updated_ms=?3 WHERE id=?1", &[&id, &data.to_string(), &store::now_ms()]) }
/// Test cases and documents that carry the number of the requirement.
fn marked(root: &Path, number: &str) -> R<(Vec<String>, Vec<String>)> {
    let (mut tests, mut documents) = (Vec::new(), Vec::new());
    files::each_text(root, &|| false, &mut |path, text| {
        let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
        if ext == "md" { if text.contains(number) { documents.push(path.to_owned()) } }
        else if unused::tested(path) || ext == "rs" { tests.extend(structure::cases(text, ext).into_iter().filter(|c| delivery::proves(c).iter().any(|(id, _)| id == number))) }
    })?;
    Ok((tests, documents))
}
impl Assistant {
    pub(super) fn features(&self, project: &str) -> R<Value> {
        let all = store::rows(&*self.inner.db()?, "SELECT id FROM records WHERE project_id=?1 AND kind='feature' ORDER BY created_ms DESC,rowid DESC LIMIT 20", &[&project])?;
        let list = all.iter().filter_map(|r| r["id"].as_str()).map(|id| self.feature(id)).collect::<R<Vec<_>>>()?;
        Ok(json!({"features":list,"job":super::asking::job(&*self.inner.db()?, project, "feature")?}))
    }
    fn feature(&self, id: &str) -> R<Value> {
        let (project, chat, name, data) = load(&*self.inner.db()?, id)?;
        let root = self.project_root(&project)?;
        let number = data["number"].as_str().unwrap_or("").to_owned();
        let (tests, documents) = marked(&root, &number)?;
        let verdict = if chat.is_empty() { Value::Null } else { self.inner.verdict(&chat)? };
        let point = |id: &str| verdict["criteria"].as_array().into_iter().flatten().find(|c| c["id"] == id).cloned().unwrap_or(Value::Null);
        let (code, review) = (point("code"), point("review"));
        // The report must hold the tests of this requirement, not just any.
        let mut own = Vec::new();
        if code["state"] == "met" { for t in &tests { if delivery::outcome(&root, data["report"].as_str().unwrap_or(""), 0, t)? != Some(true) { own.push(t.clone()) } } }
        let adapters = stacks::all(&*self.inner.db()?)?;
        let old = docs::outdated(&root, &adapters, &|| false)?;
        let stage = |id: &str, met: bool, why: &str| json!({"id":id,"met":met,"why":if met { "" } else { why }});
        let stages = json!([
            stage("requirement", true, ""),
            stage("plan", data["approved_ms"].is_i64(), if data["plan"].is_null() { "FEATURE_NO_PLAN" } else { "FEATURE_PLAN_WAITS" }),
            stage("tests", !tests.is_empty(), "FEATURE_NO_TESTS"),
            stage("code", code["state"] == "met" && own.is_empty() && !tests.is_empty(), if code["state"] == "met" { "FEATURE_OTHER_TESTS" } else { code["why"].as_str().filter(|w| !w.is_empty()).unwrap_or("TESTS_MISSING") }),
            stage("documents", !documents.is_empty() && old.is_none(), if documents.is_empty() { "FEATURE_NO_DOCUMENT" } else { "FEATURE_REFERENCE_OLD" }),
            stage("review", review["state"] == "met", review["why"].as_str().filter(|w| !w.is_empty()).unwrap_or("CRITERION_NO_COMMIT")),
        ]);
        // A later stage does not count before the earlier ones.
        let next = stages.as_array().and_then(|s| s.iter().position(|x| x["met"] == false)).map(|n| STAGES[n]);
        let points: Vec<Value> = verdict["criteria"].as_array().into_iter().flatten().filter(|c| c["proof"] == "owner").cloned().collect();
        Ok(json!({"id":id,"name":name,"number":number,"text":data["text"],"conversation_id":if chat.is_empty() { Value::Null } else { json!(chat) },"plan":data["plan"],"approved_ms":data["approved_ms"],"report":data["report"],"stages":stages,"next":next,"tests":tests,"documents":documents,"failed_first":data["failed_first"],"points":points,"done":next.is_none() && verdict["state"] == "done"}))
    }
    /// Records the requirement and what counts as done before any work starts.
    pub(super) fn start_feature(&self, project: &str, name: &str, text: &str, points: &[String], report: &str) -> R<Value> {
        let (name, text, report) = (name.trim(), text.trim(), report.trim().replace('\\', "/"));
        if name.is_empty() || name.len() > 120 || name.chars().any(char::is_control) || points.is_empty() || points.len() > 8 || report.is_empty() { return Err("FEATURE_INCOMPLETE") }
        if redact::redact(text) != text { return Err("PROPOSAL_HAS_SECRET") }
        files::resolve(&self.project_root(project)?, &report)?;
        let point = |id: &str, text: &str, proof: Proof, path: &str| Criterion { id: id.into(), text: text.into(), proof, path: path.into() };
        let mut all: Vec<Criterion> = points.iter().enumerate().map(|(n, t)| point(&format!("point-{n}"), t, Proof::Owner, "")).collect();
        all.push(point("code", "The tests of this requirement pass", Proof::Report, &report));
        all.push(point("review", "The commit has the reviews its risk asks for", Proof::Review, ""));
        let known = self.delivery(project, delivery::Step::Require { id: None, text: text.into(), rule: false })?;
        let number = known["requirements"].as_array().and_then(|r| r.last()).and_then(|r| r["id"].as_str()).ok_or("DELIVERY_TEXT_REJECTED")?.to_owned();
        let chat = match self.chat_with(None, Some(project), "execute", "", text, all) { Ok(c) => c, Err(code) => { self.delivery(project, delivery::Step::Retire { id: number })?; return Err(code) } };
        let (db, id, now) = (self.inner.db()?, store::id(), store::now_ms());
        store::exec(&db, "UPDATE conversations SET title=?2 WHERE id=?1", &[&chat, &format!("{number} {name}")])?;
        store::exec(&db, "INSERT INTO records VALUES(?1,?2,?3,'feature',?4,'',?5,?6,?6)", &[&id, &project, &chat, &name, &json!({"number":number,"text":text,"report":report,"plan":null}).to_string(), &now])?;
        drop(db);
        self.feature(&id)
    }
    /// A local model drafts the plan from the requirement and what is known about the project.
    pub(super) fn draft_plan(&self, id: &str) -> R<Value> {
        let (project, chat, name, data) = load(&*self.inner.db()?, id)?;
        let root = self.project_root(&project)?;
        let (mut known, points) = { let db = self.inner.db()?; (format!("{}{}", onboard::prompt(&db, &project)?, standards::prompt(&db, &project)?), criteria::prompt(&db, &chat)?) };
        let mut paths = Vec::new();
        files::walk(&root, &|| false, &mut |path, _, _| { paths.push(path.to_owned()); paths.len() < 150 })?;
        known = files::clip(&known, 5000);
        let (id, number) = (id.to_owned(), data["number"].as_str().unwrap_or("").to_owned());
        self.draft_later(&project, "feature", &name, move |me, stop| {
            let (model, max) = me.inner.writer(true)?;
            let list = || json!({"type":"array","items":{"type":"string"}});
            let v = me.inner.ask_model(&model, max, "You plan one feature for an existing project. Be short and concrete. Name only files that fit the project's structure. Say how the plan fits the architecture and its rules.",
                &format!("{number}: {}\n{points}\n{known}\nFiles:\n{}", data["text"].as_str().unwrap_or(""), paths.join("\n")), &json!({"steps":list(),"files":list(),"tests":list(),"architecture":{"type":"string"},"risks":list()}), stop)?;
            let lines = |k: &str| v[k].as_array().into_iter().flatten().filter_map(Value::as_str).map(|l| format!("- {}", l.trim())).collect::<Vec<_>>().join("\n");
            if lines("steps").is_empty() || lines("tests").is_empty() { return Err("ANSWER_UNREADABLE") }
            let plan = format!("Steps:\n{}\n\nFiles:\n{}\n\nTests:\n{}\n\nArchitecture:\n{}\n\nRisks:\n{}", lines("steps"), lines("files"), lines("tests"), v["architecture"].as_str().unwrap_or("").trim(), lines("risks"));
            let db = me.inner.db()?;
            let (_, _, _, mut now) = load(&db, &id)?;
            // The owner may have written and approved a plan meanwhile.
            if now["approved_ms"].is_i64() { return Err("FEATURE_PLAN_APPROVED") }
            now["plan"] = files::clip(&plan, 12_000).into();
            now["model"] = model.into();
            put(&db, &id, &now)?;
            Ok(Value::Null)
        })
    }
    pub(super) fn approve_plan(&self, id: &str, text: &str) -> R<Value> {
        let text = text.trim();
        if text.chars().count() < 20 || text.len() > 12_000 { return Err("FEATURE_INCOMPLETE") }
        let db = self.inner.db()?;
        let (_, _, _, mut d) = load(&db, id)?;
        if let Some(old) = d["approved_ms"].as_i64() { let was = json!({"ms":old,"plan":d["plan"]}); match d["plans"].as_array_mut() { Some(p) => { p.push(was); if p.len() > 10 { p.remove(0); } } None => d["plans"] = json!([was]) } }
        (d["plan"], d["approved_ms"]) = (text.into(), store::now_ms().into());
        put(&db, id, &d)?;
        drop(db);
        self.feature(id)
    }
    /// The new tests should fail before the code exists; that is worth knowing.
    pub(super) fn tests_failed_first(&self, id: &str) -> R<Value> {
        let (project, chat, _, mut d) = load(&*self.inner.db()?, id)?;
        let root = self.project_root(&project)?;
        let (tests, _) = marked(&root, d["number"].as_str().unwrap_or(""))?;
        let since = store::row(&*self.inner.db()?, "SELECT COALESCE(MAX(e.created_ms),0) AS ms FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1", &[&chat])?["ms"].as_i64().unwrap_or(0);
        let mut seen = Vec::new();
        for t in &tests { if delivery::outcome(&root, d["report"].as_str().unwrap_or(""), since, t)? == Some(false) { seen.push(t.clone()) } }
        if tests.is_empty() || seen.len() < tests.len() { return Err("FEATURE_NOT_FAILING") }
        d["failed_first"] = json!({"tests":seen,"ms":store::now_ms()});
        put(&*self.inner.db()?, id, &d)?;
        self.feature(id)
    }
    /// Forgets the path; the chat, the files and the requirement stay.
    pub(super) fn close_feature(&self, id: &str) -> R<Value> { store::one(&*self.inner.db()?, "DELETE FROM records WHERE id=?1 AND kind='feature'", &[&id]).map(|()| Value::Null) }
}
