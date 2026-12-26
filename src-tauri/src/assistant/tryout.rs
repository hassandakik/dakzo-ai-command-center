//! The build and test commands of a technology, run in the verified isolated
//! sandbox and nowhere else. The commands come from the adapter as it is
//! stored, never from the window. Without the sandbox nothing is run.
//!
//! A test run there counts as evidence like a test report: its tests are read
//! from what the test program printed, and it stands for the files as they
//! were when it began.
use super::{asking, delivery::{self, Case}, files, redact::redact, stacks, store::{self, R}, work, Assistant};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}};

/// Written instead of a file name wherever a test report is asked for.
pub(super) const REPORT: &str = "sandbox";
const KEPT: &str = "sandbox_report";
/// The last test run of each open project; it is kept in the database.
static LAST: Mutex<Option<HashMap<PathBuf, Value>>> = Mutex::new(None);
fn keep(root: &Path, v: Value) { LAST.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(root.into(), v); }
pub(super) fn recall(db: &Connection, project: &str, root: &Path) -> R<()> {
    if LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|l| l.contains_key(root)) { return Ok(()) }
    keep(root, work::data(db, project, KEPT)?);
    Ok(())
}
pub(super) fn last(root: &Path) -> Option<(Vec<Case>, i64, String)> {
    let v = LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(root)?.clone();
    let of = |o: &str| ["passed", "failed", "skipped"].into_iter().find(|x| *x == o);
    let all = v["cases"].as_array()?.iter().filter_map(|c| Some(Case { name: c[0].as_str()?.into(), outcome: of(c[1].as_str()?)? })).collect();
    Some((all, v["ms"].as_i64()?, files::sha(v["cases"].to_string().as_bytes())))
}
/// The tests a program named while it ran: Node.js, Jest, Vitest, Mocha,
/// Cargo, or a JUnit report in the output. Nothing is guessed: a line of
/// another form names no test.
pub(super) fn named(output: &str, ok: bool) -> Vec<Case> {
    if let Some(all) = output.find("<testsuite").and_then(|a| Some(&output[a..["</testsuites>", "</testsuite>"].iter().find_map(|e| output.rfind(e).map(|i| i + e.len()))?])).and_then(|t| delivery::junit(t).ok()) { return all }
    let (mut all, mut last): (Vec<Case>, Vec<Case>) = Default::default();
    for l in output.lines() {
        let t = l.trim();
        // How long it took does not belong to the name.
        let short = |n: &str| { let n = n.trim(); let cut = n.rfind(" (").filter(|i| n.ends_with("s)") && n[i + 2..].starts_with(|c: char| c.is_ascii_digit())).or_else(|| n.rfind(' ').filter(|i| n[i + 1..].starts_with(|c: char| c.is_ascii_digit()) && n.ends_with("ms"))); n[..cut.unwrap_or(n.len())].trim().to_owned() };
        let tap = |r: &str| { let r = r.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start().strip_prefix("- ").map(str::to_owned)?; let (n, note) = r.split_once(" # ").map_or((r.clone(), ""), |(a, b)| (a.to_owned(), b)); Some((n, ["SKIP", "TODO"].iter().any(|k| note.starts_with(k)))) };
        let found = if let Some((n, skip)) = t.strip_prefix("ok ").and_then(tap) { Some((n, if skip { "skipped" } else { "passed" })) }
            else if let Some((n, skip)) = t.strip_prefix("not ok ").and_then(tap) { Some((n, if skip { "skipped" } else { "failed" })) }
            // pytest names the file, unittest the class.
            else if let Some((n, end)) = t.split_once(".py::").and_then(|(f, r)| Some((f, r.split_once(' ')?))).map(|(f, (n, e))| (format!("{}.{}", f.replace('/', "."), n.replace("::", ".")), e.trim_start())) { match end.split([' ', '[']).next().unwrap_or("") { "PASSED" | "XFAIL" => Some((n, "passed")), "FAILED" | "ERROR" | "XPASS" => Some((n, "failed")), "SKIPPED" => Some((n, "skipped")), _ => None } }
            else if let Some((n, end)) = t.rsplit_once(" ... ").filter(|(n, _)| !n.starts_with("test ") && n.starts_with("test") && n.ends_with(')')).and_then(|(n, e)| Some((n.split_once(" (")?.1.trim_end_matches(')').to_owned(), e))) { match end { "ok" | "expected failure" => Some((n, "passed")), "FAIL" | "ERROR" | "unexpected success" => Some((n, "failed")), e if e.starts_with("skipped") => Some((n, "skipped")), _ => None } }
            else if let Some((n, end)) = t.strip_prefix("test ").and_then(|r| r.rsplit_once(" ... ")) { match end { "ok" => Some((n.to_owned(), "passed")), "FAILED" => Some((n.to_owned(), "failed")), e if e.starts_with("ignored") => Some((n.to_owned(), "skipped")), _ => None } }
            else if let Some(r) = t.strip_prefix(['✔', '✓', '√']) { Some((short(r), "passed")) }
            else if let Some(r) = t.strip_prefix(['✖', '✕', '×', '✗']) { Some((short(r), "failed")) }
            else if let Some(r) = t.strip_prefix(['﹣', '○', '↓']) { Some((short(r.trim_start().trim_start_matches("skipped ").trim_end_matches(" # SKIP")), "skipped")) }
            else { None };
        let Some((name, outcome)) = found else { continue };
        // A line for a whole file, or the heading of the failed ones.
        if name.is_empty() || name == "failing tests:" || [" test)", " tests)", " failed)"].iter().any(|e| name.ends_with(e)) { continue }
        last.push(Case { name: files::clip(&redact(&name.replace(" > ", " ")), 300), outcome });
    }
    // One failure counts for every test of that name.
    for c in last { match all.iter_mut().find(|x| x.name == c.name) { Some(x) => if c.outcome == "failed" || x.outcome == "skipped" { x.outcome = c.outcome }, None => all.push(c) } if all.len() == 5000 { break } }
    if !ok && !all.is_empty() && !all.iter().any(|c| c.outcome == "failed") { all.push(Case { name: "error outside a test".into(), outcome: "failed" }) }
    all
}

