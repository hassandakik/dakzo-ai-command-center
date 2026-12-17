import path from 'node:path';
import { runProcess } from './process.mjs';

export async function git(root, args) {
  const result = await runProcess('git', args, { cwd: root, timeoutMs: 30000 });
  if (result.outputTruncated) throw new Error('Git output truncated; refusing incomplete evidence');
  if (result.timedOut || result.stopped) throw new Error('Git execution interrupted; refusing incomplete evidence');
  if (result.code !== 0) throw new Error(`git ${args.join(' ')} failed: ${result.stderr.trim()}`);
  return result.stdout;
}

export const gitHead = async (root) => (await git(root, ['rev-parse', 'HEAD'])).trim();
export const gitBranch = async (root) => (await git(root, ['branch', '--show-current'])).trim();
export const gitTree = async (root, commit = 'HEAD') => (await git(root, ['rev-parse', `${commit}^{tree}`])).trim();
export const gitCommonDir = async (root) => path.resolve(root, (await git(root, ['rev-parse', '--git-common-dir'])).trim());
export const gitStatus = (root) => git(root, ['status', '--porcelain=v1', '-z', '--untracked-files=all']);

export async function changedPaths(root) {
  const raw = await gitStatus(root);
  if (!raw) return [];
  // Git's -z porcelain emits literal, slash-separated repository paths even on Windows.
  // A replacement character cannot be distinguished from invalid UTF-8 bytes here.
  if (raw.includes('\uFFFD')) throw new Error('Git status path encoding is ambiguous');
  if (!raw.endsWith('\0')) throw new Error('incomplete Git status record');
  const entries = raw.slice(0, -1).split('\0');
  const paths = [];
  for (let index = 0; index < entries.length; index++) {
    const entry = entries[index];
    if (!/^[ MADRCUT?!]{2} /.test(entry) || entry.length < 4) throw new Error('invalid Git status record');
    const status = entry.slice(0, 2);
    paths.push(entry.slice(3));
    if (/[RC]/.test(status)) {
      if (++index >= entries.length || !entries[index]) throw new Error('incomplete Git rename/copy record');
      paths.push(entries[index]);
    }
  }
  return [...new Set(paths)];
}

export async function createDetachedWorktree(root, directory, base) {
  await git(root, ['worktree', 'add', '--detach', directory, base]);
}

export async function removeWorktree(root, directory) {
  try { await git(root, ['worktree', 'remove', '--force', directory]); }
  finally { await git(root, ['worktree', 'prune']); }
}

// Bind the target to the run's saved branch and commit, not just a commit SHA.
// This is a consistency check, not a lock against arbitrary concurrent Git writers.
export async function assertCheckpointTarget(root, expectedBranch, expectedHead, expectedCommonDir) {
  if (typeof expectedBranch !== 'string' || !expectedBranch || expectedBranch === 'main' || expectedBranch === 'master' || expectedBranch.startsWith('release/')) {
    throw new Error('checkpoint requires a non-protected expected development branch');
  }
  if (expectedCommonDir !== undefined && await gitCommonDir(root) !== expectedCommonDir) throw new Error('checkpoint repository identity changed');
  if (await gitBranch(root) !== expectedBranch) throw new Error('active branch differs from saved checkpoint branch');
  if (await gitHead(root) !== expectedHead) throw new Error('active HEAD moved from saved checkpoint base');
  if (await gitBranch(root) !== expectedBranch) throw new Error('active branch differs from saved checkpoint branch');
}

async function assertDetachedCandidate(workspace, base) {
  if (await gitBranch(workspace)) throw new Error('checkpoint candidate must remain a detached worktree');
  if (await gitHead(workspace) !== base) throw new Error('workspace HEAD differs from checkpoint base');
}

// The tree is an immutable Git object, not an authority or a containment proof.
// Only call in the isolated attempt worktree, never in the owner's active index.
export async function stageCheckpointTree(workspace, base) {
  await assertDetachedCandidate(workspace, base);
  const candidates = await changedPaths(workspace);
  // Stage the complete disposable candidate, including staged deletions/renames.
  // A fixed root pathspec avoids interpreting filenames as patterns.
  if (candidates.length) await git(workspace, ['add', '-A', '--', '.']);
  const tree = (await git(workspace, ['write-tree'])).trim();
  const paths = await checkpointChangedPaths(workspace, base, tree);
  await git(workspace, ['diff', '--check', base, tree]);
  await assertDetachedCandidate(workspace, base);
  return { tree, paths };
}

// Use immutable Git objects, never a mutable recovered workspace, to derive
// the same exact path inventory for both ordinary and recovered checkpoints.
export async function checkpointChangedPaths(root, base, tree) {
  const raw = await git(root, ['diff', '--name-only', '--no-renames', '-z', base, tree]);
  if (!raw) throw new Error('worker produced no implementation changes to checkpoint');
  if (!raw.endsWith('\0') || raw.includes('\uFFFD')) throw new Error('checkpoint tree path inventory is incomplete or ambiguous');
  const paths = raw.slice(0, -1).split('\0');
  if (paths.some((name) => !name)) throw new Error('invalid checkpoint tree path inventory');
  return paths;
}

