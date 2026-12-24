import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { AutonomousRunner } from '../src/runner.mjs';
import { readJson, safeId } from '../src/util.mjs';

const exec = promisify(execFile);

async function repository() {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-runner-'));
  await exec('git', ['init', '-b', 'development/test'], { cwd: root });
  await exec('git', ['config', 'user.name', 'Runner Test'], { cwd: root });
  await exec('git', ['config', 'user.email', 'runner@example.invalid'], { cwd: root });
  await fs.writeFile(path.join(root, 'README.md'), 'fixture\n');
  await fs.mkdir(path.join(root, 'test'));
  await fs.writeFile(path.join(root, 'test', 'smoke.test.mjs'), "import test from 'node:test';\nimport assert from 'node:assert/strict';\ntest('fixture smoke', () => assert.equal(2 + 2, 4));\n");
  await exec('git', ['add', 'README.md', 'test/smoke.test.mjs'], { cwd: root });
  await exec('git', ['commit', '-m', 'fixture'], { cwd: root });
  return root;
}

class MockWorker {
  constructor(root, tasks, outcomes = {}) { Object.assign(this, { root, tasks, outcomes, calls: [] }); }
  async plan() { return { assumptions: ['mocked'], tasks: this.tasks }; }
  async execute(task, context) {
    this.calls.push(task.id);
    const outcomes = this.outcomes[task.id] || [0];
    const code = outcomes[Math.min(this.calls.filter((id) => id === task.id).length - 1, outcomes.length - 1)];
    if (code === 0) await fs.writeFile(path.join(context.workspaceRoot, `${task.id}.txt`), `done ${task.attempts}\n`);
    return { code, stdout: '', stderr: code ? 'mock failure' : '', timedOut: false, stopped: false };
  }
}

const task = (id, dependencies = []) => ({
  id,
  title: id,
  description: id,
  dependencies,
  verification: [{ kind: 'node-test', files: ['test/smoke.test.mjs'] }]
});

test('missing verification cannot complete a task', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const missing = { ...task('missing'), verification: [] };
  const runner = new AutonomousRunner({ root, worker: new MockWorker(root, [missing]), limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await assert.rejects(() => runner.initialize('must verify'), /verification.*required/i);
  } finally { await runner.release(); }
});

test('legacy model-generated shell verification is rejected', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const runner = new AutonomousRunner({ root, worker: {} });
  assert.throws(() => runner.validatePlan({ tasks: [{ ...task('legacy'), verification: ['node --test'] }] }), /structured verification/i);
  assert.throws(() => runner.validatePlan({ tasks: [{ ...task('unisolated'), verification: [{ kind: 'cargo-test' }] }] }), /unsupported structured verification kind/i);
});

test('zero-exit worker policy rejection without edits is recorded as a failed coding attempt', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('policy-blocked')]);
  worker.execute = async () => ({
    code: 0,
    stdout: '{"type":"turn.completed"}\n',
    stderr: 'exec_command failed: CreateProcess rejected: blocked by policy',
    timedOut: false,
    stopped: false
  });
  const progress = [];
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 }, onProgress: (event) => progress.push(event) });
  await runner.acquire();
  try {
    await runner.initialize('record failed worker execution');
    const state = await runner.execute();
    const attempted = state.tasks[0];
    assert.equal(attempted.status, 'blocked');
    assert.match(attempted.lastError, /worker produced no implementation changes/i);
    assert.match(attempted.lastError, /blocked by policy/i);
    assert.match(attempted.history[0].failure, /blocked by policy/i);
    assert.ok(!progress.some((event) => event.workerStatus === 'verifying'), 'a failed no-edit coding turn must not enter verification');
  } finally { await runner.release(); }
});

test('empty and entirely skipped test suites cannot verify implementation', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const emptyWorker = new MockWorker(root, [{ ...task('empty'), verification: [{ kind: 'node-test', files: ['test/empty.test.mjs'] }] }]);
  emptyWorker.execute = async (_task, context) => {
    await fs.writeFile(path.join(context.workspaceRoot, 'test', 'empty.test.mjs'), '// intentionally empty\n');
    return { code: 0, stdout: '', stderr: '' };
  };
  const emptyRunner = new AutonomousRunner({ root, worker: emptyWorker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await emptyRunner.acquire();
  try { await emptyRunner.initialize('empty'); await emptyRunner.execute(); assert.match(emptyRunner.state.tasks[0].lastError, /no tests passed/i); }
  finally { await emptyRunner.release(); }

  const skippedWorker = new MockWorker(root, [{ ...task('skipped'), verification: [{ kind: 'node-test', files: ['test/skipped.test.mjs'] }] }]);
  skippedWorker.execute = async (_task, context) => {
    await fs.writeFile(path.join(context.workspaceRoot, 'test', 'skipped.test.mjs'), "import test from 'node:test';\ntest.skip('not verified', () => {});\n");
    return { code: 0, stdout: '', stderr: '' };
  };
  const skippedRunner = new AutonomousRunner({ root, worker: skippedWorker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await skippedRunner.acquire();
  try { await skippedRunner.initialize('skipped'); await skippedRunner.execute(); assert.match(skippedRunner.state.tasks[0].lastError, /skipped tests/i); }
  finally { await skippedRunner.release(); }
});

test('failed attempt changes do not contaminate a later independent task', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('broken'), task('independent')]);
  worker.execute = async (current, context) => {
    if (current.id === 'broken') {
      await fs.writeFile(path.join(context.workspaceRoot, 'leak.txt'), 'must be discarded\n');
      return { code: 1, stdout: '', stderr: 'intentional failure' };
    }
    await assert.rejects(() => fs.access(path.join(context.workspaceRoot, 'leak.txt')), { code: 'ENOENT' });
    await fs.writeFile(path.join(context.workspaceRoot, 'independent.txt'), 'clean\n');
    return { code: 0, stdout: '', stderr: '' };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('isolate failures');
    const state = await runner.execute();
    assert.deepEqual(state.tasks.map((item) => item.status), ['blocked', 'completed']);
    await assert.rejects(() => fs.access(path.join(root, 'leak.txt')), { code: 'ENOENT' });
    assert.equal((await fs.readFile(path.join(root, 'independent.txt'), 'utf8')).replaceAll('\r\n', '\n'), 'clean\n');
  } finally { await runner.release(); }
});

test('worker cannot integrate changes to runner policy or authority', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  await fs.mkdir(path.join(root, 'tools', 'autonomous'), { recursive: true });
  await fs.writeFile(path.join(root, 'tools', 'autonomous', 'policy.json'), '{"locked":true}\n');
  await exec('git', ['add', 'tools/autonomous/policy.json'], { cwd: root });
  await exec('git', ['commit', '-m', 'control policy'], { cwd: root });
  const worker = new MockWorker(root, [task('tamper')]);
  worker.execute = async (_task, context) => {
    await fs.writeFile(path.join(context.workspaceRoot, 'tools', 'autonomous', 'policy.json'), '{"locked":false}\n');
    return { code: 0, stdout: '', stderr: '' };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try { await runner.initialize('tamper'); await runner.execute(); assert.match(runner.state.tasks[0].lastError, /protected path/i); }
  finally { await runner.release(); }
  assert.equal(await fs.readFile(path.join(root, 'tools', 'autonomous', 'policy.json'), 'utf8'), '{"locked":true}\n');
});

