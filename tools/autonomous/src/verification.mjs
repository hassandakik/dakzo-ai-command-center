import crypto from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { runProcess } from './process.mjs';

const TEST_KINDS = new Set(['node-test']);
const ALL_KINDS = new Set([...TEST_KINDS, 'git-diff-check']);

function plainObject(value) {
  return value && typeof value === 'object' && !Array.isArray(value);
}

function safeRelative(value, label) {
  const text = String(value || '');
  if (!text || path.isAbsolute(text) || text.includes('\0') || text.split(/[\\/]/).includes('..')) {
    throw new Error(`invalid ${label}: ${text || '(empty)'}`);
  }
  return text.replaceAll('\\', '/');
}

export function validateVerificationSpecs(specs) {
  if (!Array.isArray(specs) || specs.length === 0) throw new Error('meaningful verification is required for every task');
  let tests = 0;
  const normalized = specs.map((spec, index) => {
    if (!plainObject(spec)) throw new Error(`structured verification object required at index ${index}; shell strings are forbidden`);
    const kind = String(spec.kind || '');
    if (!ALL_KINDS.has(kind)) throw new Error(`unsupported structured verification kind: ${kind || '(missing)'}`);
    if (TEST_KINDS.has(kind)) tests++;
    if (kind === 'node-test') {
      if (!Array.isArray(spec.files) || spec.files.length === 0) throw new Error('node-test requires at least one explicit test file');
      return { kind, files: spec.files.map((file) => safeRelative(file, 'node test file')) };
    }
    return { kind };
  });
  if (tests === 0) throw new Error('meaningful verification requires at least one test adapter');
  return normalized;
}

function verificationEnvironment(extra = {}) {
  const names = ['SystemRoot', 'WINDIR', 'PATH', 'Path', 'PATHEXT', 'TEMP', 'TMP', 'ComSpec', 'LANG', 'LC_ALL'];
  const env = Object.fromEntries(names.filter((name) => process.env[name] !== undefined).map((name) => [name, process.env[name]]));
  return { ...env, CI: '1', DAKZO_VERIFICATION: '1', ...extra };
}

// The reporter may emit successful exit status even for TODO failures or skipped
// suites. Require a complete, successful event stream rather than pass events alone.
export function nodeEvidence(output, outputTruncated = false) {
  if (outputTruncated) throw new Error('verification output was truncated');
  const events = output.split(/\r?\n/).filter(Boolean).map((line) => {
    try { return JSON.parse(line); } catch { return null; }
  }).filter(Boolean);
  const summaries = events.filter((event) => event.type === 'test:summary');
  if (summaries.length !== 1 || events.at(-1) !== summaries[0]) {
    throw new Error('node test output had no complete event summary');
  }
  const summary = summaries[0].data;
  const counts = summary?.counts;
  const terminal = events.filter((event) => event.type === 'test:pass' || event.type === 'test:fail');
  const skipped = terminal.filter((event) => event.data?.skip || event.data?.todo).length;
  if (skipped > 0 || counts?.skipped > 0 || counts?.todo > 0) {
    throw new Error(`verification contained ${Math.max(skipped, (counts?.skipped || 0) + (counts?.todo || 0))} skipped tests (including TODO)`);
  }
  if (summary?.success !== true || !counts ||
      !['tests', 'passed', 'failed', 'cancelled', 'skipped', 'todo'].every((key) => Number.isSafeInteger(counts[key]) && counts[key] >= 0) ||
      counts.failed !== 0 || counts.cancelled !== 0 || terminal.some((event) => event.type === 'test:fail')) {
    throw new Error('verification reported failed, cancelled, or incomplete results');
  }
  const tests = terminal.filter((event) => event.type === 'test:pass' && event.data?.details?.type === 'test' && !(
    !event.data.file || !Number.isInteger(event.data.line) || (
      event.data.line === 1 && event.data.column === 1 && String(event.data.file).replaceAll('\\', '/').endsWith(String(event.data.name || '').replaceAll('\\', '/'))
    )
  ));
  if (tests.length === 0) throw new Error('verification had no tests passed');
  if (counts.tests !== tests.length || counts.passed !== tests.length) {
    throw new Error(`verification was incomplete: ${tests.length}/${counts.tests} tests passed`);
  }
  return { tests: tests.length, passed: tests.length, skipped: 0 };
}

