import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { AutonomousRunner } from '../src/runner.mjs';
import { atomicJson, readJson } from '../src/util.mjs';

async function fixture(t) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-lock-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  const runner = () => new AutonomousRunner({ root, worker: {} });
  return { runner, root };
}

test('a runner that never acquired cannot release another runner lock', async t => {
  const { runner } = await fixture(t);
  const owner = runner(), contender = runner();
  await owner.acquire();
  try {
    const before = await fs.readFile(owner.lockFile, 'utf8');
    await contender.release();
    assert.equal(await fs.readFile(owner.lockFile, 'utf8'), before);
    await assert.rejects(contender.acquire(), /another autonomous runner/);
  } finally { await owner.release(); }
});

test('duplicate release cannot remove a successor owned lock', async t => {
  const { runner } = await fixture(t);
  const first = runner(), successor = runner();
  await first.acquire(); await first.release();
  await successor.acquire();
  try {
    const before = await fs.readFile(successor.lockFile, 'utf8');
    await first.release();
    assert.equal(await fs.readFile(successor.lockFile, 'utf8'), before);
  } finally { await successor.release(); }
});

test('a replaced lock is preserved and prevents state persistence', async t => {
  const { runner } = await fixture(t);
  const owner = runner();
  await owner.acquire();
  owner.state = { tasks: [], status: 'running' };
  const replacement = JSON.stringify({ pid: process.pid, token: 'other-owner' });
  await fs.writeFile(owner.lockFile, replacement);
  await assert.rejects(owner.persist(), /lock ownership/i);
  await assert.rejects(fs.access(owner.stateFile), { code: 'ENOENT' });
  await assert.rejects(owner.release(), /lock ownership/i);
  assert.equal(await fs.readFile(owner.lockFile, 'utf8'), replacement);
});

test('a missing lock prevents state persistence and work dispatch', async t => {
  const { runner } = await fixture(t);
  const owner = runner(); await owner.acquire();
  owner.state = { tasks: [], status: 'running' };
  await fs.unlink(owner.lockFile);
  await assert.rejects(owner.persist(), /lock ownership/i);
  await assert.rejects(owner.assertRunTarget(), /lock ownership/i);
  await assert.rejects(owner.execute(), /lock ownership/i);
});

test('an interrupted transition is not automatically reclaimed', async t => {
  const { runner } = await fixture(t);
  const owner = runner();
  await fs.mkdir(owner.runDir, { recursive: true });
  await fs.mkdir(`${owner.lockFile}.transition`);
  await assert.rejects(owner.acquire(), /lock transition/i);
  await assert.rejects(fs.access(owner.lockFile), { code: 'ENOENT' });
  await fs.access(`${owner.lockFile}.transition`);
});

test('ambiguous lock records are not automatically reclaimed', async t => {
  const { runner } = await fixture(t);
  const owner = runner();
  await fs.mkdir(owner.runDir, { recursive: true });
  for (const bad of ['{}', '{"pid":0}', '{"pid":"999999999"}', '{']) {
    await fs.writeFile(owner.lockFile, bad);
    await assert.rejects(owner.acquire());
    assert.equal(await fs.readFile(owner.lockFile, 'utf8'), bad);
  }
});

test('concurrent stale lock recovery admits exactly one cooperating contender', async t => {
  const { runner } = await fixture(t);
  const contenders = Array.from({ length: 16 }, runner);
  await fs.mkdir(contenders[0].runDir, { recursive: true });
  await fs.writeFile(contenders[0].lockFile, JSON.stringify({ pid: 999999999 }));
  const outcomes = await Promise.allSettled(contenders.map(r => r.acquire()));
  const winners = contenders.filter((_, i) => outcomes[i].status === 'fulfilled');
  assert.equal(winners.length, 1);
  const owner = winners[0];
  try {
    const record = JSON.parse(await fs.readFile(owner.lockFile, 'utf8'));
    assert.equal(record.pid, process.pid);
    assert.equal(typeof record.token, 'string');
    await Promise.all(contenders.filter(r => r !== owner).map(r => r.release()));
    assert.deepEqual(JSON.parse(await fs.readFile(owner.lockFile, 'utf8')), record);
    assert.equal((await fs.readdir(owner.runDir)).filter(name => name.startsWith('runner.lock.stale-')).length, 1);
  } finally { await owner.release(); }
});


test('atomic state publication leaves a pre-existing hardlinked temporary path untouched', async t => {
  const { root } = await fixture(t);
  const file = path.join(root, 'state.json');
  const canary = path.join(root, 'canary.txt');
  const stale = `${file}.${process.pid}.tmp`;
  await fs.writeFile(canary, 'unrelated bytes');
  await fs.link(canary, stale);
  await atomicJson(file, { status: 'running' });
  assert.equal(await fs.readFile(canary, 'utf8'), 'unrelated bytes');
  assert.equal(await fs.readFile(stale, 'utf8'), 'unrelated bytes');
  assert.deepEqual(await readJson(file), { status: 'running' });
  assert.deepEqual((await fs.readdir(root)).sort(), [path.basename(stale), 'canary.txt', 'state.json'].sort());
});

test('simultaneous state publications use separate complete temporary files', async t => {
  const { root } = await fixture(t);
  const file = path.join(root, 'state.json');
  const values = Array.from({ length: 12 }, (_, id) => ({ id, text: String(id).repeat(8000) }));
  await Promise.all(values.map(value => atomicJson(file, value)));
  const stored = await readJson(file);
  assert.deepEqual(stored, values[stored.id]);
  assert.deepEqual(await fs.readdir(root), ['state.json']);
});

test('failed state publication cleans only its own temporary file', async t => {
  const { root } = await fixture(t);
  const file = path.join(root, 'state.json');
  const stale = `${file}.${process.pid}.tmp`;
  await fs.mkdir(file);
  await fs.writeFile(path.join(file, 'retained.txt'), 'existing');
  await fs.writeFile(stale, 'earlier evidence');
  await assert.rejects(atomicJson(file, { status: 'running' }));
  assert.equal(await fs.readFile(stale, 'utf8'), 'earlier evidence');
  assert.equal(await fs.readFile(path.join(file, 'retained.txt'), 'utf8'), 'existing');
  assert.deepEqual((await fs.readdir(root)).sort(), [path.basename(stale), 'state.json'].sort());
});
