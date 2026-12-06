use super::intelligence;
use super::isolation::IsolationEvidence;
use super::profile::{self, VerificationProfile};
use super::provider::FileChange;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::io::Read;
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};
#[cfg(test)]
use std::{
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_FILES: usize = 10_000;
const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PROTECTION_FILES: usize = 20_000;
const MAX_PROTECTION_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorkspaceError {
    code: &'static str,
    diagnostic: Option<String>,
}
impl WorkspaceError {
    pub(crate) fn new(code: &'static str) -> Self {
        Self {
            code,
            diagnostic: None,
        }
    }
    pub(crate) fn with_diagnostic(code: &'static str, diagnostic: String) -> Self {
        Self {
            code,
            diagnostic: Some(diagnostic),
        }
    }
    pub(crate) fn code(&self) -> &'static str {
        self.code
    }
    pub(crate) fn diagnostic(&self) -> Option<&str> {
        self.diagnostic.as_deref()
    }
}
type R<T> = Result<T, WorkspaceError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct TestFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct TestSpec {
    pub label: String,
    pub files: Vec<TestFile>,
    pub source_probe: String,
    pub profile: VerificationProfile,
    pub image_reference: String,
    pub commands: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct Inspection {
    pub canonical_path: String,
    pub test: TestSpec,
    pub source_manifest_sha256: String,
    pub repository: intelligence::RepositorySummary,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub(crate) struct CopySummary {
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct TestEvidence {
    pub tests: u32,
    pub passed: u32,
    pub failed: u32,
    pub skipped: u32,
    pub todo: u32,
    pub cancelled: u32,
    pub exit_code: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct TestResult {
    pub passed: bool,
    pub cancelled: bool,
    pub timed_out: bool,
    pub output: String,
    pub evidence: TestEvidence,
    pub isolation: IsolationEvidence,
}

fn err(code: &'static str) -> WorkspaceError {
    WorkspaceError::new(code)
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn test_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        ".test.js",
        ".test.mjs",
        ".test.cjs",
        ".spec.js",
        ".spec.mjs",
        ".spec.cjs",
        ".test.ts",
        ".test.tsx",
        ".spec.ts",
        ".spec.tsx",
    ]
    .iter()
    .any(|suffix| lower.ends_with(suffix))
}
fn manifest_digest(files: &[TestFile]) -> String {
    let mut hash = Sha256::new();
    for file in files {
        hash.update(file.path.as_bytes());
        hash.update([0]);
        hash.update(file.bytes.to_le_bytes());
        hash.update(file.sha256.as_bytes());
        hash.update([0]);
    }
    format!("{:x}", hash.finalize())
}
fn scan_protection_manifest(
    root: &Path,
    current: &Path,
    files: &mut Vec<TestFile>,
    total: &mut u64,
    depth: usize,
) -> R<()> {
    if depth > 32 {
        return Err(err("PROJECT_SCAN_LIMIT"));
    }
    let mut entries = fs::read_dir(current)
        .map_err(|_| err("PROJECT_READ_FAILED"))?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|_| err("PROJECT_READ_FAILED"))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(err("PROJECT_PATH_REJECTED"));
        };
        let meta = fs::symlink_metadata(entry.path()).map_err(|_| err("PROJECT_READ_FAILED"))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if ignored_dir(name) {
                continue;
            }
            scan_protection_manifest(root, &entry.path(), files, total, depth + 1)?;
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if files.len() >= MAX_PROTECTION_FILES
            || meta.len() > 2 * 1024 * 1024
            || total
                .checked_add(meta.len())
                .is_none_or(|n| n > MAX_PROTECTION_BYTES)
        {
            return Err(err("PROJECT_PROTECTION_LIMIT"));
        }
        let bytes = fs::read(entry.path()).map_err(|_| err("PROJECT_READ_FAILED"))?;
        let path = entry
            .path()
            .strip_prefix(root)
            .map_err(|_| err("PROJECT_READ_FAILED"))?
            .to_string_lossy()
            .replace('\\', "/");
        files.push(TestFile {
            path,
            bytes: bytes.len() as u64,
            sha256: sha(&bytes),
        });
        *total += bytes.len() as u64;
    }
    Ok(())
}

