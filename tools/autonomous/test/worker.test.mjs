import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { CodexWorker, resolveCodexInvocation } from '../src/worker.mjs';
import { main } from '../src/cli.mjs';
import { runProcess } from '../src/process.mjs';

async function fakeCodexInstall() {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-codex-'));
  const command = path.join(root, 'codex.cmd');
  const entry = path.join(root, 'node_modules', '@openai', 'codex', 'bin', 'codex.js');
  await fs.mkdir(path.dirname(entry), { recursive: true });
  await fs.writeFile(command, '@echo off\n');
  await fs.writeFile(entry, '// fake codex entry\n');
  return { root, command, entry };
}

test('Windows Codex command resolves to direct Node entry without PowerShell or cmd shell', async (t) => {
  const install = await fakeCodexInstall(); t.after(() => fs.rm(install.root, { recursive: true, force: true }));
  const resolved = await resolveCodexInvocation(install.command, { platform: 'win32', env: process.env });
  assert.equal(resolved.command, process.execPath);
  assert.deepEqual(resolved.prefixArgs, [install.entry]);
});

test('Codex planning requests read-only sandbox, ignores optional connectors, and records usage', async (t) => {
  const install = await fakeCodexInstall(); t.after(() => fs.rm(install.root, { recursive: true, force: true }));
  let captured;
  const processRunner = async (command, args, options) => {
    captured = { command, args, options };
    return {
      code: 0, stderr: '', timedOut: false, stopped: false,
      stdout: `${JSON.stringify({ type: 'turn.started' })}\n${JSON.stringify({ type: 'item.completed', item: { type: 'agent_message', text: '{"assumptions":[],"tasks":[{"id":"x","title":"x","description":"x","dependencies":[],"verification":[{"kind":"node-test","files":["test/x.test.mjs"]}]}]}' } })}\n${JSON.stringify({ type: 'turn.completed', usage: { input_tokens: 10, output_tokens: 5 } })}\n`
    };
  };
  const worker = new CodexWorker({ root: install.root, command: install.command, timeoutMs: 5000, processRunner, platform: 'win32' });
  const response = await worker.plan('make x', path.join(install.root, 'plan.log'), new AbortController().signal);
  assert.equal(response.usage.totalTokens, 15);
  assert.equal(response.plan.tasks[0].verification[0].kind, 'node-test');
  assert.equal(captured.command, process.execPath);
  assert.ok(captured.args.includes('--ignore-user-config'));
  assert.deepEqual(captured.args.slice(captured.args.indexOf('--sandbox'), captured.args.indexOf('--sandbox') + 2), ['--sandbox', 'read-only']);
  assert.ok(!captured.args.some((arg) => arg.includes('dangerously')));
  assert.equal(captured.options.env.DAKZO_AUTONOMOUS_ACTIVE.length > 0, true);
});

test('Codex coding invocation grants noninteractive workspace writes in the attempt worktree', async (t) => {
  const install = await fakeCodexInstall(); t.after(() => fs.rm(install.root, { recursive: true, force: true }));
  const workspaceRoot = path.join(install.root, 'attempt-worktree');
  await fs.mkdir(workspaceRoot);
  let captured;
  const worker = new CodexWorker({
    root: install.root, command: install.command, timeoutMs: 5000, platform: 'win32',
    processRunner: async (command, args, options) => {
      captured = { command, args, options };
      return { code: 0, stdout: '{"type":"turn.completed"}\n', stderr: '', timedOut: false, stopped: false };
    }
  });

  await worker.execute(
    { id: 'repair', title: 'Repair', description: 'Repair the defect', verification: [] },
    { objective: 'Repair the defect', workspaceRoot, runId: 'run-1' },
    path.join(install.root, 'coding.log'),
    new AbortController().signal
  );

  const approval = captured.args.indexOf('--ask-for-approval');
  const exec = captured.args.indexOf('exec');
  const cd = captured.args.indexOf('--cd');
  assert.deepEqual(captured.args.slice(approval, approval + 2), ['--ask-for-approval', 'never']);
  assert.ok(approval < exec, 'approval policy must be a global option before the exec subcommand');
  assert.deepEqual(captured.args.slice(cd, cd + 2), ['--cd', path.resolve(workspaceRoot)]);
  assert.equal(captured.options.cwd, path.resolve(workspaceRoot));
  assert.deepEqual(captured.args.slice(captured.args.indexOf('--sandbox'), captured.args.indexOf('--sandbox') + 2), ['--sandbox', 'workspace-write']);
});

