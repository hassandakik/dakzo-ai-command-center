//! Compares how requests are understood and how project files are found with a
//! possible improvement, on fixed examples and on the owner's own corrections.
//! A better version is only suggested; the owner accepts it. What is allowed,
//! and what needs approval, is no part of this and cannot be learned.
use super::{files::{self, Hit}, progress, routing, store::{self, R}, Assistant};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::{Duration, Instant}};

/// First word of a request and the mode the owner wants for it.
pub(super) type Words = BTreeMap<String, String>;
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy { pub words: Words, pub finder: u8 }
impl Default for Policy { fn default() -> Self { Self { words: Words::new(), finder: 2 } } }

const POLICY: &str = "tuning_policy";
const REPORT: &str = "tuning_report";
/// So many corrections of one word are needed before it says anything.
const ENOUGH: usize = 2;
const DAY: i64 = 86_400_000;

pub(super) fn policy(db: &Connection) -> Policy {
    let p: Policy = store::setting(db, POLICY).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    // Anything else in the stored text falls back to the built-in behaviour.
    if (1..=2).contains(&p.finder) && p.words.len() <= 50 && p.words.values().all(|m| ["ask", "plan", "execute", "review"].contains(&m.as_str())) { p } else { Policy::default() }
}
fn put(db: &Connection, key: &str, value: &str) -> R<()> { store::exec(db, "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key, &value]).map(|_| ()) }
fn digest(v: &impl Serialize) -> String { files::sha(serde_json::to_string(v).unwrap_or_default().as_bytes()) }

struct Asked { text: String, project: bool, want: String, corrected: bool }
/// Requests in Automatic mode. One repeated in another mode is a correction;
/// one that was left as it was counts for the mode that was chosen.
fn asked(db: &Connection) -> R<Vec<Asked>> {
    let rows = store::rows(db, "WITH auto AS (SELECT DISTINCT run_id FROM activities WHERE title LIKE 'Automatic mode chose %')
        SELECT u.content AS text,c.project_id IS NOT NULL AS project,r.mode AS chosen,
        (SELECT r2.mode FROM runs r2 JOIN messages m2 ON m2.id=r2.message_id WHERE m2.parent_id=u.id AND r2.created_ms>=r.created_ms AND r2.id<>r.id AND r2.id NOT IN(SELECT run_id FROM auto) AND r2.mode<>'auto' ORDER BY r2.created_ms DESC,r2.rowid DESC LIMIT 1) AS later
        FROM runs r JOIN auto ON auto.run_id=r.id JOIN messages m ON m.id=r.message_id JOIN messages u ON u.id=m.parent_id JOIN conversations c ON c.id=r.conversation_id
        WHERE r.status='completed' OR later IS NOT NULL ORDER BY r.created_ms DESC,r.rowid DESC LIMIT 300", &[])?;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_owned();
    Ok(rows.iter().map(|r| { let (chosen, later) = (s(r, "chosen"), s(r, "later")); let corrected = !later.is_empty() && later != chosen; Asked { text: s(r, "text"), project: r["project"] == 1, want: if later.is_empty() { chosen } else { later }, corrected } }).collect())
}
fn understood(cases: &[Asked], words: &Words) -> usize { cases.iter().filter(|c| routing::choose(&c.text, c.project, words).0 == c.want).count() }

/// Looks for one word that the owner keeps correcting to the same mode.
fn routing_idea(cases: &[Asked], now: &Policy) -> Option<Value> {
    let mut found: BTreeMap<String, Vec<&Asked>> = BTreeMap::new();
    for c in cases.iter().filter(|c| c.corrected && routing::choose(&c.text, c.project, &now.words).0 != c.want) { if let Some(w) = routing::leading(&c.text) { found.entry(w).or_default().push(c) } }
    let (own, fixed) = (understood(cases, &now.words), routing::fixed(&now.words));
    found.into_iter().filter(|(_, v)| v.len() >= ENOUGH && v.iter().all(|c| c.want == v[0].want)).filter_map(|(word, v)| {
        let mut next = now.clone();
        next.words.insert(word.clone(), v[0].want.clone());
        let (own_after, fixed_after) = (understood(cases, &next.words), routing::fixed(&next.words));
        // It must help the owner's requests and may not harm a single fixed example.
        (own_after > own && fixed_after.0 >= fixed.0).then(|| json!({"kind":"routing","word":word,"mode":v[0].want,"own":[own,own_after,cases.len()],"fixed":[fixed.0,fixed_after.0,fixed.1],
            "examples":v.iter().take(3).map(|c| files::clip(&super::redact::redact(&c.text), 120)).collect::<Vec<_>>(),"next":next}))
    }).max_by_key(|p| p["own"][1].as_u64())
}

pub(super) fn keywords(text: &str) -> Vec<String> {
    let mut words: Vec<String> = text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| w.chars().count() > 3).map(str::to_lowercase)
        .filter(|w| !["this", "that", "what", "with", "from", "have", "does", "where", "which", "when", "there", "please", "about", "file", "files", "project", "code"].contains(&w.as_str())).collect();
    words.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()).then(a.cmp(b)));
    words.dedup();
    words
}
/// Lines that fit a request. Version 1 takes the first matches of each word;
/// version 2 reads everything and prefers files with more and rarer words.
pub(super) fn find(version: u8, all_files: super::picked::Files, words: &[String]) -> R<(Vec<Hit>, usize)> {
    if version == 1 {
        let words = &words[..words.len().min(4)];
        let mut out: Vec<Vec<Hit>> = words.iter().map(|_| Vec::new()).collect();
        let read = all_files(words, &mut |path, text| for (i, line) in text.lines().enumerate() {
            let low = line.to_lowercase();
            for (n, w) in words.iter().enumerate() { if out[n].len() < 12 && low.contains(w.as_str()) { out[n].push(Hit { path: path.into(), line: i + 1, text: line.trim().chars().take(200).collect() }) } }
        })?;
        return Ok((out.into_iter().flatten().collect(), read));
    }
    let words = &words[..words.len().min(8)];
    let mut all: Vec<(String, Vec<usize>, Vec<Hit>)> = Vec::new();
    let read = all_files(words, &mut |path, text| {
        let name = path.to_lowercase();
        let mut count = vec![0; words.len()];
        let mut lines: Vec<(usize, Hit)> = Vec::new();
        for (n, w) in words.iter().enumerate() { if name.contains(w.as_str()) { count[n] += 3 } }
        for (i, line) in text.lines().enumerate() {
            let low = line.to_lowercase();
            let mut here = 0;
            for (n, w) in words.iter().enumerate() { if low.contains(w.as_str()) { count[n] += 1; here += 1 } }
            if here > 0 && lines.len() < 200 { lines.push((here, Hit { path: path.into(), line: i + 1, text: line.trim().chars().take(200).collect() })) }
        }
        if count.iter().any(|c| *c > 0) {
            lines.sort_by_key(|(here, h)| (std::cmp::Reverse(*here), h.line));
            lines.truncate(5);
            if lines.is_empty() { lines.push((0, Hit { path: path.into(), line: 1, text: text.lines().next().unwrap_or("").trim().chars().take(200).collect() })) }
            all.push((path.into(), count, lines.into_iter().map(|(_, h)| h).collect()));
        }
    })?;
    let rare: Vec<f64> = (0..words.len()).map(|n| (1.0 + read as f64 / (1 + all.iter().filter(|a| a.1[n] > 0).count()) as f64).ln()).collect();
    let score = |c: &[usize]| c.iter().zip(&rare).map(|(c, r)| if *c == 0 { 0.0 } else { r * (1.0 + (*c as f64).ln()) }).sum::<f64>();
    all.sort_by(|a, b| score(&b.1).total_cmp(&score(&a.1)).then(a.0.cmp(&b.0)));
    // A file that shares one common word with the question has little to do with it.
    let least = all.first().map_or(0.0, |a| score(&a.1) * 0.4);
    all.retain(|a| score(&a.1) >= least);
    Ok((all.into_iter().take(8).flat_map(|a| a.2).collect(), read))
}
struct Searched { text: String, root: String, files: Vec<String>, ms: i64 }
/// Requests that led to edits: a good search finds one of the edited files.
fn searched(db: &Connection) -> R<Vec<Searched>> {
    let rows = store::rows(db, "SELECT u.content AS text,p.path AS root,json_group_array(DISTINCT e.path) AS files,r.created_ms AS ms FROM edits e JOIN runs r ON r.id=e.run_id JOIN messages m ON m.id=r.message_id JOIN messages u ON u.id=m.parent_id JOIN projects p ON p.id=e.project_id WHERE e.state='applied' AND e.before_sha256 IS NOT NULL AND p.archived=0 GROUP BY r.id ORDER BY MAX(e.created_ms) DESC LIMIT 12", &[])?;
    Ok(rows.iter().map(|r| Searched { text: r["text"].as_str().unwrap_or("").into(), root: r["root"].as_str().unwrap_or("").into(), files: r["files"].as_str().and_then(|f| serde_json::from_str(f).ok()).unwrap_or_default(), ms: r["ms"].as_i64().unwrap_or(0) }).collect())
}
/// How many requests each version answers with an edited file, out of how many,
/// and how many of those were judged on the files as they were when the
/// question was asked. Without a Git history from then, today's files are used.
fn finders(cases: &[Searched], stop: &dyn Fn() -> bool) -> R<[usize; 4]> {
    let mut out = [0; 4];
    for c in cases {
        let (words, Ok(root)) = (keywords(&c.text), files::root(&c.root)) else { continue };
        if words.is_empty() { continue }
        let began = Instant::now();
        let late = || stop() || began.elapsed() > Duration::from_secs(5);
        let then = super::past::at(&root, c.ms, &late);
        let (mut texts, mut size) = (Vec::new(), 0usize);
        let mut keep = |p: &str, t: &str| { size += t.len(); if size < 64 << 20 { texts.push((p.to_owned(), t.to_owned())) } };
        // A project too large to read in time says nothing about either version.
        let read = match &then { Some(commit) => super::past::each(&root, commit, &late, &mut keep), None => files::each_text(&root, &late, &mut keep) };
        if stop() { return Err("CANCELLED") }
        if read.is_err() || size >= 64 << 20 || then.is_some() && !texts.iter().any(|t| c.files.contains(&t.0)) { continue }
        let all: super::picked::Files = &|_, each| { for (p, t) in &texts { each(p, t) } Ok(texts.len()) };
        let good = |v: u8| find(v, all, &words).map(|r| usize::from(r.0.iter().any(|h| c.files.contains(&h.path))));
        out[0] += good(1)?;
        out[1] += good(2)?;
        out[2] += 1;
        out[3] += usize::from(then.is_some());
    }
    Ok(out)
}

