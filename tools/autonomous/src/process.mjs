import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { StringDecoder } from 'node:string_decoder';
import { finished } from 'node:stream/promises';

// Slice encoded text at a complete UTF-8 code point, not a UTF-16 unit.
const continuation = (byte) => (byte & 0xc0) === 0x80;
function utf8Tail(text, limit) {
  const bytes = Buffer.from(text);
  let start = Math.max(0, bytes.length - limit);
  while (start < bytes.length && continuation(bytes[start])) start++;
  return bytes.subarray(start).toString();
}
function utf8Prefix(bytes, limit) {
  let end = Math.min(bytes.length, limit);
  while (end < bytes.length && continuation(bytes[end])) end--;
  return bytes.subarray(0, end);
}

export function runProcess(command, args, options = {}) {
  const { cwd, env, input, timeoutMs = 0, logFile, signal, maxOutputBytes = 2_000_000, maxLogBytes = 5_000_000 } = options;
  return new Promise((resolve, reject) => {
    if (![maxOutputBytes, maxLogBytes].every((limit) => Number.isSafeInteger(limit) && limit >= 0)) {
      throw new RangeError('process byte limits must be nonnegative safe integers');
    }
    if (signal?.aborted) {
      resolve({ code: 1, signal: null, stdout: '', stderr: '', timedOut: false, stopped: true, termination: 'not-started', outputTruncated: false });
      return;
    }
    if (logFile) fs.mkdirSync(path.dirname(logFile), { recursive: true });
    const log = logFile ? fs.createWriteStream(logFile, { flags: 'a' }) : null;
    // Observe errors immediately, but do not settle the process result until child close.
    const logCompletion = log ? finished(log).then(() => null, (error) => error) : null;
    const child = spawn(command, args, { cwd, env, shell: false, windowsHide: true, detached: process.platform !== 'win32', stdio: ['pipe', 'pipe', 'pipe'] });
    // Observe stdin failure even if the child exits before its input is flushed.
    const inputCompletion = finished(child.stdin).then(() => null, (error) => error);
    let stdout = '', stderr = '', timedOut = false, stopped = false, termination, terminating = false, logBytes = 0, outputTruncated = false;
    let stdoutBytes = 0, stderrBytes = 0;
    let closed = false, escalationTimer;
    const write = (kind, text) => {
      if (!text) return;
      const count = Buffer.byteLength(text);
      if (kind === 'stdout') { stdout += text; stdoutBytes += count; }
      else { stderr += text; stderrBytes += count; }
      if (stdoutBytes + stderrBytes > maxOutputBytes) {
        outputTruncated = true;
        // Share the limit when both streams are active; otherwise keep the full tail.
        const stdoutLimit = Math.min(stdoutBytes, Math.max(Math.floor(maxOutputBytes / 2), maxOutputBytes - stderrBytes));
        const stderrLimit = maxOutputBytes - stdoutLimit;
        if (stdoutBytes > stdoutLimit) stdout = utf8Tail(stdout, stdoutLimit);
        if (stderrBytes > stderrLimit) stderr = utf8Tail(stderr, stderrLimit);
        stdoutBytes = Buffer.byteLength(stdout);
        stderrBytes = Buffer.byteLength(stderr);
      }
      if (log && logBytes < maxLogBytes) {
        const entry = Buffer.from(`[${new Date().toISOString()}] ${kind}: ${text}`);
        const remaining = maxLogBytes - logBytes;
        const prefix = utf8Prefix(entry, remaining);
        log.write(prefix);
        // Do not append another entry after a truncated entry.
        logBytes = prefix.length < entry.length ? maxLogBytes : logBytes + prefix.length;
      }
    };
    for (const [kind, stream] of [['stdout', child.stdout], ['stderr', child.stderr]]) {
      const decoder = new StringDecoder('utf8');
      stream.on('data', (chunk) => write(kind, decoder.write(chunk)));
      stream.on('end', () => write(kind, decoder.end()));
    }
    let spawnError;
    child.on('error', (error) => { spawnError = error; });
    const terminate = (reason) => {
      // On POSIX the process group can outlive its leader while inherited
      // pipes keep the invocation open. A leader exit is not completion.
      // Windows taskkill cannot reliably recover an exited leader's tree.
      if (closed || terminating || !child.pid || (process.platform === 'win32' && child.exitCode !== null)) return;
      terminating = true;
      if (reason === 'timeout') timedOut = true; else stopped = true;
      termination = 'process-tree';
      if (process.platform === 'win32') {
        const killer = spawn('taskkill.exe', ['/PID', String(child.pid), '/T', '/F'], { shell: false, windowsHide: true, stdio: 'ignore' });
        killer.on('error', () => { if (child.exitCode === null) child.kill(); });
        killer.on('close', () => { if (child.exitCode === null) child.kill(); });
      } else {
        const signalGroup = (name) => {
          try { process.kill(-child.pid, name); }
          catch { if (child.exitCode === null && child.signalCode === null) { try { child.kill(name); } catch {} } }
        };
        signalGroup('SIGTERM');
        escalationTimer = setTimeout(() => { if (!closed) signalGroup('SIGKILL'); }, 2000);
        escalationTimer.unref();
      }
    };
    const timer = timeoutMs ? setTimeout(() => terminate('timeout'), timeoutMs) : null;
    const onAbort = () => terminate('stop');
    signal?.addEventListener('abort', onAbort, { once: true });
    child.on('close', async (code, childSignal) => {
      closed = true;
      if (escalationTimer) clearTimeout(escalationTimer);
      if (timer) clearTimeout(timer);
      signal?.removeEventListener('abort', onAbort);
      const inputError = await inputCompletion;
      const inputFailed = input !== undefined && inputError !== null;
      if (inputFailed) write('stderr', `\nstdin delivery failed: ${inputError.code || inputError.message}\n`);
      const result = { code: (timedOut || stopped || inputFailed) && code === 0 ? 1 : (code ?? 1), signal: childSignal, stdout, stderr, timedOut, stopped, termination, outputTruncated };
      if (log) log.end();
      const logError = await logCompletion;
      if (spawnError || logError) reject(spawnError || logError);
      else resolve(result);
    });
    if (signal?.aborted) queueMicrotask(() => terminate('stop'));
    if (input !== undefined) child.stdin.end(input); else child.stdin.end();
  });
}
