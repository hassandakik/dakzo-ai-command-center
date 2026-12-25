//! Which programs that belong to DAKZO use memory and processor time now: the
//! app, its window, the safety controller, the document reader, Ollama, Git and tests. Only what
//! the operating system says is shown; what it does not say stays unknown and
//! is never counted as zero. No process is touched.
use super::Assistant;
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, sync::Mutex, time::{Duration, Instant}};

/// One process. `None` means the system did not say.
#[derive(Clone, Debug, PartialEq)]
struct Process { id: u32, parent: u32, name: String, start: u64, memory: Option<u64>, time: Option<u64>, controller: bool }
const KINDS: [&str; 7] = ["app", "window", "controller", "reader", "ollama", "git", "tests"];

fn base(name: &str) -> String { let n = name.to_ascii_lowercase(); n.strip_suffix(".exe").unwrap_or(&n).to_owned() }
fn ollama(name: &str) -> bool { let n = base(name); n == "ollama" || n == "ollama app" || n.starts_with("ollama_") || n.starts_with("ollama-") }
/// What each process is to DAKZO: itself, below it, or Ollama anywhere.
fn sort(all: &[Process], me: u32, reader: u32) -> HashMap<u32, &'static str> {
    let by: HashMap<u32, &Process> = all.iter().map(|p| (p.id, p)).collect();
    let below = |p: &Process| {
        let (mut at, mut seen) = (p, HashSet::new());
        while at.id != me {
            if !seen.insert(at.id) { return false }
            // A number can be used again: a parent never starts after its child.
            match by.get(&at.parent) { Some(up) if up.start <= at.start => at = up, _ => return false }
        }
        true
    };
    all.iter().filter_map(|p| {
        let kind = if p.id == me { "app" } else if ollama(&p.name) { "ollama" } else if !below(p) { return None }
            // Both are this program once more; only the reader is known by its number.
            else if p.id == reader { "reader" }
            else if p.controller { "controller" }
            else if base(&p.name).contains("webview") || base(&p.name).starts_with("webkit") { "window" }
            else if base(&p.name) == "git" || base(&p.name).starts_with("git-") { "git" }
            else { "tests" };
        Some((p.id, kind))
    }).collect()
}
/// Sums of one kind. One process the system keeps quiet about makes the sum unknown.
fn table(before: &[Process], now: &[Process], (me, reader): (u32, u32), total: Option<u64>) -> Vec<Value> {
    let (kinds, old): (_, HashMap<(u32, u64), Option<u64>>) = (sort(now, me, reader), before.iter().map(|p| ((p.id, p.start), p.time)).collect());
    KINDS.iter().map(|kind| {
        let mine: Vec<&Process> = now.iter().filter(|p| kinds.get(&p.id) == Some(kind)).collect();
        let memory: Option<u64> = mine.iter().map(|p| p.memory).sum();
        // One that only started since is counted from its start.
        let used: Option<u64> = mine.iter().map(|p| Some(p.time?.saturating_sub(match old.get(&(p.id, p.start)) { Some(t) => (*t)?, None => 0 }))).sum();
        let part = match (used, total) { (Some(u), Some(t)) if t > 0 => Some((u as f64 * 1000.0 / t as f64).round().min(1000.0) / 10.0), _ => None };
        json!({"kind":kind,"count":mine.len(),"memory":if mine.is_empty() { None } else { memory },"processor":if mine.is_empty() { None } else { part }})
    }).collect()
}

