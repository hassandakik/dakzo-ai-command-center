//! A small process of its own that starts DAKZO again after a crash. It knows
//! nothing about chats, projects or keys and only waits: DAKZO holds its input
//! open, says goodbye before it ends on purpose, and an input that closes
//! without a goodbye means that DAKZO was cut off. It is off until the owner
//! switches it on, and never brings DAKZO back after an emergency stop.
//!
//! It also keeps watch while DAKZO is closed, if the owner wants scheduled work
//! done then: DAKZO tells it at the end when the next work is due, and it opens
//! DAKZO at that time without a window. Opening DAKZO sends it away.
use super::{modules, store, Assistant};
use std::{io::{Read, Write}, path::Path, process::{Child, Stdio}, sync::{atomic::{AtomicBool, Ordering}, Mutex}, time::{Duration, Instant}};

pub(crate) const ARGUMENT: &str = "--guardian";
pub(crate) const AGAIN: &str = "--again";
/// So many restarts in a row, each after less than `LASTING`; then it gives up.
const MOST: u32 = 3;
const LASTING: Duration = Duration::from_secs(600);
const BYE: u8 = b'q';
/// Followed by a time in milliseconds and the end of the line.
const UNTIL: u8 = b'u';
/// DAKZO was opened for due work and closes again after it.
pub(crate) const DUE: &str = "--due";
/// Shows whose turn it is to wait; gone as soon as DAKZO is open.
const WAITING: &str = "waiting-for-due-work";
/// An update is being installed: nothing may stay behind and nothing starts.
pub(crate) static LEAVING: AtomicBool = AtomicBool::new(false);
static HELD: Mutex<Option<Child>> = Mutex::new(None);

fn number(args: &[String], name: &str) -> u32 { args.iter().position(|a| a == name).and_then(|n| args.get(n + 1)?.parse().ok()).unwrap_or(0) }
#[derive(Debug, PartialEq)]
enum End { CutOff, Bye, Until(i64) }
/// Waits until the other side ends, and how it did.
fn end_of(mut from: impl Read) -> End {
    let (mut b, mut time) = ([0u8; 1], None::<String>);
    loop {
        match from.read(&mut b) {
            Ok(1) => match (&mut time, b[0]) {
                (None, BYE) => return End::Bye,
                (None, UNTIL) => time = Some(String::new()),
                (Some(t), b'\n') => return t.parse().map_or(End::Bye, End::Until),
                (Some(t), d) if t.len() < 20 => t.push(d as char),
                _ => {}
            },
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            _ => return End::CutOff,
        }
    }
}
/// Waits for the time. False if DAKZO was opened, something was stopped, or
/// another one waits now. The clock is read each time, so sleep and a changed
/// clock count.
fn waited(home: &Path, until: i64, step: Duration, stopped: &dyn Fn() -> bool) -> bool {
    let (file, mine) = (home.join(WAITING), store::id());
    if std::fs::write(&file, &mine).is_err() { return false }
    loop {
        if std::fs::read_to_string(&file).ok().as_deref() != Some(mine.as_str()) { return false }
        if stopped() { let _ = std::fs::remove_file(&file); return false }
        if store::now_ms() >= until { return std::fs::remove_file(&file).is_ok() }
        std::thread::sleep(step);
    }
}
/// Which restart in a row this would be, or none if there should not be one.
fn next(before: u32, lived: Duration, stopped: bool) -> Option<u32> {
    let n = if lived >= LASTING { 1 } else { before + 1 };
    (!stopped && n <= MOST).then_some(n)
}
#[cfg(windows)]
fn windows_is_ending() -> bool {
    #[link(name = "user32")]
    extern "system" { fn GetSystemMetrics(index: i32) -> i32; }
    // SAFETY: takes a number and returns one. 0x2000 is SM_SHUTTINGDOWN.
    unsafe { GetSystemMetrics(0x2000) != 0 }
}
#[cfg(not(windows))]
fn windows_is_ending() -> bool { false }

