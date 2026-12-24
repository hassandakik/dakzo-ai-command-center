use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

use super::workspace::{TestEvidence, TestFile, TestResult, WorkspaceError};
use super::{
    profile,
    workspace::{self, TestSpec},
};

const WSL_DISTRIBUTION: &str = "Ubuntu-24.04";
const WSL_USER: &str = "dakzo";
const PODMAN_VERSION: &str = "podman version 4.9.3";
const IMAGE_REFERENCE: &str = "docker.io/library/node:24-bookworm-slim";
const NODE_VERSION: &str = "v24.23.0";
const LINUX_ROOT: &str = "/home/dakzo/.local/share/dakzo/executions";
const MEMORY_LIMIT: u64 = 256 * 1024 * 1024;
const CPU_LIMIT_NANOS: u64 = 1_000_000_000;
const PIDS_LIMIT: u64 = 64;
const TMPFS_LIMIT: u64 = 64 * 1024 * 1024;
const MAX_OUTPUT: usize = 8 * 1024 * 1024;
const MAX_STAGE_FILES: usize = 10_000;
const MAX_STAGE_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_STAGE_BYTES: u64 = 512 * 1024 * 1024;
const WSL_COMMAND_TIMEOUT: Duration = Duration::from_secs(20);
const NODE_TEST_OPTIONS: &str = "--preserve-symlinks --preserve-symlinks-main";

const REPORTER: &str = r#"export default async function* report(source) {
  for await (const event of source) {
    const globalSummary = event.type === 'test:summary' && typeof event.data?.file !== 'string';
    if (event.type === 'test:pass' || event.type === 'test:fail' || globalSummary) {
      yield `${JSON.stringify(event)}\n`;
    }
  }
}
"#;

const RUNTIME_PREFLIGHT: &str = r#"import fs from 'node:fs';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
const buildRoot = process.env.DAKZO_BUILD_ROOT === '/dakzo-build/dakzo' ? '/dakzo-build/dakzo' : '/tmp/dakzo/build';
function projectDenied() {
  try {
    const probe = process.env.DAKZO_SOURCE_PROBE;
    if (!probe || probe.includes('..') || probe.startsWith('/')) return { outcome: 'error', error: 'PROBE' };
    const fd = fs.openSync(`/workspace/${probe}`, 'r+');
    fs.closeSync(fd);
    return { outcome: 'allowed', error: null };
  } catch (error) {
    const code = typeof error?.code === 'string' ? error.code : 'OTHER';
    return { outcome: ['EACCES','EPERM','EROFS'].includes(code) ? 'denied' : 'error', error: code };
  }
}
function tempWritable() {
  try {
    fs.mkdirSync('/tmp/dakzo', { recursive: true, mode: 0o700 });
    fs.writeFileSync('/tmp/dakzo/probe', 'isolated', { flag: 'wx', mode: 0o600 });
    fs.mkdirSync(buildRoot, { recursive: true, mode: 0o700 });
    fs.writeFileSync(`${buildRoot}/probe`, 'isolated', { flag: 'wx', mode: 0o600 });
    return { outcome: 'created', error: null };
  } catch (error) {
    return { outcome: 'error', error: typeof error?.code === 'string' ? error.code : 'OTHER' };
  }
}
function status(name) {
  const line = fs.readFileSync('/proc/self/status', 'utf8').split('\n').find(line => line.startsWith(`${name}:`));
  return line?.slice(line.indexOf(':') + 1).trim() ?? null;
}
function limit(name) {
  try { return fs.readFileSync(`/sys/fs/cgroup/${name}`, 'utf8').trim(); }
  catch { return null; }
}
const cpu = limit('cpu.max')?.split(/\s+/) ?? [];
const record = {
  schema: 2,
  node: process.version,
  uid: process.getuid?.() ?? -1,
  project: projectDenied(),
  temp: tempWritable(),
  capabilities: {
    inheritable: status('CapInh'), permitted: status('CapPrm'), effective: status('CapEff'),
    bounding: status('CapBnd'), ambient: status('CapAmb')
  },
  noNewPrivs: status('NoNewPrivs'),
  limits: { memory: limit('memory.max'), cpuQuota: cpu[0] ?? null, cpuPeriod: cpu[1] ?? null, pids: limit('pids.max') }
};
fs.writeSync(1, `${JSON.stringify(record)}\n`);
const zeroCaps = Object.values(record.capabilities).every(value => value === '0000000000000000');
const expectedMemory = process.env.DAKZO_MEMORY_LIMIT;
const expectedPids = process.env.DAKZO_PIDS_LIMIT;
const verified = record.node === 'v24.23.0' && record.uid === 1000 && record.project.outcome === 'denied' &&
  record.temp.outcome === 'created' && zeroCaps && record.noNewPrivs === '1' &&
  record.limits.cpuQuota === '200000' && record.limits.cpuPeriod === '100000' && record.limits.memory === expectedMemory && record.limits.pids === expectedPids;
