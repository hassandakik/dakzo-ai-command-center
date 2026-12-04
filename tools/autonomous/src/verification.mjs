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

function nodeEvidence(output) {
  const events = output.split(/\r?\n/).filter(Boolean).map((line) => {
    try { return JSON.parse(line); } catch { return null; }
  }).filter(Boolean);
  const summaries = events.filter((event) => event.type === 'test:summary');
  if (!summaries.length) throw new Error('node test output had no complete event summary');
  const tests = events.filter((event) => event.type === 'test:pass' && event.data?.details?.type === 'test' && !(
    !event.data.file || !Number.isInteger(event.data.line) || (
      event.data.line === 1 && event.data.column === 1 && String(event.data.file).replaceAll('\\', '/').endsWith(String(event.data.name || '').replaceAll('\\', '/'))
    )
  ));
  const passed = tests.filter((event) => !event.data.skip && !event.data.todo).length;
  const skipped = tests.filter((event) => event.data.skip || event.data.todo).length;
  if (skipped > 0) throw new Error(`verification contained ${skipped} skipped tests`);
  if (tests.length === 0 || passed === 0) throw new Error('verification had no tests passed');
  if (passed !== tests.length) throw new Error(`verification was incomplete: ${passed}/${tests.length} tests passed`);
  return { tests: tests.length, passed, skipped };
}

async function invocation(spec, cwd) {
  if (spec.kind === 'node-test') {
    for (const file of spec.files) {
      const candidate = path.resolve(cwd, file);
      if (!candidate.startsWith(`${path.resolve(cwd)}${path.sep}`)) throw new Error(`test file escapes workspace: ${file}`);
      const stat = await fs.stat(candidate).catch(() => null);
      if (!stat?.isFile()) throw new Error(`required test file is missing: ${file}`);
    }
    const reporter = fileURLToPath(new URL('./node-test-reporter.mjs', import.meta.url));
    return {
      command: process.execPath,
      args: [
        '--permission', `--allow-fs-read=${path.resolve(cwd)}`, `--allow-fs-read=${reporter}`,
        '--test', '--test-isolation=none', `--test-reporter=${pathToFileURL(reporter).href}`, ...spec.files
      ],
      evidence: nodeEvidence
    };
  }
  return { command: 'git', args: ['diff', '--check'], evidence: null };
}

export async function runVerification(specs, options) {
  const normalized = validateVerificationSpecs(specs);
  const results = [];
  for (const [index, spec] of normalized.entries()) {
    const remaining = options.deadlineMs ? options.deadlineMs - Date.now() : options.timeoutMs;
    if (remaining !== undefined && remaining <= 0) throw new Error('run time limit exceeded during verification');
    const call = await invocation(spec, options.cwd);
    const result = await runProcess(call.command, call.args, {
      cwd: options.cwd,
      timeoutMs: Math.max(1, Math.min(options.timeoutMs || Number.MAX_SAFE_INTEGER, remaining ?? Number.MAX_SAFE_INTEGER)),
      logFile: options.logFileFor?.(index, spec),
      signal: options.signal,
      env: verificationEnvironment(options.env)
    });
    if (result.timedOut) throw new Error(`verification timed out: ${spec.kind}`);
    if (result.stopped) throw new Error(`verification stopped: ${spec.kind}`);
    if (result.code !== 0) throw new Error(`verification failed (${spec.kind}), exit ${result.code}: ${(result.stderr || result.stdout).slice(-1200)}`);
    const output = `${result.stdout}\n${result.stderr}`;
    const evidence = call.evidence ? call.evidence(output) : {};
    results.push({ kind: spec.kind, ...evidence });
  }
  const digest = crypto.createHash('sha256').update(JSON.stringify(results)).digest('hex');
  return { results, digest };
}