export async function checkpoint(workspace, root, task, metadata) {
  if (!metadata.expectedTree) throw new Error('checkpoint requires an exact verification tree');
  const commonDir = await gitCommonDir(root);
  await assertCheckpointTarget(root, metadata.expectedBranch, metadata.base, metadata.expectedCommonDir ?? commonDir);
  if (await gitCommonDir(workspace) !== commonDir) throw new Error('checkpoint candidate repository identity differs from target');
  const { tree: stagedTree, paths } = await stageCheckpointTree(workspace, metadata.base);
  if (stagedTree !== metadata.expectedTree) throw new Error('checkpoint tree changed after verification snapshot');
  const subject = `autonomous(${task.id}): ${task.title}`.slice(0, 200);
  const body = [
    `DAKZO-Run: ${metadata.runId}`,
    `DAKZO-Task: ${task.id}`,
    `DAKZO-Base: ${metadata.base}`,
    `DAKZO-Verification: ${metadata.verificationDigest}`
  ].join('\n');
  const nullHooks = process.platform === 'win32' ? 'NUL' : '/dev/null';
  await assertDetachedCandidate(workspace, metadata.base);
  await assertCheckpointTarget(root, metadata.expectedBranch, metadata.base, commonDir);
  await git(workspace, ['-c', 'commit.gpgSign=false', '-c', `core.hooksPath=${nullHooks}`, 'commit', '-m', subject, '-m', body]);
  const commit = await gitHead(workspace);
  const tree = await gitTree(workspace);
  await verifyCheckpoint(workspace, { commit, base: metadata.base, tree: metadata.expectedTree, runId: metadata.runId, taskId: task.id, verificationDigest: metadata.verificationDigest });
  if (await gitBranch(workspace)) throw new Error('checkpoint candidate must remain a detached worktree');
  await assertCheckpointTarget(root, metadata.expectedBranch, metadata.base, commonDir);
  await git(root, ['-c', `core.hooksPath=${nullHooks}`, 'merge', '--ff-only', commit]);
  await assertCheckpointTarget(root, metadata.expectedBranch, commit, commonDir);
  return { commit, tree, changed: paths, base: metadata.base, verificationDigest: metadata.verificationDigest };
}

export async function commitContainsTask(root, head, taskId) {
  try { return (await git(root, ['show', '-s', '--format=%s', head])).trim().includes(`autonomous(${taskId})`); }
  catch { return false; }
}

export async function checkpointMetadata(root, commit) {
  const output = await git(root, ['show', '-s', '--format=%H%n%P%n%T%n%B', commit]);
  const [hash, parentsLine, tree, ...messageLines] = output.replaceAll('\r\n', '\n').split('\n');
  const trailers = {};
  const bindings = ['DAKZO-Run', 'DAKZO-Task', 'DAKZO-Base', 'DAKZO-Verification'];
  for (const line of messageLines) {
    const match = line.match(/^(DAKZO-[A-Za-z]+)([ \t]*):(.*)$/i);
    if (!match) continue;
    const key = bindings.find(binding => binding.toLowerCase() === match[1].toLowerCase());
    if (!key) continue;
    // Recovery requires one unambiguous binding per field, not whichever
    // value happened to occur last. Refuse aliases and empty declarations.
    const value = match[3].trim();
    if (match[1] !== key || match[2] || !value || Object.hasOwn(trailers, key)) {
      throw new Error('checkpoint metadata contains an ambiguous binding');
    }
    trailers[key] = value;
  }
  return { hash, parents: parentsLine.trim().split(/\s+/).filter(Boolean), tree, trailers };
}

export async function verifyCheckpoint(root, expected) {
  // Equality is insufficient when the saved intent and commit both omit a
  // binding, or both contain the same malformed value. Require the complete
  // exact checkpoint identity before comparing the retained metadata.
  const objectId = value => typeof value === 'string' && /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(value);
  const nonempty = value => typeof value === 'string' && value.length > 0 && value === value.trim();
  if (![expected.commit, expected.base, expected.tree].every(objectId) ||
      !nonempty(expected.runId) || !nonempty(expected.taskId) ||
      typeof expected.verificationDigest !== 'string' || !/^[a-f0-9]{64}$/.test(expected.verificationDigest)) {
    throw new Error('checkpoint metadata requires complete exact checkpoint bindings');
  }
  const metadata = await checkpointMetadata(root, expected.commit);
  const valid = metadata.hash === expected.commit
    && metadata.parents.length === 1 && metadata.parents[0] === expected.base
    && metadata.trailers['DAKZO-Run'] === expected.runId
    && metadata.trailers['DAKZO-Task'] === expected.taskId
    && metadata.trailers['DAKZO-Base'] === expected.base
    && metadata.trailers['DAKZO-Verification'] === expected.verificationDigest;
  if (!valid) throw new Error(`checkpoint metadata does not bind commit ${expected.commit} to run ${expected.runId}, task ${expected.taskId}, and base ${expected.base}`);
  if (metadata.tree !== expected.tree) throw new Error(`checkpoint tree mismatch for ${expected.commit}`);
  return metadata;
}

export async function isAncestor(root, ancestor, descendant = 'HEAD') {
  const result = await runProcess('git', ['merge-base', '--is-ancestor', ancestor, descendant], { cwd: root, timeoutMs: 30000 });
  return result.code === 0;
}
