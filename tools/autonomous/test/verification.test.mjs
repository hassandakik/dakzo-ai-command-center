import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { spawnSync } from 'node:child_process';
import { nodeEvidence, runVerification } from '../src/verification.mjs';

const event = (type, data) => ({ type, data });
const pass = (name = 'pass', overrides = {}) => event('test:pass', {
  name, file: '/fixture/sample.test.mjs', line: 3, column: 1,
  details: { type: 'test' }, ...overrides
});
const summary = (counts = {}, success = true) => event('test:summary', {
  success, counts: { tests: 1, passed: 1, failed: 0, cancelled: 0, skipped: 0, todo: 0, ...counts }
});
const stream = (...events) => events.map(e => JSON.stringify(e)).join('\n');

test('accepts a complete passing test stream', () => {
  assert.deepEqual(nodeEvidence(stream(pass(), summary())), { tests: 1, passed: 1, skipped: 0 });
});
test('accepts nested tests with a suite result that is not counted as a test', () => {
  assert.deepEqual(nodeEvidence(stream(pass('one'), pass('two'), pass('suite', { details: { type: 'suite' } }), summary({ tests: 2, passed: 2 }))), { tests: 2, passed: 2, skipped: 0 });
});
test('rejects a failing TODO even when the runner exits successfully', () => {
  const todo = event('test:fail', { ...pass('unfinished').data, todo: true });
  assert.throws(() => nodeEvidence(stream(pass(), todo, summary({ tests: 2, todo: 1 }))), /skipped tests/);
});
test('rejects a skipped suite even if the summary does not count it', () => {
  const suite = pass('suite', { details: { type: 'suite' }, skip: true });
  assert.throws(() => nodeEvidence(stream(suite, pass(), summary())), /skipped tests/);
});
test('rejects a skipped test or TODO pass', () => {
  for (const marker of ['skip', 'todo']) {
    assert.throws(() => nodeEvidence(stream(pass(), pass('incomplete', { [marker]: true }), summary({ tests: 2, [marker === 'skip' ? 'skipped' : 'todo']: 1 }))), /skipped tests/);
  }
});
test('rejects cancelled, failed or unsuccessful summaries and failure events', () => {
  for (const terminal of [summary({ cancelled: 1 }), summary({ failed: 1 }), summary({}, false)]) {
    assert.throws(() => nodeEvidence(stream(pass(), terminal)), /failed, cancelled, or incomplete/);
  }
  assert.throws(() => nodeEvidence(stream(pass(), event('test:fail', pass('bad').data), summary())), /failed, cancelled, or incomplete/);
});
test('rejects missing, repeated and non-final summaries', () => {
  for (const input of [stream(pass()), stream(pass(), summary(), summary()), stream(summary(), pass())]) {
    assert.throws(() => nodeEvidence(input), /no complete event summary/);
  }
});
test('rejects missing, non-numeric or inconsistent counts', () => {
  for (const input of [event('test:summary', { success: true }), summary({ passed: '1' }), summary({ tests: 2, passed: 2 }), summary({ tests: 1, passed: 0 })]) {
    assert.throws(() => nodeEvidence(stream(pass(), input)), /incomplete/);
  }
});
test('rejects an empty-file wrapper as evidence of testing', () => {
  const wrapper = event('test:pass', { name: 'empty.mjs', details: { type: 'test' } });
  assert.throws(() => nodeEvidence(stream(wrapper, summary())), /no tests passed/);
  assert.throws(() => nodeEvidence(stream(wrapper, pass(), summary({ tests: 2, passed: 2 }))), /incomplete/);
});
test('rejects an otherwise passing stream if output was truncated', () => {
  assert.throws(() => nodeEvidence(stream(pass(), summary()), true), /truncated/);
});

// Exercise the actual reporter against self-authored harmless fixtures. The flag
// spelling differs on Node 22; both forms retain the same test mode.

const reporter = fileURLToPath(new URL('../src/node-test-reporter.mjs', import.meta.url));
const isolationFlag = process.versions.node.startsWith('22.')
  ? '--experimental-test-isolation=none' : '--test-isolation=none';
function realReport(t, filename, body) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'dakzo-verification-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.writeFileSync(path.join(cwd, filename), body);
  const result = spawnSync(process.execPath, [
    '--permission', `--allow-fs-read=${cwd}`, `--allow-fs-read=${reporter}`,
    '--test', isolationFlag, `--test-reporter=${pathToFileURL(reporter).href}`, '--', filename
  ], { cwd, encoding: 'utf8', timeout: 10000,
    env: Object.fromEntries(['SystemRoot', 'WINDIR', 'PATH', 'Path', 'PATHEXT', 'TEMP', 'TMP', 'ComSpec', 'LANG', 'LC_ALL'].filter(name => process.env[name] !== undefined).map(name => [name, process.env[name]])) });
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  return `${result.stdout}\n${result.stderr}`;
}

