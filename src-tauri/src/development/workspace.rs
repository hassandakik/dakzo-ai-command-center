use super::intelligence;
use super::isolation::IsolationEvidence;
use super::profile::{self, VerificationProfile};
use super::provider::FileChange;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::io::Read;
use std::{
    collections::{BTreeSet, HashSet},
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

pub(crate) fn build_input_paths(profile: VerificationProfile) -> &'static [&'static str] {
    match profile {
        VerificationProfile::Node => &["package.json"],
        VerificationProfile::TypeScript | VerificationProfile::ReactVite => {
            &["package.json", "package-lock.json"]
        }
        VerificationProfile::Cargo => &["Cargo.toml", "Cargo.lock"],
        VerificationProfile::Tauri => &[
            "package.json",
            "package-lock.json",
            "src-tauri/Cargo.toml",
            "src-tauri/Cargo.lock",
        ],
        // One of these, whichever the project has: see `python_input`.
        VerificationProfile::Python | VerificationProfile::Unsupported => &[],
    }
}
/// Files that say that a folder is a Python project. Nothing is installed from
/// them; one of them proves that the copy in the sandbox is the project.
pub(crate) const PYTHON_INPUTS: [&str; 6] = ["pyproject.toml", "requirements.txt", "setup.py", "setup.cfg", "Pipfile", "manage.py"];
fn python_input(root: &Path) -> Option<&'static str> {
    PYTHON_INPUTS.into_iter().find(|name| fs::read(root.join(name)).is_ok_and(|bytes| valid_build_input(name, &bytes)))
}

fn build_input_error(
    code: &'static str,
    stage: &str,
    root: &Path,
    path: &str,
    reason: &str,
) -> WorkspaceError {
    WorkspaceError::with_diagnostic(
        code,
        format!(
            "build-input stage={stage} cwd={} path={path} reason={reason}",
            root.display()
        ),
    )
}

fn valid_json_object(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .is_some_and(|value| value.is_object())
}

fn valid_package_lock(bytes: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return false;
    };
    let version = value
        .get("lockfileVersion")
        .and_then(|version| version.as_u64());
    value.is_object()
        && version.is_some_and(|version| version > 0)
        && if version.is_some_and(|version| version >= 2) {
            value
                .get("packages")
                .and_then(|packages| packages.as_object())
                .and_then(|packages| packages.get(""))
                .is_some_and(|root| root.is_object())
        } else {
            value
                .get("dependencies")
                .is_some_and(|dependencies| dependencies.is_object())
        }
}

fn valid_cargo_manifest(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}');
    cargo_toml::Manifest::from_str(text)
        .ok()
        .is_some_and(|manifest| manifest.package.is_some() || manifest.workspace.is_some())
}

fn valid_npm_pair(root: &Path) -> bool {
    let Ok(package_bytes) = fs::read(root.join("package.json")) else {
        return false;
    };
    let Ok(lock_bytes) = fs::read(root.join("package-lock.json")) else {
        return false;
    };
    let Ok(package) = serde_json::from_slice::<serde_json::Value>(&package_bytes) else {
        return false;
    };
    let Ok(lock) = serde_json::from_slice::<serde_json::Value>(&lock_bytes) else {
        return false;
    };
    let Some(lock_root) = lock
        .get("packages")
        .and_then(|packages| packages.get(""))
        .and_then(|value| value.as_object())
    else {
        return lock
            .get("lockfileVersion")
            .and_then(|version| version.as_u64())
            == Some(1);
    };
    for field in ["name", "version"] {
        if package.get(field) != lock.get(field) {
            return false;
        }
    }
    for field in [
        "name",
        "version",
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
        "peerDependenciesMeta",
        "bundleDependencies",
        "bundledDependencies",
    ] {
        let package_value = package.get(field);
        let lock_value = lock_root.get(field);
        let empty_objects = package_value
            .is_none_or(|value| value.as_object().is_some_and(serde_json::Map::is_empty))
            && lock_value
                .is_none_or(|value| value.as_object().is_some_and(serde_json::Map::is_empty));
        if !empty_objects && package_value != lock_value {
            return false;
        }
    }
    true
}

fn valid_cargo_lock(text: &str) -> bool {
    let mut version = None;
    let mut package = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if version.is_none() && !package {
            if let Some(value) = line.strip_prefix("version = ") {
                version = value.parse::<u8>().ok();
            }
        }
        package |= line == "[[package]]";
    }
    version.is_some_and(|value| (1..=4).contains(&value)) && package
}

