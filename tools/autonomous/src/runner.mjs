import fs from 'node:fs/promises';
import path from 'node:path';
import { atomicJson, now, processExists, readJson, safeId } from './util.mjs';
import { changedPaths, checkpoint, gitBranch, gitCommonDir, gitHead, isAncestor, verifyCheckpoint } from './git.mjs';
import { createAttemptWorkspace, discardAttemptWorkspace } from './workspace.mjs';
import { runVerification, validateVerificationSpecs } from './verification.mjs';

const TERMINAL = new Set(['completed', 'blocked', 'failed', 'stopped', 'provider-limited']);
export const PROTECTED = ['.git/', '.autonomous/', '.codex/', '.agents/', 'tools/autonomous/', 'qualification/', 'release/', 'src/', 'src-tauri/', 'AGENTS.md', 'CLAUDE.md'];

export class AutonomousRunner {
  constructor(options) {
    this.root = path.resolve(options.root);
    this.runDir = path.resolve(options.runDir || path.join(this.root, '.autonomous'));
    this.stateFile = path.join(this.runDir, 'state.json');
    this.lockFile = path.join(this.runDir, 'runner.lock');
    this.stopFile = path.join(this.runDir, 'EMERGENCY_STOP');
    this.logsDir = path.join(this.runDir, 'logs');
    this.reportFile = path.join(this.runDir, 'final-report.md');
    this.worker = options.worker;
    this.onProgress = options.onProgress;
    this.progressIntervalMs = options.progressIntervalMs || 1000;
    this.limits = { maxTasks: 12, maxRetries: 2, maxWorkerCalls: 40, maxTotalTokens: 500_000, maxOutputBytes: 2_000_000, taskTimeoutMs: 1_200_000, runTimeoutMs: 14_400_000, ...(options.limits || {}) };
    this.abort = new AbortController();
    const relativeRunDir = path.relative(this.root, this.runDir).replaceAll('\\', '/');
    this.internalPrefix = relativeRunDir && !relativeRunDir.startsWith('../') ? `${relativeRunDir.replace(/\/$/, '')}/` : null;
  }

  async acquire() {
    await fs.mkdir(this.runDir, { recursive: true });
    try {
      const handle = await fs.open(this.lockFile, 'wx');
      await handle.writeFile(JSON.stringify({ pid: process.pid, startedAt: now() }));
      await handle.close();
    } catch (error) {
      if (error.code !== 'EEXIST') throw error;
      const lock = await readJson(this.lockFile, {});
      if (processExists(lock.pid)) throw new Error(`another autonomous runner is active (PID ${lock.pid})`);
      await fs.rename(this.lockFile, `${this.lockFile}.stale-${Date.now()}`);
      return this.acquire();
    }
  }

  async release() { await fs.rm(this.lockFile, { force: true }); }
  async persist() { this.state.updatedAt = now(); this.state.progress = this.progressSnapshot(); await atomicJson(this.stateFile, this.state); }
  progressSnapshot() {
    const started = Date.parse(this.state?.startedAt || now());
    const active = this.state?.tasks?.find((task) => ['running', 'verifying', 'checkpointing'].includes(task.status));
    return {
      runId: this.state?.runId,
      currentTask: active?.id || this.currentTask || null,
      elapsedMs: Math.max(0, Date.now() - started),
      attempts: active?.attempts || 0,
      workerStatus: this.workerStatus || this.state?.status || 'idle',
      budget: this.state?.budget ? { ...this.state.budget } : undefined,
      at: now()
    };
  }
  emitProgress() {
    const progress = this.progressSnapshot();
    if (this.state) this.state.progress = progress;
    this.onProgress?.(progress);
    return progress;
  }
  setProgress(workerStatus, task = null) {
    this.workerStatus = workerStatus;
    this.currentTask = task?.id || null;
    this.emitProgress();
  }
  armDeadline() {
    if (this.deadlineTimer) clearTimeout(this.deadlineTimer);
    const remaining = this.deadlineMs - Date.now();
    if (remaining <= 0) { if (!this.abort.signal.aborted) this.abort.abort(new Error('run time limit exceeded')); return; }
    this.deadlineTimer = setTimeout(() => {
      this.deadlinePhase = this.phase || 'active work';
      if (!this.abort.signal.aborted) this.abort.abort(new Error(`run time limit exceeded during ${this.deadlinePhase}`));
    }, remaining);
    this.deadlineTimer.unref();
  }
  deadlineExceeded() { return Number.isFinite(this.deadlineMs) && Date.now() >= this.deadlineMs; }
  budgetReason() {
    const budget = this.state?.budget;
    if (!budget) return null;
    if (budget.workerCallsUsed >= budget.maxWorkerCalls) return 'worker call budget exhausted';
    if (budget.tokensUsed >= budget.maxTotalTokens) return 'observed token budget exhausted';
    return null;
  }
  async beginWorkerCall() {
    const reason = this.budgetReason();
    if (reason) throw new Error(reason);
    this.state.budget.workerCallsUsed++;
    await this.persist();
  }
  async accountUsage(usage) {
    const tokens = Number(usage?.totalTokens || 0);
    if (Number.isFinite(tokens) && tokens > 0) this.state.budget.tokensUsed += Math.floor(tokens);
    await this.persist();
  }
  async isStopped() { try { await fs.access(this.stopFile); return true; } catch { return false; } }
  async ensureDevelopmentBranch() {
    const branch = await gitBranch(this.root);
    if (!branch || branch === 'main' || branch === 'master' || branch.startsWith('release/')) throw new Error(`refusing autonomous work on protected or detached branch: ${branch || '(detached)'}`);
    return branch;
  }

