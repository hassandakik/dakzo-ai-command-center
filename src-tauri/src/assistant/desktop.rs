//! Work in other desktop programs, only in those the owner named and only
//! with the exact steps the owner approved. Programs that can run commands,
//! keep passwords or belong to Windows can never be named. A password is
//! neither read nor typed. Between any two steps it can be stopped.
use super::{browser::Step, desk::{self, Desk, Patient, Thing, Window}, permissions, store::{self, R}, Assistant, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{sync::{atomic::AtomicBool, Arc}, time::{Duration, Instant}};

/// Programs that can run anything, so that no list of steps would limit them.
const COMMANDS: &[&str] = &["cmd", "powershell", "powershell_ise", "pwsh", "windowsterminal", "wt", "conhost", "openconsole", "bash", "wsl", "mintty", "git-bash", "putty", "alacritty", "wezterm-gui", "hyper", "kitty", "tabby", "warp", "sh", "python", "pythonw", "node", "zed", "sublime_text", "notepad++", "eclipse", "goland64", "powertoys.powerlauncher", "rustdesk", "parsec", "vncviewer", "vmconnect", "code", "cursor", "windsurf", "devenv", "idea64", "pycharm64", "webstorm64", "rider64", "clion64", "studio64", "wscript", "cscript", "mshta", "rundll32", "autohotkey", "autohotkey64", "mstsc", "anydesk", "teamviewer", "vmware", "virtualbox", "virtualboxvm", "docker desktop"];
const WINDOWS: &[&str] = &["explorer", "regedit", "mmc", "taskmgr", "systemsettings", "control", "consent", "credentialuibroker", "logonui", "lockapp", "securityhealthsystray", "sechealthui", "msconfig", "msiexec", "perfmon", "resmon", "eventvwr", "applicationframehost", "searchhost", "startmenuexperiencehost", "shellexperiencehost", "textinputhost"];
/// The only programs in the folder of Windows that may be named.
const HARMLESS: &[&str] = &["notepad", "mspaint", "calc", "win32calc", "write", "wordpad", "charmap", "stikynot"];
const KEEPERS: &[&str] = &["keepass", "keepassxc", "bitwarden", "1password", "lastpass", "dashlane", "enpass", "nordpass", "proton pass", "protonpass", "roboform", "kleopatra", "gpa", "authy", "authy desktop", "ledger live", "exodus", "electrum"];
const BROWSERS: &[&str] = &["msedge", "chrome", "chromium", "firefox", "brave", "opera", "opera_gx", "vivaldi", "iexplore", "arc", "zen", "librewolf", "waterfox", "tor", "msedgewebview2"];
/// Names of fields that only the owner fills in, whatever the program says.
const PRIVATE: &[&str] = &["password", "passwort", "kennwort", "passcode", "passphrase", "pin", "cvv", "cvc", "card number", "credit card", "security code", "one-time code", "secret key", "private key", "recovery phrase", "mot de passe", "code secret", "numéro de carte", "كلمة المرور", "كلمة السر", "الرقم السري", "رقم البطاقة"];
/// Windows of one program that are looked at, and how much text a chat gets.
const WINDOWS_AT_ONCE: usize = 5;
const TEXT: usize = 3500;

fn stem(path: &str) -> String { let f = path.rsplit(['\\', '/']).next().unwrap_or(""); if f.to_ascii_lowercase().ends_with(".exe") { f[..f.len() - 4].to_owned() } else { f.to_owned() } }
/// The same program after an update: Store programs carry their version in the folder.
fn plain(path: &str) -> String {
    let low = path.replace('/', "\\").to_lowercase();
    let mut parts: Vec<String> = low.split('\\').map(str::to_owned).collect();
    if let Some(at) = parts.iter().position(|p| p == "windowsapps") { if let Some(p) = parts.get_mut(at + 1) { if let (Some((name, _)), Some((_, maker))) = (p.split_once('_'), p.rsplit_once('_')) { *p = format!("{name}_{maker}") } } }
    parts.join("\\")
}
/// Why a program can never be named.
fn never(path: &str) -> Option<&'static str> {
    let s = stem(path).to_lowercase();
    let is = |all: &[&str]| all.contains(&s.as_str());
    let of_windows = path.replace('/', "\\").to_lowercase().split('\\').nth(1) == Some("windows") && !is(HARMLESS);
    if is(BROWSERS) { Some("PROGRAM_IS_BROWSER") } else if is(COMMANDS) || s.contains("terminal") { Some("PROGRAM_RUNS_COMMANDS") } else if is(WINDOWS) || of_windows || s.is_empty() || s.contains("dakzo") { Some("PROGRAM_OF_THE_SYSTEM") } else if is(KEEPERS) || s.contains("password") { Some("PROGRAM_KEEPS_PASSWORDS") } else { None }
}
fn clean(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches(['…', ':', '.']).trim().to_lowercase() }
fn private(name: &str) -> bool { let n = format!(" {} ", clean(name).replace(|c: char| !c.is_alphanumeric() && c != '-', " ")); PRIVATE.iter().any(|p| n.contains(&format!(" {p} ")) || !p.is_ascii() && n.contains(p)) }
fn short(text: &str, n: usize) -> String { let t = text.split_whitespace().collect::<Vec<_>>().join(" "); if t.chars().count() > n { format!("{}…", t.chars().take(n).collect::<String>()) } else { t } }