test('real reporter: passing nested suite counts match', t => {
  const output = realReport(t, 'pass.mjs', `import { describe, it } from 'node:test';\ndescribe('suite', () => { it('one', () => {}); it('two', () => {}); });\n`);
  assert.deepEqual(nodeEvidence(output), { tests: 2, passed: 2, skipped: 0 });
});
test('real reporter: mixed pass and failing TODO cannot verify', t => {
  const output = realReport(t, 'todo.mjs', `import test from 'node:test';\nimport assert from 'node:assert/strict';\ntest('pass', () => {});\ntest('unfinished', {todo:true}, () => assert.fail('unfinished'));\n`);
  assert.throws(() => nodeEvidence(output), /skipped tests/);
});
test('real reporter: mixed pass and skipped suite cannot verify', t => {
  const output = realReport(t, 'skip.mjs', `import { describe, it, test } from 'node:test';\ndescribe.skip('skip', () => { it('hidden', () => {}); });\ntest('pass', () => {});\n`);
  assert.throws(() => nodeEvidence(output), /skipped tests/);
});
test('real reporter: dash-prefixed fixture is positional after delimiter', t => {
  const output = realReport(t, '--fixture.mjs', `import test from 'node:test';\ntest('positional', () => {});\n`);
  assert.deepEqual(nodeEvidence(output), { tests: 1, passed: 1, skipped: 0 });
});

// Test the production verification entry point, not a separate reporter invocation.
function verifyFixture(t, filename, body) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'dakzo-verification-integration-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.writeFileSync(path.join(cwd, filename), body);
  return runVerification([{ kind: 'node-test', files: [filename] }], {
    cwd, timeoutMs: 10000, logFileFor: () => path.join(cwd, 'verification.log')
  });
}

test('production adapter accepts complete passing Unicode test evidence', async t => {
  const value = await verifyFixture(t, '--fixture.mjs', `import test from 'node:test';
    test('測試 😀', () => {});`);
  assert.deepEqual(value.results, [{kind:'node-test', tests:1, passed:1, skipped:0}]);
  assert.match(value.digest, /^[a-f0-9]{64}$/);
});
test('production adapter retains the original Node permission restrictions', async t => {
  const value = await verifyFixture(t, 'permissions.mjs', `import test from 'node:test';
    import assert from 'node:assert/strict';
    test('permissions', () => {
      assert.ok(process.permission);
      assert.equal(process.permission.has('fs.read', process.cwd()), true);
      assert.equal(process.permission.has('fs.write', process.cwd()), false);
      assert.equal(process.permission.has('child'), false);
      assert.equal(process.permission.has('worker'), false);
    });`);
  assert.equal(value.results[0].passed, 1);
});
test('production adapter rejects a mixed pass and TODO result', async t => {
  await assert.rejects(verifyFixture(t, 'todo.mjs', `import test from 'node:test';
    test('pass', () => {}); test('todo', {todo:true}, () => {});`), /skipped tests/);
});
test('production adapter rejects truncated reporter evidence', async t => {
  await assert.rejects(verifyFixture(t, 'large.mjs', `import test from 'node:test';
    test('large evidence ' + '中'.repeat(720000), () => {});`), /truncated/);
});

test('production adapter refuses a redirected selected test file', async t => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'dakzo-verification-link-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const cwd = path.join(root, 'workspace'); fs.mkdirSync(cwd);
  const outside = path.join(root, 'outside.mjs');
  fs.writeFileSync(outside, `import test from 'node:test'; test('outside synthetic fixture', () => {});`);
  try { fs.symlinkSync(outside, path.join(cwd, 'selected.mjs'), 'file'); }
  catch (error) { if (process.platform === 'win32' && error.code === 'EPERM') return t.skip('file symlink creation not permitted'); throw error; }
  await assert.rejects(runVerification([{kind:'node-test', files:['selected.mjs']}], {cwd, timeoutMs:10000}), /redirected test path/);
});

test('production adapter refuses a redirected ancestor of a selected test file', async t => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'dakzo-verification-directory-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const cwd = path.join(root, 'workspace'); fs.mkdirSync(cwd);
  const outside = path.join(root, 'outside'); fs.mkdirSync(outside);
  fs.writeFileSync(path.join(outside, 'selected.mjs'), `import test from 'node:test'; test('outside synthetic fixture', () => {});`);
  fs.symlinkSync(outside, path.join(cwd, 'redirected'), process.platform === 'win32' ? 'junction' : 'dir');
  await assert.rejects(runVerification([{kind:'node-test', files:['redirected/selected.mjs']}], {cwd, timeoutMs:10000}), /redirected test path/);
});

test('production adapter cannot count a different test reached through an internal symlink', async t => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'dakzo-verification-internal-link-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.writeFileSync(path.join(cwd, 'unselected.mjs'), `import test from 'node:test'; test('unselected synthetic fixture', () => {});`);
  try { fs.symlinkSync('unselected.mjs', path.join(cwd, 'selected.mjs'), 'file'); }
  catch (error) { if (process.platform === 'win32' && error.code === 'EPERM') return t.skip('file symlink creation not permitted'); throw error; }
  await assert.rejects(runVerification([{kind:'node-test', files:['selected.mjs']}], {cwd, timeoutMs:10000}), /redirected test path/);
});