fn scan_verification_manifest(
    root: &Path,
    current: &Path,
    files: &mut Vec<TestFile>,
    total: &mut u64,
    depth: usize,
) -> R<()> {
    if depth > 32 {
        return Err(err("WORKSPACE_CHANGED_DURING_VERIFICATION"));
    }
    let mut entries = fs::read_dir(current)
        .map_err(|_| err("WORKSPACE_CHANGED_DURING_VERIFICATION"))?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|_| err("WORKSPACE_CHANGED_DURING_VERIFICATION"))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(err("WORKSPACE_CHANGED_DURING_VERIFICATION"));
        };
        if current == root && name == ".dakzo-test-temp" {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|_| err("WORKSPACE_CHANGED_DURING_VERIFICATION"))?;
        if meta.file_type().is_symlink() {
            return Err(err("WORKSPACE_CHANGED_DURING_VERIFICATION"));
        }
        if meta.is_dir() {
            scan_verification_manifest(root, &entry.path(), files, total, depth + 1)?;
            continue;
        }
        if !meta.is_file()
            || files.len() >= MAX_PROTECTION_FILES
            || meta.len() > 2 * 1024 * 1024
            || total
                .checked_add(meta.len())
                .is_none_or(|n| n > MAX_PROTECTION_BYTES)
        {
            return Err(err("WORKSPACE_CHANGED_DURING_VERIFICATION"));
        }
        let bytes =
            fs::read(entry.path()).map_err(|_| err("WORKSPACE_CHANGED_DURING_VERIFICATION"))?;
        let path = entry
            .path()
            .strip_prefix(root)
            .map_err(|_| err("WORKSPACE_CHANGED_DURING_VERIFICATION"))?
            .to_string_lossy()
            .replace('\\', "/");
        files.push(TestFile {
            path,
            bytes: bytes.len() as u64,
            sha256: sha(&bytes),
        });
        *total += bytes.len() as u64;
    }
    Ok(())
}

