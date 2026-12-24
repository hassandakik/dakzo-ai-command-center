//! What uses the disk besides DAKZO's own data: AI models and the folders of
//! tasks. The owner sets a limit and is told when it is passed. DAKZO names
//! what can go; it deletes no model and no unfinished work by itself.
use super::{chat_http, store::{self, R}, Assistant};
use serde_json::{json, Value};
use std::path::Path;

const DAY: i64 = 86_400_000;
const SEEN: &str = "space:seen";
/// Size of a folder without following links.
pub(super) fn size(dir: &Path) -> u64 {
    let (mut total, mut open, mut left) = (0, vec![dir.to_path_buf()], 500_000);
    while let Some(d) = open.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            left -= 1;
            if left == 0 { return total }
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() { open.push(e.path()) } else if kind.is_file() { total += e.metadata().map_or(0, |m| m.len()) }
        }
    }
    total
}
impl Assistant {
    pub(super) fn space(&self) -> R<Value> {
        let installed = self.inner.models();
        let used = store::rows(&*self.inner.db()?, "SELECT model,MAX(created_ms) AS ms FROM runs WHERE model<>'' GROUP BY model", &[])?;
        let models: Vec<Value> = installed.iter().flatten().map(|m| json!({"name":m.name,"size":m.size,"last_ms":used.iter().find(|u| u["model"] == m.name.as_str()).map(|u| u["ms"].clone())})).collect();
        let workspaces = self.all_workspaces()?;
        let own = self.storage()?;
        let own: u64 = ["chats", "attachments", "artifacts", "undo", "saves"].iter().filter_map(|k| own[k].as_u64()).sum();
        let sum = |all: &[Value]| all.iter().filter_map(|x| x["size"].as_u64()).sum::<u64>();
        let limit = store::setting(&*self.inner.db()?, "space_gb").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) << 30;
        let total = own + sum(&models) + sum(&workspaces);
        Ok(json!({"own":own,"models":models,"known":installed.is_ok(),"workspaces":workspaces,"total":total,"limit":limit,"over":limit > 0 && total > limit}))
    }
    /// Looks once a day and tells at most once a week.
    pub(super) fn watch_space(&self, now: i64) -> R<bool> {
        let mut seen: Value = {
            let db = self.inner.db()?;
            if store::setting(&db, "space_gb").is_none_or(|v| v == "0" || v.is_empty()) { return Ok(false) }
            store::setting(&db, SEEN).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({"looked":0,"told":0}))
        };
        if now - seen["looked"].as_i64().unwrap_or(0) < DAY { return Ok(false) }
        let over = self.space()?["over"] == true;
        let tell = over && now - seen["told"].as_i64().unwrap_or(0) >= 7 * DAY;
        seen["looked"] = now.into();
        // After it was solved, the next time is news again.
        if tell { seen["told"] = now.into() } else if !over { seen["told"] = 0.into() }
        let db = self.inner.db()?;
        store::exec(&db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&SEEN, &seen.to_string()])?;
        if tell { store::notify(&db, "warning", "The storage limit is passed", "Nothing was deleted. Settings, Backups, shows what can go.", None)? }
        Ok(tell)
    }
    /// Takes a model off this computer, only when the owner asks for that one.
    pub(super) fn delete_model(&self, name: &str) -> R<Value> {
        (self.inner.fence)()?;
        // Held, so no task can start with it meanwhile.
        let active = self.inner.active.lock().unwrap_or_else(|e| e.into_inner());
        if !active.is_empty() { return Err("TASKS_RUNNING") }
        if super::downloads::busy() || self.inner.bench.lock().unwrap_or_else(|e| e.into_inner()).is_some() { return Err("TASKS_RUNNING") }
        if !self.inner.models()?.iter().any(|m| m.name == name) { return Err("MODEL_UNAVAILABLE") }
        chat_http::remove(self.inner.endpoint, name)?;
        if self.inner.models()?.iter().any(|m| m.name == name) { return Err("MODEL_NOT_REMOVED") }
        drop(active);
        store::exec(&*self.inner.db()?, "DELETE FROM settings WHERE key='default_model' AND value=?1", &[&name])?;
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        Ok(Value::Null)
    }
    /// Closes workspaces whose work is merged, or whose folder is gone. Each is
    /// checked again; one with other work simply stays.
    pub(super) fn close_finished(&self) -> R<Value> {
        (self.inner.fence)()?;
        let mut closed = 0;
        for w in self.all_workspaces()? { if w["finished"] == true && self.close_workspace(w["id"].as_str().unwrap_or("")).is_ok() { closed += 1 } }
        Ok(json!({"closed":closed}))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn g(root: &Path, args: &[&str]) { let o = std::process::Command::new("git").current_dir(root).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).output().unwrap(); assert!(o.status.success(), "{args:?} {}", String::from_utf8_lossy(&o.stderr)); }
    #[test]
    fn only_finished_workspaces_go_and_a_passed_limit_is_told_once_a_week() {
        let b = Bench::new();
        let (root, p) = (b.dir.join("project"), b.project.clone());
        g(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        std::fs::write(root.join(".gitignore"), "*.env\n").unwrap();
        g(&root, &["add", "-A"]); g(&root, &["commit", "-qm", "x"]);
        let make = |t: &str| { let v = b.a.new_workspace(&p, t).unwrap(); b.a.project_root(v["project_id"].as_str().unwrap()).unwrap() };
        let all = ["merged", "dirty", "open", "fresh", "secret", "gone"].map(make);
        for (n, at) in all.iter().enumerate() { if n != 3 { std::fs::write(at.join(format!("{n}.txt")), "x").unwrap(); g(at, &["add", "-A"]); g(at, &["commit", "-qm", "y"]); } }
        for at in [&all[0], &all[1], &all[4]] {
            let branch = std::process::Command::new("git").current_dir(at).args(["branch", "--show-current"]).output().unwrap();
            g(&root, &["merge", "-q", "--no-edit", String::from_utf8_lossy(&branch.stdout).trim()]);
        }
        std::fs::write(all[1].join("a.txt"), "not saved\n").unwrap();
        std::fs::write(all[4].join("my.env"), "KEY").unwrap();
        std::fs::remove_dir_all(&all[5]).unwrap();
        let s = b.a.space().unwrap();
        assert!(s["workspaces"][0]["size"].as_u64().unwrap() > 0 && s["total"].as_u64() > s["own"].as_u64());
        assert_eq!(b.call(json!({"op":"close_finished"})).unwrap()["closed"], 2, "{s:#}");
        assert_eq!(all.each_ref().map(|a| a.exists()), [false, true, true, true, true, false], "changed, unmerged and new work stays, and so do files Git ignores");
        // A large file without content stands in for much data.
        assert_eq!(b.a.watch_space(10 * DAY), Ok(false), "no limit");
        b.call(json!({"op":"save_setting","key":"space_gb","value":"20"})).unwrap();
        assert_eq!(b.a.watch_space(10 * DAY), Ok(false));
        std::fs::File::create(b.dir.join("data/saves/big")).or_else(|_| { std::fs::create_dir_all(b.dir.join("data/saves"))?; std::fs::File::create(b.dir.join("data/saves/big")) }).unwrap().set_len(21 << 30).unwrap();
        assert_eq!([10, 11, 12, 18].map(|d| b.a.watch_space(d * DAY).unwrap()), [false, true, false, true]);
        assert!(b.dir.join("data/saves/big").exists());
    }
    #[test]
    fn links_are_not_followed_when_measuring() {
        let b = Bench::new();
        std::fs::write(b.dir.join("project/x"), [0; 100]).unwrap();
        #[cfg(unix)] std::os::unix::fs::symlink(&b.dir, b.dir.join("project/loop")).unwrap();
        assert_eq!(size(&b.dir.join("project")), 100);
    }
}