fn valid_build_input(path: &str, bytes: &[u8]) -> bool {
    match path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase()
        .as_str()
    {
        "package.json" => valid_json_object(bytes),
        "package-lock.json" => valid_package_lock(bytes),
        "cargo.toml" => std::str::from_utf8(bytes).is_ok_and(valid_cargo_manifest),
        "cargo.lock" => std::str::from_utf8(bytes).is_ok_and(valid_cargo_lock),
        name if PYTHON_INPUTS.iter().any(|known| known.eq_ignore_ascii_case(name)) => {
            std::str::from_utf8(bytes).is_ok_and(|text| !text.trim_start_matches('\u{feff}').trim().is_empty())
        }
        _ => false,
    }
}

pub(crate) fn validated_build_inputs(
    root: &Path,
    profile: VerificationProfile,
    stage: &str,
) -> R<Vec<TestFile>> {
    let mut inputs = Vec::new();
    let mut paths = build_input_paths(profile).to_vec();
    if profile == VerificationProfile::Python {
        paths.push(python_input(root).unwrap_or(PYTHON_INPUTS[1]));
    }
    for relative_path in &paths {
        let relative = relative(relative_path)?;
        let path = root.join(&relative);
        let meta = fs::symlink_metadata(&path).map_err(|_| {
            build_input_error("BUILD_INPUT_MISSING", stage, root, relative_path, "missing")
        })?;
        if !meta.is_file() || super::path_security::is_redirect(&meta) {
            return Err(build_input_error(
                "BUILD_INPUT_INVALID",
                stage,
                root,
                relative_path,
                "not-regular-file",
            ));
        }
        if meta.len() == 0 || meta.len() > 16 * 1024 * 1024 {
            return Err(build_input_error(
                "BUILD_INPUT_INVALID",
                stage,
                root,
                relative_path,
                "size",
            ));
        }
        let bytes = fs::read(&path).map_err(|_| {
            build_input_error(
                "BUILD_INPUT_INVALID",
                stage,
                root,
                relative_path,
                "unreadable",
            )
        })?;
        if bytes.len() as u64 != meta.len() || !valid_build_input(relative_path, &bytes) {
            return Err(build_input_error(
                "BUILD_INPUT_INVALID",
                stage,
                root,
                relative_path,
                "structure",
            ));
        }
        inputs.push(TestFile {
            path: (*relative_path).into(),
            bytes: bytes.len() as u64,
            sha256: sha(&bytes),
        });
    }
    if matches!(
        profile,
        VerificationProfile::TypeScript
            | VerificationProfile::ReactVite
            | VerificationProfile::Tauri
    ) && !valid_npm_pair(root)
    {
        return Err(build_input_error(
            "BUILD_INPUT_INVALID",
            stage,
            root,
            "package-lock.json",
            "package-lock-consistency",
        ));
    }
    Ok(inputs)
}

pub(crate) fn verify_build_inputs(
    root: &Path,
    profile: VerificationProfile,
    expected: &[TestFile],
    stage: &str,
) -> R<()> {
    let actual = validated_build_inputs(root, profile, stage)?;
    if actual.len() != expected.len() {
        return Err(build_input_error(
            "BUILD_INPUT_CHANGED",
            stage,
            root,
            "(set)",
            "path-set",
        ));
    }
    for actual in actual {
        let Some(expected) = expected
            .iter()
            .find(|expected| expected.path == actual.path)
        else {
            return Err(build_input_error(
                "BUILD_INPUT_CHANGED",
                stage,
                root,
                &actual.path,
                "path-set",
            ));
        };
        if actual.bytes != expected.bytes {
            return Err(build_input_error(
                "BUILD_INPUT_CHANGED",
                stage,
                root,
                &actual.path,
                "bytes",
            ));
        }
        if actual.sha256 != expected.sha256 {
            return Err(build_input_error(
                "BUILD_INPUT_CHANGED",
                stage,
                root,
                &actual.path,
                "sha256",
            ));
        }
    }
    Ok(())
}