impl Assistant {
    /// Runs the comparison and keeps the result for the page.
    fn compare(&self, now: i64) -> R<Value> {
        let (policy, cases, edits, refused) = { let db = self.inner.db()?; (policy(&db), asked(&db)?, searched(&db)?, declined(&db)) };
        let stop = || (self.inner.fence)().is_err();
        let found = finders(&edits, &stop)?;
        let mut ideas: Vec<Value> = routing_idea(&cases, &policy).into_iter().collect();
        let (mine, other) = if policy.finder == 1 { (found[0], found[1]) } else { (found[1], found[0]) };
        if found[2] >= 3 && other > mine { ideas.push(json!({"kind":"finder","own":[mine,other,found[2]],"next":Policy { finder: 3 - policy.finder, ..policy.clone() }})) }
        // What the owner accepted earlier is judged by the tasks after it.
        let (tasks, marks) = { let db = self.inner.db()?; progress::version(&db, now)?; (progress::all(&db)?, progress::marks(&db)) };
        for m in marks.iter().rev() {
            let (what, value, old) = (m["what"].as_str().unwrap_or(""), m["value"].as_str().unwrap_or(""), serde_json::from_value::<Policy>(m["before"].clone()).unwrap_or_default());
            let mut next = policy.clone();
            match what {
                "finder" if policy.finder.to_string() == value => next.finder = old.finder,
                "routing" if policy.words.contains_key(value) => match old.words.get(value) { Some(mode) => { next.words.insert(value.into(), mode.clone()); } None => { next.words.remove(value); } },
                _ => continue,
            }
            let (verdict, count) = progress::around(&tasks, m["ms"].as_i64().unwrap_or(0));
            if verdict == "worse" && next != policy { ideas.push(json!({"kind":"back","what":what,"word":value,"tasks":count,"next":next})); break }
        }
        for i in &mut ideas { i["base"] = digest(&policy).into(); i["id"] = digest(&json!([i["kind"], i["next"]])).into() }
        ideas.retain(|i| !refused.iter().any(|r| i["id"] == r.as_str()));
        let fixed = routing::fixed(&policy.words);
        let report = json!({"at_ms":now,"routing":{"own":[understood(&cases, &policy.words),cases.len()],"corrected":cases.iter().filter(|c| c.corrected).count(),"fixed":[fixed.0,fixed.1]},"finder":{"own":[mine,found[2]],"then":found[3]},"context":super::picked::measure(policy.finder, 4000)?,"progress":progress::report(&*self.inner.db()?, &tasks)?,"ideas":ideas});
        put(&*self.inner.db()?, REPORT, &report.to_string())?;
        Ok(report)
    }
    pub(super) fn tuning(&self, run: bool) -> R<Value> {
        if run { self.compare(store::now_ms())?; }
        let db = self.inner.db()?;
        let report: Value = store::setting(&db, REPORT).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        Ok(json!({"policy":policy(&db),"report":report}))
    }
    /// Takes over exactly the suggestion that was shown, or refuses it for good.
    pub(super) fn decide_tuning(&self, id: &str, accept: bool) -> R<Value> {
        let db = self.inner.db()?;
        let mut report: Value = store::setting(&db, REPORT).and_then(|t| serde_json::from_str(&t).ok()).ok_or("TUNING_NOT_OFFERED")?;
        let idea = report["ideas"].as_array().into_iter().flatten().find(|i| i["id"] == id).cloned().ok_or("TUNING_NOT_OFFERED")?;
        if accept {
            if idea["base"] != digest(&policy(&db)).as_str() { return Err("TUNING_NOT_OFFERED") }
            let next: Policy = serde_json::from_value(idea["next"].clone()).map_err(|_| "TUNING_NOT_OFFERED")?;
            let was = policy(&db);
            put(&db, POLICY, &serde_json::to_string(&next).map_err(|_| "TUNING_NOT_OFFERED")?)?;
            let kind = idea["kind"].as_str().unwrap_or("");
            // Later tasks show whether it was a good idea.
            progress::mark(&db, kind, &match kind { "finder" => next.finder.to_string(), "back" => idea["what"].as_str().unwrap_or("").to_owned(), _ => idea["word"].as_str().unwrap_or("").to_owned() }, serde_json::to_value(&was).unwrap_or_default(), store::now_ms())?;
            // What did harm is not suggested again.
            if kind == "back" { let mut all = declined(&db); all.push(digest(&json!([idea["what"], was]))); put(&db, "tuning_declined", &json!(all).to_string())?; }
            // The other suggestions were measured against the old version.
            report["ideas"] = json!([]);
        } else {
            let mut all = declined(&db);
            all.push(id.into());
            let from = all.len().saturating_sub(100);
            put(&db, "tuning_declined", &json!(all[from..]).to_string())?;
            if let Some(list) = report["ideas"].as_array_mut() { list.retain(|i| i["id"] != id) }
        }
        put(&db, REPORT, &report.to_string())?;
        Ok(Value::Null)
    }
    pub(super) fn forget_word(&self, word: &str) -> R<Value> {
        let db = self.inner.db()?;
        let mut p = policy(&db);
        p.words.remove(word).ok_or("NOT_FOUND")?;
        put(&db, POLICY, &serde_json::to_string(&p).map_err(|_| "NOT_FOUND")?)?;
        Ok(Value::Null)
    }
    /// Once a day, while nothing else is waiting.
    pub(super) fn tune_if_due(&self, now: i64) -> R<()> {
        let old: Value = { let db = self.inner.db()?; store::setting(&db, REPORT).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null) };
        if old["at_ms"].as_i64().is_some_and(|at| now - at < DAY && at <= now) { return Ok(()) }
        let new = self.compare(now)?;
        let fresh = new["ideas"].as_array().into_iter().flatten().any(|i| !old["ideas"].as_array().into_iter().flatten().any(|o| o["id"] == i["id"]));
        if fresh { store::notify(&*self.inner.db()?, "info", "DAKZO suggests an improvement", "Nothing changes until you accept it in Settings.", None)? }
        Ok(())
    }
}
fn declined(db: &Connection) -> Vec<String> { store::setting(db, "tuning_declined").and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    fn ask(b: &Bench, n: usize, text: &str, chosen: &str, later: Option<&str>) {
        let p = &b.project;
        b.sql(&format!("INSERT INTO conversations(id,project_id,title,created_ms,updated_ms) VALUES('c{n}','{p}','T',1,1);
            INSERT INTO messages(id,conversation_id,role,content,status,created_ms) VALUES('u{n}','c{n}','user','{text}','done',1);
            INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('a{n}','c{n}','u{n}','assistant','x','done',2);
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms) VALUES('r{n}','c{n}','a{n}','{chosen}','q','completed',{n}0);
            INSERT INTO activities(run_id,kind,tool,title,status,started_ms) VALUES('r{n}','understand','DAKZO','Automatic mode chose X','done',1);"));
        if let Some(m) = later { b.sql(&format!("INSERT INTO messages(id,conversation_id,parent_id,role,content,status,created_ms) VALUES('b{n}','c{n}','u{n}','assistant','x','done',3);
            INSERT INTO runs(id,conversation_id,message_id,mode,model,status,created_ms) VALUES('s{n}','c{n}','b{n}','{m}','q','completed',{n}5);")) }
    }
    #[test]
    fn repeated_corrections_become_a_suggestion_that_only_the_owner_can_accept() {
        let b = Bench::new();
        let run = || b.call(json!({"op":"tuning","run":true})).unwrap();
        ask(&b, 1, "Polish the start page", "ask", Some("execute"));
        assert_eq!(run()["report"]["ideas"], json!([]), "one correction is not enough");
        ask(&b, 2, "Please polish the footer", "ask", Some("execute"));
        // Contradicting corrections say nothing.
        ask(&b, 3, "Sketch a page", "ask", Some("plan"));
        ask(&b, 4, "Sketch a form", "ask", Some("execute"));
        // Two wishes that would break fixed examples are not suggested.
        ask(&b, 5, "Explain the login", "ask", Some("execute"));
        ask(&b, 6, "Explain the footer", "ask", Some("execute"));
        ask(&b, 7, "Hello", "ask", None);
        let r = run()["report"].clone();
        let i = &r["ideas"][0];
        assert_eq!((r["ideas"].as_array().unwrap().len(), i["word"].clone(), i["mode"].clone(), i["own"].clone()), (1, json!("polish"), json!("execute"), json!([1, 3, 7])));
        assert_eq!(i["fixed"][0], i["fixed"][1]);
        assert_eq!(policy(&b.a.inner.db().unwrap()), Policy::default(), "nothing changes by itself");
        // The policy cannot be written through the ordinary settings or with an invented suggestion.
        assert_eq!(b.call(json!({"op":"save_setting","key":"tuning_policy","value":"{}"})), Err("SETTING_REJECTED"));
        assert_eq!(b.call(json!({"op":"decide_tuning","id":"x","accept":true})), Err("TUNING_NOT_OFFERED"));
        b.call(json!({"op":"decide_tuning","id":i["id"],"accept":true})).unwrap();
        assert_eq!(b.call(json!({"op":"decide_tuning","id":i["id"],"accept":true})), Err("TUNING_NOT_OFFERED"));
        let words = policy(&b.a.inner.db().unwrap()).words;
        assert_eq!(routing::choose("Could you polish the menu?", true, &words).0, "execute");
        // Learned words never reach past what was forbidden or is not connected.
        assert_eq!(routing::choose("Polish nothing, do not change anything", true, &words).0, "ask");
        assert_eq!(routing::choose("Polish the menu", false, &words).0, "ask");
        assert!(!b.call(json!({"op":"bootstrap"})).unwrap()["settings"].to_string().contains("tuning"));
        b.call(json!({"op":"forget_word","word":"polish"})).unwrap();
        let again = run()["report"]["ideas"][0]["id"].clone();
        b.call(json!({"op":"decide_tuning","id":again,"accept":false})).unwrap();
        assert_eq!(run()["report"]["ideas"], json!([]), "a refused suggestion does not return");
        // A damaged policy falls back to the built-in rules.
        put(&b.a.inner.db().unwrap(), POLICY, r#"{"words":{"hello":"root"},"finder":2}"#).unwrap();
        assert_eq!(policy(&b.a.inner.db().unwrap()), Policy::default());
    }
    #[test]
    fn search_versions_are_compared_on_files_that_were_really_edited() {
        let b = Bench::new();
        let root = b.dir.join("project");
        for d in ["a", "z"] { std::fs::create_dir_all(root.join(d)).unwrap() }
        for n in 0..20 { std::fs::write(root.join(format!("a/{n:02}.js")), "// checkout page\n// checkout total\n").unwrap() }
        std::fs::write(root.join("z/zones.js"), "export const rounding = 2;\n// checkout total uses rounding\n").unwrap();
        let words = keywords("Fix the rounding of the checkout total");
        assert_eq!(words, ["checkout", "rounding", "total"]);
        let read: super::super::picked::Files = &|_, each| files::each_text(&root, &|| false, each);
        let first = |v: u8| find(v, read, &words).unwrap().0;
        assert_eq!(first(2)[0].path, "z/zones.js");
        for n in 1..=3 {
            ask(&b, n, "Fix the checkout total", "execute", None);
            b.sql(&format!("INSERT INTO edits(id,run_id,project_id,path,before_sha256,after_sha256,diff,state,created_ms) VALUES('e{n}','r{n}','{}','z/zones.js','x','y','','applied',1);", b.project));
        }
        b.sql(r#"INSERT INTO settings VALUES('tuning_policy','{"words":{},"finder":1}');"#);
        std::fs::write(root.join("z/zones.js"), "// checkout total\n// checkout total\n// checkout total\n").unwrap();
        let r = b.call(json!({"op":"tuning","run":true})).unwrap()["report"].clone();
        assert_eq!((r["ideas"][0]["kind"].clone(), r["ideas"][0]["own"].clone()), (json!("finder"), json!([0, 3, 3])));
        b.call(json!({"op":"decide_tuning","id":r["ideas"][0]["id"],"accept":true})).unwrap();
        assert_eq!(policy(&b.a.inner.db().unwrap()).finder, 2);
        // Announced once a day at most, and only when it is new.
        let count = || b.a.inner.db().unwrap().query_row("SELECT count(*) FROM notifications WHERE title='DAKZO suggests an improvement'", [], |r| r.get::<_, i64>(0)).unwrap();
        b.sql(r#"UPDATE settings SET value='{"words":{},"finder":1}' WHERE key='tuning_policy'; DELETE FROM settings WHERE key='tuning_report';"#);
        let now = store::now_ms();
        for at in [now, now + 1000, now + DAY + 1] { b.a.tune_if_due(at).unwrap() }
        assert_eq!(count(), 1);
    }
    #[test]
    fn search_is_judged_on_the_files_as_they_were_when_the_question_was_asked() {
        let b = Bench::new();
        let root = b.dir.join("project");
        let git = |day: &str, args: &[&str]| { let o = std::process::Command::new("git").arg("-C").arg(&root).args(["-c", "user.name=T", "-c", "user.email=t@localhost", "-c", "commit.gpgsign=false"]).args(args).env("GIT_COMMITTER_DATE", day).env("GIT_AUTHOR_DATE", day).output().unwrap(); assert!(o.status.success(), "{args:?}"); };
        if !root.join(".git").exists() { git("", &["init", "-qb", "main"]) }
        let write = |p: &str, t: &str| { let f = root.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap() };
        write("src/zones.js", "// the freight table of all zones\n"); write("src/.env", "freight=1\n"); write("node_modules/x.js", "freight\n");
        git("2030-01-01T10:00:00Z", &["add", "-Af"]); git("2030-01-01T10:00:00Z", &["commit", "-qm", "1"]);
        // Today the words stand somewhere else, so today's files would say the opposite.
        write("src/zones.js", "// moved\n"); write("src/other.js", "// the freight table of all zones\n");
        git("2030-02-01T10:00:00Z", &["add", "-Af"]); git("2030-02-01T10:00:00Z", &["commit", "-qm", "2"]);
        let (then, now) = (1_894_000_000_000i64, 1_897_000_000_000i64);
        let case = |ms| Searched { text: "Fix the freight table".into(), root: root.display().to_string(), files: vec!["src/zones.js".into()], ms };
        assert_eq!(finders(&[case(then)], &|| false).unwrap(), [1, 1, 1, 1]);
        assert_eq!(finders(&[case(now)], &|| false).unwrap(), [0, 0, 1, 1]);
        // Before the first commit there is nothing to look back at: today's files, and it says so.
        assert_eq!(finders(&[case(1_000_000_000_000)], &|| false).unwrap(), [0, 0, 1, 0]);
        let commit = super::super::past::at(&root, then, &|| false).unwrap();
        let mut names = Vec::new();
        super::super::past::each(&root, &commit, &|| false, &mut |p, _| names.push(p.to_owned())).unwrap();
        assert!(names.contains(&"src/zones.js".to_owned()) && !names.iter().any(|n| n.contains(".env") || n.contains("node_modules")), "{names:?}");
        assert_eq!(std::fs::read_to_string(root.join("src/zones.js")).unwrap(), "// moved\n", "the folder is untouched");
    }
}
