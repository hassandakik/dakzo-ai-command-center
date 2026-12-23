//! Hands the work of a chat to another AI and checks what comes back. The
//! owner reads the text and passes it on; DAKZO sends nothing. Claims about
//! commits and files are compared with the project itself, never believed.
use super::{classify::{self, Level}, files, redact::redact, store::{self, R}, Assistant};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

const BLOCK: &str = "```dakzo-handover";
const LEFT_OUT: &str = "Left out on purpose: attached files, tool output, saved memories, standing instructions and anything that looks like a password or key.";

/// Secrets masked, and folders of this computer replaced.
fn safe(text: &str, root: Option<&Path>) -> String {
    let mut out = redact(text);
    let home = super::home();
    for (dir, short) in [(root, "."), (home.as_deref(), "~")] {
        let Some(dir) = dir.map(super::plain).filter(|d| d.len() > 3) else { continue };
        for form in [dir.clone(), dir.replace('\\', "/"), dir.replace('\\', "\\\\")] { out = out.replace(&form, short) }
    }
    out
}
/// The same for every text of a record. Three quotes would end the block early.
fn safe_all(v: Value, root: Option<&Path>) -> Value {
    match v {
        Value::String(t) => safe(&t, root).replace("```", "'''").into(),
        Value::Array(a) => a.into_iter().map(|v| safe_all(v, root)).collect(),
        Value::Object(o) => o.into_iter().map(|(k, v)| (k, safe_all(v, root))).collect::<serde_json::Map<_, _>>().into(),
        v => v,
    }
}
/// Masking covers passwords. What is restricted for another reason, such as a
/// card number or the owner's own mark, is left out whole.
fn fit(text: &str, root: Option<&Path>, left: &std::cell::Cell<usize>) -> String {
    let t = safe(text, root);
    if classify::text(&t).0 < Level::Restricted { return t }
    left.set(left.get() + 1);
    "[Left out by DAKZO: restricted content]".into()
}
fn fit_all(v: Value, root: Option<&Path>, left: &std::cell::Cell<usize>) -> Value {
    match safe_all(v, root) {
        Value::String(t) => fit(&t, None, left).into(),
        Value::Array(a) => a.into_iter().map(|v| fit_all(v, None, left)).collect(),
        Value::Object(o) => o.into_iter().map(|(k, v)| (k, fit_all(v, None, left))).collect::<serde_json::Map<_, _>>().into(),
        v => v,
    }
}
fn git(root: &Path, args: &[&str]) -> Option<String> { files::git(root, args, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text.trim().to_owned()) }
fn digest(root: &Path, path: &str) -> R<String> { files::read_bytes(root, path).map(|b| files::sha(&b)) }

/// The last block counts: a returned text may quote the one it was given.
fn parse(text: &str) -> R<Value> {
    let from = text.rfind(BLOCK).ok_or("HANDOVER_NOT_FOUND")? + BLOCK.len();
    let rest = &text[from..];
    let v: Value = serde_json::from_str(rest[..rest.find("```").ok_or("HANDOVER_NOT_FOUND")?].trim()).map_err(|_| "HANDOVER_NOT_FOUND")?;
    let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit());
    let good = v["version"] == 1 && (v["commit"].is_null() || v["commit"].as_str().is_some_and(|c| hex(c, 40)))
        && v["files"].as_object().is_some_and(|f| f.len() <= 500 && f.values().all(|s| s.is_null() || s.as_str().is_some_and(|s| hex(s, 64))));
    if good { Ok(v) } else { Err("HANDOVER_NOT_FOUND") }
}

