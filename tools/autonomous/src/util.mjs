import fs from 'node:fs/promises';
import path from 'node:path';
import { randomUUID } from 'node:crypto';

export const now = () => new Date().toISOString();
export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function atomicJson(file, value) {
  await fs.mkdir(path.dirname(file), { recursive: true });
  // Each publication owns a newly created sibling, never an existing file
  // or link left by an earlier invocation. Flush its contents before rename.
  const temporary = `${file}.${process.pid}.${randomUUID()}.tmp`;
  const contents = `${JSON.stringify(value, null, 2)}\n`;
  const handle = await fs.open(temporary, 'wx', 0o600);
  try {
    try {
      await handle.writeFile(contents, 'utf8');
      await handle.sync();
    } finally {
      await handle.close();
    }
    await fs.rename(temporary, file);
  } catch (error) {
    // Only clean up a temporary entry created by this invocation.
    try { await fs.unlink(temporary); }
    catch (cleanupError) {
      if (cleanupError.code !== 'ENOENT') throw new AggregateError([error, cleanupError], 'state publication and temporary cleanup failed');
    }
    throw error;
  }
}

export async function readJson(file, fallback = undefined) {
  try { return JSON.parse(await fs.readFile(file, 'utf8')); }
  catch (error) { if (error.code === 'ENOENT' && fallback !== undefined) return fallback; throw error; }
}

export function safeId(text, fallback = 'task') {
  // Truncation can expose a trailing separator. Remove it so normalization
  // is idempotent and the same ID binds dependencies, workspaces and logs.
  return String(text).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 48).replace(/-$/, '') || fallback;
}

export function processExists(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try { process.kill(pid, 0); return true; } catch (error) {
    if (error.code === 'EPERM') return true;
    if (error.code === 'ESRCH') return false;
    throw error;
  }
}