  validatePlan(plan) {
    if (!Array.isArray(plan.tasks) || !plan.tasks.length) throw new Error('planner returned no tasks');
    if (plan.tasks.length > this.limits.maxTasks) throw new Error(`plan exceeds maxTasks (${this.limits.maxTasks})`);
    const ids = new Set();
    for (const [index, task] of plan.tasks.entries()) {
      if (!task || typeof task !== 'object' || Array.isArray(task)) throw new Error(`invalid task at index ${index}`);
      task.id = safeId(task.id || task.title, '');
      if (!task.id) throw new Error(`task at index ${index} has no usable id or title`);
      if (ids.has(task.id)) throw new Error(`duplicate task id: ${task.id}`);
      ids.add(task.id);
      task.title = String(task.title || task.id).slice(0, 160);
      task.description = String(task.description || task.title);
      task.dependencies = Array.isArray(task.dependencies) ? task.dependencies.map((x) => safeId(x)) : [];
      task.verification = validateVerificationSpecs(task.verification);
    }
    for (const task of plan.tasks) for (const dep of task.dependencies) {
      if (!ids.has(dep) || dep === task.id) throw new Error(`invalid dependency ${dep} for ${task.id}`);
    }
    const tasksById = new Map(plan.tasks.map((task) => [task.id, task]));
    const visiting = new Set();
    const visited = new Set();
    const visit = (id, trail = []) => {
      if (visiting.has(id)) throw new Error(`cyclic task dependency: ${[...trail, id].join(' -> ')}`);
      if (visited.has(id)) return;
      visiting.add(id);
      for (const dependency of tasksById.get(id).dependencies) visit(dependency, [...trail, id]);
      visiting.delete(id);
      visited.add(id);
    };
    for (const id of ids) visit(id);
    return plan;
  }

