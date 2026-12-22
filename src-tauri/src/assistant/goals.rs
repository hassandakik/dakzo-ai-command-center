//! Roadmaps: ordered steps with dependencies. Each step is an ordinary chat
//! task, so its approvals, activity and emergency stop work exactly the same.
use super::{store::{self, R}, Assistant};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(crate) struct Step { pub title: String, pub prompt: String, pub mode: String, pub depends: Vec<i64> }

fn text(v: &Value, key: &str) -> String { v[key].as_str().unwrap_or("").to_owned() }

/// Saves a roadmap that has not started. A step may only depend on earlier
/// steps, so a roadmap can never wait on itself.
pub(crate) fn save(db: &Connection, id: Option<String>, project: Option<&str>, title: &str, objective: &str, steps: &[Step]) -> R<String> {
    let (title, objective) = (title.trim(), objective.trim());
    if title.is_empty() || title.len() > 200 || objective.len() > 8000 || steps.is_empty() || steps.len() > 30 { return Err("ROADMAP_REJECTED") }
    for (n, s) in steps.iter().enumerate() {
        if s.title.trim().is_empty() || s.title.len() > 200 || s.prompt.trim().is_empty() || s.prompt.len() > 20_000 || !["ask", "plan", "execute", "review"].contains(&s.mode.as_str()) { return Err("ROADMAP_REJECTED") }
        if s.depends.iter().any(|d| *d < 1 || *d > n as i64) { return Err("ROADMAP_ORDER_REJECTED") }
        if s.mode == "execute" && project.is_none() { return Err("ROADMAP_NEEDS_PROJECT") }
    }
    let t = db.unchecked_transaction().map_err(store::db_err)?;
    let now = store::now_ms();
    let id = match id {
        Some(id) => {
            store::one(&t, "UPDATE goals SET project_id=?2,title=?3,objective=?4,updated_ms=?5 WHERE id=?1 AND status='draft'", &[&id, &project, &title, &objective, &now]).map_err(|_| "ROADMAP_ALREADY_STARTED")?;
            store::exec(&t, "DELETE FROM goal_steps WHERE goal_id=?1", &[&id])?;
            id
        }
        None => {
            let id = store::id();
            store::exec(&t, "INSERT INTO goals(id,project_id,title,objective,status,created_ms,updated_ms) VALUES(?1,?2,?3,?4,'draft',?5,?5)", &[&id, &project, &title, &objective, &now])?;
            id
        }
    };
    for (n, s) in steps.iter().enumerate() {
        store::exec(&t, "INSERT INTO goal_steps(id,goal_id,position,title,prompt,mode,depends) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            &[&store::id(), &id, &(n as i64 + 1), &s.title.trim(), &s.prompt.trim(), &s.mode, &json!(s.depends).to_string()])?;
    }
    t.commit().map_err(store::db_err)?;
    Ok(id)
}
pub(crate) fn list(db: &Connection) -> R<Value> {
    let mut all = store::rows(db, "SELECT g.*,p.name AS project FROM goals g LEFT JOIN projects p ON p.id=g.project_id ORDER BY g.updated_ms DESC LIMIT 200", &[])?;
    for g in &mut all { g["steps"] = steps(db, &text(g, "id"))?.into() }
    Ok(all.into())
}
fn steps(db: &Connection, goal: &str) -> R<Vec<Value>> {
    let mut all = store::rows(db, "SELECT s.*,r.status AS run_status FROM goal_steps s LEFT JOIN runs r ON r.id=s.run_id WHERE s.goal_id=?1 ORDER BY s.position", &[&goal])?;
    for s in &mut all { s["depends"] = s["depends"].as_str().and_then(|d| serde_json::from_str(d).ok()).unwrap_or(json!([])) }
    Ok(all)
}
pub(crate) fn set_status(db: &Connection, id: &str, action: &str) -> R<()> {
    let (to, from) = match action { "start" => ("running", "'draft','paused','blocked'"), "pause" => ("paused", "'running'"), _ => return Err("ROADMAP_REJECTED") };
    store::one(db, &format!("UPDATE goals SET status=?2,updated_ms=?3 WHERE id=?1 AND status IN({from})"), &[&id, &to, &store::now_ms()])
}
/// Runs a failed step again. Its earlier chat and activity are kept.
pub(crate) fn retry(db: &Connection, step: &str) -> R<()> {
    store::one(db, "UPDATE goal_steps SET status='pending',run_id=NULL,conversation_id=NULL,error=NULL WHERE id=?1 AND status='failed'", &[&step])?;
    store::exec(db, "UPDATE goals SET status='running',updated_ms=?2 WHERE id=(SELECT goal_id FROM goal_steps WHERE id=?1)", &[&step, &store::now_ms()]).map(|_| ())
}

impl Assistant {
    /// Records finished steps and starts those whose dependencies are done.
    pub(super) fn advance_goals(&self, may_start: bool) -> R<usize> {
        let inner = &self.inner;
        let _one = inner.advancing.lock().unwrap_or_else(|e| e.into_inner());
        let changed = |c: &str| (inner.emit)(json!({"type":"changed","conversation_id":c}));
        let goals = store::rows(&*inner.db()?, "SELECT * FROM goals WHERE status IN('running','paused') ORDER BY created_ms", &[])?;
        let mut started = 0;
        for g in goals {
            let goal = text(&g, "id");
            let mut all = steps(&*inner.db()?, &goal)?;
            for s in all.iter_mut().filter(|s| s["status"] == "running") {
                let (status, error) = match s["run_status"].as_str() {
                    Some("completed") => ("done", None),
                    Some("failed" | "cancelled" | "interrupted") => ("failed", store::row(&*inner.db()?, "SELECT error FROM runs WHERE id=?1", &[&text(s, "run_id")])?["error"].as_str().map(str::to_owned)),
                    None if !s["run_id"].is_null() => ("failed", Some("CHAT_DELETED".into())),
                    _ => continue,
                };
                store::exec(&*inner.db()?, "UPDATE goal_steps SET status=?2,error=?3 WHERE id=?1", &[&text(s, "id"), &status, &error])?;
                s["status"] = status.into();
                changed(&text(s, "conversation_id"));
            }
            if g["status"] != "running" { continue }
            let done: Vec<i64> = all.iter().filter(|s| s["status"] == "done").filter_map(|s| s["position"].as_i64()).collect();
            let ready: Vec<Value> = all.iter().filter(|s| s["status"] == "pending" && s["depends"].as_array().is_some_and(|d| d.iter().all(|d| d.as_i64().is_some_and(|d| done.contains(&d))))).cloned().collect();
            let running = all.iter().any(|s| s["status"] == "running");
            if ready.is_empty() && !running {
                let finished = done.len() == all.len();
                let db = inner.db()?;
                store::exec(&db, "UPDATE goals SET status=?2,updated_ms=?3 WHERE id=?1", &[&goal, &if finished { "done" } else { "blocked" }, &store::now_ms()])?;
                store::notify(&db, if finished { "info" } else { "warning" }, if finished { "Roadmap finished" } else { "Roadmap needs you" }, &text(&g, "title"), None)?;
                drop(db);
                changed("");
                continue;
            }
            if !may_start { continue }
            for s in ready {
                // Two steps never change the same project at the same time.
                if s["mode"] == "execute" && inner.db()?.query_row("SELECT EXISTS(SELECT 1 FROM runs r JOIN conversations c ON c.id=r.conversation_id WHERE c.project_id=?1 AND r.mode IN('execute','auto') AND r.ended_ms IS NULL)", [g["project_id"].as_str()], |r| r.get::<_, bool>(0)).map_err(store::db_err)? { continue }
                if inner.active.lock().unwrap_or_else(|e| e.into_inner()).len() >= 4 { break }
                let id = text(&s, "id");
                let mut prompt = format!("Roadmap: {}\n{}\n\nStep {} of {}: {}\n\n{}", text(&g, "title"), text(&g, "objective"), s["position"], all.len(), text(&s, "title"), text(&s, "prompt"));
                let conversation = {
                    let db = inner.db()?;
                    for d in s["depends"].as_array().into_iter().flatten() {
                        let from = store::row(&db, "SELECT s.title,m.content FROM goal_steps s JOIN runs r ON r.id=s.run_id JOIN messages m ON m.id=r.message_id WHERE s.goal_id=?1 AND s.position=?2", &[&goal, &d.as_i64()])?;
                        prompt.push_str(&format!("\n\nResult of step {d} ({}):\n{}", text(&from, "title"), super::files::clip(&text(&from, "content"), 6000)));
                    }
                    let c = store::new_conversation(&db, g["project_id"].as_str(), &text(&s, "mode"), "")?;
                    store::exec(&db, "UPDATE conversations SET title=?2,title_auto=0 WHERE id=?1", &[&c, &format!("{}. {}", s["position"], text(&s, "title"))])?;
                    // Marked first: a crash can lose a start but never repeat one.
                    store::exec(&db, "UPDATE goal_steps SET status='running',conversation_id=?2,run_id=NULL,error=NULL WHERE id=?1", &[&id, &c])?;
                    c
                };
                match self.send(Some(conversation), None, &prompt, &text(&s, "mode"), "", &[], None) {
                    Ok(v) => { store::exec(&*inner.db()?, "UPDATE goal_steps SET run_id=?2 WHERE id=?1", &[&id, &v["run_id"].as_str()])?; started += 1 }
                    Err(code) => { store::exec(&*inner.db()?, "UPDATE goal_steps SET status='failed',error=?2 WHERE id=?1", &[&id, &code])?; }
                }
            }
        }
        Ok(started)
    }
}
