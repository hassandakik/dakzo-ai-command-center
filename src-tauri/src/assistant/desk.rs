//! What Windows itself offers for working with the windows of other programs:
//! the same interface that screen readers use. Neither the mouse nor the
//! keyboard is taken over. Which programs, which steps and whether the owner
//! agreed is decided in `desktop.rs`; nothing here decides that.
use super::store::R;
use std::{sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc}, time::{Duration, Instant}};

/// One open window of a program.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Window { pub handle: usize, pub process: u32, pub program: String, pub title: String }
/// One button, field or text in a window. `id` is its number while it exists.
#[derive(Clone, Debug, PartialEq, Default)]
pub(super) struct Thing { pub id: Vec<i32>, pub kind: &'static str, pub name: String, pub value: Option<String>, pub on: Option<bool>, pub secret: bool, pub enabled: bool }
pub(super) trait Desk: Send + Sync {
    /// How long a window gets to react before it is looked at again.
    fn pause(&self) -> Duration { Duration::from_millis(300) }
    fn windows(&self) -> R<Vec<Window>>;
    fn things(&self, w: &Window) -> R<Vec<Thing>>;
    /// Once `over` is set, nobody waits any more and nothing may be done.
    fn press(&self, w: &Window, id: &[i32], over: &AtomicBool) -> R<()>;
    fn fill(&self, w: &Window, id: &[i32], text: &str, over: &AtomicBool) -> R<()>;
}
/// A program that hangs holds up neither DAKZO nor a stop: every question to it
/// is asked on a thread of its own, which is left behind when it takes too long.
pub(super) struct Patient { pub desk: Arc<dyn Desk>, pub stop: Arc<dyn Fn() -> bool + Send + Sync>, pub most: Duration }
impl Patient {
    fn ask<T: Send + 'static>(&self, f: impl FnOnce(&dyn Desk, &AtomicBool) -> R<T> + Send + 'static) -> R<T> {
        let (tx, rx) = mpsc::channel();
        let (desk, over, until) = (self.desk.clone(), Arc::new(AtomicBool::new(false)), Instant::now() + self.most);
        let flag = over.clone();
        std::thread::spawn(move || { let _ = tx.send(f(desk.as_ref(), &flag)); });
        loop {
            let end = match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(r) => return r,
                Err(mpsc::RecvTimeoutError::Timeout) if (self.stop)() => "CANCELLED",
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < until => continue,
                Err(_) => "PROGRAM_NOT_ANSWERING",
            };
            over.store(true, Ordering::Release);
            return Err(end);
        }
    }
}
impl Desk for Patient {
    fn pause(&self) -> Duration { self.desk.pause() }
    fn windows(&self) -> R<Vec<Window>> { self.ask(|d, _| d.windows()) }
    fn things(&self, w: &Window) -> R<Vec<Thing>> { let w = w.clone(); self.ask(move |d, _| d.things(&w)) }
    fn press(&self, w: &Window, id: &[i32], _: &AtomicBool) -> R<()> { let (w, id) = (w.clone(), id.to_vec()); self.ask(move |d, over| d.press(&w, &id, over)) }
    fn fill(&self, w: &Window, id: &[i32], text: &str, _: &AtomicBool) -> R<()> { let (w, id, text) = (w.clone(), id.to_vec(), text.to_owned()); self.ask(move |d, over| d.fill(&w, &id, &text, over)) }
}
/// The desktop of this computer, where it can be reached.
pub(super) fn here() -> Option<Box<dyn Desk>> {
    #[cfg(windows)] { Some(Box::new(system::Here)) }
    #[cfg(not(windows))] { None }
}

