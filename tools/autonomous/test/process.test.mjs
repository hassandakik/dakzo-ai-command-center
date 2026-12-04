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