const KIND: &str = "sandbox";
/// One program with its words. Everything a shell would interpret is refused:
/// there is no shell in between that could.
pub(super) fn plain(command: &str) -> R<Vec<String>> {
    let words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
    if words.is_empty() { return Err("ADAPTER_COMMAND_MISSING") }
    if !words.iter().all(|w| w.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@,+".contains(c)) && !w.split('/').any(|p| p == "..")) || words[0].contains(['/', '=']) { return Err("ADAPTER_COMMAND_NOT_PLAIN") }
    // The only programs that the verified images contain and may start.
    if !["node", "npm", "npx", "cargo", "python", "python3"].contains(&words[0].as_str()) { return Err("SANDBOX_HAS_NO_TOOL") }
    Ok(words)
}
/// Node.js says only “true !== false” and a place. The line that stands there
/// says which entry it was about.
fn pointed(out: &str, tests: &[String], read: impl Fn(&str) -> Option<String>) -> Option<String> {
    tests.iter().filter(|t| !t.ends_with(".py")).find_map(|t| {
        let at = out.find(&format!("/{t}:"))? + t.len() + 2;
        let line: usize = out[at..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
        let text = read(t)?;
        let l = text.lines().nth(line.checked_sub(1)?)?.trim();
        (l.contains("assert") && l.chars().count() < 400).then(|| format!("{l}\n"))
    })
}
/// Whether the sandbox itself is missing, or it only refused this project.
pub(super) fn missing(code: &str) -> bool { ["WSL", "PODMAN", "ROOTLESS", "RECOVERY", "CONTAINMENT"].iter().any(|k| code.contains(k)) }

/// What a failed test says, without the lines about where in the program.
pub(super) fn failure(output: &str) -> String {
    let lines: Vec<&str> = output.lines().map(str::trim_end).filter(|l| { let t = l.trim(); !t.is_empty() && !t.starts_with("at ") && !t.starts_with("duration_ms") && !t.starts_with("type:") && !t.starts_with("location:") && !t.starts_with("stack:") }).collect();
    // Rust: what a compiler refused, or where a test ended and why.
    if let Some(at) = lines.iter().position(|l| l.starts_with("error[E") || l.starts_with("thread '") && l.contains("panicked at")) { return files::clip(&redact(&lines[at..].iter().take(14).map(|l| l.trim()).collect::<Vec<_>>().join("\n")), 900) }
    let from = lines.iter().position(|l| ["AssertionError", "Error:", "error:", "Error ["].iter().any(|k| l.contains(k))).or_else(|| lines.iter().position(|l| l.trim().starts_with("not ok") || l.trim().starts_with('✖'))).unwrap_or(0);
    // Python says the line of the test before the error, and that is what helps.
    if let Some(at) = lines.iter().position(|l| l.starts_with("FAIL: ") || l.starts_with("ERROR: ")).filter(|_| output.contains("Traceback")) {
        let of = lines[at..].iter().skip(1).take_while(|l| !l.starts_with("FAIL: ") && !l.starts_with("ERROR: ") && !l.starts_with("Ran ")).map(|l| l.trim()).filter(|t| !t.starts_with("File ") && !t.starts_with("Traceback") && !t.chars().all(|c| "-=~^ ".contains(c)));
        return files::clip(&redact(&of.take(14).collect::<Vec<_>>().join("\n")), 900)
    }
    files::clip(&redact(&lines[from..].iter().take(14).map(|l| l.trim()).collect::<Vec<_>>().join("\n")), 900)
}
impl super::engine::Run {
    /// Runs these test files on a copy in the verified sandbox. `None`: there
    /// is no sandbox here, so nothing ran and nothing is claimed.
    pub(super) fn tried(&mut self, root: &std::path::Path, tests: &[String]) -> R<Option<Result<(), String>>> {
        let Some(coder) = self.inner.coder.clone() else { return Ok(None) };
        let python = tests.iter().all(|t| t.ends_with(".py"));
        let words = plain(&format!("{} {}", if python { "python -m unittest" } else { "node --test" }, tests.join(" ")))?;
        let a = self.begin("test", "Sandbox", "Running the check of this step", &words.join(" "))?;
        let cancel = Arc::new(AtomicBool::new(false));
        let end = std::thread::scope(|s| {
            let run = s.spawn(|| coder.sandbox(root, std::slice::from_ref(&words), &cancel));
            while !run.is_finished() { if self.stopped().is_some() { cancel.store(true, Ordering::Release) } std::thread::sleep(std::time::Duration::from_millis(50)) }
            run.join().unwrap_or_else(|_| Err("SANDBOX_NOT_AVAILABLE".into()))
        });
        if let Err(code) = self.guard() { self.end(a, Err(code))?; return Err(code) }
        match end {
            Ok(v) if v["exit_code"] == 0 => { self.end(a, Ok("The check passed in the isolated sandbox."))?; Ok(Some(Ok(()))) }
            Ok(v) => {
                let out = v["output"].as_str().unwrap_or("");
                let why = pointed(out, tests, |t| std::fs::read_to_string(root.join(t)).ok()).unwrap_or_default() + &failure(out);
                self.end(a, Err("CHECK_FAILED"))?;
                super::store::exec(&*self.inner.db()?, "UPDATE activities SET result=?2 WHERE id=?1", &[&a, &why])?;
                Ok(Some(Err(why)))
            }
            Err(why) => { let code = why.split(':').next().unwrap_or(""); self.end(a, Ok(&format!("{} the isolated sandbox is not ready ({code}). You can run it yourself in the folder of the project: {}", super::proof::NOT_RUN, if python { "python tests/run.py" } else { "node --test" })))?; Ok(None) }
        }
    }
}

impl Assistant {
    pub(super) fn sandbox_state(&self, project: &str) -> R<Value> {
        self.project_root(project)?;
        Ok(json!({"connected":self.inner.coder.is_some(),"job":asking::job(&*self.inner.db()?, project, KIND)?,"report":self.sandbox_report(project)?}))
    }
    /// What the last test run in the sandbox says, in numbers.
    fn sandbox_report(&self, project: &str) -> R<Value> {
        let d = work::data(&*self.inner.db()?, project, KEPT)?;
        let count = |o: &str| d["cases"].as_array().map_or(0, |c| c.iter().filter(|c| c[1] == o).count());
        Ok(if d.is_null() { d } else { json!({"ms":d["ms"],"what":d["what"],"passed":count("passed"),"failed":count("failed"),"skipped":count("skipped")}) })
    }
    pub(super) fn sandbox_run(&self, project: &str, folder: &str, name: &str, test: bool) -> R<Value> {
        let root = self.project_root(project)?;
        let adapters = stacks::all(&*self.inner.db()?)?;
        let found = stacks::detect(&root, &adapters, &|| false)?.into_iter().find(|f| f.folder == folder && f.name == name).ok_or("NOT_FOUND")?;
        let command = if test { found.test } else { found.build };
        let words = plain(&command)?;
        let coder = self.inner.coder.clone().ok_or("SANDBOX_NOT_AVAILABLE")?;
        let place = if folder.is_empty() { root.clone() } else { files::resolve(&root, folder)? };
        let what = format!("{}{command}", if folder.is_empty() { String::new() } else { format!("{folder}: ") });
        let (p, command_line) = (project.to_owned(), what.clone());
        self.draft_later(project, KIND, &what, move |me, stop| {
            // Files changed while it runs are newer than the evidence.
            let began = store::now_ms();
            let cancel = Arc::new(AtomicBool::new(false));
            // The emergency stop and the time limit reach the container too.
            let end = std::thread::scope(|s| {
                let run = s.spawn(|| coder.sandbox(&place, &[words], &cancel));
                while !run.is_finished() { if stop().is_some() { cancel.store(true, Ordering::Release) } std::thread::sleep(std::time::Duration::from_millis(100)) }
                run.join().map_err(|_| "JOB_INTERRUPTED")
            })?;
            if let Some(code) = stop() { return Err(code) }
            Ok(match end {
                Ok(v) => {
                    let tests = if test { named(v["output"].as_str().unwrap_or(""), v["exit_code"] == 0) } else { vec![] };
                    if !tests.is_empty() {
                        let d = json!({"ms":began,"what":command_line,"image":v["image"],"cases":tests.iter().map(|c| json!([c.name, c.outcome])).collect::<Vec<_>>()});
                        work::put(&*me.inner.db()?, &p, KEPT, &d)?;
                        keep(&root, d);
                    }
                    json!({"test":test,"tests":tests.len(),"ran":true,"passed":v["exit_code"] == 0,"exit_code":v["exit_code"],"commands":v["commands"],"image":v["image"],"output":files::clip(&redact(v["output"].as_str().unwrap_or("")), 20_000)})
                }
                Err(why) => { let code = why.split(':').next().unwrap_or("").to_owned(); json!({"ran":false,"missing":missing(&code),"reason":code}) }
            })
        })
    }
    pub(super) fn sandbox_stop(&self) -> R<Value> { if let Some(c) = &self.inner.coder { c.cancel() } Ok(Value::Null) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_plain_commands_of_known_programs_are_taken() {
        assert_eq!(plain("npm run build:app -- --mode=ci").unwrap(), ["npm", "run", "build:app", "--", "--mode=ci"]);
        for bad in ["npm test && curl x", "npm test; ls", "npm $(id)", "npm test > /etc/x", "cargo test | sh", "npm 'a b'", "npm --prefix ../other test", "npm `id`", "./npm test", "A=1 npm test"] { assert_eq!(plain(bad), Err("ADAPTER_COMMAND_NOT_PLAIN"), "{bad}") }
        for none in ["sh run", "bash build", "pytest", "go test ./...", "dotnet test"] { assert_eq!(plain(none), Err("SANDBOX_HAS_NO_TOOL"), "{none}") }
        assert_eq!(plain("  "), Err("ADAPTER_COMMAND_MISSING"));
        assert!(missing("WSL2_NOT_VERIFIED") && missing("PODMAN_IMAGE_NOT_INSTALLED") && !missing("TEST_SUITE_EMPTY"));
    }
    #[test]
    fn what_a_python_test_says_is_shortened_to_what_helps() {
        let node = "✖ REQ-003 (1.2ms)\n  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:\n\n  true !== false\n\n      at TestContext.<anonymous> (file:///tmp/dakzo-build/test/req-003.test.js:3:10)\n";
        let tests = ["test/req-003.test.js".to_owned()];
        let read = |_: &str| Some("import x;\ntest('REQ-003', () => {\n  assert.equal(act('Lend', {title: ''}, data).ok, false);\n});\n".to_owned());
        assert_eq!(pointed(node, &tests, read).as_deref(), Some("assert.equal(act('Lend', {title: ''}, data).ok, false);\n"));
        assert_eq!((pointed("no place", &tests, read), pointed(node, &["test/other.js".to_owned()], read)), (None, None));
        let out = "F.\n======================================================================\nFAIL: test_req_002 (tests.test_req_002.Requirement.test_req_002)\n----------------------------------------------------------------------\nTraceback (most recent call last):\n  File \"/dakzo-build/dakzo/workspace/tests/test_req_002.py\", line 12, in test_req_002\n    self.assertEqual(act('Show the sum', {}, data)['body']['result'], 120)\n    ~~~~~~~~~~~~~~~~^^^^^^^^^^\nAssertionError: 0 != 120\n\n----------------------------------------------------------------------\nRan 2 tests in 0.001s\n\nFAILED (failures=1)\n";
        assert_eq!(failure(out), "self.assertEqual(act('Show the sum', {}, data)['body']['result'], 120)\nAssertionError: 0 != 120");
    }
    #[test]
    fn tests_are_read_from_what_the_programs_print() {
        let of = |t: &str, ok: bool| named(t, ok).into_iter().map(|c| format!("{}={}", c.name, c.outcome)).collect::<Vec<_>>();
        assert_eq!(of("TAP version 13\n# Subtest: adds\n    ok 1 - inner\n      ---\n      duration_ms: 1\n      ...\nok 1 - adds\nnot ok 2 - takes\nok 3 - later # SKIP\n1..3\n", false), ["inner=passed", "adds=passed", "takes=failed", "later=skipped"]);
        assert_eq!(of("✔ adds tax (1.25ms)\n✖ is (odd) (0.3ms)\n﹣ later (0.1ms) # SKIP\nℹ tests 3\n✖ failing tests:\n✖ is (odd) (0.3ms)\n", false), ["adds tax=passed", "is (odd)=failed", "later=skipped"]);
        assert_eq!(of("running 2 tests\ntest a::adds ... ok\ntest a::slow ... ignored, later\ntest a::bad ... FAILED\ntest result: FAILED. 1 passed\n", false), ["a::adds=passed", "a::slow=skipped", "a::bad=failed"]);
        assert_eq!(of(" ✓ src/a.test.ts (3 tests) 5ms\n ✓ src/a.test.ts > cart > adds 2ms\n   ✓ keeps 3 items (12 ms)\n", true), ["src/a.test.ts cart adds=passed", "keeps 3 items=passed"]);
        assert_eq!(of("noise\n<testsuites><testsuite><testcase name=\"x\"/></testsuite></testsuites>\nend", true), ["x=passed"]);
        assert_eq!(of("tests/test_a.py::T::test_x PASSED    [ 33%]\ntests/test_a.py::test_y[1-2] FAILED [ 66%]\ntests/test_b.py::test_z SKIPPED (later) [100%]\n=== short test summary info ===\nFAILED tests/test_a.py::test_y[1-2] - assert 1 == 2\n", false), ["tests.test_a.T.test_x=passed", "tests.test_a.test_y[1-2]=failed", "tests.test_b.test_z=skipped"]);
        assert_eq!(of("test_x (tests.test_a.T.test_x) ... ok\ntest_y (tests.test_a.T.test_y) ... FAIL\ntest_z (tests.test_a.T.test_z) ... skipped 'later'\n\n----\nRan 3 tests in 0.001s\n\nFAILED (failures=1, skipped=1)\n", false), ["tests.test_a.T.test_x=passed", "tests.test_a.T.test_y=failed", "tests.test_a.T.test_z=skipped"]);
        // The same name twice, a crash after the tests, and nothing that names a test.
        assert_eq!(of("✔ a\n✖ a\n✔ a\n", false), ["a=failed"]);
        assert_eq!(of("✔ a\nSegmentation fault\n", false), ["a=passed", "error outside a test=failed"]);
        assert!(of("Tests: 3 passed\nok\nAll good\n", true).is_empty());
    }
}