fn required_build_assets(root: &Path, profile: VerificationProfile) -> R<Vec<TestFile>> {
    if profile != VerificationProfile::Tauri {
        return Ok(Vec::new());
    }
    let config_root = root.join("src-tauri");
    let config_path = config_root.join("tauri.conf.json");
    let config_bytes = fs::read(&config_path).map_err(|_| err("BUILD_ASSET_INVALID"))?;
    let config: serde_json::Value =
        serde_json::from_slice(&config_bytes).map_err(|_| err("BUILD_ASSET_INVALID"))?;
    let Some(icons) = config.pointer("/bundle/icon") else {
        return Ok(Vec::new());
    };
    let icons = icons.as_array().ok_or_else(|| err("BUILD_ASSET_INVALID"))?;
    let mut assets = Vec::new();
    let mut seen = BTreeSet::new();
    for icon in icons {
        let icon = icon.as_str().ok_or_else(|| err("BUILD_ASSET_INVALID"))?;
        let project_path = format!("src-tauri/{icon}");
        let relative = relative(&project_path).map_err(|_| err("BUILD_ASSET_INVALID"))?;
        if !seen.insert(project_path.to_ascii_lowercase()) {
            continue;
        }
        let path = root.join(&relative);
        let meta = fs::symlink_metadata(&path).map_err(|_| err("BUILD_ASSET_MISSING"))?;
        if !meta.is_file()
            || super::path_security::is_redirect(&meta)
            || meta.len() == 0
            || meta.len() > 2 * 1024 * 1024
        {
            return Err(err("BUILD_ASSET_INVALID"));
        }
        let bytes = fs::read(path).map_err(|_| err("BUILD_ASSET_INVALID"))?;
        if bytes.len() as u64 != meta.len() {
            return Err(err("BUILD_ASSET_CHANGED"));
        }
        assets.push(TestFile {
            path: project_path,
            bytes: bytes.len() as u64,
            sha256: sha(&bytes),
        });
    }
    Ok(assets)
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
        if super::path_security::is_redirect(&meta) {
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
        if super::path_security::is_redirect(&meta) {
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
    inspect(path, None)
}
/// For the commands of a technology adapter. A Python command needs the image
/// with Python, whatever else the project contains.
pub(crate) fn inspect_for(path: &Path, commands: &[Vec<String>]) -> R<Inspection> {
    let python = |command: &Vec<String>| matches!(command.first().map(String::as_str), Some("python" | "python3"));
    inspect(path, commands.iter().any(python).then_some(VerificationProfile::Python))
}
fn inspect(path: &Path, wanted: Option<VerificationProfile>) -> R<Inspection> {
    super::path_security::reject_redirects(path).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    let meta = fs::symlink_metadata(path).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    if !meta.is_dir() || super::path_security::is_redirect(&meta) {
        return Err(err("PROJECT_UNAVAILABLE"));
    }
    let canonical = fs::canonicalize(path).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    let index = intelligence::scan(&canonical).map_err(|e| err(e.code()))?;
    let mut files = Vec::new();
    let mut tests = Vec::new();
    let descriptor = wanted.map_or_else(|| profile::profile_for_kind(index.kind), profile::descriptor);
    if descriptor.profile == VerificationProfile::Unsupported {
        return Err(err(descriptor
            .unavailable_code
            .unwrap_or("NO_AUTHORIZED_ISOLATION")));
    }
    validated_build_inputs(&canonical, descriptor.profile, "source-inspection")?;
    required_build_assets(&canonical, descriptor.profile)?;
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
        let python = descriptor.profile == VerificationProfile::Python
            && basename.ends_with(".py")
            && (basename.starts_with("test") || basename.ends_with("_test.py"));
        if python || rust_integration || descriptor.profile != VerificationProfile::Python && test_name(basename) {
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
        VerificationProfile::Python => python_input(&canonical).unwrap_or(PYTHON_INPUTS[1]),
        _ => "package.json",
    };
    // The file of a Python project was read above; a list of packages is no source.
    if descriptor.profile != VerificationProfile::Python && !files.iter().any(|file| file.path == source_probe) {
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
        VerificationProfile::Python => {
            format!("Python offline test - {} immutable test file(s)", tests.len())
        }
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
        if !meta.is_file() || super::path_security::is_redirect(&meta) || meta.len() != file.bytes {
            return Ok(false);
        }
        let bytes = fs::read(path).map_err(|_| err("TEST_MANIFEST_CHANGED"))?;
        if sha(&bytes) != file.sha256 {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn ignored_dir(name: &str) -> bool {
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
    copy(source, dest, None)
}
/// The copy for the commands of an adapter, inspected with `inspect_for`.
pub(crate) fn copy_for(source: &Path, dest: &Path, test: &TestSpec) -> R<CopySummary> {
    copy(source, dest, Some(test.profile))
}
fn copy(source: &Path, dest: &Path, wanted: Option<VerificationProfile>) -> R<CopySummary> {
    super::path_security::reject_redirects(source).map_err(|_| err("PROJECT_UNAVAILABLE"))?;
    super::path_security::reject_redirects(dest).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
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
    let selected_profile = wanted.unwrap_or_else(|| profile::profile_for_kind(index.kind).profile);
    let build_inputs = validated_build_inputs(source, selected_profile, "controller-source-copy")?;
    let build_assets = required_build_assets(source, selected_profile)?;
    if index
        .directories
        .iter()
        .any(|path| Path::new(path).components().count() > 32)
    {
        return Err(err("PROJECT_COPY_LIMIT"));
    }
    fs::create_dir_all(dest).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
    let mut summary = CopySummary { files: 0, bytes: 0 };
    let mut copy_files = index
        .files
        .iter()
        .map(|file| TestFile {
            path: file.path.clone(),
            bytes: file.bytes,
            sha256: String::new(),
        })
        .collect::<Vec<_>>();
    let mut included = copy_files
        .iter()
        .map(|file| file.path.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    for input in &build_inputs {
        if included.insert(input.path.to_ascii_lowercase()) {
            copy_files.push(input.clone());
        }
    }
    for asset in &build_assets {
        if included.insert(asset.path.to_ascii_lowercase()) {
            copy_files.push(asset.clone());
        }
    }
    copy_files.sort_by(|left, right| left.path.cmp(&right.path));
    for file in &copy_files {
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
        super::path_security::reject_redirects(&input).map_err(|_| err("PROJECT_CHANGED_DURING_COPY"))?;
        let meta = fs::symlink_metadata(&input).map_err(|_| err("PROJECT_READ_FAILED"))?;
        if !meta.is_file() || super::path_security::is_redirect(&meta) || meta.len() != file.bytes {
            return Err(err("PROJECT_CHANGED_DURING_COPY"));
        }
        let bytes = fs::read(&input).map_err(|_| err("PROJECT_READ_FAILED"))?;
        if (file.sha256.is_empty() && bytes.contains(&0))
            || (!file.sha256.is_empty() && sha(&bytes) != file.sha256)
        {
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
    verify_build_inputs(
        dest,
        selected_profile,
        &build_inputs,
        "controller-workspace",
    )?;
    Ok(summary)
}

fn relative(path: &str) -> R<PathBuf> {
    // Reject aliases before Path::components normalizes interior dots or repeated
    // separators. Protection and duplicate checks must see exactly the path used.
    if path.is_empty()
        || path.len() > 240
        || path.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        || path.split('/').any(|part| part.is_empty() || part == "." || part == "..")
    {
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
                    || ["COM¹", "COM²", "COM³", "LPT¹", "LPT²", "LPT³"].contains(&upper.as_str())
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
mod security_regressions {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("dakzo-path-security-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(root.join("src")).unwrap();
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_python_command_is_inspected_as_python_and_nothing_else_is() {
        let root = std::env::temp_dir().join(format!("dakzo-python-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("tests")).unwrap();
        fs::write(root.join("tests/test_app.py"), "import unittest\n").unwrap();
        let of = |line: &str| inspect_for(&root, &[line.split(' ').map(str::to_owned).collect()]).map(|i| i.test);
        assert_eq!(of("python -m pytest").unwrap_err().code(), "BUILD_INPUT_MISSING");
        fs::write(root.join("requirements.txt"), "# none\n").unwrap();
        let test = of("python -m pytest").unwrap();
        assert_eq!((test.profile, test.source_probe.as_str(), test.files.len()), (VerificationProfile::Python, "requirements.txt", 1));
        assert_eq!(validated_build_inputs(&root, test.profile, "x").unwrap()[0].path, "requirements.txt");
        assert!(of("npm test").is_err() && inspect_project(&root).is_err(), "the engine itself takes no Python project");
        let copy = root.with_extension("copy");
        copy_for(&root, &copy, &test).unwrap();
        assert!(copy.join("requirements.txt").is_file() && copy.join("tests/test_app.py").is_file());
        fs::remove_dir_all(&copy).unwrap();
        // Beside a package.json the program of the command decides.
        fs::write(root.join("package.json"), "{\"name\":\"a\"}").unwrap();
        fs::write(root.join("a.test.js"), "// one\n").unwrap();
        assert_eq!((of("python3 -m unittest").unwrap().profile, of("npm test").unwrap().profile), (VerificationProfile::Python, VerificationProfile::Node));
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn aliased_model_paths_cannot_bypass_exact_protection() {
        let fixture = Fixture::new();
        let target = fixture.0.join("src/acceptance.js");
        fs::write(&target, "protected").unwrap();
        let protected = HashSet::from(["src/acceptance.js".to_owned()]);
        for path in ["src/./acceptance.js", "src//acceptance.js", "src/acceptance.js/"] {
            assert!(apply_changes_protected(&fixture.0,
                &[FileChange::legacy(path, "modified")], &protected).is_err(), "{path}");
            assert_eq!(fs::read_to_string(&target).unwrap(), "protected");
        }
    }

    #[test]
    fn model_paths_reject_windows_device_aliases_and_control_characters() {
        for path in ["COM¹.js", "LPT².txt", "COM³.rs", "src/bad\nname.js", "src/bad?name.js", "src/bad|name.js"] {
            assert!(relative(path).is_err(), "{path:?}");
        }
    }

    #[test]
    fn generated_edits_cannot_replace_repository_security_instructions() {
        for path in ["AGENTS.md", "src/AGENTS.md", "CLAUDE.md", ".codex/config.toml", "src-tauri/capabilities/default.json", ".git/config.json"] {
            assert!(validate_change_paths_protected(&[FileChange::create(path, "override")], &HashSet::new()).is_err(), "{path}");
        }
    }

    #[test]
    fn replacing_a_hardlinked_file_preserves_the_other_link() {
        let fixture = Fixture::new();
        let original = fixture.0.join("original.js");
        let target = fixture.0.join("src/app.js");
        fs::write(&original, "original").unwrap();
        fs::hard_link(&original, &target).unwrap();
        apply_changes(&fixture.0, &[FileChange::legacy("src/app.js", "candidate")]).unwrap();
        assert_eq!(fs::read_to_string(original).unwrap(), "original");
        assert_eq!(fs::read_to_string(target).unwrap(), "candidate");
    }

    #[cfg(windows)]
    #[test]
    fn junction_workspace_root_cannot_redirect_generated_writes() {
        use std::os::windows::process::CommandExt;
        let fixture = Fixture::new();
        let outside = fixture.0.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("app.js"), "original").unwrap();
        let link = fixture.0.join("redirected");
        let output = std::process::Command::new("C:\\Windows\\System32\\cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link).arg(&outside).creation_flags(0x08000000).output().unwrap();
        assert!(output.status.success(), "could not create disposable junction fixture");
        let result = apply_changes(&link, &[FileChange::legacy("app.js", "escaped")]);
        // Remove only the junction before fixture cleanup or an assertion panic.
        fs::remove_dir(&link).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(outside.join("app.js")).unwrap(), "original");
    }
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
    for (target, path, content, original) in prepared {
        super::path_security::reject_redirects(&target).map_err(|_| err("UNSAFE_MODEL_PATH"))?;
        if original.as_deref() == Some(content.as_slice()) {
            continue;
        }
        let parent = target.parent().ok_or_else(|| err("UNSAFE_MODEL_PATH"))?;
        let temporary = parent.join(format!(".dakzo-edit-{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut file = fs::OpenOptions::new().write(true).create_new(true)
                .open(&temporary).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
            file.write_all(&content).and_then(|_| file.sync_all())
                .map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
            drop(file);
            super::path_security::reject_redirects(&target).map_err(|_| err("UNSAFE_MODEL_PATH"))?;
            let current = match fs::read(&target) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(_) => return Err(err("WORKSPACE_READ_FAILED")),
            };
            if current != original {
                return Err(err("WORKSPACE_CHANGED_DURING_EDIT"));
            }
            if original.is_some() {
                // Replace the directory entry, never truncate a possibly hardlinked
                // inode. Each replacement is atomic; the whole batch is not.
                fs::rename(&temporary, &target).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
            } else {
                // Atomic no-clobber publication: a concurrently created target
                // must not be overwritten, including a dangling link.
                fs::hard_link(&temporary, &target).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
            }
            Ok(())
        })();
        if temporary.exists() {
            fs::remove_file(&temporary).map_err(|_| err("WORKSPACE_WRITE_FAILED"))?;
        }
        result?;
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
pub(crate) fn validate_change_paths_protected(
    changes: &[FileChange],
    protected: &HashSet<String>,
) -> R<()> {
    if changes.is_empty() || changes.len() > 5 {
        return Err(err("CHANGE_LIMIT"));
    }
    let mut seen = HashSet::new();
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
                .and_then(|value| value.to_str())
                .ok_or_else(|| err("UNSAFE_MODEL_PATH"))?,
            &relative,
        ) {
            return Err(err("UNSAFE_MODEL_PATH"));
        }
        if !seen.insert(path.to_ascii_lowercase()) {
            return Err(err("DUPLICATE_MODEL_PATH"));
        }
    }
    Ok(())
}
fn protected_project_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    lower
        .split('/')
        .any(|part| matches!(part, "test" | "tests" | "__tests__" | ".github" | ".git" | ".agents" | ".codex" | ".claude"))
        || lower.starts_with("src-tauri/capabilities/")
        || lower.starts_with("src-tauri/permissions/")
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
            "agents.md",
            "claude.md",
            "security.md",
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
) -> R<Vec<(PathBuf, String, Vec<u8>, Option<Vec<u8>>)>> {
    validate_change_paths_protected(changes, protected)?;
    super::path_security::reject_redirects(root).map_err(|_| err("UNSAFE_MODEL_PATH"))?;
    if !root.is_dir() {
        return Err(err("UNSAFE_MODEL_PATH"));
    }
    let mut prepared = Vec::new();
    for change in changes {
        let path = change.path();
        let relative = relative(path)?;
        let target = root.join(&relative);
        super::path_security::reject_redirects(&target).map_err(|_| err("UNSAFE_MODEL_PATH"))?;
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
        let original = if target.exists() {
            let meta = fs::metadata(&target).map_err(|_| err("WORKSPACE_READ_FAILED"))?;
            if !meta.is_file() || meta.len() > 512 * 1024 {
                return Err(err("EDIT_OUTPUT_LIMIT"));
            }
            Some(fs::read(&target).map_err(|_| err("WORKSPACE_READ_FAILED"))?)
        } else {
            None
        };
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
            FileChange::Targeted(super::provider::TargetedChange::AppendText {
                content, ..
            }) => {
                if !target.is_file() {
                    return Err(err("EDIT_TARGET_MISSING"));
                }
                if content.is_empty() {
                    return Err(err("NO_OP_REPLACEMENT"));
                }
                let mut current = original.clone().ok_or_else(|| err("EDIT_TARGET_MISSING"))?;
                current.extend_from_slice(content.as_bytes());
                current
            }
            FileChange::Targeted(super::provider::TargetedChange::ReplaceExact {
                exact,
                replacement,
                ..
            }) => {
                let current = original.clone().ok_or_else(|| err("EDIT_TARGET_MISSING"))?;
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
        prepared.push((target, path.to_owned(), content, original));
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
    fn cargo_manifest_validation_uses_toml_syntax_and_accepts_multiline_strings() {
        assert!(valid_cargo_manifest(
            r#"[package]
name = "valid-manifest"
version = "0.1.0"
description = """
valid multiline TOML
"""
"#
        ));
        assert!(!valid_cargo_manifest(
            "[package]\nname = bare\nversion = \"0.1.0\"\n"
        ));
        assert!(valid_cargo_manifest(
            "[workspace]\nmembers = [\"crates/core\"]\n"
        ));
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
    fn append_text_adds_only_bounded_content_to_an_existing_source_file() {
        let root = temp();
        fs::write(root.join("src/large.ts"), "export const existing = true;\n").unwrap();
        let append = FileChange::Targeted(TargetedChange::AppendText {
            path: "src/large.ts".into(),
            content: "\nexport const added = true;\n".into(),
        });
        apply_changes(&root, &[append]).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("src/large.ts")).unwrap(),
            "export const existing = true;\n\nexport const added = true;\n"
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
