//! Small models often describe in their answer what is still to be changed and
//! never use the tool that suggests a step for it. So when a reading step of a
//! roadmap ends without that, one short question asks for it. What comes back
//! is only ever a suggestion about a file that exists; the owner decides.
use super::{engine::Run, files, goals, store};
use serde_json::json;

/// Shorter answers name no work.
const LEAST: usize = 80;
impl Run {
    pub(super) fn suggest_missing_step(&mut self) {
        let Some((model, ask, files)) = self.may_miss() else { return };
        // Written in the order of the alphabet, so the names lead from one to the next.
        let shape = json!({"change_needed":{"type":"boolean"},"file":{"type":"string","enum":files},"what":{"type":"string"},"why":{"type":"string"}});
        let Ok(max) = self.inner.capabilities(&model).map(|c| c.1) else { return };
        let Ok(v) = self.inner.ask_model(&model, max, "You compare the result of one finished step with the rest of a roadmap.", &ask, &shape, &|| self.stopped()) else { return };
        #[cfg(test)] if std::env::args().any(|a| a.contains("trial_")) { println!("  missing? {v}") }
        let get = |k: &str| v[k].as_str().unwrap_or("").trim().to_owned();
        let (file, change) = (get("file"), get("what"));
        if v["change_needed"] != true || change.len() < 10 || !files.contains(&file) { return }
        let step = goals::Step { id: None, title: format!("Change {file}"), prompt: format!("In {file}: {}", files::clip(&change, 1500)), mode: "execute".into(), file: Some(file), depends: vec![], check: String::new() };
        let Ok(a) = self.begin("plan", "Roadmaps", &format!("Suggesting a further step: {}", step.title), "") else { return };
        let r = self.inner.with_roadmaps(|db| goals::discovered(db, &self.conversation, step, &files::clip(&get("why"), 600)));
        let _ = self.end(a, r.map(|_| "Suggested. The owner decides."));
    }
    /// The question, if this run is a reading step that has not suggested anything itself.
    fn may_miss(&self) -> Option<(String, String, Vec<String>)> {
        if self.text.trim().len() < LEAST { return None }
        let root = self.project().ok()??.root;
        let db = self.inner.db().ok()?;
        if !goals::may_add(&db, &self.conversation) { return None }
        let run = store::row(&db, "SELECT mode,model,(SELECT COUNT(*) FROM activities a WHERE a.run_id=runs.id AND a.title LIKE 'Suggesting a further step%') AS own FROM runs WHERE id=?1", &[&self.id]).ok()?;
        if run["own"] != 0 || !["ask", "review", "plan"].contains(&run["mode"].as_str()?) { return None }
        let (aim, others) = goals::around(&db, &self.conversation).ok()?;
        // Only files the answer names and no other step changes; without one there is nothing to ask.
        let mut named: Vec<String> = self.text.split(|c: char| c.is_whitespace() || "`'\"()[]<>*,;".contains(c)).map(|w| w.trim_end_matches(['.', ':']).trim_start_matches("./").to_owned()).filter(|w| w.contains('.') && files::resolve(&root, w).is_ok_and(|p| p.is_file()) && !others.contains(&format!("[changes files] {w}"))).collect();
        named.sort();
        named.dedup();
        if named.is_empty() { return None }
        Some((run["model"].as_str().filter(|m| !m.is_empty())?.to_owned(), format!("The aim of the roadmap: {aim}\n\nIts other steps:\n{others}\n\nThe result of the finished step:\n{}\n\nDoes this result say that one of these files should be changed: {}? Then \"change_needed\" is true, \"file\" is that file, \"what\" says completely what to change in it, and \"why\" gives the reason. If it only describes how things are, \"change_needed\" is false.", files::clip(&self.text, 5000), named.join(", ")), named))
    }
}
