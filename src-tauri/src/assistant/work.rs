//! Everything a project keeps besides its files: one document per topic in
//! `project_data` and saved things with a state in `records`. One request type
//! and one tool entry lead to the modules behind them.
use super::{engine::{Project, Run}, standards, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Request {
    Standards { project_id: String },
    SaveStandards { project_id: String, rules: Vec<standards::Rule> },
    SuggestStandards { project_id: String },
    Clone { from: String, into: String },
    Profile { project_id: String },
    MakeProfile { project_id: String },
    JudgeRule { project_id: String, id: String, real: Option<bool> },
}

/// The document of one topic, or null.
pub(super) fn data(db: &Connection, project: &str, kind: &str) -> R<Value> {
    let Some(row) = store::rows(db, "SELECT data FROM project_data WHERE project_id=?1 AND kind=?2", &[&project, &kind])?.pop() else { return Ok(Value::Null) };
    // Something unreadable must not look like "nothing decided".
    row["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).ok_or("ASSISTANT_STORE_DAMAGED")
}
pub(super) fn put(db: &Connection, project: &str, kind: &str, data: &Value) -> R<()> {
    store::row(db, "SELECT id FROM projects WHERE id=?1", &[&project])?;
    store::exec(db, "INSERT INTO project_data VALUES(?1,?2,?3,?4) ON CONFLICT(project_id,kind) DO UPDATE SET data=?3,updated_ms=?4", &[&project, &kind, &data.to_string(), &store::now_ms()]).map(|_| ())
}

impl Assistant {
    pub(super) fn work(&self, request: Request) -> R<Value> {
        use Request as Q;
        match request {
            Q::Standards { project_id } => self.standards(&project_id),
            Q::SaveStandards { project_id, rules } => self.save_standards(&project_id, rules),
            Q::Clone { from, into } => self.clone_project(&from, &into),
            Q::Profile { project_id } => self.project_profile(&project_id),
            Q::MakeProfile { project_id } => self.make_profile(&project_id),
            Q::JudgeRule { project_id, id, real } => self.judge_rule(&project_id, &id, real),
            Q::SuggestStandards { project_id } => standards::suggest(&self.project_root(&project_id)?),
        }
    }
}

/// Tools of these modules for a chat task.
pub(super) fn tools(mode: &str, _project: &Project) -> Vec<Value> {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| json!({"type":"function","function":{"name":name,"description":description,"parameters":{"type":"object","properties":properties,"required":required}}});
    let mut all = vec![];
    if mode != "ask" { all.push(tool("check_standards", "Check the project against the owner's coding standards and architecture rules.", json!({}), &[])) }
    all
}
impl Run {
    pub(super) fn work_tool(&mut self, name: &str, _args: &Value, p: &Project, _model: &str) -> Result<String, String> {
        match name {
            "check_standards" => {
                let a = self.begin("review", "DAKZO", "Checking the coding standards", "")?;
                let rules = standards::of(&*self.inner.db()?, &p.id)?;
                self.close(a, standards::check(&p.root, &rules, &|| self.stopped().is_some()).map(|(found, cut)| if rules.is_empty() { "The owner has set no standards.".into() } else if found.is_empty() { "All standards are met.".into() } else { format!("{} violation(s){}:\n{}", found.len(), if cut { ", list cut" } else { "" }, standards::listed(&found)) }))
            }
            _ => Err("Unknown tool.".into()),
        }
    }
}
