//! What Windows itself says about this computer, to compare with what DAKZO
//! says, and how fast the owner's AI models answer. Only numbers are kept.
use crate::checks::{when, Measured};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Asks Windows without DAKZO. Nothing is changed by it.
pub fn facts() -> Option<Value> {
    const ASK: &str = "$ErrorActionPreference='Stop';$o=Get-CimInstance Win32_OperatingSystem;$b=@(Get-CimInstance Win32_Battery)[0];@{memory_gb=[int][math]::Floor($o.TotalVisibleMemorySize/1MB);free_gb=[int][math]::Floor($o.FreePhysicalMemory/1MB);battery=$(if($b){[int]$b.EstimatedChargeRemaining}else{$null});up_seconds=[int]((Get-Date)-$o.LastBootUpTime).TotalSeconds}|ConvertTo-Json -Compress";
    if !cfg!(windows) { return None }
    // The first start of PowerShell can take longer than one try allows.
    (0..3).find_map(|_| crate::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", ASK])).and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object)
}
/// The running installed DAKZO: seconds since it started. Copies in other folders do not count.
pub fn installed_runs(path: &str) -> Option<i64> {
    if path.contains('\'') { return None }
    crate::run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &format!("$p=Get-Process|Where-Object{{$_.Path -eq '{path}'}}|Sort-Object StartTime|Select-Object -First 1;if($p){{[int]((Get-Date)-$p.StartTime).TotalSeconds}}")])?.trim().parse().ok()
}
/// The program behind DAKZO's own entry for starting with Windows.
pub fn started_by(entry: &str) -> Option<String> { let l = entry.lines().find(|l| l.contains("REG_SZ"))?.split_once("REG_SZ")?.1.trim(); l.strip_prefix('"')?.split_once('"').filter(|(_, more)| more.trim() == "--background").map(|(p, _)| p.to_owned()) }
/// Started by Windows after signing in, not later by hand or by this test.
pub fn by_itself(entry: Option<String>, up: Option<i64>, runs: Option<i64>, here: i64) -> Measured {
    let (Some(_), Some(up)) = (entry, up) else { return Measured::Fail("Start with Windows is not switched on in the installed DAKZO.".into()) };
    let Some(runs) = runs else { return Measured::Fail("The installed DAKZO is not running.".into()) };
    let after = up - runs;
    when(runs > here && (0..=900).contains(&after), format!("Windows started {} minutes ago and DAKZO {after} seconds after it, before this test was opened.", up / 60), format!("DAKZO started {after} seconds after Windows; this test runs since {here} seconds. Restart Windows, sign in and wait a minute before you open this test."))
}
/// Both readings side by side. Free memory moves between them.
pub fn same(ours: &Value, theirs: Option<&Value>) -> Measured {
    let Some(t) = theirs else { return Measured::Fail("Windows did not answer the comparison.".into()) };
    let n = |v: &Value, k: &str| v[k].as_i64();
    let show = |v: Option<i64>| v.map_or("none".to_owned(), |v| v.to_string());
    let mut off = vec![];
    let mut seen = vec![];
    for (key, name, apart) in [("memory_gb", "memory GB", 1), ("free_gb", "free memory GB", 3), ("battery", "battery %", 3)] {
        let (a, b) = (n(ours, key), n(t, key));
        seen.push(format!("{name}: DAKZO {}, Windows {}", show(a), show(b)));
        if match (a, b) { (Some(a), Some(b)) => (a - b).abs() > apart, (None, None) => key != "battery", _ => true } { off.push(name) }
    }
    let seen = seen.join("; ");
    when(off.is_empty(), format!("{seen}."), format!("{seen}. Too far apart: {}.", off.join(", ")))
}

#[cfg(windows)]
fn times() -> Option<(u64, u64)> {
    #[link(name = "kernel32")]
    extern "system" { fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32; }
    let (mut i, mut k, mut u) = (0u64, 0u64, 0u64);
    // SAFETY: a FILETIME is two 32-bit halves, the same 8 bytes as these numbers.
    (unsafe { GetSystemTimes(&mut i, &mut k, &mut u) } != 0).then_some((i, k + u))
}
#[cfg(not(windows))]
fn times() -> Option<(u64, u64)> { None }

