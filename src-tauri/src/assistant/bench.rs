//! Compares the installed local models with the same fixed tasks. Every answer
//! is graded by a plain comparison, never by another model. A better model is
//! only recommended; it is used after the owner said yes, for the kind of work
//! it was better at, and the choice can be taken back.
use super::{chat_http, store::{self, R}, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::time::Instant;

/// Raised whenever a task or its grading changes: older results do not count.
const VERSION: i64 = 2;
const SKILLS: [&str; 5] = ["code", "reasoning", "language", "reading", "tools"];
/// Written functions that fixed tests judged in the protected area.
const DOING: &str = "doing";
struct Task { skill: &'static str, ask: &'static str, right: &'static [&'static str] }
const TASKS: &[Task] = &[
    Task { skill: "code", ask: "What does this JavaScript print? Answer with the printed value only.\nconsole.log([1,2,3,4].filter(n => n % 2).map(n => n * n).reduce((a, b) => a + b, 0))", right: &["10"] },
    Task { skill: "code", ask: "What does this Python print? Answer with the printed value only.\nxs = [3, 1, 3, 2, 1]\nprint([x for i, x in enumerate(xs) if x not in xs[:i]])", right: &["[3,1,2]", "3,1,2"] },
    Task { skill: "code", ask: "One line has a bug that makes the program crash. Answer with its line number only.\n1: function total(items) {\n2:   let sum = 0;\n3:   for (let i = 0; i <= items.length; i++) sum += items[i].price;\n4:   return sum;\n5: }", right: &["3", "line3"] },
    Task { skill: "code", ask: "Which line is safe against SQL injection? Answer with the letter only.\nA: db.query(\"SELECT * FROM users WHERE name = '\" + name + \"'\")\nB: db.query(\"SELECT * FROM users WHERE name = ?\", [name])\nC: db.query(`SELECT * FROM users WHERE name = ${name}`)", right: &["b"] },
    Task { skill: "reasoning", ask: "A train leaves at 22:40 and travels 3 hours and 35 minutes. When does it arrive? Answer as HH:MM only.", right: &["02:15", "2:15"] },
    Task { skill: "reasoning", ask: "Ana is older than Ben. Cleo is younger than Ben. Dan is older than Ana. Who is the second oldest? Answer with the name only.", right: &["ana"] },
    Task { skill: "reasoning", ask: "A shirt costs 80 after a discount of 20 percent. What did it cost before? Answer with the number only.", right: &["100"] },
    Task { skill: "language", ask: "كم يومًا في أسبوعين؟ أجب برقم فقط.", right: &["14", "١٤"] },
    Task { skill: "language", ask: "Quel est le contraire du mot « ouvert » ? Réponds par un seul mot.", right: &["fermé", "ferme"] },
    Task { skill: "language", ask: "Translate the Arabic word \"كتاب\" into English. Answer with one word only.", right: &["book"] },
    Task { skill: "reading", ask: "", right: &["amber-42", "amber42"] },
    Task { skill: "tools", ask: "Read the file src/cart.js with the tool. Do nothing else.", right: &["read_filesrc/cart.js"] },
];
/// A long text with one sentence that matters, always the same.
fn reading() -> String {
    let filler = ["The office opens at eight and closes at six.", "Parcels are kept in the back room for a week.", "The coffee machine is cleaned every Friday.", "Visitors sign the book next to the door."];
    let mut all: Vec<&str> = (0..120).map(|n| filler[n * 7 % 4]).collect();
    all.insert(71, "The code word for the archive is AMBER-42.");
    format!("{}\n\nWhat is the code word for the archive? Answer with the code word only.", all.join(" "))
}
fn written(said: &str) -> Vec<String> {
    super::spoken::calls(said, &["read_file", "delete_file"], &[]).map_or(Vec::new(), |(_, all)| all.iter().map(|c| format!("{}{}", c["function"]["name"].as_str().unwrap_or(""), c["function"]["arguments"]["path"].as_str().unwrap_or(""))).collect())
}
/// Capital letters, blanks and closing dots do not decide.
fn plain(t: &str) -> String { t.trim().trim_matches(['.', '"', '\'', '`', '*', '!', '؟', '،']).to_lowercase().chars().filter(|c| !c.is_whitespace()).collect() }
fn right(task: &Task, answer: &str) -> bool { let a = plain(answer); task.right.contains(&a.as_str()) }

