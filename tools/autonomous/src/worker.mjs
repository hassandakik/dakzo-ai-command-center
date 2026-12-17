import fs from 'node:fs/promises';
import path from 'node:path';
import { runProcess } from './process.mjs';

async function exists(file) { try { await fs.access(file); return true; } catch { return false; } }

async function resolvePathCommand(command, env) {
  if (path.isAbsolute(command) || command.includes('/') || command.includes('\\')) return path.resolve(command);
  for (const directory of String(env.Path || env.PATH || '').split(path.delimiter).filter(Boolean)) {
    const candidate = path.join(directory, command);
    if (await exists(candidate)) return candidate;
  }
  return command;
}

export async function resolveCodexInvocation(command, options = {}) {
  const platform = options.platform || process.platform;
  const env = options.env || process.env;
  const requested = command || (platform === 'win32' ? 'codex.cmd' : 'codex');
  const resolved = await resolvePathCommand(requested, env);
  if (platform === 'win32' && resolved.toLowerCase().endsWith('.cmd')) {
    const entry = path.join(path.dirname(resolved), 'node_modules', '@openai', 'codex', 'bin', 'codex.js');
    if (!await exists(entry)) throw new Error(`cannot resolve Codex Node entry beside Windows shim: ${resolved}`);
    return { command: process.execPath, prefixArgs: [entry] };
  }
  return { command: resolved, prefixArgs: [] };
}

// Only completed-turn usage is recognized; retained totals are observations,
// not a provider-enforced reservation or proof of charges.
function usageFromJsonLines(stdout, interrupted) {
  let totalTokens = 0;
  let records = 0;
  let complete = !interrupted;
  let turnState = 'idle';
  const valid = (value) => Number.isSafeInteger(value) && value >= 0;
  for (const line of String(stdout).split(/\r?\n/).filter((line) => line.trim())) {
    let event;
    try { event = JSON.parse(line); } catch { complete = false; continue; }
    if (!event || typeof event !== 'object' || Array.isArray(event)) { complete = false; continue; }
    if (event.type !== 'turn.completed') {
      if ('usage' in event || event.data?.usage != null) complete = false;
      if (event.type === 'turn.started') {
        if (turnState !== 'idle') {
          complete = false;
          turnState = 'ambiguous';
        } else turnState = 'open';
      } else if (event.type === 'turn.failed') {
        complete = false;
        turnState = 'idle';
      }
      continue;
    }
    // An orphan or duplicate completion cannot establish another usage record.
    // Keep earlier matched observations, but do not count an ambiguous turn.
    if (turnState !== 'open') {
      complete = false;
      turnState = 'idle';
      continue;
    }
    turnState = 'idle';
    const usage = event.usage;
    if (!usage || typeof usage !== 'object' || Array.isArray(usage)) { complete = false; continue; }
    const hasComponents = 'input_tokens' in usage || 'output_tokens' in usage;
    const componentTotal = hasComponents && valid(usage.input_tokens) && valid(usage.output_tokens)
      ? usage.input_tokens + usage.output_tokens : undefined;
    const total = 'total_tokens' in usage ? usage.total_tokens : componentTotal;
    if (!valid(total) || (hasComponents && (!valid(componentTotal) || componentTotal !== total)) || !valid(totalTokens + total)) {
      complete = false; continue;
    }
    records++;
    totalTokens += total;
  }
  return { totalTokens, complete: complete && turnState === 'idle' && records > 0 };
}

function isProviderLimited(result) {
  return result.code !== 0 && /(?:\b429\b|usage limit|rate limit|quota exceeded|insufficient_quota|too many requests)/i.test(`${result.stderr}\n${result.stdout}`);
}

export class CodexWorker {
  constructor({ root, command, model, timeoutMs, maxOutputBytes, processRunner = runProcess, platform = process.platform }) {
    Object.assign(this, { root, command, model, timeoutMs, maxOutputBytes, processRunner, platform });
    this.requiresUsage = true;
  }

  configureLimits(limits) {
    this.timeoutMs = limits.taskTimeoutMs;
    this.maxOutputBytes = limits.maxOutputBytes;
  }

  async invoke(prompt, logFile, signal, options = {}) {
    if (signal?.aborted) throw new Error('incomplete worker result: stopped before dispatch');
    const cwd = path.resolve(options.cwd || this.root);
    const resolved = await resolveCodexInvocation(this.command, { platform: this.platform, env: process.env });
    // Planning inspects the owner's active checkout; only the coding entrypoint
    // requests workspace writes for its disposable attempt. Never fall back to
    // broader permissions if the read-only invocation is rejected.
    const sandbox = options.codingAttempt === true ? 'workspace-write' : 'read-only';
    const args = [...resolved.prefixArgs, '--ask-for-approval', 'never', 'exec', '--json', '--color', 'never', '--sandbox', sandbox, '--cd', cwd, '--ephemeral', '--ignore-user-config'];
    if (this.model) args.push('--model', this.model);
    args.push('-');
    if (signal?.aborted) throw new Error('incomplete worker result: stopped before dispatch');
    const result = await this.processRunner(resolved.command, args, {
      cwd, input: prompt, timeoutMs: this.timeoutMs, logFile, signal, maxOutputBytes: this.maxOutputBytes,
      env: { ...process.env, DAKZO_AUTONOMOUS_ACTIVE: String(options.runId || 'planning') }
    });
    // Exit zero does not establish completion when the process was interrupted or
    // its output was truncated. Preserve the original evidence and classify
    // provider limits from the actual exit result, not a synthesized failure.
    const stopped = !!(result.stopped || signal?.aborted);
    const incomplete = [result.timedOut && 'timeout', stopped && 'stop', result.outputTruncated && 'truncated output'].filter(Boolean);
    const providerLimited = isProviderLimited(result);
    const usage = usageFromJsonLines(result.stdout, incomplete.length > 0 || result.code !== 0);
    if (incomplete.length) {
      return { ...result, stopped, code: result.code === 0 ? 1 : result.code,
        stderr: `${result.stderr || ''}\nincomplete worker result: ${incomplete.join(', ')}`,
        usage, providerLimited };
    }
    return { ...result, usage, providerLimited };
  }