pub(crate) fn inspect_project(path: &Path) -> R<Inspection> {
    let meta = fs::symlink_metadata(path).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(err("PROJECT_UNAVAILABLE"));
    }
    let canonical = fs::canonicalize(path).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    let index = intelligence::scan(&canonical).map_err(|e| err(e.code()))?;
    let mut files = Vec::new();
    let mut tests = Vec::new();
    let descriptor = profile::profile_for_kind(index.kind);
    if descriptor.profile == VerificationProfile::Unsupported {
        return Err(err(descriptor
            .unavailable_code
            .unwrap_or("NO_AUTHORIZED_ISOLATION")));
    }
    for indexed in &index.files {
        let bytes =
            fs::read(canonical.join(&indexed.path)).map_err(|_| err("PROJECT_READ_FAILED"))?;
        let record = TestFile {
            path: indexed.path.clone(),
            bytes: bytes.len() as u64,
            sha256: sha(&bytes),
        };
        let basename = indexed.path.rsplit('/').next().unwrap_or(&indexed.path);
        let rust_integration = matches!(
            descriptor.profile,
            VerificationProfile::Cargo | VerificationProfile::Tauri
        ) && indexed.path.ends_with(".rs")
            && (indexed.path.starts_with("tests/") || indexed.path.contains("/tests/"));
        if test_name(basename) || rust_integration {
            tests.push(record.clone())
        }
        files.push(record)
    }
    if tests.is_empty() {
        return Err(err("TEST_SUITE_EMPTY"));
    }
    let source_probe = match descriptor.profile {
        VerificationProfile::Cargo => "Cargo.toml",
        VerificationProfile::Tauri => "src-tauri/Cargo.toml",
        _ => "package.json",
    };
    if !files.iter().any(|file| file.path == source_probe) {
        return Err(err("PROJECT_UNAVAILABLE"));
    }
    let label = match descriptor.profile {
        VerificationProfile::Node => {
            format!("Node test runner - {} immutable test file(s)", tests.len())
        }
        VerificationProfile::TypeScript => format!(
            "TypeScript offline build/test - {} immutable test file(s)",
            tests.len()
        ),
        VerificationProfile::ReactVite => format!(
            "React/Vite offline build/test - {} immutable test file(s)",
            tests.len()
        ),
        VerificationProfile::Cargo => format!(
            "Cargo offline test - {} immutable test file(s)",
            tests.len()
        ),
        VerificationProfile::Tauri => format!(
            "Tauri Rust/TypeScript offline build/test - {} immutable test file(s)",
            tests.len()
        ),
        VerificationProfile::Unsupported => return Err(err("NO_AUTHORIZED_ISOLATION")),
    };
    let test = TestSpec {
        label,
        files: tests,
        source_probe: source_probe.into(),
        profile: descriptor.profile,
        image_reference: descriptor.image_reference.into(),
        commands: descriptor
            .commands
            .into_iter()
            .map(|command| command.into_iter().map(str::to_owned).collect())
            .collect(),
    };
    let mut protection = Vec::new();
    let mut total = 0;
    scan_protection_manifest(&canonical, &canonical, &mut protection, &mut total, 0)?;
    Ok(Inspection {
        canonical_path: canonical.to_string_lossy().into_owned(),
        test,
        source_manifest_sha256: manifest_digest(&protection),
        repository: index.summary(),
    })
}

pub(crate) fn verify_source_manifest(path: &Path, expected: &str) -> R<bool> {
    let canonical = fs::canonicalize(path).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    let mut files = Vec::new();
    let mut total = 0;
    scan_protection_manifest(&canonical, &canonical, &mut files, &mut total, 0)?;
    Ok(manifest_digest(&files) == expected)
}
pub(crate) fn verification_manifest(root: &Path) -> R<String> {
    let mut files = Vec::new();
    let mut total = 0;
    scan_verification_manifest(root, root, &mut files, &mut total, 0)?;
    Ok(manifest_digest(&files))
}
pub(crate) fn verify_test_files(root: &Path, expected: &[TestFile]) -> R<bool> {
    if expected.is_empty() {
        return Ok(false);
    }
    for file in expected {
        let relative = relative(&file.path)?;
        let path = root.join(relative);
        let meta = fs::symlink_metadata(&path).map_err(|_| err("TEST_MANIFEST_CHANGED"))?;
        if !meta.is_file() || meta.file_type().is_symlink() || meta.len() != file.bytes {
            return Ok(false);
        }
        let bytes = fs::read(path).map_err(|_| err("TEST_MANIFEST_CHANGED"))?;
        if sha(&bytes) != file.sha256 {
            return Ok(false);
        }
    }
    Ok(true)
}

fn ignored_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | ".hg"
            | ".svn"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | "coverage"
            | ".next"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".superpowers"
            | ".autonomous"
            | ".dakzo-test-temp"
    )
}

fn allowed_file(name: &str, path: &Path) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower == ".env"
        || lower.starts_with(".env.")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || matches!(
            lower.as_str(),
            "id_rsa" | "id_ed25519" | "credentials" | "credentials.json"
        )
    {
        return false;
    }
    if matches!(
        lower.as_str(),
        "package.json" | "cargo.toml" | "pyproject.toml" | "pytest.ini" | "tsconfig.json"
    ) {
        return true;
    }
    matches!(
        path.extension()
            .and_then(|v| v.to_str())
            .map(|v| v.to_ascii_lowercase())
            .as_deref(),
        Some(
            "rs" | "ts"
                | "tsx"
                | "js"
                | "jsx"
                | "mjs"
                | "cjs"
                | "py"
                | "go"
                | "java"
                | "kt"
                | "cs"
                | "cpp"
                | "c"
                | "h"
                | "hpp"
                | "html"
                | "css"
                | "json"
                | "toml"
                | "yaml"
                | "yml"
                | "md"
                | "txt"
                | "sql"
        )
    )
}

