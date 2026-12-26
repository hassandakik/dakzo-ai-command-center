//! The owner's other programs go first: while DAKZO works, Ollama gets the
//! processor only when nothing else wants it. The system divides the time, so
//! a free computer answers as fast as before. Only processes of Ollama are
//! touched, only their priority, and only what was lowered here is raised.
//!
//! On Windows the owner can also set a hard limit: Ollama then never gets more
//! than this part of the processor, not even on a free computer. Windows keeps
//! the limit, and DAKZO lifts it when it ends.
use super::{processes, store::{self, R}, Inner};
use rusqlite::Connection;
use serde_json::{json, Value};

const DONE: &str = "behind:done";
/// The part of the processor Ollama may take at most. At night nobody waits.
fn most(db: &Connection, night: bool) -> Option<u32> { store::setting(db, "cpu_cap").and_then(|v| v.parse().ok()).filter(|n| [25, 50, 75].contains(n) && !night) }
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
        limit::set(&now.iter().map(|p| p.0).collect::<Vec<_>>(), most(&db, night));
        arrange(&db, &now, wanted(&db, night))
    }
    /// What is true now, read from the system and not from the choice.
    pub(super) fn behind(&self) -> Value {
        let now = processes::ollamas();
        let low = now.iter().filter(|p| lowered(p.0) == Some(true)).count();
        json!({"seen":now.len(),"low":low,"can_limit":cfg!(windows),"limit":limit::now(&now.iter().map(|p| p.0).collect::<Vec<_>>())})
    }
}