type View = Vec<(Window, Vec<Thing>)>;
/// Every window of the program with its parts. Fields without a name get a number.
fn look(d: &dyn Desk, path: &str) -> R<View> {
    let mine: Vec<Window> = d.windows()?.into_iter().filter(|w| plain(&w.program) == plain(path)).take(WINDOWS_AT_ONCE).collect();
    if mine.is_empty() { return Err("PROGRAM_NOT_OPEN") }
    let (mut out, mut why, mut n): (View, _, _) = (Vec::new(), "PROGRAM_NOT_READABLE", 0);
    for w in mine {
        match d.things(&w) {
            Ok(mut all) => {
                for t in &mut all {
                    if t.kind == "field" { n += 1; if clean(&t.name).is_empty() { t.name = format!("Field {n}") } if private(&t.name) { (t.secret, t.value) = (true, None) } }
                }
                out.push((w, all));
            }
            Err(e) => why = e,
        }
    }
    if out.is_empty() { Err(why) } else { Ok(out) }
}
fn told(view: &View) -> String {
    let mut out = String::new();
    for (w, all) in view {
        out.push_str(&format!("Window “{}”\n", short(&w.title, 120)));
        let mut line = |title: &str, kinds: &[&str], show: &dyn Fn(&Thing) -> String| {
            let mut seen: Vec<String> = Vec::new();
            for t in all.iter().filter(|t| kinds.contains(&t.kind) && !t.name.trim().is_empty()) { let s = show(t); if !seen.contains(&s) { seen.push(s) } }
            if !seen.is_empty() { let more = seen.len().saturating_sub(40); seen.truncate(40); out.push_str(&format!("{title}: {}{}\n", seen.join(" | "), if more > 0 { format!(" | and {more} more") } else { String::new() })) }
        };
        let off = |t: &Thing| if t.enabled { "" } else { " (off)" };
        line("Fields", &["field", "list"], &|t| if t.secret { format!("{} (only by the owner)", short(&t.name, 60)) } else { format!("{} = “{}”{}", short(&t.name, 60), short(t.value.as_deref().unwrap_or(""), 300), off(t)) });
        line("Buttons", &["button", "link", "menu", "tab"], &|t| format!("{}{}", short(&t.name, 60), off(t)));
        line("Choices", &["choice"], &|t| format!("{} [{}]{}", short(&t.name, 60), if t.on == Some(true) { "x" } else { " " }, off(t)));
        line("Entries", &["entry"], &|t| format!("{}{}", short(&t.name, 80), if t.on == Some(true) { " (chosen)" } else { "" }));
        line("Text", &["text"], &|t| short(&t.name, 200));
    }
    if out.chars().count() > TEXT { out = out.chars().take(TEXT).collect::<String>() + "…\n" }
    out
}
/// The one part a step means. Two parts with the same name are never guessed at.
fn meant(view: &View, name: &str, fill: bool) -> R<(Window, Thing)> {
    let want = clean(name);
    let mut hits = view.iter().flat_map(|(w, all)| all.iter().map(move |t| (w, t))).filter(|(_, t)| if fill { ["field", "list"].contains(&t.kind) } else { !["field", "text"].contains(&t.kind) }).filter(|(_, t)| !want.is_empty() && clean(&t.name) == want);
    let Some((w, t)) = hits.next() else { return Err("PROGRAM_PART_MISSING") };
    if hits.next().is_some() { return Err("PROGRAM_PART_UNCLEAR") }
    if t.secret { return Err("PROGRAM_SECRET_FIELD") }
    Ok((w.clone(), t.clone()))
}
fn target(s: &Step) -> Option<(&str, bool)> { match s { Step::Fill(at, _) => Some((at, true)), Step::Click(at) => Some((at, false)), _ => None } }
/// What the owner approves: each step with what it changes, and which part it means now.
/// `window` is the one in which the first of them happens.
struct Plan { lines: Vec<String>, parts: Vec<Option<Vec<i32>>>, window: Option<Window> }
fn plan(view: &View, steps: &[Step]) -> R<Plan> {
    let (mut p, mut clicked) = (Plan { lines: vec![], parts: vec![], window: None }, false);
    for (n, s) in steps.iter().enumerate() {
        let part = match target(s) {
            Some((at, _)) if private(at) => return Err("PROGRAM_SECRET_FIELD"),
            Some((at, fill)) => match meant(view, at, fill) {
                Ok((w, t)) => { if p.window.is_none() { p.window = Some(w) } Some(t) }
                // A click may bring it up; before any click nothing will.
                Err("PROGRAM_PART_MISSING") if clicked => None,
                Err(e) => return Err(e),
            },
            None => None,
        };
        let note = match (&part, s) {
            (Some(t), Step::Fill(..)) => match t.value.as_deref().map(|v| short(v, 120)) { Some(v) if !v.is_empty() => format!(" (replaces “{v}”)"), _ => String::new() },
            (None, Step::Fill(..) | Step::Click(_)) => " (not on the screen yet)".into(),
            _ => String::new(),
        };
        p.lines.push(format!("{}. {s}{note}", n + 1));
        p.parts.push(part.filter(|_| !clicked).map(|t| t.id));
        clicked |= matches!(s, Step::Click(_));
    }
    Ok(p)
}
struct Done { steps: usize, failed: Option<&'static str>, text: String }
/// Does the approved steps one after the other and stops at the first that does not fit.
fn run(d: &dyn Desk, path: &str, steps: &[Step], plan: &Plan, stop: &dyn Fn() -> bool) -> Done {
    let mut done = Done { steps: 0, failed: None, text: String::new() };
    let wait = d.pause();
    let (mut acted, over) = (false, AtomicBool::new(false));
    for (s, part) in steps.iter().zip(&plan.parts) {
        let end = Instant::now() + wait * 14;
        let one = || -> R<()> {
            let view = look(d, path)?;
            match s {
                Step::Expect(text) | Step::Absent(text) => { let there = clean(&told(&view)).contains(&clean(text)); return if there == matches!(s, Step::Expect(_)) { Ok(()) } else { Err("PROGRAM_NOT_AS_EXPECTED") } }
                _ => {}
            }
            let (at, fill) = target(s).ok_or("BROWSER_STEP_REJECTED")?;
            let (w, t) = meant(&view, at, fill)?;
            // The title counts too: the same window can show another document by now.
            if !acted && plan.window.as_ref() != Some(&w) { return Err("PROGRAM_CHANGED") }
            if part.as_ref().is_some_and(|id| *id != t.id) { return Err("PROGRAM_CHANGED") }
            if !t.enabled { return Err("PROGRAM_PART_OFF") }
            if stop() { return Err("CANCELLED") }
            match s { Step::Fill(_, text) => d.fill(&w, &t.id, text, &over), _ => d.press(&w, &t.id, &over) }
        };
        let result = loop {
            if stop() { break Err("CANCELLED") }
            match one() {
                // It may still be on its way.
                Err("PROGRAM_PART_MISSING" | "PROGRAM_NOT_AS_EXPECTED" | "PROGRAM_PART_OFF" | "PROGRAM_MINIMISED") if Instant::now() < end => std::thread::sleep(wait),
                r => break r,
            }
        };
        let result = result.and_then(|()| {
            std::thread::sleep(wait);
            // What was written is read again; some programs change or refuse it silently.
            if let Step::Fill(at, text) = s { if let Ok((_, t)) = look(d, path).and_then(|v| meant(&v, at, true)) { if t.value.is_some_and(|v| clean(&v) != clean(text)) { return Err("PROGRAM_TOOK_OTHER_TEXT") } } }
            Ok(())
        });
        if let Err(e) = result { done.failed = Some(e); break }
        done.steps += 1;
        acted |= target(s).is_some();
    }
    done.text = look(d, path).map(|v| told(&v)).unwrap_or_else(|_| "No window of the program is open now.\n".into());
    done
}

fn programs(db: &Connection) -> R<Vec<(String, String, String, Value)>> { Ok(store::rows(db, "SELECT id,name,data,updated_ms FROM records WHERE kind='program' ORDER BY name", &[])?.into_iter().map(|r| { let d: Value = r["data"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default(); let s = |v: &Value| v.as_str().unwrap_or("").to_owned(); (s(&r["id"]), s(&r["name"]), s(&d["path"]), json!({"used":d["used"].as_i64().unwrap_or(0),"last_ms":r["updated_ms"]})) }).collect()) }
/// The programs a chat may be told about; none while the permission is off.
pub(super) fn allowed(inner: &Inner, db: &Connection) -> Vec<String> { if permissions::on(db, "desktop") && inner.desk().is_ok() { programs(db).unwrap_or_default().into_iter().map(|p| p.1).collect() } else { Vec::new() } }
impl Inner {
    fn desk(&self) -> R<Arc<dyn Desk>> {
        #[cfg(test)] if let Some(d) = self.pretend_desk.lock().unwrap().clone() { return Ok(d) }
        desk::here().map(Arc::from).ok_or("DESKTOP_ONLY_WINDOWS")
    }
}
impl super::engine::Run {
    /// Reads a named program, or does the steps in it that the owner approved.
    pub(super) fn program(&mut self, name: &str, steps: &Value) -> Result<String, String> {
        let ready = (|| -> R<_> {
            let (path, name) = { let db = self.inner.db()?; permissions::need(&db, "desktop")?; programs(&db)?.into_iter().find(|p| clean(&p.1) == clean(name)).map(|p| (p.2, p.1)).ok_or("PROGRAM_NOT_APPROVED")? };
            if let Some(why) = never(&path) { return Err(why) }
            let steps = super::browser::steps(steps)?;
            if steps.iter().any(|x| super::redact::redact(&x.to_string()) != x.to_string()) { return Err("WEB_ADDRESS_HAS_SECRET") }
            Ok((path, name, steps, self.inner.desk()?))
        })();
        let (inner, control) = (self.inner.clone(), self.control.clone());
        let stop: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(move || control.cancel.load(std::sync::atomic::Ordering::Acquire) || (inner.fence)().is_err() || !inner.db().is_ok_and(|db| permissions::on(&db, "desktop")));
        let (path, name, steps, desk) = match ready { Ok(v) => v, Err(code) => { let a = self.begin("program", "Program", "Refusing a program", name)?; self.end(a, Err(code))?; return Err(code.into()) } };
        let desk = Patient { desk, stop: stop.clone(), most: Duration::from_secs(20) };
        self.guard()?;
        let a = self.begin("program", &name, "Reading a program's window", &path)?;
        let view = look(&desk, &path);
        let view = match view { Ok(v) => v, Err(code) => return self.close(a, Err(code)) };
        if steps.is_empty() { self.program_used(&path)?; return self.close(a, Ok(super::redact::redact(&told(&view)))) }
        let ready = match plan(&view, &steps) { Ok(p) => { self.end(a, Ok(""))?; p } Err(code) => { let now = super::redact::redact(&told(&view)); let _ = self.close(a, Err(code)); return Ok(format!("NOT DONE: {code}. No step was done. What is there now:\n{now}")) } };
        let titles: Vec<String> = view.iter().map(|v| short(&v.0.title, 120)).collect();
        self.approval("program", "Do this in another program?", "DAKZO does exactly these steps in this program, once and in this order, and stops at the first that does not fit. DAKZO cannot undo them; the program may be able to.", json!({"program":format!("{name} · {path}"),"window":titles.join(" · "),"files":ready.lines}))?;
        self.guard()?;
        let a = self.begin("program", &name, "Working in a program", &ready.lines.join("\n"))?;
        self.program_used(&path)?;
        let done = run(&desk, &path, &steps, &ready, stop.as_ref());
        let text = super::redact::redact(&done.text);
        match done.failed {
            None => self.close(a, Ok(format!("All {} steps were done. What is there now:\n{text}", steps.len()))),
            Some(code) => {
                self.end(a, Err(code))?;
                // The owner must see what was already done before it stopped.
                let b = self.begin("program", &name, "Steps that were done before it stopped", &ready.lines[..done.steps].join("\n"))?;
                self.end(b, Ok(&format!("{} / {}", done.steps, steps.len())))?;
                if code == "CANCELLED" { return Err(code.into()) }
                // No error text: what the window says comes from outside.
                Ok(format!("NOT FINISHED: {code}. {} of {} steps were done, then it stopped. What is there now:\n{text}", done.steps, steps.len()))
            }
        }
    }
    fn program_used(&self, path: &str) -> R<()> {
        let db = self.inner.db()?;
        permissions::used(&db, "desktop")?;
        store::exec(&db, "UPDATE records SET updated_ms=?1,data=json_set(data,'$.used',coalesce(json_extract(data,'$.used'),0)+1) WHERE kind='program' AND json_extract(data,'$.path')=?2", &[&store::now_ms(), &path]).map(|_| ())
    }
}
impl Assistant {
    pub(super) fn programs(&self) -> R<Value> {
        let desk = self.inner.desk();
        let open = desk.as_ref().ok().and_then(|d| d.windows().ok()).unwrap_or_default();
        let db = self.inner.db()?;
        let named = programs(&db)?;
        let mut others: Vec<Value> = Vec::new();
        for w in &open { if named.iter().all(|p| plain(&p.2) != plain(&w.program)) && others.iter().all(|o| plain(o["path"].as_str().unwrap_or("")) != plain(&w.program)) { others.push(json!({"path":w.program,"name":stem(&w.program),"title":short(&w.title, 80),"never":never(&w.program)})) } }
        let all: Vec<Value> = named.iter().map(|p| json!({"id":p.0,"name":p.1,"path":p.2,"used":p.3["used"],"last_ms":p.3["last_ms"],"open":open.iter().any(|w| plain(&w.program) == plain(&p.2))})).collect();
        Ok(json!({"on":permissions::on(&db, "desktop"),"why":desk.err(),"programs":all,"open":others}))
    }
    /// Only a program that is open now, so that nobody names one by a typing error.
    pub(super) fn add_program(&self, path: &str) -> R<Value> {
        (self.inner.fence)()?;
        permissions::need(&*self.inner.db()?, "desktop")?;
        if let Some(why) = never(path) { return Err(why) }
        let path = self.inner.desk()?.windows()?.into_iter().map(|w| w.program).find(|p| plain(p) == plain(path)).ok_or("PROGRAM_NOT_OPEN")?;
        let (db, now) = (self.inner.db()?, store::now_ms());
        let all = programs(&db)?;
        if all.iter().any(|p| plain(&p.2) == plain(&path)) { return Err("PROGRAM_ALREADY_THERE") }
        let mut name = stem(&path);
        if all.iter().any(|p| clean(&p.1) == clean(&name)) { name = path.rsplit(['\\', '/']).take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ") }
        store::exec(&db, "INSERT INTO records VALUES(?1,NULL,NULL,'program',?2,'',?3,?4,?4)", &[&store::id(), &name, &json!({"path":path}).to_string(), &now])?;
        super::ledger::add(&self.inner, &db, "permission", "Allowed a desktop program", &path)?;
        Ok(json!({"name":name}))
    }
    pub(super) fn remove_program(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        let r = store::row(&db, "SELECT json_extract(data,'$.path') AS path FROM records WHERE id=?1 AND kind='program'", &[&id])?;
        store::one(&db, "DELETE FROM records WHERE id=?1 AND kind='program'", &[&id])?;
        super::ledger::add(&self.inner, &db, "permission", "No longer allows a desktop program", r["path"].as_str().unwrap_or(""))?;
        Ok(Value::Null)
    }
}

/// A desktop for tests: one small order program and a few others.
#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::sync::{atomic::Ordering, Mutex};
    #[derive(Default)]
    pub(in super::super) struct Pretend { pub name: Mutex<String>, pub gift: Mutex<bool>, pub question: Mutex<bool>, pub log: Mutex<Vec<String>>, pub swapped: Mutex<bool>, pub other: Mutex<bool>, pub slow: AtomicBool }
    pub(in super::super) const ORDERS: &str = "C:\\Program Files\\Orders\\Orders.exe";
    fn w(handle: usize, program: &str, title: &str) -> Window { Window { handle, process: handle as u32 / 10, program: program.into(), title: title.into() } }
    impl Desk for Pretend {
        fn pause(&self) -> Duration { Duration::from_millis(20) }
        fn windows(&self) -> R<Vec<Window>> {
            let mut all = vec![w(10, ORDERS, if *self.other.lock().unwrap() { "Orders – old" } else { "Orders – new" }), w(20, "C:\\Windows\\System32\\cmd.exe", "Prompt"), w(30, "C:\\Program Files\\Mozilla Firefox\\firefox.exe", "Bank")];
            if *self.question.lock().unwrap() { all.insert(0, w(11, ORDERS, "Really?")) }
            Ok(all)
        }
        fn things(&self, x: &Window) -> R<Vec<Thing>> {
            let t = |id: i32, kind: &'static str, name: &str, value: Option<&str>| Thing { id: vec![id], kind, name: name.into(), value: value.map(str::to_owned), enabled: true, ..Default::default() };
            Ok(match x.handle {
                10 => vec![t(if *self.swapped.lock().unwrap() { 99 } else { 1 }, "field", "Customer:", Some(&self.name.lock().unwrap())), t(2, "field", "Password", Some("hunter-visible")), t(3, "field", "", Some("note")), Thing { on: Some(*self.gift.lock().unwrap()), ..t(4, "choice", "Gift", None) }, t(5, "button", "Send order…", None), t(6, "button", "Remove", None), t(7, "button", "Remove", None)],
                11 => vec![t(8, "text", "Send it now?", None), t(9, "button", "Yes", None), t(12, "button", "No", None)],
                _ => panic!("another program was read"),
            })
        }
        fn press(&self, x: &Window, id: &[i32], over: &AtomicBool) -> R<()> {
            if self.slow.load(Ordering::Acquire) { std::thread::sleep(Duration::from_millis(400)); if over.load(Ordering::Acquire) { return Err("CANCELLED") } }
            self.log.lock().unwrap().push(format!("press {} {}", x.handle, id[0]));
            match id[0] { 4 => { let mut g = self.gift.lock().unwrap(); *g = !*g } 5 => *self.question.lock().unwrap() = true, 9 | 12 => *self.question.lock().unwrap() = false, _ => {} }
            Ok(())
        }
        fn fill(&self, _: &Window, id: &[i32], text: &str, _: &AtomicBool) -> R<()> { self.log.lock().unwrap().push(format!("fill {} {text}", id[0])); *self.name.lock().unwrap() = if text == "too long" { "too".into() } else { text.into() }; Ok(()) }
    }
    fn steps(v: Value) -> Vec<Step> { super::super::browser::steps(&v).unwrap() }
    #[test]
    fn some_programs_can_never_be_named_and_updates_keep_the_same_name() {
        for (p, why) in [("C:\\Windows\\System32\\CMD.EXE", "PROGRAM_RUNS_COMMANDS"), ("C:\\x\\chrome.exe", "PROGRAM_IS_BROWSER"), ("C:\\Windows\\explorer.exe", "PROGRAM_OF_THE_SYSTEM"), ("D:\\KeePassXC.exe", "PROGRAM_KEEPS_PASSWORDS"), ("C:\\a\\dakzo-foundation.exe", "PROGRAM_OF_THE_SYSTEM"), ("c:/windows/system32/odbcad32.exe", "PROGRAM_OF_THE_SYSTEM"), ("C:\\x\\My Terminal.exe", "PROGRAM_RUNS_COMMANDS"), ("C:\\x\\Password Safe.exe", "PROGRAM_KEEPS_PASSWORDS")] { assert_eq!(never(p), Some(why), "{p}") }
        assert_eq!((never("C:\\Windows\\System32\\notepad.exe"), never(ORDERS)), (None, None));
        let store = |v: &str| format!("C:\\Program Files\\WindowsApps\\Microsoft.WindowsNotepad_{v}_x64__8wekyb3d8bbwe\\Notepad\\Notepad.exe");
        assert_eq!(plain(&store("11.1.0")), plain(&store("11.2.5")));
        assert_ne!(plain(&store("11.1.0")), plain(&store("11.1.0").replace("8wekyb3d8bbwe", "other")));
        for (n, yes) in [("Password:", true), ("PIN", true), ("Opinion", false), ("Card number *", true), ("كلمة المرور", true), ("Customer", false)] { assert_eq!(private(n), yes, "{n}") }
    }
    #[test]
    fn steps_are_exact_checked_again_and_stopped_at_the_first_that_does_not_fit() {
        let d = Pretend::default();
        *d.name.lock().unwrap() = "Old".into();
        let view = look(&d, ORDERS).unwrap();
        let text = told(&view);
        assert!(text.contains("Customer: = “Old”") && text.contains("Password (only by the owner)") && text.contains("Field 3 = “note”") && text.contains("Gift [ ]") && !text.contains("hunter"), "{text}");
        // Refused before anything happens: unclear, missing or secret.
        for (s, why) in [(json!([{"action":"click","target":"Remove"}]), "PROGRAM_PART_UNCLEAR"), (json!([{"action":"click","target":"Yes"}]), "PROGRAM_PART_MISSING"), (json!([{"action":"fill","target":"Password","value":"x"}]), "PROGRAM_SECRET_FIELD"), (json!([{"action":"click","target":"Send order"},{"action":"fill","target":"New PIN","value":"1"}]), "PROGRAM_SECRET_FIELD")] { assert_eq!(plan(&view, &steps(s)).err(), Some(why)) }
        let all = steps(json!([{"action":"fill","target":"customer","value":"Sam Ali"},{"action":"click","target":"Gift"},{"action":"click","target":"Send order"},{"action":"click","target":"Yes"}]));
        let p = plan(&view, &all).unwrap();
        assert_eq!(p.lines, ["1. Fill “customer” with “Sam Ali” (replaces “Old”)", "2. Click “Gift”", "3. Click “Send order”", "4. Click “Yes” (not on the screen yet)"]);
        let r = run(&d, ORDERS, &all, &p, &|| false);
        assert_eq!((r.steps, r.failed, d.log.lock().unwrap().join(",")), (4, None, "fill 1 Sam Ali,press 10 4,press 10 5,press 11 9".into()));
        // Another field took the place of the approved one meanwhile.
        d.log.lock().unwrap().clear();
        *d.swapped.lock().unwrap() = true;
        assert_eq!((run(&d, ORDERS, &all, &p, &|| false).failed, d.log.lock().unwrap().len()), (Some("PROGRAM_CHANGED"), 0));
        *d.swapped.lock().unwrap() = false;
        // The same window shows another document meanwhile.
        *d.other.lock().unwrap() = true;
        assert_eq!((run(&d, ORDERS, &all, &p, &|| false).failed, d.log.lock().unwrap().len()), (Some("PROGRAM_CHANGED"), 0));
        *d.other.lock().unwrap() = false;
        // The program keeps something else than what was written.
        let one = steps(json!([{"action":"fill","target":"Customer","value":"too long"},{"action":"click","target":"Gift"}]));
        let p = plan(&look(&d, ORDERS).unwrap(), &one).unwrap();
        let r = run(&d, ORDERS, &one, &p, &|| false);
        assert_eq!((r.steps, r.failed), (0, Some("PROGRAM_TOOK_OTHER_TEXT")));
        // A stop between two steps leaves the rest undone.
        d.log.lock().unwrap().clear();
        let two = steps(json!([{"action":"click","target":"Gift"},{"action":"click","target":"Send order"}]));
        let p = plan(&look(&d, ORDERS).unwrap(), &two).unwrap();
        let r = run(&d, ORDERS, &two, &p, &|| !d.log.lock().unwrap().is_empty());
        assert_eq!((r.steps, r.failed, d.log.lock().unwrap().len()), (1, Some("CANCELLED"), 1));
        assert_eq!(look(&d, "C:\\not\\open.exe").err(), Some("PROGRAM_NOT_OPEN"));
    }
    #[test]
    fn a_program_that_hangs_holds_nothing_up_and_is_not_pressed_afterwards() {
        let d = Arc::new(Pretend::default());
        let one = steps(json!([{"action":"click","target":"Gift"}]));
        let p = plan(&look(d.as_ref(), ORDERS).unwrap(), &one).unwrap();
        d.slow.store(true, Ordering::Release);
        let asked = Arc::new(AtomicBool::new(false));
        let stop = { let asked = asked.clone(); Arc::new(move || asked.load(Ordering::Acquire)) };
        let start = Instant::now();
        let r = run(&Patient { desk: d.clone(), stop: stop.clone(), most: Duration::from_millis(100) }, ORDERS, &one, &p, &|| false);
        assert_eq!((r.steps, r.failed), (0, Some("PROGRAM_NOT_ANSWERING")));
        let later = { let asked = asked.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(100)); asked.store(true, Ordering::Release) }) };
        let r = run(&Patient { desk: d.clone(), stop: stop.clone(), most: Duration::from_secs(20) }, ORDERS, &one, &p, stop.as_ref());
        assert_eq!((r.steps, r.failed), (0, Some("CANCELLED")));
        assert!(start.elapsed() < Duration::from_secs(5));
        later.join().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(d.log.lock().unwrap().is_empty(), "nothing is pressed once nobody waits");
    }
    #[cfg(windows)]
    mod real {
        use super::*;
        use windows::{core::{w, PCWSTR}, Win32::{Foundation::{HWND, LPARAM, LRESULT, WPARAM}, UI::WindowsAndMessaging::*}};
        unsafe extern "system" fn answer(h: HWND, m: u32, p: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_COMMAND && p.0 & 0xffff == 5 { let mut b = [0u16; 200]; let n = GetWindowTextW(GetDlgItem(Some(h), 2).unwrap(), &mut b) as usize; let t: Vec<u16> = "Saved: ".encode_utf16().chain(b[..n].iter().copied()).chain([0]).collect(); let _ = SetWindowTextW(GetDlgItem(Some(h), 6).unwrap(), PCWSTR(t.as_ptr())); }
            DefWindowProcW(h, m, p, l)
        }
        /// Not a check: the window the next one works in, as a program of its own.
        #[test]
        #[ignore = "started by another_process_is_used_from_reading_to_the_last_step"]
        fn stand_in_window() {
            unsafe {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), lpszClassName: w!("DakzoStandIn"), ..Default::default() });
                let top = CreateWindowExW(Default::default(), w!("DakzoStandIn"), w!("DAKZO stand-in"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 420, 260, None, None, None, None).unwrap();
                for (id, class, text, style, y) in [(1, w!("STATIC"), w!("Name:"), 0, 10), (2, w!("EDIT"), w!(""), 0x10080, 30), (3, w!("STATIC"), w!("Login:"), 0, 60), (4, w!("EDIT"), w!("7391"), 0x100a0, 80), (5, w!("BUTTON"), w!("Save"), 0x10000, 110), (6, w!("STATIC"), w!("Nothing saved"), 0, 150)] {
                    CreateWindowExW(Default::default(), class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), 10, y, 300, 22, Some(top), Some(HMENU(id as *mut _)), None, None).unwrap();
                }
                SetTimer(Some(top), 1, 40_000, None);
                let mut m = MSG::default();
                // Windows has timers of its own in here.
                while GetMessageW(&mut m, None, 0, 0).0 > 0 && !(m.message == WM_TIMER && m.hwnd == top && m.wParam.0 == 1) { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            }
        }
        #[test]
        fn another_process_is_used_from_reading_to_the_last_step() {
            let me = std::env::current_exe().unwrap();
            struct End(std::process::Child);
            let said = std::env::temp_dir().join(format!("dakzo-stand-in-{}", std::process::id()));
            let out = std::fs::File::create(&said).unwrap();
            impl Drop for End { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
            let mut end = End(std::process::Command::new(&me).args(["--ignored", "--exact", "assistant::desktop::tests::real::stand_in_window"]).stderr(out.try_clone().unwrap()).stdout(out).spawn().unwrap());
            let d = Patient { desk: Arc::from(desk::here().unwrap()), stop: Arc::new(|| false), most: Duration::from_secs(20) };
            let me = super::super::super::plain(&me);
            let until = Instant::now() + Duration::from_secs(20);
            let view = loop { match look(&d, &me) { Ok(v) if meant(&v, "Save", false).is_ok() => break v, r => { assert!(Instant::now() < until, "{:?} {me} {:?} {:?} {:?}", r.err(), end.0.try_wait(), std::fs::read_to_string(&said), d.windows().map(|all| all.into_iter().map(|w| (w.program, w.title)).collect::<Vec<_>>())); std::thread::sleep(Duration::from_millis(200)) } } };
            let text = told(&view);
            println!("{text}");
            assert!(!text.contains("7391") && text.contains("Login: (only by the owner)"), "{text}");
            let all = steps(json!([{"action":"fill","target":"Name","value":"Sam Ali"},{"action":"click","target":"Save"},{"action":"expect","target":"Saved: Sam Ali"}]));
            let p = plan(&view, &all).unwrap();
            let r = run(&d, &me, &all, &p, &|| false);
            println!("{}", r.text);
            assert_eq!((r.steps, r.failed), (3, None), "{}", r.text);
            drop(end);
            let _ = std::fs::remove_file(&said);
            assert_eq!(look(&d, &me).err(), Some("PROGRAM_NOT_OPEN"));
        }
    }
}
