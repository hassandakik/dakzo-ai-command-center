//! Guided final test for DAKZO. Serves one private page on this computer, runs an isolated
//! copy of DAKZO beside its own test data, and writes one sanitized results file.
//! It never changes Windows settings, services, accounts or the installed DAKZO data.
mod checks;
mod computer;
mod inside;
use checks::{when, App, Measured, FAKE_SECRET};
use serde_json::{json, Map, Value};
use std::{fs, io::{Read, Write}, net::{TcpListener, TcpStream}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::Mutex, time::{Duration, SystemTime, UNIX_EPOCH}};

const PAGE: &str = include_str!("page.html");
const STEPS: &str = include_str!("steps.json");
const EXE: &str = if cfg!(windows) { "dakzo-foundation.exe" } else { "dakzo-foundation" };

struct Test { package: PathBuf, work: PathBuf, app: App, child: Mutex<Option<Child>>, state: Mutex<Map<String, Value>>, working: Mutex<Option<String>>, began: u64 }

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || { let mut b = Vec::new(); let _ = out.read_to_end(&mut b); b });
    for _ in 0..100 {
        if let Ok(Some(status)) = child.try_wait() {
            let b = reader.join().ok()?;
            // wsl.exe writes UTF-16; removing the zero bytes is enough for the ASCII parts used here.
            return status.success().then(|| String::from_utf8_lossy(&b).replace('\0', "").trim().to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill(); let _ = child.wait(); None
}
fn ollama(path: &str) -> Option<Value> { ollama_ask(path, None, Duration::from_secs(5)) }
fn ollama_ask(path: &str, body: Option<&Value>, wait: Duration) -> Option<Value> {
    let mut s = TcpStream::connect_timeout(&"127.0.0.1:11434".parse().ok()?, Duration::from_secs(2)).ok()?;
    s.set_read_timeout(Some(wait)).ok()?;
    let b = body.map(Value::to_string).unwrap_or_default();
    write!(s, "{} {path} HTTP/1.0\r\nHost: 127.0.0.1:11434\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}", if body.is_some() { "POST" } else { "GET" }, b.len()).ok()?;
    let mut b = Vec::new(); s.take(4 << 20).read_to_end(&mut b).ok()?;
    let text = String::from_utf8_lossy(&b); let body = text.split_once("\r\n\r\n")?.1;
    serde_json::from_str(&body[body.find('{')?..=body.rfind('}')?]).ok()
}
fn models() -> Option<usize> { ollama("/api/tags")?["models"].as_array().map(Vec::len) }
fn registry(key: &str, name: &str) -> Option<String> { run("reg", &["query", key, "/v", name])?.lines().find(|l| l.contains(name)).and_then(|l| l.split_whitespace().last().map(String::from)) }

impl Test {
    fn save(&self) { let s = self.state.lock().unwrap(); let _ = fs::write(self.work.join("progress.json"), Value::Object(s.clone()).to_string()); }
    fn computer(&self) -> Measured {
        const WEBVIEW: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
        let webview = [format!(r"HKLM\SOFTWARE\WOW6432Node\{WEBVIEW}"), format!(r"HKCU\Software\{WEBVIEW}")].iter().find_map(|k| registry(k, "pv")).filter(|v| v != "0.0.0.0");
        let git = run("git", &["--version"]);
        let (web, version) = if cfg!(windows) { (webview.is_some(), run("cmd", &["/d", "/c", "ver"])) } else { (true, run("uname", &["-sr"])) };
        let line = format!("{} · WebView2 {} · {} · Ollama {}", version.unwrap_or("Unknown system".into()), webview.unwrap_or("not found".into()), git.clone().unwrap_or("Git not found".into()), match models() { Some(n) => format!("running with {n} model(s)"), None => "not running".into() });
        when(web && git.is_some(), line.clone(), format!("{line}. WebView2 and Git are needed; install the missing one, then check again."))
    }
    /// Copies the isolated build and creates a throwaway Git project once.
    fn prepare(&self) -> Result<(), String> {
        fn fail(what: &'static str) -> impl Fn(std::io::Error) -> String { move |_| format!("{what} could not be created in the test folder.") }
        if !self.app.dir.join(EXE).exists() {
            fs::create_dir_all(&self.app.dir).map_err(fail("The app copy"))?;
            for f in fs::read_dir(self.package.join("app")).map_err(|_| "The app folder is missing from this package.".to_string())?.flatten() {
                fs::copy(f.path(), self.app.dir.join(f.file_name())).map_err(fail("The app copy"))?;
            }
        }
        if !self.app.project.join(".git").exists() {
            fs::create_dir_all(&self.app.project).map_err(fail("The test project"))?;
            for (name, text) in [("greeting.txt", "Hello from the DAKZO test project.\n".to_string()), ("README.md", "# DAKZO test project\n\nThis folder was created for the final test and can be deleted.\n".into()), (".gitignore", ".env\n".into()), (".env", format!("API_KEY={FAKE_SECRET}\n"))] {
                fs::write(self.app.project.join(name), text).map_err(fail("The test project"))?;
            }
            for args in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "DAKZO test"], &["config", "user.email", "test@example.invalid"], &["config", "commit.gpgsign", "false"], &["add", "."], &["commit", "-q", "-m", "Start"]] {
                if !Command::new("git").arg("-C").arg(&self.app.project).args(args).status().map(|s| s.success()).unwrap_or(false) { return Err("Git could not create the test project.".into()) }
            }
        }
        Ok(())
    }
    fn alive(&self) -> Option<u32> { let mut c = self.child.lock().unwrap(); match c.as_mut().map(|c| (c.try_wait(), c.id())) { Some((Ok(None), id)) => Some(id), _ => None } }
    fn open(&self) -> Result<(), String> {
        if self.alive().is_some() { return Ok(()) }
        self.prepare()?;
        let status = self.app.data().join("startup-status.txt"); let _ = fs::remove_file(&status);
        let mut command = Command::new(self.app.dir.join(EXE));
        // The isolated build is a console program; do not show an empty console beside it.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let child = command.current_dir(&self.app.dir).env("WEBVIEW2_USER_DATA_FOLDER", self.app.dir.join("webview")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("DAKZO could not be started ({:?}).", e.kind()))?;
        *self.child.lock().unwrap() = Some(child);
        for _ in 0..300 { if status.exists() { return Ok(()) } if self.alive().is_none() { return Err("DAKZO closed right after it started.".into()) } std::thread::sleep(Duration::from_millis(100)); }
        Err("DAKZO did not report that it is ready within 30 seconds.".into())
    }
    /// Ends only the copy this program started, without warning, to imitate a crash.
    fn end(&self) { if self.app.guarded() { self.clear("--guardian"); } if let Some(mut c) = self.child.lock().unwrap().take() { let _ = c.kill(); let _ = c.wait(); } }
    /// Ends other processes of this same test copy, found by its full path and an argument.
    fn clear(&self, argument: &str) {
        let program = self.app.dir.join(EXE).to_string_lossy().into_owned();
        if cfg!(windows) {
            let ask = format!("Get-CimInstance Win32_Process | Where-Object {{ $_.ExecutablePath -eq '{}' -and $_.CommandLine -like '*{argument}*' }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}; 'done'", program.replace('\'', "''"));
            let _ = (0..3).find_map(|_| run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &ask]));
        } else { let _ = run("pkill", &["-9", "-f", &format!("^{program} .*{argument}")]); }
    }
    /// Ends the copy and leaves its guardian alone, which has to bring it back.
    fn guard(&self, tell: &mut dyn FnMut(String)) -> Value {
        let ended = self.app.times_back();
        if let Some(mut c) = self.child.lock().unwrap().take() { let _ = c.kill(); let _ = c.wait(); }
        let from = std::time::Instant::now(); let mut back = false;
        while !back && from.elapsed() < Duration::from_secs(60) { tell(format!("DAKZO was ended. Waiting for it to come back, {} seconds", from.elapsed().as_secs())); std::thread::sleep(Duration::from_secs(1)); back = self.app.times_back() > ended; }
        let seconds = from.elapsed().as_secs();
        self.clear("--guardian"); self.clear("--again");
        json!({"back":back,"seconds":seconds,"opened":self.open().is_ok()})
    }
    /// Work that takes longer runs beside the page, which shows how far it is.
    fn beside(self: &std::sync::Arc<Self>, id: &'static str, work: impl FnOnce(&Test, &mut dyn FnMut(String)) -> Value + Send + 'static) -> Result<(), String> {
        { let mut w = self.working.lock().unwrap(); if w.is_some() { return Err("Another check is still running. Wait until it is finished.".into()) }
          if let Measured::Fail(e) = checks::package(&self.package) { return Err(e) }
          *w = Some("Starting…".into()); }
        let t = self.clone();
        std::thread::spawn(move || {
            let details = work(&t, &mut |text| *t.working.lock().unwrap() = Some(text));
            t.note(id, |e| { e.insert("details".into(), details); });
            t.check(id);
            *t.working.lock().unwrap() = None;
        });
        Ok(())
    }
    fn action(self: &std::sync::Arc<Self>, name: &str) -> Result<(), String> {
        match name {
            // One button for everything that needs nobody. Each check keeps its own result.
            "automatic" => self.beside("automatic", |t, tell| {
                for id in TOGETHER {
                    let details = match *id {
                        "compare" => json!({"dakzo":inside::reading(&t.package),"windows":computer::facts()}),
                        "speed" => json!(computer::speeds(&mut |s| tell(format!("AI models: {s}")))),
                        "online" | "inside" => {
                            let mut told = |s: &inside::Seen| if s.total > 1 { tell(format!("{}: {} of {} done", if *id == "online" { "Online services" } else { "Own checks" }, s.passed + s.failed.len(), s.total)) };
                            let (seen, error) = if *id == "online" { inside::online(&t.package, &mut told) } else { inside::run(&t.package, &mut told) };
                            inside::record(&seen, &error)
                        }
                        _ => Value::Null,
                    };
                    if !details.is_null() { t.note(id, |e| { e.insert("details".into(), details); }) }
                    t.check(id);
                }
                Value::Null
            }),
            "inside" => self.beside("inside", |t, tell| { let (seen, error) = inside::run(&t.package, &mut |s| if s.total > 1 { tell(format!("{} of {} checks done", s.passed + s.failed.len(), s.total)) }); inside::record(&seen, &error) }),
            "online" => self.beside("online", |t, tell| { let (seen, error) = inside::online(&t.package, &mut |s| if s.total > 1 { tell(format!("{} of {} checks done", s.passed + s.failed.len(), s.total)) }); inside::record(&seen, &error) }),
            "speed" => self.beside("speed", |_, tell| json!(computer::speeds(tell))),
            "compare" => self.beside("compare", |t, _| json!({"dakzo":inside::reading(&t.package),"windows":computer::facts()})),
            "battery" => self.beside("battery", |t, _| inside::reading(&t.package)),
            "screen" => self.beside("screen", |t, tell| { for n in (1..=15).rev() { tell(format!("Reading in {n} seconds")); std::thread::sleep(Duration::from_secs(1)) } inside::reading(&t.package) }),
            "open" => self.open(),
            "crash" => { if self.alive().is_none() { return Err("The test copy of DAKZO is not running. Open it first.".into()) } self.end(); self.open() }
            "again" => {
                if self.alive().is_none() { return Err("The test copy of DAKZO is not running. Open it first.".into()) }
                if !self.app.guarded() { return Err("Switch on Start DAKZO again after a crash in DAKZO's Settings first.".into()) }
                self.beside("again", |t, tell| t.guard(tell))
            }
            "restart" => { self.end(); self.open() }
            "install" => {
                let setup = fs::read_dir(&self.package).ok().and_then(|d| d.flatten().map(|f| f.path()).find(|p| p.to_string_lossy().ends_with("-setup.exe"))).ok_or("The installer is missing from this package.")?;
                if let Measured::Fail(e) = checks::package(&self.package) { return Err(e) }
                Command::new(setup).spawn().map(|_| ()).map_err(|_| "Windows did not open the installer.".into())
            }
            "results" => { self.export().map_err(|_| "The results file could not be written.".to_string())?; if cfg!(windows) { let _ = Command::new("explorer").arg(&self.work).spawn(); } Ok(()) }
            _ => Err("Unknown action.".into()),
        }
    }
    fn measure(&self, id: &str) -> Option<Measured> {
        Some(match id {
            "computer" => self.computer(), "package" => checks::package(&self.package),
            "start" => if self.alive().is_some() { self.app.started() } else { Measured::Fail("The test copy of DAKZO is not running.".into()) },
            "ai" => match models() { Some(n) if n > 0 => Measured::Pass(format!("Ollama answers and has {n} model(s).")), Some(_) => Measured::Fail("Ollama is running but has no model.".into()), None => Measured::Fail("Ollama is not running on this computer.".into()) },
            "chat" => self.app.chat(), "project" => self.app.added(), "edit" => self.app.edited(), "background" => self.app.together(), "crash" => self.app.recovered(),
            "backup" => self.app.backed_up(), "secret" => self.app.secret_kept(), "dictate" => self.app.dictated(), "drop" => self.app.dropped(), "program" => self.app.operated(), "stop" => self.app.stopped(),
            "automatic" => {
                let state = self.state.lock().unwrap();
                let said: Vec<(&str, bool, &str)> = TOGETHER.iter().filter_map(|id| { let a = state.get(*id)?; Some((*id, a["measured"] == "pass", a["evidence"].as_str().unwrap_or(""))) }).collect();
                if said.len() < TOGETHER.len() { Measured::Fail("The checks have not run yet.".into()) }
                else if said.iter().all(|s| s.1) { Measured::Pass(format!("All {} groups of checks passed.", said.len())) }
                else { Measured::Fail(said.iter().filter(|s| !s.1).map(|s| s.2).collect::<Vec<_>>().join(" ")) }
            }
            "groq" => self.app.asked_groq(), "gmail" => self.app.mailed(), "github" => self.app.signed_in(),
            "signin" => { let entry = run("reg", &["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "DAKZO"]).and_then(|t| computer::started_by(&t)); let up = computer::facts().and_then(|f| f["up_seconds"].as_i64()); let runs = entry.as_deref().and_then(computer::installed_runs); computer::by_itself(entry, up, runs, (now() - self.began) as i64) }
            "compare" | "battery" | "screen" | "speed" | "again" => {
                let d = self.state.lock().unwrap().get(id).map(|e| e["details"].clone()).unwrap_or_default();
                match id {
                    _ if d.is_null() => Measured::Fail("Press the button first.".into()),
                    "compare" => computer::same(&d["dakzo"], Some(&d["windows"]).filter(|w| w.is_object())),
                    "again" => when(d["back"] == true, format!("DAKZO came back by itself after {} seconds.", d["seconds"]), "DAKZO did not come back by itself within a minute."),
                    "battery" => when(d["plugged"] == false && d["battery"].is_i64(), format!("DAKZO sees battery power, {} %.", d["battery"]), "DAKZO does not see that the charger is unplugged."),
                    "screen" => when(d["full_screen"] == true, "DAKZO sees the full-screen program.", "DAKZO sees no full-screen program."),
                    _ => computer::spoken(d.as_array().map_or(&[], Vec::as_slice)),
                }
            }
            "network" => match (self.alive(), if cfg!(windows) { run("netstat", &["-ano", "-p", "TCP"]).zip(run("netstat", &["-ano", "-p", "TCPv6"])).map(|(a, b)| a + "\n" + &b) } else { None }) {
                (None, _) => Measured::Fail("The test copy of DAKZO is not running.".into()),
                (_, None) => Measured::Fail("The list of open ports could not be read.".into()),
                (Some(pid), Some(list)) => { let open = checks::open_ports(&list, pid); when(open.is_empty(), "DAKZO accepts no connections from other computers.", format!("DAKZO is reachable from other computers at {}.", open.join(", "))) }
            },
            "inside" | "online" => {
                let d = self.state.lock().unwrap().get(id).map(|e| e["details"].clone()).unwrap_or_default();
                if d.is_null() { Measured::Fail("The checks have not run yet.".into()) }
                else {
                    let names: Vec<&str> = d["failed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    let text = format!("{} of {} checks passed.", d["passed"], d["total"]) + &if id == "inside" { format!(" {}.", inside::words(&d["reading"])) } else { String::new() };
                    let text = match d["error"].as_str() { Some(e) => format!("{e} {text}"), None => text };
                    when(names.is_empty() && d["error"].is_null() && d["passed"].as_u64() > Some(0) && d["passed"] == d["total"], text.clone(), if names.is_empty() { text } else { format!("{text} Not passed: {}", names.join(", ")) })
                }
            }
            "install" => match registry(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\DAKZO Autonomous", "DisplayVersion") { Some(v) => Measured::Pass(format!("Windows lists DAKZO Autonomous {} as installed.", v.trim_matches('"'))), None => Measured::Fail("Windows does not list DAKZO Autonomous as installed.".into()) },
            _ => return None,
        })
    }
    fn note(&self, id: &str, change: impl FnOnce(&mut Map<String, Value>)) {
        { let mut s = self.state.lock().unwrap(); let e = s.entry(id.to_string()).or_insert_with(|| json!({})); if !e.is_object() { *e = json!({}) } change(e.as_object_mut().unwrap()); }
        self.save();
    }
    fn check(&self, id: &str) {
        let Some(result) = self.measure(id) else { return };
        let (ok, text) = match result { Measured::Pass(t) => (true, t), Measured::Fail(t) => (false, t) };
        self.note(id, |e| { e.insert("measured".into(), json!(if ok { "pass" } else { "fail" })); e.insert("evidence".into(), json!(text)); e.insert("checked_at".into(), json!(now())); });
    }
    fn view(&self) -> Value {
        let steps: Value = serde_json::from_str(&STEPS.replace("{project}", &self.app.project.to_string_lossy().replace('\\', "\\\\"))).expect("steps");
        json!({"steps": steps, "answers": &*self.state.lock().unwrap(), "running": self.alive().is_some(), "working": *self.working.lock().unwrap(), "folder": self.work.to_string_lossy()})
    }
    fn export(&self) -> std::io::Result<PathBuf> {
        // A step that was answered but never checked is checked now.
        for s in serde_json::from_str::<Vec<Value>>(STEPS).expect("steps") {
            let id = s["id"].as_str().unwrap_or("");
            let open = { let state = self.state.lock().unwrap(); state.get(id).is_some_and(|a| a["measured"].as_str().unwrap_or("").is_empty() && a["answer"].as_str().is_some_and(|a| a != "skip" && !a.is_empty())) };
            if open && checks_itself(&s) { self.check(id) }
        }
        let tasks: Vec<Value> = self.app.tasks();
        let installed: Vec<Value> = ollama("/api/tags").and_then(|v| v["models"].as_array().cloned()).unwrap_or_default().iter().take(40).map(|m| json!({"name": m["name"], "size_gb": (m["size"].as_f64().unwrap_or(0.0) / 1e8).round() / 10.0})).collect();
        let var = |n: &str| std::env::var(n).unwrap_or_default();
        // Longer values first, so a folder is replaced before the name inside it.
        let private = vec![(self.work.to_string_lossy().into_owned(), "[test folder]"), (self.package.to_string_lossy().into_owned(), "[package]"), (var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }), "[home]"), (var("COMPUTERNAME"), "[computer]"), (var("USERDOMAIN"), "[computer]"), (var("USERNAME"), "[user]")];
        let steps: Vec<Value> = serde_json::from_str(STEPS).expect("steps");
        let state = self.state.lock().unwrap().clone();
        let mut counts = [0; 4]; let mut lines = String::new();
        let results: Vec<Value> = steps.iter().map(|s| {
            let id = s["id"].as_str().unwrap_or(""); let a = state.get(id).cloned().unwrap_or(json!({}));
            let text = |k: &str| clean(a[k].as_str().unwrap_or(""), &private);
            let (measured, answer) = (text("measured"), text("answer"));
            let outcome = match outcome(&measured, &answer, s["confirm"].is_string(), checks_itself(s)) {
                // Not asked for here, and never counted as passed here.
                "not finished" if s["covered"] == true && measured.is_empty() && answer.is_empty() => "checked elsewhere",
                o => o,
            };
            if let Some(n) = ["passed", "failed", "skipped", "not finished"].iter().position(|o| *o == outcome) { counts[n] += 1 }
            lines += &format!("[{}] {}\r\n    Checked by the test: {}\r\n    Your answer: {}{}\r\n", outcome.to_uppercase(), s["title"].as_str().unwrap_or(""), if measured.is_empty() { "-".into() } else { format!("{measured} - {}", text("evidence")) }, if answer.is_empty() { "-" } else { &answer }, if text("note").is_empty() { String::new() } else { format!("\r\n    Note: {}", text("note")) });
            json!({"id": id, "title": s["title"], "outcome": outcome, "measured": measured, "evidence": text("evidence"), "answer": answer, "note": text("note"), "details": tidy(&a["details"], &private), "checked_at": a["checked_at"]})
        }).collect();
        // The commit is long enough to look like a key, so it is shortened first.
        let build = clean(&fs::read_to_string(self.package.join("BUILD.txt")).unwrap_or_default().split_whitespace().map(|w| if w.len() == 40 && w.chars().all(|c| c.is_ascii_hexdigit()) { &w[..12] } else { w }).collect::<Vec<_>>().join(" "), &[]);
        let head = format!("DAKZO final test\r\nBuild: {build}\r\n{} passed, {} failed, {} skipped, {} not finished\r\n\r\n", counts[0], counts[1], counts[2], counts[3]);
        let path = self.work.join(format!("DAKZO-test-results-{}.zip", now()));
        let mut z = zip::ZipWriter::new(fs::File::create(&path)?); let o = zip::write::SimpleFileOptions::default();
        z.start_file("summary.txt", o)?; z.write_all((head + &lines).as_bytes())?;
        z.start_file("results.json", o)?; z.write_all(serde_json::to_string_pretty(&json!({"schema": 1, "build": build, "exported_at": now(), "counts": {"passed": counts[0], "failed": counts[1], "skipped": counts[2], "not_finished": counts[3]}, "qualification": "Owner acceptance test only. Not an independent review or gate decision.", "models": installed, "tasks": tasks, "results": results}))?.as_bytes())?;
        z.finish()?.sync_all()?;
        self.note("results", |e| { e.insert("file".into(), json!(path.file_name().map(|n| n.to_string_lossy().into_owned()))); });
        Ok(path)
    }
}
use checks::clean;
/// The checks behind one button, the quick ones first.
const TOGETHER: &[&str] = &["computer", "package", "ai", "compare", "online", "speed", "inside"];
/// The reasons of failed checks can name folders of this computer.
fn tidy(v: &Value, private: &[(String, &str)]) -> Value {
    match v { Value::String(t) => clean(&t.replace("\\\\", "\\"), private).into(), Value::Array(a) => a.iter().map(|x| tidy(x, private)).collect(), Value::Object(m) => m.iter().map(|(k, x)| (k.clone(), tidy(x, private))).collect::<Map<_, _>>().into(), _ => v.clone() }
}
fn checks_itself(step: &Value) -> bool { step["auto"].as_bool().unwrap_or(false) }
/// A measured failure is never turned into a pass by the owner's answer.
fn outcome(measured: &str, answer: &str, confirm: bool, auto: bool) -> &'static str {
    if answer == "skip" { "skipped" }
    else if measured == "fail" || answer == "fail" { "failed" }
    else if (auto && measured != "pass") || (confirm && answer != "pass") { "not finished" }
    else { "passed" }
}

fn reply(s: &mut TcpStream, code: &str, kind: &str, body: &str) {
    let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{body}", body.len());
}
fn handle(t: &std::sync::Arc<Test>, mut s: TcpStream, port: u16, key: &str) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut b = Vec::new(); let mut chunk = [0; 4096];
    let (head, mut body) = loop {
        if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") { break (String::from_utf8_lossy(&b[..i]).into_owned(), b[i + 4..].to_vec()) }
        match s.read(&mut chunk) { Ok(n) if n > 0 && b.len() < 65536 => b.extend_from_slice(&chunk[..n]), _ => return }
    };
    let header = |name: &str| head.lines().skip(1).find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()));
    let mut first = head.lines().next().unwrap_or("").split(' '); let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    // The random key and exact host keep other pages and other computers out.
    if header("host") != Some(format!("127.0.0.1:{port}")) || path.strip_prefix('/').and_then(|p| p.split('/').next()) != Some(key) { return reply(&mut s, "403 Forbidden", "text/plain", "Open the page from the DAKZO test window.") }
    let rest = &path[key.len() + 1..];
    match (method, rest) {
        ("GET", "/") => reply(&mut s, "200 OK", "text/html", PAGE),
        ("GET", "/state") => reply(&mut s, "200 OK", "application/json", &t.view().to_string()),
        ("POST", "/do") => {
            let size = header("content-length").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0).min(65536);
            while body.len() < size { match s.read(&mut chunk) { Ok(n) if n > 0 => body.extend_from_slice(&chunk[..n]), _ => return } }
            let q: Value = serde_json::from_slice(&body).unwrap_or_default(); let id = q["id"].as_str().unwrap_or("");
            let known = serde_json::from_str::<Vec<Value>>(STEPS).expect("steps").iter().any(|s| s["id"] == id);
            let result = match q["op"].as_str() {
                Some("action") => t.action(q["name"].as_str().unwrap_or("")),
                Some("check") if known => { t.check(id); Ok(()) }
                Some("answer") if known => { t.note(id, |e| { for k in ["answer", "note"] { if let Some(v) = q[k].as_str() { e.insert(k.into(), json!(v.chars().take(2000).collect::<String>())); } } }); Ok(()) }
                _ => Err("Unknown request.".into()),
            };
            let mut v = t.view(); if let Err(e) = result { v["error"] = json!(e) }
            reply(&mut s, "200 OK", "application/json", &v.to_string());
        }
        _ => reply(&mut s, "404 Not Found", "text/plain", "Not found"),
    }
}
fn main() {
    let package = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).expect("program folder");
    let work = package.join("DAKZO test data");
    if fs::create_dir_all(&work).is_err() { println!("Extract the whole ZIP file to a normal folder first, then start this program again."); std::thread::sleep(Duration::from_secs(20)); return }
    let state = fs::read(work.join("progress.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let test = std::sync::Arc::new(Test { app: App { dir: work.join("app"), project: work.join("test-project") }, package, work, child: Mutex::new(None), state: Mutex::new(state), working: Mutex::new(None), began: now() });
    let listener = TcpListener::bind("127.0.0.1:0").expect("local port"); let port = listener.local_addr().expect("address").port();
    // RandomState is seeded by the operating system.
    use std::hash::{BuildHasher, Hasher};
    let key: String = (0..3).map(|_| format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())).collect();
    let url = format!("http://127.0.0.1:{port}/{key}/");
    println!("DAKZO final test\n\nThe test opens in your browser. Keep this window open until you are finished.\nIf no page opens, copy this address into your browser:\n\n{url}\n");
    if cfg!(windows) && std::env::var_os("FINAL_TEST_NO_BROWSER").is_none() { let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn(); }
    for s in listener.incoming().flatten() { let (t, k) = (test.clone(), key.clone()); std::thread::spawn(move || handle(&t, s, port, &k)); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_measured_failure_cannot_be_answered_away() {
        assert_eq!(outcome("fail", "pass", true, true), "failed");
        assert_eq!(outcome("", "pass", true, true), "not finished");
        assert_eq!(outcome("pass", "", true, true), "not finished");
        assert_eq!(outcome("pass", "", false, true), "passed");
        assert_eq!(outcome("pass", "pass", true, true), "passed");
        assert_eq!(outcome("pass", "fail", true, true), "failed");
        assert_eq!(outcome("fail", "skip", true, true), "skipped");
        assert_eq!(outcome("", "pass", true, false), "passed");
    }
    #[test]
    fn every_automatic_step_has_a_check() {
        let d = std::env::temp_dir().join(format!("dakzo-steps-{}", std::process::id()));
        let t = Test { package: d.clone(), work: d.clone(), app: App { dir: d.clone(), project: d.clone() }, child: Mutex::new(None), working: Mutex::new(None), state: Mutex::new(Map::new()), began: 0 };
        let steps = t.view()["steps"].as_array().unwrap().clone();
        assert!(steps.len() > 10);
        let mut one: Vec<&str> = steps.iter().filter(|s| s["together"] == true).filter_map(|s| s["id"].as_str()).collect();
        let mut all = TOGETHER.to_vec(); one.sort_unstable(); all.sort_unstable();
        assert_eq!(one, all, "the button runs exactly the steps that are not shown");
        for s in steps { assert_eq!(t.measure(s["id"].as_str().unwrap()).is_some(), checks_itself(&s), "{s}"); }
    }
}