pub(crate) fn copy_project(source: &Path, dest: &Path) -> R<CopySummary> {
    if dest.exists() {
        return Err(err("WORKSPACE_ALREADY_EXISTS"));
    }
    let index = intelligence::scan(source).map_err(|e| {
        WorkspaceError::new(if e.code() == "PROJECT_SCAN_LIMIT" {
            "PROJECT_COPY_LIMIT"
        } else {
            e.code()
        })
    })?;
    if index
        .directories
        .iter()
        .any(|path| Path::new(path).components().count() > 32)
    {
        return Err(err("PROJECT_COPY_LIMIT"));
    }
    fs::create_dir_all(dest).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
    let mut summary = CopySummary { files: 0, bytes: 0 };
    for file in &index.files {
        if Path::new(&file.path).components().count() > 32
            || summary.files >= MAX_FILES
            || summary
                .bytes
                .checked_add(file.bytes)
                .is_none_or(|n| n > MAX_BYTES)
        {
            return Err(err("PROJECT_COPY_LIMIT"));
        }
        let relative = relative(&file.path)?;
        let input = source.join(&relative);
        let meta = fs::symlink_metadata(&input).map_err(|_| err("PROJECT_READ_FAILED"))?;
        if !meta.is_file() || meta.file_type().is_symlink() || meta.len() != file.bytes {
            return Err(err("PROJECT_CHANGED_DURING_COPY"));
        }
        let bytes = fs::read(&input).map_err(|_| err("PROJECT_READ_FAILED"))?;
        if bytes.contains(&0) {
            return Err(err("PROJECT_CHANGED_DURING_COPY"));
        }
        let output = dest.join(&relative);
        fs::create_dir_all(
            output
                .parent()
                .ok_or_else(|| err("WORKSPACE_WRITE_FAILED"))?,
        )
        .map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(output)
            .and_then(|mut output| output.write_all(&bytes))
            .map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
        summary.files += 1;
        summary.bytes += bytes.len() as u64;
    }
    if summary.files == 0 {
        return Err(err("PROJECT_EMPTY"));
    }
    Ok(summary)
}

fn relative(path: &str) -> R<PathBuf> {
    if path.is_empty() || path.len() > 240 || path.contains('\\') || path.contains('\0') {
        return Err(err("UNSAFE_MODEL_PATH"));
    }
    let input = Path::new(path);
    let mut output = PathBuf::new();
    let mut first = true;
    for component in input.components() {
        match component {
            Component::Normal(value) => {
                let name = value.to_str().ok_or_else(|| err("UNSAFE_MODEL_PATH"))?;
                let upper = name.split('.').next().unwrap_or("").to_ascii_uppercase();
                if name.contains(':')
                    || name.ends_with(['.', ' '])
                    || matches!(
                        upper.as_str(),
                        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                    )
                    || (upper.len() == 4
                        && (upper.starts_with("COM") || upper.starts_with("LPT"))
                        && matches!(upper.as_bytes()[3], b'1'..=b'9'))
                {
                    return Err(err("UNSAFE_MODEL_PATH"));
                }
                if first && name.eq_ignore_ascii_case(".dakzo-test-temp") {
                    return Err(err("RESERVED_WORKSPACE_PATH"));
                }
                output.push(value);
                first = false
            }
            _ => return Err(err("UNSAFE_MODEL_PATH")),
        }
    }
    if output.as_os_str().is_empty() {
        return Err(err("UNSAFE_MODEL_PATH"));
    }
    Ok(output)
}

