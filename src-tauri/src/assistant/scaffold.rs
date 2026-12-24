//! Starts a new application from approved requirements: a small program that
//! really runs, one test per requirement, a build pipeline, deployment files
//! and a Git repository. Tests of requirements nobody has built yet fail on
//! purpose, so nothing looks finished before it is. No packages are fetched
//! and no code is run here.
use super::{delivery::Step, files, redact, store::R, Assistant};
use serde_json::{json, Value};
use std::path::Path;

/// A checkout on Windows may have changed the line ends.
fn part(t: &str) -> String { t.replace('\r', "") }
/// The one file that says what the application can do, with an example that a
/// small model can follow.
const NODE_ACTIONS: &str = "// What this application can do. The page shows a form for every action.
// `input` holds what was typed into the fields, as text; a field written like
// 'amount:number' gives input.amount as a number. `data` is kept between
// starts; put lists into it. End with done(...) or refuse('Why not.').
//
// An example of an action:
//   'Add a note': {
//     fields: ['text'],
//     run(input, data) {
//       if (!input.text) return refuse('A text is needed.');
//       data.notes ??= [];
//       data.notes.push({text: input.text});
//       return done(data.notes);
//     },
//   },
import {done, refuse} from './replies.js';

";
const PYTHON_ACTIONS: &str = "\"\"\"What this application can do. The page shows a form for every action.

`entered` holds what was typed into the fields, as text; a field written like
'amount:number' gives entered['amount'] as a number. `data` is kept between
starts; put lists into it. End with done(...) or refuse('Why not.').

An example of an action:
    def add_note(entered, data):
        if not entered['text']:
            return refuse('A text is needed.')
        data.setdefault('notes', []).append({'text': entered['text']})
        return done(data['notes'])

    ACTIONS = {'Add a note': {'fields': ['text'], 'run': add_note}}
\"\"\"
from app.replies import done, refuse  # noqa: F401

