//! The owner's other programs go first: while DAKZO works, Ollama gets the
//! processor only when nothing else wants it. The system divides the time, so
//! a free computer answers as fast as before. Only processes of Ollama are
//! touched, only their priority, and only what was lowered here is raised.
use super::{processes, store::{self, R}, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};

const DONE: &str = "behind:done";
/// Whether the owner wants other programs first. At night nobody waits.
fn wanted(db: &Connection, night: bool) -> bool { !night && store::setting(db, "behind").as_deref() != Some("0") }
fn done(db: &Connection) -> Vec<(u32, u64)> { store::setting(db, DONE).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default() }
/// Lowers or raises these processes and remembers which ones it lowered. A
/// number that was given to another program since is left alone.
fn arrange(db: &Connection, now: &[(u32, u64)], behind: bool) -> R<()> {
    let mut mine: Vec<(u32, u64)> = done(db).into_iter().filter(|p| now.contains(p)).collect();
    for p in now {
        match (behind, lowered(p.0)) {
            (true, Some(false)) => if set(p.0, true) && !mine.contains(p) { mine.push(*p) },
            (false, Some(true)) if mine.contains(p) => if set(p.0, false) { mine.retain(|m| m != p) },
            _ => {}
        }
    }
    store::exec(db, "INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", &[&DONE, &json!(mine).to_string()])?;
    Ok(())
}
impl Inner {
    /// Before a model works and when the choice changes. A server that was
    /// lowered passes this on to the process it starts for a model.
    pub(super) fn step_back(&self) -> R<()> {
        // Tests must not touch an Ollama that runs on the same computer.
        if cfg!(test) { return Ok(()) }
        let night = self.night();
        let now = processes::ollamas();
        let db = self.db()?;
        arrange(&db, &now, wanted(&db, night))
    }
    /// What is true now, read from the system and not from the choice.
    pub(super) fn behind(&self) -> Value {
        let now = processes::ollamas();
        let low = now.iter().filter(|p| lowered(p.0) == Some(true)).count();
        json!({"seen":now.len(),"low":low})
    }
}

#[cfg(not(windows))]
extern "C" { fn getpriority(which: i32, who: u32) -> i32; fn setpriority(which: i32, who: u32, value: i32) -> i32; }
#[cfg(not(windows))]
fn lowered(id: u32) -> Option<bool> {
    if !std::path::Path::new(&format!("/proc/{id}")).exists() { return None }
    // SAFETY: only reads one number of a process.
    Some(unsafe { getpriority(0, id) } > 0)
}
/// Linux keeps this for each thread. Raising again needs rights DAKZO does not have.
#[cfg(not(windows))]
fn set(id: u32, low: bool) -> bool {
    let Ok(all) = std::fs::read_dir(format!("/proc/{id}/task")) else { return false };
    // SAFETY: changes only the priority of threads of this one process.
    let results: Vec<bool> = all.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()).map(|t| unsafe { setpriority(0, t, if low { 10 } else { 0 }) } == 0).collect();
    !results.is_empty() && results.iter().all(|r| *r)
}
#[cfg(windows)]
mod system {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        pub fn OpenProcess(access: u32, inherit: i32, id: u32) -> *mut c_void;
        pub fn GetPriorityClass(h: *mut c_void) -> u32;
        pub fn GetExitCodeProcess(h: *mut c_void, code: *mut u32) -> i32;
        pub fn SetPriorityClass(h: *mut c_void, class: u32) -> i32;
        pub fn CloseHandle(h: *mut c_void) -> i32;
    }
}
#[cfg(windows)]
fn lowered(id: u32) -> Option<bool> {
    // Windows answers for a program that has ended as long as anything still holds it.
    // SAFETY: the handle may only be asked, is checked and closed once.
    let class = unsafe { let h = system::OpenProcess(0x1000, 0, id); if h.is_null() { return None } let mut code = 0; let runs = system::GetExitCodeProcess(h, &mut code) != 0 && code == 259; let c = if runs { system::GetPriorityClass(h) } else { 0 }; system::CloseHandle(h); c };
    match class { 0 => None, 0x40 | 0x4000 => Some(true), _ => Some(false) }
}
#[cfg(windows)]
fn set(id: u32, low: bool) -> bool {
    // SAFETY: the handle may only change settings of this process and is closed once.
    unsafe { let h = system::OpenProcess(0x0200, 0, id); if h.is_null() { return false } let ok = system::SetPriorityClass(h, if low { 0x4000 } else { 0x20 }) != 0; system::CloseHandle(h); ok }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_named_processes_step_back_and_only_what_was_lowered_is_raised() {
        let b = super::super::services::Bench::new();
        let db = b.a.inner.db().unwrap();
        assert!(wanted(&db, false) && !wanted(&db, true));
        // Windows has no `sleep`; asking itself once a second lasts as long.
        let start = || {
            let mut c = std::process::Command::new(if cfg!(windows) { "ping" } else { "sleep" });
            if cfg!(windows) { c.args(["-n", "21", "127.0.0.1"]).stdout(std::process::Stdio::null()); } else { c.arg("20"); }
            // Started by a program that has stepped back itself, it would do the same.
            #[cfg(windows)] std::os::windows::process::CommandExt::creation_flags(&mut c, 0x20);
            c.spawn().unwrap()
        };
        let (mut one, mut other) = (start(), start());
        let list = [(one.id(), 5)];
        arrange(&db, &list, true).unwrap();
        assert_eq!((lowered(one.id()), lowered(other.id()), done(&db)), (Some(true), Some(false), vec![(one.id(), 5)]));
        // Another program with the same number is not ours; one the owner lowered stays as it is.
        arrange(&db, &[(one.id(), 6)], false).unwrap();
        assert_eq!((lowered(one.id()), done(&db)), (Some(true), vec![]));
        arrange(&db, &list, true).unwrap();
        assert_eq!(done(&db), vec![], "it was low already and not by DAKZO");
        set(other.id(), true);
        store::exec(&db, "UPDATE settings SET value=?1 WHERE key=?2", &[&json!([[one.id(), 5]]).to_string(), &DONE]).unwrap();
        arrange(&db, &list, false).unwrap();
        // Without the right to raise it stays remembered, so the truth is told.
        assert_eq!(done(&db).is_empty(), lowered(one.id()) == Some(false));
        store::exec(&db, "INSERT OR REPLACE INTO settings VALUES('behind','0')", &[]).unwrap();
        assert!(!wanted(&db, false));
        for c in [&mut one, &mut other] { c.kill().unwrap(); c.wait().unwrap(); }
        assert_eq!(lowered(one.id()), None);
    }
}
