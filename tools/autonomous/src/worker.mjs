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

function usageFromJsonLines(stdout) {
  let totalTokens = 0;
  for (const line of String(stdout).split(/\r?\n/)) {
    try {
      const event = JSON.parse(line);
      const usage = event.usage || event.data?.usage;
      if (usage) totalTokens += Number(usage.total_tokens ?? ((usage.input_tokens || 0) + (usage.output_tokens || 0))) || 0;
    } catch {}
  }
  return { totalTokens };
}

function isProviderLimited(result) {
  return result.code !== 0 && /(?:\b429\b|usage limit|rate limit|quota exceeded|insufficient_quota|too many requests)/i.test(`${result.stderr}\n${result.stdout}`);
}

export class CodexWorker {
  constructor({ root, command, model, timeoutMs, maxOutputBytes, processRunner = runProcess, platform = process.platform }) {
    Object.assign(this, { root, command, model, timeoutMs, maxOutputBytes, processRunner, platform });
  }

  async invoke(prompt, logFile, signal, options = {}) {
    const cwd = path.resolve(options.cwd || this.root);
    const resolved = await resolveCodexInvocation(this.command, { platform: this.platform, env: process.env });
    const args = [...resolved.prefixArgs, '--ask-for-approval', 'never', 'exec', '--json', '--color', 'never', '--sandbox', 'workspace-write', '--cd', cwd, '--ephemeral', '--ignore-user-config'];
    if (this.model) args.push('--model', this.model);
    args.push('-');
    const result = await this.processRunner(resolved.command, args, {
      cwd, input: prompt, timeoutMs: this.timeoutMs, logFile, signal, maxOutputBytes: this.maxOutputBytes,
      env: { ...process.env, DAKZO_AUTONOMOUS_ACTIVE: String(options.runId || 'planning') }
    });
    return { ...result, usage: usageFromJsonLines(result.stdout), providerLimited: isProviderLimited(result) };
  }

  async plan(objective, logFile, signal, context = {}) {
    const prompt = `You are planning work for an autonomous engineering runner. Return ONLY JSON, with this shape: {"assumptions":["..."],"tasks":[{"id":"short-id","title":"...","description":"specific implementation outcome","dependencies":["id"],"verification":[{"kind":"node-test","files":["test/example.test.mjs"]}]}]}. Verification is structured data, never a shell command. The supported test kind is node-test with explicit files; git-diff-check may supplement but never replace it. Break the objective into small actionable tasks, ordered by dependency. Use at most 12 tasks. Never include remote pushes, protected branch changes, privilege elevation, security bypasses, recursive runner launches, or edits under qualification/, release/, src/, src-tauri/, tools/autonomous/, .autonomous/, .codex/, or .agents/. Objective:\n${objective}`;
    const result = await this.invoke(prompt, logFile, signal, { cwd: this.root, runId: context.runId });
    if (result.code !== 0) {
      const error = new Error(`planner exited ${result.code}: ${result.stderr.slice(-1000)}`);
      error.providerLimited = result.providerLimited;
      throw error;
    }
    const candidates = result.stdout.split(/\r?\n/).filter(Boolean).flatMap((line) => {
      try { const event = JSON.parse(line); return [event.message?.content, event.item?.text, event.text].filter(Boolean); } catch { return []; }
    });
    candidates.push(result.stdout);
    for (const candidate of candidates.reverse()) {
      const match = String(candidate).match(/\{[\s\S]*"tasks"[\s\S]*\}/);
      if (match) { try { return { plan: JSON.parse(match[0]), usage: result.usage }; } catch {} }
    }
    throw new Error('planner did not return parseable task JSON');
  }

  execute(task, context, logFile, signal) {
    const prompt = `You are executing one bounded task in an isolated disposable Git worktree. Work only on this task. Do not run or launch the DAKZO autonomous runner. Do not commit or modify Git metadata. Do not edit qualification/, release/, .git/, .autonomous/, .codex/, .agents/, tools/autonomous/, src/, or src-tauri/. Do not change dispatch/security controls, protected branches, remotes, dependencies, or verification policy. Do not push, elevate, use external connectors, or bypass protections. Inspect current state before editing and leave the worktree ready for verification.\n\nObjective: ${context.objective}\nTask ${task.id}: ${task.title}\n${task.description}\nPrior diagnostic: ${task.diagnostic || 'none'}\nStructured verification expected: ${JSON.stringify(task.verification || [])}`;
    return this.invoke(prompt, logFile, signal, { cwd: context.workspaceRoot, runId: context.runId });
  }
}

export class CommandWorker {
  constructor({ root, command, args = [], timeoutMs }) { Object.assign(this, { root, command, args, timeoutMs }); }
  plan(objective) { return Promise.resolve({ assumptions: ['Task plan supplied by mock command worker.'], tasks: [{ id: 'objective', title: objective, description: objective, dependencies: [], verification: [] }] }); }
  execute(task, context, logFile, signal) { return runProcess(this.command, [...this.args, task.id], { cwd: context.workspaceRoot || this.root, timeoutMs: this.timeoutMs, logFile, signal }); }
}
