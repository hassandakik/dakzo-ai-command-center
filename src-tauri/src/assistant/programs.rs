//! Works in other programs the owner named, through the interface Windows
//! offers to screen readers. Parts are found by their visible names; nothing is
//! typed or clicked at a place on the screen, so it cannot hit something else.
//! Reading needs the permission, every action an approval with the exact steps.
//! Terminals, browsers, system tools and password stores stay closed.
use super::{browser::Step, permissions, store::{self, R}, Assistant};
use serde_json::{json, Value};
use std::{sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc}, time::{Duration, Instant}};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Window { handle: i64, pid: u32, pub title: String, path: String }
#[derive(Clone, Debug, PartialEq)]
struct Part { at: usize, name: String, kind: &'static str, value: String, private: bool, on: bool }
/// What this needs from the system. `act` works on the parts of the last look.
trait Screen {
    fn windows(&mut self) -> R<Vec<Window>>;
    fn parts(&mut self, w: &Window) -> R<Vec<Part>>;
    fn act(&mut self, part: &Part, value: Option<&str>) -> R<()>;
}

/// Programs in which typed text can become a command, that hold sign-ins, or
/// that control the computer itself.
const CLOSED: &[&str] = &["cmd", "powershell", "powershell_ise", "pwsh", "windowsterminal", "wt", "openconsole", "conhost", "wsl", "wslhost", "wslg", "bash", "sh", "mintty", "git-bash", "putty", "kitty", "alacritty", "wezterm-gui", "hyper", "tabby", "warp",
    "python", "pythonw", "node", "wscript", "cscript", "mshta", "rundll32", "autohotkey", "code", "code - insiders", "cursor", "windsurf", "devenv", "idea64", "pycharm64", "webstorm64", "rider64", "clion64", "goland64", "eclipse", "zed", "sublime_text", "notepad++",
    "msedge", "msedgewebview2", "chrome", "chromium", "firefox", "brave", "opera", "vivaldi", "arc", "iexplore", "tor", "librewolf", "waterfox",
    "keepass", "keepassxc", "1password", "bitwarden", "lastpass", "dashlane", "enpass", "nordpass", "protonpass", "roboform", "authy desktop",
    "mstsc", "teamviewer", "anydesk", "rustdesk", "parsec", "vmconnect", "virtualbox", "virtualboxvm", "vmware", "vncviewer", "docker desktop", "ollama app",
    "consent", "credentialuibroker", "logonui", "lockapp", "sechealthui", "applicationframehost", "systemsettings", "textinputhost", "shellexperiencehost", "startmenuexperiencehost", "searchhost", "processhacker", "systeminformer", "procexp", "procexp64", "autoruns", "autoruns64"];
/// The only programs of Windows itself that may be named.
const HARMLESS: &[&str] = &["notepad", "mspaint", "calc", "win32calc", "write", "wordpad", "charmap", "stikynot"];

fn stem(path: &str) -> String { let last = path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase(); last.strip_suffix(".exe").unwrap_or(&last).to_owned() }
/// The same program again, also after the Store put a newer version beside it.
fn identity(path: &str) -> String {
    let low = path.replace('/', "\\").to_lowercase();
    let mut parts: Vec<String> = low.split('\\').map(str::to_owned).collect();
    if let Some(n) = parts.iter().position(|p| p == "windowsapps") { if let Some(p) = parts.get_mut(n + 1) { let w: Vec<&str> = p.split('_').collect(); if w.len() >= 3 { *p = format!("{}_{}", w[0], w[w.len() - 1]) } } }
    parts.join("\\")
}
fn closed(path: &str) -> bool {
    let (s, low) = (stem(path), path.replace('/', "\\").to_lowercase());
    let own = std::env::current_exe().is_ok_and(|p| identity(&super::plain(&p)) == identity(path));
    let store = low.contains("\\windowsapps\\");
    let system = !store && low.split('\\').nth(1).is_some_and(|d| d == "windows" || d == "winnt");
    s.is_empty() || own || s.starts_with("dakzo") || CLOSED.contains(&s.as_str()) || s.contains("terminal") || s.contains("password") || system && !HARMLESS.contains(&s.as_str())
}
fn clean(t: &str) -> String { t.replace('&', "").split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches([':', '…', '.', ' ']).to_lowercase() }
const FIELDS: &[&str] = &["field", "text area", "choice", "check"];
const BUTTONS: &[&str] = &["button", "check", "choice", "link", "menu", "tab", "entry"];
/// The one part a step means. Two of the same name are never guessed between.
fn find<'a>(parts: &'a [Part], step: &Step) -> R<&'a Part> {
    let (name, kinds) = match step { Step::Fill(n, _) => (n, FIELDS), Step::Click(n) => (n, BUTTONS), _ => return Err("PROGRAM_PART_MISSING") };
    let want = clean(name);
    let mut all = parts.iter().filter(|p| kinds.contains(&p.kind) && clean(&p.name) == want);
    let one = all.next().ok_or("PROGRAM_PART_MISSING")?;
    if all.next().is_some() { return Err("PROGRAM_PART_TWICE") }
    if one.private { return Err("PROGRAM_PART_PRIVATE") }
    if !one.on { return Err("PROGRAM_PART_FIXED") }
    Ok(one)
}
/// Fields without a name get a number, so that they can be meant at all.
fn named(mut parts: Vec<Part>) -> Vec<Part> {
    let mut n = 0;
    for p in &mut parts { if FIELDS.contains(&p.kind) { n += 1; if clean(&p.name).is_empty() { p.name = format!("Field {n}") } } if p.private { p.value.clear() } }
    parts
}
fn told(w: &Window, parts: &[Part]) -> String {
    let mut out = format!("Window “{}”\n", super::files::clip(&w.title, 200));
    let mut before = String::new();
    for p in parts {
        let line = match (p.private, FIELDS.contains(&p.kind)) {
            (true, _) => format!("[{}] {} (private, filled only by the owner)", p.kind, p.name),
            (_, true) => format!("[{}] {} = “{}”{}", p.kind, p.name, super::files::clip(&p.value, 4000), if p.on { "" } else { " (cannot be changed now)" }),
            _ if clean(&p.name).is_empty() => continue,
            _ => format!("[{}] {}{}", p.kind, super::files::clip(&p.name, 400), if p.on || p.kind == "text" { "" } else { " (not available now)" }),
        };
        if line == before { continue }
        if out.len() + line.len() > 9000 { out.push_str("[more parts were left out]\n"); break }
        out.push_str(&line);
        out.push('\n');
        before = line;
    }
    out
}
fn says(w: &Window, parts: &[Part], text: &str) -> bool { let want = clean(text); clean(&w.title).contains(&want) || parts.iter().any(|p| !p.private && (clean(&p.name).contains(&want) || clean(&p.value).contains(&want))) }