test('renaming a protected runner file cannot bypass path enforcement', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  await fs.mkdir(path.join(root, 'tools', 'autonomous'), { recursive: true });
  await fs.writeFile(path.join(root, 'tools', 'autonomous', 'policy.json'), '{"locked":true}\n');
  await exec('git', ['add', 'tools/autonomous/policy.json'], { cwd: root });
  await exec('git', ['commit', '-m', 'control policy'], { cwd: root });
  const worker = new MockWorker(root, [task('rename-policy')]);
  worker.execute = async (_task, context) => {
    await exec('git', ['mv', 'tools/autonomous/policy.json', 'moved-policy.json'], { cwd: context.workspaceRoot });
    return { code: 0, stdout: '', stderr: '' };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try { await runner.initialize('rename policy'); await runner.execute(); assert.match(runner.state.tasks[0].lastError, /protected path/i); }
  finally { await runner.release(); }
  assert.match(await fs.readFile(path.join(root, 'tools', 'autonomous', 'policy.json'), 'utf8'), /locked/);
});

test('protected instruction filenames are matched exactly', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  await fs.writeFile(path.join(root, 'AGENTS.md'), 'locked instructions\n');
  await exec('git', ['add', 'AGENTS.md'], { cwd: root }); await exec('git', ['commit', '-m', 'instructions'], { cwd: root });
  const worker = new MockWorker(root, [task('instructions')]);
  worker.execute = async (_task, context) => { await fs.writeFile(path.join(context.workspaceRoot, 'AGENTS.md'), 'weakened\n'); return { code: 0, stdout: '', stderr: '' }; };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try { await runner.initialize('protect instructions'); await runner.execute(); assert.match(runner.state.tasks[0].lastError, /protected path/i); }
  finally { await runner.release(); }
  assert.equal((await fs.readFile(path.join(root, 'AGENTS.md'), 'utf8')).replaceAll('\r\n', '\n'), 'locked instructions\n');
});

test('Node verification cannot write outside the isolated attempt workspace', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const isolated = { ...task('isolated-test'), verification: [{ kind: 'node-test', files: ['test/isolation.test.mjs'] }] };
  const worker = new MockWorker(root, [isolated]);
  worker.execute = async (_task, context) => {
    const target = path.join(root, 'README.md');
    await fs.writeFile(path.join(context.workspaceRoot, 'test', 'isolation.test.mjs'), `import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport fs from 'node:fs/promises';\ntest('verification is denied outside writes', async () => assert.rejects(fs.writeFile(${JSON.stringify(target)}, 'tampered'), (error) => error?.code === 'ERR_ACCESS_DENIED'));\n`);
    return { code: 0, stdout: '', stderr: '' };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try { await runner.initialize('isolate verifier'); const state = await runner.execute(); assert.equal(state.tasks[0].status, 'completed'); }
  finally { await runner.release(); }
  assert.equal((await fs.readFile(path.join(root, 'README.md'), 'utf8')).replaceAll('\r\n', '\n'), 'fixture\n');
});

test('retries a failed task, verifies it, and creates a checkpoint', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('build')], { build: [1, 0] });
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 1, taskTimeoutMs: 5000, runTimeoutMs: 30000 } });
  await runner.acquire();
  try { await runner.initialize('build it'); const state = await runner.execute(); assert.equal(state.status, 'completed'); assert.equal(state.tasks[0].attempts, 2); assert.match(state.tasks[0].commit, /^[0-9a-f]{40}$/); }
  finally { await runner.release(); }
  assert.deepEqual(worker.calls, ['build', 'build']);
});

test('continues an independent task when another task is blocked', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('broken'), task('independent'), task('dependent', ['broken'])], { broken: [1] });
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, taskTimeoutMs: 5000, runTimeoutMs: 30000 } });
  await runner.acquire();
  try { await runner.initialize('several tasks'); const state = await runner.execute(); assert.equal(state.status, 'completed-with-blockers'); assert.deepEqual(state.tasks.map((x) => x.status), ['blocked', 'completed', 'blocked']); }
  finally { await runner.release(); }
  assert.deepEqual(worker.calls, ['broken', 'independent']);
});

test('persistent stop latch prevents starting work', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const runDir = path.join(root, '.autonomous'); await fs.mkdir(runDir); await fs.writeFile(path.join(runDir, 'EMERGENCY_STOP'), 'stop');
  const runner = new AutonomousRunner({ root, runDir, worker: new MockWorker(root, [task('x')]) });
  await assert.rejects(() => runner.initialize('no'), /emergency stop is latched/);
});

test('live lock prevents concurrent runs and stale lock is recovered', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const one = new AutonomousRunner({ root, worker: {} }); const two = new AutonomousRunner({ root, worker: {} });
  await one.acquire();
  await assert.rejects(() => two.acquire(), /another autonomous runner/);
  await one.release();
  await fs.writeFile(one.lockFile, JSON.stringify({ pid: 999999999 }));
  await two.acquire(); await two.release();
});

test('interrupted task recovery schedules inspection-aware retry', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('resume-me')]);
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 1 } });
  await runner.acquire();
  try {
    await runner.initialize('recover'); runner.state.tasks[0].status = 'running'; runner.state.tasks[0].attempts = 1; await runner.persist();
    await runner.recover(); assert.equal(runner.state.tasks[0].status, 'retry'); assert.match(runner.state.tasks[0].diagnostic, /fresh isolated attempt/);
  } finally { await runner.release(); }
});

test('protected application paths are detected and never checkpointed', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  await fs.mkdir(path.join(root, 'src')); await fs.writeFile(path.join(root, 'src', 'app.txt'), 'safe');
  await exec('git', ['add', 'src/app.txt'], { cwd: root }); await exec('git', ['commit', '-m', 'app'], { cwd: root });
  const worker = new MockWorker(root, [task('bad')]);
  worker.execute = async (_task, context) => { await fs.writeFile(path.join(context.workspaceRoot, 'src', 'app.txt'), 'changed'); return { code: 0, stdout: '', stderr: '' }; };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, taskTimeoutMs: 5000 } });
  await runner.acquire();
  try { await runner.initialize('bad change'); const state = await runner.execute(); assert.equal(state.tasks[0].status, 'blocked'); assert.match(state.tasks[0].lastError, /protected path/); }
  finally { await runner.release(); }
  const subject = (await exec('git', ['show', '-s', '--format=%s'], { cwd: root })).stdout.trim(); assert.equal(subject, 'app');
});

test('emergency stop interrupts an active worker', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('slow')]);
  worker.execute = (_task, _state, _log, signal) => new Promise((resolve) => {
    signal.addEventListener('abort', () => resolve({ code: 1, stdout: '', stderr: '', stopped: true }), { once: true });
  });
  const runner = new AutonomousRunner({ root, worker, limits: { taskTimeoutMs: 5000, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('stop promptly');
    setTimeout(() => fs.writeFile(runner.stopFile, 'stop'), 100);
    const state = await runner.execute();
    assert.equal(state.status, 'stopped'); assert.equal(state.tasks[0].status, 'stopped');
  } finally { await runner.release(); }
});

test('protected branches are refused', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  await exec('git', ['branch', '-m', 'main'], { cwd: root });
  const runner = new AutonomousRunner({ root, worker: new MockWorker(root, [task('x')]) });
  await assert.rejects(() => runner.initialize('do not run'), /protected or detached branch/);
});

test('invalid and cyclic plans are rejected before worker execution', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const runner = new AutonomousRunner({ root, worker: {} });
  assert.throws(() => runner.validatePlan({ tasks: [null] }), /invalid task at index 0/);
  assert.throws(() => runner.validatePlan({ tasks: [{ title: '' }] }), /no usable id or title/);
  assert.throws(() => runner.validatePlan({ tasks: [task('one', ['two']), task('two', ['one'])] }), /cyclic task dependency: one -> two -> one/);
});