#[cfg(test)]
pub(crate) fn apply_changes(root: &Path, changes: &[FileChange]) -> R<Vec<String>> {
    apply_changes_protected(root, changes, &HashSet::new())
}
pub(crate) fn apply_changes_protected(
    root: &Path,
    changes: &[FileChange],
    protected: &HashSet<String>,
) -> R<Vec<String>> {
    let prepared = prepare_changes(root, changes, protected)?;
    let mut paths = Vec::new();
    for (target, path, content) in prepared {
        if target.exists()
            && fs::read(&target).map_err(|_| err("WORKSPACE_READ_FAILED"))? == content
        {
            continue;
        }
        fs::create_dir_all(target.parent().ok_or_else(|| err("UNSAFE_MODEL_PATH"))?)
            .map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
        fs::write(&target, content).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
        paths.push(path);
    }
    Ok(paths)
}
pub(crate) fn validate_changes_protected(
    root: &Path,
    changes: &[FileChange],
    protected: &HashSet<String>,
) -> R<()> {
    prepare_changes(root, changes, protected).map(|_| ())
}
fn protected_project_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    lower
        .split('/')
        .any(|part| matches!(part, "test" | "tests" | "__tests__" | ".github"))
        || [
            "package.json",
            "package-lock.json",
            "npm-shrinkwrap.json",
            "pnpm-lock.yaml",
            "yarn.lock",
            "cargo.toml",
            "cargo.lock",
            "build.rs",
            "tauri.conf.json",
            "tsconfig.json",
        ]
        .contains(&name)
        || name.starts_with("tsconfig.")
        || name.starts_with("vite.config.")
        || name.starts_with("vitest.config.")
        || name.starts_with("jest.config.")
        || test_name(name)
}
fn prepare_changes(
    root: &Path,
    changes: &[FileChange],
    protected: &HashSet<String>,
) -> R<Vec<(PathBuf, String, Vec<u8>)>> {
    if changes.is_empty() || changes.len() > 5 {
        return Err(err("CHANGE_LIMIT"));
    }
    let mut seen = HashSet::new();
    let mut prepared = Vec::new();
    for change in changes {
        let path = change.path();
        let relative = relative(path)?;
        if protected.contains(&path.to_ascii_lowercase()) {
            return Err(err("TEST_MODIFICATION_REJECTED"));
        }
        if protected_project_path(path) {
            return Err(err("PROTECTED_PROJECT_FILE"));
        }
        if !allowed_file(
            relative
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or_else(|| err("UNSAFE_MODEL_PATH"))?,
            &relative,
        ) {
            return Err(err("UNSAFE_MODEL_PATH"));
        }
        if !seen.insert(path.to_ascii_lowercase()) {
            return Err(err("DUPLICATE_MODEL_PATH"));
        }
        let target = root.join(&relative);
        let mut cursor = root.to_path_buf();
        if let Some(parent) = relative.parent() {
            for piece in parent.components() {
                if let Component::Normal(value) = piece {
                    cursor.push(value);
                    if cursor.exists()
                        && fs::symlink_metadata(&cursor)
                            .map_err(|_| err("WORKSPACE_WRITE_FAILED"))?
                            .file_type()
                            .is_symlink()
                    {
                        return Err(err("UNSAFE_MODEL_PATH"));
                    }
                }
            }
        }
        if target.exists()
            && fs::symlink_metadata(&target)
                .map_err(|_| err("WORKSPACE_WRITE_FAILED"))?
                .file_type()
                .is_symlink()
        {
            return Err(err("UNSAFE_MODEL_PATH"));
        }
        let content = match change {
            FileChange::Legacy(value) => {
                if !target.is_file() {
                    return Err(err("LEGACY_REPLACEMENT_TARGET_MISSING"));
                }
                value.content.as_bytes().to_vec()
            }
            FileChange::Targeted(super::provider::TargetedChange::CreateFile {
                content, ..
            }) => {
                if target.exists() {
                    return Err(err("CREATE_TARGET_EXISTS"));
                }
                if target.parent().is_none_or(|parent| !parent.is_dir()) {
                    return Err(err("CREATE_PARENT_MISSING"));
                }
                content.as_bytes().to_vec()
            }
            FileChange::Targeted(super::provider::TargetedChange::ReplaceExact {
                exact,
                replacement,
                ..
            }) => {
                let current = fs::read(&target).map_err(|_| err("EDIT_TARGET_MISSING"))?;
                let current =
                    String::from_utf8(current).map_err(|_| err("WORKSPACE_UTF8_REJECTED"))?;
                let count = current.match_indices(exact).count();
                if count == 0 {
                    return Err(err("EDIT_ANCHOR_MISSING"));
                }
                if count != 1 {
                    return Err(err("EDIT_ANCHOR_AMBIGUOUS"));
                }
                current.replacen(exact, replacement, 1).into_bytes()
            }
        };
        if content.len() > 512 * 1024 {
            return Err(err("EDIT_OUTPUT_LIMIT"));
        }
        prepared.push((target, path.to_owned(), content));
    }
    Ok(prepared)
}