  async initialize(objective) {
    if (await this.isStopped()) throw new Error(`emergency stop is latched at ${this.stopFile}; clear it explicitly before a new run`);
    const branch = await this.ensureDevelopmentBranch();
    const initialPaths = (await changedPaths(this.root)).filter((p) => !this.internalPrefix || !p.startsWith(this.internalPrefix));
    const allowedBaseline = initialPaths.filter((p) => p.startsWith('tools/autonomous/') || p === '.gitignore');
    const unsafe = initialPaths.filter((p) => !allowedBaseline.includes(p));
    if (unsafe.length) throw new Error(`refusing to start with unrelated worktree changes: ${unsafe.join(', ')}`);
    const baselineHead = await gitHead(this.root);
    this.state = {
      schema: 1, runId: `${Date.now()}-${process.pid}`, objective, assumptions: [],
      status: 'planning', startedAt: now(), updatedAt: now(), branch, baselineHead, currentCheckpoint: baselineHead,
      repositoryRoot: this.root, gitCommonDir: await gitCommonDir(this.root), allowedBaseline,
      limits: this.limits, tasks: [], budget: { maxWorkerCalls: this.limits.maxWorkerCalls, workerCallsUsed: 0, maxTotalTokens: this.limits.maxTotalTokens, tokensUsed: 0 }
    };
    await this.persist();
    this.deadlineMs = Date.now() + this.limits.runTimeoutMs;
    this.state.deadlineAt = this.deadlineMs;
    this.phase = 'planning';
    this.setProgress('planning');
    await this.persist();
    this.armDeadline();
    let response;
    try {
      await this.beginWorkerCall();
      response = await this.worker.plan(objective, path.join(this.logsDir, 'planner.log'), this.abort.signal, { runId: this.state.runId });
    } catch (error) {
      if (this.deadlineExceeded() || this.abort.signal.aborted) {
        this.state.status = 'timed-out'; this.state.lastError = 'run time limit exceeded during planning'; await this.persist();
        throw new Error('run time limit exceeded during planning');
      }
      if (error.providerLimited) {
        this.state.status = 'provider-limited'; this.state.lastError = error.message;
        this.state.providerLimit = { at: now(), task: null, message: error.message };
        this.setProgress('provider-limited'); await this.persist(); return;
      }
      this.state.status = 'planning-failed'; this.state.lastError = error.message;
      this.setProgress('planning-failed'); await this.persist(); return;
    }
    if (this.deadlineExceeded() || this.abort.signal.aborted) {
      this.state.status = 'timed-out'; this.state.lastError = 'run time limit exceeded during planning'; await this.persist();
      throw new Error('run time limit exceeded during planning');
    }
    const planResult = response?.plan || response;
    await this.accountUsage(response?.usage);
    const plan = this.validatePlan(planResult);
    this.state.assumptions = plan.assumptions || [];
    this.state.tasks = plan.tasks.map((task) => ({ ...task, status: 'pending', attempts: 0, history: [] }));
    this.state.status = 'running';
    this.setProgress('ready');
    await this.persist();
  }

  async recover() {
    const branch = await this.ensureDevelopmentBranch();
    this.state = await readJson(this.stateFile);
    if (path.resolve(this.state.repositoryRoot || '') !== this.root || path.resolve(this.state.gitCommonDir || '') !== await gitCommonDir(this.root)) {
      throw new Error('recovery repository identity does not match the exact saved run');
    }
    if (branch !== this.state.branch) throw new Error(`recovery branch ${branch} does not match saved branch ${this.state.branch}; refusing rebind`);
    this.limits = { ...this.limits, ...(this.state.limits || {}) };
    this.deadlineMs = Number(this.state.deadlineAt);
    const head = await gitHead(this.root);
    for (const completed of this.state.tasks.filter((task) => task.status === 'completed')) {
      if (!completed.checkpoint || completed.commit !== completed.checkpoint.commit) throw new Error(`completed task ${completed.id} has no exact checkpoint binding`);
      await verifyCheckpoint(this.root, { ...completed.checkpoint, runId: this.state.runId, taskId: completed.id, verificationDigest: completed.checkpoint.verificationDigest });
      if (!await isAncestor(this.root, completed.commit, head)) throw new Error(`verified checkpoint ${completed.commit} is not on the active branch`);
    }
    for (const task of this.state.tasks) {
      if (!['running', 'verifying', 'checkpointing'].includes(task.status)) continue;
      const base = task.checkpointBase || task.beforeHead || this.state.currentCheckpoint || this.state.baselineHead;
      if (task.status === 'checkpointing' && head !== base) {
        const metadata = await verifyCheckpoint(this.root, {
          commit: head, base, runId: this.state.runId, taskId: task.id, verificationDigest: task.verificationDigest
        });
        task.status = 'completed'; task.commit = head;
        task.checkpoint = { commit: head, base, tree: metadata.tree, verificationDigest: task.verificationDigest };
        task.recovery = 'exact verified checkpoint recovered after interruption';
        this.state.currentCheckpoint = head;
      } else {
        if (head !== base) throw new Error(`unverified branch movement from ${base} to ${head}; checkpoint metadata is required`);
        task.status = task.attempts <= this.limits.maxRetries ? 'retry' : 'blocked';
        task.diagnostic = 'Previous runner ended before an exact verified checkpoint. Start a fresh isolated attempt from the saved checkpoint.';
        task.recovery = 'no exact task checkpoint found; scheduled clean retry';
      }
    }
    if (await gitHead(this.root) !== (this.state.currentCheckpoint || this.state.baselineHead)) throw new Error('active HEAD does not match the run verified checkpoint');
    if (this.deadlineExceeded()) throw new Error('run time limit already exceeded; recovery refused');
    this.state.status = 'running';
    this.setProgress('recovered');
    this.armDeadline();
    await this.persist();
  }