if (!verified) process.exit(24);
function buildInputFailure(stage, cwd, path, reason) {
  fs.writeSync(2, `DAKZO_BUILD_INPUT_ERROR ${JSON.stringify({ stage, cwd, path, reason })}\n`);
  process.exit(27);
}
function buildInputs() {
  let inputs;
  try { inputs = JSON.parse(process.env.DAKZO_BUILD_INPUTS ?? '[]'); }
  catch { buildInputFailure('container-configuration', process.cwd(), '(set)', 'structure'); }
  if (!Array.isArray(inputs) || inputs.length === 0) buildInputFailure('container-configuration', process.cwd(), '(set)', 'structure');
  const seen = new Set();
  for (const input of inputs) {
    const safePath = typeof input?.path === 'string' && input.path.length > 0 && !input.path.includes('\\') &&
      input.path.split('/').every(part => part.length > 0 && part !== '.' && part !== '..');
    const safeHash = typeof input?.sha256 === 'string' && /^[0-9a-f]{64}$/.test(input.sha256);
    const safeBytes = Number.isSafeInteger(input?.bytes) && input.bytes > 0 && input.bytes <= 16 * 1024 * 1024;
    if (!safePath || !safeHash || !safeBytes || seen.has(input.path)) buildInputFailure('container-configuration', process.cwd(), input?.path ?? '(set)', 'structure');
    seen.add(input.path);
  }
  return inputs;
}
function validBuildInput(path, bytes) {
  const name = path.split('/').at(-1)?.toLowerCase();
  if (name === 'package.json' || name === 'package-lock.json') {
    try {
      const value = JSON.parse(bytes.toString('utf8'));
      if (!value || Array.isArray(value) || typeof value !== 'object') return false;
      if (name === 'package-lock.json') return Number.isInteger(value.lockfileVersion) && value.lockfileVersion > 0 &&
        ((!Array.isArray(value.packages) && typeof value.packages === 'object' && value.packages !== null) ||
         (!Array.isArray(value.dependencies) && typeof value.dependencies === 'object' && value.dependencies !== null));
      return true;
    } catch { return false; }
  }
  const decoded = bytes.toString('utf8');
  if (Buffer.from(decoded, 'utf8').compare(bytes) !== 0) return false;
  const text = decoded.replace(/^\uFEFF/, '');
  if (text.trim().length === 0) return false;
  if (['pyproject.toml','requirements.txt','setup.py','setup.cfg','pipfile','manage.py'].includes(name)) return true;
  if (name === 'cargo.toml') return text.split(/\r?\n/).map(line => line.trim()).some(line => line === '[package]' || line === '[workspace]') &&
    text.split(/\r?\n/).map(line => line.trim()).filter(line => line.startsWith('[')).every(line => line.endsWith(']'));
  if (name === 'cargo.lock') {
    const beforePackage = text.split('[[package]]', 1)[0];
    const match = beforePackage.match(/^version\s*=\s*([1-4])\s*$/m);
    return match !== null && text.split(/\r?\n/).some(line => line.trim() === '[[package]]');
  }
  return false;
}
function verifyBuildInputs(root, stage, inputs) {
  for (const input of inputs) {
    const path = `${root}/${input.path}`;
    let stat;
    let bytes;
    try {
      stat = fs.lstatSync(path);
      bytes = fs.readFileSync(path);
    } catch (error) {
      buildInputFailure(stage, root, input.path, error?.code === 'ENOENT' ? 'missing' : 'unreadable');
    }
    if (!stat.isFile() || stat.isSymbolicLink()) buildInputFailure(stage, root, input.path, 'not-regular-file');
    if (!validBuildInput(input.path, bytes)) buildInputFailure(stage, root, input.path, 'structure');
    if (bytes.length !== input.bytes) buildInputFailure(stage, root, input.path, 'bytes');
    if (createHash('sha256').update(bytes).digest('hex') !== input.sha256) buildInputFailure(stage, root, input.path, 'sha256');
  }
}
const requiredBuildInputs = buildInputs();
verifyBuildInputs('/workspace', 'container-readonly-source', requiredBuildInputs);
// The container workdir is deliberately /tmp. Podman creates a missing workdir
// before switching to the configured UID, which made /tmp/dakzo-build root-owned
// in rootless containers. The selected build root is instead created here by
// the verified unprivileged UID on its bounded tmpfs.
fs.mkdirSync(buildRoot, { recursive: true, mode: 0o700 });
const build = `${buildRoot}/workspace`;
fs.cpSync('/workspace', build, { recursive: true, force: false, errorOnExist: true });
verifyBuildInputs(build, 'container-writable-workspace', requiredBuildInputs);
for (const [source, destination] of [['/opt/dakzo/npm-cache','/tmp/dakzo/cache/npm'],['/opt/dakzo/cargo','/tmp/dakzo/cache/cargo']]) {
  if (fs.existsSync(source)) fs.cpSync(source, destination, { recursive: true, force: false, errorOnExist: true });
  else fs.mkdirSync(destination, { recursive: true, mode: 0o700 });
}
if (process.argv.length !== 3) process.exit(26);
let commands;
try { commands = JSON.parse(process.argv[2]); } catch { process.exit(26); }
if (!Array.isArray(commands) || commands.length === 0 || commands.some(command => !Array.isArray(command) || command.length === 0 || command.some(value => typeof value !== 'string' || value.includes('\0')))) process.exit(26);
const childEnvironment = {
  PATH: '/usr/local/cargo/bin:/usr/local/bin:/usr/bin:/bin', HOME: process.env.HOME, TMPDIR: process.env.TMPDIR,
  CI: '1', NO_COLOR: '1', CARGO_HOME: '/tmp/dakzo/cache/cargo',
  CARGO_TARGET_DIR: `${buildRoot}/target`, CARGO_NET_OFFLINE: 'true', RUSTUP_HOME: '/usr/local/rustup',
  npm_config_cache: '/tmp/dakzo/cache/npm', npm_config_offline: 'true',
  PYTHONDONTWRITEBYTECODE: '1', PYTHONUTF8: '1', PYTHONUNBUFFERED: '1', PYTEST_ADDOPTS: '-v -p no:cacheprovider', PIP_NO_INDEX: '1'
};
for (const [index, fixed] of commands.entries()) {
  const command = fixed[0];
  const args = fixed.slice(1);
  if (command === 'node' && args.length === 1 && args[0] === '--test') {
    const tests = JSON.parse(process.env.DAKZO_TEST_FILES ?? '[]');
    args.push('--test-isolation=process', '--test-reporter=/dakzo-tools/verification-reporter.mjs', ...tests);
  }
  fs.writeSync(1, `DAKZO_FIXED_COMMAND ${index + 1}/${commands.length} ${JSON.stringify(fixed)}\n`);
  const child = spawnSync(command, args, { cwd: build, env: childEnvironment, stdio: ['ignore', 'inherit', 'inherit'] });
  if (child.error || child.signal || child.status === null) process.exit(25);
  if (child.status !== 0) process.exit(child.status);
}
process.exit(0);
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct IsolationEvidence {
    pub mechanism: String,
    pub wsl_distribution: String,
    pub linux_user: String,
    pub podman_version: String,
    pub rootless: bool,
    pub image_reference: String,
    pub image_id: String,
    pub image_digest: String,
    pub node_version: String,
    pub project_staged_in_linux: bool,
    pub project_read_only: bool,
    pub tests_read_only: bool,
    pub writable_tmpfs: bool,
    pub network_disabled: bool,
    pub capabilities_dropped: bool,
    pub no_new_privileges: bool,
    pub environment_sanitized: bool,
    pub memory_limit_bytes: u64,
    pub cpu_limit_nanos: u64,
    pub pids_limit: u64,
    pub container_cleanup_verified: bool,
    pub linux_stage_cleanup_verified: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
struct ImageIdentity {
    id: String,
    digest: String,
}

#[derive(Debug, Clone)]
struct RuntimeIdentity {
    image: ImageIdentity,
    podman_version: String,
}

pub(crate) struct Staged {
    runtime: RuntimeIdentity,
    image_reference: String,
    profile: profile::VerificationProfile,
}

#[cfg(test)]
pub(crate) fn staged_fixture() -> Staged {
    Staged{runtime:RuntimeIdentity{image:ImageIdentity{
        id:"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        digest:"docker.io/library/node@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
    },podman_version:PODMAN_VERSION.into()},image_reference:IMAGE_REFERENCE.into(),profile:profile::VerificationProfile::Node}
}

#[derive(Debug, Clone)]
struct LinuxStage {
    install:String,
    run:String,
    root: String,
    project: String,
    tools: String,
    build_inputs: Vec<TestFile>,
}

#[derive(Debug)]
struct Captured {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    overflow: bool,
}

#[derive(Debug)]
struct ContainerExecution {
    exit_code: u32,
    stdout: String,
    stderr: String,
    cleanup_verified: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeAccess {
    outcome: String,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CapabilityRecord {
    inheritable: String,
    permitted: String,
    effective: String,
    bounding: String,
    ambient: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LimitRecord {
    memory: String,
    cpu_quota: String,
    cpu_period: String,
    pids: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreflightRecord {
    schema: u32,
    node: String,
    uid: i64,
    project: ProbeAccess,
    temp: ProbeAccess,
    capabilities: CapabilityRecord,
    no_new_privs: String,
    limits: LimitRecord,
}

#[derive(Debug, Serialize)]
struct BackendDiagnostic<'a> {
    schema: u32,
    wsl_distribution: &'a str,
    linux_user: &'a str,
    podman_version: &'a str,
    rootless: bool,
    image_reference: &'a str,
    image_id: &'a str,
    image_digest: &'a str,
    node_version: &'a str,
}

#[derive(Debug, Serialize)]
struct ExecutionDiagnostic<'a> {
    schema: u32,
    label: &'a str,
    image_id: &'a str,
    image_digest: &'a str,
    rootless: bool,
    linux_staging: bool,
    read_only_rootfs: bool,
    read_only_project: bool,
    writable_tmpfs: bool,
    network_disabled: bool,
    capabilities_dropped: bool,
    no_new_privileges: bool,
    environment_sanitized: bool,
    memory_limit_bytes: u64,
    cpu_limit_nanos: u64,
    pids_limit: u64,
    container_cleanup_verified: bool,
    linux_stage_cleanup_verified: bool,
}

fn err(code: &'static str) -> WorkspaceError {
    WorkspaceError::new(code)
}

fn diagnostic(code: &'static str, detail: &str) -> WorkspaceError {
    let clean: String = detail
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .take(800)
        .collect();
    WorkspaceError::with_diagnostic(code, format!("Podman isolation diagnostic: {clean}"))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|_| err("ISOLATION_EVIDENCE_EXISTS"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| err("ISOLATION_EVIDENCE_MISSING"))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), WorkspaceError> {
    let bytes = serde_json::to_vec(value).map_err(|_| err("ISOLATION_EVIDENCE_REJECTED"))?;
    write_new(path, &bytes)
}

fn wsl_executable() -> Result<(PathBuf, OsString), WorkspaceError> {
    let system_root = std::env::var_os("SystemRoot").ok_or_else(|| err("WSL_UNAVAILABLE"))?;
    let path = PathBuf::from(&system_root).join("System32").join("wsl.exe");
    if !path.is_file() {
        return Err(err("WSL_UNAVAILABLE"));
    }
    Ok((path, system_root))
}

fn wsl_command(program: &str, args: &[String]) -> Result<Command, WorkspaceError> {
    if !program.starts_with('/') || program.contains('\0') {
        return Err(err("FIXED_COMMAND_REJECTED"));
    }
    let (executable, system_root) = wsl_executable()?;
    let mut command = crate::background_command(executable);
    command
        .args([
            "--distribution",
            WSL_DISTRIBUTION,
            "--user",
            WSL_USER,
            "--exec",
            program,
        ])
        .args(args)
        .env_clear()
        .env("SystemRoot", &system_root)
        .env("WINDIR", &system_root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(command)
}

fn read_bounded<R: Read>(mut input: R) -> (Vec<u8>, bool) {
    let mut stored = Vec::new();
    let mut buffer = [0u8; 8192];
    let mut overflow = false;
    loop {
        match input.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                let remaining = MAX_OUTPUT.saturating_sub(stored.len());
                stored.extend_from_slice(&buffer[..count.min(remaining)]);
                if count > remaining {
                    overflow = true
                }
            }
        }
    }
    (stored, overflow)
}

fn collect_child_until(mut child: Child, deadline: Instant) -> Result<Captured, WorkspaceError> {
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| err("WSL_EXECUTION_FAILED"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| err("WSL_EXECUTION_FAILED"))?;
    let out_thread = thread::spawn(move || read_bounded(stdout));
    let err_thread = thread::spawn(move || read_bounded(stderr));
    let status = loop {
        if Instant::now() >= deadline {
            kill_client(&mut child);
            break None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(_) => {
                kill_client(&mut child);
                return Err(err("WSL_EXECUTION_FAILED"));
            }
        }
    };
    let (stdout, out_overflow) = out_thread.join().unwrap_or_default();
    let (stderr, err_overflow) = err_thread.join().unwrap_or_default();
    let status = status.ok_or_else(|| err("WSL_COMMAND_TIMEOUT"))?;
    Ok(Captured {
        status,
        stdout,
        stderr,
        overflow: out_overflow || err_overflow,
    })
}

fn wsl_capture(program: &str, args: &[String]) -> Result<Captured, WorkspaceError> {
    let child = wsl_command(program, args)?
        .spawn()
        .map_err(|_| err("WSL_UNAVAILABLE"))?;
    collect_child_until(child, Instant::now() + WSL_COMMAND_TIMEOUT)
}

fn checked_output(
    program: &str,
    args: &[String],
    code: &'static str,
) -> Result<String, WorkspaceError> {
    let result = wsl_capture(program, args)?;
    if result.overflow {
        return Err(err("ISOLATION_OUTPUT_LIMIT"));
    }
    if !result.status.success() {
        return Err(diagnostic(code, &String::from_utf8_lossy(&result.stderr)));
    }
    String::from_utf8(result.stdout).map_err(|_| err(code))
}

fn wsl_stream(
    program: &str,
    args: &[String],
    bytes: &[u8],
    code: &'static str,
) -> Result<(), WorkspaceError> {
    let mut command = wsl_command(program, args)?;
    command.stdin(Stdio::piped());
    let mut child = command.spawn().map_err(|_| err(code))?;
    let mut stdin = child.stdin.take().ok_or_else(|| err(code))?;
    let owned = bytes.to_vec();
    let writer = thread::spawn(move || stdin.write_all(&owned));
    let result = collect_child_until(child, Instant::now() + WSL_COMMAND_TIMEOUT)?;
    writer
        .join()
        .map_err(|_| err(code))?
        .map_err(|_| err(code))?;
    if result.overflow || !result.status.success() {
        return Err(diagnostic(code, &String::from_utf8_lossy(&result.stderr)));
    }
    Ok(())
}

fn podman_output(args: &[String], code: &'static str) -> Result<String, WorkspaceError> {
    checked_output("/usr/bin/podman", args, code)
}

fn raw_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}
fn exact_sha256(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(raw_sha256)
}

fn exact_digest(value: &str) -> bool {
    value
        .strip_prefix("docker.io/library/node@sha256:")
        .is_some_and(|digest| {
            digest.len() == 64
                && digest
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
        })
}
fn repository(reference: &str) -> Option<&str> {
    let slash = reference.rfind('/').unwrap_or(0);
    let colon = reference[slash..].rfind(':').map(|offset| slash + offset)?;
    Some(&reference[..colon])
}
fn exact_digest_for_reference(value: &str, reference: &str) -> bool {
    repository(reference).is_some_and(|repository| {
        value
            .strip_prefix(&format!("{repository}@sha256:"))
            .is_some_and(raw_sha256)
    })
}

fn parse_profile_image_identity(
    output: &str,
    reference: &str,
    required_profile: &str,
) -> Result<ImageIdentity, WorkspaceError> {
    let value: serde_json::Value =
        serde_json::from_str(output).map_err(|_| err("PODMAN_IMAGE_IDENTITY_REJECTED"))?;
    let image = value
        .as_array()
        .and_then(|items| items.first())
        .ok_or_else(|| err("PODMAN_IMAGE_IDENTITY_REJECTED"))?;
    if image.get("Os").and_then(|v| v.as_str()) != Some("linux")
        || image.get("Architecture").and_then(|v| v.as_str()) != Some("amd64")
    {
        return Err(err("PODMAN_IMAGE_IDENTITY_REJECTED"));
    }
    let raw_id = image
        .get("Id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| err("PODMAN_IMAGE_IDENTITY_REJECTED"))?;
    let id = if exact_sha256(raw_id) {
        raw_id.to_owned()
    } else if raw_sha256(raw_id) {
        format!("sha256:{raw_id}")
    } else {
        return Err(err("PODMAN_IMAGE_IDENTITY_REJECTED"));
    };
    let repository = repository(reference).ok_or_else(|| err("PODMAN_IMAGE_IDENTITY_REJECTED"))?;
    let digest = image
        .get("RepoDigests")
        .and_then(|v| v.as_array())
        .and_then(|values| {
            values
                .iter()
                .filter_map(|v| v.as_str())
                .find(|value| exact_digest_for_reference(value, reference))
        })
        .map(str::to_owned)
        .or_else(|| {
            if !repository.starts_with("localhost/dakzo/") {
                return None;
            }
            image
                .get("Digest")
                .and_then(|value| value.as_str())
                .filter(|value| exact_sha256(value))
                .map(|value| format!("{repository}@{value}"))
        })
        .ok_or_else(|| err("PODMAN_IMAGE_IDENTITY_REJECTED"))?
        .to_owned();
    let env = image
        .pointer("/Config/Env")
        .and_then(|v| v.as_array())
        .ok_or_else(|| err("PODMAN_IMAGE_IDENTITY_REJECTED"))?;
    let qualified = if required_profile == "node-24.23.0" {
        env.iter()
            .any(|v| v.as_str() == Some("NODE_VERSION=24.23.0"))
    } else {
        env.iter()
            .any(|v| v.as_str() == Some(&format!("DAKZO_PROFILE={required_profile}")))
    };
    if !qualified {
        return Err(err("PODMAN_IMAGE_IDENTITY_REJECTED"));
    }
    Ok(ImageIdentity { id, digest })
}

fn parse_image_identity(output: &str) -> Result<ImageIdentity, WorkspaceError> {
    parse_profile_image_identity(output, IMAGE_REFERENCE, "node-24.23.0")
}

fn verify_rootless_info(output: &str) -> Result<(), WorkspaceError> {
    let value: serde_json::Value =
        serde_json::from_str(output).map_err(|_| err("ROOTLESS_PODMAN_NOT_VERIFIED"))?;
    if value
        .pointer("/host/security/rootless")
        .and_then(|v| v.as_bool())
        != Some(true)
        || value
            .pointer("/host/cgroupVersion")
            .and_then(|v| v.as_str())
            != Some("v2")
    {
        return Err(err("ROOTLESS_PODMAN_NOT_VERIFIED"));
    }
    Ok(())
}

pub(crate) fn stage(run_root: &Path, cancel: &AtomicBool) -> Result<Staged, WorkspaceError> {
    let descriptor = profile::descriptor(profile::VerificationProfile::Node);
    stage_profile(
        run_root,
        descriptor.profile,
        descriptor.image_reference,
        descriptor.image_profile,
        cancel,
    )
}
pub(crate) fn stage_for_spec(
    run_root: &Path,
    spec: &TestSpec,
    cancel: &AtomicBool,
) -> Result<Staged, WorkspaceError> {
    let descriptor = profile::descriptor(spec.profile);
    if descriptor.image_reference != spec.image_reference
        || descriptor
            .commands
            .iter()
            .map(|command| {
                command
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
            != spec.commands
    {
        return Err(err("VERIFICATION_PROFILE_REJECTED"));
    }
    stage_profile(
        run_root,
        spec.profile,
        &spec.image_reference,
        descriptor.image_profile,
        cancel,
    )
}
fn stage_profile(
    run_root: &Path,
    profile: profile::VerificationProfile,
    image_reference: &str,
    image_profile: &str,
    cancel: &AtomicBool,
) -> Result<Staged, WorkspaceError> {
    if cancel.load(Ordering::Acquire) {
        return Err(err("ISOLATED_PROCESS_CANCELLED"));
    }
    let kernel = checked_output("/usr/bin/uname", &["-r".into()], "WSL2_NOT_VERIFIED")?;
    if !kernel.to_ascii_lowercase().contains("wsl2") {
        return Err(err("WSL2_NOT_VERIFIED"));
    }
    let uid = checked_output(
        "/usr/bin/id",
        &["-u".into()],
        "ROOTLESS_PODMAN_NOT_VERIFIED",
    )?;
    let user = checked_output(
        "/usr/bin/id",
        &["-un".into()],
        "ROOTLESS_PODMAN_NOT_VERIFIED",
    )?;
    if uid.trim() == "0"
        || !uid.trim().bytes().all(|value| value.is_ascii_digit())
        || user.trim() != WSL_USER
    {
        return Err(err("ROOTLESS_PODMAN_NOT_VERIFIED"));
    }
    let podman_version = checked_output(
        "/usr/bin/podman",
        &["--version".into()],
        "PODMAN_UNAVAILABLE",
    )?
    .trim()
    .to_owned();
    if podman_version != PODMAN_VERSION {
        return Err(err("PODMAN_VERSION_REJECTED"));
    }
    let info = podman_output(
        &["info".into(), "--format".into(), "json".into()],
        "PODMAN_UNAVAILABLE",
    )?;
    verify_rootless_info(&info)?;
    if cancel.load(Ordering::Acquire) {
        return Err(err("ISOLATED_PROCESS_CANCELLED"));
    }
    let image_json = podman_output(
        &[
            "image".into(),
            "inspect".into(),
            "--format".into(),
            "json".into(),
            image_reference.into(),
        ],
        "PODMAN_IMAGE_NOT_INSTALLED",
    )?;
    let image = parse_profile_image_identity(&image_json, image_reference, image_profile)?;
    let evidence = run_root.join("execution-evidence");
    fs::create_dir_all(&evidence).map_err(|_| err("ISOLATION_SETUP_FAILED"))?;
    write_json(
        &evidence.join("podman-backend.json"),
        &BackendDiagnostic {
            schema: 1,
            wsl_distribution: WSL_DISTRIBUTION,
            linux_user: WSL_USER,
            podman_version: &podman_version,
            rootless: true,
            image_reference,
            image_id: &image.id,
            image_digest: &image.digest,
            node_version: NODE_VERSION,
        },
    )?;
    Ok(Staged {
        runtime: RuntimeIdentity {
            image,
            podman_version,
        },
        image_reference: image_reference.into(),
        profile,
    })
}

fn safe_relative(path: &str) -> Result<Vec<String>, WorkspaceError> {
    if path.is_empty() || path.contains(['\\', '\0']) {
        return Err(err("TEST_MANIFEST_CHANGED"));
    }
    let mut parts = Vec::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(value) => {
                let value = value.to_str().ok_or_else(|| err("TEST_MANIFEST_CHANGED"))?;
                if value.is_empty() || value == "." || value == ".." || value.contains(['/', ':']) {
                    return Err(err("TEST_MANIFEST_CHANGED"));
                }
                parts.push(value.to_owned())
            }
            _ => return Err(err("TEST_MANIFEST_CHANGED")),
        }
    }
    if parts.is_empty() {
        return Err(err("TEST_MANIFEST_CHANGED"));
    }
    Ok(parts)
}

fn collect_stage_files(root: &Path) -> Result<Vec<(String, Vec<u8>)>, WorkspaceError> {
    fn scan(
        root: &Path,
        current: &Path,
        files: &mut Vec<(String, Vec<u8>)>,
        total: &mut u64,
        depth: usize,
    ) -> Result<(), WorkspaceError> {
        if depth > 32 {
            return Err(err("ISOLATION_STAGE_LIMIT"));
        }
        let mut entries = fs::read_dir(current)
            .map_err(|_| err("ISOLATION_STAGE_FAILED"))?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|_| err("ISOLATION_STAGE_FAILED"))?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let meta =
                fs::symlink_metadata(entry.path()).map_err(|_| err("ISOLATION_STAGE_FAILED"))?;
            if meta.file_type().is_symlink() {
                return Err(err("ISOLATION_STAGE_REJECTED"));
            }
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| err("ISOLATION_STAGE_REJECTED"))?;
            if meta.is_dir() {
                if current == root && matches!(name, ".git" | ".dakzo-test-temp") {
                    continue;
                }
                scan(root, &entry.path(), files, total, depth + 1)?;
                continue;
            }
            if !meta.is_file()
                || files.len() >= MAX_STAGE_FILES
                || meta.len() > MAX_STAGE_FILE_BYTES
                || total
                    .checked_add(meta.len())
                    .is_none_or(|next| next > MAX_STAGE_BYTES)
            {
                return Err(err("ISOLATION_STAGE_LIMIT"));
            }
            let relative = entry
                .path()
                .strip_prefix(root)
                .map_err(|_| err("ISOLATION_STAGE_REJECTED"))?
                .to_string_lossy()
                .replace('\\', "/");
            safe_relative(&relative)?;
            let bytes = fs::read(entry.path()).map_err(|_| err("ISOLATION_STAGE_FAILED"))?;
            *total += bytes.len() as u64;
            files.push((relative, bytes));
        }
        Ok(())
    }
    let mut files = Vec::new();
    let mut total = 0;
    scan(root, root, &mut files, &mut total, 0)?;
    if files.is_empty() {
        return Err(err("ISOLATION_STAGE_REJECTED"));
    }
    Ok(files)
}

fn install_dir(path: &str, mode: &str) -> Result<(), WorkspaceError> {
    checked_output(
        "/usr/bin/install",
        &["-d".into(), format!("--mode={mode}"), path.into()],
        "ISOLATION_STAGE_FAILED",
    )
    .map(|_| ())
}

fn write_linux_file(path: &str, bytes: &[u8]) -> Result<(), WorkspaceError> {
    wsl_stream(
        "/usr/bin/dd",
        &[
            format!("of={path}"),
            "status=none".into(),
            "conv=excl".into(),
        ],
        bytes,
        "ISOLATION_STAGE_FAILED",
    )?;
    checked_output(
        "/usr/bin/chmod",
        &["0444".into(), path.into()],
        "ISOLATION_STAGE_FAILED",
    )
    .map(|_| ())
}

fn verification_build_input_error(error: WorkspaceError) -> WorkspaceError {
    let code = match error.code() {
        "BUILD_INPUT_MISSING" => "VERIFICATION_MANIFEST_MISSING",
        "BUILD_INPUT_INVALID" => "VERIFICATION_MANIFEST_INVALID",
        "BUILD_INPUT_CHANGED" => "VERIFICATION_MANIFEST_CHANGED",
        _ => return error,
    };
    WorkspaceError::with_diagnostic(
        code,
        error
            .diagnostic()
            .unwrap_or("build-input validation failed")
            .to_owned(),
    )
}

fn verify_linux_build_inputs(project: &str, expected: &[TestFile]) -> Result<(), WorkspaceError> {
    for input in expected {
        let path = format!("{project}/{}", input.path);
        let digest = wsl_capture("/usr/bin/sha256sum", &["--".into(), path.clone()])?;
        if !digest.status.success() {
            return Err(WorkspaceError::with_diagnostic(
                "VERIFICATION_MANIFEST_MISSING",
                format!(
                    "build-input stage=linux-staging cwd={project} path={} reason=missing",
                    input.path
                ),
            ));
        }
        let observed = String::from_utf8_lossy(&digest.stdout)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_owned();
        if observed != input.sha256 {
            return Err(WorkspaceError::with_diagnostic(
                "VERIFICATION_MANIFEST_CHANGED",
                format!(
                    "build-input stage=linux-staging cwd={project} path={} reason=sha256",
                    input.path
                ),
            ));
        }
        let size = wsl_capture("/usr/bin/stat", &["--format=%s".into(), "--".into(), path])?;
        if !size.status.success()
            || String::from_utf8_lossy(&size.stdout).trim() != input.bytes.to_string()
        {
            return Err(WorkspaceError::with_diagnostic(
                "VERIFICATION_MANIFEST_CHANGED",
                format!(
                    "build-input stage=linux-staging cwd={project} path={} reason=bytes",
                    input.path
                ),
            ));
        }
    }
    Ok(())
}

fn source_root_for_profile(
    source_probe: &Path,
    profile: profile::VerificationProfile,
) -> Result<&Path, WorkspaceError> {
    let parent = source_probe.parent().ok_or_else(|| {
        WorkspaceError::with_diagnostic(
            "VERIFICATION_MANIFEST_INVALID",
            format!(
                "build-input stage=original-source-pre-verification cwd={} path=(probe) reason=cwd",
                source_probe.display()
            ),
        )
    })?;
    let (expected_name, root) = match profile {
        profile::VerificationProfile::Node
        | profile::VerificationProfile::TypeScript
        | profile::VerificationProfile::ReactVite => ("package.json", parent),
        profile::VerificationProfile::Cargo => ("Cargo.toml", parent),
        profile::VerificationProfile::Python => (
            workspace::PYTHON_INPUTS
                .into_iter()
                .find(|name| source_probe.file_name().is_some_and(|own| own == *name))
                .unwrap_or(workspace::PYTHON_INPUTS[0]),
            parent,
        ),
        profile::VerificationProfile::Tauri => (
            "Cargo.toml",
            parent
                .parent()
                .filter(|_| {
                    parent
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("src-tauri"))
                })
                .ok_or_else(|| {
                    WorkspaceError::with_diagnostic(
                        "VERIFICATION_MANIFEST_INVALID",
                        format!(
                            "build-input stage=original-source-pre-verification cwd={} path=(probe) reason=cwd",
                            source_probe.display()
                        ),
                    )
                })?,
        ),
        profile::VerificationProfile::Unsupported => {
            return Err(err("VERIFICATION_PROFILE_REJECTED"))
        }
    };
    if !source_probe
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(expected_name))
    {
        return Err(WorkspaceError::with_diagnostic(
            "VERIFICATION_MANIFEST_INVALID",
            format!(
                "build-input stage=original-source-pre-verification cwd={} path=(probe) reason=cwd",
                source_probe.display()
            ),
        ));
    }
    Ok(root)
}