test('total runtime limit aborts active planning', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = {
    plan: (_objective, _log, signal) => new Promise((resolve, reject) => signal.addEventListener('abort', () => reject(new Error('planning aborted')), { once: true }))
  };
  const runner = new AutonomousRunner({ root, worker, limits: { runTimeoutMs: 200, taskTimeoutMs: 5000 } });
  await runner.acquire();
  const started = Date.now();
  try {
    await assert.rejects(Promise.race([
      runner.initialize('bounded planning'),
      new Promise((_, reject) => setTimeout(() => reject(new Error('test guard expired')), 1500))
    ]), /run time limit exceeded during planning/i);
    assert.ok(Date.now() - started < 1400);
  } finally { await runner.release(); }
});

test('total runtime limit aborts active coding', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('slow-code')]);
  worker.execute = (_task, _context, _log, signal) => new Promise((resolve) => {
    if (signal.aborted) return resolve({ code: 1, stdout: '', stderr: '', stopped: true });
    signal.addEventListener('abort', () => resolve({ code: 1, stdout: '', stderr: '', stopped: true }), { once: true });
  });
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 300, taskTimeoutMs: 5000 } });
  await runner.acquire();
  const started = Date.now();
  try {
    await runner.initialize('bounded coding');
    const state = await runner.execute();
    assert.ok(Date.now() - started < 1800);
    assert.match(state.tasks[0].lastError, /run time limit/i);
  } finally { await runner.release(); }
});

test('total runtime limit aborts active verification', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const slow = { ...task('slow-test'), verification: [{ kind: 'node-test', files: ['test/slow.test.mjs'] }] };
  const worker = new MockWorker(root, [slow]);
  worker.execute = async (_task, context) => {
    await fs.writeFile(path.join(context.workspaceRoot, 'test', 'slow.test.mjs'), "import test from 'node:test';\nimport assert from 'node:assert/strict';\ntest('slow', async () => { await new Promise(r => setTimeout(r, 5000)); assert.ok(true); });\n");
    return { code: 0, stdout: '', stderr: '' };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 500, taskTimeoutMs: 10000 } });
  await runner.acquire();
  const started = Date.now();
  try {
    await runner.initialize('bounded verification');
    const state = await runner.execute();
    assert.ok(Date.now() - started < 2000);
    assert.match(state.tasks[0].lastError, /run time limit|timed out/i);
  } finally { await runner.release(); }
});

test('worker call budget blocks further independent tasks', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one'), task('two')]);
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, maxWorkerCalls: 2, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('bounded calls');
    const state = await runner.execute();
    assert.deepEqual(worker.calls, ['one']);
    assert.deepEqual(state.tasks.map((item) => item.status), ['completed', 'blocked']);
    assert.match(state.tasks[1].lastError, /worker call budget/i);
  } finally { await runner.release(); }
});

test('observed token budget prevents another provider call', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one'), task('two')]);
  worker.plan = async () => ({ plan: { assumptions: [], tasks: worker.tasks }, usage: { totalTokens: 4 } });
  worker.execute = async (current, context) => {
    worker.calls.push(current.id);
    await fs.writeFile(path.join(context.workspaceRoot, `${current.id}.txt`), 'done\n');
    return { code: 0, stdout: '', stderr: '', usage: { totalTokens: 7 } };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, maxTotalTokens: 10, maxWorkerCalls: 10, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('bounded tokens');
    const state = await runner.execute();
    assert.deepEqual(worker.calls, ['one']);
    assert.match(state.tasks[1].lastError, /token budget/i);
  } finally { await runner.release(); }
});

test('provider usage limit stops retries and is reported distinctly', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('limited'), task('later')]);
  worker.execute = async (current) => {
    worker.calls.push(current.id);
    return { code: 1, stdout: '', stderr: 'usage limit reached', providerLimited: true, timedOut: false, stopped: false };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 3, maxWorkerCalls: 10, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('provider limit');
    const state = await runner.execute();
    assert.deepEqual(worker.calls, ['limited']);
    assert.equal(state.status, 'provider-limited');
    assert.equal(state.tasks[0].status, 'provider-limited');
    assert.equal(state.tasks[1].status, 'blocked');
  } finally { await runner.release(); }
});

test('recovery refuses branch rebinding', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const runner = new AutonomousRunner({ root, worker: new MockWorker(root, [task('resume')]), limits: { runTimeoutMs: 30000 } });
  await runner.acquire();
  try { await runner.initialize('bind branch'); }
  finally { await runner.release(); }
  await exec('git', ['branch', '-m', 'development/other'], { cwd: root });
  const resumed = new AutonomousRunner({ root, worker: runner.worker });
  await resumed.acquire();
  try { await assert.rejects(() => resumed.recover(), /branch.*does not match|rebind/i); }
  finally { await resumed.release(); }
});

test('recovery rejects a forged task-subject commit without exact run metadata', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('resume-me')]);
  const runner = new AutonomousRunner({ root, worker, limits: { runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('exact checkpoint');
    runner.state.tasks[0].status = 'checkpointing';
    runner.state.tasks[0].attempts = 1;
    runner.state.tasks[0].beforeHead = runner.state.baselineHead;
    runner.state.tasks[0].verificationDigest = 'a'.repeat(64);
    await runner.persist();
  } finally { await runner.release(); }
  await fs.writeFile(path.join(root, 'forged.txt'), 'not verified\n');
  await exec('git', ['add', 'forged.txt'], { cwd: root });
  await exec('git', ['commit', '-m', 'autonomous(resume-me): forged'], { cwd: root });
  const resumed = new AutonomousRunner({ root, worker });
  await resumed.acquire();
  try { await assert.rejects(() => resumed.recover(), /checkpoint metadata|unverified branch movement/i); }
  finally { await resumed.release(); }
});

test('live progress reports task, elapsed time, attempts, and worker phase', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const events = [];
  const runner = new AutonomousRunner({
    root,
    worker: new MockWorker(root, [task('visible')]),
    limits: { runTimeoutMs: 30000 },
    progressIntervalMs: 25,
    onProgress: (progress) => events.push(progress)
  });
  await runner.acquire();
  try { await runner.initialize('show progress'); await runner.execute(); }
  finally { await runner.release(); }
  assert.ok(events.some((event) => event.currentTask === 'visible' && event.attempts === 1 && event.workerStatus === 'coding'));
  assert.ok(events.some((event) => event.currentTask === 'visible' && event.workerStatus === 'verifying'));
  assert.ok(events.every((event) => Number.isInteger(event.elapsedMs) && event.elapsedMs >= 0));
});

test('provider limit during planning becomes a durable reported outcome', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  let calls = 0;
  const worker = { plan: async () => { calls++; const error = new Error('429 usage limit reached'); error.providerLimited = true; throw error; } };
  const runner = new AutonomousRunner({ root, worker, limits: { runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('bounded planning provider');
    const state = await runner.execute();
    assert.equal(calls, 1);
    assert.equal(state.status, 'provider-limited');
    assert.match(state.lastError, /usage limit/i);
    assert.match(await fs.readFile(runner.reportFile, 'utf8'), /provider-limited/);
  } finally { await runner.release(); }
});

test('planning transport failure becomes a durable report instead of false success', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = { plan: async () => { throw new Error('websocket connection denied'); } };
  const runner = new AutonomousRunner({ root, worker, limits: { runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('transport failure');
    const state = await runner.execute();
    assert.equal(state.status, 'planning-failed');
    assert.match(state.lastError, /websocket connection denied/);
    assert.match(await fs.readFile(runner.reportFile, 'utf8'), /planning-failed/);
  } finally { await runner.release(); }
});

test('metered worker missing planning usage cannot dispatch coding calls', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one')]); worker.requiresUsage = true;
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('unknown planning usage'); const state = await runner.execute();
    assert.deepEqual(worker.calls, []); assert.equal(state.budget.unaccountedCalls, 1);
    assert.match(state.tasks[0].lastError, /unaccounted.*usage/i);
  } finally { await runner.release(); }
});

