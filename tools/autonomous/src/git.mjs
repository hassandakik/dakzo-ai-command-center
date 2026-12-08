import path from 'node:path';
import { runProcess } from './process.mjs';

export async function git(root, args) {
  const result = await runProcess('git', args, { cwd: root, timeoutMs: 30000 });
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
  const entries = raw.split('\0').filter(Boolean);
  const paths = [];
  for (let index = 0; index < entries.length; index++) {
    const entry = entries[index];
    const status = entry.slice(0, 2);
    paths.push(entry.slice(3));
    if (/[RC]/.test(status) && index + 1 < entries.length) paths.push(entries[++index]);
  }
  return [...new Set(paths.map((value) => value.replaceAll('\\', '/')))];
}

export async function createDetachedWorktree(root, directory, base) {
  await git(root, ['worktree', 'add', '--detach', directory, base]);
}

export async function removeWorktree(root, directory) {
  try { await git(root, ['worktree', 'remove', '--force', directory]); }
  finally { await git(root, ['worktree', 'prune']); }
}

export async function checkpoint(workspace, root, task, metadata) {
  const paths = await changedPaths(workspace);
  if (!paths.length) throw new Error('worker produced no implementation changes to checkpoint');
  await git(workspace, ['add', '--', ...paths]);
  await git(workspace, ['diff', '--cached', '--check']);
  const subject = `autonomous(${task.id}): ${task.title}`.slice(0, 200);
  const body = [
    `DAKZO-Run: ${metadata.runId}`,
    `DAKZO-Task: ${task.id}`,
    `DAKZO-Base: ${metadata.base}`,
    `DAKZO-Verification: ${metadata.verificationDigest}`
  ].join('\n');
  const nullHooks = process.platform === 'win32' ? 'NUL' : '/dev/null';
  await git(workspace, ['-c', 'commit.gpgSign=false', '-c', `core.hooksPath=${nullHooks}`, 'commit', '-m', subject, '-m', body]);
  const commit = await gitHead(workspace);
  const tree = await gitTree(workspace);
  if (await gitHead(root) !== metadata.base) throw new Error('active branch moved before checkpoint integration');
  await git(root, ['-c', `core.hooksPath=${nullHooks}`, 'merge', '--ff-only', commit]);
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
  for (const line of messageLines) {
    const match = line.match(/^(DAKZO-[A-Za-z]+):\s*(.+)$/);
    if (match) trailers[match[1]] = match[2].trim();
  }
  return { hash, parents: parentsLine.trim().split(/\s+/).filter(Boolean), tree, trailers };
}

export async function verifyCheckpoint(root, expected) {
  const metadata = await checkpointMetadata(root, expected.commit);
  const valid = metadata.hash === expected.commit
    && metadata.parents.length === 1 && metadata.parents[0] === expected.base
    && metadata.trailers['DAKZO-Run'] === expected.runId
    && metadata.trailers['DAKZO-Task'] === expected.taskId
    && metadata.trailers['DAKZO-Base'] === expected.base
    && metadata.trailers['DAKZO-Verification'] === expected.verificationDigest;
  if (!valid) throw new Error(`checkpoint metadata does not bind commit ${expected.commit} to run ${expected.runId}, task ${expected.taskId}, and base ${expected.base}`);
  if (expected.tree && metadata.tree !== expected.tree) throw new Error(`checkpoint tree mismatch for ${expected.commit}`);
  return metadata;
}

export async function isAncestor(root, ancestor, descendant = 'HEAD') {
  const result = await runProcess('git', ['merge-base', '--is-ancestor', ancestor, descendant], { cwd: root, timeoutMs: 30000 });
  return result.code === 0;
}