#[cfg(not(windows))]
fn list() -> Option<Vec<Process>> {
    Some(std::fs::read_dir("/proc").ok()?.flatten().filter_map(|e| {
        let id: u32 = e.file_name().to_str()?.parse().ok()?;
        let read = |f: &str| std::fs::read_to_string(e.path().join(f)).ok();
        let stat = read("stat")?;
        // The name stands in brackets and may contain brackets itself.
        let (head, rest) = stat.rsplit_once(')')?;
        let name = head.split_once('(')?.1.to_owned();
        let w: Vec<&str> = rest.split_whitespace().collect();
        let n = |i: usize| w.get(i).and_then(|v| v.parse::<u64>().ok());
        // A process that has ended and only waits to be noticed uses nothing.
        if w.first() == Some(&"Z") { return None }
        let memory = match read("status") {
            // Without this line a program has given its memory back: it is ending, and uses nothing.
            Some(s) => Some(s.lines().find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse::<u64>().ok())? * 1024),
            None if !e.path().exists() => return None,
            None => None,
        };
        let controller = read("cmdline").is_some_and(|c| c.split('\0').any(|a| a == "--synthetic-controller"));
        Some(Process { id, parent: n(1)? as u32, name, start: n(19)?, memory, time: n(11).zip(n(12)).map(|(a, b)| a + b), controller })
    }).collect())
}
#[cfg(windows)]
fn list() -> Option<Vec<Process>> {
    use std::ffi::c_void;
    #[repr(C)] struct Entry { size: u32, usage: u32, id: u32, heap: usize, module: u32, threads: u32, parent: u32, priority: i32, flags: u32, name: [u16; 260] }
    #[repr(C)] #[derive(Default)] struct Time { low: u32, high: u32 }
    #[repr(C)] #[derive(Default)] struct Memory { size: u32, faults: u32, peak: usize, working: usize, a: usize, b: usize, c: usize, d: usize, page: usize, page_peak: usize }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, id: u32) -> *mut c_void;
        fn Process32FirstW(h: *mut c_void, e: *mut Entry) -> i32;
        fn Process32NextW(h: *mut c_void, e: *mut Entry) -> i32;
        fn OpenProcess(access: u32, inherit: i32, id: u32) -> *mut c_void;
        fn GetProcessTimes(h: *mut c_void, start: *mut Time, end: *mut Time, kernel: *mut Time, user: *mut Time) -> i32;
        fn K32GetProcessMemoryInfo(h: *mut c_void, m: *mut Memory, size: u32) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    let size = std::mem::size_of::<Entry>() as u32;
    // SAFETY: the calls fill structures of the size they are told; each handle
    // that was opened is closed once, and only looking is asked for.
    unsafe {
        let all = CreateToolhelp32Snapshot(2, 0);
        if all.is_null() || all as isize == -1 { return None }
        let mut e = Entry { size, usage: 0, id: 0, heap: 0, module: 0, threads: 0, parent: 0, priority: 0, flags: 0, name: [0; 260] };
        let mut out = Vec::new();
        let mut more = Process32FirstW(all, &mut e) != 0;
        while more {
            let name = String::from_utf16_lossy(&e.name[..e.name.iter().position(|c| *c == 0).unwrap_or(260)]);
            let (mut start, mut memory, mut time) = (0, None, None);
            let h = OpenProcess(0x1000, 0, e.id);
            if !h.is_null() {
                let (mut s, mut end, mut k, mut u) = (Time::default(), Time::default(), Time::default(), Time::default());
                let n = |t: &Time| u64::from(t.high) << 32 | u64::from(t.low);
                if GetProcessTimes(h, &mut s, &mut end, &mut k, &mut u) != 0 { start = n(&s); time = Some(n(&k) + n(&u)) }
                let mut m = Memory { size: std::mem::size_of::<Memory>() as u32, ..Default::default() };
                if K32GetProcessMemoryInfo(h, &mut m, m.size) != 0 { memory = Some(m.working as u64) }
                CloseHandle(h);
            }
            // The controller is this program a second time, started by itself.
            out.push(Process { id: e.id, parent: e.parent, name, start, memory, time, controller: false });
            more = Process32NextW(all, &mut e) != 0;
        }
        CloseHandle(all);
        let me = std::process::id();
        let own = out.iter().find(|p| p.id == me).map(|p| p.name.clone());
        for p in &mut out { p.controller = p.parent == me && own.as_deref() == Some(p.name.as_str()) }
        Some(out)
    }
}
/// Ollama's processes with the moment they started.
pub(super) fn ollamas() -> Vec<(u32, u64)> { list().unwrap_or_default().into_iter().filter(|p| ollama(&p.name)).map(|p| (p.id, p.start)).collect() }
struct Look { at: Instant, all: Vec<Process> }
/// How the system counts processor time: hundredths of a second, or 100 ns.
const PER_SECOND: f64 = if cfg!(windows) { 1e7 } else { 100.0 };
static LAST: Mutex<Option<Look>> = Mutex::new(None);
fn look() -> Option<Look> { list().map(|all| Look { at: Instant::now(), all }) }