test('metered partial coding usage is counted and prevents further dispatch', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one'), task('two')]); worker.requiresUsage = true;
  worker.plan = async () => ({ plan: { tasks: worker.tasks }, usage: { totalTokens: 4, complete: true } });
  worker.execute = async (task) => { worker.calls.push(task.id); return { code: 1, stderr: 'interrupted', usage: { totalTokens: 7, complete: false } }; };
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('partial usage'); const state = await runner.execute();
    assert.deepEqual(worker.calls, ['one']); assert.equal(state.budget.tokensUsed, 11);
    assert.equal(state.budget.unaccountedCalls, 1); assert.match(state.tasks[1].lastError, /unaccounted.*usage/i);
  } finally { await runner.release(); }
});

test('failed planning records observed usage before returning failure', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = { requiresUsage: true, plan: async () => { throw Object.assign(new Error('provider failed'), { usage: { totalTokens: 7, complete: false } }); } };
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('failed planning'); const state = await runner.execute();
    assert.equal(state.budget.tokensUsed, 7); assert.equal(state.budget.unaccountedCalls, 1);
    assert.equal(state.status, 'planning-failed'); assert.match(await fs.readFile(runner.reportFile, 'utf8'), /unaccounted.*1/i);
  } finally { await runner.release(); }
});

test('crash after dispatch reservation leaves durable unknown usage on resume', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one')]); worker.requiresUsage = true;
  worker.plan = async () => ({ plan: { tasks: worker.tasks }, usage: { totalTokens: 4, complete: true } });
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('resume pending usage'); await runner.beginWorkerCall();
    assert.equal((await readJson(runner.stateFile)).budget.pendingUsage, true);
    await runner.recover(); const state = await runner.execute();
    assert.deepEqual(worker.calls, []); assert.equal(state.budget.unaccountedCalls, 1);
    assert.equal(state.budget.pendingUsage, false); assert.equal(state.budget.tokensUsed, 4);
  } finally { await runner.release(); }
});

test('invalid numeric usage cannot silently become a usable budget', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one')]); worker.requiresUsage = true;
  worker.plan = async () => ({ plan: { tasks: worker.tasks }, usage: { totalTokens: '12', complete: true } });
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('invalid usage'); const state = await runner.execute();
    assert.deepEqual(worker.calls, []); assert.equal(state.budget.tokensUsed, 0); assert.equal(state.budget.unaccountedCalls, 1);
  } finally { await runner.release(); }
});

test('thrown coding request leaves unaccounted usage and stops retry', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one')]); worker.requiresUsage = true;
  worker.plan = async () => ({ plan: { tasks: worker.tasks }, usage: { totalTokens: 4, complete: true } });
  worker.execute = async (task) => { worker.calls.push(task.id); throw new Error('lost response'); };
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('lost response'); const state = await runner.execute();
    assert.deepEqual(worker.calls, ['one']); assert.equal(state.budget.unaccountedCalls, 1);
    assert.equal(state.budget.pendingUsage, false); assert.equal(state.tasks[0].status, 'blocked');
  } finally { await runner.release(); }
});

test('legacy metered run cannot resume with unproven historical accounting', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one')]); worker.requiresUsage = true;
  worker.plan = async () => ({ plan: { tasks: worker.tasks }, usage: { totalTokens: 4, complete: true } });
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('legacy usage');
    runner.state.budget = { maxWorkerCalls: 40, workerCallsUsed: 1, maxTotalTokens: 500000, tokensUsed: 4 };
    await runner.persist(); await runner.recover(); const state = await runner.execute();
    assert.deepEqual(worker.calls, []); assert.equal(state.budget.unaccountedCalls, 1);
    assert.equal(state.budget.tokensUsed, 4);
  } finally { await runner.release(); }
});

test('last successfully verified task cannot hide incomplete usage accounting in overall status', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('one')]); worker.requiresUsage = true;
  worker.plan = async () => ({ plan: { tasks: worker.tasks }, usage: { totalTokens: 4, complete: true } });
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('last task missing usage'); const state = await runner.execute();
    assert.equal(state.tasks[0].status, 'completed'); assert.equal(state.budget.unaccountedCalls, 1);
    assert.equal(state.status, 'completed-with-blockers');
  } finally { await runner.release(); }
});

for (const status of ['planning', 'planning-failed', 'provider-limited']) {
  test(`resume cannot report an empty ${status} run as completed`, async (t) => {
    const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
    const worker = new MockWorker(root, [task('one')]);
    const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
    try {
      await runner.initialize('interrupted plan');
      runner.state.tasks = []; runner.state.status = status;
      if (status === 'planning') await runner.beginWorkerCall();
      else await runner.persist();
      await runner.recover(); const result = await runner.execute();
      assert.equal(result.status, status === 'planning' ? 'planning-failed' : status);
      assert.deepEqual(worker.calls, []);
    } finally { await runner.release(); }
  });
}

for (const [name, corrupt] of [
  ['missing deadline', state => delete state.deadlineAt],
  ['invalid deadline', state => { state.deadlineAt = 'invalid'; }],
  ['changed budget ceiling', state => { state.budget.maxWorkerCalls++; }],
  ['invalid token count', state => { state.budget.tokensUsed = -1; }],
  ['missing accounting counter', state => { delete state.budget.unaccountedCalls; }],
  ['inconsistent call tally', state => { state.budget.reportedCalls++; }],
  ['missing saved runtime limit', state => { delete state.limits.taskTimeoutMs; }],
]) {
  test(`resume refuses ${name}`, async (t) => {
    const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
    const worker = new MockWorker(root, [task('one')]);
    const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
    try {
      await runner.initialize('saved budget integrity'); corrupt(runner.state); await runner.persist();
      await assert.rejects(() => runner.recover(), /saved|persisted|deadline|budget|accounting/i);
      assert.deepEqual(worker.calls, []);
    } finally { await runner.release(); }
  });
}

test('invalid direct runner limits are rejected before planning', async () => {
  for (const limits of [{maxWorkerCalls: 0}, {maxTotalTokens: NaN}, {taskTimeoutMs: 2147483648}, {runTimeoutMs: 2147483648}, {maxRetries: -1}]) {
    assert.throws(() => new AutonomousRunner({ root: '.', worker: {}, limits }), /invalid.*limit/i);
  }
});

test('resume restores saved limits to a Codex worker rather than using CLI defaults', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const { CodexWorker } = await import('../src/worker.mjs');
  const worker = new MockWorker(root, [task('one')]);
  const first = new AutonomousRunner({ root, worker, limits: { taskTimeoutMs: 1234, maxOutputBytes: 5678 } });
  await first.acquire();
  try { await first.initialize('saved limits'); } finally { await first.release(); }
  const resumedWorker = new CodexWorker({root, timeoutMs: 1200000, maxOutputBytes: 2000000});
  const resumed = new AutonomousRunner({root, worker: resumedWorker});
  await resumed.acquire();
  try {
    await resumed.recover();
    assert.equal(resumedWorker.timeoutMs, 1234);
    assert.equal(resumedWorker.maxOutputBytes, 5678);
  } finally { await resumed.release(); }
});

