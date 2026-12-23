//! What a generated system must show before the owner accepts it: numbered
//! requirements, each proven by named tests, an architecture review, test
//! results, a security check and proven business rules. Everything belongs to
//! one commit; a later commit or a changed requirement makes it outdated.
//! DAKZO reads test reports and never runs project code for this.
use super::{tryout, files, store::{self, R}, web, Assistant};
use quick_xml::events::Event;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet}, path::Path, time::SystemTime};

const POINTS: [&str; 4] = ["structure", "data", "failures", "services"];

#[derive(Deserialize)]
#[serde(tag = "step", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Step {
    Look {},
    /// A new requirement without a number, or a changed one with it.
    Require { id: Option<String>, text: String, rule: bool },
    Retire { id: String },
    NoRules { on: bool },
    Review { notes: BTreeMap<String, String>, sound: bool },
    Report { path: String },
    Security {},
    /// `seal` names exactly what the owner saw.
    Accept { seal: String },
}

struct Delivery { next: i64, requirements: Vec<Value>, evidence: Value, accepted: Value }
fn load(db: &Connection, project: &str) -> R<Delivery> {
    let row = store::rows(db, "SELECT * FROM deliveries WHERE project_id=?1", &[&project])?.pop().unwrap_or(Value::Null);
    let part = |k: &str| row[k].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or(Value::Null);
    Ok(Delivery { next: row["next_number"].as_i64().unwrap_or(1), requirements: part("requirements").as_array().cloned().unwrap_or_default(), evidence: Some(part("evidence")).filter(Value::is_object).unwrap_or_else(|| json!({})), accepted: part("accepted") })
}
fn save(db: &Connection, project: &str, d: &Delivery) -> R<()> {
    let accepted = (!d.accepted.is_null()).then(|| d.accepted.to_string());
    store::exec(db, "INSERT INTO deliveries VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(project_id) DO UPDATE SET next_number=?2,requirements=?3,evidence=?4,accepted=?5,updated_ms=?6", &[&project, &d.next, &json!(d.requirements).to_string(), &d.evidence.to_string(), &accepted, &store::now_ms()]).map(|_| ())
}
fn active(d: &Delivery) -> Vec<&Value> { d.requirements.iter().filter(|r| r["retired"] != true).collect() }
fn wanted(d: &Delivery) -> String { files::sha(json!(active(d)).to_string().as_bytes()) }

