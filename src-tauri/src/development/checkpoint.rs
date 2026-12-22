use super::workspace::WorkspaceError;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

fn err(code: &'static str) -> WorkspaceError {
    WorkspaceError::new(code)
}
fn path_text(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", unc)
    } else if let Some(local) = value.strip_prefix(r"\\?\") {
        local.to_owned()
    } else {
        value.into_owned()
    }
}
fn redact_path(mut value: String, path: &Path, label: &str) -> String {
    let raw = path.to_string_lossy().into_owned();
    let native = path_text(path);
    for candidate in [
        raw.clone(),
        raw.replace('\\', "/"),
        native.clone(),
        native.replace('\\', "/"),
    ] {
        if !candidate.is_empty() {
            value = value.replace(&candidate, label)
        }
    }
    value
}
fn sanitize_git_diagnostic(
    command: &str,
    exit: Option<i32>,
    stderr: &str,
    root: &Path,
    store: &Path,
) -> String {
    let mut detail = stderr.replace('\0', "").replace(['\r', '\n'], " ");
    detail = redact_path(detail, store, "<checkpoint-store>");
    detail = redact_path(detail, root, "<workspace>");
    if detail.len() > 1_000 {
        let mut end = 1_000;
        while !detail.is_char_boundary(end) {
            end -= 1;
        }
        detail.truncate(end)
    }
    format!(
        "Git diagnostic: command={}; exit={}; stderr={}",
        command,
        exit.map_or_else(|| "terminated".into(), |v| v.to_string()),
        detail.trim()
    )
}
fn git_path(path: &Path) -> PathBuf {
    PathBuf::from(path_text(path))
}
fn process_dir(root: &Path) -> PathBuf {
    root.ancestors()
        .map(git_path)
        .find(|path| path.as_os_str().len() < 240 && path.is_dir())
        .unwrap_or_else(|| git_path(root))
}
fn command_path(path: &Path, current: &Path) -> PathBuf {
    let native = git_path(path);
    match native.strip_prefix(current) {
        Ok(relative) if relative.as_os_str().is_empty() => PathBuf::from("."),
        Ok(relative) => relative.to_path_buf(),
        Err(_) => native,
    }
}
pub(crate) fn git_executable() -> &'static str {
    #[cfg(windows)]
    {
        "git.exe"
    }
    #[cfg(unix)]
    {
        "git"
    }
}
fn restricted_git(root: &Path) -> Result<(Command, PathBuf), WorkspaceError> {
    let current = process_dir(root);
    #[cfg(windows)]
    let executable =
        checkpoint_executable_in(&std::env::var_os("PATH").ok_or_else(|| err("GIT_UNAVAILABLE"))?)?;
    #[cfg(not(windows))]
    let executable = git_executable();
    let mut command = crate::background_command(executable);
    command
        .current_dir(&current)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in ["PATH", "Path", "PATHEXT", "SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_PAGER", "cat");
    Ok((command, current))
}
/// Same executable resolution as checkpoints, for the owner's own repository.
/// The owner's identity, credential helper and SSH agent stay available.
pub(crate) fn owner_git(root: &Path) -> Result<Command, WorkspaceError> {
    #[cfg(windows)]
    let executable =
        checkpoint_executable_in(&std::env::var_os("PATH").ok_or_else(|| err("GIT_UNAVAILABLE"))?)?;
    #[cfg(not(windows))]
    let executable = git_executable();
    let mut command = crate::background_command(executable);
    command.current_dir(git_path(root));
    // Inherited GIT_* variables could redirect the repository, index or config.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    command.env("GIT_TERMINAL_PROMPT", "0").env("GCM_INTERACTIVE", "never").env("GIT_PAGER", "cat").env("LC_ALL", "C");
    Ok(command)
}
#[cfg(windows)]
fn checkpoint_executable_in(path: &std::ffi::OsStr) -> Result<PathBuf, WorkspaceError> {
    // Resolve only absolute PATH entries, never the generated workspace/CWD.
    // Git for Windows' cmd launcher starts another process for every command.
    // Use the native executable in that same installation when unambiguous;
    // unknown layouts retain the resolved launcher and all command validations.
    for directory in std::env::split_paths(path).filter(|entry| entry.is_absolute()) {
        let launcher = directory.join(git_executable());
        if !launcher.is_file() {
            continue;
        }
        super::path_security::reject_redirects(&launcher).map_err(|_| err("GIT_UNAVAILABLE"))?;
        if directory
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("cmd"))
        {
            if let Some(installation) = directory.parent() {
                let mut native = Vec::new();
                for runtime in ["ucrt64", "mingw64", "mingw32"] {
                    let candidate = installation.join(runtime).join("bin/git.exe");
                    if candidate.is_file() {
                        super::path_security::reject_redirects(&candidate)
                            .map_err(|_| err("GIT_UNAVAILABLE"))?;
                        native.push(candidate);
                    }
                }
                if native.len() == 1 {
                    return Ok(native.remove(0));
                }
            }
        }
        return Ok(launcher);
    }
    Err(err("GIT_UNAVAILABLE"))
}
fn checked_output(
    mut command: Command,
    code: &'static str,
    label: &str,
    root: &Path,
    store: &Path,
) -> Result<Output, WorkspaceError> {
    let output = command.output().map_err(|_| err("GIT_UNAVAILABLE"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(WorkspaceError::with_diagnostic(
            code,
            sanitize_git_diagnostic(label, output.status.code(), &stderr, root, store),
        ));
    }
    Ok(output)
}
fn command_label(args: &[&str]) -> &'static str {
    match args.first().copied() {
        Some("config") => "git config (local checkpoint identity)",
        Some("add") => "git add",
        Some("commit") => "git commit",
        Some("rev-parse") => "git rev-parse",
        Some("diff") => "git diff",
        Some("status") => "git status",
        Some("reset") => "git reset",
        Some("clean") => "git clean",
        Some("rev-list") => "git rev-list",
        Some("merge-base") => "git merge-base",
        Some("cat-file") => "git cat-file",
        _ => "git checkpoint operation",
    }
}
fn command_error_code(args: &[&str]) -> &'static str {
    match args.first().copied() {
        Some("merge-base") => "GIT_CHECKPOINT_ANCESTRY_FAILED",
        Some("cat-file") => "GIT_CHECKPOINT_OBJECT_FAILED",
        Some("reset") | Some("clean") => "GIT_CHECKPOINT_RESTORE_FAILED",
        Some("rev-parse") | Some("rev-list") => "GIT_CHECKPOINT_READ_FAILED",
        Some("status") | Some("diff") => "GIT_CHECKPOINT_EVIDENCE_FAILED",
        Some("add") | Some("commit") => "GIT_CHECKPOINT_WRITE_FAILED",
        Some("config") => "GIT_CHECKPOINT_CONFIG_FAILED",
        _ => "GIT_CHECKPOINT_FAILED",
    }
}
fn git(root: &Path, store: &Path, args: &[&str]) -> Result<Output, WorkspaceError> {
    let (mut command, current) = restricted_git(root)?;
    let mut git_dir = OsString::from("--git-dir=");
    git_dir.push(command_path(store, &current));
    let mut work_tree = OsString::from("--work-tree=");
    work_tree.push(command_path(root, &current));
    command
        .args(["--no-replace-objects", "-c", "core.longpaths=true"])
        .arg(git_dir)
        .arg(work_tree)
        .args(args);
    checked_output(
        command,
        command_error_code(args),
        command_label(args),
        root,
        store,
    )
}
fn initialize(root: &Path, store: &Path) -> Result<(), WorkspaceError> {
    let (mut command, current) = restricted_git(root)?;
    command
        .args([
            "--no-replace-objects",
            "-c",
            "core.longpaths=true",
            "init",
            "--bare",
            "--quiet",
        ])
        .arg(command_path(store, &current));
    checked_output(
        command,
        "GIT_CHECKPOINT_INIT_FAILED",
        "git init --bare",
        root,
        store,
    )
    .map(|_| ())
}
fn text(output: Output) -> Result<String, WorkspaceError> {
    String::from_utf8(output.stdout)
        .map(|s| s.trim().to_owned())
        .map_err(|_| err("GIT_CHECKPOINT_FAILED"))
}
pub(crate) struct Checkpoints {
    pub store: PathBuf,
    pub baseline: String,
}
#[derive(Debug, Clone)]
pub(crate) struct Candidate {
    pub commit: String,
    pub diff: String,
    pub diff_sha256: String,
}
impl Checkpoints {
    pub(crate) fn create(root: &Path, run_root: &Path) -> Result<Self, WorkspaceError> {
        let store = run_root.join("checkpoint.git");
        if store.exists() {
            return Err(err("GIT_CHECKPOINT_EXISTS"));
        }
        initialize(root, &store)?;
        git(
            root,
            &store,
            &["config", "user.name", "DAKZO local checkpoint"],
        )?;
        git(
            root,
            &store,
            &["config", "user.email", "local@dakzo.invalid"],
        )?;
        git(root, &store, &["add", "-A", "--", "."])?;
        git(
            root,
            &store,
            &[
                "commit",
                "--quiet",
                "--no-gpg-sign",
                "-m",
                "DAKZO verified baseline",
            ],
        )?;
        let baseline = text(git(root, &store, &["rev-parse", "--verify", "HEAD"])?)?;
        if baseline.len() != 40 || !baseline.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(err("GIT_CHECKPOINT_FAILED"));
        }
        Ok(Self { store, baseline })
    }
    pub(crate) fn candidate(&self, root: &Path) -> Result<Candidate, WorkspaceError> {
        git(root, &self.store, &["add", "-A", "--", "."])?;
        let staged = text(git(
            root,
            &self.store,
            &["diff", "--cached", "--name-only", "--"],
        )?)?;
        if !staged.is_empty() {
            git(
                root,
                &self.store,
                &[
                    "commit",
                    "--quiet",
                    "--no-gpg-sign",
                    "-m",
                    "DAKZO independently verified candidate",
                ],
            )?;
        }
        let commit = text(git(root, &self.store, &["rev-parse", "--verify", "HEAD"])?)?;
        self.evidence(root, &commit)
    }
    pub(crate) fn evidence(&self, root: &Path, commit: &str) -> Result<Candidate, WorkspaceError> {
        self.validate(root, commit)?;
        if text(git(root, &self.store, &["rev-parse", "--verify", "HEAD"])?)? != commit {
            return Err(err("CHANGE_EVIDENCE_REJECTED"));
        }
        let diff = text(git(
            root,
            &self.store,
            &[
                "diff",
                "--no-ext-diff",
                "--no-color",
                "--binary",
                &self.baseline,
                &commit,
                "--",
            ],
        )?)?;
        let status = text(git(
            root,
            &self.store,
            &["status", "--porcelain=v1", "--untracked-files=all"],
        )?)?;
        if diff.is_empty() || diff.len() > 256 * 1024 || !status.is_empty() {
            return Err(err("CHANGE_EVIDENCE_REJECTED"));
        }
        let diff_sha256 = format!("{:x}", Sha256::digest(diff.as_bytes()));
        Ok(Candidate {
            commit: commit.into(),
            diff,
            diff_sha256,
        })
    }
    pub(crate) fn open(root: &Path, run_root: &Path) -> Result<Self, WorkspaceError> {
        let store = run_root.join("checkpoint.git");
        let meta =
            std::fs::symlink_metadata(&store).map_err(|_| err("CHECKPOINT_RECOVERY_FAILED"))?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(err("CHECKPOINT_RECOVERY_FAILED"));
        }
        let baseline = text(git(
            root,
            &store,
            &["rev-list", "--max-parents=0", "--reverse", "HEAD"],
        )?)?;
        if baseline.len() != 40
            || baseline.lines().count() != 1
            || !baseline.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(err("CHECKPOINT_RECOVERY_FAILED"));
        }
        Ok(Self { store, baseline })
    }
    pub(crate) fn validate(&self, root: &Path, commit: &str) -> Result<(), WorkspaceError> {
        if commit.len() != 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(err("CHECKPOINT_RECOVERY_FAILED"));
        }
        let kind = text(git(root, &self.store, &["cat-file", "-t", commit])?)?;
        if kind != "commit" {
            return Err(err("CHECKPOINT_RECOVERY_FAILED"));
        }
        git(
            root,
            &self.store,
            &["merge-base", "--is-ancestor", &self.baseline, commit],
        )?;
        Ok(())
    }
    pub(crate) fn head(&self, root: &Path) -> Result<String, WorkspaceError> {
        let head = text(git(root, &self.store, &["rev-parse", "--verify", "HEAD"])?)?;
        self.validate(root, &head)?;
        Ok(head)
    }
    pub(crate) fn validate_ancestor(
        &self,
        root: &Path,
        commit: &str,
        descendant: &str,
    ) -> Result<(), WorkspaceError> {
        self.validate(root, commit)?;
        self.validate(root, descendant)?;
        git(
            root,
            &self.store,
            &["merge-base", "--is-ancestor", commit, descendant],
        )?;
        Ok(())
    }
    pub(crate) fn newest_verified(
        &self,
        root: &Path,
        commits: &[String],
    ) -> Result<String, WorkspaceError> {
        if commits.is_empty() {
            return Err(err("DURABLE_CHECKPOINT_MISSING"));
        }
        for commit in commits {
            self.validate(root, commit)?;
        }
        let history = text(git(
            root,
            &self.store,
            &["rev-list", "--topo-order", "HEAD"],
        )?)?;
        let selected = history
            .lines()
            .find(|candidate| commits.iter().any(|commit| commit == candidate))
            .ok_or_else(|| err("DURABLE_CHECKPOINT_MISSING"))?
            .to_owned();
        for commit in commits {
            self.validate_ancestor(root, commit, &selected)?;
        }
        Ok(selected)
    }
    pub(crate) fn rollback(&self, root: &Path) -> Result<(), WorkspaceError> {
        git(
            root,
            &self.store,
            &["reset", "--hard", &self.baseline, "--"],
        )?;
        git(root, &self.store, &["clean", "-fdx", "--", "."])?;
        let head = text(git(root, &self.store, &["rev-parse", "--verify", "HEAD"])?)?;
        if head != self.baseline {
            return Err(err("ROLLBACK_FAILED"));
        }
        let status = text(git(
            root,
            &self.store,
            &["status", "--porcelain=v1", "--untracked-files=all"],
        )?)?;
        if !status.is_empty() {
            return Err(err("ROLLBACK_FAILED"));
        }
        Ok(())
    }
    pub(crate) fn task(&self, root: &Path, label: &str) -> Result<String, WorkspaceError> {
        if label.is_empty()
            || label.len() > 80
            || !label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(err("GIT_CHECKPOINT_FAILED"));
        }
        git(root, &self.store, &["add", "-A", "--", "."])?;
        let staged = text(git(
            root,
            &self.store,
            &["diff", "--cached", "--name-only", "--"],
        )?)?;
        if !staged.is_empty() {
            git(
                root,
                &self.store,
                &[
                    "commit",
                    "--quiet",
                    "--no-gpg-sign",
                    "-m",
                    "DAKZO verified task checkpoint",
                ],
            )?;
        }
        let commit = text(git(root, &self.store, &["rev-parse", "--verify", "HEAD"])?)?;
        if commit.len() != 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(err("GIT_CHECKPOINT_FAILED"));
        }
        Ok(commit)
    }
    pub(crate) fn restore(&self, root: &Path, commit: &str) -> Result<(), WorkspaceError> {
        self.validate(root, commit)?;
        git(root, &self.store, &["reset", "--hard", commit, "--"])?;
        git(root, &self.store, &["clean", "-fdx", "--", "."])?;
        let head = text(git(root, &self.store, &["rev-parse", "--verify", "HEAD"])?)?;
        let status = text(git(
            root,
            &self.store,
            &["status", "--porcelain=v1", "--untracked-files=all"],
        )?)?;
        if head != commit || !status.is_empty() {
            return Err(err("CHECKPOINT_RECOVERY_FAILED"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{git_executable, sanitize_git_diagnostic, Checkpoints};
    #[cfg(windows)]
    use std::process::Command;
    use std::{fs, path::Path};
    use uuid::Uuid;

    #[cfg(windows)]
    #[test]
    fn checkpoint_resolver_selects_native_git_without_workspace_search() {
        let base = std::env::temp_dir().join(format!("dakzo-git-resolver-{}", Uuid::new_v4()));
        let cmd = base.join("cmd");
        let native = base.join("ucrt64/bin/git.exe");
        fs::create_dir_all(&cmd).unwrap();
        fs::create_dir_all(native.parent().unwrap()).unwrap();
        fs::write(cmd.join("git.exe"), b"synthetic launcher, never executed").unwrap();
        fs::write(&native, b"synthetic native binary, never executed").unwrap();
        let search = std::env::join_paths([Path::new("."), cmd.as_path()]).unwrap();
        assert_eq!(super::checkpoint_executable_in(&search).unwrap(), native);
        assert!(super::checkpoint_executable_in(std::ffi::OsStr::new(".")).is_err());
        let other = base.join("mingw64/bin/git.exe");
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::write(&other, b"ambiguous native binary, never executed").unwrap();
        assert_eq!(
            super::checkpoint_executable_in(&search).unwrap(),
            cmd.join("git.exe")
        );
        fs::remove_file(other).unwrap();
        fs::remove_file(&native).unwrap();
        assert_eq!(
            super::checkpoint_executable_in(&search).unwrap(),
            cmd.join("git.exe")
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn checkpoint_resolver_rejects_redirected_installation() {
        let base = std::env::temp_dir().join(format!("dakzo-git-redirect-{}", Uuid::new_v4()));
        let actual = base.join("actual");
        let redirected = base.join("redirected");
        fs::create_dir_all(&actual).unwrap();
        fs::write(actual.join("git.exe"), b"synthetic binary, never executed").unwrap();
        let status = Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&redirected)
            .arg(&actual)
            .status()
            .unwrap();
        assert!(status.success());
        let result = super::checkpoint_executable_in(redirected.as_os_str());
        fs::remove_dir(&redirected).unwrap();
        assert!(
            result.is_err(),
            "redirected Git installation must not execute"
        );
        let cmd = base.join("cmd");
        let runtime = base.join("ucrt64");
        fs::create_dir_all(&cmd).unwrap();
        fs::create_dir_all(&runtime).unwrap();
        fs::write(cmd.join("git.exe"), b"synthetic launcher, never executed").unwrap();
        let redirected_native = runtime.join("bin");
        let status = Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"])
            .arg(&redirected_native)
            .arg(&actual)
            .status()
            .unwrap();
        assert!(status.success());
        let result = super::checkpoint_executable_in(cmd.as_os_str());
        fs::remove_dir(&redirected_native).unwrap();
        fs::remove_dir_all(base).unwrap();
        assert!(
            result.is_err(),
            "redirected native executable must not execute"
        );
    }

    #[test]
    fn checkpoint_git_executable_matches_the_host_platform() {
        #[cfg(windows)]
        assert_eq!(git_executable(), "git.exe");
        #[cfg(unix)]
        assert_eq!(git_executable(), "git");
    }

    #[test]
    fn git_diagnostic_bounds_multibyte_errors_without_panicking() {
        let stderr = format!("{}界", "x".repeat(999));
        let diagnostic = sanitize_git_diagnostic(
            "git status",
            Some(1),
            &stderr,
            Path::new("workspace"),
            Path::new("store"),
        );
        let detail = diagnostic.split("stderr=").nth(1).unwrap();
        assert_eq!(detail, "x".repeat(999));
        assert!(detail.len() <= 1_000);
    }

    #[test]
    fn git_diagnostic_retains_failure_without_absolute_paths() {
        let root = Path::new(
            r"\\?\C:\Users\owner\AppData\Local\com.dakzo.foundationpreview\development-runs\run\workspace",
        );
        let store = Path::new(
            r"\\?\C:\Users\owner\AppData\Local\com.dakzo.foundationpreview\development-runs\run\checkpoint.git",
        );
        let stderr = r"fatal: cannot mkdir \\?\C:\Users\owner\AppData\Local\com.dakzo.foundationpreview\development-runs\run\checkpoint.git: Invalid argument";
        let diagnostic = sanitize_git_diagnostic("git init --bare", Some(128), stderr, root, store);
        assert!(diagnostic.contains("command=git init --bare"));
        assert!(diagnostic.contains("exit=128"));
        assert!(
            diagnostic.contains("stderr=fatal: cannot mkdir <checkpoint-store>: Invalid argument")
        );
        assert!(!diagnostic.contains("owner"));
        assert!(!diagnostic.contains(r"C:\Users"));
    }

    #[test]
    fn verified_task_checkpoints_restore_the_entire_workspace_without_losing_prior_tasks() {
        let base = std::env::temp_dir().join(format!("dakzo-task-checkpoint-{}", Uuid::new_v4()));
        let work = base.join("workspace");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("a.js"), "a0\n").unwrap();
        fs::write(work.join("b.js"), "b0\n").unwrap();
        let checkpoints = Checkpoints::create(&work, &base).unwrap();
        fs::write(work.join("a.js"), "a1\n").unwrap();
        let first = checkpoints.task(&work, "task-a").unwrap();
        fs::write(work.join("b.js"), "broken\n").unwrap();
        checkpoints.restore(&work, &first).unwrap();
        assert_eq!(fs::read_to_string(work.join("a.js")).unwrap(), "a1\n");
        assert_eq!(fs::read_to_string(work.join("b.js")).unwrap(), "b0\n");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn ancestry_failure_reports_the_exact_sanitized_git_operation() {
        let base =
            std::env::temp_dir().join(format!("dakzo-checkpoint-ancestry-{}", Uuid::new_v4()));
        let work = base.join("workspace");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("a.js"), "a0\n").unwrap();
        let checkpoints = Checkpoints::create(&work, &base).unwrap();
        fs::write(work.join("a.js"), "a1\n").unwrap();
        let candidate = checkpoints.task(&work, "task-a").unwrap();
        let error = checkpoints
            .validate_ancestor(&work, &candidate, &checkpoints.baseline)
            .unwrap_err();
        assert_eq!(error.code(), "GIT_CHECKPOINT_ANCESTRY_FAILED");
        let diagnostic = error.diagnostic().unwrap();
        assert!(diagnostic.contains("command=git merge-base"));
        assert!(diagnostic.contains("exit=1"));
        assert!(!diagnostic.contains(base.to_string_lossy().as_ref()));
        let _ = fs::remove_dir_all(base);
    }
}