";
/// Which file holds the actions, and the test file of one requirement. Each
/// has its own: small files are what a small model gets right.
pub(super) fn places(kind: &str, requirement: usize) -> (&'static str, String) { if kind == "node" { ("src/app.js", format!("test/req-{requirement:03}.test.js")) } else { ("app/actions.py", format!("tests/test_req_{requirement:03}.py")) } }
type Files = Vec<(String, String)>;
fn slug(name: &str) -> String { let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect(); s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-") }
fn quoted(t: &str) -> String { json!(t).to_string() }

/// Every file of the new application. The same input gives the same files.
fn files_for(kind: &str, name: &str, requirements: &[String]) -> R<Files> {
    let short = slug(name);
    let numbered: Vec<(String, &String)> = requirements.iter().enumerate().map(|(n, r)| (format!("REQ-{:03}", n + 1), r)).collect();
    let list: String = numbered.iter().map(|(id, r)| format!("- **{id}** {r}\n")).collect();
    let mut out: Files = Vec::new();
    let mut add = |p: &str, t: String| out.push((p.into(), t));
    let (run, test, image, command);
    match kind {
        "node" => {
            (run, test, image, command) = ("npm start", "npm test", "node:22-slim", "[\"node\", \"src/server.js\"]");
            add("package.json", format!("{{\n  \"name\": {},\n  \"version\": \"0.1.0\",\n  \"private\": true,\n  \"type\": \"module\",\n  \"scripts\": {{\n    \"start\": \"node src/server.js\",\n    \"test\": \"node --test --test-reporter=junit --test-reporter-destination=report.xml\"\n  }},\n  \"engines\": {{ \"node\": \">=20\" }}\n}}\n", quoted(&short)));
            add("package-lock.json", format!("{{\n  \"name\": {0},\n  \"version\": \"0.1.0\",\n  \"lockfileVersion\": 3,\n  \"requires\": true,\n  \"packages\": {{\n    \"\": {{ \"name\": {0}, \"version\": \"0.1.0\", \"engines\": {{ \"node\": \">=20\" }} }}\n  }}\n}}\n", quoted(&short)));
            add("src/app.js", format!("{NODE_ACTIONS}export const name = {};\nexport const actions = {{\n  // The actions of this application go here.\n}};\n", quoted(name)));
            add("src/replies.js", part(include_str!("../../templates/app/replies.js")));
            add("src/answers.js", part(include_str!("../../templates/app/answers.js")));
            add("src/server.js", part(include_str!("../../templates/app/server.js")));
            add("src/page.html", part(include_str!("../../templates/app/page.html")));
            add("test/app.test.js", part(include_str!("../../templates/app/app.test.js")));
            for (n, (id, r)) in numbered.iter().enumerate() { add(&places(kind, n + 1).1, format!("import assert from 'node:assert/strict';\nimport {{test}} from 'node:test';\nimport {{act}} from '../src/answers.js';\n\n// `act` runs an action like the page does. An example of a check:\n//   const data = {{}};\n//   assert.equal(act('Add a note', {{text: 'Milk'}}, data).ok, true);\n//   assert.equal(data.notes[0].text, 'Milk');\n//   assert.equal(act('Add a note', {{text: ''}}, data).ok, false);\ntest({}, () => {{\n  assert.fail('{id} is not built yet');\n}});\n", quoted(&format!("{id} {}", files::clip(r, 100).lines().next().unwrap_or(""))))) }
        }
        "python" => {
            (run, test, image, command) = ("python -m app.server", "python tests/run.py", "python:3.12-slim", "[\"python\", \"-m\", \"app.server\"]");
            add("requirements.txt", "# No packages are needed yet.\n".into());
            add("app/__init__.py", String::from("\"\"\"The application.\"\"\"\n"));
            add("app/actions.py", format!("{PYTHON_ACTIONS}NAME = {}\nACTIONS = {{\n    # The actions of this application go here.\n}}\n", quoted(name)));
            add("app/replies.py", part(include_str!("../../templates/app/replies.py")));
            add("app/answers.py", part(include_str!("../../templates/app/answers.py")));
            add("app/server.py", part(include_str!("../../templates/app/server.py")));
            add("app/page.html", part(include_str!("../../templates/app/page.html")));
            add("tests/test_app.py", part(include_str!("../../templates/app/test_app.py")));
            add("tests/__init__.py", "\"\"\"Tests.\"\"\"\n".into());
            for (n, (id, r)) in numbered.iter().enumerate() { add(&places(kind, n + 1).1, format!("import unittest\n\nfrom app.answers import act\n\n\n# `act` runs an action like the page does. An example of a check:\n#     data = {{}}\n#     self.assertTrue(act('Add a note', {{'text': 'Milk'}}, data)['ok'])\n#     self.assertEqual(data['notes'][0]['text'], 'Milk')\n#     self.assertFalse(act('Add a note', {{'text': ''}}, data)['ok'])\nclass Requirement(unittest.TestCase):\n    def test_{}(self):\n        self.fail({})\n", id.to_lowercase().replace('-', "_"), quoted(&format!("{id} is not built yet: {}", files::clip(r, 100).lines().next().unwrap_or(""))))) }
            add("tests/run.py", "\"\"\"Runs all tests and writes report.xml in the JUnit format.\"\"\"\nimport pathlib\nimport sys\nimport unittest\nfrom xml.sax.saxutils import quoteattr\n\nROOT = pathlib.Path(__file__).resolve().parent.parent\nsys.path.insert(0, str(ROOT))\n\n\nclass Result(unittest.TextTestResult):\n    def __init__(self, *args):\n        super().__init__(*args)\n        self.lines = []\n\n    def note(self, test, inner=\"\"):\n        self.lines.append(f\"<testcase name={quoteattr(test.id())}>{inner}</testcase>\")\n\n    def addSuccess(self, test):\n        super().addSuccess(test)\n        self.note(test)\n\n    def addFailure(self, test, error):\n        super().addFailure(test, error)\n        self.note(test, \"<failure/>\")\n\n    def addError(self, test, error):\n        super().addError(test, error)\n        self.note(test, \"<error/>\")\n\n    def addSkip(self, test, reason):\n        super().addSkip(test, reason)\n        self.note(test, \"<skipped/>\")\n\n\nsuite = unittest.defaultTestLoader.discover(str(ROOT / \"tests\"), top_level_dir=str(ROOT))\nresult = unittest.TextTestRunner(resultclass=Result).run(suite)\n(ROOT / \"report.xml\").write_text(\"<testsuite>\" + \"\".join(result.lines) + \"</testsuite>\\n\")\nsys.exit(not result.wasSuccessful())\n".into());
        }
        _ => return Err("APP_KIND_UNKNOWN"),
    }
    add(".gitignore", "node_modules/\n__pycache__/\nreport.xml\n.env\ndata.json\ndata.json.new\n".into());
    add("README.md", format!("# {name}\n\n## Requirements\n\n{list}\n## Use\n\n- Start: `{run}` and open <http://localhost:3000>\n- What was entered is kept in `data.json` beside the application. Only this computer can open the page; `HOST=0.0.0.0` opens it to the network.\n- Test: `{test}` writes `report.xml`\n\nTests of requirements that are not built yet fail on purpose. In a container the data lasts only until it is replaced, unless `DATA_FILE` points to a lasting place.\n"));
    let (doing, core, server) = if kind == "node" { ("src/app.js", "src/answers.js", "src/server.js") } else { ("app/actions.py", "app/answers.py", "app/server.py") };
    add("docs/ARCHITECTURE.md", format!("# Architecture\n\n| Part | Task | May use |\n| --- | --- | --- |\n| `{doing}` | What the application can do: one action per entry; no network, no files | nothing |\n| `{core}` | Runs an action and drops what a refused one changed | the part above |\n| `{server}` | Serves the page, passes requests on, keeps the data in one file | the parts above |\n\nThe page builds its forms from the actions. Every requirement has a test that carries its number.\n"));
    add("Dockerfile", format!("FROM {image}\nWORKDIR /app\nCOPY . .\nENV PORT=3000 HOST=0.0.0.0 DATA_FILE=/tmp/data.json\nEXPOSE 3000\nUSER {}\nCMD {command}\n", if kind == "node" { "node" } else { "nobody" }));
    add(".dockerignore", ".git\nnode_modules\nreport.xml\n.env\ndata.json\n".into());
    add("render.yaml", format!("services:\n  - type: web\n    name: {short}\n    runtime: docker\n    healthCheckPath: /health\n    autoDeployTrigger: \"off\"\n"));
    let setup = if kind == "node" { "      - uses: actions/setup-node@v4\n        with:\n          node-version: 22\n      - run: npm ci\n" } else { "      - uses: actions/setup-python@v5\n        with:\n          python-version: \"3.12\"\n" };
    add(".github/workflows/test.yml", format!("name: Test\non: [push, pull_request]\npermissions:\n  contents: read\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n{setup}      - run: {test}\n"));
    out.sort();
    Ok(out)
}
struct Wanted { files: Files, folder: String, requirements: Vec<String> }
fn wanted(kind: &str, name: &str, requirements: &[String]) -> R<Wanted> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) || slug(name).is_empty() || slug(name).len() > 60 { return Err("APP_NAME_REJECTED") }
    let requirements: Vec<String> = requirements.iter().map(|r| r.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|r| !r.is_empty()).collect();
    if requirements.is_empty() || requirements.len() > 100 || requirements.iter().any(|r| r.chars().count() < 5 || r.len() > 1000) { return Err("APP_REQUIREMENTS_REJECTED") }
    if requirements.iter().any(|r| redact::redact(r) != *r) { return Err("PROPOSAL_HAS_SECRET") }
    Ok(Wanted { files: files_for(kind, name, &requirements)?, folder: slug(name), requirements })
}
fn seal(w: &Wanted, into: &str) -> String { files::sha(json!([into, w.folder, w.files, w.requirements]).to_string().as_bytes()) }