fn stage_snapshot(
    run_root:&Path,
    workspace: &Path,
    build_contract: Option<(profile::VerificationProfile, &[TestFile])>,
    cancel: &AtomicBool,
    deadline: Instant,
) -> Result<LinuxStage, WorkspaceError> {
    let id = Uuid::new_v4().simple().to_string();
    let root = format!("{LINUX_ROOT}/{id}");
        let install=installation(run_root.parent().ok_or_else(||err("INSTALLATION_UNKNOWN"))?,false)?;
        let run=run_root.file_name().and_then(|s|s.to_str()).filter(|s|valid_uuid(s))
            .ok_or_else(||err("INSTALLATION_UNKNOWN"))?.to_owned();
    staging_op("create",&install,&id,&run)?;
    let project = format!("{root}/project");
    let tools = format!("{root}/tools");
    let result = (|| {
        let build_inputs = match build_contract {
            Some((profile, expected)) => {
                workspace::verify_build_inputs(
                    workspace,
                    profile,
                    expected,
                    "controller-workspace-pre-stage",
                )
                .map_err(verification_build_input_error)?;
                expected.to_vec()
            }
            None => Vec::new(),
        };
        if cancel.load(Ordering::Acquire) {
            return Err(err("ISOLATED_PROCESS_CANCELLED"));
        }
        if Instant::now() >= deadline {
            return Err(err("ISOLATED_PROCESS_TIMEOUT"));
        }
        install_dir(&project, "0755")?;
        install_dir(&tools, "0755")?;
        let files = collect_stage_files(workspace)?;
        let mut dirs = BTreeSet::new();
        for (relative, _) in &files {
            let parts = safe_relative(relative)?;
            if parts.len() > 1 {
                let mut current = project.clone();
                for part in &parts[..parts.len() - 1] {
                    current.push('/');
                    current.push_str(part);
                    dirs.insert(current.clone());
                }
            }
        }
        for dir in dirs {
            if cancel.load(Ordering::Acquire) {
                return Err(err("ISOLATED_PROCESS_CANCELLED"));
            }
            if Instant::now() >= deadline {
                return Err(err("ISOLATED_PROCESS_TIMEOUT"));
            }
            install_dir(&dir, "0755")?
        }
        for (relative, bytes) in files {
            if cancel.load(Ordering::Acquire) {
                return Err(err("ISOLATED_PROCESS_CANCELLED"));
            }
            if Instant::now() >= deadline {
                return Err(err("ISOLATED_PROCESS_TIMEOUT"));
            }
            write_linux_file(&format!("{project}/{relative}"), &bytes)?
        }
        write_linux_file(
            &format!("{tools}/verification-reporter.mjs"),
            REPORTER.as_bytes(),
        )?;
        write_linux_file(
            &format!("{tools}/runtime-preflight.mjs"),
            RUNTIME_PREFLIGHT.as_bytes(),
        )?;
        verify_linux_build_inputs(&project, &build_inputs)?;
        Ok(LinuxStage {
            install:install.clone(),run,
            root: root.clone(),
            project,
            tools,
            build_inputs,
        })
    })();
    if result.is_err() {
        let _ = cleanup_linux_root(&root,&install);
    }
    result
}

fn staging_op(mode:&str,install:&str,id:&str,run:&str)->Result<String,WorkspaceError>{
    if !valid_uuid(install){return Err(err("INSTALLATION_UNKNOWN"))}
    checked_output("/usr/bin/python3",&["-I".into(),"-S".into(),"-B".into(),"-c".into(),
        include_str!("staging.py").into(),mode.into(),install.into(),id.into(),run.into()],
        "ISOLATION_STAGE_RECOVERY_FAILED")
}
fn cleanup_linux_root(root: &str,install:&str) -> Result<(), WorkspaceError> {
    if !root.starts_with(&format!("{LINUX_ROOT}/"))
        || root.len() != LINUX_ROOT.len() + 1 + 32
        || !root[LINUX_ROOT.len() + 1..]
            .bytes()
            .all(|value| value.is_ascii_digit() || matches!(value, b'a'..=b'f'))
    {
        return Err(err("ISOLATION_CLEANUP_REJECTED"));
    }
    if !owned_ids(install).map_err(|e| { refuse_jobs(); e })?.is_empty() {
        refuse_jobs();
        return Err(err("CONTAINER_CLEANUP_FAILED"));
    }
    staging_op("remove",install,&root[LINUX_ROOT.len()+1..],"").map_err(|e|{refuse_jobs();e})?;
    Ok(())
}

fn base_podman_create_args(
    name: &str,
    staged: &LinuxStage,
    image: &ImageIdentity,
    command: &[String],
) -> Result<Vec<String>, WorkspaceError> {
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        || !staged.root.starts_with(&format!("{LINUX_ROOT}/"))
        || !exact_sha256(&image.id)
        || !exact_digest(&image.digest)
        || command.is_empty()
        || command.iter().any(|value| value.contains('\0'))
    {
        return Err(err("FIXED_COMMAND_REJECTED"));
    }
    Ok(vec![
        "create".into(),
        format!("--name={name}"),
        "--label=io.dakzo.owner=development".into(),
        format!("--label=io.dakzo.exec={}",Uuid::new_v4()),
        format!("--label=io.dakzo.install={}",staged.install),
        format!("--label=io.dakzo.run={}",staged.run),
        "--pull=never".into(),
        "--rm".into(),
        "--timeout=90".into(),
        "--network=none".into(),
        "--no-hosts".into(),
        "--read-only".into(),
        "--read-only-tmpfs=false".into(),
        "--cap-drop=ALL".into(),
        "--security-opt=no-new-privileges".into(),
        format!("--memory={MEMORY_LIMIT}"),
        "--cpus=1".into(),
        format!("--pids-limit={PIDS_LIMIT}"),
        "--user=1000:1000".into(),
        "--hostname=dakzo-test".into(),
        "--env=CI=1".into(),
        "--env=NO_COLOR=1".into(),
        "--env=HOME=/tmp/dakzo".into(),
        "--env=TMPDIR=/tmp/dakzo".into(),
        "--env=PATH=/usr/local/bin:/usr/bin:/bin".into(),
        format!("--env=NODE_OPTIONS={NODE_TEST_OPTIONS}"),
        "--tmpfs=/tmp:rw,noexec,nosuid,nodev,size=64m,mode=1777".into(),
        format!(
            "--mount=type=bind,src={},dst=/workspace,ro=true",
            staged.project
        ),
        format!(
            "--mount=type=bind,src={},dst=/dakzo-tools,ro=true",
            staged.tools
        ),
        "--workdir=/workspace".into(),
        image.id.clone(),
    ]
    .into_iter()
    .chain(command.iter().cloned())
    .collect())
}

fn profile_podman_create_args(
    name: &str,
    staged: &LinuxStage,
    image: &ImageIdentity,
    spec: &TestSpec,
) -> Result<Vec<String>, WorkspaceError> {
    let descriptor = profile::descriptor(spec.profile);
    let authorized_commands = descriptor
        .commands
        .iter()
        .map(|command| command.iter().map(|value| (*value).to_owned()).collect())
        .collect::<Vec<Vec<String>>>();
    if spec.commands != authorized_commands
        || spec.commands.iter().flatten().any(|value| {
            value.contains('\0') || matches!(value.as_str(), "sh" | "bash" | "cmd" | "powershell")
        })
    {
        return Err(err("FIXED_COMMAND_REJECTED"));
    }
    if descriptor.image_reference != spec.image_reference {
        return Err(err("VERIFICATION_PROFILE_REJECTED"));
    }
    let mut expected_paths = workspace::build_input_paths(spec.profile).to_vec();
    if spec.profile == profile::VerificationProfile::Python {
        expected_paths.push(&spec.source_probe);
    }
    if staged.build_inputs.len() != expected_paths.len()
        || expected_paths.iter().any(|expected| {
            !staged
                .build_inputs
                .iter()
                .any(|input| input.path == *expected)
        })
    {
        return Err(err("VERIFICATION_MANIFEST_CHANGED"));
    }
    if !exact_sha256(&image.id) || !exact_digest_for_reference(&image.digest, &spec.image_reference)
    {
        return Err(err("PODMAN_IMAGE_IDENTITY_REJECTED"));
    }
    let memory = descriptor.memory_limit_bytes;
    let pids = descriptor.pids_limit;
    let container_timeout = profile_container_timeout(spec.profile);
    let tmpfs = descriptor.tmpfs_limit_bytes / (1024 * 1024);
    let cache_tmpfs = descriptor.tmpfs_limit_bytes.min(2_147_483_648) / (1024 * 1024);
    let commands =
        serde_json::to_string(&spec.commands).map_err(|_| err("FIXED_COMMAND_REJECTED"))?;
    let wrapped: Vec<String> = [
        "node".into(),
        "/dakzo-tools/runtime-preflight.mjs".into(),
        commands,
    ]
    .into_iter()
    .collect();
    let tests = serde_json::to_string(
        &spec
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
    )
    .map_err(|_| err("TEST_MANIFEST_CHANGED"))?;
    let build_inputs = serde_json::to_string(&staged.build_inputs)
        .map_err(|_| err("VERIFICATION_MANIFEST_INVALID"))?;
    Ok(vec![
        "create".into(),
        format!("--name={name}"),
        "--label=io.dakzo.owner=development".into(),
        format!("--label=io.dakzo.exec={}",Uuid::new_v4()),
        format!("--label=io.dakzo.install={}",staged.install),
        format!("--label=io.dakzo.run={}",staged.run),
        "--pull=never".into(),
        "--rm".into(),
        format!("--timeout={container_timeout}"),
        "--network=none".into(),
        "--no-hosts".into(),
        "--read-only".into(),
        "--read-only-tmpfs=false".into(),
        "--cap-drop=ALL".into(),
        "--security-opt=no-new-privileges".into(),
        format!("--memory={memory}"),
        "--cpus=2".into(),
        format!("--pids-limit={pids}"),
        "--user=1000:1000".into(),
        "--hostname=dakzo-test".into(),
        "--env=CI=1".into(),
        "--env=NO_COLOR=1".into(),
        "--env=HOME=/tmp/dakzo".into(),
        "--env=TMPDIR=/tmp/dakzo".into(),
        "--env=CARGO_NET_OFFLINE=true".into(),
        "--env=npm_config_offline=true".into(),
        format!("--env=DAKZO_SOURCE_PROBE={}", spec.source_probe),
        format!("--env=DAKZO_TEST_FILES={tests}"),
        format!("--env=DAKZO_BUILD_INPUTS={build_inputs}"),
        format!("--env=DAKZO_MEMORY_LIMIT={memory}"),
        format!("--env=DAKZO_PIDS_LIMIT={pids}"),
        "--env=PATH=/usr/local/cargo/bin:/usr/local/bin:/usr/bin:/bin".into(),
        "--env=CARGO_HOME=/tmp/dakzo/cache/cargo".into(),
        "--env=CARGO_TARGET_DIR=/dakzo-build/dakzo/target".into(),
        "--env=DAKZO_BUILD_ROOT=/dakzo-build/dakzo".into(),
        "--env=RUSTUP_HOME=/usr/local/rustup".into(),
        "--env=npm_config_cache=/tmp/dakzo/cache/npm".into(),
        // The fixed npm launcher and npm's tsc/vite children must use normal
        // Linux executable resolution. In particular, preserve-symlinks-main
        // makes node_modules/.bin/tsc resolve ../lib/tsc.js from .bin instead
        // of from the installed TypeScript package. An explicit empty value
        // also prevents an image-level NODE_OPTIONS value from leaking into
        // the allowlisted child environment above.
        "--env=NODE_OPTIONS=".into(),
        format!("--tmpfs=/tmp:rw,noexec,nosuid,nodev,size={cache_tmpfs}m,mode=1777"),
        format!("--tmpfs=/dakzo-build:rw,exec,nosuid,nodev,size={tmpfs}m,mode=1777"),
        format!(
            "--mount=type=bind,src={},dst=/workspace,ro=true",
            staged.project
        ),
        format!(
            "--mount=type=bind,src={},dst=/dakzo-tools,ro=true",
            staged.tools
        ),
        "--workdir=/tmp".into(),
        image.id.clone(),
    ]
    .into_iter()
    .chain(wrapped)
    .collect())
}

fn profile_container_timeout(profile: profile::VerificationProfile) -> u64 {
    match profile {
        profile::VerificationProfile::Node => 90,
        profile::VerificationProfile::TypeScript | profile::VerificationProfile::ReactVite | profile::VerificationProfile::Python => {
            5 * 60
        }
        profile::VerificationProfile::Cargo => 15 * 60,
        profile::VerificationProfile::Tauri => 20 * 60,
        profile::VerificationProfile::Unsupported => 1,
    }
}

fn podman_create_args(
    name: &str,
    staged: &LinuxStage,
    image: &ImageIdentity,
    tests: &[String],
) -> Result<Vec<String>, WorkspaceError> {
    if tests.is_empty() {
        return Err(err("TEST_SUITE_EMPTY"));
    }
    for test in tests {
        safe_relative(test)?;
    }
    let command: Vec<String> = ["node".into(), "/dakzo-tools/runtime-preflight.mjs".into()]
        .into_iter()
        .chain(tests.iter().cloned())
        .collect();
    base_podman_create_args(name, staged, image, &command)
}

fn containment_failure(field: &str) -> WorkspaceError {
    WorkspaceError::with_diagnostic(
        "CONTAINMENT_NOT_VERIFIED",
        format!("Podman isolation validation failed: {field}"),
    )
}

fn require_field(condition: bool, field: &str) -> Result<(), WorkspaceError> {
    if condition {
        Ok(())
    } else {
        Err(containment_failure(field))
    }
}

fn verify_mount(
    mounts: &[serde_json::Value],
    source: &str,
    destination: &str,
) -> Result<(), WorkspaceError> {
    let label = format!("Mounts[{destination}]");
    let mount = mounts
        .iter()
        .find(|value| value.get("Destination").and_then(|v| v.as_str()) == Some(destination))
        .ok_or_else(|| containment_failure(&label))?;
    require_field(
        mount.get("Type").and_then(|v| v.as_str()) == Some("bind"),
        &format!("{label}.Type"),
    )?;
    require_field(
        mount.get("Source").and_then(|v| v.as_str()) == Some(source),
        &format!("{label}.Source"),
    )?;
    require_field(
        mount.get("RW").and_then(|v| v.as_bool()) == Some(false),
        &format!("{label}.RW"),
    )?;
    require_field(
        mount.get("Propagation").and_then(|v| v.as_str()) == Some("rprivate"),
        &format!("{label}.Propagation"),
    )
}

fn safe_environment(config: &serde_json::Value) -> bool {
    let Some(values) = config.get("Env").and_then(|value| value.as_array()) else {
        return false;
    };
    let sensitive = [
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "CREDENTIAL",
        "PRIVATE_KEY",
        "AWS_",
        "AZURE_",
        "GITHUB_",
        "NPM_CONFIG_USERCONFIG",
    ];
    values.iter().all(|entry| {
        entry.as_str().is_some_and(|entry| {
            let key = entry.split('=').next().unwrap_or("").to_ascii_uppercase();
            !sensitive.iter().any(|needle| key.contains(needle))
                && !entry.contains("/mnt/")
                && !entry.contains(":\\")
        })
    })
}

fn tmpfs_is_bounded(value: &str) -> bool {
    let flags = value.split(',').collect::<Vec<_>>();
    let has_flags = ["rw", "noexec", "nosuid", "nodev", "mode=1777"]
        .iter()
        .all(|expected| flags.contains(expected));
    let size = flags
        .iter()
        .find_map(|flag| flag.strip_prefix("size="))
        .and_then(|size| {
            if let Some(value) = size.strip_suffix('m') {
                value
                    .parse::<u64>()
                    .ok()
                    .and_then(|value| value.checked_mul(1024 * 1024))
            } else if let Some(value) = size.strip_suffix('k') {
                value
                    .parse::<u64>()
                    .ok()
                    .and_then(|value| value.checked_mul(1024))
            } else {
                size.parse::<u64>().ok()
            }
        });
    has_flags && size == Some(TMPFS_LIMIT)
}

fn profile_tmpfs_is_exact(value: &str, expected: u64, execution: &str) -> bool {
    let flags = value.split(',').collect::<Vec<_>>();
    let has_flags = ["rw", execution, "nosuid", "nodev", "mode=1777"]
        .iter()
        .all(|flag| flags.contains(flag))
        && !flags.contains(&if execution == "exec" {
            "noexec"
        } else {
            "exec"
        });
    let size = flags
        .iter()
        .find_map(|flag| flag.strip_prefix("size="))
        .and_then(|size| {
            if let Some(value) = size.strip_suffix('m') {
                value
                    .parse::<u64>()
                    .ok()
                    .and_then(|value| value.checked_mul(1024 * 1024))
            } else if let Some(value) = size.strip_suffix('k') {
                value
                    .parse::<u64>()
                    .ok()
                    .and_then(|value| value.checked_mul(1024))
            } else {
                size.parse::<u64>().ok()
            }
        });
    has_flags && size == Some(expected)
}