pub(super) fn set_free() { limit::set(&[], None); }
/// Linux gives such a limit only to services the system itself started.
#[cfg(not(windows))]
mod limit { pub(super) fn set(_: &[u32], _: Option<u32>) -> bool { false } pub(super) fn now(_: &[u32]) -> Option<u32> { None } }
#[cfg(windows)]
mod limit {
    use std::{ffi::c_void, sync::Mutex};
    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
        fn QueryInformationJobObject(job: Handle, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn IsProcessInJob(process: Handle, job: Handle, inside: *mut i32) -> i32;
        fn OpenProcess(access: u32, inherit: i32, id: u32) -> Handle;
        fn CloseHandle(h: Handle) -> i32;
    }
    const RATE: i32 = 15;
    #[repr(C)]
    #[derive(Default)]
    struct Rate { flags: u32, rate: u32 }
    static GROUP: Mutex<usize> = Mutex::new(0);
    /// The group by its name, so that a limit a crash left behind is found again.
    fn group(make: bool) -> Option<Handle> {
        let mut g = GROUP.lock().unwrap_or_else(|e| e.into_inner());
        if *g == 0 && make {
            let name: Vec<u16> = "Local\\DAKZO-Ollama".encode_utf16().chain([0]).collect();
            // SAFETY: the name ends with zero; the handle stays open as long as DAKZO runs.
            *g = unsafe { CreateJobObjectW(std::ptr::null(), name.as_ptr()) } as usize;
        }
        (*g != 0).then_some(*g as Handle)
    }
    fn inside(job: Handle, id: u32) -> bool {
        // SAFETY: the handle may only be asked and is closed once.
        unsafe { let h = OpenProcess(0x1000, 0, id); if h.is_null() { return false } let mut yes = 0; let ok = IsProcessInJob(h, job, &mut yes); CloseHandle(h); ok != 0 && yes != 0 }
    }
    /// Programs that Ollama starts later join by themselves.
    pub(super) fn set(ids: &[u32], percent: Option<u32>) -> bool {
        let Some(job) = group(true) else { return false };
        // On and as a hard limit, in hundredths of a percent; or off.
        let rate = percent.map_or(Rate::default(), |p| Rate { flags: 1 | 4, rate: p * 100 });
        // SAFETY: plain calls with valid pointers; each handle is closed once.
        unsafe {
            if SetInformationJobObject(job, RATE, (&rate as *const Rate).cast(), 8) == 0 { return false }
            percent.is_none() || ids.iter().all(|id| inside(job, *id) || { let h = OpenProcess(0x0100 | 0x0001, 0, *id); !h.is_null() && { let ok = AssignProcessToJobObject(job, h) != 0; CloseHandle(h); ok } })
        }
    }
    /// The limit in force for every one of these, as Windows says it.
    pub(super) fn now(ids: &[u32]) -> Option<u32> {
        let job = group(false)?;
        let mut rate = Rate::default();
        // SAFETY: the buffer has the size that is given.
        let ok = unsafe { QueryInformationJobObject(job, RATE, (&mut rate as *mut Rate).cast(), 8, std::ptr::null_mut()) } != 0;
        (ok && rate.flags & 5 == 5 && !ids.is_empty() && ids.iter().all(|id| inside(job, *id))).then_some(rate.rate / 100)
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
    /// A program that never rests, and how much processor time it had, in milliseconds.
    fn busy() -> std::process::Child {
        let mut c = std::process::Command::new(if cfg!(windows) { "powershell" } else { "sh" });
        // All on the first processor, so that they compete and the other tests go on.
        if cfg!(windows) { c.args(["-NoProfile", "-Command", "[Diagnostics.Process]::GetCurrentProcess().ProcessorAffinity = 1; [Console]::Out.WriteLine('ready'); while (1) {}"]); } else { c.args(["-c", "taskset -cp 0 $$ > /dev/null; echo ready; while :; do :; done"]); }
        #[cfg(windows)] std::os::windows::process::CommandExt::creation_flags(&mut c, 0x20);
        let mut c = c.stdout(std::process::Stdio::piped()).spawn().unwrap();
        // It says itself when it has started; on a busy machine that can take long.
        let mut said = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(c.stdout.take().unwrap()), &mut said).unwrap();
        assert_eq!(said.trim(), "ready");
        c
    }
    #[cfg(not(windows))]
    fn time(id: u32) -> u64 { let s = std::fs::read_to_string(format!("/proc/{id}/stat")).unwrap(); let f: Vec<&str> = s.rsplit_once(')').unwrap().1.split_whitespace().collect(); (f[11].parse::<u64>().unwrap() + f[12].parse::<u64>().unwrap()) * 10 }
    #[cfg(windows)]
    fn time(id: u32) -> u64 {
        use std::ffi::c_void;
        #[link(name = "kernel32")]
        extern "system" { fn GetProcessTimes(h: *mut c_void, a: *mut u64, b: *mut u64, kernel: *mut u64, user: *mut u64) -> i32; }
        // SAFETY: four times are written; the handle is closed once.
        unsafe { let h = system::OpenProcess(0x1000, 0, id); let mut t = [0u64; 4]; let p = t.as_mut_ptr(); assert_ne!(GetProcessTimes(h, p, p.add(1), p.add(2), p.add(3)), 0); system::CloseHandle(h); (t[2] + t[3]) / 10_000 }
    }
    fn over(ids: &[u32], ms: u64) -> Vec<u64> { let before: Vec<u64> = ids.iter().map(|i| time(*i)).collect(); std::thread::sleep(std::time::Duration::from_millis(ms)); ids.iter().zip(before).map(|(i, b)| time(*i) - b).collect() }
    #[test]
    fn a_busy_processor_goes_to_the_other_programs_first() {
        let n = 2;
        let mut all: Vec<_> = (0..n * 2).map(|_| busy()).collect();
        let ids: Vec<u32> = all.iter().map(|c| c.id()).collect();
        let low = ids[..n].iter().all(|i| set(*i, true));
        // Other tests may use this processor too: measured until these had enough of it to compare.
        let mut used = vec![0; n * 2];
        for _ in 0..12 { for (all, now) in used.iter_mut().zip(over(&ids, 2500)) { *all += now } if used.iter().sum::<u64>() >= 2000 { break } }
        for c in &mut all { c.kill().unwrap(); c.wait().unwrap(); }
        let (behind, first): (u64, u64) = (used[..n].iter().sum(), used[n..].iter().sum());
        println!("milliseconds of processor time: {behind} for those that stepped back, {first} for the others");
        assert!(low && behind * 2 < first, "{used:?}");
    }
    #[cfg(windows)]
    #[test]
    fn windows_keeps_a_hard_limit_and_lifts_it() {
        let mut one = busy();
        let ids = [one.id()];
        // A quarter of all processors is one whole one of four, so less than that is asked here.
        let least = (100 / std::thread::available_parallelism().map_or(2, |n| n.get()) as u32 / 4).max(1);
        assert!(limit::set(&ids, Some(least)));
        assert_eq!(limit::now(&ids), Some(least));
        let held = over(&ids, 3000)[0];
        assert!(limit::set(&ids, None));
        assert_eq!(limit::now(&ids), None);
        let free = over(&ids, 3000)[0];
        one.kill().unwrap(); one.wait().unwrap();
        println!("milliseconds of processor time: {held} with the limit, {free} without");
        assert!(held * 2 < free, "{held} {free}");
    }
    #[test]
    fn the_limit_is_one_of_three_and_not_for_the_night() {
        let b = super::super::services::Bench::new();
        let db = b.a.inner.db().unwrap();
        assert_eq!(most(&db, false), None);
        for (v, n) in [("50", Some(50)), ("9", None), ("x", None), ("", None), ("25", Some(25))] {
            store::exec(&db, "INSERT OR REPLACE INTO settings VALUES('cpu_cap',?1)", &[&v]).unwrap();
            assert_eq!(most(&db, false), n);
        }
        assert_eq!(most(&db, true), None);
    }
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
