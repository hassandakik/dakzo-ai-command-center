//! A pull request with everything a reader needs: what changed, how risky it
//! is, which tests and reviews there are and what is still open. The facts are
//! read from Git and records. The owner approves one exact state; when the
//! commits, the text or the facts change, that approval no longer counts.
//! Without a GitHub sign-in DAKZO opens GitHub's page and the owner submits.
use super::{delivery, engine, files, findings, gate, redact, review, store::{self, R}, work, Assistant};
use serde_json::{json, Value};
use std::path::Path;

const KEY: &str = "pull";
fn git(root: &Path, args: &[&str]) -> R<String> { let g = files::git(root, args, false, &|| false)?; if g.ok { Ok(g.text.trim().to_owned()) } else { Err("PULL_NEEDS_GIT") } }
/// The branch this work should go into: what the owner chose, or the usual one.
fn base(root: &Path, wanted: &str) -> R<(String, String)> {
    let known = |b: &str| ["refs/remotes/origin/", "refs/heads/"].iter().find_map(|p| git(root, &["rev-parse", "--verify", "--quiet", &format!("{p}{b}^{{commit}}")]).ok());
    let usual = git(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).ok().and_then(|b| b.strip_prefix("origin/").map(str::to_owned));
    for b in std::iter::once(wanted.trim().to_owned()).chain(usual).chain(["main".into(), "master".into()]) {
        if b.is_empty() || b.starts_with('-') || !b.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)) { continue }
        if let Some(sha) = known(&b) { return Ok((b, sha)) }
        if b == wanted.trim() { return Err("PULL_NO_BASE") }
    }
    Err("PULL_NO_BASE")
}
fn escape(t: &str) -> String { t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
impl Assistant {
    /// The facts of the current branch and a seal over all of them.
    fn pull_facts(&self, project: &str, wanted: &str, report: &str) -> R<Value> {
        let root = self.project_root(project)?;
        let branch = git(&root, &["symbolic-ref", "--short", "HEAD"])?;
        let head = git(&root, &["rev-parse", "HEAD"])?;
        let (base, base_sha) = base(&root, wanted)?;
        if branch == base { return Err("PULL_SAME_BRANCH") }
        let range = format!("{base_sha}...{head}");
        let commits: Vec<Value> = git(&root, &["log", "--no-merges", "-n", "100", "--format=%H%x1f%P%x1f%s", &format!("{base_sha}..{head}")])?.lines().filter_map(|l| { let mut p = l.split('\u{1f}'); Some(json!({"sha":p.next()?,"parent":p.next()?,"text":redact::redact(p.next()?)})) }).collect();
        if commits.is_empty() { return Err("PULL_NOTHING_NEW") }
        let changed: Vec<Value> = git(&root, &["diff", "--no-ext-diff", "--no-renames", "--numstat", &range])?.lines().filter_map(|l| { let mut p = l.split('\t'); let (a, d) = (p.next()?, p.next()?); Some(json!({"path":p.next()?,"added":a.parse::<i64>().ok(),"removed":d.parse::<i64>().ok()})) }).collect();
        let diff = files::git(&root, &["diff", "--no-ext-diff", "--no-textconv", "--no-color", &range], false, &|| false)?.text;
        let paths: Vec<String> = changed.iter().filter_map(|c| c["path"].as_str().map(str::to_owned)).collect();
        let level = review::level(&paths, &diff);
        let alarms = review::checks(&diff);
        // Which commits an independent model looked at, as recorded when they were made.
        let mut approvals = store::rows(&*self.inner.db()?, "SELECT a.id,a.detail FROM approvals a JOIN conversations c ON c.id=a.conversation_id WHERE c.project_id=?1 AND a.kind='commit' AND a.status='approved' ORDER BY a.created_ms DESC LIMIT 500", &[&project])?;
        for a in &mut approvals { work::unpack(a, "detail") }
        let (mut reviews, mut unseen) = (Vec::new(), Vec::new());
        for c in &commits {
            let first = c["text"].as_str().unwrap_or("");
            let made = approvals.iter().find(|a| a["detail"]["base"] == c["parent"] && a["detail"]["message"].as_str().is_some_and(|m| redact::redact(m.lines().next().unwrap_or("").trim()) == first));
            let r = made.map(|a| &a["detail"]["review"]);
            let good = match made { Some(a) => gate::open(&*self.inner.db()?, a["id"].as_str().unwrap_or(""), r.and_then(|r| r["level"].as_str()).unwrap_or("critical"), &a["detail"]["review"])?, None => level == "simple" };
            let by: Vec<&str> = r.and_then(|r| r["reviews"].as_array()).into_iter().flatten().filter(|x| x["independent"] == true && !x["ok"].is_null()).filter_map(|x| x["model"].as_str()).collect();
            if !by.is_empty() { reviews.push(json!({"commit":&c["sha"].as_str().unwrap_or("")[..10],"by":by})) }
            if !good { unseen.push(json!(format!("{} {first}", &c["sha"].as_str().unwrap_or("")[..10]))) }
        }
        let tests = if report.trim().is_empty() { Value::Null } else {
            let path = report.trim().replace('\\', "/");
            let since = git(&root, &["log", "-1", "--format=%ct", &head])?.parse::<i64>().unwrap_or(0) * 1000;
            // Only a report written for exactly these files says something about them.
            let (passed, failed) = delivery::tested(&root, &path, since)?;
            json!({"path":path,"passed":passed,"failed":failed.iter().take(20).collect::<Vec<_>>(),"count":failed.len(),"fits":delivery::fresh(&root, &path)?})
        };
        let open: Vec<Value> = findings::open(&*self.inner.db()?, project)?.iter().map(|f| json!({"number":f["data"]["number"],"severity":f["data"]["severity"],"name":f["name"]})).collect();
        let dirty = git(&root, &["status", "--porcelain", "--untracked-files=no"])?.lines().count();
        let there = git(&root, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{branch}")]).is_ok_and(|s| s == head);
        let remote = git(&root, &["remote", "get-url", "origin"]).ok().and_then(|r| engine::github(&r));
        let mut facts = json!({"branch":branch,"head":head,"base":base,"base_sha":base_sha,"commits":commits,"files":changed,"level":level,"alarms":alarms,"reviews":reviews,"unseen":unseen,"tests":tests,"open":open,"diff":files::sha(diff.as_bytes())});
        facts["seal"] = files::sha(facts.to_string().as_bytes()).into();
        // Where it stands does not change what was approved.
        (facts["dirty"], facts["pushed"], facts["github"]) = (dirty.into(), there.into(), remote.map_or(Value::Null, |(o, n)| json!(format!("{o}/{n}"))));
        Ok(facts)
    }
    pub(super) fn pull(&self, project: &str, base: Option<&str>, report: Option<&str>) -> R<Value> {
        let saved = work::data(&*self.inner.db()?, project, KEY)?;
        let pick = |new: Option<&str>, k: &str| new.map(str::to_owned).or(saved[k].as_str().map(str::to_owned)).unwrap_or_default();
        let (base, report) = (pick(base, "base"), pick(report, "report"));
        let facts = match self.pull_facts(project, &base, &report) { Ok(f) => f, Err(code) => return Ok(json!({"error":code,"base":base,"report":report,"facts":null,"approved":null})) };
        let approved = if saved["approved"].is_null() { Value::Null } else { let mut a = saved["approved"].clone(); a["valid"] = (a["seal"] == facts["seal"] && a["branch"] == facts["branch"]).into(); a };
        Ok(json!({"error":null,"base":base,"report":report,"facts":facts,"approved":approved}))
    }
    /// The owner approves this text for exactly this change.
    pub(super) fn approve_pull(&self, project: &str, base: &str, report: &str, seal: &str, title: &str, text: &str, anyway: bool) -> R<Value> {
        (self.inner.fence)()?;
        let (title, text) = (title.trim(), text.trim());
        if title.is_empty() || title.len() > 200 || title.chars().any(char::is_control) || text.is_empty() || text.len() > 60_000 { return Err("PULL_TEXT_REJECTED") }
        if redact::redact(title) != title || redact::redact(text) != text { return Err("PROPOSAL_HAS_SECRET") }
        let f = self.pull_facts(project, base, report)?;
        if f["seal"] != seal { return Err("PULL_CHANGED") }
        // Failed tests and added secrets stop it; gaps need the owner's word.
        if f["tests"]["count"].as_i64() > Some(0) { return Err("TESTS_FAILED") }
        if f["alarms"].as_array().is_some_and(|a| !a.is_empty()) { return Err("PULL_HAS_ALARM") }
        if f["dirty"] != 0 { return Err("PULL_UNCOMMITTED") }
        let gap = f["tests"].is_null() || f["tests"]["fits"] != true || f["unseen"].as_array().is_some_and(|u| !u.is_empty()) || f["open"].as_array().is_some_and(|o| o.iter().any(|x| matches!(x["severity"].as_str(), Some("critical" | "high"))));
        if gap && !anyway { return Err("PULL_HAS_GAPS") }
        work::put(&*self.inner.db()?, project, KEY, &json!({"base":base,"report":report,"approved":{"seal":seal,"branch":f["branch"],"head":f["head"],"base":f["base"],"title":title,"text":text,"with_gaps":gap,"ms":store::now_ms()}}))?;
        self.pull(project, None, None)
    }
    /// The repository and the approval, only while the approval is valid.
    pub(super) fn approved_pull(&self, project: &str) -> R<(String, Value)> {
        let mut p = self.pull(project, None, None)?;
        let f = &p["facts"];
        if p["approved"]["valid"] != true { return Err("PULL_CHANGED") }
        if f["pushed"] != true { return Err("PULL_NOT_PUSHED") }
        Ok((f["github"].as_str().ok_or("PULL_NOT_GITHUB")?.to_owned(), p["approved"].take()))
    }
    /// GitHub's page with the approved text, only while the approval is valid.
    pub(super) fn open_pull(&self, project: &str) -> R<Value> {
        (self.inner.fence)()?;
        let (place, a) = self.approved_pull(project)?;
        let link = format!("https://github.com/{place}/compare/{}...{}?expand=1&title={}", a["base"].as_str().unwrap_or(""), a["branch"].as_str().unwrap_or(""), escape(a["title"].as_str().unwrap_or("")));
        let whole = format!("{link}&body={}", escape(a["text"].as_str().unwrap_or("")));
        // Long texts do not fit into an address; the page then says to paste it.
        let fits = whole.len() <= 1900;
        Ok(json!({"url":if fits { whole } else { link },"with_text":fits}))
    }
}
