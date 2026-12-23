//! Starts a new application from approved requirements: a small program that
//! really runs, one test per requirement, a build pipeline, deployment files
//! and a Git repository. Tests of requirements nobody has built yet fail on
//! purpose, so nothing looks finished before it is. No packages are fetched
//! and no code is run here.
use super::{delivery::Step, files, redact, store::R, Assistant};
use serde_json::{json, Value};
use std::path::Path;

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
            add("src/app.js", format!("// Decides the answer to a request. It knows nothing about the network, so\n// tests can call it directly.\nexport function answer(method, path) {{\n  if (method === 'GET' && path === '/health') return {{status: 200, body: {{ok: true}}}};\n  if (method === 'GET' && path === '/') return {{status: 200, body: {{name: {}}}}};\n  return {{status: 404, body: {{error: 'not found'}}}};\n}}\n", quoted(name)));
            add("src/server.js", "import {createServer} from 'node:http';\nimport {answer} from './app.js';\n\nconst port = Number(process.env.PORT || 3000);\ncreateServer((request, response) => {\n  const {status, body} = answer(request.method, new URL(request.url, 'http://localhost').pathname);\n  response.writeHead(status, {'content-type': 'application/json'});\n  response.end(JSON.stringify(body));\n}).listen(port, () => console.log(`Listening on port ${port}`));\n".into());
            add("test/app.test.js", "import assert from 'node:assert/strict';\nimport {test} from 'node:test';\nimport {answer} from '../src/app.js';\n\ntest('the health check answers', () => assert.equal(answer('GET', '/health').status, 200));\ntest('an unknown path is refused', () => assert.equal(answer('GET', '/nothing').status, 404));\n".into());
            add("test/requirements.test.js", format!("import assert from 'node:assert/strict';\nimport {{test}} from 'node:test';\n\n// One test per requirement. Replace each failure by a real check when it is built.\n{}", numbered.iter().map(|(id, r)| format!("test({}, () => assert.fail('Not built yet'));\n", quoted(&format!("{id} {}", files::clip(r, 100).lines().next().unwrap_or(""))))).collect::<String>()));
        }
        "python" => {
            (run, test, image, command) = ("python -m app.server", "python tests/run.py", "python:3.12-slim", "[\"python\", \"-m\", \"app.server\"]");
            add("requirements.txt", "# No packages are needed yet.\n".into());
            add("app/__init__.py", String::from("\"\"\"The application.\"\"\"\n"));
            add("app/answers.py", format!("\"\"\"Decides the answer to a request, without knowing about the network.\"\"\"\n\n\ndef answer(method, path):\n    if method == \"GET\" and path == \"/health\":\n        return 200, {{\"ok\": True}}\n    if method == \"GET\" and path == \"/\":\n        return 200, {{\"name\": {}}}\n    return 404, {{\"error\": \"not found\"}}\n", quoted(name)));
            add("app/server.py", "\"\"\"Serves the answers over HTTP.\"\"\"\nimport json\nimport os\nfrom http.server import BaseHTTPRequestHandler, ThreadingHTTPServer\n\nfrom app.answers import answer\n\n\nclass Handler(BaseHTTPRequestHandler):\n    def do_GET(self):\n        status, body = answer(\"GET\", self.path.split(\"?\")[0])\n        data = json.dumps(body).encode()\n        self.send_response(status)\n        self.send_header(\"content-type\", \"application/json\")\n        self.send_header(\"content-length\", str(len(data)))\n        self.end_headers()\n        self.wfile.write(data)\n\n\nif __name__ == \"__main__\":\n    port = int(os.environ.get(\"PORT\", \"3000\"))\n    print(f\"Listening on port {port}\")\n    ThreadingHTTPServer((\"0.0.0.0\", port), Handler).serve_forever()\n".into());
            add("tests/__init__.py", "\"\"\"Tests.\"\"\"\n".into());
            add("tests/test_app.py", "import unittest\n\nfrom app.answers import answer\n\n\nclass App(unittest.TestCase):\n    def test_health_answers(self):\n        self.assertEqual(answer(\"GET\", \"/health\")[0], 200)\n\n    def test_unknown_path_is_refused(self):\n        self.assertEqual(answer(\"GET\", \"/nothing\")[0], 404)\n".into());
            add("tests/test_requirements.py", format!("import unittest\n\n\n# One test per requirement. Replace each failure by a real check when it is built.\nclass Requirements(unittest.TestCase):\n{}", numbered.iter().map(|(id, r)| format!("    def test_{}(self):\n        self.fail({})\n", id.to_lowercase().replace('-', "_"), quoted(&format!("Not built yet: {}", files::clip(r, 100).lines().next().unwrap_or(""))))).collect::<Vec<_>>().join("\n")));
            add("tests/run.py", "\"\"\"Runs all tests and writes report.xml in the JUnit format.\"\"\"\nimport pathlib\nimport sys\nimport unittest\nfrom xml.sax.saxutils import quoteattr\n\nROOT = pathlib.Path(__file__).resolve().parent.parent\nsys.path.insert(0, str(ROOT))\n\n\nclass Result(unittest.TextTestResult):\n    def __init__(self, *args):\n        super().__init__(*args)\n        self.lines = []\n\n    def note(self, test, inner=\"\"):\n        self.lines.append(f\"<testcase name={quoteattr(test.id())}>{inner}</testcase>\")\n\n    def addSuccess(self, test):\n        super().addSuccess(test)\n        self.note(test)\n\n    def addFailure(self, test, error):\n        super().addFailure(test, error)\n        self.note(test, \"<failure/>\")\n\n    def addError(self, test, error):\n        super().addError(test, error)\n        self.note(test, \"<error/>\")\n\n    def addSkip(self, test, reason):\n        super().addSkip(test, reason)\n        self.note(test, \"<skipped/>\")\n\n\nsuite = unittest.defaultTestLoader.discover(str(ROOT / \"tests\"), top_level_dir=str(ROOT))\nresult = unittest.TextTestRunner(resultclass=Result).run(suite)\n(ROOT / \"report.xml\").write_text(\"<testsuite>\" + \"\".join(result.lines) + \"</testsuite>\\n\")\nsys.exit(not result.wasSuccessful())\n".into());
        }
        _ => return Err("APP_KIND_UNKNOWN"),
    }
    add(".gitignore", "node_modules/\n__pycache__/\nreport.xml\n.env\n".into());
    add("README.md", format!("# {name}\n\n## Requirements\n\n{list}\n## Use\n\n- Start: `{run}` and open <http://localhost:3000/health>\n- Test: `{test}` writes `report.xml`\n\nTests of requirements that are not built yet fail on purpose.\n"));
    add("docs/ARCHITECTURE.md", format!("# Architecture\n\n| Part | Task | May use |\n| --- | --- | --- |\n| `{0}` | Decides every answer; no network, no files | nothing |\n| `{1}` | Speaks HTTP and passes requests on | the part above |\n\nEvery requirement has a test that carries its number.\n", if kind == "node" { "src/app.js" } else { "app/answers.py" }, if kind == "node" { "src/server.js" } else { "app/server.py" }));
    add("Dockerfile", format!("FROM {image}\nWORKDIR /app\nCOPY . .\nENV PORT=3000\nEXPOSE 3000\nUSER {}\nCMD {command}\n", if kind == "node" { "node" } else { "nobody" }));
    add(".dockerignore", ".git\nnode_modules\nreport.xml\n.env\n".into());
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
        assert!(std::fs::read_to_string(root.join("test/requirements.test.js")).unwrap().contains("test(\"REQ-001 Customers can \\\"order\\\" tea\""));
        let d = b.ask(json!({"do":"delivery","project_id":p["id"],"work":{"step":"look"}})).unwrap();
        assert_eq!((d["requirements"].as_array().unwrap().len(), d["ready"].clone()), (2, json!(false)));
        assert_eq!(create(reqs), Err("CLONE_FOLDER_EXISTS"));
        assert!(serde_json::from_str::<Value>(&std::fs::read_to_string(root.join("package-lock.json")).unwrap()).is_ok());
    }
}