/// The whole guardian: `--guardian <folder of the stop> <restarts so far> [--background]`.
pub(crate) fn main(args: &[String]) -> i32 {
    let (Some(runs), Some(before)) = (args.get(2), args.get(3).and_then(|n| n.parse().ok())) else { return 2 };
    let began = Instant::now();
    let stopped = || crate::development::stop_marker_present(Path::new(runs)) || windows_is_ending();
    let end = end_of(std::io::stdin());
    let lived = began.elapsed();
    if let End::Until(at) = end {
        let Some(home) = Path::new(runs).parent() else { return 2 };
        if !waited(home, at, Duration::from_secs(1), &stopped) { return 0 }
        return start(&["--background", DUE]);
    }
    if end == End::Bye { return 0 }
    // The other processes of DAKZO notice its end and leave first.
    std::thread::sleep(Duration::from_secs(4));
    let Some(n) = next(before, lived, stopped()) else { return 1 };
    let again = n.to_string();
    let mut with = vec![];
    if args.iter().any(|a| a == "--background") { with.push("--background") }
    with.extend([AGAIN, &again]);
    start(&with)
}
fn start(with: &[&str]) -> i32 {
    let Ok(program) = std::env::current_exe() else { return 1 };
    if std::process::Command::new(program).args(with).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok() { 0 } else { 1 }
}
fn release(held: &mut Option<Child>, until: Option<i64>) {
    let Some(mut c) = held.take() else { return };
    let word = until.map_or(vec![BYE], |at| format!("{}{at}\n", UNTIL as char).into_bytes());
    if let Some(mut to) = c.stdin.take() { let _ = to.write_all(&word).and_then(|_| to.flush()); }
    let _ = std::thread::Builder::new().spawn(move || c.wait());
}
/// DAKZO ends on purpose: it stays closed, or is opened again for due work.
pub(crate) fn goodbye(a: Option<&Assistant>) {
    // Ollama goes on without DAKZO, so nothing may still hold it back.
    super::yielding::set_free();
    let until = a.filter(|_| !LEAVING.load(Ordering::Acquire)).and_then(|a| a.due_after_closing(store::now_ms()));
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if let (Some(_), Some(a)) = (until, a) { a.guarded(&mut held) }
    release(&mut held, until);
}

