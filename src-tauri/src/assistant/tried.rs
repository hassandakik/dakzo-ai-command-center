//! A drafted test is tried before the owner sees it, on a copy in the
//! protected area and nowhere else: it has to pass with the function as it is,
//! and each case has to fail once the function is switched off. The project
//! itself is not touched. Without the protected area nothing is claimed.
use super::{files, store::{self, R}, tryout, Assistant, Coder};
use serde_json::Value;
use std::{path::Path, sync::{atomic::{AtomicBool, Ordering}, Arc}};

pub(super) enum Tried {
    /// There is no protected area here, or it cannot run this kind of test.
    Not(String),
    /// What the test program said.
    Failed(String),
    /// The cases that still pass without the function; none is the aim.
    Passed(Vec<String>),
}
/// The command for one test file, where the fixed images can run it.
fn command(root: &Path, test: &str) -> Option<String> {
    let package = std::fs::read_to_string(root.join("package.json")).unwrap_or_default();
    match test.rsplit('.').next()? {
        "js" | "mjs" | "cjs" if !["\"vitest\"", "\"jest\""].iter().any(|k| package.contains(k)) => Some(format!("node --test --test-reporter=tap {test}")),
        "py" => Some(format!("python -m pytest -v {test}")),
        _ => None,
    }
}
/// A folder of its own that is gone afterwards.
pub(super) struct Copy(pub(super) std::path::PathBuf);
impl Copy { pub(super) fn new(data: &Path) -> R<Self> { let c = Self(data.join("tried").join(store::id())); std::fs::create_dir_all(&c.0).map_err(|_| "ASSISTANT_STORAGE_UNAVAILABLE")?; Ok(c) } }
impl Drop for Copy { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

/// One command in the protected area; a stop ends the container too.
pub(super) fn run(coder: &dyn Coder, at: &Path, words: &[String], stop: &dyn Fn() -> Option<&'static str>) -> R<Result<Value, String>> {
    let cancel = Arc::new(AtomicBool::new(false));
    let commands = [words.to_vec()];
    let end = std::thread::scope(|s| {
        let run = s.spawn(|| coder.sandbox(at, &commands, &cancel));
        while !run.is_finished() { if stop().is_some() { cancel.store(true, Ordering::Release) } std::thread::sleep(std::time::Duration::from_millis(50)) }
        run.join().map_err(|_| "JOB_INTERRUPTED")
    })?;
    stop().map_or(Ok(end), Err)
}

impl Assistant {
    /// `off`: the file of the function with the function switched off.
    pub(super) fn try_draft(&self, root: &Path, test: (&str, &str), off: Option<(&str, &str)>, names: &[String], stop: &dyn Fn() -> Option<&'static str>) -> R<Tried> {
        let (Some(coder), Some(line)) = (self.inner.coder.clone(), command(root, test.0)) else { return Ok(Tried::Not(String::new())) };
        let words = tryout::plain(&line)?;
        let copy = Copy::new(&self.inner.dir)?;
        let (mut left, mut failed) = (64_000_000u64, None);
        files::walk(root, &|| stop().is_some(), &mut |path, full, size| {
            let to = copy.0.join(path);
            if size > left { failed = Some("PROJECT_COPY_LIMIT") } else if to.parent().is_none_or(|p| std::fs::create_dir_all(p).is_err()) || std::fs::copy(full, &to).is_err() { failed = Some("PROJECT_READ_FAILED") } else { left -= size }
            failed.is_none()
        })?;
        if let Some(code) = stop() { return Err(code) }
        if let Some(code) = failed { return Ok(Tried::Not(code.into())) }
        let put = |path: &str, text: &str| { let to = files::resolve(&copy.0, path)?; if let Some(p) = to.parent() { let _ = std::fs::create_dir_all(p); } std::fs::write(to, text).map_err(|_| "ASSISTANT_STORAGE_UNAVAILABLE") };
        put(test.0, test.1)?;
        let run = || run(&*coder, &copy.0, &words, stop);
        let said = |v: &Value| v["output"].as_str().unwrap_or("").to_owned();
        match run()? {
            Err(why) => return Ok(Tried::Not(why.split(':').next().unwrap_or("").to_owned())),
            Ok(v) => {
                let all = tryout::named(&said(&v), v["exit_code"] == 0);
                // A program that ends well without naming the new cases ran something else.
                if v["exit_code"] != 0 || !names.iter().all(|n| all.iter().any(|c| same(&c.name, n) && c.outcome == "passed")) { return Ok(Tried::Failed(tryout::failure(&said(&v)))) }
            }
        }
        let Some((path, text)) = off else { return Ok(Tried::Passed(names.to_vec())) };
        put(path, text)?;
        match run()? {
            Err(why) => Ok(Tried::Not(why.split(':').next().unwrap_or("").to_owned())),
            Ok(v) => { let all = tryout::named(&said(&v), v["exit_code"] == 0); Ok(Tried::Passed(names.iter().filter(|n| all.iter().any(|c| same(&c.name, n) && c.outcome == "passed")).cloned().collect())) }
        }
    }
}
fn same(found: &str, name: &str) -> bool { found == name || found.strip_suffix(name).is_some_and(|r| r.ends_with('.')) }