test('Codex provider limit output is classified without retry ambiguity', async (t) => {
  const install = await fakeCodexInstall(); t.after(() => fs.rm(install.root, { recursive: true, force: true }));
  const worker = new CodexWorker({
    root: install.root, command: install.command, timeoutMs: 5000, platform: 'win32',
    processRunner: async () => ({ code: 1, stdout: '', stderr: '429 usage limit reached; try again tomorrow', timedOut: false, stopped: false })
  });
  const result = await worker.invoke('x', path.join(install.root, 'limit.log'), new AbortController().signal, { cwd: install.root, runId: 'run-1' });
  assert.equal(result.providerLimited, true);
});

test('recursive autonomous launch is refused from a worker environment', async () => {
  const previous = process.env.DAKZO_AUTONOMOUS_ACTIVE;
  process.env.DAKZO_AUTONOMOUS_ACTIVE = 'parent-run';
  try { await assert.rejects(() => main(['start', '--objective', 'recursive']), /recursive autonomous runner launch/i); }
  finally {
    if (previous === undefined) delete process.env.DAKZO_AUTONOMOUS_ACTIVE;
    else process.env.DAKZO_AUTONOMOUS_ACTIVE = previous;
  }
});

// These fixtures deliberately return plausible JSON and a zero exit code despite
// incomplete process execution. No provider is invoked.
function incompleteWorker(resultOverrides) {
  const stdout = JSON.stringify({ item: { text: '{"assumptions":[],"tasks":[{"id":"x","title":"x","description":"x","dependencies":[],"verification":[]}]}' } }) + '\n';
  return new CodexWorker({
    root: os.tmpdir(), command: process.execPath, timeoutMs: 100,
    processRunner: async () => ({ code: 0, stdout, stderr: '', timedOut: false, stopped: false, ...resultOverrides })
  });
}

for (const flag of ['timedOut', 'stopped', 'outputTruncated']) {
  test(`planner rejects ${flag} despite zero exit and parseable plan`, async (t) => {
    const worker = incompleteWorker({ [flag]: true });
    await assert.rejects(() => worker.plan('fixture', undefined, new AbortController().signal), /incomplete worker result/);
  });
}

test('timed-out coding result cannot retain successful exit status', async (t) => {
  const worker = incompleteWorker({ timedOut: true });
  const result = await worker.execute({ id: 'x', title: 'x', description: 'x' }, { objective: 'x', workspaceRoot: os.tmpdir(), runId: 'fixture' }, undefined, new AbortController().signal);
  assert.notEqual(result.code, 0);
  assert.equal(result.timedOut, true);
  assert.match(result.stderr, /incomplete worker result/);
});

test('aborted signal prevents accepting a completed-looking plan', async (t) => {
  const worker = incompleteWorker({});
  const abort = new AbortController(); abort.abort();
  await assert.rejects(() => worker.plan('fixture', undefined, abort.signal), /incomplete worker result/);
});


test('truncated coding output is not accepted as a successful worker result', async () => {
  const worker = incompleteWorker({ outputTruncated: true });
  const result = await worker.execute({ id: 'x', title: 'x', description: 'x' }, { objective: 'x', workspaceRoot: os.tmpdir(), runId: 'fixture' }, undefined, new AbortController().signal);
  assert.equal(result.code, 1);
  assert.equal(result.outputTruncated, true);
  assert.equal(result.providerLimited, false);
});

test('pre-aborted worker never dispatches a process', async () => {
  const abort = new AbortController(); abort.abort();
  let calls = 0;
  const worker = new CodexWorker({ root: os.tmpdir(), command: process.execPath,
    processRunner: async () => { calls++; throw new Error('unexpected dispatch'); } });
  await assert.rejects(() => worker.invoke('fixture', undefined, abort.signal), /stopped before dispatch/);
  assert.equal(calls, 0);
});


test('real process output truncation cannot become a successful plan', async () => {
  const plan = JSON.stringify({ item: { text: '{"assumptions":[],"tasks":[{"id":"x","title":"x","description":"x","dependencies":[],"verification":[]}]}' } });
  const worker = new CodexWorker({ root: os.tmpdir(), command: process.execPath,
    timeoutMs: 5000, maxOutputBytes: 1024,
    processRunner: (_command, _args, options) => runProcess(process.execPath,
      ['-e', `process.stdout.write('a'.repeat(4096) + '\\n' + ${JSON.stringify(plan)} + '\\n')`], options) });
  await assert.rejects(() => worker.plan('fixture', undefined, new AbortController().signal), /incomplete worker result: truncated output/);
});