impl Assistant {
    /// Shows exactly what would be created. Nothing is written.
    pub(super) fn plan_app(&self, kind: &str, name: &str, into: &str, requirements: &[String]) -> R<Value> {
        let w = wanted(kind, name, requirements)?;
        let at = files::root(into)?.join(&w.folder);
        if at.exists() { return Err("CLONE_FOLDER_EXISTS") }
        Ok(json!({"folder":super::plain(&at),"files":w.files.iter().map(|(p, t)| json!({"path":p,"text":t})).collect::<Vec<_>>(),"seal":seal(&w, into)}))
    }
    /// Creates what the owner saw: folder, files, repository with one commit
    /// and a working branch, project, numbered requirements.
    pub(super) fn create_app(&self, kind: &str, name: &str, into: &str, requirements: &[String], approved: &str) -> R<Value> {
        (self.inner.fence)()?;
        let w = wanted(kind, name, requirements)?;
        if seal(&w, into) != approved { return Err("APP_CHANGED") }
        let parent = files::root(into)?;
        if parent.starts_with(&self.inner.dir) { return Err("PROJECT_PATH_REJECTED") }
        let at = parent.join(&w.folder);
        std::fs::create_dir(&at).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "CLONE_FOLDER_EXISTS" } else { "FOLDER_UNAVAILABLE" })?;
        let done = (|| {
            for (path, text) in &w.files {
                let full = at.join(path);
                std::fs::create_dir_all(full.parent().ok_or("FILE_WRITE_FAILED")?).and_then(|_| std::fs::write(&full, text)).map_err(|_| "FILE_WRITE_FAILED")?;
            }
            start(&at)?;
            self.call(super::Request::AddProject { path: super::plain(&at), name: Some(name.trim().into()) })
        })();
        // Only the folder made above is taken away again.
        let project = match done { Ok(p) => p, Err(code) => { let _ = std::fs::remove_dir_all(&at); return Err(code) } };
        let id = project["id"].as_str().unwrap_or("").to_owned();
        for r in &w.requirements { self.delivery(&id, Step::Require { id: None, text: r.clone(), rule: false })?; }
        self.make_profile(&id)?;
        Ok(project)
    }
}
/// Repository with the first commit on `main` and work on `development`.
fn start(at: &Path) -> R<()> {
    let git = |args: &[&str]| -> R<bool> { Ok(files::git(at, args, false, &|| false)?.ok) };
    let must = |args: &[&str]| -> R<()> { if git(args)? { Ok(()) } else { Err("APP_GIT_FAILED") } };
    must(&["-c", "init.templateDir=", "init", "--quiet", "--initial-branch=main"])?;
    must(&["add", "--all"])?;
    let known = git(&["config", "user.email"])? && git(&["config", "user.name"])?;
    let mut args = if known { vec![] } else { vec!["-c", "user.name=DAKZO", "-c", "user.email=dakzo@localhost.invalid"] };
    args.extend(["commit", "--quiet", "--no-verify", "-m", "Start the application"]);
    must(&args)?;
    must(&["checkout", "--quiet", "-b", "development"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::services::Bench;
    /// The started application really runs: its page, one action, the data
    /// after a new start, and its own tests, in both languages.
    #[test]
    fn a_started_application_serves_its_page_and_keeps_its_data() {
        use std::{io::{BufRead, BufReader, Read, Write}, net::TcpStream, process::{Command, Stdio}};
        struct End(std::process::Child);
        impl Drop for End { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
        for (kind, action) in [("node", "'Lend a book': {fields: ['title'], run(input, data) { if (!input.title) return refuse('A title is needed.'); (data.books ??= []).push({title: input.title}); return done(data.books); }},"), ("python", "'Lend a book': {'fields': ['title'], 'run': lambda e, d: (d.setdefault('books', []).append({'title': e['title']}) or done(d['books'])) if e['title'] else refuse('A title is needed.')},")] {
            // DAKZO needs neither; a computer of an owner may lack them.
            #[cfg(windows)] if !Command::new(kind).arg("--version").output().is_ok_and(|o| o.status.success()) { println!("{kind} is not installed here, so its application was not started"); continue }
            let at = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("dakzo-made-{}", super::super::store::id()));
            for (f, t) in files_for(kind, "Lent \"books\"", &["A lent book is saved".into()]).unwrap() { let f = at.join(f); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap() }
            let python = if cfg!(windows) { "python" } else { "python3" };
            let (doing, _) = places(kind, 1);
            let test = |at: &Path| if kind == "node" { Command::new("node").args(["--test"]).env_remove("NODE_TEST_CONTEXT").current_dir(at).output().unwrap() } else { Command::new(python).arg("tests/run.py").current_dir(at).output().unwrap() };
            let all = |o: std::process::Output| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            let first = all(test(&at));
            assert!(first.contains("REQ-001 is not built yet") && (first.contains("fail 1") || first.contains("failures=1")), "{first}");
            let text = std::fs::read_to_string(at.join(doing)).unwrap();
            let mark = if kind == "node" { "// The actions of this application go here." } else { "# The actions of this application go here." };
            assert_eq!(text.matches(mark).count(), 1);
            std::fs::write(at.join(doing), text.replace(mark, action)).unwrap();
            let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            let start = || {
                let mut c = if kind == "node" { let mut c = Command::new("node"); c.arg("src/server.js"); c } else { let mut c = Command::new(python); c.args(["-m", "app.server"]); c };
                let mut c = End(c.current_dir(&at).env("PORT", port.to_string()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap());
                let mut l = String::new();
                BufReader::new(c.0.stdout.take().unwrap()).read_line(&mut l).unwrap();
                assert!(l.contains("http://localhost:"), "{l}");
                c
            };
            let ask = |way: &str, kind: &str, body: &str| {
                for _ in 0..100 {
                    let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) else { std::thread::sleep(std::time::Duration::from_millis(30)); continue };
                    s.write_all(format!("{way} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
                    let mut t = String::new();
                    s.read_to_string(&mut t).unwrap();
                    return t;
                }
                panic!("no answer")
            };
            let js = "application/json";
            let run = start();
            assert!(ask("GET /", "", "").contains("<main></main>") && ask("GET /actions", "", "").contains("Lent \\\"books\\\""));
            let made = ask("POST /act", js, r#"{"action":"Lend a book","input":{"title":" Dune "}}"#);
            assert!(made.contains("200") && made.contains("\"Dune\""), "{made}");
            let no = ask("POST /act", js, r#"{"action":"Lend a book","input":{"title":" "}}"#);
            assert!(no.contains(" 409 ") && no.contains("A title is needed."), "{no}");
            assert!(ask("POST /act", "text/plain", r#"{"action":"Lend a book","input":{"title":"x"}}"#).contains(" 415 ") && ask("POST /act", js, r#"{"action":"toString"}"#).contains(" 404 "));
            drop(run);
            let run = start();
            let made = ask("POST /act", js, r#"{"action":"Lend a book","input":{"title":"Emma"}}"#);
            assert!(made.contains("Dune") && made.contains("Emma"), "kept after a new start: {made}");
            drop(run);
            std::fs::remove_dir_all(at).unwrap();
        }
    }
    #[test]
    fn an_application_starts_with_git_tests_deployment_and_open_requirements() {
        let b = Bench::new();
        let into = b.dir.to_string_lossy().into_owned();
        let ask = |v: Value| b.call(json!({"op":"work","request":v}));
        let wish = |kind: &str, reqs: Value| json!({"do":"plan_app","kind":kind,"name":"Tea Shop","into":into,"requirements":reqs});
        assert_eq!(ask(wish("node", json!([]))), Err("APP_REQUIREMENTS_REJECTED"));
        assert_eq!(ask(wish("cobol", json!(["Customers can order tea"]))), Err("APP_KIND_UNKNOWN"));
        let python = ask(wish("python", json!(["Customers can order tea"]))).unwrap().to_string();
        assert!(python.contains("def test_req_001") && python.contains("tests/run.py"));
        let reqs = json!(["Customers can \"order\" tea", "Staff see open orders"]);
        let plan = ask(wish("node", reqs.clone())).unwrap();
        assert!(!b.dir.join("tea-shop").exists(), "showing writes nothing");
        let create = |reqs: Value| { let mut v = wish("node", reqs); v["do"] = "create_app".into(); v["approved"] = plan["seal"].clone(); ask(v) };
        assert_eq!(create(json!(["Something else entirely"])), Err("APP_CHANGED"));
        b.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(create(reqs.clone()), Err("EMERGENCY_STOP_LATCHED"));
        b.stop.store(false, std::sync::atomic::Ordering::SeqCst);
        let p = create(reqs.clone()).unwrap();
        let root = b.dir.join("tea-shop");
        let g = |args: &[&str]| files::git(&root, args, false, &|| false).unwrap().text;
        assert_eq!((g(&["branch", "--show-current"]), g(&["status", "--porcelain"]), g(&["rev-list", "--count", "main"])), ("development".into(), String::new(), "1".into()));
        for f in plan["files"].as_array().unwrap() { assert_eq!(std::fs::read_to_string(root.join(f["path"].as_str().unwrap())).unwrap(), f["text"].as_str().unwrap()) }
        for f in ["Dockerfile", "render.yaml", ".github/workflows/test.yml", "docs/ARCHITECTURE.md"] { assert!(root.join(f).exists(), "{f}") }
        assert!(std::fs::read_to_string(root.join("test/req-001.test.js")).unwrap().contains("test(\"REQ-001 Customers can \\\"order\\\" tea\""));
        let d = b.ask(json!({"do":"delivery","project_id":p["id"],"work":{"step":"look"}})).unwrap();
        assert_eq!((d["requirements"].as_array().unwrap().len(), d["ready"].clone()), (2, json!(false)));
        assert_eq!(create(reqs), Err("CLONE_FOLDER_EXISTS"));
        assert!(serde_json::from_str::<Value>(&std::fs::read_to_string(root.join("package-lock.json")).unwrap()).is_ok());
    }
}