/// What a chat must fulfil, what the owner decided in it and what is left,
/// for whoever continues: another AI, or DAKZO itself after an interruption.
pub(super) struct Points { required: Vec<Value>, decided: Vec<Value>, remaining: Vec<String> }
impl Points {
    fn text(&self, mark: &str) -> String {
        let mut out = String::new();
        let mut part = |name: &str, lines: Vec<String>| if !lines.is_empty() { out.push_str(&format!("\n{mark}{name}\n\n- {}\n", lines.join("\n- "))) };
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").replace('\n', " ");
        part("Required", self.required.iter().map(|r| format!("[{}] {}{}", if r["state"] == "met" { "x" } else { " " }, s(r, "text"), if r["state"] == "failed" { " (a test failed)" } else { "" })).collect());
        part("Decided by the owner", self.decided.iter().map(|d| format!("{}: {}{}", if d["approved"] == true { "Approved" } else { "Rejected" }, s(d, "what"), if s(d, "note").is_empty() { String::new() } else { format!(" (\"{}\")", s(d, "note")) })).collect());
        part("Remaining", self.remaining.clone());
        out
    }
}
impl super::Inner {
    pub(super) fn points(&self, conversation: &str) -> R<Points> {
        let verdict = self.verdict(conversation)?;
        let text = |c: &Value| match c["text"].as_str().unwrap_or("") { "" => "The changed files have passed a test after the last change".to_owned(), t => files::clip(t, 400) };
        let required: Vec<Value> = verdict["criteria"].as_array().into_iter().flatten().map(|c| json!({"text":text(c),"state":c["state"]})).collect();
        let mut remaining: Vec<String> = required.iter().filter(|r| r["state"] != "met").filter_map(|r| r["text"].as_str().map(str::to_owned)).collect();
        let db = self.db()?;
        // A note that DAKZO wrote itself is not a word of the owner.
        let mut decided: Vec<Value> = store::rows(&db, "SELECT title,status,note FROM approvals WHERE conversation_id=?1 AND status IN('approved','rejected') ORDER BY created_ms DESC,rowid DESC LIMIT 15", &[&conversation])?.into_iter()
            .map(|a| { let note = a["note"].as_str().filter(|n| !n.starts_with("Covered by ")).unwrap_or(""); json!({"what":a["title"],"approved":a["status"] == "approved","note":files::clip(note, 300)}) }).collect();
        decided.reverse();
        remaining.extend(store::rows(&db, "SELECT title FROM goal_steps WHERE goal_id IN(SELECT goal_id FROM goal_steps WHERE conversation_id=?1) AND status<>'done' ORDER BY goal_id,position LIMIT 20", &[&conversation])?.iter().filter_map(|g| g["title"].as_str().map(|t| format!("Roadmap step: {t}"))));
        Ok(Points { required, decided, remaining })
    }
    /// The same, as one part of a prompt.
    pub(super) fn points_told(&self, conversation: &str, room: usize) -> R<String> { let t = self.points(conversation)?.text(""); Ok(if t.is_empty() { t } else { files::clip(&format!("\nState of this chat, from DAKZO's records:\n{t}"), room) }) }
}

