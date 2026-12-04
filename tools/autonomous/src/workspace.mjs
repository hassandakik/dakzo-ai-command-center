import path from 'node:path';
import { createDetachedWorktree, removeWorktree } from './git.mjs';
import { safeId } from './util.mjs';

function contained(parent, child) {
  const relative = path.relative(path.resolve(parent), path.resolve(child));
  return relative && !relative.startsWith('..') && !path.isAbsolute(relative);
}

export async function createAttemptWorkspace({ root, runDir, runId, taskId, attempt, base }) {
  const worktreesDir = path.join(runDir, 'worktrees');
  const directory = path.join(worktreesDir, `${safeId(runId)}-${safeId(taskId)}-${attempt}`);
  if (!contained(worktreesDir, directory)) throw new Error('attempt workspace escaped the worktree directory');
  await createDetachedWorktree(root, directory, base);
  return directory;
}

export async function discardAttemptWorkspace(root, runDir, directory) {
  const worktreesDir = path.join(runDir, 'worktrees');
  if (!contained(worktreesDir, directory)) throw new Error(`refusing to remove workspace outside ${worktreesDir}`);
  await removeWorktree(root, directory);
}