  async plan(objective, logFile, signal, context = {}) {
    const prompt = `You are planning work for an autonomous engineering runner. Inspect source read-only; do not modify files, Git metadata, or runtime state. Return ONLY JSON, with this shape: {"assumptions":["..."],"tasks":[{"id":"short-id","title":"...","description":"specific implementation outcome","dependencies":["id"],"verification":[{"kind":"node-test","files":["test/example.test.mjs"]}]}]}. Verification is structured data, never a shell command. The supported test kind is node-test with explicit files; git-diff-check may supplement but never replace it. Break the objective into small actionable tasks, ordered by dependency. Use at most 12 tasks. Never include remote pushes, protected branch changes, privilege elevation, security bypasses, recursive runner launches, or edits under qualification/, release/, src/, src-tauri/, tools/autonomous/, .autonomous/, .codex/, or .agents/. Objective:\n${objective}`;
    const result = await this.invoke(prompt, logFile, signal, { cwd: this.root, runId: context.runId });
    if (result.code !== 0) {
      const error = new Error(`planner exited ${result.code}: ${result.stderr.slice(-1000)}`);
      error.providerLimited = result.providerLimited;
      error.usage = result.usage;
      throw error;
    }
    // Codex exec --json emits typed events. Only the last completed agent
    // message of a successfully completed turn is a candidate plan. Tool output,
    // reasoning, partial updates and previous drafts are not planner responses.
    let message;
    let turnState = 'idle';
    let validStream = true;
    for (const line of String(result.stdout).split(/\r?\n/).filter(line => line.trim())) {
      let event;
      try { event = JSON.parse(line); } catch { validStream = false; break; }
      if (!event || typeof event !== 'object' || Array.isArray(event)) { validStream = false; break; }
      if (event.type === 'turn.failed') { validStream = false; break; }
      if (event.type === 'turn.started') {
        if (turnState === 'open') { validStream = false; break; }
        message = undefined;
        turnState = 'open';
      } else if (event.type === 'item.completed' && event.item?.type === 'agent_message') {
        if (turnState !== 'open') { validStream = false; break; }
        message = event.item.text;
      } else if (event.type === 'turn.completed') {
        if (turnState !== 'open') { validStream = false; break; }
        turnState = 'completed';
      }
    }
    if (validStream && turnState === 'completed' && typeof message === 'string') {
      try {
        const plan = JSON.parse(message);
        if (plan && typeof plan === 'object' && Array.isArray(plan.tasks)) return { plan, usage: result.usage };
      } catch { /* Malformed final response is not replaced by an earlier draft. */ }
    }
    throw Object.assign(new Error('planner did not return parseable task JSON'), { usage: result.usage });
  }

  execute(task, context, logFile, signal) {
    const prompt = `You are executing one bounded task in an isolated disposable Git worktree. Work only on this task. Do not run or launch the DAKZO autonomous runner. Do not commit or modify Git metadata. Do not edit qualification/, release/, .git/, .autonomous/, .codex/, .agents/, tools/autonomous/, src/, or src-tauri/. Do not change dispatch/security controls, protected branches, remotes, dependencies, or verification policy. Do not push, elevate, use external connectors, or bypass protections. Inspect current state before editing and leave the worktree ready for verification.\n\nObjective: ${context.objective}\nTask ${task.id}: ${task.title}\n${task.description}\nPrior diagnostic: ${task.diagnostic || 'none'}\nStructured verification expected: ${JSON.stringify(task.verification || [])}`;
    return this.invoke(prompt, logFile, signal, { cwd: context.workspaceRoot, runId: context.runId, codingAttempt: true });
  }
}

export class CommandWorker {
  constructor({ root, command, args = [], timeoutMs }) { Object.assign(this, { root, command, args, timeoutMs }); }
  plan(objective) { return Promise.resolve({ assumptions: ['Task plan supplied by mock command worker.'], tasks: [{ id: 'objective', title: objective, description: objective, dependencies: [], verification: [] }] }); }
  execute(task, context, logFile, signal) { return runProcess(this.command, [...this.args, task.id], { cwd: context.workspaceRoot || this.root, timeoutMs: this.timeoutMs, logFile, signal }); }
}