impl Assistant {
    /// What DAKZO and its helpers use now, compared with a look a moment ago.
    pub(super) fn processes(&self) -> Value {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let before = match last.take().filter(|l| (300..60_000).contains(&(l.at.elapsed().as_millis() as u64))) { Some(l) => Some(l), None => { let l = look(); std::thread::sleep(Duration::from_millis(400)); l } };
        let (Some(before), Some(now)) = (before, look()) else { return json!({"known":false,"list":[]}) };
        // All cores together could have worked this long in between.
        let total = std::thread::available_parallelism().ok().map(|n| (now.at.duration_since(before.at).as_secs_f64() * PER_SECOND * n.get() as f64) as u64);
        let mut list = table(&before.all, &now.all, (std::process::id(), super::worker::READER.load(std::sync::atomic::Ordering::Relaxed)), total);
        // Ollama answers but is not among the processes: it runs where DAKZO cannot see it.
        let hidden = list.iter().any(|k| k["kind"] == "ollama" && k["count"] == 0) && self.inner.models().is_ok();
        for k in &mut list { k["hidden"] = (k["kind"] == "ollama" && hidden).into() }
        *last = Some(now);
        json!({"known":true,"list":list})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(id: u32, parent: u32, name: &str, start: u64, memory: Option<u64>, time: Option<u64>) -> Process { Process { id, parent, name: name.into(), start, memory, time, controller: name == "control" } }
    #[test]
    fn processes_are_sorted_and_what_is_unknown_stays_unknown() {
        let before = [p(10, 1, "dakzo", 5, Some(100), Some(50)), p(30, 1, "ollama.exe", 1, Some(1000), None)];
        let now = [p(10, 1, "dakzo", 5, Some(120), Some(60)), p(11, 10, "control", 6, Some(5), Some(1)), p(17, 10, "control", 12, Some(4), Some(2)), p(12, 10, "msedgewebview2.exe", 7, Some(50), Some(5)), p(13, 12, "msedgewebview2.exe", 8, None, Some(5)),
            p(14, 10, "git.exe", 9, Some(7), Some(10)), p(15, 14, "git-remote-https", 10, Some(3), Some(0)), p(16, 10, "node", 11, Some(9), Some(20)), p(30, 1, "ollama.exe", 1, Some(1000), None),
            // The number of its parent was used again by DAKZO later.
            p(40, 10, "other", 2, Some(1), Some(1)), p(41, 1, "stranger", 3, Some(1), Some(1)), p(50, 51, "loop", 4, None, None), p(51, 50, "loop", 4, None, None)];
        let t = table(&before, &now, (10, 17), Some(100));
        let of = |k: &str| { let v = t.iter().find(|v| v["kind"] == k).unwrap(); (v["count"].as_u64().unwrap(), v["memory"].as_u64(), v["processor"].as_f64()) };
        assert_eq!((of("app"), of("controller"), of("window")), ((1, Some(120), Some(10.0)), (1, Some(5), Some(1.0)), (2, None, Some(10.0))));
        assert_eq!(of("reader"), (1, Some(4), Some(2.0)), "not taken for the safety controller");
        assert_eq!((of("git"), of("tests"), of("ollama")), ((2, Some(10), Some(10.0)), (1, Some(9), Some(20.0)), (1, Some(1000), None)));
        assert!(table(&before, &now, (10, 17), None).iter().all(|v| v["processor"].is_null()));
        assert_eq!(table(&[], &[], (10, 0), Some(5))[0], json!({"kind":"app","count":0,"memory":null,"processor":null}));
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn a_process_that_ends_during_the_look_does_not_hide_the_others() {
        let me = std::process::id();
        let until = Instant::now() + Duration::from_secs(2);
        std::thread::scope(|s| {
            s.spawn(|| while Instant::now() < until { std::process::Command::new("true").status().unwrap(); });
            while Instant::now() < until { for p in list().unwrap() { assert!(p.parent != me || p.memory.is_some(), "{p:?}") } }
        });
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn the_numbers_match_what_the_system_says() {
        let b = super::super::services::Bench::new();
        let mut child = std::process::Command::new("sleep").arg("20").spawn().unwrap();
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        let busy = std::thread::spawn(move || while !flag.load(std::sync::atomic::Ordering::Relaxed) { std::hint::spin_loop() });
        let v = b.call(json!({"op":"work","request":{"do":"processes"}})).unwrap();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        busy.join().unwrap();
        let real = std::fs::read_to_string("/proc/self/status").unwrap().lines().find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse::<u64>().ok()).unwrap() * 1024;
        let of = |k: &str| v["list"].as_array().unwrap().iter().find(|x| x["kind"] == k).unwrap().clone();
        let said = of("app")["memory"].as_u64().unwrap();
        assert!(said > real / 3 && said < real * 3 && of("app")["processor"].as_f64().unwrap() > 0.5, "{v} {real}");
        assert!(of("tests")["count"].as_u64().unwrap() >= 1 && of("tests")["memory"].as_u64().unwrap() > 0, "{v}");
        child.kill().unwrap(); child.wait().unwrap();
    }
}