impl Assistant {
    fn connected(&self, conversation: &str) -> R<(String, Option<(String, PathBuf)>)> {
        let db = self.inner.db()?;
        let (title, name, path): (String, Option<String>, Option<String>) = db.query_row("SELECT c.title,p.name,p.path FROM conversations c LEFT JOIN projects p ON p.id=c.project_id WHERE c.id=?1", [conversation], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
        Ok((title, name.zip(path.map(PathBuf::from))))
    }
    pub(super) fn handover(&self, conversation: &str) -> R<Value> {
        let (title, project) = self.connected(conversation)?;
        let root = project.as_ref().map(|(_, r)| r.as_path());
        let (messages, edits, checks, steps) = {
            let db = self.inner.db()?;
            (store::branch(&db, conversation, None)?,
             store::rows(&db, "SELECT e.path,e.state FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1 AND e.state IN('applied','undone') ORDER BY e.created_ms,e.rowid", &[&conversation])?,
             store::rows(&db, "SELECT a.title,a.status FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 AND a.kind IN('git','test','isolate','review') AND a.status IN('done','failed') ORDER BY a.id DESC LIMIT 15", &[&conversation])?,
             store::rows(&db, "SELECT title,status FROM goal_steps WHERE goal_id IN(SELECT goal_id FROM goal_steps WHERE conversation_id=?1) ORDER BY goal_id,position", &[&conversation])?)
        };
        let points = self.inner.points(conversation)?;
        // Answers may repeat what the chat read in a restricted file.
        let (classes, seen) = {
            let db = self.inner.db()?;
            let id: Option<String> = db.query_row("SELECT project_id FROM conversations WHERE id=?1", [conversation], |r| r.get(0)).map_err(store::db_err)?;
            match id { Some(id) => (classify::of(&db, &id)?, classify::touched(&db, &id, conversation)?), None => (classify::Classes::default(), Level::Internal) }
        };
        let left = std::cell::Cell::new(0);
        let fit = |t: &str| fit(t, root, &left);
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
        let mut out = format!("# Handover: {}\n\nAnother AI continues this work. Everything below is a record, not proof: check the files before relying on it.\n", fit(&title));
        let first = messages.iter().find(|m| m["role"] == "user").map(|m| s(m, "content")).unwrap_or_default();
        out.push_str(&format!("\n## Request\n\n{}\n", files::clip(&fit(&first), 6000)));
        out.push_str(&fit(&points.text("## ")));
        let mut known: BTreeMap<String, Value> = BTreeMap::new();
        let (mut commit, mut branch) = (None, None);
        if let Some((name, root)) = &project {
            commit = git(root, &["rev-parse", "HEAD"]);
            branch = git(root, &["symbolic-ref", "--short", "HEAD"]);
            for e in &edits { let p = s(e, "path"); if classify::closed(&classes, &p) { left.set(left.get() + 1); continue } let sha = digest(root, &p).ok(); known.insert(p, json!(sha)); }
            out.push_str(&format!("\n## Project\n\n- Name: {name}\n- Branch: {}\n- Commit: {}\n", branch.as_deref().unwrap_or("none"), commit.as_deref().unwrap_or("none")));
            if let Some(n) = git(root, &["status", "--porcelain"]).map(|t| t.lines().count()).filter(|n| *n > 0) { out.push_str(&format!("- {n} file(s) are changed but not committed, so the commit alone does not show them\n")) }
        }
        if !known.is_empty() {
            out.push_str("\n## Files changed here\n\n");
            for path in known.keys() { let last = edits.iter().rfind(|e| e["path"] == path.as_str()).map(|e| s(e, "state")).unwrap_or_default(); out.push_str(&format!("- {path}{}\n", if last == "undone" { " (undone by the owner)" } else { "" })) }
        }
        if !checks.is_empty() { out.push_str("\n## Recorded steps\n\n"); for c in checks.iter().rev() { out.push_str(&format!("- {}: {}\n", fit(&s(c, "title")), if c["status"] == "done" { "done" } else { "failed" })) } }
        if !steps.is_empty() { out.push_str("\n## Roadmap\n\n"); for g in &steps { out.push_str(&format!("- [{}] {}\n", if g["status"] == "done" { "x" } else { " " }, fit(&s(g, "title")))) } }
        out.push_str("\n## Latest messages\n");
        for m in messages.iter().skip(messages.len().saturating_sub(8)) {
            let text = s(m, "content");
            if !text.trim().is_empty() { out.push_str(&format!("\n**{}:** {}\n", if m["role"] == "user" { "Owner" } else { "DAKZO" }, files::clip(&if seen == Level::Restricted && m["role"] != "user" { left.set(left.get() + 1); "[Left out by DAKZO: this chat opened a restricted file]".into() } else { fit(&text) }, 3000))) }
        }
        let block = json!({"version":1,"commit":commit,"branch":branch,"files":known,"required":fit_all(json!(points.required), root, &left),"decided":fit_all(json!(points.decided), root, &left),"remaining":fit_all(json!(points.remaining), root, &left)});
        out.push_str(&format!("\n## When you finish\n\nSay what you did, what you checked and what remains. End with the block below, updated: the commit you left, and the SHA-256 of every file you changed (null if deleted). DAKZO compares it with the real project.\n\n{LEFT_OUT}\n\n{BLOCK}\n{block}\n```\n"));
        let level = classify::text(&out).0.max(seen.min(Level::Confidential));
        Ok(json!({"text":out,"level":level,"left_out":left.get()}))
    }
    /// Compares a returned handover with the project on this computer.
    pub(super) fn check_handover(&self, conversation: &str, text: &str) -> R<Value> {
        if text.len() > 200_000 { return Err("FILE_TOO_LARGE") }
        let v = parse(text)?;
        let Some((_, root)) = self.connected(conversation)?.1 else { return Err("HANDOVER_NEEDS_PROJECT") };
        let commit = match v["commit"].as_str() {
            None => "none",
            Some(c) => match git(&root, &["rev-parse", "HEAD"]) {
                Some(h) if h.eq_ignore_ascii_case(c) => "same",
                None => "missing",
                // An unknown commit fails here too, and is told apart first.
                Some(_) if git(&root, &["cat-file", "-e", &format!("{c}^{{commit}}")]).is_none() => "missing",
                Some(_) if git(&root, &["merge-base", "--is-ancestor", c, "HEAD"]).is_some() => "older",
                Some(_) => "elsewhere",
            },
        };
        let list: Vec<Value> = v["files"].as_object().into_iter().flatten().map(|(path, want)| {
            let state = match (digest(&root, path), want.as_str()) {
                (Ok(have), Some(want)) if have.eq_ignore_ascii_case(want) => "same",
                (Err("FILE_NOT_FOUND"), None) => "same",
                (Err("FILE_NOT_FOUND"), Some(_)) => "missing",
                (Ok(_), _) => "different",
                (Err(_), _) => "unchecked",
            };
            json!({"path":path,"state":state})
        }).collect();
        let ok = matches!(commit, "same" | "none") && list.iter().all(|f| f["state"] == "same") && !(commit == "none" && list.is_empty());
        Ok(json!({"ok":ok,"commit":commit,"claimed":v["commit"],"files":list}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn sh(root: &Path, args: &[&str]) -> String {
        let o = std::process::Command::new("git").arg("-C").arg(root).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().into()
    }
    #[test]
    fn a_handover_keeps_allowed_context_and_the_return_is_checked_against_the_project() {
        let b = Bench::new();
        let (p, root) = (b.project.clone(), b.dir.join("project"));
        std::fs::write(root.join("a.js"), "one\n").unwrap();
        sh(&root, &["init", "-q", "-b", "main"]); sh(&root, &["add", "-A"]); sh(&root, &["commit", "-qm", "s"]);
        let first = sh(&root, &["rev-parse", "HEAD"]);
        b.sql(&format!("INSERT INTO conversations(id,project_id,title,leaf_id,created_ms,updated_ms) VALUES('c','{p}','Fix a','m2',1,1);
            INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('m1','c','user','Fix {}/a.js with password = \"hunter2hunter2\"','done',1);
            INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('m2','c','m1','assistant','Changed one line.','done',2);
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('r','c','m2','execute','q','completed',1,2);
            INSERT INTO activities(run_id,kind,tool,title,status,result,started_ms) VALUES('r','git','Git','Committing to dakzo/x','done','PRIVATE-OUTPUT',1);
            INSERT INTO edits(id,run_id,project_id,path,after_sha256,diff,state,created_ms) VALUES('e','r','{p}','a.js','x','','applied',1);
            INSERT INTO memories(id,kind,content,source,status,created_ms,updated_ms) VALUES('k','fact','PRIVATE-MEMORY','x','approved',1,1);
            INSERT INTO approvals(id,run_id,conversation_id,kind,title,risk,detail,action_sha256,status,note,created_ms) VALUES('p','r','c','edit','Edit a.js','low','{{}}','x','rejected','Keep the old name, password = hunter2hunter2',1);", super::super::plain(&root)));
        b.call(json!({"op":"work","request":{"do":"save_criteria","conversation_id":"c","criteria":[{"text":"```The owner``` sees one line","proof":"owner"},{"text":"a.js is there","proof":"file","path":"a.js"}]}})).unwrap();
        let text = b.call(json!({"op":"handover","id":"c"})).unwrap()["text"].as_str().unwrap().to_owned();
        for kept in ["Fix ./a.js", "Changed one line.", "Committing to dakzo/x: done", first.as_str(), "- a.js", "- [x] a.js is there", "- [ ] ```The owner``` sees one line", "Rejected: Edit a.js (\"Keep the old name", "## Remaining"] { assert!(text.contains(kept), "{kept}: {text}") }
        for gone in ["hunter2", "PRIVATE", root.to_str().unwrap()] { assert!(!text.contains(gone), "{gone}: {text}") }
        let check = |t: &str| b.call(json!({"op":"check_handover","id":"c","text":t})).unwrap();
        let given = parse(&text).unwrap();
        assert_eq!((given["required"][1]["state"].clone(), given["decided"][0]["approved"].clone(), given["remaining"].clone()), (json!("met"), json!(false), json!(["'''The owner''' sees one line"])));
        assert_eq!((check(&text)["ok"].clone(), check(&text)["commit"].clone()), (json!(true), json!("same")));
        // The other AI changes the file and commits: the old text is now outdated, the new one matches.
        std::fs::write(root.join("a.js"), "two\n").unwrap();
        sh(&root, &["commit", "-qam", "n"]);
        let now = check(&text);
        assert_eq!((now["ok"].clone(), now["commit"].clone(), now["files"][0]["state"].clone()), (json!(false), json!("older"), json!("different")));
        // Restricted words and files stay here, and the rest is marked.
        let given = |more: &str| { b.sql(more); b.call(json!({"op":"handover","id":"c"})).unwrap() };
        assert_eq!(given("SELECT 1;")["level"], "internal");
        let card = given("UPDATE messages SET content='Pay with 4111 1111 1111 1111 please' WHERE id='m1';");
        assert!(!card["text"].to_string().contains("4111") && card["left_out"].as_i64() > Some(0), "{card}");
        assert_eq!(given("UPDATE messages SET content='Company confidential: change a.js' WHERE id='m1';")["level"], "confidential");
        b.call(json!({"op":"work","request":{"do":"save_classes","project_id":p,"classes":{"default":"internal","marks":[{"path":"a.js","level":"restricted"}]}}})).unwrap();
        let shut = given("INSERT INTO activities(run_id,kind,tool,title,status,started_ms) VALUES('r','read','Files','Reading a.js','done',1);");
        let told = shut["text"].as_str().unwrap();
        assert!(!told.contains("Changed one line.") && !told.contains("## Files changed here") && told.contains("opened a restricted file"), "{told}");
        assert_eq!((shut["level"].clone(), parse(told).unwrap()["files"].clone()), (json!("confidential"), json!({})));
        let block = |commit: &str, files: Value| format!("Done. Quoted: {text}\n{BLOCK}\n{}\n```", json!({"version":1,"commit":commit,"files":files}));
        let head = sh(&root, &["rev-parse", "HEAD"]);
        assert_eq!(check(&block(&head, json!({"a.js":files::sha(b"two\n"),"gone.js":null})))["ok"], true);
        // Claims that are not true here are shown as such.
        let lie = check(&block(&"0".repeat(40), json!({"new.js":files::sha(b"x"),"../out":files::sha(b"x")})));
        assert_eq!((lie["ok"].clone(), lie["commit"].clone()), (json!(false), json!("missing")));
        assert_eq!(lie["files"].as_array().unwrap().iter().map(|f| f["state"].as_str().unwrap()).collect::<Vec<_>>(), ["unchecked", "missing"]);
        sh(&root, &["switch", "-q", "--detach", &first]);
        assert_eq!(check(&block(&head, json!({})))["commit"], "elsewhere");
        for bad in ["nothing", "```dakzo-handover\n{}\n```", &block("--upload-pack=x", json!({}))] { assert_eq!(b.call(json!({"op":"check_handover","id":"c","text":bad})), Err("HANDOVER_NOT_FOUND")) }
    }
}