#[cfg(windows)]
mod system {
    use super::{AtomicBool, Desk, Duration, Instant, Ordering, Thing, Window, R};
    use std::ffi::c_void;
    use windows::{core::{BOOL, BSTR, PWSTR}, Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
        System::{Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, SAFEARRAY, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED}, Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound}, Threading::{GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION}},
        UI::{Accessibility::*, Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::{EnumChildWindows, EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SendMessageTimeoutW, BM_CLICK, BM_GETCHECK, ES_PASSWORD, ES_READONLY, GWL_STYLE, GW_OWNER, SMTO_ABORTIFHUNG, WM_GETTEXT, WM_SETTEXT}},
    }};
    /// A window with more than this is read only in part.
    const MOST: i32 = 1500;
    /// Longer than this no program may keep DAKZO waiting for one answer.
    const WAIT_MS: u32 = 5000;

    pub(super) struct Here;
    /// Windows wants to be told that a thread uses these functions.
    struct Ready;
    impl Ready { fn new() -> R<Self> {
        // SAFETY: undone once when dropped, on the same thread.
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() { return Err("DESKTOP_UNAVAILABLE") }
        Ok(Self)
    } }
    impl Drop for Ready { fn drop(&mut self) { unsafe { CoUninitialize() } } }
    fn hwnd(h: usize) -> HWND { HWND(h as *mut c_void) }
    fn wide(b: &[u16]) -> String { String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]) }
    fn program(process: u32) -> Option<String> {
        // SAFETY: the handle may only be asked, is checked and closed once.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
            let (mut b, mut n) = ([0u16; 1024], 1024u32);
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
            let _ = CloseHandle(h);
            r.ok()?;
            Some(String::from_utf16_lossy(&b[..n as usize]))
        }
    }
    fn owner(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)) }; p }
    unsafe extern "system" fn collect(h: HWND, all: LPARAM) -> BOOL { (*(all.0 as *mut Vec<HWND>)).push(h); true.into() }
    fn window(h: HWND) -> Option<Window> {
        // SAFETY: only reads; a window that went away meanwhile gives nothing.
        unsafe {
            if !IsWindowVisible(h).as_bool() { return None }
            let mut b = [0u16; 512];
            let n = GetWindowTextW(h, &mut b);
            let title = wide(&b[..n.max(0) as usize]);
            // A dialog may have no title; other windows without one are not for people.
            if title.is_empty() && GetWindow(h, GW_OWNER).map_or(true, |o| o.is_invalid()) { return None }
            let mut process = owner(h);
            let mut path = program(process)?;
            // Programs of the Store live in a frame that belongs to Windows.
            if path.to_ascii_lowercase().ends_with("\\applicationframehost.exe") {
                let mut below: Vec<HWND> = Vec::new();
                let _ = EnumChildWindows(Some(h), Some(collect), LPARAM(&mut below as *mut _ as isize));
                process = below.into_iter().map(owner).find(|p| *p != process && *p != 0)?;
                path = program(process)?;
            }
            Some(Window { handle: h.0 as usize, process, program: path, title })
        }
    }
    /// The same window of the same program as before, or an error.
    fn same(w: &Window) -> R<HWND> {
        let h = hwnd(w.handle);
        // SAFETY: only asks.
        if !unsafe { IsWindow(Some(h)) }.as_bool() { return Err("PROGRAM_WINDOW_GONE") }
        match window(h) { Some(now) if now.process == w.process && now.program == w.program => {} _ => return Err("PROGRAM_WINDOW_GONE") }
        if unsafe { IsIconic(h) }.as_bool() { return Err("PROGRAM_MINIMISED") }
        // A program with more rights than DAKZO does not let itself be used.
        match unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, false, w.process) } { Ok(p) => { let _ = unsafe { CloseHandle(p) }; Ok(h) } Err(_) => Err("PROGRAM_HAS_MORE_RIGHTS") }
    }
    fn started() -> R<IUIAutomation> {
        // SAFETY: plain creation of an object Windows provides.
        unsafe {
            if let Ok(a) = CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) {
                let _ = a.SetConnectionTimeout(WAIT_MS);
                let _ = a.SetTransactionTimeout(WAIT_MS);
                return windows::core::Interface::cast(&a).map_err(|_| "DESKTOP_UNAVAILABLE");
            }
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(|_| "DESKTOP_UNAVAILABLE")
        }
    }
    fn number(e: &IUIAutomationElement) -> Vec<i32> {
        // SAFETY: the list belongs to the caller, is read within its bounds and freed once.
        unsafe {
            let Ok(a) = e.GetRuntimeId() else { return Vec::new() };
            let a: *mut SAFEARRAY = a;
            if a.is_null() { return Vec::new() }
            let mut out = Vec::new();
            if let (Ok(from), Ok(to)) = (SafeArrayGetLBound(a, 1), SafeArrayGetUBound(a, 1)) { for i in from..=to.min(from + 60) { let mut v = 0i32; if SafeArrayGetElement(a, &i, &mut v as *mut i32 as *mut c_void).is_ok() { out.push(v) } } }
            let _ = SafeArrayDestroy(a);
            out
        }
    }
    /// A part as Windows describes it, or the inner window of an older program.
    enum Part { Told(IUIAutomationElement), Plain(HWND) }
    fn below(h: HWND) -> Vec<HWND> {
        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: the list outlives the call that fills it.
        unsafe { let _ = EnumChildWindows(Some(h), Some(collect), LPARAM(&mut all as *mut _ as isize)); all.retain(|c| IsWindowVisible(*c).as_bool()); }
        all.truncate(MOST as usize);
        all
    }
    fn parts(a: &IUIAutomation, h: HWND) -> R<Vec<Part>> {
        // SAFETY: interface calls on live objects.
        unsafe {
            let root = a.ElementFromHandle(h).map_err(|_| "PROGRAM_NOT_READABLE")?;
            // Success without a list means that there is nothing.
            let all: Vec<Part> = match a.ControlViewCondition().and_then(|c| root.FindAll(TreeScope_Descendants, &c)) {
                Ok(all) => (0..all.Length().unwrap_or(0).min(MOST)).filter_map(|i| all.GetElement(i).ok().map(Part::Told)).collect(),
                Err(e) if e.code().is_ok() => Vec::new(),
                Err(_) => return Err("PROGRAM_NOT_READABLE"),
            };
            Ok(if all.is_empty() { below(h).into_iter().map(Part::Plain).collect() } else { all })
        }
    }
    /// Sends a message that a program which hangs cannot hold up.
    fn say(h: HWND, message: u32, w: usize, l: isize) -> Option<usize> { let mut answer = 0usize; (unsafe { SendMessageTimeoutW(h, message, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, WAIT_MS, Some(&mut answer)) }.0 != 0).then_some(answer) }
    fn text(h: HWND) -> String { let mut b = vec![0u16; 4000]; say(h, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize); wide(&b) }
    fn class(h: HWND) -> String { let mut b = [0u16; 128]; let n = if h.is_invalid() { 0 } else { unsafe { GetClassNameW(h, &mut b) } }; wide(&b[..n.max(0) as usize]).to_ascii_lowercase() }
    fn style(h: HWND) -> i32 { unsafe { GetWindowLongW(h, GWL_STYLE) } }
    /// 0xD2 asks an edit field for its password sign; no answer counts as one.
    fn hidden(h: HWND) -> bool { style(h) & ES_PASSWORD != 0 || say(h, 0xD2, 0, 0) != Some(0) }
    /// The inner windows of older programs; a field is called what stands before it.
    fn plain(h: HWND, before: &mut String) -> Option<Thing> {
        let class = class(h);
        let mut t = Thing { id: vec![0, h.0 as usize as i32], enabled: unsafe { IsWindowEnabled(h) }.as_bool(), ..Default::default() };
        if class.contains("edit") { (t.kind, t.name, t.secret) = ("field", std::mem::take(before), hidden(h)); if !t.secret { t.value = Some(text(h)) } }
        else if class == "combobox" { (t.kind, t.name, t.value) = ("list", std::mem::take(before), Some(text(h))) }
        else if class == "button" { (t.kind, t.name) = (match style(h) & 0xF { 7 => return None, 2..=6 | 9 => "choice", _ => "button" }, text(h).replace('&', "")); if t.kind == "choice" { t.on = say(h, BM_GETCHECK, 0, 0).map(|v| v == 1) } }
        else if class == "static" { (t.kind, t.name) = ("text", text(h).replace('&', "")); if t.name.is_empty() { return None } *before = t.name.clone() }
        else { return None }
        Some(t)
    }
    #[allow(non_upper_case_globals)]
    fn kind(t: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
        Some(match t {
            UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
            UIA_CheckBoxControlTypeId | UIA_RadioButtonControlTypeId => "choice",
            UIA_ComboBoxControlTypeId => "list",
            UIA_EditControlTypeId | UIA_DocumentControlTypeId | UIA_SpinnerControlTypeId => "field",
            UIA_HyperlinkControlTypeId => "link",
            UIA_ListItemControlTypeId | UIA_DataItemControlTypeId | UIA_TreeItemControlTypeId => "entry",
            UIA_MenuItemControlTypeId => "menu",
            UIA_TabItemControlTypeId => "tab",
            UIA_TextControlTypeId => "text",
            _ => return None,
        })
    }
    fn on(e: &IUIAutomationElement) -> Option<bool> {
        // SAFETY: interface calls on live objects.
        unsafe {
            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) { return p.CurrentToggleState().ok().map(|s| s == ToggleState_On) }
            e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).ok()?.CurrentIsSelected().ok().map(|b| b.as_bool())
        }
    }
    fn value(e: &IUIAutomationElement) -> Option<String> {
        // SAFETY: interface calls on live objects.
        unsafe {
            if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) { if let Ok(v) = p.CurrentValue() { return Some(v.to_string()) } }
            e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?.DocumentRange().ok()?.GetText(4000).ok().map(|t| t.to_string())
        }
    }
    fn thing(e: &IUIAutomationElement) -> Option<Thing> {
        // SAFETY: interface calls on live objects.
        unsafe {
            let kind = kind(e.CurrentControlType().ok()?)?;
            if e.CurrentIsOffscreen().is_ok_and(|b| b.as_bool()) { return None }
            let own = e.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
            if kind == "button" && ["Minimize", "Maximize", "Restore", "Close", "Minimize-Restore", "Maximize-Restore"].contains(&own.as_str()) { return None }
            // Whoever cannot say whether it is a password field is treated as one.
            let secret = kind == "field" && e.CurrentIsPassword().map_or(true, |b| b.as_bool());
            Some(Thing {
                id: number(e), kind, secret, name: e.CurrentName().map(|b| b.to_string()).unwrap_or_default(),
                value: if !secret && ["field", "list"].contains(&kind) { value(e) } else { None },
                on: if ["choice", "entry", "tab"].contains(&kind) { on(e) } else { None },
                enabled: e.CurrentIsEnabled().map_or(true, |b| b.as_bool()),
            })
        }
    }
    fn ended(over: &AtomicBool) -> R<()> { if over.load(Ordering::Acquire) { Err("CANCELLED") } else { Ok(()) } }
    fn find(a: &IUIAutomation, h: HWND, id: &[i32]) -> R<Part> { if id.is_empty() { return Err("PROGRAM_PART_GONE") } parts(a, h)?.into_iter().find(|p| match p { Part::Told(e) => number(e) == id, Part::Plain(c) => id == [0, c.0 as usize as i32] }).ok_or("PROGRAM_PART_GONE") }
    impl Desk for Here {
        fn windows(&self) -> R<Vec<Window>> {
            let mut all: Vec<HWND> = Vec::new();
            // SAFETY: the list outlives the call that fills it.
            unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize)) }.map_err(|_| "DESKTOP_UNAVAILABLE")?;
            let me = unsafe { GetCurrentProcessId() };
            Ok(all.into_iter().filter_map(window).filter(|w| w.process != me).collect())
        }
        fn things(&self, w: &Window) -> R<Vec<Thing>> {
            let _ready = Ready::new()?;
            let h = same(w)?;
            let mut before = String::new();
            // Each part of a program that hangs would cost the whole wait again.
            let (mut out, until) = (Vec::new(), Instant::now() + Duration::from_secs(15));
            for p in &parts(&started()?, h)? {
                if Instant::now() > until { return Err("PROGRAM_NOT_ANSWERING") }
                out.extend(match p { Part::Told(e) => thing(e), Part::Plain(c) => plain(*c, &mut before) });
            }
            Ok(out)
        }
        fn press(&self, w: &Window, id: &[i32], over: &AtomicBool) -> R<()> {
            let _ready = Ready::new()?;
            let h = same(w)?;
            let e = match find(&started()?, h, id)? {
                Part::Told(e) => e,
                Part::Plain(c) => {
                    if !unsafe { IsWindowEnabled(c) }.as_bool() { return Err("PROGRAM_PART_OFF") }
                    if class(c) != "button" { return Err("PROGRAM_PART_NOT_USABLE") }
                    ended(over)?;
                    // Not waited for: the button may open a question.
                    return unsafe { PostMessageW(Some(c), BM_CLICK, WPARAM(0), LPARAM(0)) }.map_err(|_| "PROGRAM_REFUSED");
                }
            };
            // SAFETY: interface calls on live objects; each does one thing once.
            unsafe {
                if !e.CurrentIsEnabled().map_or(true, |b| b.as_bool()) { return Err("PROGRAM_PART_OFF") }
                ended(over)?;
                // Something that opens or is chosen is not pressed as well.
                let done = if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) { p.Toggle() }
                    else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) { p.Select() }
                    else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) { p.Invoke() }
                    else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) { if p.CurrentExpandCollapseState().is_ok_and(|s| s == ExpandCollapseState_Expanded) { p.Collapse() } else { p.Expand() } }
                    else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId) { p.DoDefaultAction() }
                    else { return Err("PROGRAM_PART_NOT_USABLE") };
                // A button that opens a question answers only after the question.
                done.or_else(|e| if e.code().0 as u32 == UIA_E_TIMEOUT { Ok(()) } else { Err("PROGRAM_REFUSED") })
            }
        }
        fn fill(&self, w: &Window, id: &[i32], text: &str, over: &AtomicBool) -> R<()> {
            let _ready = Ready::new()?;
            let h = same(w)?;
            let field = match find(&started()?, h, id)? {
                Part::Plain(c) => { if hidden(c) { return Err("PROGRAM_SECRET_FIELD") } c }
                // SAFETY: interface calls on live objects.
                Part::Told(e) => unsafe {
                    if e.CurrentIsPassword().map_or(true, |b| b.as_bool()) { return Err("PROGRAM_SECRET_FIELD") }
                    if !e.CurrentIsEnabled().map_or(true, |b| b.as_bool()) { return Err("PROGRAM_PART_OFF") }
                    if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
                        if p.CurrentIsReadOnly().is_ok_and(|b| b.as_bool()) { return Err("PROGRAM_PART_NOT_USABLE") }
                        ended(over)?;
                        if p.SetValue(&BSTR::from(text)).is_ok() { return Ok(()) }
                    }
                    e.CurrentNativeWindowHandle().map_err(|_| "PROGRAM_PART_NOT_USABLE")?
                },
            };
            // Older programs know only the message Windows itself uses for text.
            if !class(field).contains("edit") || style(field) & ES_READONLY != 0 { return Err("PROGRAM_PART_NOT_USABLE") }
            if !unsafe { IsWindowEnabled(field) }.as_bool() { return Err("PROGRAM_PART_OFF") }
            ended(over)?;
            let all: Vec<u16> = text.encode_utf16().chain([0]).collect();
            match say(field, WM_SETTEXT, 0, all.as_ptr() as isize) { Some(n) if n != 0 => Ok(()), _ => Err("PROGRAM_REFUSED") }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::{core::{w, PCWSTR, PWSTR}, Win32::{Foundation::{HWND, LPARAM, LRESULT, WPARAM}, System::Threading::*, UI::WindowsAndMessaging::*}};
    unsafe extern "system" fn answer(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_COMMAND && w.0 & 0xFFFF == 7 { let _ = SetWindowTextW(GetDlgItem(Some(h), 8).unwrap_or_default(), w!("saved")); }
        DefWindowProcW(h, m, w, l)
    }
    /// A window of its own with a field, a password, a choice and a button.
    #[test]
    fn a_window_is_read_filled_and_pressed_but_its_password_is_left_alone() {
        let (give, take) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), lpszClassName: w!("DakzoTestForm"), ..Default::default() });
            let h = CreateWindowExW(Default::default(), w!("DakzoTestForm"), w!("Test form"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 20, 20, 420, 320, None, None, None, None).unwrap();
            let put = |class: PCWSTR, text: PCWSTR, style: i32, y: i32, id: isize| { CreateWindowExW(Default::default(), class, text, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32), 10, y, 250, 22, Some(h), Some(HMENU(id as _)), None, None).unwrap(); };
            put(w!("STATIC"), w!("Name"), 0, 10, 0);
            put(w!("EDIT"), w!("old"), 0, 34, 1);
            put(w!("STATIC"), w!("Password"), 0, 60, 0);
            put(w!("EDIT"), w!("hidden words"), ES_PASSWORD, 84, 2);
            put(w!("BUTTON"), w!("Newsletter"), BS_AUTOCHECKBOX, 110, 3);
            put(w!("BUTTON"), w!("Save"), 0, 140, 7);
            put(w!("STATIC"), w!("nothing yet"), 0, 200, 8);
            give.send(h.0 as usize).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
        });
        let handle = take.recv().unwrap();
        let (mut program, mut n) = ([0u16; 1024], 1024u32);
        unsafe { QueryFullProcessImageNameW(GetCurrentProcess(), PROCESS_NAME_WIN32, PWSTR(program.as_mut_ptr()), &mut n) }.unwrap();
        let w = Window { handle, process: std::process::id(), program: String::from_utf16_lossy(&program[..n as usize]), title: "Test form".into() };
        let d = here().unwrap();
        let go = AtomicBool::new(false);
        assert!(d.windows().unwrap().iter().all(|x| x.process != w.process), "DAKZO does not offer itself");
        let one = |name: &str, kind: &str| { let all = d.things(&w).unwrap(); all.iter().find(|t| t.name == name && t.kind == kind).cloned().unwrap_or_else(|| panic!("{name} in {all:?}")) };
        assert_eq!((one("Name", "field").value.as_deref(), one("Name", "field").secret), (Some("old"), false));
        assert_eq!((one("Password", "field").value, one("Password", "field").secret), (None, true));
        assert!(!format!("{:?}", d.things(&w).unwrap()).contains("hidden words"));
        d.fill(&w, &one("Name", "field").id, "Sam – سام", &go).unwrap();
        assert_eq!(one("Name", "field").value.as_deref(), Some("Sam – سام"));
        assert_eq!(d.fill(&w, &one("Password", "field").id, "x", &go), Err("PROGRAM_SECRET_FIELD"));
        assert_eq!(one("Newsletter", "choice").on, Some(false));
        d.press(&w, &one("Newsletter", "choice").id, &go).unwrap();
        d.press(&w, &one("Save", "button").id, &go).unwrap();
        for _ in 0..50 { if d.things(&w).unwrap().iter().any(|t| t.name == "saved") { break } std::thread::sleep(std::time::Duration::from_millis(100)) }
        assert_eq!(one("Newsletter", "choice").on, Some(true));
        one("saved", "text");
        assert_eq!(d.press(&w, &[0, 1], &go), Err("PROGRAM_PART_GONE"));
        assert_eq!(d.things(&Window { program: "C:\\other.exe".into(), ..w.clone() }), Err("PROGRAM_WINDOW_GONE"));
    }
}
