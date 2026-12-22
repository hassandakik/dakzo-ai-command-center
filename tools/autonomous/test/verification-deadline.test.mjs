import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { runVerification } from '../src/verification.mjs';

function fixture(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'dakzo-verification-deadline-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.writeFileSync(path.join(cwd, 'passing.mjs'), `import test from 'node:test';\ntest('synthetic pass', () => {});\n`);
  const specs = [{ kind: 'node-test', files: ['passing.mjs'] }];
  let current = 1000;
  t.mock.method(Date, 'now', () => current);
  return { cwd, specs, options: { cwd, timeoutMs: 10000, deadlineMs: 11000 }, expire: () => { current = 11000; } };
}

test('verification does not launch after deadline expires during path inspection', async t => {
  const { specs, options, expire } = fixture(t);
  const realpath = fsp.realpath;
  t.mock.method(fsp, 'realpath', async (...args) => {
    const result = await realpath(...args);
    expire();
    return result;
  });
  let logRequested = false;
  await assert.rejects(runVerification(specs, { ...options, logFileFor: () => { logRequested = true; } }), /run time limit exceeded during verification/);
  assert.equal(logRequested, false);
});

test('verification rejects a passing child whose log finishes at the deadline', async t => {
  const { cwd, specs, options, expire } = fixture(t);
  const createWriteStream = fs.createWriteStream;
  t.mock.method(fs, 'createWriteStream', (...args) => {
    const stream = createWriteStream(...args);
    stream.once('finish', expire);
    return stream;
  });
  await assert.rejects(runVerification(specs, { ...options, logFileFor: () => path.join(cwd, 'verify.log') }), /run time limit exceeded during verification/);
});

test('verification rejects a passing child if stop is requested while its log finishes', async t => {
  const { cwd, specs, options } = fixture(t);
  const controller = new AbortController();
  const createWriteStream = fs.createWriteStream;
  t.mock.method(fs, 'createWriteStream', (...args) => {
    const stream = createWriteStream(...args);
    stream.once('finish', () => controller.abort());
    return stream;
  });
  await assert.rejects(runVerification(specs, { ...options, signal: controller.signal, logFileFor: () => path.join(cwd, 'verify.log') }), /verification stopped/);
});

test('verification accepts a passing child while the deadline and stop window remain valid', async t => {
  const { specs, options } = fixture(t);
  const result = await runVerification(specs, options);
  assert.deepEqual(result.results, [{ kind: 'node-test', tests: 1, passed: 1, skipped: 0 }]);
});