// A stop observed during planning/dispatch must not be mistaken for a deadline
// or allow another worker call, even when a worker returns a successful result.
test('emergency stop interrupts active planning and is durably reported', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('never')]);
  let timer;
  const runner = new AutonomousRunner({ root, worker, limits: { runTimeoutMs: 30000 } });
  worker.plan = (_objective, _log, signal) => new Promise((resolve, reject) => {
    timer = setTimeout(() => reject(new Error('planning stop test guard expired')), 1500);
    signal.addEventListener('abort', () => { clearTimeout(timer); reject(new Error('planning interrupted')); }, { once: true });
    void fs.writeFile(runner.stopFile, 'stop').catch(reject);
  });
  await runner.acquire();
  try {
    await runner.initialize('stop planning');
    assert.equal(runner.state.status, 'stopped');
    assert.match(runner.state.lastError, /emergency stop/i);
    assert.equal(runner.abort.signal.aborted, true);
    const state = await runner.execute();
    assert.equal(state.status, 'stopped');
    assert.equal((await readJson(runner.stateFile)).status, 'stopped');
    assert.deepEqual(worker.calls, []);
  } finally { clearTimeout(timer); await runner.release(); }
});

test('planner success returned after a stop is not accepted', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('never')]);
  const runner = new AutonomousRunner({ root, worker });
  worker.plan = async () => {
    await fs.writeFile(runner.stopFile, 'stop');
    return { tasks: worker.tasks };
  };
  await runner.acquire();
  try {
    await runner.initialize('stop before plan admission');
    assert.equal(runner.state.status, 'stopped');
    assert.deepEqual(runner.state.tasks, []);
    assert.deepEqual(worker.calls, []);
  } finally { await runner.release(); }
});

for (const phase of ['planning', 'coding']) {
  test(`stop during ${phase} call reservation prevents dispatch`, async (t) => {
    const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
    const worker = new MockWorker(root, [task('never')]);
    let plans = 0;
    const originalPlan = worker.plan.bind(worker);
    worker.plan = async (...args) => { plans++; return originalPlan(...args); };
    const runner = new AutonomousRunner({ root, worker });
    const begin = runner.beginWorkerCall.bind(runner);
    runner.beginWorkerCall = async () => {
      await begin();
      if (runner.state.budget.workerCallsUsed === (phase === 'planning' ? 1 : 2)) await fs.writeFile(runner.stopFile, 'stop');
    };
    await runner.acquire();
    try {
      await runner.initialize('stop after reservation');
      const state = await runner.execute();
      assert.equal(state.status, 'stopped');
      assert.equal(plans, phase === 'planning' ? 0 : 1);
      assert.deepEqual(worker.calls, []);
      assert.equal(state.budget.pendingUsage, false);
    } finally { await runner.release(); }
  });
}

test('a stop observed in memory cannot be erased during the active run', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first'), task('never')]);
  const runner = new AutonomousRunner({ root, worker });
  worker.execute = async (current, context) => {
    worker.calls.push(current.id);
    await fs.writeFile(path.join(context.workspaceRoot, 'candidate.txt'), 'not admitted');
    await fs.writeFile(runner.stopFile, 'stop');
    assert.equal(await runner.isStopped(), true);
    await fs.unlink(runner.stopFile);
    return { code: 0, stdout: '', stderr: '' };
  };
  await runner.acquire();
  try {
    await runner.initialize('sticky stop');
    const state = await runner.execute();
    assert.equal(state.status, 'stopped');
    assert.deepEqual(state.tasks.map(t => t.status), ['stopped', 'stopped']);
    assert.deepEqual(worker.calls, ['first']);
    await assert.rejects(() => fs.access(path.join(root, 'candidate.txt')), { code: 'ENOENT' });
  } finally { await runner.release(); }
});

test('clear-stop refuses to clear a latch while another runner holds the lock', async (t) => {
  const { main } = await import('../src/cli.mjs');
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const runner = new AutonomousRunner({ root, worker: {} });
  await runner.acquire();
  await fs.writeFile(runner.stopFile, 'stop');
  try {
    await assert.rejects(() => main(['clear-stop', '--root', root]), /another autonomous runner/i);
    assert.equal(await fs.readFile(runner.stopFile, 'utf8'), 'stop');
  } finally { await runner.release(); }
  await main(['clear-stop', '--root', root]);
  await assert.rejects(() => fs.access(runner.stopFile), { code: 'ENOENT' });
});

test('ambiguous stop-latch read fails closed instead of treating it as clear', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const runner = new AutonomousRunner({ root, worker: {} });
  // A file used as a parent yields ENOTDIR, not a missing latch.
  runner.stopFile = path.join(root, 'README.md', 'EMERGENCY_STOP');
  assert.equal(await runner.isStopped(), true);
  assert.equal(runner.abort.signal.aborted, true);
});

test('stop during checkpoint intent persistence prevents integration', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('candidate'), task('never')]);
  const runner = new AutonomousRunner({ root, worker });
  const persist = runner.persist.bind(runner);
  runner.persist = async () => {
    await persist();
    if (runner.state.tasks[0]?.status === 'checkpointing') await fs.writeFile(runner.stopFile, 'stop');
  };
  await runner.acquire();
  try {
    await runner.initialize('stop after verification');
    const state = await runner.execute();
    assert.equal(state.status, 'stopped');
    assert.deepEqual(state.tasks.map(t => t.status), ['stopped', 'stopped']);
    assert.deepEqual(worker.calls, ['candidate']);
    assert.equal((await exec('git', ['rev-parse', 'HEAD'], { cwd: root })).stdout.trim(), state.baselineHead);
    await assert.rejects(() => fs.access(path.join(root, 'candidate.txt')), { code: 'ENOENT' });
  } finally { await runner.release(); }
});

test('worker interruption without a stop file prevents later independent dispatch', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first'), task('never')]);
  worker.execute = async (current) => {
    worker.calls.push(current.id);
    return { code: 1, stdout: '', stderr: 'interrupted', stopped: true };
  };
  const runner = new AutonomousRunner({ root, worker });
  await runner.acquire();
  try {
    await runner.initialize('stop without latch');
    const state = await runner.execute();
    assert.equal(state.status, 'stopped');
    assert.deepEqual(state.tasks.map(t => t.status), ['stopped', 'stopped']);
    assert.deepEqual(worker.calls, ['first']);
  } finally { await runner.release(); }
});

for (const evidence of ['saved reason', 'legacy stopped run', 'legacy stopped task']) {
  test(`resume preserves ${evidence} and refuses later dispatch`, async (t) => {
    const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
    const worker = new MockWorker(root, [task('first'), task('later')]);
    const first = new AutonomousRunner({ root, worker }); await first.acquire();
    try {
      await first.initialize('cancelled run');
      if (evidence === 'saved reason') first.requestStop('fixture cancellation');
      else if (evidence === 'legacy stopped run') first.state.status = 'stopped';
      else first.state.tasks[0].status = 'stopped';
      await first.persist();
      if (evidence === 'saved reason') assert.equal((await readJson(first.stateFile)).stopReason, 'fixture cancellation');
    } finally { await first.release(); }
    const resumed = new AutonomousRunner({ root, worker }); await resumed.acquire();
    try {
      await resumed.recover();
      const state = await resumed.execute();
      assert.equal(state.status, 'stopped');
      assert.deepEqual(state.tasks.map(t => t.status), ['stopped', 'stopped']);
      assert.deepEqual(worker.calls, []);
    } finally { await resumed.release(); }
  });
}

test('clearing a stop after interrupted active run preserves cancellation in saved state', async (t) => {
  const { main } = await import('../src/cli.mjs');
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first'), task('later')]);
  const first = new AutonomousRunner({ root, worker }); await first.acquire();
  try { await first.initialize('interrupted active run'); await fs.writeFile(first.stopFile, 'stop'); }
  finally { await first.release(); }
  await main(['clear-stop', '--root', root]);
  await assert.rejects(() => fs.access(first.stopFile), { code: 'ENOENT' });
  const resumed = new AutonomousRunner({ root, worker }); await resumed.acquire();
  try {
    await resumed.recover(); const state = await resumed.execute();
    assert.equal(state.status, 'stopped'); assert.deepEqual(worker.calls, []);
  } finally { await resumed.release(); }
  const fresh = new AutonomousRunner({ root, worker }); await fresh.acquire();
  try { await fresh.initialize('explicit fresh run'); assert.equal(fresh.state.status, 'running'); }
  finally { await fresh.release(); }
});

