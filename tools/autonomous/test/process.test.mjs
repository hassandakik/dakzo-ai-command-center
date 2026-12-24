import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';
import { runProcess } from '../src/process.mjs';
import { processExists, sleep } from '../src/util.mjs';

const exec = promisify(execFile);
const childScript = fileURLToPath(new URL('../fixtures/process-tree-child.mjs', import.meta.url));

async function waitFor(read, timeoutMs = 5000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const value = await read().catch(() => null);
    if (value) return value;
    await sleep(25);
  }
  throw new Error('condition was not observed before timeout');
}

async function forceKill(pid) {
  if (!processExists(pid)) return;
  if (process.platform === 'win32') await exec('taskkill.exe', ['/PID', String(pid), '/T', '/F']).catch(() => {});
  else { try { process.kill(pid, 'SIGKILL'); } catch {} }
}

test('abort terminates a real child process and its descendant', async (t) => {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-process-tree-'));
  const pidFile = path.join(directory, 'pids.json');
  const heartbeatFile = path.join(directory, 'heartbeat.log');
  let pids;
  t.after(async () => {
    if (pids) { await forceKill(pids.parent); await forceKill(pids.descendant); }
    await fs.rm(directory, { recursive: true, force: true });
  });
  const abort = new AbortController();
  const running = runProcess(process.execPath, [childScript, pidFile, heartbeatFile], { signal: abort.signal, timeoutMs: 10000 });
  pids = await waitFor(async () => JSON.parse(await fs.readFile(pidFile, 'utf8')));
  await waitFor(async () => (await fs.stat(heartbeatFile)).size > 0);
  abort.abort();
  const result = await running;
  assert.equal(result.stopped, true);
  assert.equal(result.termination, 'process-tree');
  await waitFor(async () => !processExists(pids.parent) && !processExists(pids.descendant));
  const firstSize = (await fs.stat(heartbeatFile)).size;
  await sleep(200);
  assert.equal((await fs.stat(heartbeatFile)).size, firstSize, 'descendant heartbeat must stop');
});

const run = (script, options = {}) => runProcess(process.execPath, ['-e', script], { timeoutMs: 5000, ...options });
const size = (result) => Buffer.byteLength(result.stdout) + Buffer.byteLength(result.stderr);

test('UTF-8 characters split across stdout and stderr chunks survive capture', async () => {
  const result = await run(`const bytes = Buffer.from('中😀');
    process.stdout.write(bytes.subarray(0, 2)); process.stderr.write(bytes.subarray(0, 4));
    setTimeout(() => { process.stdout.write(bytes.subarray(2)); process.stderr.write(bytes.subarray(4)); }, 100);`);
  assert.equal(result.code, 0);
  assert.equal(result.stdout, '中😀');
  assert.equal(result.stderr, '中😀');
  assert.equal(result.outputTruncated, false);
});

test('small combined byte limit is enforced, including zero', async () => {
  for (const maxOutputBytes of [0, 1, 7, 31]) {
    const result = await run(`process.stdout.write('a'.repeat(400)); process.stderr.write('b'.repeat(400));`, { maxOutputBytes });
    assert.equal(result.code, 0);
    assert.equal(result.outputTruncated, true);
    assert.ok(size(result) <= maxOutputBytes);
  }
});

test('multibyte output is counted by bytes and retained tails are valid', async () => {
  const result = await run(`process.stdout.write('😀'.repeat(500) + 'END'); process.stderr.write('中'.repeat(500) + 'ERR');`, { maxOutputBytes: 1500 });
  assert.equal(result.outputTruncated, true);
  assert.ok(size(result) <= 1500);
  assert.ok(result.stdout.endsWith('END'));
  assert.ok(result.stderr.endsWith('ERR'));
  assert.ok(!result.stdout.includes('\uFFFD') && !result.stderr.includes('\uFFFD'));
});

test('an exact UTF-8 byte limit is not reported as truncation', async () => {
  const result = await run(`process.stdout.write('😀'); process.stderr.write('中');`, { maxOutputBytes: 7 });
  assert.equal(size(result), 7);
  assert.equal(result.outputTruncated, false);
});

test('a single stream retains its recent output up to the available byte budget', async () => {
  const result = await run(`process.stdout.write('a'.repeat(200) + 'END');`, { maxOutputBytes: 31 });
  assert.equal(result.stdout, 'a'.repeat(28) + 'END');
  assert.equal(result.stderr, '');
  assert.equal(result.outputTruncated, true);
});

test('log append budget counts UTF-8 bytes and never splits a character', async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-output-'));
  t.after(() => fs.rm(dir, { recursive: true, force: true }));
  const logFile = path.join(dir, 'test.log');
  await fs.writeFile(logFile, 'existing\n');
  const result = await run(`process.stdout.write('😀'.repeat(100));`, { logFile, maxLogBytes: 75 });
  assert.equal(result.code, 0);
  const log = await fs.readFile(logFile);
  assert.ok(log.length > 9 && log.length <= 9 + 75);
  assert.ok(log.toString().startsWith('existing\n'));
  assert.ok(!log.toString().includes('\uFFFD'));
});