/// What is shown to the owner, and what the approval is bound to.
#[derive(Clone)]
pub(super) struct Seen { pub window: Window, pub text: String }
fn mine(s: &mut dyn Screen, path: &str) -> R<Vec<Window>> { let me = identity(path); Ok(s.windows()?.into_iter().filter(|w| identity(&w.path) == me).collect()) }
fn look(s: &mut dyn Screen, path: &str, steps: &[Step]) -> R<Seen> {
    let all = mine(s, path)?;
    let window = all.first().cloned().ok_or("PROGRAM_NOT_OPEN")?;
    let parts = named(s.parts(&window)?);
    // The first step has to be possible now; later ones may need what it opens.
    if let Some(first) = steps.iter().find(|s| matches!(s, Step::Fill(..) | Step::Click(_))) { find(&parts, first)?; }
    let mut text = told(&window, &parts);
    for w in all.iter().skip(1).take(5) { text.push_str(&format!("Another window of this program: “{}”\n", super::files::clip(&w.title, 200))) }
    Ok(Seen { window, text })
}
fn work(s: &mut dyn Screen, path: &str, seen: &Window, steps: &[Step], end: &AtomicBool) -> R<String> {
    let mut out = String::new();
    let mut window = seen.clone();
    // The title counts too: one window can show another document by now.
    let before = mine(s, path)?;
    if !before.contains(seen) { return Err("PROGRAM_CHANGED") }
    let mut clicked = false;
    let go = |s: &mut dyn Screen, window: &mut Window, clicked: bool| -> R<Vec<Part>> {
        if end.load(Ordering::Acquire) { return Err("CANCELLED") }
        let mut all: Vec<Window> = mine(s, path)?.into_iter().filter(|w| w.pid == seen.pid).collect();
        // A window these clicks opened comes first, then the approved one. Once
        // that is closed, only a single other window is clear enough.
        let at = all.iter().position(|w| clicked && !before.iter().any(|b| b.handle == w.handle)).or_else(|| all.iter().position(|w| w.handle == seen.handle));
        *window = match at { Some(n) => all.swap_remove(n), None if all.len() == 1 => all.remove(0), None if all.is_empty() => return Err("PROGRAM_NOT_OPEN"), None => return Err("PROGRAM_CHANGED") };
        Ok(named(s.parts(window)?))
    };
    for (n, step) in steps.iter().enumerate() {
        let until = Instant::now() + Duration::from_secs(5);
        let result = loop {
            let parts = match go(s, &mut window, clicked) { Ok(p) => p, Err("CANCELLED") => return Err("CANCELLED"), Err(c) => break Err(c) };
            let r = match step {
                Step::Expect(t) => if says(&window, &parts, t) { Ok(()) } else { Err("PROGRAM_TEXT_MISSING") },
                Step::Absent(t) => if says(&window, &parts, t) { Err("PROGRAM_TEXT_THERE") } else { Ok(()) },
                Step::Fill(_, v) => find(&parts, step).map(|p| p.clone()).and_then(|p| {
                    if end.load(Ordering::Acquire) { return Err("CANCELLED") }
                    s.act(&p, Some(v))?;
                    // What stands there afterwards decides, not what the program answered.
                    let after = named(s.parts(&window)?);
                    let now = after.iter().find(|q| q.kind == p.kind && q.name == p.name).map(|q| q.value.clone()).unwrap_or_default();
                    let line = |t: &str| t.replace("\r\n", "\n").replace('\r', "\n").trim_end().to_owned();
                    if p.kind == "check" || line(&now) == line(v) { Ok(()) } else { Err("PROGRAM_NOT_FILLED") }
                }),
                Step::Click(_) => find(&parts, step).map(|p| p.clone()).and_then(|p| { if end.load(Ordering::Acquire) { return Err("CANCELLED") } s.act(&p, None) }),
            };
            // A window may still be opening; only finding is tried again, never acting.
            match r { Err("PROGRAM_PART_MISSING" | "PROGRAM_TEXT_MISSING" | "PROGRAM_TEXT_THERE") if Instant::now() < until => std::thread::sleep(Duration::from_millis(200)), r => break r }
        };
        match result {
            Ok(()) => out.push_str(&format!("DONE {}. {step}\n", n + 1)),
            Err("CANCELLED") => return Err("CANCELLED"),
            Err(code) => { out.push_str(&format!("NOT DONE {}. {step}: {code}\nThe steps after it were not tried.\n", n + 1)); break }
        }
        if matches!(step, Step::Click(_)) { clicked = true; std::thread::sleep(Duration::from_millis(400)) }
    }
    // Closing the program can be what was wanted.
    match go(s, &mut window, clicked) { Ok(parts) => out.push_str(&format!("\nNow:\n{}", told(&window, &parts))), Err("PROGRAM_NOT_OPEN") => out.push_str("\nThe program is closed now.\n"), Err("CANCELLED") => return Err("CANCELLED"), Err(c) => out.push_str(&format!("\nIts window could not be read afterwards: {c}\n")) }
    Ok(out)
}
/// A program that hangs must not hold DAKZO. The thread is left behind then,
/// and does nothing more when it wakes up.
fn aside<T: Send + 'static>(stop: &dyn Fn() -> bool, most: Duration, f: impl FnOnce(&mut dyn Screen, &AtomicBool) -> R<T> + Send + 'static) -> R<T> {
    let (tx, rx) = mpsc::channel();
    let end = Arc::new(AtomicBool::new(false));
    let flag = end.clone();
    std::thread::spawn(move || { let _ = tx.send(system::with(|s| f(s, &flag))); });
    let until = Instant::now() + most;
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(r) => return r,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("PROGRAM_NOT_ANSWERING"),
            Err(_) if stop() => { end.store(true, Ordering::Release); return Err("CANCELLED") }
            Err(_) if Instant::now() > until => { end.store(true, Ordering::Release); return Err("PROGRAM_NOT_ANSWERING") }
            Err(_) => {}
        }
    }
}
pub(super) fn see(path: &str, steps: &[Step], stop: &dyn Fn() -> bool) -> R<Seen> { let (p, s) = (path.to_owned(), steps.to_vec()); aside(stop, Duration::from_secs(20), move |screen, _| look(screen, &p, &s)) }
pub(super) fn act(path: &str, seen: &Window, steps: &[Step], stop: &dyn Fn() -> bool) -> R<String> { let (p, w, s) = (path.to_owned(), seen.clone(), steps.to_vec()); aside(stop, Duration::from_secs(120), move |screen, end| work(screen, &p, &w, &s, end)) }