test('cancelled recovery retains exact integrated checkpoint without dispatching further work', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first'), task('later')]);
  const first = new AutonomousRunner({ root, worker }); await first.acquire();
  let head;
  try {
    await first.initialize('interrupted after integration');
    const persist = first.persist.bind(first);
    let intent;
    first.persist = async () => {
      await persist();
      if (first.state.tasks[0].status === 'checkpointing') intent = await readJson(first.stateFile);
    };
    await first.runTask(first.state.tasks[0]);
    assert.equal(first.state.tasks[0].status, 'completed');
    head = first.state.currentCheckpoint;
    // Simulate restart from the last saved intent before successful integration.
    first.state = intent;
    first.requestStop('fixture cancellation after integration');
    await persist();
  } finally { await first.release(); }
  const resumed = new AutonomousRunner({ root, worker }); await resumed.acquire();
  try {
    await resumed.recover(); const state = await resumed.execute();
    assert.equal(state.status, 'stopped');
    assert.deepEqual(state.tasks.map(t => t.status), ['completed', 'stopped']);
    assert.equal(state.currentCheckpoint, head);
    assert.deepEqual(worker.calls, ['first']);
    assert.equal((await exec('git', ['rev-parse', 'HEAD'], { cwd: root })).stdout.trim(), head);
  } finally { await resumed.release(); }
});

test('post-integration failure retains checkpoint intent and prevents retry until recovery', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first'), task('later', ['first'])]);
  const first = new AutonomousRunner({ root, worker }); await first.acquire();
  let head;
  try {
    await first.initialize('recover uncertain integration');
    const integrate = first.integrateCheckpoint?.bind(first);
    first.integrateCheckpoint = async (...args) => {
      await integrate(...args);
      throw new Error('simulated post-merge acknowledgement failure');
    };
    await assert.rejects(() => first.execute(), /checkpoint.*recovery/i);
    const saved = await readJson(first.stateFile);
    head = (await exec('git', ['rev-parse', 'HEAD'], { cwd: root })).stdout.trim();
    assert.notEqual(head, saved.currentCheckpoint);
    assert.equal(saved.tasks[0].status, 'checkpointing');
    assert.deepEqual(worker.calls, ['first']);
    await assert.rejects(() => first.execute(), /checkpoint.*recover/i);
  } finally { await first.release(); }
  const resumed = new AutonomousRunner({ root, worker }); await resumed.acquire();
  try {
    await resumed.recover();
    assert.equal(resumed.state.tasks[0].commit, head);
    assert.equal(resumed.state.tasks[0].status, 'completed');
    const state = await resumed.execute();
    assert.equal(state.status, 'completed');
    assert.deepEqual(worker.calls, ['first', 'later']);
  } finally { await resumed.release(); }
});

test('fresh start cannot erase checkpoint intent after completion state write failure', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first')]);
  const first = new AutonomousRunner({ root, worker }); await first.acquire();
  let head, saved;
  try {
    await first.initialize('recover lost completion write');
    const persist = first.persist.bind(first);
    first.persist = async () => {
      if (first.state.tasks[0].status === 'completed') throw new Error('simulated state write failure');
      await persist();
    };
    await assert.rejects(() => first.execute(), /state write failure/);
    saved = await readJson(first.stateFile);
    head = (await exec('git', ['rev-parse', 'HEAD'], { cwd: root })).stdout.trim();
    assert.notEqual(head, saved.currentCheckpoint);
    assert.equal(saved.tasks[0].status, 'checkpointing');
  } finally { await first.release(); }
  const next = new AutonomousRunner({ root, worker }); await next.acquire();
  try {
    await assert.rejects(() => next.initialize('must not overwrite intent'), /checkpoint.*recover/i);
    assert.deepEqual(await readJson(next.stateFile), saved);
    await next.recover();
    assert.equal(next.state.tasks[0].commit, head);
    assert.equal((await next.execute()).status, 'completed');
    assert.deepEqual(worker.calls, ['first']);
  } finally { await next.release(); }
});

test('expired recovery reconciles integrated checkpoint without dispatching later work', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first'), task('later')]);
  const first = new AutonomousRunner({ root, worker }); await first.acquire();
  let head;
  try {
    await first.initialize('recover expired intent');
    const persist = first.persist.bind(first);
    let intent;
    first.persist = async () => {
      await persist();
      if (first.state.tasks[0].status === 'checkpointing') intent = await readJson(first.stateFile);
    };
    await first.runTask(first.state.tasks[0]);
    head = first.state.currentCheckpoint;
    first.state = intent;
    first.state.startedAt = new Date(Date.now() - 10000).toISOString();
    first.state.deadlineAt = Date.now() - 1000;
    await persist();
  } finally { await first.release(); }
  const next = new AutonomousRunner({ root, worker }); await next.acquire();
  try {
    await next.recover();
    const state = await next.execute();
    assert.equal(state.currentCheckpoint, head);
    assert.deepEqual(state.tasks.map(task => task.status), ['completed', 'blocked']);
    assert.deepEqual(worker.calls, ['first']);
    assert.equal((await readJson(next.stateFile)).tasks[0].commit, head);
  } finally { await next.release(); }
});

test('integration failure with confirmed unchanged target can use normal retry', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first')]);
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 1 } }); await runner.acquire();
  try {
    await runner.initialize('retry confirmed pre-merge failure');
    const integrate = runner.integrateCheckpoint.bind(runner);
    let integrations = 0;
    runner.integrateCheckpoint = async (...args) => {
      if (++integrations === 1) throw new Error('simulated failure before merge');
      return integrate(...args);
    };
    const state = await runner.execute();
    assert.equal(state.status, 'completed');
    assert.equal(state.tasks[0].attempts, 2);
    assert.deepEqual(worker.calls, ['first', 'first']);
  } finally { await runner.release(); }
});

test('recovery reconstructs exact checkpoint path evidence and retains candidate reference', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first')]);
  worker.execute = async (current, context) => {
    worker.calls.push(current.id);
    await fs.rename(path.join(context.workspaceRoot, 'README.md'), path.join(context.workspaceRoot, 'renamed file.md'));
    await fs.writeFile(path.join(context.workspaceRoot, 'added file.txt'), 'new\n');
    return { code: 0, stdout: '', stderr: '' };
  };
  const first = new AutonomousRunner({ root, worker }); await first.acquire();
  let saved;
  try {
    await first.initialize('recover exact path evidence');
    const integrate = first.integrateCheckpoint.bind(first);
    first.integrateCheckpoint = async (...args) => {
      await integrate(...args);
      throw new Error('simulated missing integration acknowledgement');
    };
    await assert.rejects(() => first.execute(), /recovery required/i);
    saved = (await readJson(first.stateFile)).tasks[0];
    // Extra unverified workspace bytes must neither enter evidence nor be deleted.
    await fs.writeFile(path.join(saved.workspaceRoot, 'unverified.txt'), 'retain\n');
  } finally { await first.release(); }
  const next = new AutonomousRunner({ root, worker }); await next.acquire();
  try {
    await next.recover();
    const recovered = (await readJson(next.stateFile)).tasks[0];
    const expected = ['README.md', 'added file.txt', 'renamed file.md'];
    assert.deepEqual(recovered.changed, expected);
    assert.deepEqual(recovered.checkpoint.changed, expected);
    assert.equal(recovered.workspaceRoot, undefined);
    assert.equal(recovered.retainedWorkspaces[0].directory, saved.workspaceRoot);
    assert.equal(recovered.retainedWorkspaces[0].attempt, 1);
    assert.equal(await fs.readFile(path.join(saved.workspaceRoot, 'unverified.txt'), 'utf8'), 'retain\n');
    await next.execute();
    assert.match(await fs.readFile(next.reportFile, 'utf8'), /retained workspace/i);
    assert.deepEqual(worker.calls, ['first']);
  } finally { await next.release(); }
});