test('invalid byte budgets reject before spawning a child', async () => {
  for (const maxOutputBytes of [-1, 1.5, Infinity, NaN]) {
    await assert.rejects(run(`throw new Error('must not run')`, { maxOutputBytes }), RangeError);
  }
  await assert.rejects(run('', { maxLogBytes: -1 }), RangeError);
});

test('log failure rejects only after the inert child finishes', async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-log-error-'));
  t.after(() => fs.rm(dir, { recursive: true, force: true }));
  const marker = path.join(dir, 'finished');
  const script = `setTimeout(() => require('node:fs').writeFileSync(${JSON.stringify(marker)}, 'done'), 100)`;
  await assert.rejects(run(script, { logFile: dir }));
  assert.equal(await fs.readFile(marker, 'utf8'), 'done');
});

// A short-lived leader can leave a bounded descendant holding the inherited
// output pipes. All descendants below self-exit even on a regression.
function orphanedPipeScript(readyFile, ignoreTerm = false) {
  const descendant = `const fs = require('node:fs');
    ${ignoreTerm ? "process.on('SIGTERM', () => {});" : ''}
    fs.writeFileSync(${JSON.stringify(readyFile)}, 'ready');
    process.stdout.write('ready\\n');
    setTimeout(() => { process.stdout.write('natural-exit\\n'); }, ${ignoreTerm ? 4500 : 2500});`;
  return `const fs = require('node:fs');
    const child = require('node:child_process').spawn(process.execPath, ['-e', ${JSON.stringify(descendant)}], { stdio: ['ignore', 'inherit', 'inherit'] });
    fs.writeFileSync(${JSON.stringify(readyFile + '.parent')}, String(process.pid));
    child.unref();`;
}

// This is POSIX process-group behavior, not a Windows containment test.
test('timeout interrupts a descendant holding pipes after the group leader exits', { skip: process.platform === 'win32' }, async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-orphan-timeout-'));
  t.after(() => fs.rm(dir, { recursive: true, force: true }));
  const ready = path.join(dir, 'ready');
  const result = await run(orphanedPipeScript(ready), { timeoutMs: 1000 });
  assert.equal(await fs.readFile(ready, 'utf8'), 'ready');
  assert.equal(result.timedOut, true);
  assert.notEqual(result.code, 0);
  assert.doesNotMatch(result.stdout, /natural-exit/);
});

test('abort escalates against a TERM-resistant descendant after the leader exits', { skip: process.platform === 'win32' }, async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-orphan-abort-'));
  t.after(() => fs.rm(dir, { recursive: true, force: true }));
  const ready = path.join(dir, 'ready');
  const abort = new AbortController();
  const running = run(orphanedPipeScript(ready, true), { signal: abort.signal, timeoutMs: 10000 });
  const parent = await waitFor(async () => Number(await fs.readFile(ready + '.parent', 'utf8')));
  await waitFor(async () => (await fs.readFile(ready, 'utf8')) === 'ready' && !processExists(parent));
  abort.abort();
  const result = await running;
  assert.equal(result.stopped, true);
  assert.notEqual(result.code, 0);
  assert.doesNotMatch(result.stdout, /natural-exit/);
});

test('pre-aborted invocation does not start a process or create its log', async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-preabort-'));
  t.after(() => fs.rm(dir, { recursive: true, force: true }));
  const abort = new AbortController();
  abort.abort();
  const logFile = path.join(dir, 'not-started', 'process.log');
  // A nonexistent executable makes accidental dispatch observable without a race.
  const result = await runProcess(path.join(dir, 'not-an-executable'), [], { signal: abort.signal, logFile });
  assert.equal(result.stopped, true);
  assert.equal(result.termination, 'not-started');
  assert.notEqual(result.code, 0);
  await assert.rejects(fs.stat(path.dirname(logFile)), { code: 'ENOENT' });
});

test('premature child stdin close cannot crash the runner or report success', async () => {
  const result = await run('process.exit(0)', { input: 'x'.repeat(4 * 1024 * 1024) });
  assert.notEqual(result.code, 0);
  assert.match(result.stderr, /stdin delivery failed/);
});

test('successful stdin delivery preserves the ordinary successful result', async () => {
  const result = await run('process.stdin.pipe(process.stdout)', { input: 'prompt 😀' });
  assert.equal(result.code, 0);
  assert.equal(result.stdout, 'prompt 😀');
  assert.equal(result.stderr, '');
});

test('real spawn failure remains a rejection after stream cleanup', async (t) => {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-spawn-failure-'));
  t.after(() => fs.rm(dir, { recursive: true, force: true }));
  const logFile = path.join(dir, 'process.log');
  await assert.rejects(runProcess(path.join(dir, 'missing-executable'), [], { input: 'prompt', logFile }), { code: 'ENOENT' });
  assert.ok((await fs.stat(logFile)).isFile());
});
