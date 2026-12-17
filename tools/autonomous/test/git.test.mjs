import assert from 'node:assert/strict';
import { test } from 'node:test';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { git, changedPaths, checkpoint, stageCheckpointTree } from '../src/git.mjs';

const run = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
async function repo(t) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'dakzo-git-regression-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  run(root, 'init', '-q', '-b', 'development/test');
  run(root, 'config', 'user.name', 'Synthetic fixture');
  run(root, 'config', 'user.email', 'fixture@example.invalid');
  await fs.writeFile(path.join(root, 'seed'), 'seed\n');
  run(root, 'add', 'seed'); run(root, 'commit', '-qm', 'fixture');
  return root;
}

test('Git rejects truncated successful output', async (t) => {
  const root = await repo(t);
  await fs.writeFile(path.join(root, 'big'), 'a'.repeat(2_100_000));
  run(root, 'add', 'big');
  await assert.rejects(git(root, ['show', ':big']), /truncat/i);
});

test('change inventory fails closed instead of returning a truncated subset', async (t) => {
  const root = await repo(t);
  const count = 9000;
  for (let i = 0; i < count; i += 100) {
    await Promise.all(Array.from({ length: 100 }, (_, j) => fs.writeFile(path.join(root, `${String(i+j).padStart(5,'0')}-${'x'.repeat(230)}`), '')));
  }
  await assert.rejects(changedPaths(root), /truncat/i);
});

test('literal POSIX backslash is not a directory separator', { skip: process.platform === 'win32' }, async (t) => {
  const root = await repo(t);
  await fs.writeFile(path.join(root, 'a\\b'), 'one');
  assert.deepEqual(await changedPaths(root), ['a\\b']);
});

test('checkpoint stages literal pathspec-like names in disposable worktree', { skip: process.platform === 'win32' }, async (t) => {
  const root = await repo(t);
  const base = run(root, 'rev-parse', 'HEAD');
  const workspace = path.join(root, '..', `${path.basename(root)}-worker`);
  t.after(() => fs.rm(workspace, {recursive:true,force:true}));
  run(root, 'worktree', 'add', '--detach', workspace, base);
  const filename = ':(glob)not-a-pattern*';
  await fs.writeFile(path.join(workspace, filename), 'fixture\n');
  const { tree } = await stageCheckpointTree(workspace, base);
  const result = await checkpoint(workspace, root, {id:'fixture', title:'test'}, {runId:'fixture', base, verificationDigest:'a'.repeat(64), expectedTree:tree, expectedBranch:'development/test'});
  assert.deepEqual(result.changed, [filename]);
  assert.equal(await fs.readFile(path.join(root, filename), 'utf8'), 'fixture\n');
});

test('Unicode and staged rename inventory includes both exact names', async (t) => {
  const root = await repo(t);
  run(root, 'mv', 'seed', 'renamed-雪');
  assert.deepEqual(new Set(await changedPaths(root)), new Set(['seed', 'renamed-雪']));
});

test('invalid UTF-8 path bytes fail closed rather than aliasing a different path', {skip:process.platform === 'win32'}, async(t) => {
  const root = await repo(t);
  const name = Buffer.concat([Buffer.from(root + '/'), Buffer.from([0xff])]);
  await fs.writeFile(name, 'fixture');
  await assert.rejects(changedPaths(root), /encoding/i);
});

async function attempt(t) {
  const root = await repo(t);
  const base = run(root, 'rev-parse', 'HEAD');
  const workspace = path.join(root, '..', `${path.basename(root)}-worker`);
  t.after(() => fs.rm(workspace, {recursive:true,force:true}));
  run(root, 'worktree', 'add', '--detach', workspace, base);
  await fs.writeFile(path.join(workspace, 'seed'), 'candidate\n');
  return {root, base, workspace};
}

for (const kind of ['changed bytes', 'added path', 'staged protected path']) {
  test(`checkpoint refuses ${kind} after verification snapshot`, async (t) => {
    const {root, base, workspace} = await attempt(t);
    const {tree} = await stageCheckpointTree(workspace, base);
    if (kind === 'changed bytes') await fs.writeFile(path.join(workspace, 'seed'), 'different\n');
    else if (kind === 'added path') await fs.writeFile(path.join(workspace, 'late.txt'), 'late\n');
    else {
      await fs.writeFile(path.join(workspace, 'AGENTS.md'), 'late\n');
      run(workspace, 'add', 'AGENTS.md');
    }
    await assert.rejects(checkpoint(workspace, root, {id:'fixture',title:'test'}, {runId:'fixture',base,verificationDigest:'a'.repeat(64),expectedTree:tree, expectedBranch:'development/test'}), /tree.*changed/i);
    assert.equal(run(root, 'rev-parse', 'HEAD'), base);
  });
}

test('snapshot reports exact paths in immutable tree including staged rename', async (t) => {
  const {base, workspace} = await attempt(t);
  run(workspace, 'mv', 'seed', 'renamed');
  const {tree, paths} = await stageCheckpointTree(workspace, base);
  assert.deepEqual(new Set(paths), new Set(['seed','renamed']));
  assert.equal(tree, run(workspace, 'write-tree'));
});