pub(super) fn usable() -> bool { system::HERE }
fn list(db: &rusqlite::Connection) -> R<Vec<(String, String)>> { Ok(store::rows(db, "SELECT name,json_extract(data,'$.path') AS path FROM records WHERE kind='program' ORDER BY name", &[])?.into_iter().filter_map(|r| Some((r["name"].as_str()?.to_owned(), r["path"].as_str()?.to_owned()))).collect()) }
/// The programs a chat may be told about; none while the permission is off.
pub(super) fn allowed(db: &rusqlite::Connection) -> Vec<String> { if usable() && permissions::on(db, "programs") { list(db).unwrap_or_default().into_iter().map(|p| p.0).collect() } else { Vec::new() } }
/// The file of a program the owner named.
pub(super) fn path(db: &rusqlite::Connection, name: &str) -> R<String> {
    permissions::need(db, "programs")?;
    let want = clean(name);
    list(db)?.into_iter().find(|p| clean(&p.0) == want).map(|p| p.1).filter(|p| !closed(p)).ok_or("PROGRAM_NOT_APPROVED")
}
pub(super) fn used(db: &rusqlite::Connection, path: &str) -> R<()> {
    permissions::used(db, "programs")?;
    store::exec(db, "UPDATE records SET updated_ms=?1,data=json_set(data,'$.used',coalesce(json_extract(data,'$.used'),0)+1) WHERE kind='program' AND json_extract(data,'$.path')=?2", &[&store::now_ms(), &path]).map(|_| ())
}
impl Assistant {
    pub(super) fn programs(&self) -> R<Value> {
        let db = self.inner.db()?;
        let all: Vec<Value> = store::rows(&db, "SELECT id,name,updated_ms AS last_ms,json_extract(data,'$.path') AS path,coalesce(json_extract(data,'$.used'),0) AS used FROM records WHERE kind='program' ORDER BY name", &[])?.into_iter().collect();
        Ok(json!({"on":permissions::on(&db, "programs"),"here":usable(),"programs":all}))
    }
    /// What is open now, for the owner to choose from. Titles stay in this list.
    pub(super) fn open_programs(&self) -> R<Value> {
        permissions::need(&*self.inner.db()?, "programs")?;
        let windows = aside(&|| false, Duration::from_secs(10), |s, _| s.windows())?;
        let known: Vec<String> = list(&*self.inner.db()?)?.iter().map(|p| identity(&p.1)).collect();
        let mut out: Vec<Value> = Vec::new();
        for w in windows {
            if let Some(o) = out.iter_mut().find(|o| o["path"].as_str().is_some_and(|p| identity(p) == identity(&w.path))) { if let Some(t) = o["titles"].as_array_mut() { if t.len() < 3 { t.push(w.title.into()) } } continue }
            out.push(json!({"path":w.path,"name":label(&w.path),"titles":[w.title],"closed":closed(&w.path),"known":known.contains(&identity(&w.path))}));
        }
        Ok(out.into())
    }
    pub(super) fn add_program(&self, path: &str) -> R<Value> {
        (self.inner.fence)()?;
        let now = store::now_ms();
        permissions::need(&*self.inner.db()?, "programs")?;
        if closed(path) { return Err("PROGRAM_CLOSED") }
        // Only what is open can be named, so nothing is allowed by a guessed path.
        let me = identity(path);
        let real = aside(&|| false, Duration::from_secs(10), move |s, _| s.windows())?.into_iter().find(|w| identity(&w.path) == me).ok_or("PROGRAM_NOT_OPEN")?.path;
        let db = self.inner.db()?;
        let there = list(&db)?;
        if there.iter().any(|p| identity(&p.1) == identity(&real)) { return Err("PROGRAM_ALREADY_THERE") }
        let base = label(&real);
        let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|n| !there.iter().any(|p| clean(&p.0) == clean(n))).unwrap_or(base);
        store::exec(&db, "INSERT INTO records VALUES(?1,NULL,NULL,'program',?2,'',?3,?4,?4)", &[&store::id(), &name, &json!({"path":real}).to_string(), &now])?;
        super::ledger::add(&self.inner, &db, "permission", "Allowed a program for chats", &format!("{name}\n{real}"))?;
        Ok(json!({"name":name}))
    }
    pub(super) fn remove_program(&self, id: &str) -> R<Value> {
        let db = self.inner.db()?;
        let r = store::row(&db, "SELECT name FROM records WHERE id=?1 AND kind='program'", &[&id])?;
        store::one(&db, "DELETE FROM records WHERE id=?1 AND kind='program'", &[&id])?;
        super::ledger::add(&self.inner, &db, "permission", "No longer allows a program for chats", r["name"].as_str().unwrap_or(""))?;
        Ok(Value::Null)
    }
}
fn label(path: &str) -> String { let last = path.rsplit(['\\', '/']).next().unwrap_or(""); let s = if last.to_lowercase().ends_with(".exe") { &last[..last.len() - 4] } else { last }; let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) }