test('interrupted pre-integration retry preserves the previous workspace reference and bytes', async (t) => {
  const { createAttemptWorkspace } = await import('../src/workspace.mjs');
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first')]);
  const first = new AutonomousRunner({ root, worker }); await first.acquire();
  let directory;
  try {
    await first.initialize('recover prior attempt without deleting evidence');
    const current = first.state.tasks[0];
    current.status = 'running'; current.attempts = 1; current.beforeHead = first.state.currentCheckpoint;
    directory = await createAttemptWorkspace({ root, runDir: first.runDir, runId: first.state.runId, taskId: current.id, attempt: 1, base: current.beforeHead });
    current.workspaceRoot = directory;
    await fs.writeFile(path.join(directory, 'interrupted.txt'), 'unverified\n');
    await first.persist();
  } finally { await first.release(); }
  const next = new AutonomousRunner({ root, worker }); await next.acquire();
  try {
    await next.recover();
    const state = await next.execute();
    assert.equal(state.status, 'completed');
    assert.equal(state.tasks[0].attempts, 2);
    assert.equal(state.tasks[0].retainedWorkspaces[0].directory, directory);
    assert.equal(state.tasks[0].workspaceRoot, undefined);
    assert.equal(await fs.readFile(path.join(directory, 'interrupted.txt'), 'utf8'), 'unverified\n');
    assert.deepEqual(worker.calls, ['first']);
    // Repeated recovery must preserve, not duplicate, the inspection reference.
    await next.recover();
    assert.equal(next.state.tasks[0].retainedWorkspaces.length, 1);
  } finally { await next.release(); }
});

test('failed attempt cleanup preserves the workspace reference for inspection', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('first')]);
  let directory;
  const execute = worker.execute.bind(worker);
  worker.execute = async (current, context) => {
    directory = context.workspaceRoot;
    const result = await execute(current, context);
    // Simulate a cleanup refusal with a real locked disposable Git worktree.
    await exec('git', ['worktree', 'lock', directory], { cwd: root });
    return result;
  };
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('retain failed cleanup evidence');
    const state = await runner.execute();
    assert.equal(state.status, 'completed');
    assert.ok(state.tasks[0].cleanupError);
    assert.equal(state.tasks[0].retainedWorkspaces[0].directory, directory);
    assert.equal(state.tasks[0].workspaceRoot, undefined);
    assert.equal(await fs.readFile(path.join(directory, 'first.txt'), 'utf8'), 'done 1\n');
  } finally { await runner.release(); }
});

for (const [name, corrupt] of [
  ['missing completed tree', state => { delete state.tasks[0].checkpoint.tree; }],
  ['inconsistent completed tree', state => { state.tasks[0].verifiedTree = '0'.repeat(40); }],
  ['incorrect changed paths', state => { state.tasks[0].checkpoint.changed = ['invented.txt']; state.tasks[0].changed = ['invented.txt']; }],
  ['inconsistent verification digest', state => { state.tasks[0].verificationDigest = '0'.repeat(64); }],
  ['omitted earlier checkpoint', state => { state.tasks[0].status = 'pending'; delete state.tasks[0].checkpoint; delete state.tasks[0].commit; }],
  ['unrecorded branch advance', state => { state.currentCheckpoint = state.baselineHead; }],
]) {
  test(`completed checkpoint recovery rejects ${name}`, async (t) => {
    const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
    const worker = new MockWorker(root, [task('first'), task('second'), task('later')]);
    const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
    try {
      await runner.initialize('completed evidence integrity');
      await runner.runTask(runner.state.tasks[0]);
      await runner.runTask(runner.state.tasks[1]);
      corrupt(runner.state); await runner.persist();
      const saved = await readJson(runner.stateFile);
      await assert.rejects(() => runner.recover(), /checkpoint/i);
      assert.deepEqual(await readJson(runner.stateFile), saved);
      assert.deepEqual(worker.calls, ['first', 'second']);
    } finally { await runner.release(); }
  });
}

test('completed checkpoint chain follows execution order, not planner order', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('second', ['first']), task('first')]);
  const runner = new AutonomousRunner({ root, worker }); await runner.acquire();
  try {
    await runner.initialize('out of order checkpoint plan'); await runner.execute();
    const saved = await readJson(runner.stateFile);
    await runner.recover();
    assert.equal(runner.state.currentCheckpoint, saved.currentCheckpoint);
    assert.deepEqual(worker.calls, ['first', 'second']);
    assert.equal((await runner.execute()).status, 'completed');
  } finally { await runner.release(); }
});

test('verification log evidence is isolated per retry and retained in attempt history', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('retry-logs')]);
  worker.execute = async (current, context) => {
    const marker = `attempt-marker-${current.attempts}`;
    await fs.writeFile(path.join(context.workspaceRoot, 'test', 'smoke.test.mjs'), `import test from 'node:test';\nimport assert from 'node:assert/strict';\ntest('${marker}', () => assert.equal(${current.attempts}, 2));\n`);
    return { code: 0, stdout: '', stderr: '' };
  };
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 1, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('retry logs');
    await runner.execute();
    const saved = await readJson(runner.stateFile);
    const current = saved.tasks[0];
    assert.equal(current.status, 'completed');
    assert.equal(current.history.length, 2);
    const [first, second] = current.history;
    assert.ok(first.verificationLogDirectory && second.verificationLogDirectory);
    assert.notEqual(first.verificationLogDirectory, second.verificationLogDirectory);
    const a = await fs.readFile(path.join(runner.runDir, first.verificationLogDirectory, 'verify-1.log'), 'utf8');
    const b = await fs.readFile(path.join(runner.runDir, second.verificationLogDirectory, 'verify-1.log'), 'utf8');
    assert.match(a, /attempt-marker-1/); assert.doesNotMatch(a, /attempt-marker-2/);
    assert.match(b, /attempt-marker-2/); assert.doesNotMatch(b, /attempt-marker-1/);
    assert.match(first.failure, /verification failed/);
  } finally { await runner.release(); }
});

test('new runs with the same task ID retain separate planner, worker and verification logs', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const outputs = [];
  for (const marker of ['first-run-marker', 'second-run-marker']) {
    const worker = new MockWorker(root, [task('repeat-logs')]);
    worker.plan = async (_objective, log) => {
      await fs.mkdir(path.dirname(log), { recursive: true });
      await fs.appendFile(log, marker); outputs.push({ planner: log });
      return { tasks: worker.tasks };
    };
    worker.execute = async (_current, context, log) => {
      await fs.appendFile(log, marker); outputs.at(-1).worker = log;
      await fs.writeFile(path.join(context.workspaceRoot, 'test', 'smoke.test.mjs'), `import test from 'node:test';\ntest('${marker}', () => {});\n`);
      return { code: 0, stdout: '', stderr: '' };
    };
    const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
    await runner.acquire();
    try {
      await runner.initialize(marker); await runner.execute();
      assert.equal(runner.state.status, 'completed');
      outputs.at(-1).verification = path.join(runner.runDir, runner.state.tasks[0].history[0].verificationLogDirectory || '', 'verify-1.log');
    } finally { await runner.release(); }
  }
  for (const key of ['planner', 'worker', 'verification']) {
    assert.notEqual(outputs[0][key], outputs[1][key]);
    const first = await fs.readFile(outputs[0][key], 'utf8');
    const second = await fs.readFile(outputs[1][key], 'utf8');
    assert.match(first, /first-run-marker/); assert.doesNotMatch(first, /second-run-marker/);
    assert.match(second, /second-run-marker/); assert.doesNotMatch(second, /first-run-marker/);
  }
});