/// One short answer: seconds to load, words read and written per second, and how busy the processor was.
fn one(model: &str, threads: Option<usize>) -> Option<Value> {
    let mut q = json!({"model":model,"prompt":"Explain in simple words how a lighthouse helps ships at night.","stream":false,"think":false,"keep_alive":"2m","options":{"num_predict":80,"temperature":0,"seed":1,"num_ctx":2048}});
    if let Some(n) = threads { q["options"]["num_thread"] = n.into() }
    let before = times();
    let mut a = crate::ollama_ask("/api/generate", Some(&q), Duration::from_secs(300))?;
    // Some models do not know this switch.
    if a["error"].is_string() { q.as_object_mut()?.remove("think"); a = crate::ollama_ask("/api/generate", Some(&q), Duration::from_secs(300))? }
    let busy = before.zip(times()).map(|((i, a), (i2, a2))| 100 - (i2 - i) * 100 / (a2 - a).max(1));
    let speed = |n: &str, d: &str| Some((a[n].as_f64()? / (a[d].as_f64()? / 1e9).max(0.001) * 10.0).round() / 10.0);
    Some(json!({"model":model,"threads":threads,"load_s":(a["load_duration"].as_f64()? / 1e8).round() / 10.0,"read_per_s":speed("prompt_eval_count", "prompt_eval_duration"),"write_per_s":speed("eval_count", "eval_duration")?,"processor":busy}))
}
/// The smallest models first, at most four and five minutes in all.
pub fn speeds(tell: &mut dyn FnMut(String)) -> Vec<Value> {
    let mut all: Vec<(u64, String)> = crate::ollama("/api/tags").and_then(|v| v["models"].as_array().cloned()).unwrap_or_default().iter()
        // An embedding model writes nothing, and a cloud model is not on this computer.
        .filter_map(|m| Some((m["size"].as_u64()?, m["name"].as_str()?.to_owned()))).filter(|(size, n)| *size > 100_000_000 && !n.contains("embed") && !n.contains("cloud")).collect();
    all.sort();
    let (began, mut out) = (Instant::now(), vec![]);
    let half = std::thread::available_parallelism().map_or(2, |n| n.get() / 4).max(1);
    for (n, (_, model)) in all.iter().take(4).enumerate() {
        if began.elapsed() > Duration::from_secs(300) { break }
        tell(format!("Model {} of {}", n + 1, all.len().min(4)));
        out.extend(one(model, None));
        // Whether fewer processor threads really leave more of the processor free.
        if n == 0 { out.extend(one(model, Some(half))) }
    }
    out
}
pub fn spoken(all: &[Value]) -> Measured {
    let line = |v: &Value| format!("{}{}: {} words read and {} written per second, load {} s{}", v["model"].as_str().unwrap_or("?"), v["threads"].as_i64().map_or(String::new(), |t| format!(" with {t} threads")), v["read_per_s"], v["write_per_s"], v["load_s"], v["processor"].as_i64().map_or(String::new(), |p| format!(", processor {p} %")));
    when(!all.is_empty(), all.iter().map(line).collect::<Vec<_>>().join("; ") + ".", "No model gave an answer.")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ok(m: Measured) -> bool { matches!(m, Measured::Pass(_)) }
    #[test]
    fn a_start_counts_only_when_windows_made_it() {
        let entry = "\r\nHKEY_CURRENT_USER\\Software\r\n    DAKZO    REG_SZ    \"C:\\Program Files\\D\\dakzo.exe\" --background\r\n";
        assert_eq!(started_by(entry).as_deref(), Some("C:\\Program Files\\D\\dakzo.exe"));
        assert!(started_by("    DAKZO    REG_SZ    evil.exe").is_none());
        let p = || Some("x".to_owned());
        assert!(ok(by_itself(p(), Some(600), Some(560), 100)));
        for (entry, up, runs, here) in [(None, Some(600), Some(560), 100), (p(), Some(600), None, 100), (p(), Some(600), Some(50), 100), (p(), Some(9000), Some(560), 100)] { assert!(!ok(by_itself(entry, up, runs, here))) }
    }
    #[test]
    fn readings_must_agree_and_a_missing_one_is_no_agreement() {
        let w = json!({"memory_gb":15,"free_gb":7,"battery":80});
        assert!(ok(same(&json!({"memory_gb":15,"free_gb":6,"battery":79}), Some(&w))));
        assert!(ok(same(&json!({"memory_gb":15,"free_gb":6,"battery":null}), Some(&json!({"memory_gb":15,"free_gb":7,"battery":null})))), "a desktop has no battery");
        for ours in [json!({"memory_gb":31,"free_gb":6,"battery":80}), json!({"memory_gb":15,"free_gb":6,"battery":null}), json!({})] { assert!(!ok(same(&ours, Some(&w)))) }
        assert!(!ok(same(&w, None)));
    }
}
