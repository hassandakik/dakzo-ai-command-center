//! Runs DAKZO's own checks on this computer. They work in a throwaway folder with
//! their own profile folders, so neither the owner's files nor their settings or
//! AI models are in reach. Only the names of checks and the readings are kept.
use serde_json::{json, Value};
use std::{fs, io::{BufRead, BufReader}, path::Path, process::{Command, Stdio}, time::{Duration, Instant}};

pub const EXE: &str = if cfg!(windows) { "dakzo-checks.exe" } else { "dakzo-checks" };
const LONGEST: Duration = Duration::from_secs(20 * 60);
/// Everything about the assistant, and the links Windows has and Linux has not.
const WHAT: [&str; 3] = ["assistant::", "junction_workspace_root_cannot_redirect_generated_writes", "recovery_rejects_a_junction_in_the_transition_directory"];
/// Reads DAKZO's own source, which is not in the package.
const NOT: &str = "this_repositorys_own_lock_file_is_read_without_losing_a_byte";

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Seen { pub passed: usize, pub failed: Vec<String>, pub total: usize, pub reading: Value, pub ended: bool }
impl Seen {
    pub fn line(&mut self, line: &str) {
        // A check may print something before its result, on the same line.
        if let Some(json) = line.split_once("READING ").and_then(|(_, j)| serde_json::from_str(j).ok()) { self.reading = json }
        if let Some(n) = line.strip_prefix("running ").and_then(|l| l.split(' ').next()?.parse::<usize>().ok()) { self.total += n }
        if line.starts_with("test result: ") { self.ended = true; return }
        let Some(rest) = line.strip_prefix("test ") else { return };
        let name = rest.split(' ').next().unwrap_or("").rsplit("::").next().unwrap_or("");
        // Checks that need more than this computer are left out of the count.
        if rest.contains(" ... ignored") { self.total = self.total.saturating_sub(1) }
        else if rest.ends_with("... ok") { self.passed += 1 } else if rest.ends_with("... FAILED") && !self.failed.iter().any(|f| f == name) { self.failed.push(name.into()) }
    }
}
fn part(program: &Path, home: &Path, args: &[&str], until: Instant, tell: &mut dyn FnMut(&Seen), seen: &mut Seen) -> Result<(), String> {
    let mut c = Command::new(program);
    // Every folder a program could take from Windows points into the test folder.
    c.args(args).current_dir(home).env_remove("OLLAMA_MODELS").env_remove("OLLAMA_HOST").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", home.join("gitconfig"));
    for k in ["TEMP", "TMP", "TMPDIR", "USERPROFILE", "HOME", "LOCALAPPDATA", "APPDATA"] { c.env(k, home); }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("The checks could not be started ({:?}).", e.kind()))?;
    let out = child.stdout.take().ok_or("The checks could not be read.")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || for l in BufReader::new(out).lines().map_while(Result::ok) { if tx.send(l).is_err() { break } });
    seen.ended = false;
    loop {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(l) => { seen.line(&l); tell(seen); if seen.ended { break } }
            Err(e) => {
                let _ = child.kill(); let _ = child.wait();
                return Err(if e == std::sync::mpsc::RecvTimeoutError::Timeout { "The checks did not finish in 20 minutes." } else { "The checks ended early." }.into());
            }
        }
    }
    let _ = child.wait();
    Ok(())
}
/// Runs all checks. The answer says what was seen, also when they did not finish.
pub fn run(package: &Path, tell: &mut dyn FnMut(&Seen)) -> (Seen, Option<String>) {
    // Short, because Git on Windows cannot use long paths; the folder of the package can be deep.
    let (program, home) = (package.join("checks").join(EXE), std::env::temp_dir().join(format!("dakzo-t{}", std::process::id())));
    let mut seen = Seen::default();
    let _ = fs::remove_dir_all(&home);
    if fs::create_dir_all(&home).and_then(|()| fs::write(home.join("gitconfig"), "[user]\n\tname = DAKZO test\n\temail = test@example.invalid\n")).is_err() { return (seen, Some("The test folder could not be written.".into())) }
    let until = Instant::now() + LONGEST;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(2, 6).to_string();
    let error = part(&program, &home, &["readings_of_this_computer", "--ignored", "--nocapture"], until, tell, &mut seen)
        .and_then(|()| { (seen.passed, seen.total) = (0, 0); let mut args = WHAT.to_vec(); args.extend(["--skip", NOT, "--test-threads", &threads]); part(&program, &home, &args, until, tell, &mut seen) }).err();
    let _ = fs::remove_dir_all(&home);
    (seen, error)
}
pub fn words(r: &Value) -> String {
    let n = |k: &str, unit: &str| r[k].as_i64().map_or("not reported".into(), |v| format!("{v}{unit}"));
    format!("Battery {}, memory {} ({} free), temperature {}, browser {}, text recognition {}", n("battery", " %"), n("memory_gb", " GB"), n("free_gb", " GB"), n("celsius", " °C"), r["browser"].as_str().unwrap_or("not found"), r["text_recognition"].as_str().unwrap_or("not reported"))
}
pub fn record(seen: &Seen, error: &Option<String>) -> Value { json!({"passed":seen.passed,"failed":seen.failed,"total":seen.total,"reading":seen.reading,"error":error}) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn results_and_readings_are_taken_from_the_output() {
        let mut s = Seen::default();
        for l in ["running 3 tests", "test assistant::a::tests::one ... ok", "test assistant::a::tests::two ... FAILED", "test assistant::a::tests::three ... ignored, needs npm", "READING {\"battery\":80,\"memory_gb\":15}", "    assistant::a::tests::two", "test result: FAILED. 1 passed; 1 failed"] { s.line(l) }
        assert_eq!((s.passed, s.failed.clone(), s.total, s.ended), (1, vec!["two".to_string()], 2, true));
        assert_eq!(words(&s.reading), "Battery 80 %, memory 15 GB (not reported free), temperature not reported, browser not found, text recognition not reported");
        let mut s = Seen::default();
        s.line("test assistant::upkeep::tests::readings_of_this_computer ... READING {\"battery\":null}");
        assert!(s.reading.is_object());
    }
    #[test]
    fn a_missing_program_is_an_error_and_never_a_pass() {
        let d = std::env::temp_dir().join(format!("dakzo-inside-{}", std::process::id()));
        let (seen, error) = run(&d, &mut |_| {});
        assert!(error.is_some() && seen.passed == 0);
        let _ = fs::remove_dir_all(d);
    }
}
