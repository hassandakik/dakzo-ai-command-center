//! The issues of the owner's own GitHub repository as the tracker. What DAKZO
//! writes there was approved word by word before; each of its issues carries a
//! hidden mark with the key of the item it stands for, so nothing is created
//! twice. Pull requests are only read here. A repository everyone can see never
//! gets the findings of the project check, because they name weak places.
use super::{checks::Fetch, issues::{self, Record, Tracker}, store::R, web, work, Assistant};
use super::{engine, files};
use serde_json::{json, Value};
use std::cell::RefCell;

const API: &str = "https://api.github.com/repos";
const LINE: &str = "\n\n---\nDAKZO · ";
fn text(v: &Value, k: &str) -> String { v[k].as_str().unwrap_or("").to_owned() }
fn why(code: u16) -> &'static str { match code { 401 => "GITHUB_KEY_REFUSED", 403 | 404 | 410 => "GITHUB_NO_ISSUES", 422 => "GITHUB_ISSUE_REFUSED", 429 => "GITHUB_BUSY", _ => "GITHUB_ISSUE_UNSURE" } }

pub(super) struct Hub<'a> { place: &'a str, fetch: Fetch<'a>, patch: Fetch<'a>, all: RefCell<Vec<Record>> }
impl<'a> Hub<'a> {
    /// Reads the repository's whole tracker once. `known`: numbers DAKZO wrote earlier.
    fn new(place: &'a str, fetch: Fetch<'a>, patch: Fetch<'a>, known: &[String]) -> R<Self> {
        let hub = Self { place, fetch, patch, all: RefCell::default() };
        let mut all: Vec<Record> = vec![];
        for m in hub.pages("milestones?state=all")? { all.push(milestone(&m)) }
        for i in hub.pages("issues?state=all")? { if i["pull_request"].is_null() { all.push(issue(&i, &all)) } }
        for p in hub.pages("pulls?state=all")? { if p["head"]["repo"]["full_name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(place)) { all.push(pull(&p)) } }
        // The list of GitHub can be some seconds behind. One it does not name is asked for by itself.
        for id in known.iter().filter(|id| !id.starts_with('p') && !all.iter().any(|r| r.id == **id)).take(30).collect::<Vec<_>>() { if let Some(r) = hub.one(id, &all)? { all.push(r) } }
        *hub.all.borrow_mut() = all;
        Ok(hub)
    }
    fn ask(&self, path: &str) -> R<(u16, Value)> { (self.fetch)(&format!("{API}/{}/{path}", self.place), None).map_err(|_| "GITHUB_UNREACHED") }
    fn pages(&self, path: &str) -> R<Vec<Value>> {
        let mut all = vec![];
        for page in 1..=20 {
            let (code, v) = self.ask(&format!("{path}&per_page=100&page={page}"))?;
            let list = match (code, v) { (200, Value::Array(l)) => l, (200, _) => return Err("GITHUB_UNREACHED"), (code, _) => return Err(why(code)) };
            let full = list.len() == 100;
            all.extend(list);
            if !full { return Ok(all) }
        }
        // Half a list would make old issues look deleted.
        Err("GITHUB_TOO_MANY")
    }
    fn one(&self, id: &str, all: &[Record]) -> R<Option<Record>> {
        let (path, number) = match id.strip_prefix('m') { Some(n) => ("milestones", n), None => ("issues", id) };
        if number.parse::<u64>().is_err() { return Ok(None) }
        match self.ask(&format!("{path}/{number}"))? { (200, v) => Ok(Some(if path == "milestones" { milestone(&v) } else { issue(&v, all) })), (404 | 410, _) => Ok(None), (code, _) => Err(why(code)) }
    }
    fn number(&self, key: &str) -> Value { self.all.borrow().iter().find(|r| r.kind == "milestone" && r.key == key).and_then(|r| r.id.strip_prefix('m')?.parse::<u64>().ok()).map_or(Value::Null, Value::from) }
    fn note(&self, r: &Record) { let mut all = self.all.borrow_mut(); all.retain(|x| x.id != r.id); all.push(r.clone()) }
    fn send(&self, with: Fetch, path: &str, body: &Value, kind: &str) -> R<Record> {
        let (code, v) = with(&format!("{API}/{}/{path}", self.place), Some(body)).map_err(|e| if e == "CLOUD_UNSURE" { "GITHUB_ISSUE_UNSURE" } else { "GITHUB_UNREACHED" })?;
        if !(200..300).contains(&code) || v["number"].as_u64().is_none() { return Err(if code < 300 { "GITHUB_ISSUE_UNSURE" } else { why(code) }) }
        let r = if kind == "milestone" { milestone(&v) } else { issue(&v, &self.all.borrow()) };
        self.note(&r);
        Ok(r)
    }
    /// Exactly what GitHub gets for these fields.
    fn body(&self, kind: &str, key: &str, f: &Value) -> Value {
        if kind == "milestone" { return json!({"title":f["title"],"description":format!("{}{LINE}<!-- {key} -->", text(f, "body")),"state":f["state"]}) }
        let whole = if key.is_empty() { text(f, "body") } else { format!("{}{LINE}{} · {}\n<!-- {key} -->", text(f, "body"), text(f, "status"), text(f, "priority")) };
        json!({"title":f["title"],"body":whole,"state":f["state"],"milestone":self.number(&text(f, "milestone"))})
    }
}
/// Splits a text of GitHub into the owner's words, the line of DAKZO and its key.
fn split(body: &str) -> (String, String, String) {
    let body = body.replace("\r\n", "\n");
    let Some((words, mark)) = body.rsplit_once(LINE) else { return (body, String::new(), String::new()) };
    let key = mark.rsplit_once("<!-- ").and_then(|(_, k)| k.trim_end().strip_suffix(" -->")).unwrap_or("");
    if key.is_empty() || key.contains(['<', '>', '\n']) { return (body.clone(), String::new(), String::new()) }
    (words.into(), mark.split('\n').next().unwrap_or("").into(), key.into())
}
fn milestone(v: &Value) -> Record {
    let (words, _, key) = split(v["description"].as_str().unwrap_or(""));
    Record { id: format!("m{}", v["number"]), key, kind: "milestone".into(), fields: json!({"title":v["title"],"body":words,"state":v["state"]}) }
}
fn issue(v: &Value, all: &[Record]) -> Record {
    let (words, line, key) = split(v["body"].as_str().unwrap_or(""));
    let (status, priority) = line.split_once(" · ").unwrap_or(("", ""));
    let home = format!("m{}", v["milestone"]["number"]);
    let milestone = all.iter().find(|r| r.kind == "milestone" && r.id == home).map(|r| r.key.clone()).unwrap_or_default();
    Record { id: v["number"].to_string(), key, kind: "issue".into(), fields: json!({"title":v["title"],"body":words,"state":v["state"],"status":status,"priority":priority,"milestone":milestone}) }
}
fn pull(v: &Value) -> Record {
    let branch = text(&v["head"], "ref");
    Record { id: format!("p{}", v["number"]), key: format!("pr:{branch}"), kind: "pull_request".into(), fields: json!({"title":v["title"],"branch":branch,"issue":"","state":if v["merged_at"].is_null() { v["state"].clone() } else { "merged".into() }}) }
}
impl Tracker for Hub<'_> {
    fn list(&self) -> R<Vec<Record>> { Ok(self.all.borrow().clone()) }
    fn now(&self, id: &str, key: &str) -> R<Option<Record>> { if id.is_empty() { return Ok(self.all.borrow().iter().find(|r| r.key == key).cloned()) } let all = self.all.borrow().clone(); self.one(id, &all) }
    fn create(&self, kind: &str, key: &str, f: &Value) -> R<Record> {
        if !["milestone", "issue"].contains(&kind) { return Err("SERVICE_UNSUPPORTED") }
        let mut body = self.body(kind, key, f);
        let closed = kind == "issue" && f["state"] == "closed";
        // GitHub opens every new issue; a finished one is closed right after.
        if kind == "issue" { body.as_object_mut().map(|b| b.remove("state")); }
        let made = self.send(self.fetch, if kind == "milestone" { "milestones" } else { "issues" }, &body, kind)?;
        if closed { self.update(&made.id, f) } else { Ok(made) }
    }
    fn update(&self, id: &str, f: &Value) -> R<Record> {
        let old = self.all.borrow().iter().find(|r| r.id == id).cloned().ok_or("NOT_FOUND")?;
        let (was, mut wanted) = (self.body(&old.kind, &old.key, &old.fields), self.body(&old.kind, &old.key, f));
        // Only what changed is sent; a text nobody here touched stays as it is.
        if let Some(w) = wanted.as_object_mut() { w.retain(|k, v| was[k.as_str()] != *v); if w.is_empty() { return Ok(old) } }
        let path = match id.strip_prefix('m') { Some(n) => format!("milestones/{n}"), None => format!("issues/{id}") };
        self.send(self.patch, &path, &wanted, &old.kind)
    }
}

type Way<'a> = (Fetch<'a>, Fetch<'a>);
impl Assistant {
    fn track_place(&self, project: &str) -> R<Option<String>> { Ok(work::data(&*self.inner.db()?, project, "tracker")?["place"].as_str().map(str::to_owned)) }
    fn known(&self, project: &str, place: &str) -> R<Vec<String>> { Ok(issues::links(&*self.inner.db()?, project, &format!("github:{place}"))?.into_values().map(|(id, _)| id).collect()) }
    fn hub<T>(&self, f: &dyn Fn(Way) -> R<T>) -> R<T> {
        (self.inner.fence)()?;
        let key = self.github_token().ok_or("GITHUB_KEY_MISSING")?;
        f((&|u, b| web::keyed(u, &key, b), &|u, b| web::patched(u, &key, b)))
    }
    /// The chosen tracker and the simulated records; GitHub is asked separately.
    pub(super) fn tracker(&self, project: &str) -> R<Value> {
        let remote = self.project_root(project).ok().and_then(|root| files::git(&root, &["remote", "get-url", "origin"], false, &|| false).ok()).filter(|o| o.ok).and_then(|r| engine::github(r.text.trim())).map(|(o, n)| format!("{o}/{n}"));
        let place = self.track_place(project)?;
        let mut v = issues::state(&*self.inner.db()?, project, place.as_ref().map(|p| format!("github:{p}")).as_deref())?;
        v["public"] = (work::data(&*self.inner.db()?, project, "tracker")?["public"] == true).into();
        (v["place"], v["origin"], v["user"]) = (place.into(), remote.into(), self.github_state()?["user"].clone());
        Ok(v)
    }
    /// Takes the issues of the project's own GitHub repository as its tracker, or the simulated one again.
    pub(super) fn tracker_use(&self, project: &str, github: bool) -> R<Value> { if github { self.hub(&|way| self.tracker_use_by(project, way)) } else { work::put(&*self.inner.db()?, project, "tracker", &json!({}))?; self.tracker(project) } }
    fn tracker_use_by(&self, project: &str, (fetch, _): Way) -> R<Value> {
        let place = self.tracker(project)?["origin"].as_str().ok_or("PULL_NOT_GITHUB")?.to_owned();
        let (code, v) = fetch(&format!("{API}/{place}"), None).map_err(|_| "GITHUB_UNREACHED")?;
        if code != 200 { return Err(why(code)) }
        if v["has_issues"] == false { return Err("GITHUB_ISSUES_OFF") }
        work::put(&*self.inner.db()?, project, "tracker", &json!({"place":place,"public":v["private"] != true}))?;
        self.tracker(project)
    }
    /// Everything in the tracker on GitHub, also what others wrote there.
    pub(super) fn github_issues(&self, project: &str) -> R<Value> { self.hub(&|way| self.github_issues_by(project, way)) }
    fn github_issues_by(&self, project: &str, (fetch, patch): Way) -> R<Value> {
        let place = self.track_place(project)?.ok_or("GITHUB_KEY_MISSING")?;
        let known = self.known(project, &place)?;
        let hub = Hub::new(&place, fetch, patch, &known)?;
        let mut all: Vec<Value> = hub.list()?.into_iter().map(|r| { let (page, n) = match r.id.as_bytes()[0] { b'm' => ("milestone", &r.id[1..]), b'p' => ("pull", &r.id[1..]), _ => ("issues", r.id.as_str()) }; json!({"id":r.id,"key":r.key,"kind":r.kind,"fields":r.fields,"url":format!("https://github.com/{place}/{page}/{n}")}) }).collect();
        all.sort_by_key(|r| (r["fields"]["state"] != "open", std::cmp::Reverse(r["id"].as_str().and_then(|i| i.trim_start_matches(['m', 'p']).parse::<u64>().ok()))));
        all.truncate(300);
        Ok(all.into())
    }
    pub(super) fn sync_plan(&self, project: &str, roadmaps: bool, findings: bool, overwrite: &[String]) -> R<Value> {
        if self.track_place(project)?.is_none() { return issues::plan(&*self.inner.db()?, project, roadmaps, findings, overwrite) }
        self.hub(&|way| self.sync_plan_by(project, roadmaps, findings, overwrite, way))
    }
    fn sync_plan_by(&self, project: &str, roadmaps: bool, findings: bool, overwrite: &[String], (fetch, patch): Way) -> R<Value> {
        let place = self.track_place(project)?.ok_or("GITHUB_KEY_MISSING")?;
        // Asked anew each time: a private repository can have been opened to everyone since.
        let (code, v) = fetch(&format!("{API}/{place}"), None).map_err(|_| "GITHUB_UNREACHED")?;
        if code != 200 { return Err(why(code)) }
        let public = v["private"] != true;
        // The window warns beside the list, so it has to know what is true now.
        work::put(&*self.inner.db()?, project, "tracker", &json!({"place":place,"public":public}))?;
        let known = self.known(project, &place)?;
        let outside = Hub::new(&place, fetch, patch, &known)?.list()?;
        let mut plan = issues::compare(&*self.inner.db()?, project, roadmaps, findings && !public, overwrite, &format!("github:{place}"), &outside)?;
        plan["withheld"] = (findings && public).into();
        Ok(plan)
    }
    /// Carries out the approved list on GitHub.
    pub(super) fn track(&self, project: &str, place: &str, detail: &Value) -> R<Value> { self.hub(&|way| self.track_by(project, place, detail, way)) }
    fn track_by(&self, project: &str, place: &str, detail: &Value, (fetch, patch): Way) -> R<Value> {
        if self.track_place(project)?.as_deref() != Some(place) { return Err("SERVICE_ACTION_CHANGED") }
        // Findings approved while the repository was private must not go into a public one.
        let weak = detail["changes"].as_array().into_iter().flatten().any(|c| c["key"].as_str().is_some_and(|k| k.starts_with("finding:")));
        if weak && fetch(&format!("{API}/{place}"), None).map_err(|_| "GITHUB_UNREACHED")?.1["private"] != true { return Err("GITHUB_PUBLIC_NOW") }
        let known = self.known(project, place)?;
        let hub = Hub::new(place, fetch, patch, &known)?;
        issues::write(self, project, &format!("github:{place}"), detail, &|f| f(&hub))
    }
    /// Closing or reopening an issue somebody made there, after approval.
    pub(super) fn turn_issue(&self, project: &str, id: &str, state: &str) -> R<Value> { self.hub(&|way| self.turn_issue_by(project, id, state, way)) }
    fn turn_issue_by(&self, project: &str, id: &str, state: &str, (fetch, patch): Way) -> R<Value> {
        let place = self.track_place(project)?.ok_or("GITHUB_KEY_MISSING")?;
        let r = Hub::new(&place, fetch, patch, &[])?.now(id, "")?.ok_or("NOT_FOUND")?;
        if !r.key.is_empty() { return Err("SERVICE_UNSUPPORTED") }
        issues::turn(&*self.inner.db()?, project, &format!("github:{place}"), &r, state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{services::Bench, store};
    use std::sync::Mutex;
    /// A small GitHub: numbers, answers and the rules used here.
    #[derive(Default)]
    struct Fake { issues: Vec<Value>, milestones: Vec<Value>, pulls: Vec<Value>, public: bool, sent: Vec<(String, Value)>, hide: Vec<u64>, broken: bool }
    fn fetch(f: &Mutex<Fake>, url: &str, body: Option<&Value>, change: bool) -> R<(u16, Value)> {
        let mut f = f.lock().unwrap();
        let path = url.strip_prefix("https://api.github.com/repos/o/shop").expect(url).trim_start_matches('/').to_owned();
        let (name, more) = path.split_once('?').unwrap_or((&path, ""));
        let part = |v: &Vec<Value>, hide: &[u64]| Ok((200, if more.ends_with("&page=1") { v.iter().filter(|x| !hide.contains(&x["number"].as_u64().unwrap())).cloned().collect() } else { json!([]) }));
        let Some(b) = body else {
            return match name.split('/').collect::<Vec<_>>()[..] {
                [""] => Ok((200, json!({"private":!f.public,"has_issues":true}))),
                ["issues"] => part(&f.issues, &f.hide), ["milestones"] => part(&f.milestones, &[]), ["pulls"] => part(&f.pulls, &[]),
                ["issues", n] => Ok(f.issues.iter().find(|i| i["number"].to_string() == n).map_or((404, Value::Null), |i| (200, i.clone()))),
                ["milestones", n] => Ok(f.milestones.iter().find(|i| i["number"].to_string() == n).map_or((404, Value::Null), |i| (200, i.clone()))),
                _ => panic!("asked for {path}"),
            }
        };
        f.sent.push((format!("{} {name}", if change { "PATCH" } else { "POST" }), b.clone()));
        let mut v = b.clone();
        if let Some(n) = b["milestone"].as_u64() { v["milestone"] = json!({"number":n}) }
        let (list, n) = name.split_once('/').map_or((name, None), |(l, n)| (l, n.parse::<u64>().ok()));
        let broken = f.broken;
        let all = if list == "issues" { &mut f.issues } else { &mut f.milestones };
        let made = if let Some(n) = n {
            let one = all.iter_mut().find(|i| i["number"] == n).unwrap();
            for (k, x) in v.as_object().unwrap() { one[k] = x.clone() }
            one.clone()
        } else {
            assert!(!change && (list != "issues" || b["state"].is_null()));
            v["number"] = (all.len() + 1).into(); if v["state"].is_null() { v["state"] = "open".into() }
            all.push(v.clone()); v
        };
        if broken { Err("CLOUD_UNSURE") } else { Ok((if change { 200 } else { 201 }, made)) }
    }
    fn seeded() -> (Bench, Mutex<Fake>) {
        let b = Bench::new();
        let p = &b.project;
        b.sql(&format!("INSERT INTO goals VALUES('g','{p}','Login','Let people sign in','running',1,1);
            INSERT INTO goal_steps(id,goal_id,position,title,prompt,mode,status,run_id) VALUES('s1','g',1,'Form','Build it','execute','done',NULL),('s2','g',2,'Check','Look at it','review','pending',NULL);
            INSERT INTO checks(project_id,checked_ms,findings) VALUES('{p}',1,'[{{\"key\":\"k1\",\"kind\":\"secret\",\"level\":\"high\",\"path\":\"a.js\",\"line\":3,\"note\":\"\"}}]')"));
        work::put(&b.a.inner.db().unwrap(), p, "tracker", &json!({"place":"o/shop"})).unwrap();
        (b, Mutex::default())
    }
    fn plan(b: &Bench, f: &Mutex<Fake>) -> Value { b.a.sync_plan_by(&b.project, true, true, &[], (&|u, x| fetch(f, u, x, false), &|u, x| fetch(f, u, x, true))).unwrap() }
    /// Approves what waits and carries it out against the small GitHub.
    fn carry(b: &Bench, f: &Mutex<Fake>, p: &Value) -> R<Value> {
        let id = p["action_id"].as_str().unwrap();
        let detail: Value = serde_json::from_str(store::row(&b.a.inner.db().unwrap(), "SELECT detail FROM service_actions WHERE id=?1", &[&id]).unwrap()["detail"].as_str().unwrap()).unwrap();
        b.sql(&format!("UPDATE service_actions SET status='done' WHERE id='{id}'"));
        b.a.track_by(&b.project, "o/shop", &detail, (&|u, x| fetch(f, u, x, false), &|u, x| fetch(f, u, x, true)))
    }
    #[test]
    fn roadmaps_become_real_issues_once_and_news_from_github_is_kept() {
        let (b, f) = seeded();
        let p = plan(&b, &f);
        assert_eq!(p["changes"], 4);
        assert!(f.lock().unwrap().sent.is_empty(), "nothing is written before approval");
        assert_eq!(carry(&b, &f, &p).unwrap(), json!({"created":4,"updated":0,"skipped":[]}));
        {
            let g = f.lock().unwrap();
            assert_eq!(g.sent.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["POST milestones", "POST issues", "PATCH issues/1", "POST issues", "POST issues"]);
            assert_eq!(g.sent[2].1, json!({"state":"closed"}));
            assert!(g.issues[0]["body"].as_str().unwrap().starts_with("Build it") && g.issues[0]["body"].as_str().unwrap().ends_with("done · normal\n<!-- step:s1 -->"));
            assert_eq!(g.issues[1]["milestone"], json!({"number":1}));
        }
        assert_eq!(plan(&b, &f)["changes"], 0);
        // Somebody closes one there and rewords it; a rename here still arrives, and nothing is undone.
        { let mut g = f.lock().unwrap(); g.issues[1]["state"] = "closed".into(); let t = g.issues[1]["body"].as_str().unwrap().replace("Look at it", "Look twice").replace('\n', "\r\n"); g.issues[1]["body"] = t.into(); g.sent.clear(); }
        b.sql("UPDATE goal_steps SET title='Check well' WHERE id='s2'");
        let p = plan(&b, &f);
        assert_eq!(carry(&b, &f, &p).unwrap()["updated"], 1);
        assert_eq!(f.lock().unwrap().sent, [("PATCH issues/2".into(), json!({"title":"Check well"}))]);
        assert_eq!(plan(&b, &f)["changes"], 0);
        // A list that is a little behind does not make an issue look deleted.
        f.lock().unwrap().hide = vec![2];
        assert_eq!(plan(&b, &f)["removed"], json!([]));
        f.lock().unwrap().issues.remove(1);
        assert_eq!(plan(&b, &f)["removed"][0]["key"], "step:s2");
    }
    #[test]
    fn a_broken_connection_creates_nothing_twice() {
        let (b, f) = seeded();
        f.lock().unwrap().broken = true;
        let p = plan(&b, &f);
        assert_eq!(carry(&b, &f, &p), Err("GITHUB_ISSUE_UNSURE"));
        f.lock().unwrap().broken = false;
        let p = plan(&b, &f);
        carry(&b, &f, &p).unwrap();
        let g = f.lock().unwrap();
        assert_eq!((g.milestones.len(), g.issues.len()), (1, 3));
    }
    #[test]
    fn weak_places_never_go_into_a_public_repository() {
        let (b, f) = seeded();
        let private = plan(&b, &f);
        f.lock().unwrap().public = true;
        // It was opened to everyone between the question and the approval.
        assert_eq!(carry(&b, &f, &private), Err("GITHUB_PUBLIC_NOW"));
        let p = plan(&b, &f);
        assert_eq!((p["changes"].clone(), p["withheld"].clone()), (json!(3), json!(true)));
        assert_eq!(b.a.tracker(&b.project).unwrap()["public"], true);
        carry(&b, &f, &p).unwrap();
        assert!(!json!(f.lock().unwrap().issues).to_string().contains("a.js"));
    }
    #[test]
    fn issues_of_others_are_listed_and_closed_only_after_approval() {
        let (b, f) = seeded();
        { let mut g = f.lock().unwrap(); g.issues.push(json!({"number":1,"title":"It crashes","body":"When I click\n\n---\nDAKZO · fake","state":"open"})); g.issues.push(json!({"number":2,"title":"x","body":null,"state":"open","pull_request":{}}));
          g.pulls = vec![json!({"number":2,"title":"Mine","state":"closed","merged_at":"2026","head":{"ref":"work","repo":{"full_name":"O/shop"}}}), json!({"number":3,"title":"Fork","state":"open","head":{"ref":"work","repo":{"full_name":"x/shop"}}})]; }
        let get = |u: &str, x: Option<&Value>| fetch(&f, u, x, false);
        let change = |u: &str, x: Option<&Value>| fetch(&f, u, x, true);
        let all = b.a.github_issues_by(&b.project, (&get, &change)).unwrap();
        assert_eq!(all.as_array().unwrap().iter().map(|r| (r["key"].as_str().unwrap(), r["fields"]["state"].as_str().unwrap(), r["url"].as_str().unwrap())).collect::<Vec<_>>(), [("", "open", "https://github.com/o/shop/issues/1"), ("pr:work", "merged", "https://github.com/o/shop/pull/2")]);
        let p = b.a.turn_issue_by(&b.project, "1", "closed", (&get, &change)).unwrap();
        assert!(f.lock().unwrap().sent.is_empty());
        assert_eq!(carry(&b, &f, &p).unwrap()["updated"], 1);
        assert_eq!(f.lock().unwrap().sent, [("PATCH issues/1".into(), json!({"state":"closed"}))]);
        // Without a sign-in, a stop or the chosen repository nothing goes out.
        assert_eq!(b.a.sync_plan(&b.project, true, true, &[]), Err("GITHUB_KEY_MISSING"));
        assert_eq!(b.a.track_by(&b.project, "o/other", &json!({"changes":[]}), (&get, &change)), Err("SERVICE_ACTION_CHANGED"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(b.a.github_issues(&b.project).is_err());
    }
}