impl Assistant {
    /// Keeps the guardian there while it is wanted, also if it was ended itself.
    pub(super) fn watch_guardian(&self) {
        if cfg!(test) { return }
        let wanted = (self.inner.fence)().is_ok() && self.inner.db().is_ok_and(|db| store::setting(&db, "guardian").as_deref() == Some("1"));
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        if !wanted { return release(&mut held, None) }
        self.guarded(&mut held);
    }
    fn guarded(&self, held: &mut Option<Child>) {
        if held.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) { return }
        let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
        let (Ok(program), Some(home)) = (std::env::current_exe(), self.inner.dir.parent()) else { return };
        let mut c = crate::background_command(program);
        c.arg(ARGUMENT).arg(home.join("development-runs")).arg(number(&args, AGAIN).to_string());
        if args.iter().any(|a| a == "--background") { c.arg("--background"); }
        *held = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
    }
    /// When DAKZO should be opened for work, if it is closed now. Only while the
    /// owner wants that and nothing was stopped.
    pub(super) fn due_after_closing(&self, now: i64) -> Option<i64> {
        (self.inner.fence)().ok()?;
        let db = self.inner.db().ok()?;
        if store::setting(&db, "work_closed").as_deref() != Some("1") { return None }
        let one = |sql: &str| db.query_row(sql, [], |r| r.get::<_, Option<i64>>(0)).ok().flatten();
        let planned = if modules::off(&db, "schedules") { None } else { one("SELECT MIN(next_ms) FROM (SELECT next_ms FROM schedules WHERE enabled=1 UNION ALL SELECT next_ms FROM triggers WHERE enabled=1 AND kind='calendar')") };
        let roadmap = !modules::off(&db, "roadmaps") && one("SELECT COUNT(*) FROM goals WHERE status='running'").is_some_and(|n| n > 0);
        // A little later, so that everything of this run has ended.
        planned.into_iter().chain(roadmap.then_some(now)).min().map(|at| at.max(now + 10_000))
    }
    /// Opened only for due work, without a window: DAKZO closes again once
    /// nothing runs, no roadmap goes on and nothing else is due soon.
    pub(super) fn close_after_work(&self, now: i64) {
        if !std::env::args_os().any(|a| a == DUE) { return }
        if self.rests(now) { (self.inner.emit)(serde_json::json!({"type":"rest"})) }
    }
    fn rests(&self, now: i64) -> bool {
        if !self.inner.active.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { return false }
        let Ok(db) = self.inner.db() else { return false };
        let busy = db.query_row("SELECT EXISTS(SELECT 1 FROM runs WHERE ended_ms IS NULL) OR EXISTS(SELECT 1 FROM goals WHERE status='running')", [], |r| r.get(0)).unwrap_or(true);
        drop(db);
        !busy && self.due_after_closing(now).is_none_or(|at| at > now + 10 * 60_000)
    }
    /// DAKZO is open, so nobody needs to wait for it.
    pub(super) fn nobody_waits(&self) { if let Some(home) = self.inner.dir.parent() { let _ = std::fs::remove_file(home.join(WAITING)); } }
    /// Tells the owner once that DAKZO was gone for a moment.
    pub(super) fn told_after_crash(&self) {
        if !std::env::args_os().any(|a| a == AGAIN) { return }
        if let Ok(db) = self.inner.db() { let _ = store::notify(&db, "info", "DAKZO ended unexpectedly and started again by itself", "", None); }
        (self.inner.emit)(serde_json::json!({"type":"changed","conversation_id":null}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_end_without_a_goodbye_counts_as_a_crash() {
        assert_eq!([end_of(&b""[..]), end_of(&b"xx"[..]), end_of(&b"xq"[..])], [End::CutOff, End::CutOff, End::Bye]);
        assert_eq!([end_of(&b"u1700000000000\n"[..]), end_of(&b"u17"[..]), end_of(&b"ux\n"[..])], [End::Until(1_700_000_000_000), End::CutOff, End::Bye]);
    }
    #[test]
    fn it_waits_for_due_work_until_dakzo_is_opened_or_everything_was_stopped() {
        let home = std::env::temp_dir().join(format!("dakzo-wait-{}", store::id()));
        std::fs::create_dir_all(&home).unwrap();
        let (tick, soon) = (Duration::from_millis(10), || store::now_ms() + 60);
        assert!(waited(&home, soon(), tick, &|| false) && !home.join(WAITING).exists());
        assert!(!waited(&home, soon(), tick, &|| true) && !home.join(WAITING).exists(), "a stop is kept");
        let other = home.clone();
        let opened = std::thread::spawn(move || { while std::fs::remove_file(other.join(WAITING)).is_err() { std::thread::sleep(tick) } });
        assert!(!waited(&home, store::now_ms() + 20_000, tick, &|| false), "DAKZO was opened");
        opened.join().unwrap();
        std::fs::remove_dir_all(&home).unwrap();
    }
    #[test]
    fn closed_work_is_due_only_when_wanted_and_ends_when_nothing_is_left() {
        let b = super::super::services::Bench::new();
        let now = store::now_ms();
        b.sql(&format!("INSERT INTO schedules(id,name,prompt,mode,kind,minutes,weekday,catch_up,enabled,next_ms,created_ms) VALUES('i','I','p','ask','interval',60,0,1,1,{},0),('off','O','p','ask','daily',60,0,1,0,1,0)", now + 3_600_000));
        assert_eq!(b.a.due_after_closing(now), None, "off until the owner wants it");
        b.sql("INSERT OR REPLACE INTO settings VALUES('work_closed','1')");
        assert_eq!(b.a.due_after_closing(now), Some(now + 3_600_000));
        assert!(b.a.rests(now) && !b.a.rests(now + 3_300_000), "it stays for what is due soon");
        b.sql("UPDATE schedules SET next_ms=5 WHERE id='i'");
        assert_eq!(b.a.due_after_closing(now), Some(now + 10_000));
        b.sql("UPDATE schedules SET enabled=0");
        assert_eq!(b.a.due_after_closing(now), None);
    }
    #[test]
    fn it_gives_up_after_three_quick_crashes_and_never_acts_after_a_stop() {
        let quick = Duration::from_secs(20);
        assert_eq!([next(0, quick, false), next(2, quick, false), next(3, quick, false)], [Some(1), Some(3), None]);
        assert_eq!(next(3, LASTING, false), Some(1), "it ran well for a while");
        assert_eq!(next(0, LASTING, true), None);
        let args: Vec<String> = ["dakzo", "--background", AGAIN, "2"].map(str::to_owned).into();
        assert_eq!((number(&args, AGAIN), number(&args[..1], AGAIN)), (2, 0));
    }
}