#[cfg(windows)]
mod system {
    use super::{Part, Screen, Window, R};
    use windows::{core::{BSTR, PWSTR}, Win32::{Foundation::{CloseHandle, HWND, LPARAM, WPARAM}, System::{Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED}, Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION}}, UI::{Accessibility::*, WindowsAndMessaging::*}}};
    use std::time::{Duration, Instant};
    pub(super) const HERE: bool = true;

    struct Real { ui: IUIAutomation, last: Vec<(Option<IUIAutomationElement>, HWND)> }
    struct Com;
    // SAFETY: matches the one successful start in `with`, on the same thread.
    impl Drop for Com { fn drop(&mut self) { unsafe { CoUninitialize() } } }
    pub(super) fn with<T>(f: impl FnOnce(&mut dyn Screen) -> R<T>) -> R<T> {
        // SAFETY: COM is started for this thread, and everything made with it is
        // dropped before `Com` ends it.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().map_err(|_| "PROGRAMS_UNAVAILABLE")?;
        let _com = Com;
        let ui: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)) }.map_err(|_| "PROGRAMS_UNAVAILABLE")?;
        f(&mut Real { ui, last: Vec::new() })
    }
    fn wide(f: impl Fn(&mut [u16]) -> i32) -> String { let mut b = vec![0u16; 1024]; let n = f(&mut b).clamp(0, 1024) as usize; String::from_utf16_lossy(&b[..n]) }
    fn class(h: HWND) -> String { wide(|b| unsafe { GetClassNameW(h, b) }) }
    fn pid(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)) }; p }
    fn file(pid: u32) -> Option<String> {
        let mut b = vec![0u16; 32_768];
        let mut n = b.len() as u32;
        // SAFETY: the buffer is as long as it is told, and the handle is closed once.
        unsafe { let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?; let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n); let _ = CloseHandle(h); r.ok()?; }
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
    // SAFETY: `l` is the list of the call that is still running below.
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL { (*(l.0 as *mut Vec<HWND>)).push(h); true.into() }
    /// A frame of Windows holds the window of a Store app; the app itself is meant.
    fn owner(h: HWND, id: u32) -> u32 {
        if class(h) != "ApplicationFrameWindow" { return id }
        let mut inner: Vec<HWND> = Vec::new();
        unsafe { let _ = EnumChildWindows(Some(h), Some(each), LPARAM(&mut inner as *mut _ as isize)); }
        inner.into_iter().filter(|c| class(*c) == "Windows.UI.Core.CoreWindow").map(pid).find(|p| *p != id).unwrap_or(id)
    }
    fn text_of(h: HWND) -> Option<String> {
        let (mut n, mut b) = (0usize, vec![0u16; 100_001]);
        // SAFETY: the buffer is as long as it is told; a program that hangs is given up.
        let r = unsafe { SendMessageTimeoutW(h, WM_GETTEXT, WPARAM(b.len()), LPARAM(b.as_mut_ptr() as isize), SMTO_ABORTIFHUNG, 2000, Some(&mut n)) };
        (r.0 != 0).then(|| String::from_utf16_lossy(&b[..n.min(100_000)]))
    }
    fn checked(h: HWND) -> bool { let mut n = 0usize; let r = unsafe { SendMessageTimeoutW(h, BM_GETCHECK, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, Some(&mut n)) }; r.0 != 0 && n == 1 }
    fn edits(h: HWND) -> bool { !h.is_invalid() && class(h).to_lowercase().contains("edit") }
    fn kind(id: UIA_CONTROLTYPE_ID) -> &'static str {
        match id.0 { 50000 | 50031 => "button", 50002 => "check", 50003 => "choice", 50004 => "field", 50030 => "text area", 50005 => "link", 50011 => "menu", 50013 => "choice", 50019 => "tab", 50007 | 50024 | 50029 => "entry", 50020 => "text", _ => "" }
    }
    impl Real {
        fn part(&mut self, e: IUIAutomationElement, out: &mut Vec<Part>) {
            // SAFETY: every call only asks this element; what fails is taken as unknown.
            unsafe {
                let h = e.CurrentNativeWindowHandle().unwrap_or_default();
                let mut k = e.CurrentControlType().map_or("", kind);
                if k.is_empty() && edits(h) { k = "field" }
                if k.is_empty() { return }
                let input = ["field", "text area", "choice", "check"].contains(&k);
                let style = if edits(h) { GetWindowLongW(h, GWL_STYLE) } else { 0 };
                // Whatever does not say that it is no password counts as one.
                let private = input && (e.CurrentIsPassword().map_or(true, |p| p.as_bool()) || edits(h) && style & 0x20 != 0);
                let mut on = e.CurrentIsEnabled().map_or(true, |b| b.as_bool());
                let mut value = String::new();
                if input && !private {
                    if k == "check" { value = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).ok().and_then(|t| t.CurrentToggleState().ok()).map_or("", |s| if s == ToggleState_On { "yes" } else { "no" }).into() }
                    else if let Ok(v) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) { value = v.CurrentValue().map(|b| b.to_string()).unwrap_or_default(); if v.CurrentIsReadOnly().is_ok_and(|b| b.as_bool()) { on = false } }
                    else if edits(h) { value = text_of(h).unwrap_or_default(); if style & 0x800 != 0 { on = false } }
                    if value.is_empty() && k == "text area" { if let Ok(t) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) { value = t.DocumentRange().and_then(|r| r.GetText(100_000)).map(|b| b.to_string()).unwrap_or_default() } }
                }
                out.push(Part { at: self.last.len(), name: e.CurrentName().map(|b| b.to_string()).unwrap_or_default(), kind: k, value, private, on });
                self.last.push((Some(e), h));
            }
        }
    }
    impl Real {
        /// Programs that offer nothing to screen readers: their ordinary fields
        /// and buttons still answer the messages of Windows.
        fn plain(&mut self, top: HWND) -> Vec<Part> {
            let (mut kids, mut out, mut before): (Vec<HWND>, Vec<Part>, String) = (Vec::new(), Vec::new(), String::new());
            // SAFETY: the list outlives the call that fills it.
            unsafe { let _ = EnumChildWindows(Some(top), Some(each), LPARAM(&mut kids as *mut _ as isize)); }
            for h in kids.into_iter().take(1000) {
                if !unsafe { IsWindowVisible(h) }.as_bool() { continue }
                let (c, style) = (class(h).to_lowercase(), unsafe { GetWindowLongW(h, GWL_STYLE) });
                let mut on = style as u32 & WS_DISABLED.0 == 0;
                let title = || wide(|b| unsafe { GetWindowTextW(h, b) });
                let (kind, name, value, private) = if c.contains("edit") {
                    let private = style & 0x20 != 0;
                    if style & 0x800 != 0 { on = false }
                    (if style & 4 != 0 { "text area" } else { "field" }, std::mem::take(&mut before), if private { String::new() } else { text_of(h).unwrap_or_default() }, private)
                } else if c == "button" {
                    match style & 0xf { 2 | 3 | 5 | 6 => ("check", title(), if checked(h) { "yes" } else { "no" }.into(), false), 7 => continue, _ => ("button", title(), String::new(), false) }
                } else if c == "static" { before = title(); ("text", before.clone(), String::new(), false) } else { continue };
                out.push(Part { at: self.last.len(), name, kind, value, private, on });
                self.last.push((None, h));
            }
            out
        }
    }
    impl Screen for Real {
        fn windows(&mut self) -> R<Vec<Window>> {
            let mut all: Vec<HWND> = Vec::new();
            // SAFETY: the list outlives the call that fills it. The front window comes first.
            unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) }.map_err(|_| "PROGRAMS_UNAVAILABLE")?;
            Ok(all.into_iter().filter_map(|h| {
                if !unsafe { IsWindowVisible(h) }.as_bool() || unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW.0 != 0 { return None }
                if ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS", "PseudoConsoleWindow", "Progman", "Shell_TrayWnd"].contains(&class(h).as_str()) { return None }
                let title = wide(|b| unsafe { GetWindowTextW(h, b) });
                if title.trim().is_empty() { return None }
                let id = owner(h, pid(h));
                Some(Window { handle: h.0 as i64, pid: id, title, path: file(id)? })
            }).collect())
        }
        fn parts(&mut self, w: &Window) -> R<Vec<Part>> {
            self.last.clear();
            let (mut out, until) = (Vec::new(), Instant::now() + Duration::from_secs(8));
            let handle = HWND(w.handle as *mut _);
            // SAFETY: a handle that is gone only gives an error here.
            if let (Ok(top), Ok(walk)) = unsafe { (self.ui.ElementFromHandle(handle), self.ui.ControlViewWalker()) } { unsafe {
                let mut open = vec![(walk.GetFirstChildElement(&top).ok(), 0)];
                let mut count = 0;
                // Depth first, in the order in which a person would read.
                while let Some((next, deep)) = open.pop() {
                    let Some(e) = next else { continue };
                    count += 1;
                    if count > 3000 || Instant::now() > until { break }
                    open.push((walk.GetNextSiblingElement(&e).ok(), deep));
                    if deep < 40 { open.push((walk.GetFirstChildElement(&e).ok(), deep + 1)) }
                    self.part(e, &mut out);
                }
            } }
            if out.is_empty() { self.last.clear(); out = self.plain(handle) }
            if out.is_empty() { return Err("PROGRAM_NOT_READABLE") }
            Ok(out)
        }
        fn act(&mut self, part: &Part, value: Option<&str>) -> R<()> {
            let (e, h) = self.last.get(part.at).ok_or("PROGRAM_CHANGED")?;
            let e = e.as_ref();
            let failed = |_| "PROGRAM_REFUSED";
            // SAFETY: each call acts on this one element; a pattern it does not
            // have is no error, and only then the next way is tried.
            unsafe {
                if let Some(v) = value {
                    if part.kind == "check" {
                        let want = !["no", "off", "false", "0"].contains(&v.to_lowercase().as_str());
                        if part.value.is_empty() { return Err("PROGRAM_PART_FIXED") }
                        if (part.value == "yes") == want { return Ok(()) }
                    } else {
                        if let Some(p) = e.and_then(|e| e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok()) { if p.SetValue(&BSTR::from(v)).is_ok() { return Ok(()) } }
                        if !edits(*h) { return Err("PROGRAM_PART_FIXED") }
                        let text: Vec<u16> = v.encode_utf16().chain([0]).collect();
                        let r = SendMessageTimeoutW(*h, WM_SETTEXT, WPARAM(0), LPARAM(text.as_ptr() as isize), SMTO_ABORTIFHUNG, 3000, None);
                        return if r.0 != 0 { Ok(()) } else { Err("PROGRAM_REFUSED") };
                    }
                }
                if let Some(p) = e.and_then(|e| e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).ok()) { return p.Invoke().map_err(failed) }
                if let Some(p) = e.and_then(|e| e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).ok()) { return p.Toggle().map_err(failed) }
                if let Some(p) = e.and_then(|e| e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).ok()) { return p.Select().map_err(failed) }
                if let Some(p) = e.and_then(|e| e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId).ok()) { return p.Expand().map_err(failed) }
                // A plain button of an older program; posted, because it may open a question and wait.
                if !h.is_invalid() && class(*h).to_lowercase().contains("button") { return PostMessageW(Some(*h), BM_CLICK, WPARAM(0), LPARAM(0)).map_err(failed) }
                if let Some(p) = e.and_then(|e| e.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId).ok()) { return p.DoDefaultAction().map_err(failed) }
            }
            Err("PROGRAM_PART_FIXED")
        }
    }
}
/// Other systems have no such interface here. While developing, one small
/// simulated program stands in for it.
#[cfg(not(windows))]
mod system {
    use super::{Part, Screen, Window, R};
    use std::sync::Mutex;
    pub(super) const HERE: bool = cfg!(debug_assertions);
    pub(in super::super) const NOTES: &str = "C:\\Programs\\Notes\\notes.exe";
    #[derive(Default)]
    pub(in super::super) struct State { pub title: String, pub saved: Vec<String>, pub asking: bool, pub shut: bool, pub clicks: usize, pub renewed: bool, pub slow: bool }
    pub(in super::super) static STATE: Mutex<State> = Mutex::new(State { title: String::new(), saved: Vec::new(), asking: false, shut: false, clicks: 0, renewed: false, slow: false });
    struct Double(Vec<&'static str>);
    pub(super) fn with<T>(f: impl FnOnce(&mut dyn Screen) -> R<T>) -> R<T> { if HERE { f(&mut Double(Vec::new())) } else { Err("PROGRAMS_UNAVAILABLE") } }
    fn state() -> std::sync::MutexGuard<'static, State> { STATE.lock().unwrap_or_else(|e| e.into_inner()) }
    impl Screen for Double {
        fn windows(&mut self) -> R<Vec<Window>> {
            let s = state();
            let w = |handle, pid, title: &str, path: &str| Window { handle, pid, title: title.into(), path: path.into() };
            let mut all = vec![w(9, 90, "Command Prompt", "C:\\Windows\\System32\\cmd.exe")];
            if !s.shut { let p = if s.renewed { 71 } else { 70 }; if s.asking { all.push(w(8, p, "Delete all notes?", NOTES)) } all.push(w(7, p, "Notes", NOTES)) }
            Ok(all)
        }
        fn parts(&mut self, w: &Window) -> R<Vec<Part>> {
            let s = state();
            self.0.clear();
            let mut out = Vec::new();
            let mut add = |id: &'static str, kind, name: &str, value: &str, private| { out.push(Part { at: self.0.len(), name: name.into(), kind, value: value.into(), private, on: true }); self.0.push(id) };
            if w.handle == 8 { add("", "text", "This cannot be undone.", "", false); add("yes", "button", "&Yes", "", false); add("no", "button", "No", "", false); return Ok(out) }
            add("title", "field", "Title:", &s.title, false);
            add("pin", "field", "Pin", "7391", true);
            add("save", "button", "Save", "", false);
            add("ask", "button", "Delete all…", "", false);
            add("", "button", "Open", "", false);
            add("", "button", "Open", "", false);
            for n in &s.saved { add("", "text", &format!("Saved: {n}"), "", false) }
            Ok(out)
        }
        fn act(&mut self, part: &Part, value: Option<&str>) -> R<()> {
            let id = *self.0.get(part.at).ok_or("PROGRAM_CHANGED")?;
            let mut s = state();
            if s.slow { drop(s); std::thread::sleep(std::time::Duration::from_millis(1500)); s = state() }
            if value.is_none() { s.clicks += 1 }
            match (id, value) { ("title", Some(v)) => s.title = v.into(), ("save", _) => { let t = std::mem::take(&mut s.title); s.saved.push(t) } ("ask", _) => s.asking = true, ("yes", _) => { s.asking = false; s.saved.clear() } ("no", _) => s.asking = false, _ => return Err("PROGRAM_PART_FIXED") }
            Ok(())
        }
    }
}
#[cfg(all(test, not(windows)))]
pub(super) use system::{State, NOTES, STATE};

#[cfg(test)]
mod tests {
    use super::*;
    fn part(kind: &'static str, name: &str) -> Part { Part { at: 0, name: name.into(), kind, value: String::new(), private: false, on: true } }
    #[test]
    fn dangerous_programs_are_closed_and_an_update_of_the_store_is_the_same_program() {
        for p in [r"C:\Windows\System32\cmd.exe", r"C:\Program Files\PowerShell\7\pwsh.exe", r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.2_x64__8wekyb3d8bbwe\WindowsTerminal.exe", r"C:\Windows\regedit.exe", r"C:\Windows\explorer.exe", r"D:\Apps\Chrome.exe", r"C:\x\Password Safe.exe", r"C:\x\dakzo-foundation.exe", "", r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe", r"c:/windows/system32/odbcad32.exe"] { assert!(closed(p), "{p}") }
        for p in [r"C:\Windows\System32\notepad.exe", r"C:\Program Files\WindowsApps\Microsoft.WindowsNotepad_11.1_x64__8wekyb3d8bbwe\Notepad\Notepad.exe", r"C:\Program Files\Microsoft Office\root\Office16\EXCEL.EXE", r"D:\Accounts\books.exe"] { assert!(!closed(p), "{p}") }
        let store = |v: &str, who: &str| identity(&format!(r"C:\Program Files\WindowsApps\Microsoft.WindowsNotepad_{v}_x64__{who}\Notepad\Notepad.exe"));
        assert_eq!(store("11.1", "8we"), store("11.2", "8we"));
        assert_ne!(store("11.1", "8we"), store("11.1", "other"));
        assert_ne!(identity(r"C:\a\notes.exe"), identity(r"C:\b\notes.exe"));
        assert_eq!((label(r"C:\a\notes.exe"), label(r"C:\a\EXCEL.EXE")), ("Notes".into(), "EXCEL".into()));
    }
    #[test]
    fn a_step_means_exactly_one_part_or_nothing() {
        let mut parts = vec![part("button", "&Save…"), part("text", "Save"), part("button", "Open"), part("link", "open"), part("field", "Name:"), part("field", ""), part("button", "Saved")];
        parts.push(Part { private: true, value: "1234".into(), ..part("field", "Pin") });
        parts.push(Part { on: false, ..part("button", "Send") });
        let parts = named(parts);
        let got = |s: Step| find(&parts, &s).map(|p| p.name.clone());
        assert_eq!((got(Step::Click("save".into())), got(Step::Fill("name".into(), "x".into())), got(Step::Fill("Field 2".into(), "x".into()))), (Ok("&Save…".into()), Ok("Name:".into()), Ok("Field 2".into())));
        assert_eq!((got(Step::Click("Open".into())), got(Step::Click("Sav".into())), got(Step::Fill("Pin".into(), "1".into())), got(Step::Click("Send".into())), got(Step::Fill("Save".into(), "1".into()))), (Err("PROGRAM_PART_TWICE"), Err("PROGRAM_PART_MISSING"), Err("PROGRAM_PART_PRIVATE"), Err("PROGRAM_PART_FIXED"), Err("PROGRAM_PART_MISSING")));
        let w = Window { handle: 1, pid: 1, title: "T".into(), path: String::new() };
        let t = told(&w, &parts);
        assert!(!t.contains("1234") && t.contains("Pin (private") && !says(&w, &parts, "1234"), "{t}");
    }
    #[cfg(windows)]
    mod real {
        use super::super::*;
        use windows::{core::{w, PCWSTR}, Win32::{Foundation::{HWND, LPARAM, LRESULT, WPARAM}, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*}};
        unsafe extern "system" fn answer(h: HWND, m: u32, p: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_COMMAND && p.0 & 0xffff == 5 { let mut b = [0u16; 200]; let n = GetWindowTextW(GetDlgItem(Some(h), 2).unwrap(), &mut b) as usize; let t: Vec<u16> = "Saved: ".encode_utf16().chain(b[..n].iter().copied()).chain([0]).collect(); let _ = SetWindowTextW(GetDlgItem(Some(h), 6).unwrap(), PCWSTR(t.as_ptr())); }
            if m == WM_DESTROY { PostQuitMessage(0) }
            DefWindowProcW(h, m, p, l)
        }
        /// Not a check: the window the next one works in, as a program of its own.
        #[test]
        #[ignore = "started by a_real_window_is_read_filled_and_clicked"]
        fn stand_in_window() {
            unsafe {
                let me = GetModuleHandleW(None).unwrap().into();
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), hInstance: me, lpszClassName: w!("DakzoStandIn"), ..Default::default() });
                let top = CreateWindowExW(Default::default(), w!("DakzoStandIn"), w!("DAKZO stand-in"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 50, 50, 420, 260, None, None, Some(me), None).unwrap();
                for (id, class, text, style, y) in [(1, w!("STATIC"), w!("Name:"), 0, 10), (2, w!("EDIT"), w!(""), 0x10080, 30), (3, w!("STATIC"), w!("Pin:"), 0, 60), (4, w!("EDIT"), w!("7391"), 0x100a0, 80), (5, w!("BUTTON"), w!("Save"), 0x10000, 110), (6, w!("STATIC"), w!("Nothing saved"), 0, 150)] {
                    CreateWindowExW(Default::default(), class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style), 10, y, 300, 22, Some(top), Some(HMENU(id as *mut _)), Some(me), None).unwrap();
                }
                SetTimer(Some(top), 1, 40_000, None);
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).0 > 0 && m.message != WM_TIMER { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            }
        }
        #[test]
        fn a_real_window_is_read_filled_and_clicked() {
            let me = super::super::super::plain(&std::env::current_exe().unwrap());
            let mut child = std::process::Command::new(&me).args(["--ignored", "--exact", "assistant::programs::tests::real::stand_in_window"]).stdout(std::process::Stdio::null()).spawn().unwrap();
            struct End<'a>(&'a mut std::process::Child);
            impl Drop for End<'_> { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
            let end = End(&mut child);
            let fill = |n: &str, v: &str| Step::Fill(n.into(), v.into());
            let until = Instant::now() + Duration::from_secs(20);
            let seen = loop { match see(&me, &[fill("Name", "x")], &|| false) { Ok(s) => break s, Err(e) => { assert!(Instant::now() < until, "{e}"); std::thread::sleep(Duration::from_millis(200)) } } };
            println!("{}", seen.text);
            assert!(!seen.text.contains("7391") && seen.text.contains("private") && seen.text.contains("[button] Save"), "{}", seen.text);
            let done = act(&me, &seen.window, &[fill("Name", "Sam Ali"), Step::Click("Save".into()), Step::Expect("Saved: Sam Ali".into()), fill("Pin", "1")], &|| false).unwrap();
            println!("{done}");
            assert!(done.contains("DONE 3.") && done.contains("NOT DONE 4.") && done.contains("PROGRAM_PART_PRIVATE") && !done.contains("7391"), "{done}");
            drop(end);
            assert_eq!(act(&me, &seen.window, &[Step::Click("Save".into())], &|| false), Err("PROGRAM_CHANGED"));
        }
    }
}