/// The requirement a test proves: `REQ-012` or `req_012` in its name, and
/// whether it shows the forbidden case: `REQ-012-REFUSED`.
pub(super) fn proves(name: &str) -> Vec<(String, bool)> {
    let low = name.to_ascii_lowercase();
    low.match_indices("req").filter_map(|(at, _)| {
        if low[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()) { return None }
        let rest = &low[at + 3..];
        let rest = rest.strip_prefix(['-', '_']).unwrap_or(rest);
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let number: u32 = rest[..digits].parse().ok()?;
        Some((format!("REQ-{number:03}"), rest[digits..].trim_start_matches(['-', '_', ' ']).starts_with("refused")))
    }).collect()
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Case { pub name: String, pub outcome: &'static str }
/// The JUnit form nearly every test tool can write.
pub(super) fn junit(text: &str) -> R<Vec<Case>> {
    const BAD: &str = "DELIVERY_REPORT_UNREADABLE";
    let mut reader = quick_xml::Reader::from_reader(text.as_bytes());
    let (mut cases, mut open, mut suite, mut depth) = (Vec::<Case>::new(), false, false, 0i32);
    loop {
        let event = reader.read_event().map_err(|_| BAD)?;
        let (e, empty) = match &event {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => { depth -= 1; if e.local_name().as_ref() == "testcase" { open = false } continue }
            Event::Eof => break,
            _ => continue,
        };
        match e.local_name().as_ref() {
            "testsuites" | "testsuite" => suite = true,
            _ if !suite => return Err(BAD),
            "testcase" => {
                let get = |k: &str| e.try_get_attribute(k).ok().flatten().map(|a| a.value.into_owned()).unwrap_or_default();
                cases.push(Case { name: files::clip(format!("{} {}", get("classname"), get("name")).trim(), 300), outcome: "passed" });
                open = !empty;
            }
            "failure" | "error" if open => if let Some(c) = cases.last_mut() { c.outcome = "failed" },
            "skipped" if open => if let Some(c) = cases.last_mut().filter(|c| c.outcome == "passed") { c.outcome = "skipped" },
            // Something broke outside a single test.
            "error" => cases.push(Case { name: "error outside a test".into(), outcome: "failed" }),
            _ => {}
        }
        if !empty { depth += 1 }
    }
    if !suite || depth != 0 { Err(BAD) } else { Ok(cases) }
}

fn git(root: &Path, args: &[&str]) -> R<String> { let g = files::git(root, args, false, &|| false)?; if g.ok { Ok(g.text) } else { Err("DELIVERY_NEEDS_GIT") } }
/// The commit everything is about. Work that is not committed proves nothing;
/// only test reports may lie around.
fn commit(root: &Path) -> R<String> {
    let head = git(root, &["rev-parse", "--verify", "HEAD"])?;
    for line in git(root, &["status", "--porcelain", "--untracked-files=all"])?.lines() {
        let report = line.strip_prefix("?? ").filter(|p| p.to_ascii_lowercase().ends_with(".xml")).is_some_and(|p| files::read_text(root, p).is_ok_and(|t| junit(&t).is_ok()));
        if !report { return Err("DELIVERY_UNCOMMITTED") }
    }
    Ok(head)
}
/// The tests of a report, when they ran, and a sum of what was read. `sandbox`
/// means the last test run in the sandbox instead of a file.
fn cases(root: &Path, path: &str) -> R<(Vec<Case>, i64, String)> {
    if path == tryout::REPORT { return tryout::last(root).ok_or("SANDBOX_NO_REPORT") }
    let text = files::read_text(root, path)?;
    let all = junit(&text)?;
    let ms = std::fs::metadata(files::resolve(root, path)?).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64);
    Ok((all, ms, files::sha(text.as_bytes())))
}
/// Passed tests and names of failed ones from a report written after `since`.
pub(super) fn tested(root: &Path, path: &str, since: i64) -> R<(usize, Vec<String>)> {
    let (cases, written, _) = cases(root, path)?;
    if written < since { return Err("PROPOSAL_REPORT_OLD") }
    Ok((cases.iter().filter(|c| c.outcome == "passed").count(), cases.into_iter().filter(|c| c.outcome == "failed").map(|c| c.name).collect()))
}
/// Every test of a newer report that ran, and whether it passed.
pub(super) fn results(root: &Path, path: &str, since: i64) -> R<Vec<(String, bool)>> {
    tested(root, path, since)?;
    Ok(cases(root, path)?.0.into_iter().filter(|c| c.outcome == "passed" || c.outcome == "failed").map(|c| (c.name, c.outcome == "passed")).collect())
}
/// Names of all passed tests of a newer report in which none failed.
pub(super) fn names(root: &Path, path: &str, since: i64) -> R<Vec<String>> {
    let (passed, failed) = tested(root, path, since)?;
    if passed == 0 || !failed.is_empty() { return Err("REFACTOR_TESTS_FAILED") }
    Ok(cases(root, path)?.0.into_iter().filter(|c| c.outcome == "passed").map(|c| c.name).collect())
}
/// All requirements with the result of the last test report that was read.
pub(super) fn register(db: &Connection, project: &str) -> R<Vec<Value>> { let d = load(db, project)?; Ok(judge(&d, "", &Value::Null).0) }
/// Whether one named test passed in a report written after `since`.
pub(super) fn outcome(root: &Path, path: &str, since: i64, test: &str) -> R<Option<bool>> {
    tested(root, path, since)?;
    let all: Vec<_> = cases(root, path)?.0.into_iter().filter(|c| c.name == test || c.name.ends_with(&format!(" {test}"))).map(|c| c.outcome).collect();
    if all.is_empty() || all.iter().any(|o| *o != "passed" && *o != "failed") { return Ok(None) }
    Ok(Some(all.iter().all(|o| *o == "passed")))
}
/// True if no tracked file was changed after the report was written.
pub(super) fn fresh(root: &Path, path: &str) -> R<bool> {
    let time = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let at = if path == tryout::REPORT { SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(tryout::last(root).ok_or("SANDBOX_NO_REPORT")?.1.max(0) as u64) } else { time(&files::resolve(root, path)?) };
    let mut newer = vec![];
    let cut = files::walk(root, &|| false, &mut |name, full, _| { if name != path && time(full) > at { newer.push(name.to_owned()) } newer.len() < 200 })?;
    if cut || newer.len() >= 200 { return Ok(false) }
    if newer.is_empty() { return Ok(true) }
    let mut args = vec!["ls-files", "--"];
    args.extend(newer.iter().map(String::as_str));
    Ok(git(root, &args)?.is_empty())
}

/// Judges the six gates for one commit from what is recorded, nothing else.
fn judge(d: &Delivery, commit: &str, check: &Value) -> (Vec<Value>, Vec<Value>, String) {
    let (all, e) = (active(d), &d.evidence);
    let reqs = wanted(d);
    let current = |part: &Value| part["commit"] == commit && part["requirements"] == reqs.as_str();
    let state = |part: &Value, good: bool| if part.is_null() { "missing" } else if !current(part) { "stale" } else if good { "ok" } else { "failed" };
    let tests = &e["tests"];
    let mut found: BTreeMap<String, Vec<(&Value, bool)>> = BTreeMap::new();
    for c in tests["cases"].as_array().into_iter().flatten() { for (id, refused) in proves(c["name"].as_str().unwrap_or("")) { found.entry(id).or_default().push((c, refused)) } }
    let known: BTreeSet<&str> = all.iter().filter_map(|r| r["id"].as_str()).collect();
    let orphans: Vec<&String> = found.keys().filter(|id| !known.contains(id.as_str())).collect();
    let listed: Vec<Value> = d.requirements.iter().map(|r| {
        let mine = found.get(r["id"].as_str().unwrap_or("")).cloned().unwrap_or_default();
        let good = |refused: bool| mine.iter().any(|(c, f)| *f == refused && c["outcome"] == "passed");
        let result = if mine.iter().any(|(c, _)| c["outcome"] == "failed") { "failed" } else if good(false) { "passed" } else { "untested" };
        let mut r = r.clone();
        r["result"] = result.into();
        r["refused"] = good(true).into();
        r["tests"] = mine.iter().map(|(c, _)| (*c).clone()).collect();
        r
    }).collect();
    let live: Vec<&Value> = listed.iter().filter(|r| r["retired"] != true).collect();
    let traced = orphans.is_empty() && live.iter().all(|r| r["result"] == "passed");
    let rules: Vec<&&Value> = live.iter().filter(|r| r["rule"] == true).collect();
    let open: Vec<&Value> = { let put = check["ignored"].as_array().cloned().unwrap_or_default(); check["findings"].as_array().into_iter().flatten().filter(|f| f["level"] == "high" && !put.contains(&f["key"])).collect() };
    let gates = vec![
        json!({"id":"requirements","state":if all.is_empty() { "missing" } else { state(tests, traced) },"unknown":orphans}),
        json!({"id":"architecture","state":state(&e["review"], e["review"]["sound"] == true)}),
        json!({"id":"tests","state":state(tests, tests["failed"] == 0 && tests["passed"].as_i64() > Some(0))}),
        json!({"id":"security","state":if e["security"].is_null() { "missing" } else if e["security"]["commit"] != commit { "stale" } else if open.is_empty() && check["error"].is_null() && check["online_error"].is_null() { "ok" } else { "failed" },"open":open.len()}),
        json!({"id":"rules","state":if rules.is_empty() { if e["no_rules"] == true && !all.is_empty() { "ok" } else { "missing" } } else { state(tests, rules.iter().all(|r| r["result"] == "passed" && r["refused"] == true)) }}),
    ];
    let seal = files::sha(json!([commit, reqs, e, gates]).to_string().as_bytes());
    (listed, gates, seal)
}
fn ready(gates: &[Value]) -> bool { gates.iter().all(|g| g["state"] == "ok") }

impl Assistant {
    pub(super) fn delivery(&self, project: &str, step: Step) -> R<Value> {
        let root = self.project_root(project)?;
        let change = |edit: &mut dyn FnMut(&mut Delivery) -> R<()>| -> R<()> { let db = self.inner.db()?; let mut d = load(&db, project)?; edit(&mut d)?; save(&db, project, &d) };
        match step {
            Step::Look {} => {}
            Step::Require { id, text, rule } => {
                let text = text.trim().to_owned();
                if text.chars().count() < 5 || text.len() > 2000 || text.contains('\0') { return Err("DELIVERY_TEXT_REJECTED") }
                change(&mut |d| {
                    if rule { d.evidence["no_rules"] = false.into() }
                    match &id {
                        Some(id) => { let r = d.requirements.iter_mut().find(|r| r["id"] == id.as_str() && r["retired"] != true).ok_or("NOT_FOUND")?; r["text"] = json!(text); r["rule"] = rule.into(); }
                        None => {
                            if d.requirements.len() >= 500 { return Err("DELIVERY_TEXT_REJECTED") }
                            d.requirements.push(json!({"id":format!("REQ-{:03}", d.next),"text":text,"rule":rule,"retired":false}));
                            d.next += 1;
                        }
                    }
                    Ok(())
                })?
            }
            // A retired number stays taken, so old tests and notes never point at something else.
            Step::Retire { id } => change(&mut |d| { d.requirements.iter_mut().find(|r| r["id"] == id.as_str()).ok_or("NOT_FOUND")?["retired"] = true.into(); Ok(()) })?,
            Step::NoRules { on } => change(&mut |d| { if on && active(d).iter().any(|r| r["rule"] == true) { return Err("DELIVERY_HAS_RULES") } d.evidence["no_rules"] = on.into(); Ok(()) })?,
            Step::Review { notes, sound } => {
                if POINTS.iter().any(|p| notes.get(*p).is_none_or(|n| n.trim().chars().count() < 10 || n.len() > 4000)) || notes.len() != POINTS.len() { return Err("DELIVERY_REVIEW_INCOMPLETE") }
                let at = commit(&root)?;
                change(&mut |d| { d.evidence["review"] = json!({"commit":at,"requirements":wanted(d),"notes":notes,"sound":sound,"ms":store::now_ms()}); Ok(()) })?
            }
            Step::Report { path } => {
                let path = path.trim().replace('\\', "/");
                let (cases, _, sum) = cases(&root, &path)?;
                let at = commit(&root)?;
                if !fresh(&root, &path)? { return Err("DELIVERY_REPORT_OLD") }
                let count = |o: &str| cases.iter().filter(|c| c.outcome == o).count();
                let kept: Vec<Value> = cases.iter().filter(|c| !proves(&c.name).is_empty() || c.outcome == "failed").take(3000).map(|c| json!({"name":c.name,"outcome":c.outcome})).collect();
                change(&mut |d| { d.evidence["tests"] = json!({"commit":at,"requirements":wanted(d),"path":path,"sha256":sum,"passed":count("passed"),"failed":count("failed"),"skipped":count("skipped"),"cases":kept,"ms":store::now_ms()}); Ok(()) })?
            }
            Step::Security {} => {
                (self.inner.fence)()?;
                let at = commit(&root)?;
                self.check(project, false, &web::service)?;
                if commit(&root)? != at { return Err("DELIVERY_UNCOMMITTED") }
                change(&mut |d| { d.evidence["security"] = json!({"commit":at,"ms":store::now_ms()}); Ok(()) })?
            }
            Step::Accept { seal } => {
                (self.inner.fence)()?;
                let (at, check) = (commit(&root)?, self.check_state(project)?);
                change(&mut |d| {
                    let (_, gates, now) = judge(d, &at, &check);
                    if !ready(&gates) { return Err("DELIVERY_NOT_READY") }
                    if now != seal { return Err("DELIVERY_CHANGED") }
                    d.accepted = json!({"commit":at,"seal":now,"ms":store::now_ms()});
                    Ok(())
                })?
            }
        }
        let (at, check) = (commit(&root), self.check_state(project)?);
        let d = load(&*self.inner.db()?, project)?;
        let (requirements, gates, seal) = judge(&d, at.as_deref().unwrap_or(""), &check);
        let accepted = if d.accepted.is_null() { Value::Null } else { json!({"commit":d.accepted["commit"],"ms":d.accepted["ms"],"current":d.accepted["seal"] == seal.as_str() && ready(&gates)}) };
        let e = &d.evidence;
        Ok(json!({"requirements":requirements,"gates":gates,"ready":ready(&gates),"seal":seal,"commit":at.as_ref().ok(),"problem":at.err(),"accepted":accepted,"no_rules":e["no_rules"] == true,"review":e["review"],
            "report":if e["tests"].is_null() { Value::Null } else { json!({"path":e["tests"]["path"],"passed":e["tests"]["passed"],"failed":e["tests"]["failed"],"skipped":e["tests"]["skipped"],"ms":e["tests"]["ms"]}) }}))
    }
    /// A project with requirements reaches production only in the commit the owner accepted.
    pub(super) fn delivered(&self, project: &str, revision: &str) -> R<()> {
        let d = load(&*self.inner.db()?, project)?;
        if active(&d).is_empty() { return Ok(()) }
        let (_, gates, seal) = judge(&d, revision, &self.check_state(project)?);
        if d.accepted["commit"] == revision && d.accepted["seal"] == seal.as_str() && ready(&gates) { Ok(()) } else { Err("DELIVERY_NOT_ACCEPTED") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    use std::process::Command;
    struct Work(Bench);
    impl Work {
        fn new() -> Self {
            let w = Self(Bench::new());
            w.git(&["init", "-q", "-b", "main"]);
            w.write("app.js", "export const price = q => q * 2;\n");
            w.write("package-lock.json", "{\"packages\":{}}");
            w.commit();
            w
        }
        fn git(&self, args: &[&str]) { assert!(Command::new("git").current_dir(self.0.dir.join("project")).args(["-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]).args(args).status().unwrap().success()) }
        fn commit(&self) { self.git(&["add", "app.js", "package-lock.json"]); self.git(&["commit", "-q", "--allow-empty", "-m", "x"]) }
        fn write(&self, name: &str, text: &str) { std::fs::write(self.0.dir.join("project").join(name), text).unwrap() }
        fn report(&self, cases: &str) { std::thread::sleep(std::time::Duration::from_millis(15)); self.write("report.xml", &format!("<?xml version=\"1.0\"?><testsuites><testsuite name=\"s\">{cases}</testsuite></testsuites>")) }
        fn step(&self, v: Value) -> R<Value> { self.0.ask(json!({"do":"delivery","project_id":self.0.project,"work":v})) }
        fn review(&self) -> R<Value> { let n = "Looked at it in detail."; self.step(json!({"step":"review","sound":true,"notes":{"structure":n,"data":n,"failures":n,"services":n}})) }
        fn import(&self) -> R<Value> { self.step(json!({"step":"report","path":"report.xml"})) }
        fn all(&self) -> Value { self.review().unwrap(); self.import().unwrap(); self.step(json!({"step":"security"})).unwrap() }
    }
    const GOOD: &str = "<testcase name=\"REQ-001 doubles\"/><testcase classname=\"rules\" name=\"req_002_discount\"/><testcase name=\"REQ-002-REFUSED negative\"/>";
    fn gate(v: &Value, id: &str) -> String { v["gates"].as_array().unwrap().iter().find(|g| g["id"] == id).unwrap()["state"].as_str().unwrap().into() }
    fn ready_work() -> Work {
        let w = Work::new();
        w.step(json!({"step":"require","id":null,"text":"Prices are doubled","rule":false})).unwrap();
        w.step(json!({"step":"require","id":null,"text":"A discount is never negative","rule":true})).unwrap();
        w.report(GOOD);
        w
    }
    #[test]
    fn numbers_stay_and_every_gate_is_needed_before_acceptance() {
        let w = ready_work();
        let empty = w.step(json!({"step":"look"})).unwrap();
        for id in ["requirements", "architecture", "tests", "security", "rules"] { assert_eq!(gate(&empty, id), "missing") }
        assert_eq!(w.step(json!({"step":"accept","seal":empty["seal"]})), Err("DELIVERY_NOT_READY"));
        w.review().unwrap();
        w.import().unwrap();
        let v = w.step(json!({"step":"look"})).unwrap();
        assert_eq!((v["ready"].clone(), gate(&v, "security")), (json!(false), "missing".into()));
        let v = w.step(json!({"step":"security"})).unwrap();
        assert_eq!(v["ready"], true, "{v:#}");
        assert_eq!(w.step(json!({"step":"accept","seal":"other"})), Err("DELIVERY_CHANGED"));
        assert_eq!(w.step(json!({"step":"accept","seal":v["seal"]})).unwrap()["accepted"]["current"], true);
        // Retired numbers are never given out again, and a change makes everything outdated.
        w.step(json!({"step":"retire","id":"REQ-002"})).unwrap();
        let v = w.step(json!({"step":"require","id":null,"text":"Another one","rule":false})).unwrap();
        assert_eq!(v["requirements"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["REQ-001", "REQ-002", "REQ-003"]);
        assert_eq!((v["accepted"]["current"].clone(), gate(&v, "architecture"), gate(&v, "tests")), (json!(false), "stale".into(), "stale".into()));
        assert_eq!(w.step(json!({"step":"require","id":"REQ-002","text":"Back again","rule":false})), Err("NOT_FOUND"));
        // The old tests still name the retired requirement.
        w.import().unwrap();
        let v = w.step(json!({"step":"look"})).unwrap();
        assert_eq!((gate(&v, "requirements"), v["gates"][0]["unknown"].clone()), ("failed".into(), json!(["REQ-002"])));
    }
    #[test]
    fn failing_missing_and_one_sided_tests_close_their_gates() {
        let w = ready_work();
        w.all();
        let after = |cases: &str| { w.report(cases); w.import().unwrap() };
        let v = after(&GOOD.replace("<testcase name=\"REQ-002-REFUSED negative\"/>", ""));
        assert_eq!((gate(&v, "tests"), gate(&v, "rules"), gate(&v, "requirements")), ("ok".into(), "failed".into(), "ok".into()));
        let v = after(&GOOD.replace("<testcase name=\"REQ-001 doubles\"/>", "<testcase name=\"REQ-001 doubles\"><skipped/></testcase>"));
        assert_eq!((gate(&v, "tests"), gate(&v, "requirements")), ("ok".into(), "failed".into()));
        let v = after(&format!("{GOOD}<testcase name=\"other\"><failure>no</failure></testcase>"));
        assert_eq!((gate(&v, "tests"), gate(&v, "requirements")), ("failed".into(), "ok".into()));
        assert_eq!(gate(&after(""), "tests"), "failed");
        for bad in ["not xml", "<html><testcase name=\"REQ-001\"/></html>", "<testsuites><testsuite><testcase name=\"REQ-001\"/>"] { w.write("report.xml", bad); assert_eq!(w.import(), Err("DELIVERY_REPORT_UNREADABLE"), "{bad}") }
        assert_eq!(w.step(json!({"step":"no_rules","on":true})), Err("DELIVERY_HAS_RULES"));
        assert_eq!(w.step(json!({"step":"review","sound":true,"notes":{"structure":"ok"}})), Err("DELIVERY_REVIEW_INCOMPLETE"));
    }
    #[test]
    fn evidence_belongs_to_one_commit_and_security_to_the_newest_check() {
        let w = ready_work();
        let v = w.all();
        w.step(json!({"step":"accept","seal":v["seal"]})).unwrap();
        w.write("app.js", "const password = \"hunter2hunter2\";\n");
        assert_eq!(w.review(), Err("DELIVERY_UNCOMMITTED"));
        assert_eq!(w.step(json!({"step":"look"})).unwrap()["accepted"]["current"], false);
        w.commit();
        assert_eq!(w.import(), Err("DELIVERY_REPORT_OLD"));
        let v = w.step(json!({"step":"look"})).unwrap();
        for id in ["requirements", "architecture", "tests", "security", "rules"] { assert_eq!(gate(&v, id), "stale") }
        w.report(GOOD);
        let v = w.all();
        assert_eq!((gate(&v, "security"), v["ready"].clone()), ("failed".into(), json!(false)));
        // A project without Git has nothing to bind the evidence to.
        std::fs::rename(w.0.dir.join("project/.git"), w.0.dir.join("away")).unwrap();
        assert_eq!(w.review(), Err("DELIVERY_NEEDS_GIT"));
    }
    #[test]
    fn production_takes_only_the_accepted_commit() {
        let w = ready_work();
        let b = &w.0;
        let (staging, live) = (b.target("tea-a/srv-s", "staging"), b.target("tea-a/srv-p", "production"));
        b.deploy(&staging, "HEAD", json!({})).unwrap();
        assert_eq!(b.propose(&live, "HEAD", json!({})), Err("DELIVERY_NOT_ACCEPTED"));
        let v = w.all();
        assert_eq!(b.propose(&live, "HEAD", json!({})), Err("DELIVERY_NOT_ACCEPTED"));
        w.step(json!({"step":"accept","seal":v["seal"]})).unwrap();
        let waiting = b.propose(&live, "HEAD", json!({})).unwrap();
        // A requirement added after the question was asked closes the way again.
        w.step(json!({"step":"require","id":null,"text":"Something new","rule":false})).unwrap();
        assert_eq!(b.ask(json!({"do":"decide","id":waiting,"approve":true})), Err("DELIVERY_NOT_ACCEPTED"));
        w.step(json!({"step":"retire","id":"REQ-003"})).unwrap();
        assert_eq!(b.deploy(&live, "HEAD", json!({})).unwrap()["health"], "healthy");
    }
    #[test]
    fn test_names_point_at_requirements() {
        assert_eq!(proves("rules req_002_refused_negative"), [("REQ-002".to_owned(), true)]);
        assert_eq!(proves("REQ-1 and REQ-12"), [("REQ-001".to_owned(), false), ("REQ-012".to_owned(), false)]);
        assert!(proves("frequency requirements prereq-3 REQ-").is_empty());
    }
}
