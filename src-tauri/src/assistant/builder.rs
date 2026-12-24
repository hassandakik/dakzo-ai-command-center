//! A small application by dialogue: the owner says what it is for and may add
//! a table; a local model asks what is unclear; from the answers it drafts
//! rules, requirements, architecture and the path a user takes. The owner
//! corrects and approves that, sees every file before it is created, and the
//! work then runs as a roadmap with the usual approvals. It counts as built
//! only when a new test report covers every requirement and the owner has
//! walked each step of the user's path on that same commit.
use super::{delivery, documents, files, goals, redact::redact, scaffold, store::{self, R}, vault, work, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{collections::HashSet, sync::{LazyLock, Mutex}, time::Instant};

/// Dialogues a model is working on now; one recorded but missing here was cut off.
static BUSY: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
fn busy() -> std::sync::MutexGuard<'static, HashSet<String>> { BUSY.lock().unwrap_or_else(|e| e.into_inner()) }
const LONGEST: u64 = 15 * 60;
const REPORT: &str = "report.xml";

fn load(db: &Connection, id: &str) -> R<(String, Value)> {
    let mut r = store::row(db, "SELECT state,data FROM records WHERE id=?1 AND kind='build'", &[&id])?;
    work::unpack(&mut r, "data");
    Ok((r["state"].as_str().unwrap_or("").to_owned(), r["data"].take()))
}
fn put(db: &Connection, id: &str, state: &str, data: &Value) -> R<()> { store::one(db, "UPDATE records SET state=?2,data=?3,updated_ms=?4 WHERE id=?1 AND kind='build'", &[&id, &state, &data.to_string(), &store::now_ms()]) }
fn lines(v: &Value, most: usize, long: usize) -> Vec<String> { let mut known = std::collections::HashSet::new(); v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|t| files::clip(&redact(&t.split_whitespace().collect::<Vec<_>>().join(" ")), long)).filter(|t| t.chars().count() >= 5 && known.insert(t.to_lowercase())).take(most).collect() }
/// The first sheet of a spreadsheet as plain rows. The reader names every
/// cell (`B2=4`), so that an empty one keeps its place.
fn sheet(text: &str) -> String {
    let mut out = String::new();
    for line in text.trim_start().lines().skip(1).take_while(|l| !l.starts_with("--- Sheet ")) {
        let mut row: Vec<&str> = Vec::new();
        for (at, value) in line.split('\t').filter_map(|c| c.split_once('=')) {
            let n = at.bytes().take_while(u8::is_ascii_uppercase).fold(0usize, |n, b| n * 26 + usize::from(b - b'A') + 1);
            if !(1..=60).contains(&n) { continue }
            if row.len() < n { row.resize(n, "") }
            row[n - 1] = value;
        }
        out.push_str(&row.join("\t"));
        out.push('\n');
    }
    out
}
/// Column names, a few example rows and the number of rows of a table.
fn table(text: &str) -> R<Value> {
    let rows: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty() && !l.starts_with("--- ")).collect();
    let Some(head) = rows.first() else { return Ok(Value::Null) };
    let by = ['\t', ';', '|', ','].into_iter().max_by_key(|c| head.matches(*c).count()).unwrap_or(',');
    let cells = |l: &str| -> Vec<String> {
        let (mut out, mut cell, mut quoted) = (Vec::new(), String::new(), false);
        for c in l.chars() { if c == '"' { quoted = !quoted } else if c == by && !quoted { out.push(std::mem::take(&mut cell)) } else { cell.push(c) } }
        out.push(cell);
        out.iter().map(|c| files::clip(&redact(c.trim()), 80)).take(30).collect()
    };
    let columns = cells(head);
    if columns.iter().filter(|c| !c.is_empty()).count() < 2 { return Err("BUILD_TABLE_UNREADABLE") }
    Ok(json!({"columns":columns,"rows":rows.len() - 1,"sample":rows.iter().skip(1).take(3).map(|r| cells(r)).collect::<Vec<_>>()}))
}
/// What the owner said so far, short enough for a small model.
fn told(d: &Value) -> String {
    let mut s = format!("Wish: {}\n", files::clip(d["idea"].as_str().unwrap_or(""), 3000));
    if let Some(c) = d["table"]["columns"].as_array() { s.push_str(&format!("Table: {} rows, columns {}\nExample rows: {}\n", d["table"]["rows"], c.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "), d["table"]["sample"])) }
    for q in d["questions"].as_array().into_iter().flatten() { s.push_str(&format!("Question: {}\nAnswer: {}\n", q["question"].as_str().unwrap_or("Is there anything the application must never allow?"), files::clip(q["answer"].as_str().filter(|a| !a.is_empty()).unwrap_or(if q["question"].is_null() { "(nothing was named; invent no prohibition)" } else { "(decide yourself and say so)" }), 600))) }
    s
}

impl Inner {
    fn build_step(&self, id: &str) -> R<(&'static str, Value)> {
        let (state, mut d) = load(&*self.db()?, id)?;
        let (model, max) = self.writer(false)?;
        let began = Instant::now();
        let stop = || (self.fence)().err().or((began.elapsed().as_secs() > LONGEST).then_some("JOB_TOO_SLOW"));
        let (text, list) = (json!({"type":"string"}), json!({"type":"array","items":{"type":"string"}}));
        let next = if state == "asking" {
            let v = self.ask_model(&model, max, "You prepare a small web application. Ask only what changes the result and is not said yet: rules, limits, sums, who may do what. At most 5 short questions, each with up to 3 likely answers. Use the language of the wish.", &told(&d),
                &json!({"questions":{"type":"array","items":{"type":"object","properties":{"question":text,"options":list},"required":["question","options"]}}}), &stop)?;
            let mut all: Vec<Value> = v["questions"].as_array().into_iter().flatten().filter_map(|q| {
                let t = files::clip(&redact(q["question"].as_str()?.trim()), 300);
                (t.chars().count() > 4).then(|| json!({"question":t,"options":q["options"].as_array().into_iter().flatten().filter_map(|o| o.as_str().map(|o| files::clip(&redact(o.trim()), 120))).filter(|o| !o.is_empty()).take(3).collect::<Vec<_>>(),"answer":""}))
            }).take(5).collect();
            // Small models ask the same thing twice.
            let mut known = std::collections::HashSet::new();
            all.retain(|q| known.insert(q["question"].as_str().unwrap_or("").to_lowercase()));
            // The forbidden case is asked in every dialogue, whatever the model thinks of.
            all.push(json!({"question":null,"options":[],"answer":""}));
            d["questions"] = all.into();
            "questions"
        } else {
            let v = self.ask_model(&model, max, "You design a small web application from this dialogue. name: short. rules: what always holds, also what is refused. requirements: 1 to 8 testable sentences, smallest first. architecture: the parts and what each does; answers are decided apart from the network. path: what a user does, step by step. assumed: what nobody said and you decided. Invent no other rules. Use the language of the wish.", &told(&d),
                &json!({"name":text,"rules":list,"requirements":list,"architecture":text,"path":list,"assumed":list}), &stop)?;
            let (requirements, path) = (lines(&v["requirements"], 8, 400), lines(&v["path"], 10, 300));
            if requirements.is_empty() || path.is_empty() { return Err("ANSWER_UNREADABLE") }
            d["design"] = json!({"name":files::clip(&redact(v["name"].as_str().unwrap_or("").trim()), 60),"rules":lines(&v["rules"], 10, 300),"requirements":requirements,"architecture":files::clip(&redact(v["architecture"].as_str().unwrap_or("").trim()), 2000),"path":path,"assumed":lines(&v["assumed"], 10, 300),"pages":[],"sign_in":scaffold::signs_in(&format!("{} {}", d["idea"], v["requirements"]))});
            "design"
        };
        d["model"] = model.into();
        Ok((next, d))
    }
}
impl Assistant {
    fn build_later(&self, id: &str) -> R<Value> {
        (self.inner.fence)()?;
        if !busy().insert(id.to_owned()) { return Err("JOB_RUNNING") }
        let (me, id) = (Assistant { inner: self.inner.clone() }, id.to_owned());
        let own = id.clone();
        let started = std::thread::Builder::new().name("dakzo-build".into()).spawn(move || {
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.inner.build_step(&own))).unwrap_or(Err("JOB_INTERRUPTED"));
            let _ = me.inner.db().and_then(|db| match end { Ok((state, d)) => put(&db, &own, state, &d), Err(code) => { let (state, mut d) = load(&db, &own)?; d["error"] = code.into(); put(&db, &own, &state, &d) } });
            busy().remove(&own);
            (me.inner.emit)(json!({"type":"changed","conversation_id":null}));
        });
        if started.is_err() { busy().remove(&id); return Err("WORKER_START_FAILED") }
        Ok(json!({"id":id}))
    }
    pub(super) fn builds(&self) -> R<Value> {
        let rows = store::rows(&*self.inner.db()?, "SELECT id FROM records WHERE kind='build' ORDER BY created_ms DESC,rowid DESC LIMIT 20", &[])?;
        let mut out = Vec::new();
        for r in &rows {
            let id = r["id"].as_str().unwrap_or("");
            let (state, mut d) = load(&*self.inner.db()?, id)?;
            let at_work = busy().contains(id);
            if ["asking", "designing"].contains(&state.as_str()) && !at_work && d["error"].is_null() { d["error"] = "JOB_INTERRUPTED".into() }
            let result = if state == "made" { self.built(&d).unwrap_or_else(|code| json!({"error":code})) } else { Value::Null };
            out.push(json!({"id":id,"state":state,"working":at_work,"data":d,"result":result}));
        }
        Ok(out.into())
    }
    /// The first word of the dialogue, with an optional table as text or file.
    pub(super) fn start_build(&self, idea: &str, table_text: &str, attachment: Option<&str>) -> R<Value> {
        (self.inner.fence)()?;
        let idea = idea.trim();
        if idea.chars().count() < 10 || idea.len() > 6000 { return Err("BUILD_IDEA_REJECTED") }
        let mut rows = table_text.to_owned();
        if let Some(a) = attachment {
            let name = store::row(&*self.inner.db()?, "SELECT name FROM attachments WHERE id=?1", &[&a])?["name"].as_str().unwrap_or("").to_owned();
            let bytes = vault::read(&self.inner.dir.join("attachments").join(super::uuid(a)?)).map_err(|_| "ATTACHMENT_UNAVAILABLE")?;
            rows = if documents::readable(&name) { let t = documents::text(&name, bytes)?; if name.to_ascii_lowercase().ends_with(".xlsx") { sheet(&t) } else { t } } else { String::from_utf8(bytes).map_err(|_| "BUILD_TABLE_UNREADABLE")? };
        }
        let (id, now) = (store::id(), store::now_ms());
        let data = json!({"idea":redact(idea),"table":table(&rows)?,"questions":[]});
        store::exec(&*self.inner.db()?, "INSERT INTO records VALUES(?1,NULL,NULL,'build',?2,'asking',?3,?4,?4)", &[&id, &files::clip(idea, 80), &data.to_string(), &now])?;
        self.build_later(&id)
    }
    /// Answers in the order of the questions; an empty one leaves the choice
    /// to the model, which then has to name it as assumed.
    pub(super) fn answer_build(&self, id: &str, answers: &[String]) -> R<Value> {
        let (state, mut d) = load(&*self.inner.db()?, id)?;
        if !["questions", "design"].contains(&state.as_str()) || busy().contains(id) { return Err("BUILD_NOT_NOW") }
        let Some(all) = d["questions"].as_array_mut() else { return Err("BUILD_NOT_NOW") };
        if all.len() != answers.len() || answers.iter().any(|a| a.len() > 2000) { return Err("BUILD_IDEA_REJECTED") }
        for (q, a) in all.iter_mut().zip(answers) { q["answer"] = redact(a.trim()).into() }
        d["error"] = Value::Null;
        put(&*self.inner.db()?, id, "designing", &d)?;
        self.build_later(id)
    }
    pub(super) fn retry_build(&self, id: &str) -> R<Value> {
        let (state, mut d) = load(&*self.inner.db()?, id)?;
        if !["asking", "designing"].contains(&state.as_str()) || busy().contains(id) { return Err("BUILD_NOT_NOW") }
        d["error"] = Value::Null;
        put(&*self.inner.db()?, id, &state, &d)?;
        self.build_later(id)
    }
    /// The owner's version of the design; it replaces the model's draft.
    pub(super) fn plan_build(&self, id: &str, design: &Value, kind: &str, into: &str) -> R<Value> {
        let (state, mut d) = load(&*self.inner.db()?, id)?;
        if state != "design" { return Err("BUILD_NOT_NOW") }
        let own = json!({"name":files::clip(design["name"].as_str().unwrap_or("").trim(), 60),"rules":lines(&design["rules"], 20, 600),"requirements":lines(&design["requirements"], 20, 600),"architecture":files::clip(&redact(design["architecture"].as_str().unwrap_or("").trim()), 4000),"path":lines(&design["path"], 20, 400),"assumed":d["design"]["assumed"],"pages":design["pages"],"sign_in":design["sign_in"] == true});
        if own["requirements"].as_array().is_none_or(Vec::is_empty) || own["path"].as_array().is_none_or(Vec::is_empty) { return Err("BUILD_DESIGN_INCOMPLETE") }
        let plan = self.plan_app(kind, own["name"].as_str().unwrap_or(""), into, &lines(&own["requirements"], 20, 600), &scaffold::Extras::of(&own))?;
        d["design"] = own;
        (d["kind"], d["into"]) = (kind.into(), into.into());
        put(&*self.inner.db()?, id, "design", &d)?;
        Ok(plan)
    }
    /// Creates exactly what was shown, then a roadmap with one step per
    /// requirement. The roadmap waits for the owner to start it.
    pub(super) fn make_build(&self, id: &str, approved: &str) -> R<Value> {
        let (state, mut d) = load(&*self.inner.db()?, id)?;
        if state != "design" || d["kind"].is_null() { return Err("BUILD_NOT_NOW") }
        let g = d["design"].clone();
        let (name, wanted, rules) = (g["name"].as_str().unwrap_or("").to_owned(), lines(&g["requirements"], 20, 600), lines(&g["rules"], 20, 600));
        let project = self.create_app(d["kind"].as_str().unwrap_or(""), &name, d["into"].as_str().unwrap_or(""), &wanted, &scaffold::Extras::of(&g), approved)?["id"].as_str().unwrap_or("").to_owned();
        (d["project_id"], d["since"]) = (project.as_str().into(), store::now_ms().into());
        put(&*self.inner.db()?, id, "made", &d)?;
        for r in &rules { self.delivery(&project, delivery::Step::Require { id: None, text: r.clone(), rule: true })?; }
        let known = files::clip(&format!("Architecture: {}\nRules:\n{}\nPath of a user:\n{}\n{}", g["architecture"].as_str().unwrap_or(""), rules.iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n"), lines(&g["path"], 20, 400).iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n"),
            d["table"]["columns"].as_array().map_or(String::new(), |c| format!("Columns of the owner's table: {}", c.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")))), 6000);
        store::exec(&*self.inner.db()?, "UPDATE projects SET instructions=?2 WHERE id=?1", &[&project, &known])?;
        // One file at a time: the test names the action and its fields, the code
        // then follows it. A small model gets lost in anything larger.
        let kind = d["kind"].as_str().unwrap_or("").to_owned();
        let step = |title: String, prompt: String, mode: &str, file: Option<&str>, after: i64| goals::Step { id: None, title: files::clip(&title, 120), prompt, mode: mode.into(), depends: if after > 0 { vec![after] } else { vec![] }, check: String::new(), file: file.map(str::to_owned) };
        let extras = scaffold::Extras::of(&g);
        let page = if extras.pages.len() > 1 { format!(" Put the action on the page it belongs to; the pages are {}.", extras.pages.join(", ")) } else { String::new() };
        let mut steps: Vec<goals::Step> = Vec::new();
        for (n, r) in wanted.iter().enumerate() {
            let (id, at) = (format!("REQ-{:03}", n + 1), steps.len() as i64);
            let (doing, tests) = scaffold::places(&kind, n + 1);
            steps.push(step(format!("{id} test: {r}"), format!("Write the check of {id} in {tests}: {r}\nReplace the placeholder that fails by a real check and keep {id} in the name. Follow the example at the top of the file: `act` with a short title for the action and short names for its fields, then compare the result. If an action in {doing} already does what {id} says, use its title and its fields; otherwise choose a new title. The action itself is built in the next step."), "execute", Some(&tests), at));
            steps.push(step(format!("{id} code: {r}"), format!("Build {id} in {doing}: {r}\nAdd or change the action so that the check in {tests} passes: the same title, the same fields, the same names in `data`. Follow the example at the top of the file and keep all other actions.{page}"), "execute", Some(doing), at + 1));
        }
        let n = steps.len() as i64;
        steps.push(step("Compare code and rules".into(), format!("Compare {} with every rule and requirement of this project. Name what is missing or wrong.", scaffold::places(&kind, 1).0), "review", None, n));
        let goal = self.inner.with_roadmaps(|db| goals::save(db, None, Some(&project), &format!("Build {name}"), d["idea"].as_str().unwrap_or(""), &steps))?;
        d["goal_id"] = goal.into();
        put(&*self.inner.db()?, id, "made", &d)?;
        Ok(json!({"project_id":project}))
    }
    /// What is proven right now, from the newest report and the owner's walk.
    fn built(&self, d: &Value) -> R<Value> {
        let root = self.project_root(d["project_id"].as_str().unwrap_or(""))?;
        let git = files::git(&root, &["rev-parse", "HEAD"], false, &|| false)?;
        let head = git.text.trim().to_owned();
        let clean = files::git(&root, &["status", "--porcelain"], false, &|| false)?.text.trim().is_empty();
        let (mut why, mut all) = (Value::Null, Vec::new());
        match delivery::results(&root, REPORT, d["since"].as_i64().unwrap_or(0)) {
            Ok(r) => if delivery::fresh(&root, REPORT)? { all = r } else { why = "DELIVERY_REPORT_OLD".into() },
            Err("FILE_NOT_FOUND") => why = "BUILD_NO_REPORT".into(),
            Err(code) => why = code.into(),
        }
        let points: Vec<Value> = lines(&d["design"]["requirements"], 20, 600).iter().enumerate().map(|(n, r)| {
            let id = format!("REQ-{:03}", n + 1);
            let mine: Vec<bool> = all.iter().filter(|(name, _)| delivery::proves(name).iter().any(|(i, _)| *i == id)).map(|t| t.1).collect();
            json!({"id":id,"text":r,"passed":!mine.is_empty() && mine.iter().all(|x| *x),"tests":mine.len()})
        }).collect();
        let path: Vec<Value> = lines(&d["design"]["path"], 20, 400).iter().enumerate().map(|(n, t)| {
            let w = &d["walked"][n.to_string()];
            json!({"text":t,"walked":w["commit"] == head.as_str(),"note":w["note"],"old":w.is_object() && w["commit"] != head.as_str()})
        }).collect();
        let good = clean && why.is_null() && all.iter().all(|t| t.1) && !points.is_empty() && points.iter().all(|p| p["passed"] == true) && path.iter().all(|p| p["walked"] == true);
        Ok(json!({"done":good,"why":why,"uncommitted":!clean,"failed":all.iter().filter(|t| !t.1).count(),"requirements":points,"path":path,"test":if d["kind"] == "node" { "npm test" } else { "python tests/run.py" },"start":if d["kind"] == "node" { "npm start" } else { "python -m app.server" }}))
    }
    /// The owner did one step in the running application and says what happened.
    pub(super) fn walk_build(&self, id: &str, step: usize, note: &str) -> R<Value> {
        let (state, mut d) = load(&*self.inner.db()?, id)?;
        let note = note.trim();
        if state != "made" || step >= d["design"]["path"].as_array().map_or(0, Vec::len) { return Err("BUILD_NOT_NOW") }
        if note.chars().count() < 3 || note.len() > 1000 { return Err("BUILD_NOTE_MISSING") }
        let root = self.project_root(d["project_id"].as_str().unwrap_or(""))?;
        let head = files::git(&root, &["rev-parse", "HEAD"], false, &|| false)?.text.trim().to_owned();
        if d["walked"].is_null() { d["walked"] = json!({}) }
        d["walked"][step.to_string()] = json!({"commit":head,"note":redact(note),"ms":store::now_ms()});
        put(&*self.inner.db()?, id, "made", &d)?;
        Ok(Value::Null)
    }
    /// Forgets the dialogue; an application that was made stays.
    pub(super) fn forget_build(&self, id: &str) -> R<Value> {
        if busy().contains(id) { return Err("JOB_RUNNING") }
        store::one(&*self.inner.db()?, "DELETE FROM records WHERE id=?1 AND kind='build'", &[&id])?;
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// All three were seen with a real small model.
    #[test]
    fn repeated_lines_count_once_and_no_prohibition_is_invented() {
        assert_eq!(lines(&json!(["Never lend", "never lend", "Always ask"]), 5, 100), ["Never lend", "Always ask"]);
        let t = told(&json!({"idea":"Books","questions":[{"question":"Who?","answer":""},{"question":null,"answer":""}]}));
        assert!(t.contains("Who?\nAnswer: (decide yourself") && t.contains("never allow?\nAnswer: (nothing was named"));
    }
    #[test]
    fn a_table_is_read_with_its_columns_and_only_a_few_rows() {
        let t = table("Guest;Seats;Note\nAnna;2;\"window; quiet\"\nBen;4;\nCem;1;\nDana;3;\n").unwrap();
        assert_eq!((t["columns"].clone(), t["rows"].clone(), t["sample"].as_array().unwrap().len()), (json!(["Guest", "Seats", "Note"]), json!(4), 3));
        assert_eq!(t["sample"][0][2], "window; quiet");
        assert_eq!((table("just words"), table("").unwrap()), (Err("BUILD_TABLE_UNREADABLE"), Value::Null));
        let t = table(&sheet("\n--- Sheet 1 ---\nA1=Guest\tB1=Seats\tC1=Note\t\nA2=Anna\tC2=x=1\t\n--- Sheet 2 ---\nA1=Other\t\n")).unwrap();
        assert_eq!((t["columns"].clone(), t["sample"].clone()), (json!(["Guest", "Seats", "Note"]), json!([["Anna", "", "x=1"]])));
        assert!(!table("Mail,Phone\nanna@example.com,1\n").unwrap().to_string().contains("sk-"));
    }
}