function usageWorker(events, overrides = {}) {
  return new CodexWorker({ root: os.tmpdir(), command: process.execPath,
    processRunner: async () => ({ code: 0, stderr: '', stdout: events.map(e => typeof e === 'string' ? e : JSON.stringify(e)).join('\n'), ...overrides }) });
}
const turn = usage => ({ type: 'turn.completed', usage });
const started = { type: 'turn.started' };

test('usage accounting distinguishes valid zero from missing records', async () => {
  const empty = await usageWorker([]).invoke('fixture');
  assert.deepEqual(empty.usage, { totalTokens: 0, complete: false });
  const zero = await usageWorker([started, turn({ input_tokens: 0, output_tokens: 0 })]).invoke('fixture');
  assert.deepEqual(zero.usage, { totalTokens: 0, complete: true });
});

test('usage accounting rejects invalid counts rather than coercing or subtracting them', async () => {
  for (const invalid of [{ input_tokens: '10', output_tokens: 5 }, { total_tokens: -2 }, { total_tokens: 1.5 }, { total_tokens: Number.MAX_SAFE_INTEGER + 1 }, { input_tokens: 2 }, { total_tokens: 1, input_tokens: 4, output_tokens: 2 }]) {
    const result = await usageWorker([started, turn({ total_tokens: 8 }), started, turn(invalid)]).invoke('fixture');
    assert.deepEqual(result.usage, { totalTokens: 8, complete: false });
  }
});

test('malformed or interrupted streams retain only a lower-bound observation', async () => {
  for (const [events, overrides] of [ [[started, turn({ total_tokens: 9 }), '{broken'], {}], [[started, turn({ total_tokens: 9 })], { timedOut: true }], [[started, turn({ total_tokens: 9 })], { outputTruncated: true }], [[started, turn({ total_tokens: 9 })], { code: 1 }] ]) {
    const result = await usageWorker(events, overrides).invoke('fixture');
    assert.deepEqual(result.usage, { totalTokens: 9, complete: false });
  }
});

test('usage accounting sums completed turns without counting unrelated event payloads', async () => {
  const result = await usageWorker([started, turn({ input_tokens: 10, output_tokens: 5, cached_input_tokens: 4 }), started, { type: 'item.completed', item: { usage: { total_tokens: 100 } } }, turn({ total_tokens: 3 })]).invoke('fixture');
  assert.deepEqual(result.usage, { totalTokens: 18, complete: true });
});

test('failed planning retains observed usage evidence', async () => {
  for (const overrides of [{ code: 1 }, {}]) {
    const worker = usageWorker([started, turn({ total_tokens: 9 })], overrides);
    await assert.rejects(() => worker.plan('fixture'), error => {
      assert.equal(error.usage.totalTokens, 9);
      assert.equal(error.usage.complete, !overrides.code);
      return true;
    });
  }
});

test('unrecognized top-level usage and overflowing sums are incomplete', async () => {
  const unknown = await usageWorker([started, turn({ total_tokens: 3 }), { type: 'unknown', usage: { total_tokens: 2 } }]).invoke('fixture');
  assert.deepEqual(unknown.usage, { totalTokens: 3, complete: false });
  const overflow = await usageWorker([started, turn({ total_tokens: Number.MAX_SAFE_INTEGER }), started, turn({ total_tokens: 1 })]).invoke('fixture');
  assert.deepEqual(overflow.usage, { totalTokens: Number.MAX_SAFE_INTEGER, complete: false });
});


test('direct worker invocation defaults to read-only rather than modifying the primary workspace', async () => {
  let args;
  const worker = new CodexWorker({ root: os.tmpdir(), command: process.execPath,
    processRunner: async (_command, supplied) => {
      args = supplied;
      return { code: 0, stdout: '', stderr: '' };
    } });
  await worker.invoke('inspect only');
  assert.deepEqual(args.slice(args.indexOf('--sandbox'), args.indexOf('--sandbox') + 2), ['--sandbox', 'read-only']);
});


const planFixture = JSON.stringify({ assumptions: [], tasks: [{ id: 'x', title: 'x', description: 'x', dependencies: [], verification: [] }] });
const message = text => ({ type: 'item.completed', item: { type: 'agent_message', text } });
const completed = turn({ total_tokens: 5 });