#[cfg(test)]
fn terminate(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill.exe")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
pub(crate) fn run_test(
    root: &Path,
    spec: &TestSpec,
    cancel: &Arc<AtomicBool>,
    deadline: Instant,
) -> R<TestResult> {
    run_test_observed(root, spec, cancel, deadline, None)
}

#[cfg(test)]
pub(crate) fn run_test_observed(
    root: &Path,
    _spec: &TestSpec,
    cancel: &Arc<AtomicBool>,
    deadline: Instant,
    started: Option<std::sync::mpsc::SyncSender<()>>,
) -> R<TestResult> {
    let temp = root.join(".dakzo-test-temp");
    fs::create_dir_all(&temp).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
    let mut command = Command::new("node");
    command
        .arg("--test")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    for key in ["PATH", "Path", "PATHEXT", "SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .env("NO_COLOR", "1")
        .env("CI", "1")
        .env("TEMP", &temp)
        .env("TMP", &temp);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .spawn()
        .map_err(|_| err("TEST_RUNNER_UNAVAILABLE"))?;
    if let Some(started) = started {
        let _ = started.send(());
    }
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| err("TEST_RUNNER_UNAVAILABLE"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| err("TEST_RUNNER_UNAVAILABLE"))?;
    let reader = |mut input: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut out = Vec::new();
            let _ = input.by_ref().take(64 * 1024).read_to_end(&mut out);
            out
        })
    };
    let out_thread = reader(Box::new(stdout));
    let err_thread = reader(Box::new(stderr));
    let (status, cancelled, timed_out) = loop {
        if cancel.load(Ordering::Acquire) {
            terminate(&mut child);
            break (None, true, false);
        }
        if Instant::now() >= deadline {
            terminate(&mut child);
            break (None, false, true);
        }
        match child.try_wait() {
            Ok(Some(status)) => break (Some(status), false, false),
            Ok(None) => thread::sleep(Duration::from_millis(30)),
            Err(_) => {
                terminate(&mut child);
                return Err(err("TEST_RUNNER_FAILED"));
            }
        }
    };
    let mut bytes = out_thread.join().unwrap_or_default();
    bytes.extend_from_slice(b"\n");
    bytes.extend(err_thread.join().unwrap_or_default());
    let output = String::from_utf8_lossy(&bytes)
        .chars()
        .filter(|c| *c != '\0')
        .take(64 * 1024)
        .collect();
    Ok(TestResult {
        passed: status.is_some_and(|s| s.success()) && !cancelled && !timed_out,
        cancelled,
        timed_out,
        output,
        evidence: TestEvidence {
            tests: 1,
            passed: u32::from(status.is_some_and(|s| s.success())),
            failed: u32::from(status.is_some_and(|s| !s.success())),
            skipped: 0,
            todo: 0,
            cancelled: u32::from(cancelled),
            exit_code: status.and_then(|s| s.code()).unwrap_or(1) as u32,
        },
        isolation: IsolationEvidence {
            mechanism: "test-only ordinary process".into(),
            wsl_distribution: String::new(),
            linux_user: String::new(),
            podman_version: String::new(),
            rootless: false,
            image_reference: String::new(),
            image_id: String::new(),
            image_digest: String::new(),
            node_version: String::new(),
            project_staged_in_linux: false,
            project_read_only: false,
            tests_read_only: false,
            writable_tmpfs: false,
            network_disabled: false,
            capabilities_dropped: false,
            no_new_privileges: false,
            environment_sanitized: false,
            memory_limit_bytes: 0,
            cpu_limit_nanos: 0,
            pids_limit: 0,
            container_cleanup_verified: true,
            linux_stage_cleanup_verified: true,
        },
    })
}

