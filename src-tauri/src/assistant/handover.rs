//! Hands the work of a chat to another AI and checks what comes back. The
//! owner reads the text and passes it on; DAKZO sends nothing. Claims about
//! commits and files are compared with the project itself, never believed.
use super::{classify::{self, Level}, files, privacy, redact::redact, store::{self, R}, Assistant};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

const BLOCK: &str = "```dakzo-handover";
const LEFT_OUT: &str = "Left out on purpose: attached files, tool output, saved memories, standing instructions and anything that looks like a password or key. Names, addresses and similar were replaced by marks like [name] where DAKZO recognised them.";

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
fn git(root: &Path, args: &[&str]) -> Option<String> { files::git(root, args, false, &|| false).ok().filter(|o| o.ok).map(|o| o.text.trim().to_owned()) }
fn digest(root: &Path, path: &str) -> R<String> { files::read_bytes(root, path).map(|b| files::sha(&b)) }

/// What may go along. Restricted text never does; confidential text only if
/// the owner says so after seeing what it is. What stays is counted, not shown.
pub(super) struct Gate { with_confidential: bool, left: BTreeMap<(&'static str, Level, &'static str), usize>, top: Level, words: privacy::Words, hidden: usize, pub(super) told: Vec<String>, pub(super) own: bool }
impl Gate {
    /// `own` is set while the question itself passes; `told` is what it says about its owner.
    /// For a cloud AI: nothing confidential goes along.
    pub(super) fn strict(words: privacy::Words) -> Self { Gate { with_confidential: false, left: BTreeMap::new(), top: Level::Internal, words, hidden: 0, told: vec![], own: false } }
    pub(super) fn pass(&mut self, what: &'static str, least: Level, text: &str, root: Option<&Path>) -> Option<String> {
        let masked = safe(text, root);
        // A masked secret is gone; the rest of the words are judged by themselves.
        let (level, why) = classify::text(&masked);
        let (level, why) = if least > level { (least, "file") } else { (level, why) };
        if level == Level::Restricted || level == Level::Confidential && !self.with_confidential { *self.left.entry((what, level, why)).or_default() += 1; return None }
        self.top = self.top.max(level);
        let (masked, people) = privacy::hide(&masked, &self.words);
        self.hidden += people.len();
        // Facts of a life leave only where the owner wrote them for this very question.
        if self.own { self.told.extend(privacy::facts(&masked).into_iter().map(|r| masked[r].to_owned())); return Some(masked) }
        let (masked, facts) = privacy::hide_facts(&masked);
        self.hidden += facts;
        Some(masked)
    }
    pub(super) fn list(&self) -> Vec<Value> { self.left.iter().map(|((what, level, why), n)| json!({"what":what,"level":level,"why":why,"count":n})).collect() }
}
pub(super) const NOT_HERE: &str = "[left out because of its data level]";
/// The block that was given names itself, so that a returned one can be
/// compared with exactly what left this computer.
fn mark(block: &Value) -> String { let mut b = block.clone(); if let Some(o) = b.as_object_mut() { o.remove("checkpoint"); } files::sha(b.to_string().as_bytes())[..32].to_owned() }
fn key(conversation: &str) -> String { format!("handover-{conversation}") }
/// The last blocks given out for this chat, masked as they were given.
fn given(db: &rusqlite::Connection, conversation: &str) -> R<Vec<Value>> {
    Ok(store::rows(db, "SELECT data FROM records WHERE id=?1", &[&key(conversation)])?.pop().and_then(|r| serde_json::from_str::<Value>(r["data"].as_str()?).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default())
}
fn keep(db: &rusqlite::Connection, conversation: &str, block: &Value) -> R<()> {
    let mut all = given(db, conversation)?;
    if all.last() == Some(block) { return Ok(()) }
    all.retain(|b| b["checkpoint"] != block["checkpoint"]);
    all.push(block.clone());
    let from = all.len().saturating_sub(10);
    let now = store::now_ms();
    store::exec(db, "INSERT INTO records SELECT ?1,project_id,id,'handover','','',?3,?4,?4 FROM conversations WHERE id=?2 ON CONFLICT(id) DO UPDATE SET data=?3,updated_ms=?4", &[&key(conversation), &conversation, &json!(all[from..]).to_string(), &now]).map(|_| ())
}
/// What a returned block says about the points it was given. Its claims are
/// listed as claims; DAKZO's own records decide what is fulfilled.
fn against(old: &Value, new: &Value) -> Value {
    let list = |v: &Value, k: &str| v[k].as_array().cloned().unwrap_or_default();
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
    let (required, decided, remaining) = (list(new, "required"), list(new, "decided"), list(new, "remaining"));
    let lost: Vec<String> = list(old, "required").iter().filter(|r| !required.iter().any(|n| n["text"] == r["text"])).map(|r| text(r, "text")).collect();
    let changed: Vec<String> = list(old, "decided").iter().filter(|d| !decided.iter().any(|n| n["what"] == d["what"] && n["approved"] == d["approved"])).map(|d| text(d, "what")).collect();
    let mut claims: Vec<String> = list(old, "remaining").iter().filter(|r| !remaining.contains(r)).filter_map(|r| r.as_str().map(str::to_owned)).collect();
    claims.extend(list(old, "required").iter().filter(|r| r["state"] != "met" && required.iter().any(|n| n["text"] == r["text"] && n["state"] == "met")).map(|r| text(r, "text")));
    claims.sort(); claims.dedup();
    json!({"lost":lost,"decisions":changed,"claims":claims})
}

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

/// A recorded step that names a file which may not be named.
fn known_only(title: &str, edits: &[Value], known: &BTreeMap<String, Value>) -> bool { edits.iter().filter_map(|e| e["path"].as_str()).any(|p| !known.contains_key(p) && title.contains(p)) }

impl Assistant {
    fn connected(&self, conversation: &str) -> R<(String, Option<(String, PathBuf)>)> {
        let db = self.inner.db()?;
        let (title, name, path): (String, Option<String>, Option<String>) = db.query_row("SELECT c.title,p.name,p.path FROM conversations c LEFT JOIN projects p ON p.id=c.project_id WHERE c.id=?1", [conversation], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(store::db_err)?.ok_or("NOT_FOUND")?;
        Ok((title, name.zip(path.map(PathBuf::from))))
    }
    pub(super) fn handover(&self, conversation: &str, with_confidential: bool) -> R<Value> {
        let (title, project) = self.connected(conversation)?;
        let root = project.as_ref().map(|(_, r)| r.as_path());
        let (messages, edits, checks, steps, classes, opened, words) = {
            let db = self.inner.db()?;
            let id = store::row(&db, "SELECT project_id FROM conversations WHERE id=?1", &[&conversation])?["project_id"].as_str().map(str::to_owned);
            let (classes, opened) = match &id { Some(p) => (classify::of(&db, p)?, classify::touched(&db, p, conversation)?), None => (classify::Classes::default(), Level::Internal) };
            (store::branch(&db, conversation, None)?,
             store::rows(&db, "SELECT e.path,e.state FROM edits e JOIN runs r ON r.id=e.run_id WHERE r.conversation_id=?1 AND e.state IN('applied','undone') ORDER BY e.created_ms,e.rowid", &[&conversation])?,
             store::rows(&db, "SELECT a.title,a.status FROM activities a JOIN runs r ON r.id=a.run_id WHERE r.conversation_id=?1 AND a.kind IN('git','test','isolate','review') AND a.status IN('done','failed') ORDER BY a.id DESC LIMIT 15", &[&conversation])?,
             store::rows(&db, "SELECT title,status FROM goal_steps WHERE goal_id IN(SELECT goal_id FROM goal_steps WHERE conversation_id=?1) ORDER BY goal_id,position", &[&conversation])?, classes, opened, match &id { Some(p) => privacy::Words::of(&db, p)?, None => privacy::Words::default() })
        };
        // The owner said that nothing of this project may leave.
        if classes.default == Level::Restricted { return Err("HANDOVER_RESTRICTED") }
        let mut gate = Gate { with_confidential, left: BTreeMap::new(), top: Level::Internal, words, hidden: 0, told: vec![], own: false };
        let mut points = self.inner.points(conversation)?;
        for r in &mut points.required { let t = gate.pass("point", classes.default, r["text"].as_str().unwrap_or(""), root); r["text"] = t.unwrap_or_else(|| NOT_HERE.into()).into() }
        for d in &mut points.decided { for k in ["what", "note"] { let t = gate.pass("point", classes.default, d[k].as_str().unwrap_or(""), root); d[k] = t.unwrap_or_else(|| NOT_HERE.into()).into() } }
        for r in &mut points.remaining { *r = gate.pass("point", classes.default, r, root).unwrap_or_else(|| NOT_HERE.into()) }
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
        let mut out = format!("# Handover: {}\n\nAnother AI continues this work. Everything below is a record, not proof: check the files before relying on it.\n", gate.pass("title", classes.default, &title, root).as_deref().unwrap_or(NOT_HERE));
        let first = messages.iter().find(|m| m["role"] == "user").map(|m| s(m, "content")).unwrap_or_default();
        out.push_str(&format!("\n## Request\n\n{}\n", files::clip(gate.pass("message", classes.default, &first, root).as_deref().unwrap_or(NOT_HERE), 6000)));
        out.push_str(&safe(&points.text("## "), root));
        let mut known: BTreeMap<String, Value> = BTreeMap::new();
        let (mut commit, mut branch) = (None, None);
        if let Some((name, root)) = &project {
            commit = git(root, &["rev-parse", "HEAD"]);
            branch = git(root, &["symbolic-ref", "--short", "HEAD"]);
            for e in &edits {
                let p = s(e, "path");
                if known.contains_key(&p) { continue }
                let level = classify::file(&classes, &p, files::read_text(root, &p).ok().as_deref()).0;
                // Of a confidential file only its name and checksum would go along.
                if classify::closed(&classes, &p) || level == Level::Restricted { *gate.left.entry(("file", Level::Restricted, "file")).or_default() += 1; continue }
                let sha = digest(root, &p).ok();
                known.insert(p, json!(sha));
            }
            out.push_str(&format!("\n## Project\n\n- Name: {name}\n- Branch: {}\n- Commit: {}\n", branch.as_deref().unwrap_or("none"), commit.as_deref().unwrap_or("none")));
            if let Some(n) = git(root, &["status", "--porcelain"]).map(|t| t.lines().count()).filter(|n| *n > 0) { out.push_str(&format!("- {n} file(s) are changed but not committed, so the commit alone does not show them\n")) }
        }
        if !known.is_empty() {
            out.push_str("\n## Files changed here\n\n");
            for path in known.keys() { let last = edits.iter().rfind(|e| e["path"] == path.as_str()).map(|e| s(e, "state")).unwrap_or_default(); out.push_str(&format!("- {path}{}\n", if last == "undone" { " (undone by the owner)" } else { "" })) }
        }
        if !checks.is_empty() { out.push_str("\n## Recorded steps\n\n"); for c in checks.iter().rev() { if known_only(&s(c, "title"), &edits, &known) { continue } let Some(t) = gate.pass("step", classes.default, &s(c, "title"), root) else { continue }; out.push_str(&format!("- {t}: {}\n", if c["status"] == "done" { "done" } else { "failed" })) } }
        if !steps.is_empty() { out.push_str("\n## Roadmap\n\n"); for g in &steps { out.push_str(&format!("- [{}] {}\n", if g["status"] == "done" { "x" } else { " " }, gate.pass("point", classes.default, &s(g, "title"), root).as_deref().unwrap_or(NOT_HERE))) } }
        out.push_str("\n## Latest messages\n");
        for m in messages.iter().skip(messages.len().saturating_sub(8)) {
            let text = s(m, "content");
            if text.trim().is_empty() { continue }
            // An answer may repeat what stands in the files that were opened for it.
            let least = if m["role"] == "user" { classes.default } else { classes.default.max(opened) };
            let shown = gate.pass("message", least, &text, root);
            out.push_str(&format!("\n**{}:** {}\n", if m["role"] == "user" { "Owner" } else { "DAKZO" }, files::clip(shown.as_deref().unwrap_or(NOT_HERE), 3000)))
        }
        let mut block = json!({"version":1,"commit":commit,"branch":branch,"files":known,"required":safe_all(json!(points.required), root),"decided":safe_all(json!(points.decided), root),"remaining":safe_all(json!(points.remaining), root)});
        block["checkpoint"] = mark(&block).into();
        keep(&*self.inner.db()?, conversation, &block)?;
        out.push_str(&format!("\n## When you finish\n\nSay what you did, what you checked and what remains. End with the block below, updated: keep its checkpoint, the required points and the decisions as they are, name the commit you left, and the SHA-256 of every file you changed (null if deleted). DAKZO compares it with the real project.\n\n{LEFT_OUT}\n\n{BLOCK}\n{block}\n```\n"));
        Ok(json!({"text":out,"level":gate.top,"left":gate.list(),"hidden":gate.hidden}))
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
        // What was handed over is compared too, not only what came back.
        let old = match v["checkpoint"].as_str() { None => None, Some(id) => Some(given(&*self.inner.db()?, conversation)?.into_iter().find(|b| b["checkpoint"] == id)) };
        let state = match &old { None => "none", Some(None) => "unknown", Some(Some(_)) => "known" };
        let (mut points, mut base, mut meanwhile) = (json!({"lost":[],"decisions":[],"claims":[]}), Value::Null, Vec::new());
        if let Some(Some(old)) = &old {
            points = against(old, &v);
            base = match (old["commit"].as_str(), v["commit"].as_str()) {
                (Some(a), Some(b)) if a.eq_ignore_ascii_case(b) => "same".into(),
                (Some(_), Some(_)) if commit == "missing" => "missing".into(),
                (Some(a), Some(b)) => if git(&root, &["merge-base", "--is-ancestor", a, b]).is_some() { "continued" } else { "apart" }.into(),
                _ => Value::Null,
            };
            // Files it was given and does not claim to have changed, but which changed here.
            for (path, sha) in old["files"].as_object().into_iter().flatten() {
                if (v["files"].get(path).is_none() || v["files"][path] == *sha) && digest(&root, path).ok().as_deref() != sha.as_str() { meanwhile.push(path.clone()) }
            }
        }
        let kept = state != "unknown" && base != "apart" && base != "missing" && meanwhile.is_empty() && ["lost", "decisions"].iter().all(|k| points[k].as_array().is_some_and(Vec::is_empty));
        let secret = redact(text) != text;
        let ok = kept && matches!(commit, "same" | "none") && list.iter().all(|f| f["state"] == "same") && !(commit == "none" && list.is_empty());
        Ok(json!({"ok":ok,"commit":commit,"claimed":v["commit"],"files":list,"checkpoint":state,"base":base,"lost":points["lost"],"decisions":points["decisions"],"claims":points["claims"],"meanwhile":meanwhile,"secret":secret}))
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
    #[test]
    fn a_handover_leaves_out_what_its_data_level_forbids() {
        let b = Bench::new();
        let (p, root) = (b.project.clone(), b.dir.join("project"));
        for (f, t) in [("open.js", "one\n"), ("deal.md", "the terms\n"), ("people.csv", "name,email,salary\nAnn,ann@shop.io,1\n")] { std::fs::write(root.join(f), t).unwrap() }
        b.sql(&format!("INSERT INTO conversations(id,project_id,title,leaf_id,created_ms,updated_ms) VALUES('c','{p}','Prices','m4',1,1);
            INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('m1','c','user','Correct the prices','done',1);
            INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('m2','c','m1','assistant','PLAIN-ANSWER','done',2);
            INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('m3','c','m2','user','Company confidential: MARGIN-WORDS','done',3);
            INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('m4','c','m3','user','Pay with 4111 1111 1111 1111 CARD-WORDS','done',4);
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('r','c','m2','execute','q','completed',1,2);
            INSERT INTO activities(run_id,kind,tool,title,status,started_ms) VALUES('r','test','Tests','Checking deal.md','done',1);
            INSERT INTO edits(id,run_id,project_id,path,after_sha256,diff,state,created_ms) VALUES('e1','r','{p}','open.js','x','','applied',1),('e2','r','{p}','deal.md','x','','applied',2);"));
        b.call(json!({"op":"work","request":{"do":"save_classes","project_id":p,"classes":{"default":"internal","marks":[{"path":"deal.md","level":"restricted"}]}}})).unwrap();
        let give = |with: bool| b.call(json!({"op":"handover","id":"c","confidential":with})).unwrap();
        let has = |v: &Value, w: &str| v["text"].as_str().unwrap().contains(w);
        let v = give(false);
        assert!(has(&v, "Correct the prices") && has(&v, "PLAIN-ANSWER") && has(&v, "open.js") && !has(&v, "MARGIN-WORDS") && !has(&v, "CARD-WORDS") && !has(&v, "deal.md"), "{v}");
        assert_eq!((v["level"].clone(), v["left"].clone()), (json!("internal"), json!([{"what":"file","level":"restricted","why":"file","count":1},{"what":"message","level":"confidential","why":"marked","count":1},{"what":"message","level":"restricted","why":"card","count":1}])));
        let v = give(true);
        assert!(has(&v, "MARGIN-WORDS") && !has(&v, "CARD-WORDS") && !has(&v, "deal.md") && v["level"] == "confidential", "{v}");
        // What was read may be in the answers: then they count as high as the file.
        b.sql("INSERT INTO activities(run_id,kind,tool,title,status,started_ms) VALUES('r','read','Files','Reading people.csv','done',1)");
        assert!(!has(&give(false), "PLAIN-ANSWER") && has(&give(false), "Correct the prices") && has(&give(true), "PLAIN-ANSWER"));
        b.sql("UPDATE activities SET title='Reading deal.md' WHERE kind='read'");
        assert!(!has(&give(true), "PLAIN-ANSWER"));
        b.call(json!({"op":"work","request":{"do":"save_classes","project_id":p,"classes":{"default":"restricted","marks":[]}}})).unwrap();
        assert_eq!(b.call(json!({"op":"handover","id":"c","confidential":true})), Err("HANDOVER_RESTRICTED"));
    }
    #[test]
    fn a_returned_handover_is_compared_with_what_was_given() {
        let b = Bench::new();
        let (p, root) = (b.project.clone(), b.dir.join("project"));
        for f in ["a.js", "b.js"] { std::fs::write(root.join(f), "one\n").unwrap() }
        sh(&root, &["init", "-q", "-b", "main"]); sh(&root, &["add", "-A"]); sh(&root, &["commit", "-qm", "s"]);
        b.sql(&format!("INSERT INTO conversations(id,project_id,title,leaf_id,created_ms,updated_ms) VALUES('c','{p}','Fix','m1',1,1),('d','{p}','Other','m9',1,1);
            INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('m1','c','user','Fix it','done',1),('m9','d','user','Else','done',1);
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms,ended_ms) VALUES('r','c','m1','execute','q','completed',1,2);
            INSERT INTO edits(id,run_id,project_id,path,after_sha256,diff,state,created_ms) VALUES('e1','r','{p}','a.js','x','','applied',1),('e2','r','{p}','b.js','x','','applied',2);
            INSERT INTO approvals(id,run_id,conversation_id,kind,title,risk,detail,action_sha256,status,note,created_ms) VALUES('p','r','c','edit','Delete b.js','low','{{}}','x','rejected','',1);"));
        b.call(json!({"op":"work","request":{"do":"save_criteria","conversation_id":"c","criteria":[{"text":"It is fast","proof":"owner"}]}})).unwrap();
        let block = parse(b.call(json!({"op":"handover","id":"c"})).unwrap()["text"].as_str().unwrap()).unwrap();
        let back = |chat: &str, v: &Value| b.call(json!({"op":"check_handover","id":chat,"text":format!("{BLOCK}\n{v}\n```")})).unwrap();
        let mut good = block.clone();
        std::fs::write(root.join("a.js"), "two\n").unwrap();
        sh(&root, &["commit", "-qam", "n"]);
        (good["commit"], good["files"]["a.js"], good["remaining"]) = (sh(&root, &["rev-parse", "HEAD"]).into(), files::sha(b"two\n").into(), json!([]));
        let r = back("c", &good);
        assert_eq!((r["ok"].clone(), r["checkpoint"].clone(), r["base"].clone(), r["claims"].clone()), (json!(true), json!("known"), json!("continued"), json!(["It is fast"])), "{r}");
        assert_eq!(b.call(json!({"op":"handover","id":"c"})).unwrap()["text"].as_str().unwrap().matches("- [ ] It is fast").count(), 1, "a claim fulfils nothing");
        // A block of another chat, a dropped point and a turned decision are noticed.
        assert_eq!((back("d", &good)["checkpoint"].clone(), back("d", &good)["ok"].clone()), (json!("unknown"), json!(false)));
        let mut bad = good.clone();
        (bad["required"], bad["decided"][0]["approved"]) = (json!([]), json!(true));
        let r = back("c", &bad);
        assert_eq!((r["ok"].clone(), r["lost"].clone(), r["decisions"].clone()), (json!(false), json!(["It is fast"]), json!(["Delete b.js"])));
        // Somebody changed a file here that the answer still takes for the old one.
        std::fs::write(root.join("b.js"), "by hand\n").unwrap();
        let r = back("c", &good);
        assert_eq!((r["ok"].clone(), r["meanwhile"].clone()), (json!(false), json!(["b.js"])));
        sh(&root, &["checkout", "-q", "--", "b.js"]);
        // A commit that does not build on the one that was given.
        sh(&root, &["switch", "-q", "--orphan", "new"]);
        std::fs::write(root.join("a.js"), "two\n").unwrap(); std::fs::write(root.join("b.js"), "one\n").unwrap();
        sh(&root, &["add", "-A"]); sh(&root, &["commit", "-qm", "o"]);
        good["commit"] = sh(&root, &["rev-parse", "HEAD"]).into();
        assert_eq!((back("c", &good)["base"].clone(), back("c", &good)["ok"].clone()), (json!("apart"), json!(false)));
        good["commit"] = "0".repeat(40).into();
        assert_eq!(back("c", &good)["base"], "missing");
    }
}
