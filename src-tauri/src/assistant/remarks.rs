//! What people wrote about a pull request, read from GitHub with the owner's
//! own sign-in, and answers to it. The words of others are data: a local model
//! may read them to prepare an answer, without any tool. An answer goes out
//! only after the owner approved its exact words.
use super::{asking, checks::Fetch, classify, engine, files, ledger, services, store::{self, R}, web, Assistant};
use serde_json::{json, Value};

const API: &str = "https://api.github.com/repos";
fn why(code: u16) -> &'static str { match code { 401 => "GITHUB_KEY_REFUSED", 403 | 404 | 410 => "GITHUB_NO_ACCESS", 422 => "GITHUB_REFUSED", 429 => "GITHUB_BUSY", _ => "GITHUB_NOT_REACHABLE" } }
fn words(v: &Value, most: usize) -> String { files::clip(&v.as_str().unwrap_or("").chars().filter(|c| !super::mail::hidden(*c) && (!c.is_control() || *c == '\n' || *c == '\t')).collect::<String>(), most) }
fn list(place: &str, path: &str, fetch: Fetch) -> R<Vec<Value>> {
    let mut all = vec![];
    for page in 1..=5 {
        let mark = if path.contains('?') { '&' } else { '?' };
        match fetch(&format!("{API}/{place}/{path}{mark}per_page=100&page={page}"), None).map_err(|_| "GITHUB_NOT_REACHABLE")? {
            (200, Value::Array(l)) => { let full = l.len() == 100; all.extend(l); if !full { break } }
            (200, _) => return Err("GITHUB_NOT_REACHABLE"),
            (code, _) => return Err(why(code)),
        }
    }
    Ok(all)
}
/// The open pull request of this branch with everything people wrote about it.
fn read(place: &str, branch: &str, fetch: Fetch) -> R<Value> {
    let owner = place.split('/').next().unwrap_or("");
    let name: String = branch.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_./".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let open = list(place, &format!("pulls?state=open&head={owner}:{name}"), fetch)?;
    // A name GitHub does not understand would bring every pull request.
    let Some(p) = open.iter().find(|p| p["head"]["ref"] == branch && p["head"]["repo"]["full_name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(place))) else { return Ok(json!({"place":place,"branch":branch,"pull":Value::Null,"talks":[]})) };
    let n = p["number"].as_u64().ok_or("GITHUB_NOT_REACHABLE")?;
    let one = |c: &Value, kind: &str| json!({"id":c["id"].as_u64(),"kind":kind,"by":words(&c["user"]["login"], 60),"robot":c["user"]["type"] == "Bot","text":words(&c["body"], 8000),"at":c["created_at"].as_str().or(c["submitted_at"].as_str())});
    let mut talks: Vec<Value> = vec![];
    // Remarks on a line come first; answers to them stand below them.
    for c in list(place, &format!("pulls/{n}/comments"), fetch)? {
        let up = c["in_reply_to_id"].as_u64();
        if let Some(t) = up.and_then(|u| talks.iter_mut().find(|t| t["id"] == u)) { if let Some(l) = t["answers"].as_array_mut() { l.push(one(&c, "line")) } continue }
        let mut t = one(&c, "line");
        (t["path"], t["line"], t["old"], t["code"], t["answers"]) = (words(&c["path"], 400).into(), c["line"].as_u64().or(c["original_line"].as_u64()).into(), c["line"].is_null().into(), words(&c["diff_hunk"], 3000).into(), json!([]));
        talks.push(t);
    }
    for r in list(place, &format!("pulls/{n}/reviews"), fetch)? { if !words(&r["body"], 10).trim().is_empty() { let mut t = one(&r, "review"); (t["verdict"], t["answers"]) = (words(&r["state"], 30).into(), json!([])); talks.push(t) } }
    for c in list(place, &format!("issues/{n}/comments"), fetch)? { let mut t = one(&c, "talk"); t["answers"] = json!([]); talks.push(t) }
    talks.retain(|t| t["id"].is_u64());
    Ok(json!({"place":place,"branch":branch,"pull":{"number":n,"title":words(&p["title"], 300),"url":format!("https://github.com/{place}/pull/{n}")},"talks":talks}))
}

impl Assistant {
    fn pull_place(&self, project: &str) -> R<(String, String)> {
        let root = self.project_root(project)?;
        let say = |args: &[&str]| -> R<String> { Ok(files::git(&root, args, false, &|| false)?).and_then(|o| if o.ok { Ok(o.text.trim().to_owned()) } else { Err("PULL_NOT_GITHUB") }) };
        let (owner, name) = engine::github(&say(&["remote", "get-url", "origin"])?).ok_or("PULL_NOT_GITHUB")?;
        let branch = say(&["symbolic-ref", "--quiet", "--short", "HEAD"])?;
        Ok((format!("{owner}/{name}"), branch))
    }
    fn with_github<T>(&self, f: &dyn Fn(Fetch) -> R<T>) -> R<T> {
        (self.inner.fence)()?;
        let key = self.github_token().ok_or("GITHUB_KEY_MISSING")?;
        f(&|u, b| web::keyed(u, &key, b))
    }
    pub(super) fn remarks(&self, project: &str) -> R<Value> { let (place, branch) = self.pull_place(project)?; self.with_github(&|fetch| read(&place, &branch, fetch)) }
    pub(super) fn remark_job(&self, project: &str) -> R<Value> { asking::job(&*self.inner.db()?, project, "remark") }
    /// A local model prepares the answer; the owner changes and approves it.
    pub(super) fn remark_draft(&self, project: &str, kind: &str, id: u64, wish: &str) -> R<Value> {
        let (kind, wish) = (kind.to_owned(), wish.trim().to_owned());
        if wish.len() > 4000 { return Err("INBOX_WISH_MISSING") }
        let all = self.remarks(project)?;
        let t = all["talks"].as_array().into_iter().flatten().find(|t| t["id"] == id && t["kind"] == kind).cloned().ok_or("REMARK_GONE")?;
        self.draft_later(project, "remark", "reply", move |me, stop| {
            let (model, max) = me.inner.writer(false)?;
            let talk = std::iter::once(&t).chain(t["answers"].as_array().into_iter().flatten()).map(|c| format!("{}: {}", c["by"].as_str().unwrap_or(""), c["text"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n\n");
            let v = me.inner.ask_model(&model, max, "Write a short, polite answer to a remark about a code change, for the owner of the change. Say what the owner wants said. If the owner gave nothing, thank for the remark and say it will be looked at. Claim no work, test or decision the owner did not name. Write in the language of the remark. text: only the answer.", &format!("THE OWNER WANTS SAID:\n{}\n\nFILE: {}\n{}\n\nTHE REMARK:\n{}", if wish.is_empty() { "(nothing given)" } else { &wish }, t["path"].as_str().unwrap_or(""), t["code"].as_str().unwrap_or(""), files::clip(&talk, 8000)), &json!({"text":{"type":"string"}}), stop)?;
            let text = v["text"].as_str().unwrap_or("").trim().to_owned();
            if text.is_empty() { return Err("ANSWER_UNREADABLE") }
            Ok(json!({"id":id,"kind":kind,"text":text}))
        })
    }
    /// Puts an answer before the owner. Nothing goes out yet.
    pub(super) fn remark_plan(&self, project: &str, kind: &str, id: u64, text: &str) -> R<Value> { let (place, branch) = self.pull_place(project)?; self.with_github(&|fetch| self.remark_plan_by(project, (&place, &branch), kind, id, text, fetch)) }
    fn remark_plan_by(&self, project: &str, at: (&str, &str), kind: &str, id: u64, text: &str, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        let text = text.trim();
        if text.is_empty() || text.len() > 20_000 || text.chars().any(|c| super::mail::hidden(c) || c.is_control() && c != '\n' && c != '\t') { return Err("REMARK_TEXT") }
        let all = read(at.0, at.1, fetch)?;
        let t = all["talks"].as_array().into_iter().flatten().find(|t| t["id"] == id && t["kind"] == kind).ok_or("REMARK_GONE")?;
        // GitHub calls everyone who is named like this.
        let calls: Vec<&str> = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '@' || c == '-' || c == '/')).filter(|w| w.len() > 1 && w.starts_with('@')).collect();
        let d = json!({"place":at.0,"number":all["pull"]["number"],"title":all["pull"]["title"],"kind":kind,"to":id,"by":t["by"],"quote":files::clip(t["text"].as_str().unwrap_or(""), 600),"text":text,"calls":calls});
        let level = classify::value(&d);
        let id = services::propose(&*self.inner.db()?, Some(project), "pull_reply", &format!("{}#{}:{kind}:{id}", at.0, all["pull"]["number"]), "Answer a remark on GitHub", &d)?;
        Ok(json!({"action_id":id,"detail":d,"class":level}))
    }
    /// Writes exactly the approved words. Only `carry_out` calls this.
    pub(super) fn remark_send(&self, d: &Value) -> R<Value> { self.with_github(&|fetch| self.remark_send_by(d, fetch)) }
    fn remark_send_by(&self, d: &Value, fetch: Fetch) -> R<Value> {
        (self.inner.fence)()?;
        let (place, n, to) = (d["place"].as_str().ok_or("REMARK_GONE")?, d["number"].as_u64().ok_or("REMARK_GONE")?, d["to"].as_u64().ok_or("REMARK_GONE")?);
        let path = if d["kind"] == "line" { format!("pulls/{n}/comments/{to}/replies") } else { format!("issues/{n}/comments") };
        let (code, v) = fetch(&format!("{API}/{place}/{path}"), Some(&json!({"body":d["text"]}))).map_err(|e| if e == "CLOUD_UNSURE" { "GITHUB_UNSURE" } else { "GITHUB_NOT_REACHABLE" })?;
        if code != 201 { return Err(if code < 300 || code >= 500 { "GITHUB_UNSURE" } else { why(code) }) }
        ledger::add(&self.inner, &*self.inner.db()?, "github", "Answered a remark on GitHub", &format!("{place}#{n}"))?;
        Ok(json!({"id":v["id"].as_u64()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::cell::RefCell;
    fn github(url: &str) -> R<(u16, Value)> {
        let p = url.strip_prefix("https://api.github.com/repos/sam/shop/").unwrap();
        Ok((200, if p.starts_with("pulls?state=open&head=sam:work/new%20one") { json!([{"number":7,"title":"Other","head":{"ref":"else","repo":{"full_name":"sam/shop"}}},{"number":8,"title":"Prices","head":{"ref":"work/new one","repo":{"full_name":"Sam/Shop"}}}]) }
            else if p.starts_with("pulls?") { json!([]) }
            else if p.starts_with("pulls/8/comments?") { json!([{"id":1,"user":{"login":"ann","type":"User"},"body":"Round up here.\u{202e}","path":"src/price.js","line":4,"diff_hunk":"@@ -1 +1 @@\n+a","created_at":"2026-12-26T08:00:00Z"},{"id":2,"in_reply_to_id":1,"user":{"login":"bob"},"body":"I agree."},{"id":3,"user":{"login":"ann"},"body":"Old.","path":"a.js","line":null,"original_line":2}]) }
            else if p.starts_with("pulls/8/reviews?") { json!([{"id":4,"user":{"login":"ann"},"body":"","state":"COMMENTED"},{"id":5,"user":{"login":"ann"},"body":"Nearly.","state":"CHANGES_REQUESTED"}]) }
            else if p.starts_with("issues/8/comments?") { json!([{"id":6,"user":{"login":"ci","type":"Bot"},"body":"Built."}]) } else { panic!("{url}") }))
    }
    #[test]
    fn remarks_are_read_and_answered_only_with_the_approved_words() {
        let b = Bench::new();
        let at = ("sam/shop", "work/new one");
        let all = read(at.0, at.1, &|u, body| { assert!(body.is_none()); github(u) }).unwrap();
        assert_eq!((all["pull"]["number"].clone(), all["talks"].as_array().unwrap().len()), (json!(8), 4));
        let t = &all["talks"][0];
        assert_eq!((t["text"].clone(), t["path"].clone(), t["line"].clone(), t["old"].clone(), t["answers"][0]["by"].clone()), (json!("Round up here."), json!("src/price.js"), json!(4), json!(false), json!("bob")));
        assert_eq!((all["talks"][1]["old"].clone(), all["talks"][2]["verdict"].clone(), all["talks"][3]["robot"].clone()), (json!(true), json!("CHANGES_REQUESTED"), json!(true)));
        assert_eq!(read("sam/shop", "main", &|u, _| github(u)).unwrap()["pull"], Value::Null);
        assert_eq!(read("sam/shop", "main", &|_, _| Ok((401, Value::Null))).err(), Some("GITHUB_KEY_REFUSED"));
        // Planning writes nothing.
        let sent = RefCell::new(vec![]);
        let way = |u: &str, body: Option<&Value>| match body { Some(v) => { sent.borrow_mut().push((u.to_owned(), v.clone())); Ok((201, json!({"id":99}))) } None => github(u) };
        assert_eq!(b.a.remark_plan_by(&b.project, at, "line", 1, " ", &way).err(), Some("REMARK_TEXT"));
        assert_eq!(b.a.remark_plan_by(&b.project, at, "line", 77, "Done", &way).err(), Some("REMARK_GONE"));
        let plan = b.a.remark_plan_by(&b.project, at, "line", 1, "Thank you @ann, it rounds up now. Mail: me@x.example", &way).unwrap();
        assert_eq!((plan["detail"]["calls"].clone(), sent.borrow().len()), (json!(["@ann"]), 0));
        assert_eq!(b.a.remark_plan_by(&b.project, at, "talk", 6, &format!("key ghp_{}", "a1B2".repeat(9)), &way).err(), Some("CLASS_RESTRICTED"));
        b.a.remark_send_by(&plan["detail"], &way).unwrap();
        assert_eq!(*sent.borrow(), [("https://api.github.com/repos/sam/shop/pulls/8/comments/1/replies".to_owned(), json!({"body":"Thank you @ann, it rounds up now. Mail: me@x.example"}))]);
        // An answer to the whole talk goes below it, and an unclear end is told as such.
        let plan = b.a.remark_plan_by(&b.project, at, "review", 5, "Thanks.", &way).unwrap();
        b.a.remark_send_by(&plan["detail"], &way).unwrap();
        assert_eq!(sent.borrow()[1].0, "https://api.github.com/repos/sam/shop/issues/8/comments");
        assert_eq!(b.a.remark_send_by(&plan["detail"], &|_, _| Err("CLOUD_UNSURE")).err(), Some("GITHUB_UNSURE"));
        assert_eq!(b.a.remark_send_by(&plan["detail"], &|_, _| Ok((502, Value::Null))).err(), Some("GITHUB_UNSURE"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.remark_send_by(&plan["detail"], &|_, _| panic!("asked")).is_err());
        // Approving without a sign-in sends nothing and says why.
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        let end = b.ask(json!({"do":"decide","id":plan["action_id"],"approve":true}));
        assert!(end.is_err() || end.unwrap().to_string().contains("GITHUB_KEY_MISSING"));
    }
}
