//! Runs DAKZO's own checks on this computer. They work in a throwaway folder with
//! their own profile folders, so neither the owner's files nor their settings or
//! AI models are in reach. Kept are the names of checks, the readings, and why a
//! check failed; that text is about made-up data and is cleaned before it is saved.
use serde_json::{json, Value};
use std::{fs, io::{BufRead, BufReader}, path::Path, process::{Command, Stdio}, time::{Duration, Instant}};

pub const EXE: &str = if cfg!(windows) { "dakzo-checks.exe" } else { "dakzo-checks" };
const LONGEST: Duration = Duration::from_secs(20 * 60);
/// Everything about the assistant, and the links Windows has and Linux has not.
const WHAT: [&str; 3] = ["assistant::", "junction_workspace_root_cannot_redirect_generated_writes", "recovery_rejects_a_junction_in_the_transition_directory"];
/// Reads DAKZO's own source, which is not in the package.
const NOT: &str = "this_repositorys_own_lock_file_is_read_without_losing_a_byte";

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Seen { pub passed: usize, pub failed: Vec<String>, pub total: usize, pub reading: Value, pub ended: bool, pub why: Vec<(String, String)>, about: Option<String>, pub alone: Vec<String> }
impl Seen {
    pub fn line(&mut self, line: &str) {
        // After all results, each failed check has a part of its own with its reason.
        if let Some(name) = line.strip_prefix("---- ").and_then(|l| l.strip_suffix(" stdout ----")) { let name = name.rsplit("::").next().unwrap_or("").to_owned(); self.why.push((name.clone(), String::new())); self.about = Some(name); return }
        if line == "failures:" { self.about = None }
        if self.about.is_some() { if let Some((_, text)) = self.why.last_mut() { if !line.trim().is_empty() && !line.starts_with("note: ") && text.chars().count() < 1200 { text.extend(line.trim_end().chars().take(500)); text.push('\n') } } return }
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
    c.args(args).current_dir(home).env_remove("OLLAMA_MODELS").env_remove("OLLAMA_HOST").env("GIT_CONFIG_GLOBAL", home.join("gitconfig"));
    for k in ["TEMP", "TMP", "TMPDIR", "USERPROFILE", "HOME"] { c.env(k, home); }
    // Laid out as Windows does it, since browsers look for these below the profile.
    for (k, at) in [("LOCALAPPDATA", "AppData/Local"), ("APPDATA", "AppData/Roaming")] { let _ = fs::create_dir_all(home.join(at)); c.env(k, home.join(at)); }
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
fn folder() -> std::path::PathBuf { std::env::temp_dir().join(format!("dakzo-t{}", std::process::id())) }
/// One named part of the checks, in a throwaway folder of its own.
fn only(package: &Path, args: &[&str], tell: &mut dyn FnMut(&Seen)) -> (Seen, Option<String>) {
    let (program, home) = (package.join("checks").join(EXE), folder());
    let mut seen = Seen::default();
    let _ = fs::remove_dir_all(&home);
    if fs::create_dir_all(&home).is_err() { return (seen, Some("The test folder could not be written.".into())) }
    let error = part(&program, &home, args, Instant::now() + Duration::from_secs(180), tell, &mut seen).err();
    let _ = fs::remove_dir_all(&home);
    (seen, error)
}
/// What DAKZO reads about this computer now.
pub fn reading(package: &Path) -> Value { only(package, &["readings_of_this_computer", "--ignored", "--nocapture"], &mut |_| {}).0.reading }
/// Real services on the internet, asked without any account.
pub fn online(package: &Path, tell: &mut dyn FnMut(&Seen)) -> (Seen, Option<String>) { only(package, &["real_places_answer", "real_doors_answer", "--ignored", "--test-threads", "1"], tell) }
/// Runs all checks. The answer says what was seen, also when they did not finish.
pub fn run(package: &Path, tell: &mut dyn FnMut(&Seen)) -> (Seen, Option<String>) {
    // Short, because Git on Windows cannot use long paths; the folder of the package can be deep.
    let (program, home) = (package.join("checks").join(EXE), folder());
    let mut seen = Seen::default();
    let _ = fs::remove_dir_all(&home);
    if fs::create_dir_all(&home).and_then(|()| fs::write(home.join("gitconfig"), "[user]\n\tname = DAKZO test\n\temail = test@example.invalid\n")).is_err() { return (seen, Some("The test folder could not be written.".into())) }
    let until = Instant::now() + LONGEST;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(2, 6).to_string();
    let error = part(&program, &home, &["readings_of_this_computer", "--ignored", "--nocapture"], until, tell, &mut seen)
        .and_then(|()| { (seen.passed, seen.total) = (0, 0); let mut args = WHAT.to_vec(); args.extend(["--skip", NOT, "--test-threads", &threads]); part(&program, &home, &args, until, tell, &mut seen) }).err();
    // Once more, one after the other: it shows whether a busy computer was the reason. They still count as failed.
    if error.is_none() && !seen.failed.is_empty() && seen.failed.len() <= 20 {
        let mut again = Seen::default();
        let names = seen.failed.clone();
        let mut args: Vec<&str> = names.iter().map(String::as_str).collect();
        args.extend(["--test-threads", "1"]);
        let _ = part(&program, &home, &args, until, &mut |_| {}, &mut again);
        if again.ended { seen.alone = names.into_iter().filter(|n| !again.failed.contains(n)).collect(); seen.why.extend(again.why.into_iter().map(|(n, w)| (format!("{n} (alone)"), w))) }
    }
    let _ = fs::remove_dir_all(&home);
    (seen, error)
}
pub fn words(r: &Value) -> String {
    let n = |k: &str, unit: &str| r[k].as_i64().map_or("not reported".into(), |v| format!("{v}{unit}"));
    format!("Battery {}, memory {} ({} free), temperature {}, browser {}, text recognition {}", n("battery", " %"), n("memory_gb", " GB"), n("free_gb", " GB"), n("celsius", " °C"), r["browser"].as_str().unwrap_or("not found"), r["text_recognition"].as_str().unwrap_or("not reported"))
}
pub fn record(seen: &Seen, error: &Option<String>) -> Value { json!({"passed":seen.passed,"failed":seen.failed,"total":seen.total,"why":seen.why,"passed_alone":seen.alone,"reading":seen.reading,"error":error}) }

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
        for l in ["test a::one ... FAILED", "", "failures:", "", "---- a::one stdout ----", "thread 'a::one' panicked at src/a.rs:1:2:", "left: 1", "note: run with", "", "failures:", "    a::one", "", "test result: FAILED. 0 passed"] { s.line(l) }
        assert_eq!((s.why.clone(), s.ended, s.failed.len()), (vec![("one".to_owned(), "thread 'a::one' panicked at src/a.rs:1:2:\nleft: 1\n".to_owned())], true, 1));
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