#[cfg(test)]
mod targeted_edit_tests {
    use super::*;
    use crate::development::provider::{FileChange, TargetedChange};
    use uuid::Uuid;

    fn temp() -> PathBuf {
        let path = std::env::temp_dir().join(format!("dakzo-targeted-edit-{}", Uuid::new_v4()));
        fs::create_dir_all(path.join("src")).unwrap();
        path
    }

    #[test]
    fn exact_replacement_requires_one_anchor_and_creation_requires_an_absent_authorized_source_path(
    ) {
        let root = temp();
        fs::write(
            root.join("src/large.ts"),
            "const a = oldValue;\nconst b = oldValue;\n",
        )
        .unwrap();
        let ambiguous = FileChange::Targeted(TargetedChange::ReplaceExact {
            path: "src/large.ts".into(),
            exact: "oldValue".into(),
            replacement: "newValue".into(),
        });
        assert_eq!(
            apply_changes(&root, &[ambiguous]).unwrap_err().code(),
            "EDIT_ANCHOR_AMBIGUOUS"
        );
        let missing = FileChange::Targeted(TargetedChange::ReplaceExact {
            path: "src/large.ts".into(),
            exact: "not present".into(),
            replacement: "newValue".into(),
        });
        assert_eq!(
            apply_changes(&root, &[missing]).unwrap_err().code(),
            "EDIT_ANCHOR_MISSING"
        );
        let exact = FileChange::Targeted(TargetedChange::ReplaceExact {
            path: "src/large.ts".into(),
            exact: "const a = oldValue;".into(),
            replacement: "const a = newValue;".into(),
        });
        apply_changes(&root, &[exact]).unwrap();
        assert!(fs::read_to_string(root.join("src/large.ts"))
            .unwrap()
            .starts_with("const a = newValue;"));
        let create = FileChange::Targeted(TargetedChange::CreateFile {
            path: "src/new.ts".into(),
            content: "export const created = true;\n".into(),
        });
        apply_changes(&root, &[create.clone()]).unwrap();
        assert!(root.join("src/new.ts").is_file());
        assert_eq!(
            apply_changes(&root, &[create]).unwrap_err().code(),
            "CREATE_TARGET_EXISTS"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dependency_manifests_build_scripts_and_test_configuration_are_protected_even_if_not_in_test_manifest(
    ) {
        let root = temp();
        for path in [
            "package.json",
            "Cargo.toml",
            "build.rs",
            "vite.config.ts",
            "src/app.test.ts",
        ] {
            let target = root.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).unwrap()
            }
            fs::write(target, "old\n").unwrap();
            let change = FileChange::legacy(path, "new\n");
            assert_eq!(
                apply_changes(&root, &[change]).unwrap_err().code(),
                "PROTECTED_PROJECT_FILE"
            );
        }
        let _ = fs::remove_dir_all(root);
    }
}