  dependencies(task) { return task.dependencies.map((id) => this.state.tasks.find((item) => item.id === id)); }
  runnable(task) { return ['pending', 'retry'].includes(task.status) && this.dependencies(task).every((d) => d?.status === 'completed'); }

  async verify(task) {
    return runVerification(task.verification, {
      cwd: task.workspaceRoot,
      timeoutMs: this.limits.taskTimeoutMs,
      deadlineMs: this.deadlineMs,
      signal: this.abort.signal,
      logFileFor: (index) => path.join(this.logsDir, `${task.id}-verify-${index + 1}.log`)
    });
  }

  async ensureProtectedUntouched(workspaceRoot) {
    const changed = await changedPaths(workspaceRoot);
    const violation = changed.find((candidate) => {
      const value = candidate.toLowerCase();
      return PROTECTED.some((protectedPath) => {
        const prefix = protectedPath.toLowerCase();
        return prefix.endsWith('/') ? value === prefix.slice(0, -1) || value.startsWith(prefix) : value === prefix;
      });
    });
    if (violation) throw new Error(`protected path changed by worker: ${violation}; attempt discarded`);
  }

  async runTask(task) {
    this.phase = `coding ${task.id}`;
    task.status = 'running'; task.attempts++; task.startedAt = now(); task.beforeHead = await gitHead(this.root); await this.persist();
    this.setProgress('coding', task);
    const logFile = path.join(this.logsDir, `${task.id}-attempt-${task.attempts}.log`);
    let workspaceRoot;
    let result;
    try {
      workspaceRoot = await createAttemptWorkspace({ root: this.root, runDir: this.runDir, runId: this.state.runId, taskId: task.id, attempt: task.attempts, base: task.beforeHead });
      task.workspaceRoot = workspaceRoot;
      if (this.abort.signal.aborted || await this.isStopped()) throw new Error('emergency stop requested before worker launch');
      await this.beginWorkerCall();
      result = await this.worker.execute(task, { ...this.state, workspaceRoot }, logFile, this.abort.signal);
      await this.accountUsage(result.usage);
    } catch (error) {
      result = { code: 1, stdout: '', stderr: `worker launch failed: ${error.message}`, timedOut: false, stopped: this.abort.signal.aborted };
    }
    const attemptRecord = { attempt: task.attempts, at: now(), exitCode: result.code, timedOut: !!result.timedOut, stopped: !!result.stopped, log: path.relative(this.runDir, logFile) };
    task.history.push(attemptRecord);
    try {
      if (result.providerLimited) throw new Error(`provider usage limit reached: ${(result.stderr || result.stdout || 'provider rejected the request').slice(-800)}`);
      if (result.stopped || await this.isStopped()) throw new Error(this.deadlineExceeded() ? 'run time limit exceeded during coding' : 'emergency stop requested');
      if (result.code !== 0) throw new Error(`worker exited ${result.code}: ${(result.stderr || result.stdout).slice(-1200)}`);
      if (await gitHead(workspaceRoot) !== task.beforeHead) throw new Error('worker modified Git HEAD; only the runner may create checkpoints');
      await this.ensureProtectedUntouched(workspaceRoot);
      if (!(await changedPaths(workspaceRoot)).length) {
        const evidence = `${result.stderr || ''}\n${result.stdout || ''}`.trim().slice(-1200);
        throw new Error(`worker produced no implementation changes${evidence ? `; worker output: ${evidence}` : ''}`);
      }
      this.phase = `verification ${task.id}`;
      task.status = 'verifying'; this.setProgress('verifying', task); await this.persist();
      const verification = await this.verify(task);
      this.phase = `checkpoint ${task.id}`;
      task.status = 'checkpointing'; task.verificationDigest = verification.digest; task.checkpointBase = task.beforeHead;
      this.setProgress('checkpointing', task); await this.persist();
      const saved = await checkpoint(workspaceRoot, this.root, task, { runId: this.state.runId, base: task.beforeHead, verificationDigest: verification.digest });
      task.status = 'completed'; task.commit = saved.commit; task.changed = saved.changed; task.completedAt = now(); delete task.diagnostic;
      task.checkpoint = saved;
      this.state.currentCheckpoint = saved.commit;
    } catch (error) {
      task.lastError = error.message;
      attemptRecord.failure = error.message;
      if (result.providerLimited) { task.status = 'provider-limited'; this.state.providerLimit = { at: now(), task: task.id, message: error.message }; }
      else if (this.deadlineExceeded()) task.status = 'blocked';
      else if (await this.isStopped() || result.stopped) task.status = 'stopped';
      else if (task.attempts <= this.limits.maxRetries) {
        task.status = 'retry'; task.diagnostic = `Attempt ${task.attempts} failed: ${error.message}. Inspect current files and logs, diagnose root cause, and make only remaining corrective changes.`;
      } else task.status = 'blocked';
    }
    delete task.workspaceRoot;
    if (workspaceRoot) await discardAttemptWorkspace(this.root, this.runDir, workspaceRoot).catch((error) => {
      task.cleanupError = error.message;
    });
    this.setProgress(task.status === 'completed' ? 'task-completed' : task.status, task);
    await this.persist();
  }

