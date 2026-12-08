import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath, pathToFileURL } from 'node:url';

const exec = promisify(execFile);
const here = path.dirname(fileURLToPath(import.meta.url));
const runnerBin = path.resolve(here, '..', 'bin', 'dakzo-autonomous.mjs');
const evidenceFile = path.resolve(here, '..', 'evidence', 'authenticated-demo-result.json');

async function git(root, args) { return (await exec('git', args, { cwd: root, maxBuffer: 10_000_000 })).stdout.trim(); }

async function createRepository() {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-authenticated-e2e-'));
  await git(root, ['init', '-b', 'development/demo']);
  await git(root, ['config', 'user.name', 'DAKZO Demo']);
  await git(root, ['config', 'user.email', 'demo@example.invalid']);
  await fs.mkdir(path.join(root, 'lib'));
  await fs.mkdir(path.join(root, 'test'));
  await fs.writeFile(path.join(root, '.gitignore'), '.autonomous/\n');
  await fs.writeFile(path.join(root, 'lib', 'round.mjs'), 'export function roundNearest(value) { return Math.floor(value); }\n');
  await fs.writeFile(path.join(root, 'test', 'round.test.mjs'), "import test from 'node:test';\nimport assert from 'node:assert/strict';\nimport { roundNearest } from '../lib/round.mjs';\ntest('roundNearest rounds upward at six tenths', () => assert.equal(roundNearest(1.6), 2));\ntest('roundNearest rounds downward below one half', () => assert.equal(roundNearest(1.4), 1));\n");
  await fs.writeFile(path.join(root, 'README.md'), '# Disposable DAKZO autonomous demo\n');
  await git(root, ['add', '.']);
  await git(root, ['commit', '-m', 'fixture: seed failing rounding defect']);
  assert.equal(await git(root, ['remote']), '', 'synthetic repository must have no remotes');
  return root;
}

async function main() {
  const root = await createRepository();
  const keep = process.env.DAKZO_KEEP_E2E === '1';
  try {
    const initial = await exec(process.execPath, ['--test', 'test/round.test.mjs'], { cwd: root }).then(() => null, (error) => error);
    assert.ok(initial && initial.code !== 0, 'seeded repair test must fail before the autonomous run');
    const objective = [
      'Complete exactly two ordered tasks without asking questions.',
      'Task 1: diagnose and repair the seeded roundNearest defect in lib/round.mjs; verify with test/round.test.mjs.',
      'Task 2: after Task 1, implement lib/clamp.mjs exporting clamp(value, min, max), add meaningful boundary and passthrough tests in test/clamp.test.mjs, and verify with test/clamp.test.mjs.',
      'Use structured node-test verification specifications with those exact test files. Do not combine the tasks.'
    ].join(' ');
    const run = await exec(process.execPath, [runnerBin, 'start', '--root', root, '--objective', objective,
      '--max-tasks', '4', '--max-retries', '2', '--max-worker-calls', '8', '--max-total-tokens', '300000',
      '--task-timeout-ms', '300000', '--run-timeout-ms', '900000'], { cwd: root, timeout: 930000, maxBuffer: 20_000_000 }).catch((error) => error);
    const state = JSON.parse(await fs.readFile(path.join(root, '.autonomous', 'state.json'), 'utf8'));
    const baseEvidence = {
      repository: keep ? root : '(disposed)', noRemotes: (await git(root, ['remote'])) === '', initialRepairTestFailed: true,
      status: state.status, lastError: state.lastError, budget: state.budget,
      runnerExitCode: run.code || 0, runnerStdout: String(run.stdout || '').trim(), runnerStderrTail: String(run.stderr || '').trim().split(/\r?\n/).slice(-12)
    };
    await fs.mkdir(path.dirname(evidenceFile), { recursive: true });
    await fs.writeFile(evidenceFile, `${JSON.stringify(baseEvidence, null, 2)}\n`);
    assert.equal(state.status, 'completed');
    assert.equal(state.tasks.length, 2, 'planner must preserve repair then continuation as two tasks');
    assert.ok(state.tasks.every((task) => task.status === 'completed'));
    assert.ok(state.tasks.every((task) => task.checkpoint?.commit && task.checkpoint?.verificationDigest));
    assert.equal(await git(root, ['remote']), '', 'runner must not add remotes');
    const subjects = (await git(root, ['log', '-2', '--format=%s'])).split(/\r?\n/);
    assert.equal(subjects.length, 2);
    assert.ok(subjects.every((subject) => subject.startsWith('autonomous(')));
    const trailers = await git(root, ['log', '-2', '--format=%B%n---']);
    assert.match(trailers, /DAKZO-Run:/);
    assert.match(trailers, /DAKZO-Verification: [a-f0-9]{64}/);
    const tests = await exec(process.execPath, ['--test', 'test/round.test.mjs', 'test/clamp.test.mjs'], { cwd: root, maxBuffer: 10_000_000 });
    const passCount = Number(tests.stdout.match(/# pass (\d+)\b/)?.[1] || 0);
    assert.ok(passCount >= 3, `expected at least three meaningful tests, observed ${passCount}`);
    const { clamp } = await import(pathToFileURL(path.join(root, 'lib', 'clamp.mjs')).href);
    assert.deepEqual([clamp(-1, 0, 10), clamp(4, 0, 10), clamp(11, 0, 10)], [0, 4, 10]);
    const evidence = {
      repository: keep ? root : '(disposed)',
      noRemotes: true,
      initialRepairTestFailed: true,
      status: state.status,
      tasks: state.tasks.map(({ id, status, attempts, commit, changed, checkpoint }) => ({ id, status, attempts, commit, changed, verificationDigest: checkpoint.verificationDigest })),
      budget: state.budget,
      checkpointSubjects: subjects,
      finalTests: `# pass ${passCount}`,
      runnerStdout: run.stdout.trim(),
      runnerProgressTail: run.stderr.trim().split(/\r?\n/).slice(-8)
    };
    await fs.writeFile(evidenceFile, `${JSON.stringify(evidence, null, 2)}\n`);
    console.log(JSON.stringify(evidence, null, 2));
  } finally {
    if (!keep) await fs.rm(root, { recursive: true, force: true });
    else console.error(`Preserved demo repository: ${root}`);
  }
}

main().catch((error) => { console.error(error.stack || error.message); process.exitCode = 1; });