test('checkpoint requires expected verification tree', async(t) => {
  const {root,base,workspace} = await attempt(t);
  await assert.rejects(checkpoint(workspace,root,{id:'fixture',title:'test'},{runId:'fixture',base,verificationDigest:'a'.repeat(64)}), /verification tree/i);
  assert.equal(run(root,'rev-parse','HEAD'),base);
});

test('checkpoint refuses a changed workspace HEAD even when content matches', async(t) => {
  const {root,base,workspace} = await attempt(t);
  const {tree} = await stageCheckpointTree(workspace,base);
  run(workspace,'commit','-qm','unverified');
  await assert.rejects(checkpoint(workspace,root,{id:'fixture',title:'test'},{runId:'fixture',base,verificationDigest:'a'.repeat(64),expectedTree:tree, expectedBranch:'development/test'}), /HEAD.*base/i);
  assert.equal(run(root,'rev-parse','HEAD'),base);
});

// A branch switch does not necessarily change HEAD's commit identity.
for (const target of ['main', 'master', 'release/locked', 'development/other', '(detached)']) {
  test(`checkpoint rejects a same-commit switch to ${target}`, async (t) => {
    const {root, base, workspace} = await attempt(t);
    const {tree} = await stageCheckpointTree(workspace, base);
    if (target === '(detached)') run(root, 'checkout', '--detach', base);
    else run(root, 'checkout', '-b', target, base);
    await assert.rejects(checkpoint(workspace, root, {id:'fixture',title:'test'}, {
      runId:'fixture', base, verificationDigest:'a'.repeat(64), expectedTree:tree, expectedBranch:'development/test'
    }), /branch/i);
    assert.equal(run(root,'rev-parse','HEAD'),base);
    assert.equal(run(workspace,'rev-parse','HEAD'),base);
  });
}

test('checkpoint rejects candidate worktree attached to a branch', async (t) => {
  const {root, base, workspace} = await attempt(t);
  const {tree} = await stageCheckpointTree(workspace, base);
  run(workspace, 'checkout', '-b', 'development/worker-side', base);
  await assert.rejects(checkpoint(workspace, root, {id:'fixture',title:'test'}, {
    runId:'fixture', base, verificationDigest:'a'.repeat(64), expectedTree:tree, expectedBranch:'development/test'
  }), /detached/i);
  assert.equal(run(workspace,'rev-parse','HEAD'),base);
  assert.equal(run(root,'rev-parse','HEAD'),base);
});

test('checkpoint refuses missing expected branch instead of inferring it at commit time', async (t) => {
  const {root, base, workspace} = await attempt(t);
  const {tree} = await stageCheckpointTree(workspace, base);
  await assert.rejects(checkpoint(workspace, root, {id:'fixture',title:'test'}, {
    runId:'fixture', base, verificationDigest:'a'.repeat(64), expectedTree:tree
  }), /branch/i);
  assert.equal(run(root,'rev-parse','HEAD'),base);
});

test('checkpoint refuses a changed target HEAD before creating a candidate commit', async (t) => {
  const {root, base, workspace} = await attempt(t);
  const {tree} = await stageCheckpointTree(workspace, base);
  run(root,'commit','--allow-empty','-qm','concurrent change');
  const moved = run(root,'rev-parse','HEAD');
  await assert.rejects(checkpoint(workspace, root, {id:'fixture',title:'test'}, {
    runId:'fixture', base, verificationDigest:'a'.repeat(64), expectedTree:tree, expectedBranch:'development/test'
  }), /head|branch/i);
  assert.equal(run(root,'rev-parse','HEAD'),moved);
  assert.equal(run(workspace,'rev-parse','HEAD'),base);
});

test('checkpoint refuses mismatched saved repository identity', async (t) => {
  const {root, base, workspace} = await attempt(t);
  const {tree} = await stageCheckpointTree(workspace, base);
  await assert.rejects(checkpoint(workspace, root, {id:'fixture',title:'test'}, {
    runId:'fixture', base, verificationDigest:'a'.repeat(64), expectedTree:tree,
    expectedBranch:'development/test', expectedCommonDir:path.join(root,'different-git-dir')
  }), /repository identity/i);
  assert.equal(run(root,'rev-parse','HEAD'),base);
  assert.equal(run(workspace,'rev-parse','HEAD'),base);
});

test('checkpoint rejects detached candidate from a different repository sharing the same commit', async (t) => {
  const {root, base, workspace} = await attempt(t);
  const clone=path.join(root,'..',`${path.basename(root)}-clone`);
  t.after(()=>fs.rm(clone,{recursive:true,force:true}));
  run(root,'clone','--quiet','--no-local',root,clone);
  run(clone,'checkout','--detach',base);
  await fs.writeFile(path.join(clone,'seed'),'candidate\n');
  const {tree} = await stageCheckpointTree(clone, base);
  assert.equal(tree,(await stageCheckpointTree(workspace, base)).tree);
  await assert.rejects(checkpoint(clone, root, {id:'fixture',title:'test'}, {
    runId:'fixture', base, verificationDigest:'a'.repeat(64), expectedTree:tree, expectedBranch:'development/test'
  }), /repository identity/i);
  assert.equal(run(root,'rev-parse','HEAD'),base);
  assert.equal(run(clone,'rev-parse','HEAD'),base);
});
