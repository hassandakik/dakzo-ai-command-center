//! One chat changes a folder at a time. A task that wants to change files
//! another task is still working on waits, shows for whom, and is told what
//! changed meanwhile. The owner can let it go on at once.
use super::{engine::{Project, Run}, store::{self, R}, Inner};
use serde_json::Value;
use std::{path::{Path, PathBuf}, sync::atomic::Ordering, time::Duration};

pub(super) struct Turn { run: String, conversation: String, root: PathBuf }
/// Tools that change the folder or its history.
pub(super) fn changes(tool: &str) -> bool { ["edit_file", "create_file", "resolve_conflict", "commit_changes", "run_isolated_change"].contains(&tool) }
fn same(a: &Path, b: &Path) -> bool { a.starts_with(b) || b.starts_with(a) }

impl Inner {
    pub(super) fn end_turn(&self, run: &str) { self.turns.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| t.run != run) }
    /// Takes the folder, or names the chat that has it.
    fn take_turn(&self, run: &str, conversation: &str, root: &Path) -> Option<String> {
        let mut all = self.turns.lock().unwrap_or_else(|e| e.into_inner());
        if all.iter().any(|t| t.run == run) { return None }
        if let Some(t) = all.iter().find(|t| t.conversation != conversation && same(&t.root, root)) { return Some(t.conversation.clone()) }
        all.push(Turn { run: run.into(), conversation: conversation.into(), root: root.into() });
        None
    }
}
impl Run {
    /// Files another chat changed while this one waited, if it had to wait.
    pub(super) fn wait_for_turn(&mut self, p: &Project) -> R<Vec<String>> {
        let Some(other) = self.inner.take_turn(&self.id, &self.conversation, &p.root) else { return Ok(Vec::new()) };
        let title: String = self.inner.db()?.query_row("SELECT title FROM conversations WHERE id=?1", [&other], |r| r.get(0)).unwrap_or_default();
        let id = self.begin("queue", "DAKZO", "Waiting until another chat is done with this folder", &title)?;
        let since = store::now_ms();
        self.control.share.store(false, Ordering::Release);
        self.release();
        self.status("paused")?;
        let mut asked = false;
        while !asked && self.inner.take_turn(&self.id, &self.conversation, &p.root).is_some() {
            if let Err(code) = self.guard() { self.end(id, Err(code))?; return Err(code) }
            asked = self.control.share.load(Ordering::Acquire);
            std::thread::sleep(Duration::from_millis(100));
        }
        self.end(id, Ok(if asked { "Going on beside the other chat, as you asked" } else { "The folder is free" }))?;
        self.acquire()?;
        let all = store::rows(&*self.inner.db()?, "SELECT DISTINCT e.path FROM edits e JOIN runs r ON r.id=e.run_id JOIN projects p ON p.id=e.project_id WHERE r.conversation_id<>?1 AND e.created_ms>=?2 AND e.state IN('applied','undone') AND p.id=?3 ORDER BY e.path LIMIT 50", &[&self.conversation, &since, &p.id])?;
        Ok(all.iter().filter_map(|e: &Value| e["path"].as_str().map(str::to_owned)).collect())
    }
}
