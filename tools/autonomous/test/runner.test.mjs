import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { AutonomousRunner } from '../src/runner.mjs';
import { readJson } from '../src/util.mjs';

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
