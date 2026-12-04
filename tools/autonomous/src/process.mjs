import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

export function runProcess(command, args, options = {}) {
  const { cwd, env, input, timeoutMs = 0, logFile, signal, maxOutputBytes = 2_000_000, maxLogBytes = 5_000_000 } = options;
  return new Promise((resolve, reject) => {
    if (logFile) fs.mkdirSync(path.dirname(logFile), { recursive: true });
    const log = logFile ? fs.createWriteStream(logFile, { flags: 'a' }) : null;
    const child = spawn(command, args, { cwd, env, shell: false, windowsHide: true, detached: process.platform !== 'win32', stdio: ['pipe', 'pipe', 'pipe'] });
    let stdout = '', stderr = '', timedOut = false, stopped = false, termination, terminating = false, logBytes = 0, outputTruncated = false;
    const write = (kind, chunk) => {
      const text = chunk.toString();
      if (kind === 'stdout') stdout = `${stdout}${text}`; else stderr = `${stderr}${text}`;
      if (stdout.length + stderr.length > maxOutputBytes) {
        outputTruncated = true;
        const keep = Math.max(1024, Math.floor(maxOutputBytes / 2));
        stdout = stdout.slice(-keep); stderr = stderr.slice(-keep);
      }
      const entry = `[${new Date().toISOString()}] ${kind}: ${text}`;
      if (log && logBytes < maxLogBytes) { log.write(entry.slice(0, maxLogBytes - logBytes)); logBytes += Math.min(entry.length, maxLogBytes - logBytes); }
    };
    child.stdout.on('data', (c) => write('stdout', c));
    child.stderr.on('data', (c) => write('stderr', c));
    child.on('error', (error) => { log?.end(); reject(error); });
    const terminate = (reason) => {
      if (child.exitCode !== null || terminating) return;
      terminating = true;
      if (reason === 'timeout') timedOut = true; else stopped = true;
      termination = 'process-tree';
      if (process.platform === 'win32') {
        const killer = spawn('taskkill.exe', ['/PID', String(child.pid), '/T', '/F'], { shell: false, windowsHide: true, stdio: 'ignore' });
        killer.on('error', () => { if (child.exitCode === null) child.kill(); });
        killer.on('close', () => { if (child.exitCode === null) child.kill(); });
      } else {
        try { process.kill(-child.pid, 'SIGTERM'); } catch { try { child.kill('SIGTERM'); } catch {} }
        setTimeout(() => { if (child.exitCode === null) { try { process.kill(-child.pid, 'SIGKILL'); } catch { try { child.kill('SIGKILL'); } catch {} } } }, 2000).unref();
      }
    };
    const timer = timeoutMs ? setTimeout(() => terminate('timeout'), timeoutMs) : null;
    const onAbort = () => terminate('stop');
    signal?.addEventListener('abort', onAbort, { once: true });
    child.on('close', (code, childSignal) => {
      if (timer) clearTimeout(timer);
      signal?.removeEventListener('abort', onAbort);
      log?.end();
      resolve({ code: code ?? 1, signal: childSignal, stdout, stderr, timedOut, stopped, termination, outputTruncated });
    });
    if (signal?.aborted) queueMicrotask(() => terminate('stop'));
    if (input !== undefined) child.stdin.end(input); else child.stdin.end();
  });
}