async function invocation(spec, cwd) {
  if (spec.kind === 'node-test') {
    const root = path.resolve(cwd);
    const realRoot = await fs.realpath(root);
    for (const file of spec.files) {
      const candidate = path.resolve(root, file);
      const relative = path.relative(root, candidate);
      if (!relative || relative === '..' || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative)) {
        throw new Error(`test file escapes workspace: ${file}`);
      }
      // A selected test must be the actual file, not a symlink/junction to
      // another test. Inspect every component before launching the adapter.
      // This is a selection check, not a race-proof OS containment boundary.
      let current = root;
      let stat;
      for (const part of relative.split(path.sep)) {
        current = path.join(current, part);
        stat = await fs.lstat(current).catch(error => {
          if (error.code === 'ENOENT' || error.code === 'ENOTDIR') return null;
          throw error;
        });
        if (!stat) break;
        if (stat.isSymbolicLink()) throw new Error(`redirected test path: ${file}`);
      }
      if (!stat?.isFile()) throw new Error(`required test file is missing: ${file}`);
      if (path.relative(path.join(realRoot, relative), await fs.realpath(candidate)) !== '') {
        throw new Error(`redirected test path: ${file}`);
      }
    }
    const reporter = fileURLToPath(new URL('./node-test-reporter.mjs', import.meta.url));
    // Node 22 uses the older spelling for the same no-child-process test mode.
    // Never retry without the permission model or explicit isolation mode.
    const isolationFlag = process.versions.node.startsWith('22.')
      ? '--experimental-test-isolation=none' : '--test-isolation=none';
    return {
      command: process.execPath,
      args: [
        '--permission', `--allow-fs-read=${path.resolve(cwd)}`, `--allow-fs-read=${reporter}`,
        '--test', isolationFlag, `--test-reporter=${pathToFileURL(reporter).href}`, '--', ...spec.files
      ],
      evidence: nodeEvidence
    };
  }
  return { command: 'git', args: ['diff', '--check'], evidence: null };
}

export async function runVerification(specs, options) {
  const normalized = validateVerificationSpecs(specs);
  const results = [];
  const evidenceBindings = [];
  const checkWindow = () => {
    const remaining = options.deadlineMs ? options.deadlineMs - Date.now() : options.timeoutMs;
    if (remaining !== undefined && remaining <= 0) throw new Error('run time limit exceeded during verification');
    if (options.signal?.aborted) throw new Error('verification stopped');
    return remaining;
  };
  for (const [index, spec] of normalized.entries()) {
    checkWindow();
    const call = await invocation(spec, options.cwd);
    // Path inspection can consume the remaining run budget. Recheck before
    // requesting a log or spawning a child, then use the fresh remaining time.
    checkWindow();
    const logFile = options.logFileFor?.(index, spec);
    const env = verificationEnvironment(options.env);
    const remaining = checkWindow();
    const result = await runProcess(call.command, call.args, {
      cwd: options.cwd,
      timeoutMs: Math.max(1, Math.min(options.timeoutMs || Number.MAX_SAFE_INTEGER, remaining ?? Number.MAX_SAFE_INTEGER)),
      logFile,
      signal: options.signal,
      env
    });
    // Child exit is not the end of verification: output and log flushing can
    // finish after the deadline or a stop request. Never accept that evidence.
    checkWindow();
    if (result.timedOut) throw new Error(`verification timed out: ${spec.kind}`);
    if (result.stopped) throw new Error(`verification stopped: ${spec.kind}`);
    if (result.code !== 0) throw new Error(`verification failed (${spec.kind}), exit ${result.code}: ${(result.stderr || result.stdout).slice(-1200)}`);
    const output = `${result.stdout}\n${result.stderr}`;
    const evidence = call.evidence ? call.evidence(output, result.outputTruncated) : {};
    const summary = { kind: spec.kind, ...evidence };
    results.push(summary);
    // Bind the selected adapter and captured evidence, not just aggregate counts.
    // This is a local checkpoint binding, not independently authenticated proof.
    evidenceBindings.push({ spec, summary, outputDigest: crypto.createHash('sha256')
      .update(JSON.stringify([result.stdout, result.stderr])).digest('hex') });
  }
  const digest = crypto.createHash('sha256').update(JSON.stringify({ schema: 1, evidence: evidenceBindings })).digest('hex');
  checkWindow();
  return { results, digest };
}
