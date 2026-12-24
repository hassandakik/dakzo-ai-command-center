//! What a task may touch. The owner names the goal and the files; inside them
//! the task adapts by itself, and it may give parts up. Anything more is a
//! proposal with a reason that only the owner can accept. Every version stays
//! readable: what changed, who wanted it and why.
use super::{engine::Run, files, redact::redact, standards, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};

/// A roadmap can share one scope among all its steps.
fn place(db: &Connection, chat: &str) -> R<(String, Option<String>)> {
    let goal = store::rows(db, "SELECT goal_id FROM goal_steps WHERE conversation_id=?1 LIMIT 1", &[&chat])?.pop().and_then(|r| r["goal_id"].as_str().map(str::to_owned));
    let own = format!("scope-{chat}");
    if let Some(g) = &goal { if store::rows(db, "SELECT id FROM records WHERE id=?1", &[&own])?.is_empty() { return Ok((format!("scope-goal-{g}"), goal)) } }
    Ok((own, goal))
}
fn read(db: &Connection, key: &str) -> R<Value> { Ok(store::rows(db, "SELECT data FROM records WHERE id=?1 AND kind='scope'", &[&key])?.pop().and_then(|r| serde_json::from_str(r["data"].as_str()?).ok()).unwrap_or(json!({"goal":"","paths":[],"revisions":[]}))) }
fn list(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect() }
/// "src/cart" and "src/cart/" mean everything in that folder.
fn tidy_path(p: &str) -> R<String> {
    let mut p = p.trim().replace('\\', "/");
    while let Some(rest) = p.strip_prefix("./") { p = rest.to_owned() }
    if p.is_empty() || p.len() > 300 || p.starts_with('/') || p.contains(':') || p.split('/').any(|s| s == "..") || p.chars().any(char::is_control) { return Err("SCOPE_REJECTED") }
    if p.ends_with('/') { p.push_str("**") } else if !p.contains('*') && !p.rsplit('/').next().unwrap_or("").contains('.') { p.push_str("/**") }
    Ok(p)
}
fn covers(paths: &[String], path: &str) -> bool { !path.split('/').any(|s| s == "..") && paths.iter().any(|p| p == path || standards::matches(p, path) || p == "**") }
/// Whether everything the pattern can name is inside the agreed ones.
fn within(paths: &[String], pattern: &str) -> bool { paths.iter().any(|p| p == pattern || p == "**" || p.strip_suffix("**").is_some_and(|d| !d.contains('*') && pattern.starts_with(d)) || !pattern.contains('*') && standards::matches(p, pattern)) }
fn put(db: &Connection, key: &str, chat: &str, goal: &str, paths: &[String], by: &str, why: &str) -> R<()> {
    let (mut data, now) = (read(db, key)?, store::now_ms());
    if data["goal"] == goal && data["paths"] == json!(paths) { return Ok(()) }
    let line = json!({"ms":now,"by":by,"why":redact(why.trim()),"goal":goal,"paths":paths});
    if let Some(r) = data["revisions"].as_array_mut() { r.push(line); if r.len() > 60 { r.remove(1); } }
    (data["goal"], data["paths"]) = (goal.into(), json!(paths));
    store::exec(db, "INSERT INTO records SELECT ?1,project_id,id,'scope','','',?3,?4,?4 FROM conversations WHERE id=?2 ON CONFLICT(id) DO UPDATE SET data=?3,updated_ms=?4", &[&key, &chat, &data.to_string(), &now]).and_then(|n| if n == 1 { Ok(()) } else { Err("NOT_FOUND") })
}
pub(super) fn set(db: &Connection, chat: &str) -> bool { place(db, chat).and_then(|(k, _)| read(db, &k)).is_ok_and(|s| s["paths"] != json!([])) }
pub(super) fn prompt(db: &Connection, chat: &str) -> R<String> {
    let s = read(db, &place(db, chat)?.0)?;
    let paths = list(&s["paths"]);
    Ok(if paths.is_empty() { String::new() } else { format!("Agreed scope: {}\nChange only: {}. For anything else use change_scope first.\n", s["goal"].as_str().filter(|g| !g.is_empty()).unwrap_or("the request"), paths.join(", ")) })
}
/// Forgets the scope of deleted chats; one of a roadmap goes with the roadmap.
pub(super) fn tidy(db: &Connection) -> R<()> { store::exec(db, "DELETE FROM records WHERE kind='scope' AND (id NOT LIKE 'scope-goal-%' AND conversation_id IS NULL OR id LIKE 'scope-goal-%' AND substr(id,12) NOT IN(SELECT id FROM goals))", &[]).map(|_| ()) }
pub(super) fn tool() -> Value {
    json!({"type":"function","function":{"name":"change_scope","description":"Ask to change the agreed scope. Giving parts up is recorded at once; more needs the owner.","parameters":{"type":"object","properties":{"add":{"type":"array","items":{"type":"string"},"description":"Files or folders to add"},"remove":{"type":"array","items":{"type":"string"}},"goal":{"type":"string","description":"Only if the goal changes"},"reason":{"type":"string"}},"required":["reason"]}}})
}
impl Assistant {
    pub(super) fn scope(&self, chat: &str) -> R<Value> {
        let db = self.inner.db()?;
        store::row(&db, "SELECT id FROM conversations WHERE id=?1", &[&chat])?;
        let (key, goal) = place(&db, chat)?;
        let mut s = read(&db, &key)?;
        s["roadmap"] = json!(goal.is_some());
        s["shared"] = json!(key.starts_with("scope-goal-") && s["revisions"] != json!([]));
        Ok(s)
    }
    pub(super) fn save_scope(&self, chat: &str, goal: &str, paths: &[String], why: &str, shared: bool) -> R<Value> {
        if paths.len() > 40 || goal.len() > 1000 || why.len() > 1000 { return Err("SCOPE_REJECTED") }
        let mut paths = paths.iter().filter(|p| !p.trim().is_empty()).map(|p| tidy_path(p)).collect::<R<Vec<_>>>()?;
        paths.sort();
        paths.dedup();
        let db = self.inner.db()?;
        let (own, roadmap) = (format!("scope-{chat}"), place(&db, chat)?.1);
        let key = match (shared, roadmap) { (true, Some(g)) => { store::exec(&db, "DELETE FROM records WHERE id=?1", &[&own])?; format!("scope-goal-{g}") } (true, None) => return Err("SCOPE_REJECTED"), _ => own };
        put(&db, &key, chat, &redact(goal.trim()), &paths, "owner", why)?;
        Ok(Value::Null)
    }
}
impl Run {
    /// Refuses a file outside the scope; the model is told how to ask.
    pub(super) fn in_scope(&self, path: &str) -> Result<(), String> {
        if let Some(f) = super::goals::only(&*self.inner.db()?, &self.conversation).filter(|f| *f != path.replace('\\', "/")) { return Err(format!("Nothing was changed. This step changes only {f}. Call edit_file with that path.")) }
        let paths = { let db = self.inner.db()?; list(&read(&db, &place(&db, &self.conversation)?.0)?["paths"]) };
        if paths.is_empty() || covers(&paths, &path.replace('\\', "/")) { Ok(()) } else { Err(format!("Nothing was changed. {path} is outside the agreed scope ({}). If it is needed, use change_scope with the reason.", paths.join(", "))) }
    }
    pub(super) fn change_scope(&mut self, args: &Value) -> Result<String, String> {
        let bad = "Give valid relative paths and a reason.";
        let clean = |k: &str| list(&args[k]).iter().map(|p| tidy_path(p)).collect::<R<Vec<_>>>().map_err(|_| bad.to_owned());
        let (add, remove, why) = (clean("add")?, clean("remove")?, files::clip(redact(args["reason"].as_str().unwrap_or("").trim()).as_str(), 600));
        if why.is_empty() || add.len() > 20 { return Err(bad.into()) }
        let (key, old) = { let db = self.inner.db()?; let k = place(&db, &self.conversation)?.0; let s = read(&db, &k)?; (k, s) };
        let (now, was) = (list(&old["paths"]), old["goal"].as_str().unwrap_or("").to_owned());
        let goal = args["goal"].as_str().map(|g| files::clip(redact(g.trim()).as_str(), 1000)).filter(|g| !g.is_empty()).unwrap_or(was.clone());
        let more: Vec<String> = add.into_iter().filter(|p| !within(&now, p)).collect();
        let mut next: Vec<String> = now.iter().filter(|p| !remove.contains(p)).cloned().collect();
        next.extend(more.iter().cloned());
        next.sort();
        next.dedup();
        // Nothing left would mean no limit at all.
        if next.is_empty() { return Err("At least one file or folder must stay.".into()) }
        if next == now && goal == was { return Ok("That is already inside the scope. Go on.".into()) }
        let shown: Vec<String> = more.iter().map(|p| format!("+ {p}")).chain(now.iter().filter(|p| !next.contains(p)).map(|p| format!("- {p}"))).collect();
        if !more.is_empty() || goal != was { self.approval("scope", "Change what this task may do", "The task wants more than you agreed on. Nothing outside has been touched.", json!({"objective":if goal == was { "" } else { &goal },"files":shown,"reason":why}))? }
        else { let a = self.begin("scope", "DAKZO", "Gave up a part of its scope", &why)?; self.end(a, Ok(&shown.join("\n")))?; }
        let by = if more.is_empty() && goal == was { "task" } else { "agreed" };
        // Decided for what was shown; meanwhile the owner may have set another.
        let db = self.inner.db()?;
        if read(&db, &key)? != old { return Err("The owner changed the scope meanwhile. Read it again in the next step.".into()) }
        put(&db, &key, &self.conversation, &goal, &next, by, &why)?;
        Ok(format!("The scope is now: {}", next.join(", ")))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_and_patterns_mean_what_the_owner_expects() {
        assert_eq!(["src/cart", "src/cart/", "./a.js", "src\\b.rs", "docs/*.md"].map(|p| tidy_path(p).unwrap()), ["src/cart/**", "src/cart/**", "a.js", "src/b.rs", "docs/*.md"]);
        for bad in ["", "/etc", "../x", "a/../b", "C:/x"] { assert!(tidy_path(bad).is_err(), "{bad}") }
        let paths = ["src/cart/**".to_owned(), "docs/*.md".to_owned()];
        assert!(covers(&paths, "src/cart/a/b.js") && covers(&paths, "docs/a.md") && !covers(&paths, "src/order.js") && !covers(&paths, "src/cart.js") && !covers(&paths, "docs/a.txt"));
        assert!(within(&paths, "src/cart/tax/**") && within(&paths, "docs/b.md") && !within(&paths, "src/**") && !within(&paths, "docs/**"));
    }
}