test('planner never treats tool results, reasoning, or untyped text as an agent plan', async () => {
  for (const event of [
    { type: 'item.completed', item: { type: 'command_execution', text: planFixture } },
    { type: 'item.completed', item: { type: 'reasoning', text: planFixture } },
    { type: 'item.updated', item: { type: 'agent_message', text: planFixture } },
    { text: planFixture },
    planFixture
  ]) {
    await assert.rejects(() => usageWorker([started, event, completed]).plan('fixture'), /parseable task JSON/);
  }
});

test('planner ignores later tool output rather than replacing completed agent response', async () => {
  const other = JSON.stringify({ assumptions: [], tasks: [{ id: 'other' }] });
  const worker = usageWorker([started, message(planFixture), { type: 'item.completed', item: { type: 'reasoning', text: other } }, completed]);
  assert.equal((await worker.plan('fixture')).plan.tasks[0].id, 'x');
});

test('planner does not fall back to stale draft when final agent response is invalid', async () => {
  await assert.rejects(() => usageWorker([started, message(planFixture), message('Unable to complete planning.'), completed]).plan('fixture'), /parseable task JSON/);
  await assert.rejects(() => usageWorker([started, message('Here is a draft: ' + planFixture), completed]).plan('fixture'), /parseable task JSON/);
});

test('planner requires final message to belong to a successfully completed turn', async () => {
  for (const events of [[started, message(planFixture)], [started, completed, message(planFixture)], [started, message(planFixture), { type: 'turn.failed' }], [started, message(planFixture), completed, started, completed]]) {
    await assert.rejects(() => usageWorker(events).plan('fixture'), /parseable task JSON/);
  }
});

test('planner refuses a malformed JSON event stream even with valid final-looking message', async () => {
  await assert.rejects(() => usageWorker([started, '{broken', message(planFixture), completed]).plan('fixture'), error => {
    assert.match(error.message, /parseable task JSON/);
    assert.deepEqual(error.usage, { totalTokens: 5, complete: false });
    return true;
  });
});

test('planner rejects completed messages and completion markers without an open turn', async () => {
  for (const events of [
    [message(planFixture), completed],
    [message(planFixture), { type: 'turn.started' }, completed],
    [{ type: 'turn.started' }, message(planFixture), completed, message(planFixture), completed],
    [{ type: 'turn.started' }, message(planFixture), completed, completed]
  ]) {
    await assert.rejects(() => usageWorker(events).plan('fixture'), /parseable task JSON/);
  }
});

test('planner rejects overlapping turns instead of discarding the unfinished turn', async () => {
  const started = { type: 'turn.started' };
  await assert.rejects(() => usageWorker([started, message(planFixture), started, message(planFixture), completed]).plan('fixture'), /parseable task JSON/);
});

test('planner accepts a final complete turn after an earlier complete turn', async () => {
  const started = { type: 'turn.started' };
  const later = JSON.stringify({ assumptions: [], tasks: [{ id: 'later' }] });
  const result = await usageWorker([started, message(planFixture), completed, started, message(later), completed]).plan('fixture');
  assert.equal(result.plan.tasks[0].id, 'later');
});


test('usage accounting excludes orphan and duplicate completion markers', async () => {
  const orphan = await usageWorker([turn({ total_tokens: 5 })]).invoke('fixture');
  assert.deepEqual(orphan.usage, { totalTokens: 0, complete: false });
  const duplicate = await usageWorker([started, turn({ total_tokens: 5 }), turn({ total_tokens: 5 })]).invoke('fixture');
  assert.deepEqual(duplicate.usage, { totalTokens: 5, complete: false });
});

test('usage accounting does not certify an unfinished or failed later turn', async () => {
  for (const suffix of [[started], [started, { type: 'turn.failed' }]]) {
    const result = await usageWorker([started, turn({ total_tokens: 5 }), ...suffix]).invoke('fixture');
    assert.deepEqual(result.usage, { totalTokens: 5, complete: false });
  }
});

test('overlapping turns make usage ambiguous without discarding earlier valid observations', async () => {
  const result = await usageWorker([started, turn({ total_tokens: 5 }), started, started, turn({ total_tokens: 7 })]).invoke('fixture');
  assert.deepEqual(result.usage, { totalTokens: 5, complete: false });
});
