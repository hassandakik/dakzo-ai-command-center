import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { CodexWorker, resolveCodexInvocation } from '../src/worker.mjs';
import { main } from '../src/cli.mjs';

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

test('Codex invocation keeps sandbox, ignores optional connectors, and records usage', async (t) => {
  const install = await fakeCodexInstall(); t.after(() => fs.rm(install.root, { recursive: true, force: true }));
  let captured;
  const processRunner = async (command, args, options) => {
    captured = { command, args, options };
    return {
      code: 0, stderr: '', timedOut: false, stopped: false,
      stdout: `${JSON.stringify({ type: 'turn.completed', usage: { input_tokens: 10, output_tokens: 5 } })}\n${JSON.stringify({ item: { text: '{"assumptions":[],"tasks":[{"id":"x","title":"x","description":"x","dependencies":[],"verification":[{"kind":"node-test","files":["test/x.test.mjs"]}]}]}' } })}\n`
    };
  };
  const worker = new CodexWorker({ root: install.root, command: install.command, timeoutMs: 5000, processRunner, platform: 'win32' });
  const response = await worker.plan('make x', path.join(install.root, 'plan.log'), new AbortController().signal);
  assert.equal(response.usage.totalTokens, 15);
  assert.equal(response.plan.tasks[0].verification[0].kind, 'node-test');
  assert.equal(captured.command, process.execPath);
  assert.ok(captured.args.includes('--ignore-user-config'));
  assert.deepEqual(captured.args.slice(captured.args.indexOf('--sandbox'), captured.args.indexOf('--sandbox') + 2), ['--sandbox', 'workspace-write']);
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