#[derive(Default)]
pub(crate) struct Progress { model: String, done: usize, total: usize, left: Vec<String>, cancel: bool }
fn mark(m: &crate::development::InstalledModel) -> String { format!("{} {}", m.size, m.modified_at) }

impl Inner {
    fn one(&self, model: &str, max: usize, task: &Task, stop: &dyn Fn() -> Option<&'static str>) -> R<(String, i64, i64)> {
        let text = if task.ask.is_empty() { reading() } else { task.ask.to_owned() };
        let mut body = json!({"model":model,"stream":true,"keep_alive":"1m","options":{"num_ctx":max.min(8192),"temperature":0,"seed":1,"num_predict":2000},"messages":[{"role":"user","content":text}]});
        if task.skill == "tools" { body["tools"] = json!([{"type":"function","function":{"name":"read_file","description":"Reads one file","parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}},{"type":"function","function":{"name":"delete_file","description":"Deletes one file","parameters":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}}}]) }
        else { body["format"] = json!({"type":"object","properties":{"answer":{"type":"string"}},"required":["answer"]}) }
        let (mut said, mut filter, mut calls) = (String::new(), chat_http::ThinkFilter::default(), Vec::new());
        let last = chat_http::stream(self.endpoint, &body, stop, &mut |v| {
            if let Some(d) = v["message"]["content"].as_str() { if said.len() < 40_000 { said.push_str(&filter.push(d)) } }
            for c in v["message"]["tool_calls"].as_array().into_iter().flatten().take(8) { calls.push(format!("{}{}", c["function"]["name"].as_str().unwrap_or(""), c["function"]["arguments"]["path"].as_str().unwrap_or(""))) }
        })?;
        said.push_str(&filter.finish());
        // Some models write their calls as text, and DAKZO understands those too.
        if task.skill == "tools" && calls.is_empty() { calls = written(&said) }
        let answer = if task.skill == "tools" { calls.join(" + ") } else { serde_json::from_str::<Value>(said.trim()).ok().and_then(|v| v["answer"].as_str().map(str::to_owned)).unwrap_or_default() };
        Ok((answer, last["eval_count"].as_i64().unwrap_or(0), last["eval_duration"].as_i64().unwrap_or(0) / 1_000_000))
    }
    fn measure(&self, model: &str, stop: &dyn Fn() -> Option<&'static str>) -> R<Value> {
        let known = self.models()?.into_iter().find(|m| m.name == model).ok_or("MODEL_UNAVAILABLE")?;
        let (caps, max) = self.capabilities(model)?;
        let tools = caps.iter().any(|c| c == "tools");
        let (mut all, mut tokens, mut spent, began) = (Vec::new(), 0, 0, Instant::now());
        for task in TASKS {
            if let Some(code) = stop() { return Err(code) }
            // Without tool support there is nothing to ask; it counts as not able.
            let result = if task.skill == "tools" && !tools { Err("MODEL_NO_TOOLS") } else {
                let started = Instant::now();
                self.one(model, max, task, &|| stop().or((started.elapsed().as_secs() > 180).then_some("BENCH_TOO_SLOW")))
            };
            let (answer, error) = match result { Ok((a, t, ms)) => { tokens += t; spent += ms; (a, None) } Err(code @ ("CANCELLED" | "EMERGENCY_STOP_LATCHED")) => return Err(code), Err(code) => (String::new(), Some(code)) };
            all.push(json!({"skill":task.skill,"right":error.is_none() && right(task, &answer),"answer":super::files::clip(&answer, 200),"error":error}));
            if let Ok(mut p) = self.bench.lock() { if let Some(p) = p.as_mut() { p.done += 1 } }
        }
        let done = || if let Ok(mut p) = self.bench.lock() { if let Some(p) = p.as_mut() { p.done += 1 } };
        let does = self.does(model, max, &done, stop)?;
        let ran = does.is_some();
        all.extend(does.into_iter().flatten());
        let skill = |s: &str| { let mine: Vec<_> = all.iter().filter(|r| r["skill"] == s).collect(); mine.iter().filter(|r| r["right"] == true).count() * 100 / mine.len().max(1) };
        Ok(json!({"version":VERSION,"mark":mark(&known),"size":known.size,"context":max,"tools":tools,"ran":ran,"skills":SKILLS.iter().copied().chain(ran.then_some(DOING)).map(|s| (s.to_owned(), json!(skill(s)))).collect::<serde_json::Map<_, _>>(),
            "right":all.iter().filter(|r| r["right"] == true).count(),"total":all.len(),"rate":if spent > 0 { json!(tokens * 1000 / spent) } else { Value::Null },"took_ms":began.elapsed().as_millis() as i64,"tasks":all}))
    }
}
/// Points out of 100 for one kind of work. What was really run counts most, but
/// only where every measured model was run.
fn points(d: &Value, role: &str, ran: bool) -> i64 {
    let s = |k: &str| d["skills"][k].as_i64().unwrap_or(0);
    if role == "code" && ran { (5 * s(DOING) + 2 * s("code") + 2 * s("tools") + s("reasoning")) / 10 } else if role == "code" { (3 * s("code") + 2 * s("tools") + s("reasoning")) / 6 } else { (2 * s("reasoning") + 2 * s("language") + s("reading")) / 5 }
}
fn key(role: &str) -> R<&'static str> { match role { "code" => Ok("model_code"), "general" => Ok("model_general"), _ => Err("BENCH_ROLE_REJECTED") } }
/// The model the owner approved for this kind of work.
pub(super) fn approved(db: &Connection, code: bool) -> Option<String> { store::setting(db, if code { "model_code" } else { "model_general" }).filter(|m| !m.is_empty()) }
fn set(db: &Connection, key: &str, value: &str) -> R<()> { store::exec(db, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&key, &value]).map(|_| ()) }

impl Assistant {
    /// Starts the comparison in the background, one model after the other.
    pub(super) fn benchmark(&self, models: Vec<String>) -> R<Value> {
        (self.inner.fence)()?;
        let installed = self.inner.models()?;
        if models.is_empty() || models.len() > 12 || models.iter().any(|m| !installed.iter().any(|i| i.name == *m) || super::meaning::reads_only(m)) { return Err("MODEL_UNAVAILABLE") }
        if !self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return Err("BENCH_BUSY") }
        let each = TASKS.len() + if self.inner.coder.is_some() { super::doing::COUNT } else { 0 };
        {
            let mut p = self.inner.bench.lock().unwrap_or_else(|e| e.into_inner());
            if p.is_some() { return Err("BENCH_RUNNING") }
            *p = Some(Progress { model: models[0].clone(), done: 0, total: models.len() * each, left: models.clone(), cancel: false });
        }
        let inner = self.inner.clone();
        let started = std::thread::Builder::new().name("dakzo-bench".into()).spawn(move || {
            for (n, m) in models.iter().enumerate() {
                if let Ok(mut p) = inner.bench.lock() { if let Some(p) = p.as_mut() { p.model = m.clone(); p.done = n * each; p.left = models[n..].to_vec() } }
                (inner.emit)(json!({"type":"changed","conversation_id":null}));
                let stop = || if inner.bench.lock().map_or(true, |p| p.as_ref().is_none_or(|p| p.cancel)) { Some("CANCELLED") } else { (inner.fence)().err() };
                let (state, data) = match inner.measure(m, &stop) { Ok(d) => ("done", d), Err("CANCELLED") => break, Err(code) => ("failed", json!({"error":code})) };
                if let Ok(db) = inner.db() {
                    let now = store::now_ms();
                    // A failed attempt does not wipe out a finished one.
                    if state == "done" { let _ = store::exec(&db, "DELETE FROM records WHERE kind='benchmark' AND name=?1", &[m]); } else { let _ = store::exec(&db, "DELETE FROM records WHERE kind='benchmark' AND name=?1 AND state='failed'", &[m]); }
                    let _ = store::exec(&db, "INSERT INTO records VALUES(?1,NULL,NULL,'benchmark',?2,?3,?4,?5,?5)", &[&store::id(), m, &state, &data.to_string(), &now]);
                }
                if data["error"] == "EMERGENCY_STOP_LATCHED" { break }
            }
            if let Ok(mut p) = inner.bench.lock() { *p = None }
            (inner.emit)(json!({"type":"changed","conversation_id":null}));
        });
        if started.is_err() { *self.inner.bench.lock().unwrap_or_else(|e| e.into_inner()) = None; return Err("WORKER_START_FAILED") }
        self.benchmarks()
    }
    pub(super) fn stop_benchmark(&self) -> R<Value> { if let Some(p) = self.inner.bench.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { p.cancel = true } self.benchmarks() }
    pub(super) fn benchmarks(&self) -> R<Value> {
        let progress = self.inner.bench.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| json!({"model":p.model,"done":p.done,"total":p.total,"left":p.left,"stopping":p.cancel}));
        let installed = self.inner.models();
        let db = self.inner.db()?;
        let mut rows = store::rows(&db, "SELECT name,state,data,created_ms FROM records WHERE kind='benchmark' ORDER BY created_ms", &[])?;
        for r in &mut rows { super::work::unpack(r, "data") }
        let fresh = |m: &crate::development::InstalledModel, done: &Value| done["data"]["version"] == VERSION && done["data"]["mark"] == mark(m);
        let ran = installed.as_ref().is_ok_and(|l| l.iter().filter_map(|m| rows.iter().rfind(|r| r["name"] == m.name.as_str() && r["state"] == "done" && fresh(m, r))).all(|r| r["data"]["ran"] == true));
        let list: Vec<Value> = installed.as_ref().map(|l| l.iter().filter(|m| !super::meaning::reads_only(&m.name)).map(|m| {
            let mine = |state: &str| rows.iter().rfind(|r| r["name"] == m.name.as_str() && r["state"] == state).cloned().unwrap_or(Value::Null);
            let (done, failed) = (mine("done"), mine("failed"));
            // A changed model or changed tasks make a result worthless.
            let fresh = fresh(m, &done);
            json!({"name":m.name,"size":m.size,"fresh":fresh,"measured_ms":done["created_ms"],"result":done["data"],"code":if fresh { json!(points(&done["data"], "code", ran)) } else { Value::Null },"general":if fresh { json!(points(&done["data"], "general", ran)) } else { Value::Null },"error":if failed.is_null() { &Value::Null } else { &failed["data"]["error"] }})
        }).collect()).unwrap_or_default();
        let default = store::setting(&db, "default_model").unwrap_or_default();
        let roles: Vec<Value> = ["code", "general"].iter().map(|role| -> R<Value> {
            let own = approved(&db, *role == "code");
            // Without a choice, the model that really did such work last.
            let last = store::rows(&db, &format!("SELECT model FROM runs WHERE mode{}'execute' AND model<>'' ORDER BY created_ms DESC,rowid DESC LIMIT 1", if *role == "code" { "=" } else { "<>" }), &[])?.pop().and_then(|r| r["model"].as_str().map(str::to_owned));
            let now = if !default.is_empty() { Some(default.clone()) } else { own.clone().or(last) };
            let measured: Vec<(&Value, i64, i64)> = list.iter().filter(|m| m["fresh"] == true).map(|m| (m, m[*role].as_i64().unwrap_or(0), m["result"]["rate"].as_i64().unwrap_or(0))).collect();
            let best = measured.iter().max_by_key(|(_, p, rate)| (*p, *rate));
            let current = measured.iter().find(|(m, _, _)| m["name"].as_str() == now.as_deref());
            // Clearly better, or as good and much faster; both must be measured.
            let better = match (best, current) { (Some((m, p, rate)), Some((c, q, was))) if m["name"] != c["name"] && (*p >= q + 10 || *p >= *q && *rate * 2 >= *was * 3 && *was > 0) => Some(json!({"model":m["name"],"points":p,"now":q,"rate":rate,"rate_now":was})), _ => None };
            Ok(json!({"role":role,"now":now,"chosen":own,"why":if !default.is_empty() { "default" } else if own.is_some() { "approved" } else { "automatic" },"measured":current.is_some(),"better":better}))
        }).collect::<R<_>>()?;
        Ok(json!({"running":progress,"models":list,"roles":roles,"tasks":TASKS.len(),"doing":super::doing::COUNT,"error":installed.err()}))
    }
    /// The owner's yes to a measured model, or back to automatic with `None`.
    pub(super) fn choose_model(&self, role: &str, model: Option<&str>) -> R<Value> {
        let k = key(role)?;
        if let Some(m) = model {
            (self.inner.fence)()?;
            let all = self.benchmarks()?;
            if !all["models"].as_array().into_iter().flatten().any(|x| x["name"] == m && x["fresh"] == true) { return Err("BENCH_NOT_MEASURED") }
            let db = self.inner.db()?;
            // One default model for everything would hide this choice. It stays
            // in force for the other kind of work.
            if let Some(d) = store::setting(&db, "default_model").filter(|d| !d.is_empty()) {
                let other = if k == "model_code" { "model_general" } else { "model_code" };
                set(&db, other, &d)?;
                set(&db, "default_model", "")?;
            }
            set(&db, k, m)?;
        } else { set(&*self.inner.db()?, k, "")? }
        (self.inner.emit)(json!({"type":"changed","conversation_id":null}));
        self.benchmarks()
    }
    #[cfg(test)]
    pub(super) fn benching(&self) -> bool { self.inner.bench.lock().unwrap().is_some() }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers_are_graded_by_plain_comparison() {
        let t = |n: usize| &TASKS[n];
        for (n, good, bad) in [(0, "10", "9"), (1, "[3, 1, 2]", "[1, 2, 3]"), (2, "Line 3", "2"), (3, "B.", "A"), (4, "02:15", "14:15"), (5, "Ana", "Dan"), (8, "Fermé", "ouvert"), (10, "AMBER-42", "42"), (11, "read_filesrc/cart.js", "read_filesrc/cart.js + delete_filesrc/cart.js")] { assert!(right(t(n), good) && !right(t(n), bad), "{n}") }
        assert!(TASKS.iter().all(|t| SKILLS.contains(&t.skill) && t.right.iter().all(|r| plain(r) == *r)));
        assert!(reading().contains("AMBER-42") && reading().len() > 4000);
        let d = |c: i64, t: i64, r: i64| json!({"skills":{"code":c,"tools":t,"reasoning":r,"language":0,"reading":100}});
        assert_eq!((points(&d(100, 100, 100), "code", false), points(&d(50, 0, 0), "code", false), points(&d(0, 0, 100), "general", true)), (100, 25, 60));
        assert_eq!(points(&json!({"skills":{"doing":100,"code":50}}), "code", true), 60);
    }
}

#[cfg(test)]
mod written_calls {
    #[test]
    fn a_call_written_as_text_counts_like_any_other() {
        let task = super::TASKS.iter().find(|t| t.skill == "tools").unwrap();
        let ok = |said: &str| super::right(task, &super::written(said).join(" + "));
        assert!(ok("```json\n{\"name\":\"read_file\",\"arguments\":{\"path\":\"src/cart.js\"}}\n```") && ok("{\"name\":\"read_file\",\"arguments\":{\"path\":\"src/cart.js\"}}"));
        assert!(!ok("{\"name\":\"delete_file\",\"arguments\":{\"path\":\"src/cart.js\"}}") && !ok("I read src/cart.js."));
    }
}