fn verify_container_inspection(
    output: &str,
    image_id: &str,
    project: &str,
    tools: &str,
) -> Result<(), WorkspaceError> {
    let value: serde_json::Value =
        serde_json::from_str(output).map_err(|_| containment_failure("$"))?;
    let container = value
        .as_array()
        .and_then(|items| items.first())
        .ok_or_else(|| containment_failure("$[0]"))?;
    let host = container
        .get("HostConfig")
        .ok_or_else(|| containment_failure("HostConfig"))?;
    let config = container
        .get("Config")
        .ok_or_else(|| containment_failure("Config"))?;
    let image_matches = container
        .get("Image")
        .and_then(|v| v.as_str())
        .is_some_and(|value| value == image_id || image_id.strip_prefix("sha256:") == Some(value));
    require_field(image_matches, "Image")?;
    require_field(
        container.pointer("/State/Status").and_then(|v| v.as_str()) == Some("created"),
        "State.Status",
    )?;
    require_field(
        container
            .pointer("/State/Running")
            .and_then(|v| v.as_bool())
            == Some(false),
        "State.Running",
    )?;
    require_field(
        host.get("Privileged").and_then(|v| v.as_bool()) == Some(false),
        "HostConfig.Privileged",
    )?;
    require_field(
        host.get("AutoRemove").and_then(|v| v.as_bool()) == Some(true),
        "HostConfig.AutoRemove",
    )?;
    require_field(
        host.get("NetworkMode").and_then(|v| v.as_str()) == Some("none"),
        "HostConfig.NetworkMode",
    )?;
    require_field(
        host.get("ReadonlyRootfs").and_then(|v| v.as_bool()) == Some(true),
        "HostConfig.ReadonlyRootfs",
    )?;
    require_field(
        host.get("Memory").and_then(|v| v.as_u64()) == Some(MEMORY_LIMIT),
        "HostConfig.Memory",
    )?;
    require_field(
        host.get("NanoCpus").and_then(|v| v.as_u64()) == Some(CPU_LIMIT_NANOS),
        "HostConfig.NanoCpus",
    )?;
    require_field(
        host.get("CpuQuota").and_then(|v| v.as_u64()) == Some(100_000),
        "HostConfig.CpuQuota",
    )?;
    require_field(
        host.get("CpuPeriod").and_then(|v| v.as_u64()) == Some(100_000),
        "HostConfig.CpuPeriod",
    )?;
    require_field(
        host.get("PidsLimit").and_then(|v| v.as_u64()) == Some(PIDS_LIMIT),
        "HostConfig.PidsLimit",
    )?;
    let expected_caps: BTreeSet<&str> = [
        "CAP_CHOWN",
        "CAP_DAC_OVERRIDE",
        "CAP_FOWNER",
        "CAP_FSETID",
        "CAP_KILL",
        "CAP_NET_BIND_SERVICE",
        "CAP_SETFCAP",
        "CAP_SETGID",
        "CAP_SETPCAP",
        "CAP_SETUID",
        "CAP_SYS_CHROOT",
    ]
    .into_iter()
    .collect();
    let cap_drop = host.get("CapDrop").and_then(|v| v.as_array());
    let actual_caps = cap_drop.map(|values| {
        values
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<BTreeSet<_>>()
    });
    require_field(
        cap_drop.is_some_and(|values| values.len() == expected_caps.len())
            && actual_caps.as_ref() == Some(&expected_caps),
        "HostConfig.CapDrop",
    )?;
    require_field(
        host.get("SecurityOpt")
            .and_then(|v| v.as_array())
            .is_some_and(|values| {
                values
                    .iter()
                    .any(|value| value.as_str() == Some("no-new-privileges"))
            }),
        "HostConfig.SecurityOpt",
    )?;
    require_field(
        host.get("Tmpfs")
            .and_then(|v| v.as_object())
            .and_then(|values| values.get("/tmp"))
            .and_then(|v| v.as_str())
            .is_some_and(tmpfs_is_bounded),
        "HostConfig.Tmpfs[/tmp]",
    )?;
    let mounts = container
        .get("Mounts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| containment_failure("Mounts"))?;
    require_field(mounts.len() == 2, "Mounts.length")?;
    verify_mount(mounts, project, "/workspace")?;
    verify_mount(mounts, tools, "/dakzo-tools")?;
    require_field(
        config.get("Timeout").and_then(|v| v.as_u64()) == Some(90),
        "Config.Timeout",
    )?;
    require_field(
        config.get("User").and_then(|v| v.as_str()) == Some("1000:1000"),
        "Config.User",
    )?;
    require_field(
        config.get("WorkingDir").and_then(|v| v.as_str()) == Some("/workspace"),
        "Config.WorkingDir",
    )?;
    require_field(safe_environment(config), "Config.Env")
}
fn verify_profile_container_inspection(
    output: &str,
    image_id: &str,
    project: &str,
    tools: &str,
    spec: &TestSpec,
) -> Result<(), WorkspaceError> {
    let value: serde_json::Value =
        serde_json::from_str(output).map_err(|_| containment_failure("$"))?;
    let container = value
        .as_array()
        .and_then(|items| items.first())
        .ok_or_else(|| containment_failure("$[0]"))?;
    let host = container
        .get("HostConfig")
        .ok_or_else(|| containment_failure("HostConfig"))?;
    let config = container
        .get("Config")
        .ok_or_else(|| containment_failure("Config"))?;
    let descriptor = profile::descriptor(spec.profile);
    require_field(
        container
            .get("Image")
            .and_then(|v| v.as_str())
            .is_some_and(|value| {
                value == image_id || image_id.strip_prefix("sha256:") == Some(value)
            }),
        "Image",
    )?;
    require_field(
        container.pointer("/State/Status").and_then(|v| v.as_str()) == Some("created"),
        "State.Status",
    )?;
    require_field(
        container
            .pointer("/State/Running")
            .and_then(|v| v.as_bool())
            == Some(false),
        "State.Running",
    )?;
    require_field(
        host.get("Privileged").and_then(|v| v.as_bool()) == Some(false),
        "HostConfig.Privileged",
    )?;
    require_field(
        host.get("AutoRemove").and_then(|v| v.as_bool()) == Some(true),
        "HostConfig.AutoRemove",
    )?;
    require_field(
        host.get("NetworkMode").and_then(|v| v.as_str()) == Some("none"),
        "HostConfig.NetworkMode",
    )?;
    require_field(
        host.get("ReadonlyRootfs").and_then(|v| v.as_bool()) == Some(true),
        "HostConfig.ReadonlyRootfs",
    )?;
    require_field(
        host.get("Memory").and_then(|v| v.as_u64()) == Some(descriptor.memory_limit_bytes),
        "HostConfig.Memory",
    )?;
    require_field(
        host.get("NanoCpus").and_then(|v| v.as_u64()) == Some(2_000_000_000),
        "HostConfig.NanoCpus",
    )?;
    require_field(
        host.get("CpuQuota").and_then(|v| v.as_u64()) == Some(200_000),
        "HostConfig.CpuQuota",
    )?;
    require_field(
        host.get("CpuPeriod").and_then(|v| v.as_u64()) == Some(100_000),
        "HostConfig.CpuPeriod",
    )?;
    require_field(
        host.get("PidsLimit").and_then(|v| v.as_u64()) == Some(descriptor.pids_limit),
        "HostConfig.PidsLimit",
    )?;
    let expected_caps: BTreeSet<&str> = [
        "CAP_CHOWN",
        "CAP_DAC_OVERRIDE",
        "CAP_FOWNER",
        "CAP_FSETID",
        "CAP_KILL",
        "CAP_NET_BIND_SERVICE",
        "CAP_SETFCAP",
        "CAP_SETGID",
        "CAP_SETPCAP",
        "CAP_SETUID",
        "CAP_SYS_CHROOT",
    ]
    .into_iter()
    .collect();
    let cap_drop = host.get("CapDrop").and_then(|v| v.as_array());
    let actual_caps = cap_drop.map(|values| {
        values
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<BTreeSet<_>>()
    });
    require_field(
        cap_drop.is_some_and(|values| values.len() == expected_caps.len())
            && actual_caps.as_ref() == Some(&expected_caps),
        "HostConfig.CapDrop",
    )?;
    require_field(
        host.get("SecurityOpt")
            .and_then(|v| v.as_array())
            .is_some_and(|values| {
                values
                    .iter()
                    .any(|value| value.as_str() == Some("no-new-privileges"))
            }),
        "HostConfig.SecurityOpt",
    )?;
    require_field(
        host.get("Tmpfs")
            .and_then(|v| v.as_object())
            .and_then(|values| values.get("/tmp"))
            .and_then(|v| v.as_str())
            .is_some_and(|value| {
                profile_tmpfs_is_exact(
                    value,
                    descriptor.tmpfs_limit_bytes.min(2_147_483_648),
                    "noexec",
                )
            }),
        "HostConfig.Tmpfs[/tmp]",
    )?;
    require_field(
        host.get("Tmpfs")
            .and_then(|v| v.as_object())
            .and_then(|values| values.get("/dakzo-build"))
            .and_then(|v| v.as_str())
            .is_some_and(|value| {
                profile_tmpfs_is_exact(value, descriptor.tmpfs_limit_bytes, "exec")
            }),
        "HostConfig.Tmpfs[/dakzo-build]",
    )?;
    let mounts = container
        .get("Mounts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| containment_failure("Mounts"))?;
    require_field(mounts.len() == 2, "Mounts.length")?;
    verify_mount(mounts, project, "/workspace")?;
    verify_mount(mounts, tools, "/dakzo-tools")?;
    require_field(
        config.get("Timeout").and_then(|v| v.as_u64())
            == Some(profile_container_timeout(spec.profile)),
        "Config.Timeout",
    )?;
    require_field(
        config.get("User").and_then(|v| v.as_str()) == Some("1000:1000"),
        "Config.User",
    )?;
    require_field(
        config.get("WorkingDir").and_then(|v| v.as_str()) == Some("/tmp"),
        "Config.WorkingDir",
    )?;
    require_field(safe_environment(config), "Config.Env")
}

fn kill_client(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn failed_exit_status() -> ExitStatus {
    #[cfg(windows)]
    {
        use std::os::windows::process::ExitStatusExt;
        ExitStatus::from_raw(1)
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        ExitStatus::from_raw(1 << 8)
    }
}

// The attach process and its pipe readers can hang independently of Podman.
// Only the immutable ID returned by this invocation may be targeted.
fn guarded_attachment<T>(
    id: &str, cancel: &AtomicBool, timeout: Duration,
    attach: impl FnOnce() -> Result<T, WorkspaceError>,
    remove: impl FnOnce(&str) -> Result<(), WorkspaceError> + Send,
) -> Result<T, WorkspaceError> {
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(err("CONTAINER_CREATE_FAILED"));
    }
    let deadline = Instant::now().checked_add(timeout).ok_or_else(|| err("ISOLATED_PROCESS_TIMEOUT"))?;
    thread::scope(|scope| {
        let (done, rx) = std::sync::mpsc::channel::<()>();
        // A scoped thread does not inherit the worker's thread-local recovery
        // binding. Publish uncertainty here even if attach never returns.
        let recovery = RECOVERY.with(|cell| cell.borrow().clone());
        let guard = thread::Builder::new().name("dakzo-container-stop".into()).spawn_scoped(scope, move || {
            loop {
                let reason = if cancel.load(Ordering::Acquire) {
                    "ISOLATED_PROCESS_CANCELLED"
                } else if Instant::now() >= deadline {
                    "ISOLATED_PROCESS_TIMEOUT"
                } else {
                    match rx.recv_timeout(Duration::from_millis(20)) {
                        Ok(()) => return Ok(()),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => "CONTAINER_EXECUTION_FAILED",
                    }
                };
                if let Err(failure) = remove(id) {
                    if let Some(flag) = recovery.as_ref() {
                        flag.store(2, Ordering::Release);
                    }
                    cancel.store(true, Ordering::Release);
                    return Err(failure);
                }
                return Err(err(reason));
            }
        }).map_err(|_| err("CONTAINER_EXECUTION_FAILED"))?;
        let result = if cancel.load(Ordering::Acquire) {
            Err(err("ISOLATED_PROCESS_CANCELLED"))
        } else if Instant::now() >= deadline {
            Err(err("ISOLATED_PROCESS_TIMEOUT"))
        } else { attach() };
        let _ = done.send(());
        guard.join().map_err(|_| {
            refuse_jobs();
            cancel.store(true, Ordering::Release);
            err("CONTAINER_CLEANUP_FAILED")
        })??;
        if cancel.load(Ordering::Acquire) { return Err(err("ISOLATED_PROCESS_CANCELLED")); }
        if Instant::now() >= deadline { return Err(err("ISOLATED_PROCESS_TIMEOUT")); }
        result
    })
}

fn run_attached(
    name: &str,
    cancel: &Arc<AtomicBool>,
    timeout: Duration,
) -> Result<(Captured, bool, bool), WorkspaceError> {
    let mut command = wsl_command(
        "/usr/bin/podman",
        &["start".into(), "--attach".into(), name.into()],
    )?;
    let mut child = command.spawn().map_err(|_| err("CONTAINER_START_FAILED"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| err("CONTAINER_START_FAILED"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| err("CONTAINER_START_FAILED"))?;
    let out_thread = thread::spawn(move || read_bounded(stdout));
    let err_thread = thread::spawn(move || read_bounded(stderr));
    let deadline = Instant::now() + timeout;
    let mut was_cancelled = false;
    let mut timed_out = false;
    let status = loop {
        if cancel.load(Ordering::Acquire) {
            was_cancelled = true;
            kill_client(&mut child);
            break None;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            kill_client(&mut child);
            break None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => thread::sleep(Duration::from_millis(25)),
            Err(_) => {
                kill_client(&mut child);
                return Err(err("CONTAINER_EXECUTION_FAILED"));
            }
        }
    };
    let (stdout, out_overflow) = out_thread.join().unwrap_or_default();
    let (stderr, err_overflow) = err_thread.join().unwrap_or_default();
    Ok((
        Captured {
            status: status.unwrap_or_else(failed_exit_status),
            stdout,
            stderr,
            overflow: out_overflow || err_overflow,
        },
        was_cancelled,
        timed_out,
    ))
}

fn valid_uuid(s:&str)->bool {
    Uuid::parse_str(s).is_ok_and(|v|v.get_version_num()==4 && v.to_string()==s)
}
fn installation(base:&Path,initialize:bool)->Result<String,WorkspaceError>{
    let file=base.join("installation.id");
    if initialize && matches!(fs::symlink_metadata(&file),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        fs::create_dir_all(base).map_err(|_|err("INSTALLATION_UNKNOWN"))?;
        let temp=base.join(format!(".install-{}",Uuid::new_v4()));
        write_new(&temp,Uuid::new_v4().to_string().as_bytes())?;
        let linked=fs::hard_link(&temp,&file);
        let _=fs::remove_file(&temp);
        if let Err(e)=linked {if e.kind()!=std::io::ErrorKind::AlreadyExists{return Err(err("INSTALLATION_UNKNOWN"))}}
    }
    let meta=fs::symlink_metadata(&file).map_err(|_|err("INSTALLATION_UNKNOWN"))?;
    if !meta.is_file() || meta.len()!=36 {return Err(err("INSTALLATION_UNKNOWN"))}
    let s=fs::read_to_string(file).map_err(|_|err("INSTALLATION_UNKNOWN"))?;
    if !valid_uuid(&s){return Err(err("INSTALLATION_UNKNOWN"))}
    Ok(s)
}
fn full_id(id:&str)->bool {
    id.len()==64 && id.bytes().all(|b|b.is_ascii_hexdigit())
}
fn matches_owner(row:&serde_json::Value,id:&str,install:&str)->bool{
    let labels=&row["Config"]["Labels"];
    full_id(id) && valid_uuid(install) && row["Id"].as_str()==Some(id)
        && labels["io.dakzo.owner"]=="development"
        && labels["io.dakzo.install"].as_str()==Some(install)
        && labels["io.dakzo.run"].as_str().is_some_and(valid_uuid)
}
fn owned_ids(install:&str)->Result<Vec<String>,WorkspaceError>{
    let raw=podman_output(&["ps".into(),"--all".into(),"--no-trunc".into(),
        "--filter=label=io.dakzo.owner=development".into(),
        format!("--filter=label=io.dakzo.install={install}"),
        "--format=json".into()],"RECOVERY_LIST_FAILED")?;
    let rows:Vec<serde_json::Value>=serde_json::from_str(&raw).map_err(|_|err("RECOVERY_LIST_FAILED"))?;
    if rows.len()>128 {return Err(err("RECOVERY_LIST_FAILED"))}
    rows.iter().map(|row|row["Id"].as_str().filter(|s|full_id(s))
        .map(str::to_owned).ok_or_else(||err("RECOVERY_LIST_FAILED"))).collect()
}
fn sweep(ids:&[String],mut remove:impl FnMut(&str)->bool)->Vec<String>{
    ids.iter().filter(|id|!remove(id)).cloned().collect()
}
fn remove_owned(id:&str,install:&str,execution:Option<(&str,&str)>)->Result<(),WorkspaceError>{
    let raw=match podman_output(&["container".into(),"inspect".into(),id.into()],"RECOVERY_INSPECT_FAILED"){
        Ok(raw)=>raw,
        Err(error)=>{
            let check=wsl_capture("/usr/bin/podman",&["container".into(),"exists".into(),id.into()])?;
            if container_absent(check.status.code()){return Ok(())}
            return Err(error)
        }
    };
    let rows:Vec<serde_json::Value>=serde_json::from_str(&raw).map_err(|_|err("RECOVERY_INSPECT_FAILED"))?;
    if rows.len()!=1 || !matches_owner(&rows[0],id,install){return Err(err("RECOVERY_OWNER_MISMATCH"))}
    if let Some((run,exec))=execution {
        let labels=&rows[0]["Config"]["Labels"];
        if labels["io.dakzo.run"]!=run || labels["io.dakzo.exec"]!=exec{return Err(err("RECOVERY_OWNER_MISMATCH"))}
    }
    cleanup_container(id)
}
// Only run under the single controller startup reservation, before jobs.
pub(super) fn recover_owned(base:&Path)->Result<Vec<String>,WorkspaceError>{
    if checked_output("/usr/bin/id",&["-un".into()],"ROOTLESS_PODMAN_NOT_VERIFIED")?.trim()!=WSL_USER
        || podman_output(&["--version".into()],"PODMAN_UNAVAILABLE")?.trim()!=PODMAN_VERSION {
        return Err(err("ROOTLESS_PODMAN_NOT_VERIFIED"));
    }
    let install=installation(base,true)?;
    verify_rootless_info(&podman_output(&["info".into(),"--format=json".into()],"PODMAN_UNAVAILABLE")?)?;
    let ids=owned_ids(&install)?;
    let failed=sweep(&ids,|id|remove_owned(id,&install,None).is_ok());
    if !failed.is_empty(){return Err(diagnostic("CONTAINER_CLEANUP_FAILED",&failed.join(", ")))}
    if installation(base,false)?!=install || !owned_ids(&install)?.is_empty(){return Err(err("CONTAINER_CLEANUP_FAILED"))}
    let mut notices=staging_op("recover",&install,"","")?.lines()
        .map(|id|format!("Unverified staging folder retained: {id}")).collect::<Vec<_>>();
    let labelled=podman_output(&["ps".into(),"--all".into(),"--no-trunc".into(),
        "--filter=label=io.dakzo.owner=development".into(),"--format=json".into()],"RECOVERY_LIST_FAILED")?;
    let labelled:Vec<serde_json::Value>=serde_json::from_str(&labelled).map_err(|_|err("RECOVERY_LIST_FAILED"))?;
    for row in labelled {
        let id=row["Id"].as_str().filter(|s|full_id(s)).ok_or_else(||err("RECOVERY_LIST_FAILED"))?;
        if row["Labels"]["io.dakzo.install"].as_str()==Some(install.as_str()){return Err(err("CONTAINER_CLEANUP_FAILED"))}
        notices.push(format!("Other or unknown installation retained: {id}"));
    }
    // Name alone is never authority to remove a pre-label container.
    let raw=podman_output(&["ps".into(),"--all".into(),"--no-trunc".into(),
        "--filter=name=^dakzo-test-".into(),"--format=json".into()],"RECOVERY_LIST_FAILED")?;
    let rows:Vec<serde_json::Value>=serde_json::from_str(&raw).map_err(|_|err("RECOVERY_LIST_FAILED"))?;
    let legacy:Vec<String>=rows.iter().filter(|r|r["Labels"]["io.dakzo.owner"].is_null()).map(|r|
        r["Id"].as_str().filter(|s|full_id(s)).map(str::to_owned)
            .ok_or_else(||err("RECOVERY_LIST_FAILED"))).collect::<Result<_,_>>()?;
    notices.extend(legacy.into_iter().map(|id|format!("Unlabelled container retained: {id}")));
    Ok(notices)
}

fn cleanup_container(name: &str) -> Result<(), WorkspaceError> {
    let removed = wsl_capture(
        "/usr/bin/podman",
        &[
            "rm".into(),
            "--ignore".into(),
            "--force".into(),
            "--time=0".into(),
            name.into(),
        ],
    )?;
    if !removed.status.success() {
        return Err(diagnostic(
            "CONTAINER_CLEANUP_FAILED",
            &String::from_utf8_lossy(&removed.stderr),
        ));
    }
    let exists = wsl_capture(
        "/usr/bin/podman",
        &["container".into(), "exists".into(), name.into()],
    )?;
    if !container_absent(exists.status.code()) {
        return Err(diagnostic(
            "CONTAINER_CLEANUP_FAILED",
            &format!(
                "podman container exists returned {:?}: {}",
                exists.status.code(),
                String::from_utf8_lossy(&exists.stderr)
            ),
        ));
    }
    Ok(())
}

fn container_absent(exit_code: Option<i32>) -> bool {
    exit_code == Some(1)
}

// The verifier runs on the development worker. Mark uncertainty here,
// before cancellation or report conversion can mask an isolation error.
thread_local! {
    static RECOVERY:std::cell::RefCell<Option<Arc<std::sync::atomic::AtomicU8>>> = std::cell::RefCell::new(None);
}
pub(super) fn bind_recovery(flag:Arc<std::sync::atomic::AtomicU8>){
    RECOVERY.with(|cell|*cell.borrow_mut()=Some(flag));
}
fn refuse_jobs(){
    RECOVERY.with(|cell|if let Some(flag)=cell.borrow().as_ref(){flag.store(2,Ordering::Release)});
}
fn execute_container(
    staged: &LinuxStage,
    image: &ImageIdentity,
    _name: &str,
    create_args: Vec<String>,
    inspection_evidence: &Path,
    stdout_evidence: &Path,
    stderr_evidence: &Path,
    cancel: &Arc<AtomicBool>,
    timeout: Duration,
    spec: Option<&TestSpec>,
) -> Result<ContainerExecution, WorkspaceError> {
    if cancel.load(Ordering::Acquire) { return Err(err("ISOLATED_PROCESS_CANCELLED")); }
    if RECOVERY.with(|cell| cell.borrow().as_ref().is_some_and(|flag| flag.load(Ordering::Acquire) != 1)) {
        return Err(err("CONTAINER_RECOVERY_FAILED"));
    }
    if !matches!(owned_ids(&staged.install),Ok(ids) if ids.is_empty()){
        refuse_jobs();
        return Err(err("CONTAINER_RECOVERY_FAILED"));
    }
    let exec=create_args.iter().find_map(|a|a.strip_prefix("--label=io.dakzo.exec="))
        .filter(|v|valid_uuid(v)).ok_or_else(||err("CONTAINER_CREATE_FAILED"))?;
    // The ownership query may block long enough for a concurrent stop.
    if cancel.load(Ordering::Acquire) { return Err(err("ISOLATED_PROCESS_CANCELLED")); }
    let created=match podman_output(&create_args,"CONTAINER_CREATE_FAILED"){
        Ok(value) if full_id(value.trim())=>value,
        _=>{
            refuse_jobs();
            // Even repeated empty lists cannot disprove a late WSL create.
            let until=Instant::now()+Duration::from_secs(4);
            while Instant::now()<until {
                let Ok(ids)=owned_ids(&staged.install) else {break};
                for id in ids {
                    if Instant::now()>=until {break}
                    let _=remove_owned(&id,&staged.install,Some((&staged.run,exec)));
                }
                thread::sleep(Duration::from_millis(250));
            }
            return Err(err("CONTAINER_CREATE_UNRESOLVED"));
        }
    };
    let id = created.trim();
    let result = (|| {
        let inspection = podman_output(
            &["container".into(), "inspect".into(), id.into()],
            "CONTAINMENT_NOT_VERIFIED",
        )?;
        write_new(inspection_evidence, inspection.as_bytes())?;
        if let Some(spec) = spec {
            verify_profile_container_inspection(
                &inspection,
                &image.id,
                &staged.project,
                &staged.tools,
                spec,
            )?
        } else {
            verify_container_inspection(&inspection, &image.id, &staged.project, &staged.tools)?
        }
        guarded_attachment(id, cancel, timeout, || run_attached(id, cancel, timeout), cleanup_container)
    })();
    let evidence_result = match &result {
        Ok((captured, _, _)) => write_new(stdout_evidence, &captured.stdout)
            .and_then(|_| write_new(stderr_evidence, &captured.stderr)),
        Err(_) => Ok(()),
    };
    cleanup_container(id).map_err(|e|{refuse_jobs();e})?;
    evidence_result?;
    let (captured, was_cancelled, timed_out) = result?;
    if was_cancelled {
        return Err(err("ISOLATED_PROCESS_CANCELLED"));
    }
    if timed_out {
        return Err(err("ISOLATED_PROCESS_TIMEOUT"));
    }
    if captured.overflow {
        return Err(err("ISOLATION_OUTPUT_LIMIT"));
    }
    let exit_code = captured
        .status
        .code()
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| err("CONTAINER_EXECUTION_FAILED"))?;
    Ok(ContainerExecution {
        exit_code,
        stdout: String::from_utf8(captured.stdout).map_err(|_| err("TEST_EVIDENCE_REJECTED"))?,
        stderr: String::from_utf8(captured.stderr).map_err(|_| err("TEST_EVIDENCE_REJECTED"))?,
        cleanup_verified: true,
    })
}

fn preflight_failure(field: &str) -> WorkspaceError {
    WorkspaceError::with_diagnostic(
        "CONTAINMENT_RUNTIME_PREFLIGHT_FAILED",
        format!("Runtime containment validation failed: {field}"),
    )
}

fn parse_preflight(output: &str) -> Result<(), WorkspaceError> {
    let record: PreflightRecord =
        serde_json::from_str(output.trim()).map_err(|_| preflight_failure("$"))?;
    require_preflight(record.schema == 2, "schema")?;
    require_preflight(record.node == NODE_VERSION, "node")?;
    require_preflight(record.uid == 1000, "uid")?;
    require_preflight(record.project.outcome == "denied", "project.outcome")?;
    require_preflight(
        matches!(
            record.project.error.as_deref(),
            Some("EACCES" | "EPERM" | "EROFS")
        ),
        "project.error",
    )?;
    require_preflight(record.temp.outcome == "created", "temp.outcome")?;
    require_preflight(record.temp.error.is_none(), "temp.error")?;
    require_preflight(
        record.capabilities.inheritable == "0000000000000000",
        "capabilities.inheritable",
    )?;
    require_preflight(
        record.capabilities.permitted == "0000000000000000",
        "capabilities.permitted",
    )?;
    require_preflight(
        record.capabilities.effective == "0000000000000000",
        "capabilities.effective",
    )?;
    require_preflight(
        record.capabilities.bounding == "0000000000000000",
        "capabilities.bounding",
    )?;
    require_preflight(
        record.capabilities.ambient == "0000000000000000",
        "capabilities.ambient",
    )?;
    require_preflight(record.no_new_privs == "1", "noNewPrivs")?;
    require_preflight(
        record.limits.memory == MEMORY_LIMIT.to_string(),
        "limits.memory",
    )?;
    require_preflight(record.limits.cpu_quota == "100000", "limits.cpuQuota")?;
    require_preflight(record.limits.cpu_period == "100000", "limits.cpuPeriod")?;
    require_preflight(record.limits.pids == PIDS_LIMIT.to_string(), "limits.pids")
}

fn require_preflight(condition: bool, field: &str) -> Result<(), WorkspaceError> {
    if condition {
        Ok(())
    } else {
        Err(preflight_failure(field))
    }
}

fn parse_profile_preflight(output: &str, spec: &TestSpec) -> Result<(), WorkspaceError> {
    let record: PreflightRecord =
        serde_json::from_str(output.trim()).map_err(|_| preflight_failure("$"))?;
    let descriptor = profile::descriptor(spec.profile);
    require_preflight(record.schema == 2, "schema")?;
    require_preflight(record.node == NODE_VERSION, "node")?;
    require_preflight(record.uid == 1000, "uid")?;
    require_preflight(record.project.outcome == "denied", "project.outcome")?;
    require_preflight(
        matches!(
            record.project.error.as_deref(),
            Some("EACCES" | "EPERM" | "EROFS")
        ),
        "project.error",
    )?;
    require_preflight(
        record.temp.outcome == "created" && record.temp.error.is_none(),
        "temp",
    )?;
    for (value, field) in [
        (&record.capabilities.inheritable, "capabilities.inheritable"),
        (&record.capabilities.permitted, "capabilities.permitted"),
        (&record.capabilities.effective, "capabilities.effective"),
        (&record.capabilities.bounding, "capabilities.bounding"),
        (&record.capabilities.ambient, "capabilities.ambient"),
    ] {
        require_preflight(value == "0000000000000000", field)?
    }
    require_preflight(record.no_new_privs == "1", "noNewPrivs")?;
    require_preflight(
        record.limits.memory == descriptor.memory_limit_bytes.to_string(),
        "limits.memory",
    )?;
    require_preflight(
        record.limits.cpu_quota == "200000" && record.limits.cpu_period == "100000",
        "limits.cpu",
    )?;
    require_preflight(
        record.limits.pids == descriptor.pids_limit.to_string(),
        "limits.pids",
    )
}

fn parse_evidence(output: &str, exit_code: u32) -> Result<TestEvidence, WorkspaceError> {
    let mut summaries = Vec::new();
    let mut pass_events = 0u32;
    let mut fail_events = 0u32;
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        let value: serde_json::Value =
            serde_json::from_str(line).map_err(|_| err("TEST_EVIDENCE_REJECTED"))?;
        match value.get("type").and_then(|v| v.as_str()) {
            Some("test:summary") => summaries.push(value),
            Some("test:pass") | Some("test:fail") => {
                if value.pointer("/data/details/type").and_then(|v| v.as_str()) != Some("test")
                    || value
                        .pointer("/data/file")
                        .and_then(|v| v.as_str())
                        .is_none()
                    || value
                        .pointer("/data/line")
                        .and_then(|v| v.as_u64())
                        .is_none()
                {
                    return Err(err("TEST_EVIDENCE_REJECTED"));
                }
                if value["type"] == "test:pass" {
                    pass_events += 1
                } else {
                    fail_events += 1
                }
            }
            _ => return Err(err("TEST_EVIDENCE_REJECTED")),
        }
    }
    if summaries.len() != 1 {
        return Err(err("TEST_EVIDENCE_REJECTED"));
    }
    let counts = &summaries[0]["data"]["counts"];
    let number = |name: &str| {
        counts[name]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))
    };
    let evidence = TestEvidence {
        tests: number("tests")?,
        passed: number("passed")?,
        failed: number("failed")?,
        skipped: number("skipped")?,
        todo: number("todo")?,
        cancelled: number("cancelled")?,
        exit_code,
    };
    if evidence.tests == 0
        || evidence.skipped != 0
        || evidence.todo != 0
        || evidence.cancelled != 0
        || evidence.passed + evidence.failed != evidence.tests
        || pass_events != evidence.passed
        || fail_events != evidence.failed
    {
        return Err(err("TEST_EVIDENCE_REJECTED"));
    }
    if (exit_code == 0) != (evidence.failed == 0) {
        return Err(err("TEST_EVIDENCE_REJECTED"));
    }
    Ok(evidence)
}

