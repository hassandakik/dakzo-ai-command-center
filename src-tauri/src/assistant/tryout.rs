//! The build and test commands of a technology, run in the verified isolated
//! sandbox and nowhere else. The commands come from the adapter as it is
//! stored, never from the window. Without the sandbox nothing is run.
use super::{asking, files, redact::redact, stacks, store::R, Assistant};
use serde_json::{json, Value};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};

const KIND: &str = "sandbox";
/// One program with its words. Everything a shell would interpret is refused:
/// there is no shell in between that could.
pub(super) fn plain(command: &str) -> R<Vec<String>> {
    let words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
    if words.is_empty() { return Err("ADAPTER_COMMAND_MISSING") }
    if !words.iter().all(|w| w.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:@,+".contains(c)) && !w.split('/').any(|p| p == "..")) || words[0].contains(['/', '=']) { return Err("ADAPTER_COMMAND_NOT_PLAIN") }
    // The only programs that the verified images contain and may start.
    if !["node", "npm", "npx", "cargo"].contains(&words[0].as_str()) { return Err("SANDBOX_HAS_NO_TOOL") }
    Ok(words)
}
/// Whether the sandbox itself is missing, or it only refused this project.
fn missing(code: &str) -> bool { ["WSL", "PODMAN", "ROOTLESS", "RECOVERY", "CONTAINMENT"].iter().any(|k| code.contains(k)) }

impl Assistant {
    pub(super) fn sandbox_state(&self, project: &str) -> R<Value> {
        self.project_root(project)?;
        Ok(json!({"connected":self.inner.coder.is_some(),"job":asking::job(&*self.inner.db()?, project, KIND)?}))
    }
    pub(super) fn sandbox_run(&self, project: &str, folder: &str, name: &str, test: bool) -> R<Value> {
        let root = self.project_root(project)?;
        let adapters = stacks::all(&*self.inner.db()?)?;
        let found = stacks::detect(&root, &adapters, &|| false)?.into_iter().find(|f| f.folder == folder && f.name == name).ok_or("NOT_FOUND")?;
        let command = if test { found.test } else { found.build };
        let words = plain(&command)?;
        let coder = self.inner.coder.clone().ok_or("SANDBOX_NOT_AVAILABLE")?;
        let place = if folder.is_empty() { root.clone() } else { files::resolve(&root, folder)? };
        let what = format!("{}{command}", if folder.is_empty() { String::new() } else { format!("{folder}: ") });
        self.draft_later(project, KIND, &what, move |_, stop| {
            let cancel = Arc::new(AtomicBool::new(false));
            // The emergency stop and the time limit reach the container too.
            let end = std::thread::scope(|s| {
                let run = s.spawn(|| coder.sandbox(&place, &[words], &cancel));
                while !run.is_finished() { if stop().is_some() { cancel.store(true, Ordering::Release) } std::thread::sleep(std::time::Duration::from_millis(100)) }
                run.join().map_err(|_| "JOB_INTERRUPTED")
            })?;
            if let Some(code) = stop() { return Err(code) }
            Ok(match end {
                Ok(v) => json!({"ran":true,"passed":v["exit_code"] == 0,"exit_code":v["exit_code"],"commands":v["commands"],"image":v["image"],"output":files::clip(&redact(v["output"].as_str().unwrap_or("")), 20_000)}),
                Err(why) => { let code = why.split(':').next().unwrap_or("").to_owned(); json!({"ran":false,"missing":missing(&code),"reason":code}) }
            })
        })
    }
    pub(super) fn sandbox_stop(&self) -> R<Value> { if let Some(c) = &self.inner.coder { c.cancel() } Ok(Value::Null) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_plain_commands_of_known_programs_are_taken() {
        assert_eq!(plain("npm run build:app -- --mode=ci").unwrap(), ["npm", "run", "build:app", "--", "--mode=ci"]);
        for bad in ["npm test && curl x", "npm test; ls", "npm $(id)", "npm test > /etc/x", "cargo test | sh", "npm 'a b'", "npm --prefix ../other test", "npm `id`", "./npm test", "A=1 npm test"] { assert_eq!(plain(bad), Err("ADAPTER_COMMAND_NOT_PLAIN"), "{bad}") }
        for none in ["sh run", "bash build", "python -m pytest", "go test ./...", "dotnet test"] { assert_eq!(plain(none), Err("SANDBOX_HAS_NO_TOOL"), "{none}") }
        assert_eq!(plain("  "), Err("ADAPTER_COMMAND_MISSING"));
        assert!(missing("WSL2_NOT_VERIFIED") && missing("PODMAN_IMAGE_NOT_INSTALLED") && !missing("TEST_SUITE_EMPTY"));
    }
}
