//! A small process of its own that starts DAKZO again after a crash. It knows
//! nothing about chats, projects or keys and only waits: DAKZO holds its input
//! open, says goodbye before it ends on purpose, and an input that closes
//! without a goodbye means that DAKZO was cut off. It is off until the owner
//! switches it on, and never brings DAKZO back after an emergency stop.
use super::{store, Assistant};
use std::{io::{Read, Write}, path::Path, process::{Child, Stdio}, sync::Mutex, time::{Duration, Instant}};

pub(crate) const ARGUMENT: &str = "--guardian";
pub(crate) const AGAIN: &str = "--again";
/// So many restarts in a row, each after less than `LASTING`; then it gives up.
const MOST: u32 = 3;
const LASTING: Duration = Duration::from_secs(600);
const BYE: u8 = b'q';
static HELD: Mutex<Option<Child>> = Mutex::new(None);

fn number(args: &[String], name: &str) -> u32 { args.iter().position(|a| a == name).and_then(|n| args.get(n + 1)?.parse().ok()).unwrap_or(0) }
/// Waits until the other side ends. True if it was cut off.
fn cut_off(mut from: impl Read) -> bool {
    let mut b = [0u8; 1];
    loop { match from.read(&mut b) { Ok(1) if b[0] == BYE => return false, Ok(1) => {} Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {} _ => return true } }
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
    if !cut_off(std::io::stdin()) { return 0 }
    let lived = began.elapsed();
    // The other processes of DAKZO notice its end and leave first.
    std::thread::sleep(Duration::from_secs(4));
    let Some(n) = next(before, lived, crate::development::stop_marker_present(Path::new(runs)) || windows_is_ending()) else { return 1 };
    let Ok(program) = std::env::current_exe() else { return 1 };
    let mut c = std::process::Command::new(program);
    if args.iter().any(|a| a == "--background") { c.arg("--background"); }
    if c.args([AGAIN, &n.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok() { 0 } else { 1 }
}
fn release(held: &mut Option<Child>) {
    let Some(mut c) = held.take() else { return };
    if let Some(mut to) = c.stdin.take() { let _ = to.write_all(&[BYE]).and_then(|_| to.flush()); }
    let _ = std::thread::Builder::new().spawn(move || c.wait());
}
/// DAKZO ends on purpose, so it stays closed.
pub(crate) fn goodbye() { release(&mut HELD.lock().unwrap_or_else(|e| e.into_inner())) }

impl Assistant {
    /// Keeps the guardian there while it is wanted, also if it was ended itself.
    pub(super) fn watch_guardian(&self) {
        if cfg!(test) { return }
        let wanted = (self.inner.fence)().is_ok() && self.inner.db().is_ok_and(|db| store::setting(&db, "guardian").as_deref() == Some("1"));
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        if !wanted { return release(&mut held) }
        if held.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) { return }
        let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
        let (Ok(program), Some(home)) = (std::env::current_exe(), self.inner.dir.parent()) else { return };
        let mut c = crate::background_command(program);
        c.arg(ARGUMENT).arg(home.join("development-runs")).arg(number(&args, AGAIN).to_string());
        if args.iter().any(|a| a == "--background") { c.arg("--background"); }
        *held = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
    }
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
        assert!(cut_off(&b""[..]) && cut_off(&b"xx"[..]));
        assert!(!cut_off(&b"xq"[..]));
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