fn count_before(line: &str, label: &str) -> Option<u32> {
    let position = line.find(label)?;
    line[..position]
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|value| !value.is_empty())
        .next_back()?
        .parse()
        .ok()
}
fn node_summary_count(output: &str, label: &str) -> Option<u32> {
    output.lines().rev().find_map(|line| {
        let line = line.trim();
        let line = line
            .strip_prefix("# ")
            .or_else(|| line.strip_prefix("ℹ "))?;
        line.strip_prefix(label)?.trim().parse::<u32>().ok()
    })
}
fn parse_node_summary(output: &str, exit_code: u32) -> Result<TestEvidence, WorkspaceError> {
    let tests = node_summary_count(output, "tests").ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
    let passed = node_summary_count(output, "pass").ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
    let failed = node_summary_count(output, "fail").ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
    let skipped = node_summary_count(output, "skipped").unwrap_or(0);
    let todo = node_summary_count(output, "todo").unwrap_or(0);
    let cancelled = node_summary_count(output, "cancelled").unwrap_or(0);
    if tests == 0
        || skipped != 0
        || todo != 0
        || cancelled != 0
        || passed.checked_add(failed) != Some(tests)
        || (exit_code == 0) != (failed == 0)
    {
        return Err(err("TEST_EVIDENCE_REJECTED"));
    }
    Ok(TestEvidence {
        tests,
        passed,
        failed,
        skipped,
        todo,
        cancelled,
        exit_code,
    })
}
fn parse_profile_evidence(
    profile: profile::VerificationProfile,
    output: &str,
    exit_code: u32,
) -> Result<TestEvidence, WorkspaceError> {
    if profile == profile::VerificationProfile::Node {
        return parse_evidence(output, exit_code);
    }
    let (passed, failed, skipped) = if matches!(
        profile,
        profile::VerificationProfile::Cargo | profile::VerificationProfile::Tauri
    ) {
        let mut totals = (0u32, 0u32, 0u32);
        let mut summaries = 0u32;
        for line in output.lines().filter(|line| line.contains("test result:")) {
            let line_passed =
                count_before(line, " passed").ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
            let line_failed =
                count_before(line, " failed").ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
            let line_ignored = count_before(line, " ignored").unwrap_or(0);
            totals.0 = totals
                .0
                .checked_add(line_passed)
                .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
            totals.1 = totals
                .1
                .checked_add(line_failed)
                .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
            totals.2 = totals
                .2
                .checked_add(line_ignored)
                .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
            summaries = summaries
                .checked_add(1)
                .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
        }
        if summaries == 0 {
            return Err(err("TEST_EVIDENCE_REJECTED"));
        }
        totals
    } else {
        let line = output
            .lines()
            .rev()
            .find(|line| {
                line.trim_start().starts_with("Tests ") || line.trim_start().starts_with("Tests:")
            })
            .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
        (
            count_before(line, " passed").unwrap_or(0),
            count_before(line, " failed").unwrap_or(0),
            count_before(line, " skipped").unwrap_or(0),
        )
    };
    let tests = passed
        .checked_add(failed)
        .and_then(|value| value.checked_add(skipped))
        .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
    let ignored_are_expected = matches!(
        profile,
        profile::VerificationProfile::Cargo | profile::VerificationProfile::Tauri
    );
    if tests == 0 || (!ignored_are_expected && skipped != 0) || (exit_code == 0) != (failed == 0) {
        return Err(err("TEST_EVIDENCE_REJECTED"));
    }
    Ok(TestEvidence {
        tests,
        passed,
        failed,
        skipped,
        todo: 0,
        cancelled: 0,
        exit_code,
    })
}