test('pre-existing attempt log directory refuses dispatch without modifying evidence', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const worker = new MockWorker(root, [task('collision')]);
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('log collision');
    const directory = path.join(runner.logsDir, runner.state.runId, 'collision-attempt-1');
    await fs.mkdir(directory, { recursive: true });
    const old = path.join(directory, 'worker.log');
    await fs.writeFile(old, 'retained evidence');
    await assert.rejects(() => runner.execute(), /EEXIST/);
    assert.deepEqual(worker.calls, []);
    assert.equal(await fs.readFile(old, 'utf8'), 'retained evidence');
  } finally { await runner.release(); }
});

for (const phase of ['during worker', 'after worker return']) {
  test(`interrupted attempt preserves durable log reference ${phase}`, async (t) => {
    const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
    const worker = new MockWorker(root, [task('interrupted-log')]);
    let during, returned, logFile, directory;
    const first = new AutonomousRunner({ root, worker, limits: { maxRetries: 0 } });
    worker.execute = async (current, context, log) => {
      worker.calls.push(current.id);
      directory = context.workspaceRoot; logFile = log;
      await fs.writeFile(log, 'retained worker output\n');
      during = await readJson(first.stateFile);
      return { code: 7, stdout: '', stderr: 'fixture failure', timedOut: false, stopped: false };
    };
    const account = first.accountUsage.bind(first);
    first.accountUsage = async (...args) => {
      await account(...args);
      if (first.state.tasks[0]?.status === 'running') returned = await readJson(first.stateFile);
    };
    await first.acquire();
    try {
      await first.initialize('durable worker attempt evidence');
      await first.execute();
      const snapshot = phase === 'during worker' ? during : returned;
      const saved = snapshot.tasks[0];
      assert.equal(saved.workspaceRoot, directory);
      assert.equal(saved.history.length, 1);
      assert.equal(path.join(first.runDir, saved.history[0].log), logFile);
      if (phase === 'during worker') {
        assert.equal(saved.history[0].outcome, 'pending');
        assert.equal(saved.history[0].exitCode, undefined);
      } else {
        assert.equal(saved.history[0].outcome, 'returned');
        assert.equal(saved.history[0].exitCode, 7);
      }
      // Replay a real persisted snapshot, rather than fabricate worker output.
      first.state = snapshot; await first.persist();
    } finally { await first.release(); }
    const next = new AutonomousRunner({ root, worker }); await next.acquire();
    try {
      await next.recover();
      const record = next.state.tasks[0].history[0];
      assert.equal(record.outcome, phase === 'during worker' ? 'interrupted' : 'returned');
      assert.equal(record.exitCode, phase === 'during worker' ? undefined : 7);
      assert.ok(record.interruptedAt);
      assert.equal(await fs.readFile(path.join(next.runDir, record.log), 'utf8'), 'retained worker output\n');
      assert.equal(next.state.tasks[0].retainedWorkspaces[0].directory, directory);
      await next.recover();
      assert.deepEqual(next.state.tasks[0].history, [record]);
      assert.deepEqual(worker.calls, ['interrupted-log']);
    } finally { await next.release(); }
  });
}

test('starting a fresh run preserves exact previous state and attempt evidence', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const first = new AutonomousRunner({ root, worker: new MockWorker(root, [task('old-run')]) });
  await first.acquire();
  let previous, archive;
  try {
    await first.initialize('old objective'); await first.execute();
    previous = await fs.readFile(first.stateFile);
    archive = path.join(first.runLogDirectory(), 'retired-state.json');
  } finally { await first.release(); }
  const fresh = new AutonomousRunner({ root, worker: new MockWorker(root, [task('new-run')]) });
  await fresh.acquire();
  try {
    await fresh.initialize('new objective'); await fresh.execute();
    assert.deepEqual(await fs.readFile(archive), previous);
    const old = JSON.parse(previous);
    assert.equal(old.tasks[0].status, 'completed');
    assert.ok(old.tasks[0].history[0].verificationLogDirectory);
    assert.notEqual(fresh.state.runId, old.runId);
    assert.equal(fresh.state.status, 'completed');
  } finally { await fresh.release(); }
});

for (const matches of [true, false]) {
  test(`existing retired state ${matches ? 'identical snapshot is reusable' : 'conflict refuses fresh planning'}`, async (t) => {
    const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
    const first = new AutonomousRunner({ root, worker: new MockWorker(root, [task('prior')]) });
    await first.acquire();
    let previous, archive, retained;
    try {
      await first.initialize('prior objective');
      previous = await fs.readFile(first.stateFile);
      archive = path.join(first.runLogDirectory(), 'retired-state.json');
      retained = matches ? previous : Buffer.from('conflicting historical evidence');
      await fs.writeFile(archive, retained, { flag: 'wx' });
    } finally { await first.release(); }
    const worker = new MockWorker(root, [task('fresh')]);
    let planned = 0;
    const plan = worker.plan.bind(worker);
    worker.plan = async (...args) => { planned++; return plan(...args); };
    const fresh = new AutonomousRunner({ root, worker }); await fresh.acquire();
    try {
      if (matches) {
        await fresh.initialize('new objective');
        assert.equal(planned, 1);
      } else {
        await assert.rejects(() => fresh.initialize('new objective'), /retired state.*conflict/i);
        assert.equal(planned, 0);
        assert.deepEqual(await fs.readFile(first.stateFile), previous);
      }
      assert.deepEqual(await fs.readFile(archive), retained);
    } finally { await fresh.release(); }
  });
}

// A planner can supply a long identifier whose normalization truncates
// directly on a separator. The resulting ID must be safe to reuse everywhere.
test('normalized task IDs remain canonical at the length boundary', () => {
  const prefix = 'a'.repeat(47);
  const result = safeId(`${prefix}--tail`);
  assert.equal(result, prefix);
  assert.equal(safeId(result, ''), result);
  assert.equal(safeId('___', ''), '');
  assert.equal(safeId('B'.repeat(60)), 'b'.repeat(48));
});

test('long planner IDs retain exact dependency and log bindings during execution', async (t) => {
  const root = await repository(); t.after(() => fs.rm(root, { recursive: true, force: true }));
  const prefix = 'a'.repeat(47);
  const supplied = `${prefix}-suffix`;
  const worker = new MockWorker(root, [task(supplied), task('dependent', [supplied])]);
  const runner = new AutonomousRunner({ root, worker, limits: { maxRetries: 0, runTimeoutMs: 30000 } });
  await runner.acquire();
  try {
    await runner.initialize('canonical identifiers');
    const state = await runner.execute();
    assert.equal(state.status, 'completed');
    assert.deepEqual(worker.calls, [prefix, 'dependent']);
    assert.deepEqual(state.tasks[1].dependencies, [prefix]);
    assert.equal(state.tasks[0].history[0].log, path.join('logs', state.runId, `${prefix}-attempt-1`, 'worker.log'));
  } finally { await runner.release(); }
});

test('long planner ID collisions are refused after canonical truncation', () => {
  const prefix = 'a'.repeat(47);
  const runner = new AutonomousRunner({ root: process.cwd(), worker: {} });
  assert.throws(() => runner.validatePlan({ tasks: [task(prefix), task(`${prefix}-suffix`)] }), /duplicate task id/);
});