  async execute() {
    if (['provider-limited', 'planning-failed'].includes(this.state.status) && this.state.tasks.length === 0) {
      this.state.completedAt = now(); await this.persist(); await this.report(); return this.state;
    }
    if (!Number.isFinite(this.deadlineMs)) this.deadlineMs = Number(this.state.deadlineAt || (Date.now() + this.limits.runTimeoutMs));
    this.armDeadline();
    this.progressTimer = setInterval(() => this.emitProgress(), this.progressIntervalMs);
    this.progressTimer.unref();
    const stopWatcher = setInterval(async () => {
      if (await this.isStopped()) this.abort.abort();
    }, 200);
    stopWatcher.unref();
    try {
      while (this.state.tasks.some((t) => !TERMINAL.has(t.status))) {
        if (await this.isStopped()) { this.abort.abort(); for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) t.status = 'stopped'; break; }
        if (this.deadlineExceeded()) { if (!this.abort.signal.aborted) this.abort.abort(); for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = 'run time limit exceeded'; } break; }
        if (this.state.providerLimit) { for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = 'provider usage limit reached; no further calls attempted'; } break; }
        const budgetBlock = this.budgetReason();
        if (budgetBlock) { for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = budgetBlock; } break; }
        const task = this.state.tasks.find((t) => this.runnable(t));
        if (task) { await this.runTask(task); continue; }
        let changed = false;
        for (const item of this.state.tasks.filter((t) => ['pending', 'retry'].includes(t.status))) {
          if (this.dependencies(item).some((d) => ['blocked', 'failed', 'stopped'].includes(d?.status))) { item.status = 'blocked'; item.lastError = 'dependency did not complete'; changed = true; }
        }
        if (!changed) for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = 'dependency deadlock'; }
        await this.persist();
      }
    } finally {
      clearInterval(stopWatcher);
      clearInterval(this.progressTimer);
      if (this.deadlineTimer) clearTimeout(this.deadlineTimer);
    }
    this.state.status = this.state.tasks.every((t) => t.status === 'completed') ? 'completed' : (this.state.providerLimit ? 'provider-limited' : (await this.isStopped() ? 'stopped' : 'completed-with-blockers'));
    this.state.completedAt = now(); await this.persist(); await this.report();
    this.setProgress(this.state.status);
    return this.state;
  }

  async report() {
    const lines = ['# Autonomous engineering report', '', `- Run: ${this.state.runId}`, `- Status: ${this.state.status}`, `- Objective: ${this.state.objective}`, `- Started: ${this.state.startedAt}`, `- Finished: ${this.state.completedAt || 'not finished'}`, '', '## Assumptions', '', ...(this.state.assumptions.length ? this.state.assumptions.map((x) => `- ${x}`) : ['- None recorded.']), '', '## Tasks', ''];
    for (const task of this.state.tasks) lines.push(`- **${task.id} — ${task.title}**: ${task.status}; attempts=${task.attempts}${task.commit ? `; commit=${task.commit}` : ''}${task.lastError ? `; error=${task.lastError}` : ''}`);
    lines.push('', '## Safety and logs', '', `- Emergency stop latch: ${await this.isStopped() ? 'SET' : 'clear'}`, `- Execution logs: ${this.logsDir}`, `- Protected paths: ${PROTECTED.join(', ')}`, '- No remote push or protected-branch operation is performed by the runner.', '');
    await fs.writeFile(this.reportFile, lines.join('\n'), 'utf8');
  }
}