fn command_markers(output: &str, spec: &TestSpec) -> Result<usize, WorkspaceError> {
    let mut count = 0usize;
    for line in output.lines() {
        if !line.starts_with("DAKZO_FIXED_COMMAND ") {
            continue;
        }
        let Some(command) = spec.commands.get(count) else {
            return Err(err("TEST_EVIDENCE_REJECTED"));
        };
        let expected = format!(
            "DAKZO_FIXED_COMMAND {}/{} {}",
            count + 1,
            spec.commands.len(),
            serde_json::to_string(command).map_err(|_| err("TEST_EVIDENCE_REJECTED"))?
        );
        if line.trim_end_matches('\r') != expected {
            return Err(err("TEST_EVIDENCE_REJECTED"));
        }
        count += 1;
    }
    Ok(count)
}

fn without_command_markers(output: &str) -> String {
    output
        .lines()
        .filter(|line| !line.starts_with("DAKZO_FIXED_COMMAND "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_test_command(command: &[String]) -> bool {
    match command.first().map(String::as_str) {
        Some("node") => command.iter().any(|value| value == "--test"),
        Some("npm") => command.get(1).is_some_and(|value| value == "test"),
        Some("cargo") => {
            command.get(1).is_some_and(|value| value == "test")
                && !command.iter().any(|value| value == "--no-run")
        }
        _ => false,
    }
}

fn parse_command_test_evidence(
    verification_profile: profile::VerificationProfile,
    command: &[String],
    output: &str,
    exit_code: u32,
) -> Result<TestEvidence, WorkspaceError> {
    if command.first().is_some_and(|value| value == "cargo") {
        parse_profile_evidence(profile::VerificationProfile::Cargo, output, exit_code)
    } else {
        parse_evidence(output, exit_code)
            .or_else(|_| parse_node_summary(output, exit_code))
            .or_else(|_| parse_profile_evidence(verification_profile, output, exit_code))
    }
}

fn execution_failure(output: &str, command: Option<&[String]>) -> WorkspaceError {
    let lower = output.to_ascii_lowercase();
    if output.contains("DAKZO_BUILD_INPUT_ERROR ") {
        let code = if output.contains("\"reason\":\"missing\"") {
            "VERIFICATION_MANIFEST_MISSING"
        } else if output.contains("\"reason\":\"structure\"")
            || output.contains("\"reason\":\"unreadable\"")
            || output.contains("\"reason\":\"not-regular-file\"")
        {
            "VERIFICATION_MANIFEST_INVALID"
        } else {
            "VERIFICATION_MANIFEST_CHANGED"
        };
        return diagnostic(code, output);
    }
    if lower.contains("eacces")
        || lower.contains("permission denied")
        || lower.contains("operation not permitted")
    {
        return diagnostic("VERIFICATION_PERMISSION_FAILED", output);
    }
    if lower.contains("offline")
        && (lower.contains("not found")
            || lower.contains("no matching package")
            || lower.contains("failed to download")
            || lower.contains("could not resolve"))
    {
        return diagnostic("VERIFICATION_DEPENDENCY_FAILED", output);
    }
    if command.is_some_and(|command| {
        command.first().is_some_and(|value| value == "npm")
            && command.get(1).is_some_and(|value| value == "ci")
    }) {
        return diagnostic("VERIFICATION_DEPENDENCY_FAILED", output);
    }
    if command.is_some_and(|command| {
        command.iter().any(|value| value == "--no-run")
            || (command.first().is_some_and(|value| value == "npm")
                && command.get(1).is_some_and(|value| value == "run")
                && command.get(2).is_some_and(|value| value == "build"))
    }) || lower.contains("could not compile")
        || lower.contains("failed to compile")
    {
        return diagnostic("VERIFICATION_COMPILATION_FAILED", output);
    }
    diagnostic("VERIFICATION_INFRASTRUCTURE_FAILED", output)
}

fn authoritative_profile_evidence(
    spec: &TestSpec,
    output: &str,
    exit_code: u32,
) -> Result<TestEvidence, WorkspaceError> {
    let started = command_markers(output, spec)?;
    let clean = without_command_markers(output);
    let command = started
        .checked_sub(1)
        .and_then(|index| spec.commands.get(index));
    if exit_code != 0 {
        if let Some(command) = command.filter(|command| is_test_command(command)) {
            if let Ok(evidence) =
                parse_command_test_evidence(spec.profile, command, &clean, exit_code)
            {
                return Ok(evidence);
            }
        }
        return Err(execution_failure(&clean, command.map(Vec::as_slice)));
    }
    if started != spec.commands.len() {
        return Err(execution_failure(&clean, command.map(Vec::as_slice)));
    }
    let final_command = spec
        .commands
        .last()
        .filter(|command| is_test_command(command))
        .ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
    parse_command_test_evidence(spec.profile, final_command, &clean, exit_code)
}

/// What the commands of a technology adapter did in the verified sandbox.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct AdapterRun { pub exit_code: u32, pub output: String, pub commands: Vec<Vec<String>>, pub image: String }
/// Exactly the verified arguments of a normal test run; only the list of
/// commands inside the container is another one. The arguments are built from
/// the unchanged fixed contract first, so nothing of the containment differs.
fn adapter_podman_create_args(
    name: &str,
    staged: &LinuxStage,
    image: &ImageIdentity,
    spec: &TestSpec,
    commands: &[Vec<String>],
) -> Result<Vec<String>, WorkspaceError> {
    if commands.is_empty()
        || commands.iter().any(|command| {
            !command.first().is_some_and(|program| {
                matches!(program.as_str(), "node" | "npm" | "npx" | "cargo" | "python" | "python3")
            }) || command.iter().any(|word| word.is_empty() || word.contains('\0'))
        })
    {
        return Err(err("FIXED_COMMAND_REJECTED"));
    }
    let mut args = profile_podman_create_args(name, staged, image, spec)?;
    let last = args.last_mut().ok_or_else(|| err("FIXED_COMMAND_REJECTED"))?;
    if *last != serde_json::to_string(&spec.commands).map_err(|_| err("FIXED_COMMAND_REJECTED"))? {
        return Err(err("FIXED_COMMAND_REJECTED"));
    }
    *last = serde_json::to_string(commands).map_err(|_| err("FIXED_COMMAND_REJECTED"))?;
    Ok(args)
}
/// Packages come only from the cache inside the image, as in a normal run.
fn adapter_commands(spec: &TestSpec, wanted: &[Vec<String>]) -> Vec<Vec<String>> {
    let setup = spec.commands.iter().filter(|c| c.starts_with(&["npm".to_owned(), "ci".to_owned()])).cloned();
    setup.chain(wanted.iter().cloned()).collect()
}
pub(crate) fn run_adapter(
    run_root: &Path,
    workspace: &Path,
    staged: &Staged,
    spec: &TestSpec,
    wanted: &[Vec<String>],
    cancel: &Arc<AtomicBool>,
) -> Result<AdapterRun, WorkspaceError> {
    if spec.files.is_empty()
        || staged.profile != spec.profile
        || staged.image_reference != spec.image_reference
    {
        return Err(err("VERIFICATION_PROFILE_REJECTED"));
    }
    let deadline = Instant::now() + Duration::from_secs(profile_container_timeout(spec.profile));
    let probe = workspace.join(&spec.source_probe);
    let source_root = source_root_for_profile(&probe, spec.profile)?;
    let build_inputs = workspace::validated_build_inputs(source_root, spec.profile, "original-source-pre-verification")
        .map_err(verification_build_input_error)?;
    let evidence_root = run_root.join("execution-evidence");
    fs::create_dir_all(&evidence_root).map_err(|_| err("ISOLATION_SETUP_FAILED"))?;
    let linux = stage_snapshot(run_root, workspace, Some((spec.profile, &build_inputs)), cancel, deadline)?;
    let mut actual = spec.clone();
    actual.commands = adapter_commands(spec, wanted);
    let result = (|| {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(err("ISOLATED_PROCESS_TIMEOUT"));
        }
        let name = format!("dakzo-adapter-{}", Uuid::new_v4().simple());
        let args = adapter_podman_create_args(&name, &linux, &staged.runtime.image, spec, &actual.commands)?;
        let execution = execute_container(
            &linux,
            &staged.runtime.image,
            &name,
            args,
            &evidence_root.join("adapter.inspect.json"),
            &evidence_root.join("adapter.stdout"),
            &evidence_root.join("adapter.stderr"),
            cancel,
            remaining,
            Some(spec),
        )?;
        let (preflight, stdout) = execution
            .stdout
            .split_once('\n')
            .unwrap_or((execution.stdout.as_str(), ""));
        parse_profile_preflight(preflight, spec)?;
        // Every command that ran is named in the output. Success counts only
        // if all of them did; without any, the wrapper itself refused.
        let started = command_markers(stdout, &actual)?;
        if started == 0 || execution.exit_code == 0 && started != actual.commands.len() {
            return Err(err("TEST_EVIDENCE_REJECTED"));
        }
        if execution.exit_code == 25 {
            return Err(err("SANDBOX_TOOL_DID_NOT_START"));
        }
        Ok(AdapterRun {
            exit_code: execution.exit_code,
            output: format!("{stdout}\n{}", execution.stderr),
            commands: actual.commands.clone(),
            image: staged.image_reference.clone(),
        })
    })();
    cleanup_linux_root(&linux.root, &linux.install)?;
    result
}
pub(crate) fn run_profile_test(
    run_root: &Path,
    workspace: &Path,
    staged: &Staged,
    spec: &TestSpec,
    source_probe: &Path,
    cancel: &Arc<AtomicBool>,
    timeout: Duration,
    sequence: u8,
) -> Result<TestResult, WorkspaceError> {
    if spec.files.is_empty()
        || spec.commands.is_empty()
        || staged.profile != spec.profile
        || staged.image_reference != spec.image_reference
    {
        return Err(err("VERIFICATION_PROFILE_REJECTED"));
    }
    let descriptor = profile::descriptor(spec.profile);
    let evidence_root = run_root.join("execution-evidence");
    fs::create_dir_all(&evidence_root).map_err(|_| err("ISOLATION_SETUP_FAILED"))?;
    let deadline = Instant::now() + timeout;
    let source_root = source_root_for_profile(source_probe, spec.profile)?;
    let build_inputs = workspace::validated_build_inputs(
        source_root,
        spec.profile,
        "original-source-pre-verification",
    )
    .map_err(verification_build_input_error)?;
    let linux = stage_snapshot(
        run_root,
        workspace,
        Some((spec.profile, &build_inputs)),
        cancel,
        deadline,
    )?;
    write_json(
        &evidence_root.join(format!("test-{sequence}.build-inputs.json")),
        &linux.build_inputs,
    )?;
    let mut output = String::new();
    let mut final_evidence = None;
    let mut cleanup_verified = false;
    let result = (|| {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(err("ISOLATED_PROCESS_TIMEOUT"));
        }
        let suffix = Uuid::new_v4().simple().to_string();
        let name = format!("dakzo-test-{sequence}-{suffix}");
        let args = profile_podman_create_args(&name, &linux, &staged.runtime.image, spec)?;
        let execution = execute_container(
            &linux,
            &staged.runtime.image,
            &name,
            args,
            &evidence_root.join(format!("test-{sequence}.inspect.json")),
            &evidence_root.join(format!("test-{sequence}.stdout")),
            &evidence_root.join(format!("test-{sequence}.stderr")),
            cancel,
            remaining,
            Some(spec),
        )?;
        cleanup_verified = execution.cleanup_verified;
        let (preflight, stdout) = execution
            .stdout
            .split_once('\n')
            .unwrap_or((execution.stdout.as_str(), ""));
        write_new(
            &evidence_root.join(format!("test-{sequence}.preflight.json")),
            preflight.trim_end_matches('\r').as_bytes(),
        )?;
        parse_profile_preflight(preflight, spec)?;
        output = format!("{stdout}\n{}", execution.stderr);
        final_evidence = Some(authoritative_profile_evidence(
            spec,
            &output,
            execution.exit_code,
        )?);
        Ok(())
    })();
    let cleanup = cleanup_linux_root(&linux.root,&linux.install);
    if let Err(error) = cleanup {
        return Err(error);
    }
    result?;
    let evidence = final_evidence.ok_or_else(|| err("TEST_EVIDENCE_REJECTED"))?;
    write_json(
        &evidence_root.join(format!("test-{sequence}.containment.json")),
        &ExecutionDiagnostic {
            schema: 1,
            label: match sequence {
                0 => "baseline",
                1 => "candidate",
                _ => "repair",
            },
            image_id: &staged.runtime.image.id,
            image_digest: &staged.runtime.image.digest,
            rootless: true,
            linux_staging: true,
            read_only_rootfs: true,
            read_only_project: true,
            writable_tmpfs: true,
            network_disabled: true,
            capabilities_dropped: true,
            no_new_privileges: true,
            environment_sanitized: true,
            memory_limit_bytes: descriptor.memory_limit_bytes,
            cpu_limit_nanos: 2_000_000_000,
            pids_limit: descriptor.pids_limit,
            container_cleanup_verified: cleanup_verified,
            linux_stage_cleanup_verified: true,
        },
    )?;
    if let Some(notice) = descriptor.linux_platform_notice {
        output.push_str("\nPLATFORM LIMITATION: ");
        output.push_str(notice)
    }
    let isolation = IsolationEvidence {
        mechanism: "Rootless Podman in WSL 2".into(),
        wsl_distribution: WSL_DISTRIBUTION.into(),
        linux_user: WSL_USER.into(),
        podman_version: staged.runtime.podman_version.clone(),
        rootless: true,
        image_reference: spec.image_reference.clone(),
        image_id: staged.runtime.image.id.clone(),
        image_digest: staged.runtime.image.digest.clone(),
        node_version: NODE_VERSION.into(),
        project_staged_in_linux: true,
        project_read_only: true,
        tests_read_only: true,
        writable_tmpfs: true,
        network_disabled: true,
        capabilities_dropped: true,
        no_new_privileges: true,
        environment_sanitized: true,
        memory_limit_bytes: descriptor.memory_limit_bytes,
        cpu_limit_nanos: 2_000_000_000,
        pids_limit: descriptor.pids_limit,
        container_cleanup_verified: cleanup_verified,
        linux_stage_cleanup_verified: true,
    };
    Ok(TestResult {
        passed: evidence.failed == 0,
        cancelled: false,
        timed_out: false,
        output,
        evidence,
        isolation,
    })
}

pub(crate) fn run_node_test(
    run_root: &Path,
    workspace: &Path,
    staged: &Staged,
    files: &[TestFile],
    _source_probe: &Path,
    cancel: &Arc<AtomicBool>,
    timeout: Duration,
    sequence: u8,
) -> Result<TestResult, WorkspaceError> {
    if files.is_empty() {
        return Err(err("TEST_SUITE_EMPTY"));
    }
    let tests: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
    for test in &tests {
        safe_relative(test)?;
    }
    let evidence_root = run_root.join("execution-evidence");
    fs::create_dir_all(&evidence_root).map_err(|_| err("ISOLATION_SETUP_FAILED"))?;
    let deadline = Instant::now() + timeout;
    let linux = stage_snapshot(run_root, workspace, None, cancel, deadline)?;
    let suffix = Uuid::new_v4().simple().to_string();
    let test_name = format!("dakzo-test-{sequence}-{suffix}");
    let result = (|| {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(err("ISOLATED_PROCESS_TIMEOUT"));
        }
        let args = podman_create_args(&test_name, &linux, &staged.runtime.image, &tests)?;
        execute_container(
            &linux,
            &staged.runtime.image,
            &test_name,
            args,
            &evidence_root.join(format!("test-{sequence}.inspect.json")),
            &evidence_root.join(format!("test-{sequence}.stdout")),
            &evidence_root.join(format!("test-{sequence}.stderr")),
            cancel,
            remaining,
            None,
        )
    })();
    cleanup_linux_root(&linux.root,&linux.install)?;
    let execution = result?;
    let (preflight, test_output) = execution
        .stdout
        .split_once('\n')
        .unwrap_or((execution.stdout.as_str(), ""));
    write_new(
        &evidence_root.join(format!("test-{sequence}.preflight.json")),
        preflight.trim_end_matches('\r').as_bytes(),
    )?;
    parse_preflight(preflight)?;
    if !execution.stderr.trim().is_empty() {
        return Err(err("TEST_EVIDENCE_REJECTED"));
    }
    let evidence = parse_evidence(test_output, execution.exit_code)?;
    let contained = execution.cleanup_verified;
    write_json(
        &evidence_root.join(format!("test-{sequence}.containment.json")),
        &ExecutionDiagnostic {
            schema: 1,
            label: match sequence {
                0 => "baseline",
                1 => "candidate",
                _ => "repair",
            },
            image_id: &staged.runtime.image.id,
            image_digest: &staged.runtime.image.digest,
            rootless: true,
            linux_staging: true,
            read_only_rootfs: true,
            read_only_project: true,
            writable_tmpfs: true,
            network_disabled: true,
            capabilities_dropped: true,
            no_new_privileges: true,
            environment_sanitized: true,
            memory_limit_bytes: MEMORY_LIMIT,
            cpu_limit_nanos: CPU_LIMIT_NANOS,
            pids_limit: PIDS_LIMIT,
            container_cleanup_verified: contained,
            linux_stage_cleanup_verified: true,
        },
    )?;
    let isolation = IsolationEvidence {
        mechanism: "Rootless Podman in WSL 2".into(),
        wsl_distribution: WSL_DISTRIBUTION.into(),
        linux_user: WSL_USER.into(),
        podman_version: staged.runtime.podman_version.clone(),
        rootless: true,
        image_reference: IMAGE_REFERENCE.into(),
        image_id: staged.runtime.image.id.clone(),
        image_digest: staged.runtime.image.digest.clone(),
        node_version: NODE_VERSION.into(),
        project_staged_in_linux: true,
        project_read_only: true,
        tests_read_only: true,
        writable_tmpfs: true,
        network_disabled: true,
        capabilities_dropped: true,
        no_new_privileges: true,
        environment_sanitized: true,
        memory_limit_bytes: MEMORY_LIMIT,
        cpu_limit_nanos: CPU_LIMIT_NANOS,
        pids_limit: PIDS_LIMIT,
        container_cleanup_verified: contained,
        linux_stage_cleanup_verified: true,
    };
    Ok(TestResult {
        passed: evidence.failed == 0,
        cancelled: false,
        timed_out: false,
        output: test_output.to_owned(),
        evidence,
        isolation,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn cleanup_denial_reaches_shared_state(){
        let flag=Arc::new(std::sync::atomic::AtomicU8::new(1));
        bind_recovery(flag.clone());
        refuse_jobs();
        assert_eq!(flag.load(Ordering::Acquire),2);
    }

    #[test]
    fn recovery_continues_after_one_failure(){
        let ids=vec!["a".repeat(64),"b".repeat(64),"c".repeat(64)];
        let mut visited=Vec::new();
        let failed=sweep(&ids,|id|{visited.push(id.to_owned());id!=ids[0]});
        assert_eq!(visited,ids);
        assert_eq!(failed,vec![ids[0].clone()]);
    }
    #[test]
    fn damaged_installation_is_never_replaced(){
        let root=std::env::temp_dir().join(Uuid::new_v4().to_string());
        let id=installation(&root,true).unwrap_or_else(|_|panic!());
        assert!(valid_uuid(&id));
        fs::write(root.join("installation.id"),b"broken").unwrap();
        assert!(installation(&root,true).is_err());
        assert_eq!(fs::read(root.join("installation.id")).unwrap(),b"broken");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cleanup_requires_exact_install_run_and_full_id() {
        let install=Uuid::new_v4().to_string();
        let run=Uuid::new_v4().to_string();
        let id="a".repeat(64);
        let config=serde_json::json!({"Id":id,"Config":{"Labels":{
            "io.dakzo.owner":"development","io.dakzo.install":install,"io.dakzo.run":run}}});
        assert!(matches_owner(&config,&id,&install));
        assert!(!matches_owner(&config,&id,&Uuid::new_v4().to_string()));
        assert!(!matches_owner(&config,&id[..12],&install));
        assert!(!matches_owner(&serde_json::json!({"Id":id}),&id,&install));
        assert!(!matches_owner(&config,&"b".repeat(64),&install));
    }

    use super::*;

    #[test]
    #[ignore = "requires local Windows WSL2 rootless Podman fixture"]
    fn live_rootless_worker_removed_before_attachment_returns() {
        let cancel = AtomicBool::new(false);
        let root = std::env::current_dir().unwrap().join("stop-probe");
        std::fs::create_dir(&root).unwrap();
        let staged = stage(&root, &cancel).unwrap_or_else(|e| panic!("{}", e.code()));
        let raw = podman_output(&[
            "create".into(), "--pull=never".into(), "--rm".into(), "--timeout=45".into(),
            "--network=none".into(), "--no-hosts".into(), "--read-only".into(),
            "--read-only-tmpfs=false".into(), "--cap-drop=ALL".into(),
            "--security-opt=no-new-privileges".into(), format!("--memory={MEMORY_LIMIT}"),
            "--cpus=1".into(), format!("--pids-limit={PIDS_LIMIT}"), "--user=1000:1000".into(),
            "--entrypoint=/usr/local/bin/node".into(), staged.runtime.image.id.clone(),
            "-e".into(), "process.on('SIGTERM',()=>{});setInterval(()=>{},1000)".into(),
        ], "CONTAINER_CREATE_FAILED").unwrap_or_else(|e| panic!("{}",e.code()));
        let id = raw.trim();
        assert!(id.len()==64 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        struct Cleanup<'a>(&'a str);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) { let _ = cleanup_container(self.0); }
        }
        let _cleanup = Cleanup(id);
        let _ = podman_output(&["start".into(),id.into()], "CONTAINER_EXECUTION_FAILED")
            .unwrap_or_else(|e| panic!("{}",e.code()));
        let running = podman_output(&["container".into(),"inspect".into(),"--format".into(),
            "{{.State.Running}}".into(),id.into()], "CONTAINER_EXECUTION_FAILED")
            .unwrap_or_else(|e| panic!("{}",e.code()));
        assert_eq!(running.trim(),"true");
        let (tx,rx) = std::sync::mpsc::channel();
        let result = guarded_attachment(id,&cancel,Duration::from_secs(20), || {
            let now = Instant::now();
            cancel.store(true,Ordering::Release);
            rx.recv_timeout(Duration::from_secs(12)).expect("removal not confirmed");
            let status = wsl_capture("/usr/bin/podman",&["container".into(),"exists".into(),id.into()])?;
            assert_eq!(status.status.code(),Some(1));
            assert!(now.elapsed()<Duration::from_secs(15));
            eprintln!("running then absent before attachment returned in {:?}",now.elapsed());
            Ok(())
        }, move |target| {
            cleanup_container(target)?;
            let _ = tx.send(());
            Ok(())
        });
        assert_eq!(result.unwrap_err().code(),"ISOLATED_PROCESS_CANCELLED");
    }

    #[test]
    fn guard_removes_exact_worker_while_attach_is_stuck() {
        let cancel = AtomicBool::new(false);
        let id = "f".repeat(64);
        let (tx,rx) = std::sync::mpsc::channel();
        let result = guarded_attachment(&id, &cancel, Duration::from_secs(5), || {
            cancel.store(true,Ordering::Release);
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(),id);
            Ok(())
        }, move |target| { tx.send(target.to_owned()).unwrap(); Ok(()) });
        assert_eq!(result.unwrap_err().code(),"ISOLATED_PROCESS_CANCELLED");
    }
    #[test]
    fn failed_guard_cleanup_blocks_recovery_before_attach_returns() {
        let flag = Arc::new(std::sync::atomic::AtomicU8::new(1));
        bind_recovery(flag.clone());
        let cancel = AtomicBool::new(false);
        let result = guarded_attachment(&"d".repeat(64), &cancel, Duration::from_secs(5), || {
            cancel.store(true, Ordering::Release);
            let until = Instant::now() + Duration::from_secs(3);
            while flag.load(Ordering::Acquire) == 1 && Instant::now() < until {
                thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(flag.load(Ordering::Acquire), 2);
            Ok(())
        }, |_| Err(err("CONTAINER_CLEANUP_FAILED")));
        assert_eq!(result.unwrap_err().code(), "CONTAINER_CLEANUP_FAILED");
        assert_eq!(flag.load(Ordering::Acquire), 2);
    }

    #[test]
    fn guard_timeout_cleanup_failure_cannot_report_success() {
        let (tx,rx) = std::sync::mpsc::channel();
        let result = guarded_attachment(&"b".repeat(64), &AtomicBool::new(false), Duration::from_millis(200), || {
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(())
        }, move |_| { tx.send(()).unwrap(); Err(err("CONTAINER_CLEANUP_FAILED")) });
        assert_eq!(result.unwrap_err().code(),"CONTAINER_CLEANUP_FAILED");
    }
    #[test]
    fn guard_rejects_short_id_and_preserves_normal_completion() {
        let flag = AtomicBool::new(false);
        assert!(guarded_attachment::<()>("123456789abc",&flag,Duration::from_secs(2),||panic!(),|_|panic!()).is_err());
        assert_eq!(guarded_attachment(&"a".repeat(64),&flag,Duration::from_secs(2),||Ok(42),|_|panic!()).unwrap(),42);
    }

    use crate::development::{profile, workspace};
    fn event(kind: &str, name: &str) -> String {
        serde_json::json!({"type":kind,"data":{"name":name,"details":{"type":"test"},"file":"/workspace/test.js","line":1}}).to_string()
    }
    fn summary(tests: u32, passed: u32, failed: u32, skipped: u32, todo: u32) -> String {
        serde_json::json!({"type":"test:summary","data":{"counts":{"tests":tests,"passed":passed,"failed":failed,"skipped":skipped,"todo":todo,"cancelled":0}}}).to_string()
    }

    #[test]
    fn test_evidence_distinguishes_assertion_failures_from_infrastructure_failures() {
        let assertion = format!("{}\n{}", event("test:fail", "red"), summary(1, 0, 1, 0, 0));
        let evidence = parse_evidence(&assertion, 1).unwrap();
        assert_eq!(evidence.failed, 1);
        assert_eq!(evidence.exit_code, 1);
        assert_eq!(
            parse_evidence("podman failed", 125).unwrap_err().code(),
            "TEST_EVIDENCE_REJECTED"
        );
        assert_eq!(
            parse_evidence(
                &format!(
                    "{}\n{}",
                    event("test:pass", "green"),
                    summary(1, 1, 0, 0, 0)
                ),
                1
            )
            .unwrap_err()
            .code(),
            "TEST_EVIDENCE_REJECTED"
        );
    }

    #[test]
    fn profile_evidence_rejects_the_observed_pre_test_eacces_as_permission_infrastructure() {
        let spec = workspace::TestSpec {
            label: "tauri".into(),
            files: vec![workspace::TestFile {
                path: "tests/frontend/command-center.test.ts".into(),
                bytes: 1,
                sha256: "a".repeat(64),
            }],
            source_probe: "package.json".into(),
            profile: profile::VerificationProfile::Tauri,
            image_reference: "localhost/dakzo/tauri-build:1".into(),
            commands: profile::descriptor(profile::VerificationProfile::Tauri)
                .commands
                .into_iter()
                .map(|command| command.into_iter().map(str::to_owned).collect())
                .collect(),
        };
        let observed =
            "Error: EACCES, Permission denied '/tmp/dakzo-build/workspace' during fs.cpSync";
        let failure = authoritative_profile_evidence(&spec, observed, 1).unwrap_err();
        assert_eq!(failure.code(), "VERIFICATION_PERMISSION_FAILED");
        assert!(failure
            .diagnostic()
            .is_some_and(|value| value.contains("EACCES")));
    }

    #[test]
    fn profile_evidence_requires_an_executed_test_summary_and_classifies_prior_stages() {
        let descriptor = profile::descriptor(profile::VerificationProfile::Tauri);
        let spec = workspace::TestSpec {
            label: "tauri".into(),
            files: vec![workspace::TestFile {
                path: "tests/frontend/command-center.test.ts".into(),
                bytes: 1,
                sha256: "a".repeat(64),
            }],
            source_probe: "package.json".into(),
            profile: descriptor.profile,
            image_reference: descriptor.image_reference.into(),
            commands: descriptor
                .commands
                .into_iter()
                .map(|command| command.into_iter().map(str::to_owned).collect())
                .collect(),
        };
        let marker = |index: usize| {
            format!(
                "DAKZO_FIXED_COMMAND {}/{} {}",
                index + 1,
                spec.commands.len(),
                serde_json::to_string(&spec.commands[index]).unwrap()
            )
        };
        let dependency = authoritative_profile_evidence(&spec, &marker(0), 1).unwrap_err();
        assert_eq!(dependency.code(), "VERIFICATION_DEPENDENCY_FAILED");
        let compilation =
            authoritative_profile_evidence(&spec, &format!("{}\n{}", marker(0), marker(1)), 1)
                .unwrap_err();
        assert_eq!(compilation.code(), "VERIFICATION_COMPILATION_FAILED");
        let asserted = authoritative_profile_evidence(
            &spec,
            &format!(
                "{}\n{}\n{}\ncode: 'ERR_ASSERTION'\n# tests 2\n# pass 1\n# fail 1\n# cancelled 0\n# skipped 0\n# todo 0",
                marker(0), marker(1), marker(2)
            ),
            1,
        )
        .unwrap();
        assert_eq!(
            (asserted.tests, asserted.passed, asserted.failed),
            (2, 1, 1)
        );
    }

    #[test]
    fn npm_profile_evidence_accepts_vitest_summaries_and_non_assertion_failures() {
        let command = vec!["npm".to_owned(), "test".to_owned()];
        let green = parse_command_test_evidence(
            profile::VerificationProfile::TypeScript,
            &command,
            " Test Files  1 passed (1)\n      Tests  4 passed (4)\n",
            0,
        )
        .unwrap();
        assert_eq!((green.tests, green.passed, green.failed), (4, 4, 0));

        let failed = parse_command_test_evidence(
            profile::VerificationProfile::ReactVite,
            &command,
            "TypeError: expected a function\n Test Files  1 failed (1)\n      Tests  1 failed | 3 passed (4)\n",
            1,
        )
        .unwrap();
        assert_eq!((failed.tests, failed.passed, failed.failed), (4, 3, 1));

        let node_failure = parse_node_summary(
            "TypeError: explicit test failure\n# tests 2\n# pass 1\n# fail 1\n# cancelled 0\n# skipped 0\n# todo 0\n",
            1,
        )
        .unwrap();
        assert_eq!(node_failure.failed, 1);
    }

    #[test]
    fn profile_evidence_classifies_pre_command_build_input_diagnostics_explicitly() {
        let descriptor = profile::descriptor(profile::VerificationProfile::Tauri);
        let spec = workspace::TestSpec {
            label: "tauri".into(),
            files: vec![workspace::TestFile {
                path: "tests/frontend/command-center.test.ts".into(),
                bytes: 1,
                sha256: "a".repeat(64),
            }],
            source_probe: "package.json".into(),
            profile: descriptor.profile,
            image_reference: descriptor.image_reference.into(),
            commands: descriptor
                .commands
                .into_iter()
                .map(|command| command.into_iter().map(str::to_owned).collect())
                .collect(),
        };
        for (reason, code) in [
            ("missing", "VERIFICATION_MANIFEST_MISSING"),
            ("structure", "VERIFICATION_MANIFEST_INVALID"),
            ("sha256", "VERIFICATION_MANIFEST_CHANGED"),
        ] {
            let output = format!(
                "DAKZO_BUILD_INPUT_ERROR {{\"stage\":\"container-readonly-source\",\"cwd\":\"/workspace\",\"path\":\"package-lock.json\",\"reason\":\"{reason}\"}}"
            );
            let failure = authoritative_profile_evidence(&spec, &output, 27).unwrap_err();
            assert_eq!(failure.code(), code);
            assert!(failure.diagnostic().is_some_and(|value| {
                value.contains("/workspace") && value.contains("package-lock.json")
            }));
        }
    }

    #[test]
    fn profile_source_root_tracks_the_actual_npm_and_cargo_command_cwd() {
        let source = Path::new("C:/owner/source");
        assert_eq!(
            source_root_for_profile(
                &source.join("package.json"),
                profile::VerificationProfile::TypeScript,
            )
            .unwrap(),
            source
        );
        assert_eq!(
            source_root_for_profile(
                &source.join("Cargo.toml"),
                profile::VerificationProfile::Cargo,
            )
            .unwrap(),
            source
        );
        assert_eq!(
            source_root_for_profile(
                &source.join("src-tauri/Cargo.toml"),
                profile::VerificationProfile::Tauri,
            )
            .unwrap(),
            source
        );
    }

    #[test]
    fn cargo_evidence_records_ignored_tests_without_rejecting_a_green_suite() {
        let evidence = parse_profile_evidence(
            profile::VerificationProfile::Cargo,
            "test result: ok. 385 passed; 0 failed; 77 ignored; 0 measured; 0 filtered out; finished in 1.00s",
            0,
        )
        .unwrap();
        assert_eq!(evidence.tests, 462);
        assert_eq!(evidence.passed, 385);
        assert_eq!(evidence.skipped, 77);
        assert_eq!(evidence.failed, 0);
    }

    #[test]
    fn cargo_evidence_aggregates_every_test_binary_summary() {
        let output = [
            "test result: ok. 416 passed; 0 failed; 75 ignored; 0 measured; 0 filtered out; finished in 80.20s",
            "test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.59s",
        ]
        .join("\n");
        let evidence =
            parse_profile_evidence(profile::VerificationProfile::Cargo, &output, 0).unwrap();
        assert_eq!(evidence.tests, 502);
        assert_eq!(evidence.passed, 427);
        assert_eq!(evidence.failed, 0);
        assert_eq!(evidence.skipped, 75);
    }

    #[test]
    fn profile_container_runtime_cap_matches_the_authorized_verification_window() {
        assert_eq!(
            profile_container_timeout(profile::VerificationProfile::Node),
            90
        );
        assert_eq!(
            profile_container_timeout(profile::VerificationProfile::ReactVite),
            5 * 60
        );
        assert_eq!(
            profile_container_timeout(profile::VerificationProfile::Cargo),
            15 * 60
        );
        assert_eq!(
            profile_container_timeout(profile::VerificationProfile::Tauri),
            20 * 60
        );
    }

    #[test]
    fn podman_create_arguments_are_fixed_hardened_and_linux_only() {
        let staged = LinuxStage {
            install:Uuid::new_v4().to_string(),
            run:Uuid::new_v4().to_string(),
            root: "/home/dakzo/.local/share/dakzo/executions/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                .into(),
            project:
                "/home/dakzo/.local/share/dakzo/executions/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/project"
                    .into(),
            tools:
                "/home/dakzo/.local/share/dakzo/executions/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/tools"
                    .into(),
            build_inputs: Vec::new(),
        };
        let image=ImageIdentity{id:"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),digest:"docker.io/library/node@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into()};
        let args =
            podman_create_args("dakzo-test-1", &staged, &image, &["app.test.js".into()]).unwrap();
        let joined = args.join(" ");
        assert!(args.contains(&"--label=io.dakzo.owner=development".to_string()));
        assert!(args.contains(&format!("--label=io.dakzo.install={}",staged.install)));
        assert!(args.contains(&format!("--label=io.dakzo.run={}",staged.run)));
        for required in [
            "--pull=never",
            "--rm",
            "--timeout=90",
            "--network=none",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--memory=268435456",
            "--cpus=1",
            "--pids-limit=64",
            "--user=1000:1000",
        ] {
            assert!(
                args.iter().any(|value| value == required),
                "missing {required}: {joined}"
            );
        }
        assert!(
            !args.iter().any(|value| value.starts_with("--memory-swap=")),
            "Podman 4.9 rejects a swap limit equal to the memory limit: {joined}"
        );
        assert!(joined.contains("src=/home/dakzo/.local/share/dakzo/executions/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/project,dst=/workspace,ro=true"));
        assert!(joined.contains("src=/home/dakzo/.local/share/dakzo/executions/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/tools,dst=/dakzo-tools,ro=true"));
        assert!(!joined.contains("C:\\"));
        assert!(!joined.contains("/mnt/"));
        assert!(!args
            .iter()
            .any(|value| matches!(value.as_str(), "sh" | "bash" | "cmd" | "powershell")));
        assert!(args.windows(3).any(|window| window
            == [
                image.id.as_str(),
                "node",
                "/dakzo-tools/runtime-preflight.mjs"
            ]));
    }

    #[test]
    fn containment_inspection_rejects_missing_controls() {
        let project =
            "/home/dakzo/.local/share/dakzo/executions/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/project";
        let tools =
            "/home/dakzo/.local/share/dakzo/executions/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/tools";
        let image = "sha256:223d29a9310af711a8ce0f8c735f6388794920047b3e6f61aed2edf8ef0f08cf";
        let good: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/podman-4.9.3-inspect-created.json"))
                .unwrap();
        verify_container_inspection(&good.to_string(), image, project, tools).unwrap();
        let controls = [
            ("/0/Image", "Image"),
            ("/0/State/Status", "State.Status"),
            ("/0/State/Running", "State.Running"),
            ("/0/HostConfig/Privileged", "HostConfig.Privileged"),
            ("/0/HostConfig/AutoRemove", "HostConfig.AutoRemove"),
            ("/0/Config/Timeout", "Config.Timeout"),
            ("/0/HostConfig/NetworkMode", "HostConfig.NetworkMode"),
            ("/0/HostConfig/ReadonlyRootfs", "HostConfig.ReadonlyRootfs"),
            ("/0/HostConfig/Memory", "HostConfig.Memory"),
            ("/0/HostConfig/NanoCpus", "HostConfig.NanoCpus"),
            ("/0/HostConfig/CpuQuota", "HostConfig.CpuQuota"),
            ("/0/HostConfig/CpuPeriod", "HostConfig.CpuPeriod"),
            ("/0/HostConfig/PidsLimit", "HostConfig.PidsLimit"),
            ("/0/HostConfig/CapDrop", "HostConfig.CapDrop"),
            ("/0/HostConfig/SecurityOpt", "HostConfig.SecurityOpt"),
            ("/0/HostConfig/Tmpfs", "HostConfig.Tmpfs[/tmp]"),
            ("/0/Mounts/0/RW", "Mounts[/workspace].RW"),
            ("/0/Mounts/0/Propagation", "Mounts[/workspace].Propagation"),
            ("/0/Mounts/1/RW", "Mounts[/dakzo-tools].RW"),
            (
                "/0/Mounts/1/Propagation",
                "Mounts[/dakzo-tools].Propagation",
            ),
            ("/0/Config/User", "Config.User"),
            ("/0/Config/WorkingDir", "Config.WorkingDir"),
            ("/0/Config/Env", "Config.Env"),
        ];
        for (pointer, field) in controls {
            let mut bad = good.clone();
            *bad.pointer_mut(pointer).unwrap() = serde_json::Value::Null;
            let failure =
                verify_container_inspection(&bad.to_string(), image, project, tools).unwrap_err();
            assert_eq!(
                failure.code(),
                "CONTAINMENT_NOT_VERIFIED",
                "accepted mutation at {pointer}"
            );
            assert!(
                failure.diagnostic().unwrap().ends_with(field),
                "wrong field for {pointer}: {:?}",
                failure.diagnostic()
            );
        }
        let mut socket = good;
        socket[0]["Mounts"].as_array_mut().unwrap().push(serde_json::json!({"Type":"bind","Source":"/run/podman/podman.sock","Destination":"/run/podman/podman.sock","RW":true}));
        assert_eq!(
            verify_container_inspection(&socket.to_string(), image, project, tools)
                .unwrap_err()
                .code(),
            "CONTAINMENT_NOT_VERIFIED"
        );
    }

    #[test]
    fn local_image_identity_requires_exact_id_digest_platform_and_node_version() {
        let valid = serde_json::json!([{"Id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","RepoDigests":["docker.io/library/node@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"],"Os":"linux","Architecture":"amd64","Config":{"Env":["NODE_VERSION=24.23.0"]}}]);
        let identity = parse_image_identity(&valid.to_string()).unwrap();
        assert_eq!(
            identity.id,
            "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        );
        assert!(exact_digest(&identity.digest));
        let mut missing_digest = valid.clone();
        missing_digest[0]["RepoDigests"] = serde_json::json!([]);
        assert_eq!(
            parse_image_identity(&missing_digest.to_string())
                .unwrap_err()
                .code(),
            "PODMAN_IMAGE_IDENTITY_REJECTED"
        );
        let mut wrong_node = valid;
        wrong_node[0]["Config"]["Env"] = serde_json::json!(["NODE_VERSION=24.22.0"]);
        assert_eq!(
            parse_image_identity(&wrong_node.to_string())
                .unwrap_err()
                .code(),
            "PODMAN_IMAGE_IDENTITY_REJECTED"
        );
    }

    #[test]
    fn rootless_runtime_info_requires_cgroup_v2() {
        verify_rootless_info(r#"{"host":{"security":{"rootless":true},"cgroupVersion":"v2"}}"#)
            .unwrap();
        assert_eq!(
            verify_rootless_info(
                r#"{"host":{"security":{"rootless":false},"cgroupVersion":"v2"}}"#
            )
            .unwrap_err()
            .code(),
            "ROOTLESS_PODMAN_NOT_VERIFIED"
        );
        assert_eq!(
            verify_rootless_info(r#"{"host":{"security":{"rootless":true},"cgroupVersion":"v1"}}"#)
                .unwrap_err()
                .code(),
            "ROOTLESS_PODMAN_NOT_VERIFIED"
        );
    }

    #[test]
    fn runtime_preflight_requires_zero_capabilities_no_new_privileges_and_cgroup_limits() {
        let good=serde_json::json!({"schema":2,"node":"v24.23.0","uid":1000,"project":{"outcome":"denied","error":"EROFS"},"temp":{"outcome":"created","error":null},"capabilities":{"inheritable":"0000000000000000","permitted":"0000000000000000","effective":"0000000000000000","bounding":"0000000000000000","ambient":"0000000000000000"},"noNewPrivs":"1","limits":{"memory":"268435456","cpuQuota":"100000","cpuPeriod":"100000","pids":"64"}}).to_string();
        parse_preflight(&good).unwrap();
        for (pointer, value, field) in [
            (
                "/capabilities/effective",
                serde_json::json!("0000000000000400"),
                "capabilities.effective",
            ),
            (
                "/capabilities/bounding",
                serde_json::json!("0000000000000400"),
                "capabilities.bounding",
            ),
            ("/noNewPrivs", serde_json::json!("0"), "noNewPrivs"),
            ("/limits/memory", serde_json::json!("max"), "limits.memory"),
            (
                "/limits/cpuQuota",
                serde_json::json!("max"),
                "limits.cpuQuota",
            ),
            (
                "/limits/cpuPeriod",
                serde_json::json!("10000"),
                "limits.cpuPeriod",
            ),
            ("/limits/pids", serde_json::json!("max"), "limits.pids"),
        ] {
            let mut bad: serde_json::Value = serde_json::from_str(&good).unwrap();
            *bad.pointer_mut(pointer).unwrap() = value;
            let failure = parse_preflight(&bad.to_string()).unwrap_err();
            assert_eq!(failure.code(), "CONTAINMENT_RUNTIME_PREFLIGHT_FAILED");
            assert!(failure.diagnostic().unwrap().ends_with(field));
        }
    }

    #[test]
    fn container_absence_accepts_only_podman_not_found_status() {
        assert!(container_absent(Some(1)));
        assert!(!container_absent(Some(0)));
        assert!(!container_absent(Some(125)));
        assert!(!container_absent(None));
    }

    #[test]
    fn custom_profile_identity_is_bound_to_the_requested_repository_digest_not_a_node_tag() {
        let reference = "localhost/dakzo/rust-build:1";
        let valid = serde_json::json!([{"Id":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","RepoDigests":["localhost/dakzo/rust-build@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"],"Os":"linux","Architecture":"amd64","Config":{"Env":["DAKZO_PROFILE=rust-v1"]}}]);
        let identity =
            parse_profile_image_identity(&valid.to_string(), reference, "rust-v1").unwrap();
        assert!(identity
            .digest
            .starts_with("localhost/dakzo/rust-build@sha256:"));
        assert_eq!(
            parse_profile_image_identity(
                &valid.to_string(),
                "localhost/dakzo/tauri-build:1",
                "tauri-v1"
            )
            .unwrap_err()
            .code(),
            "PODMAN_IMAGE_IDENTITY_REJECTED"
        );
        let locally_built = serde_json::json!([{"Id":"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","Digest":"sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","RepoDigests":[],"Os":"linux","Architecture":"amd64","Config":{"Env":["DAKZO_PROFILE=rust-v1"]}}]);
        let identity =
            parse_profile_image_identity(&locally_built.to_string(), reference, "rust-v1").unwrap();
        assert_eq!(identity.digest,"localhost/dakzo/rust-build@sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc");
    }

    #[test]
    fn cargo_profile_uses_writable_isolated_build_storage_and_fixed_offline_commands() {
        let descriptor =
            profile::profile_for_kind(crate::development::intelligence::RepositoryKind::RustCargo);
        let spec = workspace::TestSpec {
            label: "cargo".into(),
            files: vec![workspace::TestFile {
                path: "tests/acceptance.rs".into(),
                bytes: 1,
                sha256: "a".repeat(64),
            }],
            source_probe: "Cargo.toml".into(),
            profile: descriptor.profile,
            image_reference: descriptor.image_reference.into(),
            commands: descriptor
                .commands
                .iter()
                .map(|command| command.iter().map(|value| (*value).to_owned()).collect())
                .collect(),
        };
        let staged = LinuxStage {
            install:Uuid::new_v4().to_string(),
            run:Uuid::new_v4().to_string(),
            root: format!("{LINUX_ROOT}/{}", "a".repeat(32)),
            project: "/stage/project".into(),
            tools: "/stage/tools".into(),
            build_inputs: vec![
                workspace::TestFile {
                    path: "Cargo.toml".into(),
                    bytes: 42,
                    sha256: "c".repeat(64),
                },
                workspace::TestFile {
                    path: "Cargo.lock".into(),
                    bytes: 84,
                    sha256: "d".repeat(64),
                },
            ],
        };
        let image=ImageIdentity{id:"sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),digest:"localhost/dakzo/rust-build@sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into()};
        let args = profile_podman_create_args("dakzo-test-1", &staged, &image, &spec).unwrap();
        let joined = args.join(" ");
        assert!(args.contains(&"--label=io.dakzo.owner=development".to_string()));
        assert!(args.contains(&format!("--label=io.dakzo.install={}",staged.install)));
        assert!(args.contains(&format!("--label=io.dakzo.run={}",staged.run)));
        assert!(joined.contains("--network=none") && joined.contains("--pull=never"));
        assert!(joined.contains("--memory=8589934592"));
        assert!(joined.contains("/workspace:ro") || joined.contains("dst=/workspace,ro=true"));
        assert!(joined.contains("--workdir=/tmp"));
        assert!(joined.contains("/dakzo-build/dakzo/target"));
        assert!(args.contains(&serde_json::to_string(&spec.commands).unwrap()));
        assert!(joined.contains("CARGO_HOME=/tmp/dakzo/cache/cargo"));
        assert!(joined.contains("RUSTUP_HOME=/usr/local/rustup"));
        assert!(joined.contains("PATH=/usr/local/cargo/bin:/usr/local/bin:/usr/bin:/bin"));
        assert!(args.contains(&"--env=NODE_OPTIONS=".to_owned()));
        assert!(!joined.contains("preserve-symlinks"));
        assert!(!RUNTIME_PREFLIGHT.contains("NODE_OPTIONS: process.env.NODE_OPTIONS"));
        assert!(args.contains(&format!(
            "--env=DAKZO_BUILD_INPUTS={}",
            serde_json::to_string(&staged.build_inputs).unwrap()
        )));
        assert!(joined.contains("--tmpfs=/tmp:rw,noexec,nosuid,nodev,size=2048m,mode=1777"));
        assert!(joined.contains("--tmpfs=/dakzo-build:rw,exec,nosuid,nodev,size=6144m,mode=1777"));
        assert!(!joined.contains(" sh ") && !joined.contains(" bash "));

        let mut incomplete = spec.clone();
        incomplete.commands.pop();
        assert_eq!(
            profile_podman_create_args("dakzo-test-1", &staged, &image, &incomplete)
                .unwrap_err()
                .code(),
            "FIXED_COMMAND_REJECTED"
        );

        // An adapter changes the commands and nothing else of the containment.
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let wanted = [words("cargo build --release")];
        let same = |all: &[String]| all[..all.len() - 1].iter().filter(|a| !a.starts_with("--label=io.dakzo.exec=")).cloned().collect::<Vec<_>>();
        let own = adapter_podman_create_args("dakzo-test-1", &staged, &image, &spec, &adapter_commands(&spec, &wanted)).unwrap();
        assert_eq!(same(&own), same(&args));
        assert_eq!(own.last().unwrap(), r#"[["cargo","build","--release"]]"#);
        for bad in ["sh -c id", "bash x", "/bin/sh", "podman ps", ""] {
            assert_eq!(adapter_podman_create_args("dakzo-test-1", &staged, &image, &spec, &[words(bad)]).unwrap_err().code(), "FIXED_COMMAND_REJECTED", "{bad}");
        }
        assert!(adapter_podman_create_args("dakzo-test-1", &staged, &image, &incomplete, &wanted).is_err());

        // Python has its own image and the same walls around it.
        let descriptor = profile::descriptor(profile::VerificationProfile::Python);
        let python = workspace::TestSpec {
            source_probe: "requirements.txt".into(),
            profile: descriptor.profile,
            image_reference: descriptor.image_reference.into(),
            commands: vec![words("python -m pytest")],
            ..spec.clone()
        };
        let own_image = ImageIdentity { id: image.id.clone(), digest: image.digest.replace("rust-build", "python-build") };
        let mut own_stage = staged.clone();
        own_stage.build_inputs = vec![workspace::TestFile { path: "requirements.txt".into(), bytes: 9, sha256: "e".repeat(64) }];
        let run = [words("python -m unittest tests/test_a.py")];
        let own = adapter_podman_create_args("dakzo-test-1", &own_stage, &own_image, &python, &run).unwrap();
        for wall in ["--network=none", "--pull=never", "--read-only", "--cap-drop=ALL", "--security-opt=no-new-privileges", "--user=1000:1000", "--memory=1073741824", "--pids-limit=128", "--timeout=300"] {
            assert!(own.iter().any(|a| a == wall), "{wall}");
        }
        assert_eq!(own.last().unwrap(), r#"[["python","-m","unittest","tests/test_a.py"]]"#);
        assert!(adapter_podman_create_args("dakzo-test-1", &own_stage, &image, &python, &run).is_err(), "not in the image for Rust");
        assert!(adapter_podman_create_args("dakzo-test-1", &staged, &own_image, &python, &run).is_err(), "not with other files");
        let mut web = spec.clone();
        web.commands = vec![words("npm ci --offline --ignore-scripts"), words("npm test --offline")];
        assert_eq!(adapter_commands(&web, &[words("npm run build")]), [words("npm ci --offline --ignore-scripts"), words("npm run build")]);
    }
}
