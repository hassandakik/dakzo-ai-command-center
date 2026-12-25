import fs from 'node:fs/promises';
import path from 'node:path';
import { randomUUID } from 'node:crypto';
import { atomicJson, now, processExists, readJson, safeId } from './util.mjs';
import { assertCheckpointTarget, changedPaths, checkpoint, checkpointChangedPaths, gitBranch, gitCommonDir, gitHead, isAncestor, stageCheckpointTree, verifyCheckpoint } from './git.mjs';
import { createAttemptWorkspace, discardAttemptWorkspace } from './workspace.mjs';
import { runVerification, validateVerificationSpecs } from './verification.mjs';

const DEFAULT_LIMITS = Object.freeze({ maxTasks: 12, maxRetries: 2, maxWorkerCalls: 40, maxTotalTokens: 500_000, maxOutputBytes: 2_000_000, taskTimeoutMs: 1_200_000, runTimeoutMs: 14_400_000 });

function validateLimits(limits, context = "runner") {
  for (const key of Object.keys(DEFAULT_LIMITS)) {
    const value = limits?.[key];
    const minimum = key === 'maxRetries' ? 0 : 1;
    if (!Number.isSafeInteger(value) || value < minimum || (key.endsWith('TimeoutMs') && value > 0x7fffffff)) {
      throw new Error(`invalid ${context} limit ${key}`);
    }
  }
  return { ...limits };
}

function validateSavedBudget(budget, limits) {
  for (const key of ['workerCallsUsed', 'tokensUsed']) {
    if (!Number.isSafeInteger(budget?.[key]) || budget[key] < 0) throw new Error(`invalid saved budget ${key}`);
  }
  if (budget.maxWorkerCalls !== limits.maxWorkerCalls || budget.maxTotalTokens !== limits.maxTotalTokens || budget.workerCallsUsed > limits.maxWorkerCalls) {
    throw new Error('saved budget does not match persisted limits');
  }
  const counters = ['reportedCalls', 'unmeteredCalls', 'unaccountedCalls'];
  const accounting = ['usageRequired', 'pendingUsage', ...counters];
  // Only a wholly absent accounting schema is a legacy record. A partially
  // missing modern record is ambiguous and must not silently become legacy.
  if (accounting.every(key => !Object.hasOwn(budget, key))) return;
  if (typeof budget.usageRequired !== 'boolean' || typeof budget.pendingUsage !== 'boolean' ||
      counters.some(key => !Number.isSafeInteger(budget[key]) || budget[key] < 0) ||
      counters.reduce((sum, key) => sum + BigInt(budget[key]), BigInt(Number(budget.pendingUsage))) !== BigInt(budget.workerCallsUsed) ||
      (budget.usageRequired && budget.unmeteredCalls !== 0)) {
    throw new Error('invalid saved worker accounting tally');
  }
}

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
    this.limits = validateLimits({ ...DEFAULT_LIMITS, ...(options.limits || {}) });
    this.worker.configureLimits?.(this.limits);
    this.abort = new AbortController();
    const relativeRunDir = path.relative(this.root, this.runDir).replaceAll('\\', '/');
    this.internalPrefix = relativeRunDir && !relativeRunDir.startsWith('../') ? `${relativeRunDir.replace(/\/$/, '')}/` : null;
  }

  // Serialize cooperating acquire/release transitions, including stale recovery.
  // A crash during a transition leaves a guard for explicit operator inspection;
  // guessing that an existing guard is stale would reintroduce the same race.
  async withLockTransition(operation) {
    const guard = `${this.lockFile}.transition`;
    try { await fs.mkdir(guard); }
    catch (error) {
      if (error.code === 'EEXIST') throw new Error('another autonomous runner lock transition is active or interrupted; inspect before recovery');
      throw error;
    }
    try { return await operation(); }
    finally { await fs.rmdir(guard); }
  }

  async acquire() {
    await fs.mkdir(this.runDir, { recursive: true });
    await this.withLockTransition(async () => {
      const lock = await readJson(this.lockFile, null);
      if (lock !== null) {
        if (!Number.isSafeInteger(lock.pid) || lock.pid <= 0 || lock.pid > 0x7fffffff) {
          throw new Error('ambiguous runner lock record; inspect before recovery');
        }
        if (processExists(lock.pid)) throw new Error(`another autonomous runner is active (PID ${lock.pid})`);
        await fs.rename(this.lockFile, `${this.lockFile}.stale-${randomUUID()}`);
      }
      const token = randomUUID();
      // Keep exclusive creation even inside the cooperative transition guard.
      // A partial record after interruption is not automatically reclaimed.
      await fs.writeFile(this.lockFile, JSON.stringify({ pid: process.pid, startedAt: now(), token }), { flag: 'wx' });
      this.lockToken = token;
    });
  }

  async assertLockOwnership() {
    const lock = await readJson(this.lockFile, null);
    if (!this.lockToken || !lock || lock.pid !== process.pid || lock.token !== this.lockToken) {
      throw new Error('runner lock ownership missing or changed; refusing further work');
    }
  }

  async release() {
    if (!this.lockToken) return;
    await this.withLockTransition(async () => {
      await this.assertLockOwnership();
      await fs.unlink(this.lockFile);
      this.lockToken = null;
    });
  }
  async persist() {
    await this.assertLockOwnership();
    if (this.stopReason) this.state.stopReason = this.stopReason;
    this.state.updatedAt = now(); this.state.progress = this.progressSnapshot();
    await atomicJson(this.stateFile, this.state);
  }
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
    if (budget.pendingUsage || budget.unaccountedCalls > 0) return 'unaccounted worker usage; refusing further calls';
    if (budget.workerCallsUsed >= budget.maxWorkerCalls) return 'worker call budget exhausted';
    if (budget.tokensUsed >= budget.maxTotalTokens) return 'observed token budget exhausted';
    return null;
  }
  async beginWorkerCall() {
    await this.assertDispatchAllowed();
    const reason = this.budgetReason();
    if (reason) throw new Error(reason);
    this.state.budget.workerCallsUsed++;
    this.state.budget.pendingUsage = true;
    await this.persist();
  }
  async accountUsage(usage) {
    const budget = this.state.budget;
    if (!budget.pendingUsage) throw new Error('no pending worker usage to account');
    const tokens = usage?.totalTokens;
    const valid = Number.isSafeInteger(tokens) && tokens >= 0 && Number.isSafeInteger(budget.tokensUsed + tokens);
    if (valid) budget.tokensUsed += tokens;
    if (usage == null && !budget.usageRequired) budget.unmeteredCalls++;
    else if (!valid || (budget.usageRequired ? usage?.complete !== true : usage?.complete === false)) budget.unaccountedCalls++;
    else budget.reportedCalls++;
    budget.pendingUsage = false;
    await this.persist();
  }
  async recoverUsage() {
    const budget = this.state.budget;
    // Legacy runs cannot prove that earlier provider calls had complete usage.
    if (budget.usageRequired === undefined) {
      budget.usageRequired = this.worker.requiresUsage === true;
      budget.pendingUsage = false;
      budget.unaccountedCalls = budget.usageRequired ? budget.workerCallsUsed : 0;
      budget.unmeteredCalls = budget.usageRequired ? 0 : budget.workerCallsUsed;
      budget.reportedCalls = 0;
    } else if (!budget.usageRequired && this.worker.requiresUsage === true) {
      budget.usageRequired = true;
      budget.unaccountedCalls += budget.unmeteredCalls;
      budget.unmeteredCalls = 0;
    }
    if (budget.pendingUsage) await this.accountUsage(undefined);
  }
  requestStop(reason = 'emergency stop requested') {
    this.stopReason ||= reason;
    if (!this.abort.signal.aborted) this.abort.abort(new Error(this.stopReason));
  }
  async isStopped() {
    if (this.stopReason) return true;
    try {
      // A dangling symlink or another unexpected directory entry is also a
      // latch. Only a confirmed missing entry is clear.
      await fs.lstat(this.stopFile);
      this.requestStop();
    } catch (error) {
      if (error.code !== 'ENOENT') this.requestStop(`emergency stop latch unreadable: ${error.code || error.message}`);
    }
    return !!this.stopReason;
  }
  watchStop() {
    let polling = false;
    const timer = setInterval(async () => {
      if (polling) return;
      polling = true;
      try { await this.isStopped(); }
      finally { polling = false; }
    }, 200);
    // Keep the watcher referenced while a worker may be awaiting cancellation.
    return () => clearInterval(timer);
  }
  async assertDispatchAllowed() {
    if (await this.isStopped()) throw new Error(this.stopReason);
    if (this.deadlineExceeded()) throw new Error('run time limit exceeded');
    if (this.abort.signal.aborted) {
      this.requestStop();
      throw new Error(this.stopReason);
    }
  }
  async planningInterrupted() {
    if (await this.isStopped() || (this.abort.signal.aborted && !this.deadlineExceeded())) {
      this.requestStop();
      this.state.status = 'stopped'; this.state.lastError = this.stopReason;
      this.setProgress('stopped'); await this.persist(); return true;
    }
    if (this.deadlineExceeded()) {
      this.state.status = 'timed-out'; this.state.lastError = 'run time limit exceeded during planning'; await this.persist();
      throw new Error(this.state.lastError);
    }
    return false;
  }
  async ensureDevelopmentBranch() {
    const branch = await gitBranch(this.root);
    if (!branch || branch === 'main' || branch === 'master' || branch.startsWith('release/')) throw new Error(`refusing autonomous work on protected or detached branch: ${branch || '(detached)'}`);
    return branch;
  }

  async assertRunTarget() {
    await this.assertLockOwnership();
    await assertCheckpointTarget(this.root, this.state.branch, this.state.currentCheckpoint || this.state.baselineHead, this.state.gitCommonDir);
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

  async assertNoUnreconciledCheckpoint() {
    const saved = await readJson(this.stateFile, null);
    if (saved?.tasks?.some(task => task.status === 'checkpointing')) {
      throw new Error('unreconciled checkpoint intent; recover the saved run before starting or executing');
    }
  }

  runLogDirectory(id = this.state.runId) {
    if (typeof id !== 'string' || !id || safeId(id, '') !== id) throw new Error('invalid saved run ID for logs');
    return path.join(this.logsDir, id);
  }

  attemptLogDirectory(task) {
    if (typeof task.id !== 'string' || !task.id || safeId(task.id, '') !== task.id ||
        !Number.isSafeInteger(task.attempts) || task.attempts < 1) throw new Error('invalid attempt identity for logs');
    return path.join(this.runLogDirectory(), `${task.id}-attempt-${task.attempts}`);
  }

  // A new run replaces the live state, but its predecessor may hold the only
  // references to earlier attempts and their evidence. Preserve exact bytes
  // before replacement, including interrupted or legacy runs. An existing
  // conflicting snapshot requires inspection rather than overwriting history.
  async preservePreviousState() {
    await this.assertLockOwnership();
    let previous;
    try { previous = await fs.readFile(this.stateFile); }
    catch (error) { if (error.code === 'ENOENT') return; throw error; }
    const saved = JSON.parse(previous.toString('utf8'));
    const directory = this.runLogDirectory(saved?.runId ?? '');
    await fs.mkdir(directory, { recursive: true });
    const archive = path.join(directory, 'retired-state.json');
    try { await fs.writeFile(archive, previous, { flag: 'wx' }); }
    catch (error) {
      if (error.code !== 'EEXIST') throw error;
      if (!(await fs.readFile(archive)).equals(previous)) throw new Error('retired state evidence conflict; inspect before starting a fresh run');
    }
  }

  async initialize(objective) {
    if (await this.isStopped()) throw new Error(`emergency stop is latched at ${this.stopFile}; clear it explicitly before a new run`);
    const branch = await this.ensureDevelopmentBranch();
    await this.assertLockOwnership();
    await this.assertNoUnreconciledCheckpoint();
    const initialPaths = (await changedPaths(this.root)).filter((p) => !this.internalPrefix || !p.startsWith(this.internalPrefix));
    const allowedBaseline = initialPaths.filter((p) => p.startsWith('tools/autonomous/') || p === '.gitignore');
    const unsafe = initialPaths.filter((p) => !allowedBaseline.includes(p));
    if (unsafe.length) throw new Error(`refusing to start with unrelated worktree changes: ${unsafe.join(', ')}`);
    const baselineHead = await gitHead(this.root);
    await this.preservePreviousState();
    const startedAt = now();
    this.deadlineMs = Date.parse(startedAt) + this.limits.runTimeoutMs;
    this.state = {
      schema: 1, runId: `${Date.now()}-${process.pid}`, objective, assumptions: [],
      status: 'planning', startedAt, deadlineAt: this.deadlineMs, updatedAt: now(), branch, baselineHead, currentCheckpoint: baselineHead,
      repositoryRoot: this.root, gitCommonDir: await gitCommonDir(this.root), allowedBaseline,
      limits: this.limits, tasks: [], budget: { maxWorkerCalls: this.limits.maxWorkerCalls, workerCallsUsed: 0, maxTotalTokens: this.limits.maxTotalTokens, tokensUsed: 0, usageRequired: this.worker.requiresUsage === true, pendingUsage: false, reportedCalls: 0, unmeteredCalls: 0, unaccountedCalls: 0 }
    };
    // Reserve a fresh run namespace before persisting or calling the planner.
    await fs.mkdir(this.logsDir, { recursive: true });
    await fs.mkdir(this.runLogDirectory());
    await this.persist();
    this.phase = 'planning';
    this.setProgress('planning');
    await this.persist();
    this.armDeadline();
    const stopWatching = this.watchStop();
    try {
      let response;
      try {
        await this.assertRunTarget();
        await this.beginWorkerCall();
        await this.assertDispatchAllowed();
        response = await this.worker.plan(objective, path.join(this.runLogDirectory(), 'planner.log'), this.abort.signal, { runId: this.state.runId });
      } catch (error) {
        if (this.state.budget.pendingUsage) await this.accountUsage(error.usage);
        if (await this.planningInterrupted()) return;
        if (error.providerLimited) {
          this.state.status = 'provider-limited'; this.state.lastError = error.message;
          this.state.providerLimit = { at: now(), task: null, message: error.message };
          this.setProgress('provider-limited'); await this.persist(); return;
        }
        this.state.status = 'planning-failed'; this.state.lastError = error.message;
        this.setProgress('planning-failed'); await this.persist(); return;
      }
      await this.accountUsage(response?.usage);
      if (await this.planningInterrupted()) return;
      const planResult = response?.plan || response;
      const plan = this.validatePlan(planResult);
      this.state.assumptions = plan.assumptions || [];
      this.state.tasks = plan.tasks.map((task) => ({ ...task, status: 'pending', attempts: 0, history: [] }));
      this.state.status = 'running';
      this.setProgress('ready');
      await this.persist();
    } finally {
      stopWatching();
      if (this.deadlineTimer) clearTimeout(this.deadlineTimer);
    }
  }

  async recover() {
    await this.assertLockOwnership();
    const branch = await this.ensureDevelopmentBranch();
    this.state = await readJson(this.stateFile);
    if (path.resolve(this.state.repositoryRoot || '') !== this.root || path.resolve(this.state.gitCommonDir || '') !== await gitCommonDir(this.root)) {
      throw new Error('recovery repository identity does not match the exact saved run');
    }
    if (branch !== this.state.branch) throw new Error(`recovery branch ${branch} does not match saved branch ${this.state.branch}; refusing rebind`);
    if (this.state.schema !== 1 || !Array.isArray(this.state.tasks)) throw new Error('invalid saved run schema');
    // Cancellation belongs to the saved run, not just the process or latch file.
    // Recognize legacy stopped records too; clearing the latch permits a new run,
    // never re-dispatch of a cancelled one.
    if (Object.hasOwn(this.state, 'stopReason')) {
      if (typeof this.state.stopReason !== 'string' || !this.state.stopReason.trim()) throw new Error('invalid saved stop reason');
      this.requestStop(this.state.stopReason);
    } else if (this.state.status === 'stopped' || this.state.tasks.some(task => task.status === 'stopped')) {
      this.requestStop('saved run was stopped');
    }
    await this.isStopped();
    this.limits = validateLimits(this.state.limits, "saved runner");
    validateSavedBudget(this.state.budget, this.limits);
    this.deadlineMs = this.state.deadlineAt;
    const started = Date.parse(this.state.startedAt);
    if (!Number.isSafeInteger(this.deadlineMs) || !Number.isFinite(started) || this.deadlineMs <= started) {
      throw new Error('invalid or missing saved run deadline');
    }
    // Older runs set their deadline shortly after writing the initial state.
    // Never extend the original elapsed-time budget when resuming those runs.
    this.deadlineMs = Math.min(this.deadlineMs, started + this.limits.runTimeoutMs);
    this.state.deadlineAt = this.deadlineMs;
    this.worker.configureLimits?.(this.limits);
    const head = await gitHead(this.root);
    // A completed record is useful only when its exact metadata and path
    // evidence agree, and the records form one uninterrupted checkpoint chain.
    const completedTasks = this.state.tasks.filter(task => task.status === 'completed');
    const byBase = new Map();
    for (const completed of completedTasks) {
      const binding = completed.checkpoint;
      if (!binding || completed.commit !== binding.commit ||
          !/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(binding.tree || '') ||
          binding.tree !== completed.verifiedTree || binding.base !== completed.beforeHead ||
          binding.base !== completed.checkpointBase ||
          !/^[a-f0-9]{64}$/.test(binding.verificationDigest || '') ||
          binding.verificationDigest !== completed.verificationDigest) {
        throw new Error(`completed task ${completed.id} has no exact checkpoint binding`);
      }
      await verifyCheckpoint(this.root, { ...binding, runId: this.state.runId, taskId: completed.id });
      if (!await isAncestor(this.root, completed.commit, head)) throw new Error(`verified checkpoint ${completed.commit} is not on the active branch`);
      const paths = await checkpointChangedPaths(this.root, binding.base, binding.tree);
      await this.ensureProtectedUntouched(this.root, paths);
      const matchesPaths = value => Array.isArray(value) && value.length === paths.length && value.every((name, index) => name === paths[index]);
      if (!matchesPaths(binding.changed) || !matchesPaths(completed.changed)) throw new Error(`checkpoint changed-path evidence mismatch for ${completed.id}`);
      if (byBase.has(binding.base)) throw new Error('duplicate checkpoint base in saved run');
      byBase.set(binding.base, binding.commit);
    }
    let chainTip = this.state.baselineHead;
    for (let count = 0; count < completedTasks.length; count++) {
      if (!byBase.has(chainTip)) throw new Error('saved checkpoint chain is incomplete');
      chainTip = byBase.get(chainTip);
    }
    if (chainTip !== this.state.currentCheckpoint) throw new Error('saved checkpoint chain does not match current checkpoint');
    const activeTasks = this.state.tasks.filter(task => ['running', 'verifying', 'checkpointing'].includes(task.status));
    if (activeTasks.length > 1) throw new Error('multiple active checkpoint attempts in saved sequential run');
    const hadCheckpointIntent = activeTasks.some(task => task.status === 'checkpointing');
    for (const task of this.state.tasks) {
      if (!['running', 'verifying', 'checkpointing'].includes(task.status)) continue;
      const base = task.checkpointBase || task.beforeHead || this.state.currentCheckpoint || this.state.baselineHead;
      if (base !== chainTip || (task.beforeHead && task.beforeHead !== base)) throw new Error('active checkpoint base differs from saved checkpoint chain');
      if (task.status === 'checkpointing' && head !== base) {
        if (!task.verifiedTree) throw new Error('checkpoint metadata lacks exact verified tree; recovery refused');
        const metadata = await verifyCheckpoint(this.root, {
          commit: head, base, tree: task.verifiedTree, runId: this.state.runId, taskId: task.id, verificationDigest: task.verificationDigest
        });
        const changed = await checkpointChangedPaths(this.root, base, metadata.tree);
        await this.ensureProtectedUntouched(this.root, changed);
        task.status = 'completed'; task.commit = head; task.changed = changed;
        task.beforeHead = base; task.checkpointBase = base;
        task.checkpoint = { commit: head, base, tree: metadata.tree, changed, verificationDigest: task.verificationDigest };
        task.recoveredAt = now();
        delete task.diagnostic;
        task.recovery = 'exact verified checkpoint recovered after interruption';
        this.state.currentCheckpoint = head;
      } else {
        if (head !== base) throw new Error(`unverified branch movement from ${base} to ${head}; checkpoint metadata is required`);
        task.status = task.attempts <= this.limits.maxRetries ? 'retry' : 'blocked';
        task.diagnostic = 'Previous runner ended before an exact verified checkpoint. Start a fresh isolated attempt from the saved checkpoint.';
        task.recovery = 'no exact task checkpoint found; scheduled clean retry';
        // Only annotate an existing record; legacy attempts may lack a durable
        // log reference. Never invent an exit code or evidence for a crash.
        const record = task.history?.find(item => item.attempt === task.attempts);
        if (record) {
          record.interruptedAt ??= now();
          if (record.outcome === 'pending') record.outcome = 'interrupted';
        }
      }
      this.retainWorkspaceReference(task, 'interrupted attempt; manual inspection required');
    }
    await this.assertRunTarget();
    // Validate and reconcile any already-integrated checkpoint before recording
    // cancellation, but never dispatch a retry or a later task on this run.
    if (await this.isStopped()) {
      for (const task of this.state.tasks) if (!TERMINAL.has(task.status)) task.status = 'stopped';
      this.state.status = 'stopped'; this.state.lastError = this.stopReason;
      await this.recoverUsage();
      this.setProgress('stopped'); await this.persist();
      return;
    }
    if (this.deadlineExceeded()) {
      if (!hadCheckpointIntent) throw new Error('run time limit already exceeded; recovery refused');
      // A deadline limits new work, not reconciliation of an already-integrated
      // checkpoint. Persist the verified outcome without resuming dispatch.
      for (const task of this.state.tasks) if (!TERMINAL.has(task.status)) {
        task.status = 'blocked'; task.lastError = 'run time limit exceeded during checkpoint recovery';
      }
      this.state.status = this.state.tasks.every(task => task.status === 'completed') ? 'completed' : 'timed-out';
      await this.recoverUsage();
      this.setProgress(this.state.status); await this.persist();
      return;
    }
    await this.recoverUsage();
    if (!this.state.tasks.length) {
      if (!['provider-limited', 'planning-failed', 'timed-out', 'stopped'].includes(this.state.status)) {
        this.state.status = 'planning-failed';
        this.state.lastError = 'interrupted planning; no durable task plan to resume';
      }
      this.setProgress(this.state.status);
      await this.persist();
      return;
    }
    this.state.status = 'running';
    this.setProgress('recovered');
    this.armDeadline();
    await this.persist();
  }

  dependencies(task) { return task.dependencies.map((id) => this.state.tasks.find((item) => item.id === id)); }
  runnable(task) { return ['pending', 'retry'].includes(task.status) && this.dependencies(task).every((d) => d?.status === 'completed'); }

  async verify(task) {
    const directory = path.join(this.attemptLogDirectory(task), 'verification');
    // Exclusive reservation prevents a repeated verification from appending
    // to an earlier test result, even within the same attempt.
    await fs.mkdir(directory);
    return runVerification(task.verification, {
      cwd: task.workspaceRoot,
      timeoutMs: this.limits.taskTimeoutMs,
      deadlineMs: this.deadlineMs,
      signal: this.abort.signal,
      logFileFor: (index) => path.join(directory, `verify-${index + 1}.log`)
    });
  }

  async ensureProtectedUntouched(workspaceRoot, candidatePaths) {
    const changed = candidatePaths ?? await changedPaths(workspaceRoot);
    const violation = changed.find((candidate) => {
      const value = candidate.toLowerCase();
      return PROTECTED.some((protectedPath) => {
        const prefix = protectedPath.toLowerCase();
        return prefix.endsWith('/') ? value === prefix.slice(0, -1) || value.startsWith(prefix) : value === prefix;
      });
    });
    if (violation) throw new Error(`protected path changed by worker: ${violation}; attempt discarded`);
  }

  // Saved workspace paths are diagnostic references, not proof of ownership.
  // Never remove a retained candidate during recovery: it may contain later
  // changes or evidence. Move the reference out of the active attempt so a
  // clean retry does not silently overwrite it.
  retainWorkspaceReference(task, reason) {
    if (typeof task.workspaceRoot === 'string' && task.workspaceRoot.length) {
      task.retainedWorkspaces ??= [];
      if (!task.retainedWorkspaces.some(item => item.directory === task.workspaceRoot && item.attempt === task.attempts)) {
        task.retainedWorkspaces.push({ directory: task.workspaceRoot, attempt: task.attempts, reason });
      }
    }
    delete task.workspaceRoot;
  }

  async integrateCheckpoint(workspaceRoot, task, verification) {
    return checkpoint(workspaceRoot, this.root, task, { runId: this.state.runId, base: task.beforeHead, verificationDigest: verification.digest, expectedTree: task.verifiedTree, expectedBranch: this.state.branch, expectedCommonDir: this.state.gitCommonDir });
  }

  async runTask(task) {
    this.phase = `coding ${task.id}`;
    delete task.verifiedTree;
    task.status = 'running'; task.attempts++; task.startedAt = now(); task.beforeHead = this.state.currentCheckpoint || this.state.baselineHead; await this.persist();
    this.setProgress('coding', task);
    const attemptDirectory = this.attemptLogDirectory(task);
    // Older runs may not yet have a scoped log directory. Leave their flat
    // historical logs untouched. A conflicting attempt directory is not reusable.
    await fs.mkdir(this.runLogDirectory(), { recursive: true });
    await fs.mkdir(attemptDirectory);
    const logFile = path.join(attemptDirectory, 'worker.log');
    // Persist the reserved path before creating the workspace or dispatching.
    // Pending means the worker outcome is not yet known, not that a log exists.
    const attemptRecord = { attempt: task.attempts, startedAt: task.startedAt, outcome: 'pending', log: path.relative(this.runDir, logFile) };
    task.history.push(attemptRecord);
    await this.persist();
    let workspaceRoot;
    let result;
    let integrationAttempted = false;
    try {
      await this.assertRunTarget();
      workspaceRoot = await createAttemptWorkspace({ root: this.root, runDir: this.runDir, runId: this.state.runId, taskId: task.id, attempt: task.attempts, base: task.beforeHead });
      task.workspaceRoot = workspaceRoot;
      await this.persist();
      await this.assertDispatchAllowed();
      await this.assertRunTarget();
      await this.beginWorkerCall();
      await this.assertDispatchAllowed();
      result = await this.worker.execute(task, { ...this.state, workspaceRoot }, logFile, this.abort.signal);
      Object.assign(attemptRecord, { outcome: 'returned', at: now(), exitCode: result.code, timedOut: !!result.timedOut, stopped: !!result.stopped });
    } catch (error) {
      result = { code: 1, stdout: '', stderr: `worker launch failed: ${error.message}`, timedOut: false, stopped: this.abort.signal.aborted, usage: error.usage };
      Object.assign(attemptRecord, { outcome: 'error', at: now(), workerError: error.message });
    }
    // Account for usage and the known result in the same durable snapshot.
    // A failed state write is not a worker failure and must stop processing.
    if (this.state.budget.pendingUsage) await this.accountUsage(result.usage);
    else await this.persist();
    try {
      if (result.providerLimited) throw new Error(`provider usage limit reached: ${(result.stderr || result.stdout || 'provider rejected the request').slice(-800)}`);
      if (result.stopped || this.abort.signal.aborted || await this.isStopped()) throw new Error(this.deadlineExceeded() && !this.stopReason ? 'run time limit exceeded during coding' : 'emergency stop requested');
      if (result.code !== 0) throw new Error(`worker exited ${result.code}: ${(result.stderr || result.stdout).slice(-1200)}`);
      if (await gitHead(workspaceRoot) !== task.beforeHead) throw new Error('worker modified Git HEAD; only the runner may create checkpoints');
      await this.ensureProtectedUntouched(workspaceRoot);
      if (!(await changedPaths(workspaceRoot)).length) {
        const evidence = `${result.stderr || ''}\n${result.stdout || ''}`.trim().slice(-1200);
        throw new Error(`worker produced no implementation changes${evidence ? `; worker output: ${evidence}` : ''}`);
      }
      const candidate = await stageCheckpointTree(workspaceRoot, task.beforeHead);
      await this.ensureProtectedUntouched(workspaceRoot, candidate.paths);
      this.phase = `verification ${task.id}`;
      attemptRecord.verificationLogDirectory = path.relative(this.runDir, path.join(attemptDirectory, 'verification'));
      task.status = 'verifying'; this.setProgress('verifying', task); await this.persist();
      const verification = await this.verify(task);
      if (this.abort.signal.aborted || this.deadlineExceeded() || await this.isStopped()) throw new Error('verification interrupted before checkpoint');
      task.verifiedTree = candidate.tree;
      this.phase = `checkpoint ${task.id}`;
      task.status = 'checkpointing'; task.verificationDigest = verification.digest; task.checkpointBase = task.beforeHead;
      this.setProgress('checkpointing', task); await this.persist();
      await this.assertDispatchAllowed();
      await this.assertRunTarget();
      integrationAttempted = true;
      const saved = await this.integrateCheckpoint(workspaceRoot, task, verification);
      task.status = 'completed'; task.commit = saved.commit; task.changed = saved.changed; task.completedAt = now(); delete task.diagnostic;
      task.checkpoint = saved;
      this.state.currentCheckpoint = saved.commit;
    } catch (error) {
      task.lastError = error.message;
      attemptRecord.failure = error.message;
      // Once integration was attempted, an error does not prove the branch was
      // unchanged. Never demote or erase the durable intent on an uncertain
      // target, including when the merge succeeded but acknowledgement failed.
      if (integrationAttempted) {
        try { await this.assertRunTarget(); }
        catch (targetError) {
          // Keep the intent and candidate worktree for exact recovery/inspection.
          // If we still own the lock, retain any cancellation and diagnostics.
          try { await this.persist(); } catch { /* the earlier intent remains */ }
          throw new Error(`checkpoint integration uncertain; recovery required: ${error.message}; ${targetError.message}`, { cause: error });
        }
      }
      if (result.providerLimited) { task.status = 'provider-limited'; this.state.providerLimit = { at: now(), task: task.id, message: error.message }; }
      else if (await this.isStopped()) task.status = 'stopped';
      else if (this.deadlineExceeded()) task.status = 'blocked';
      else if (result.stopped || this.abort.signal.aborted) { this.requestStop(); task.status = 'stopped'; }
      else if (task.attempts <= this.limits.maxRetries) {
        task.status = 'retry'; task.diagnostic = `Attempt ${task.attempts} failed: ${error.message}. Inspect current files and logs, diagnose root cause, and make only remaining corrective changes.`;
      } else task.status = 'blocked';
    }
    if (workspaceRoot) await discardAttemptWorkspace(this.root, this.runDir, workspaceRoot).catch((error) => {
      task.cleanupError = error.message;
      this.retainWorkspaceReference(task, 'attempt cleanup failed; manual inspection required');
    });
    delete task.workspaceRoot;
    this.setProgress(task.status === 'completed' ? 'task-completed' : task.status, task);
    await this.persist();
  }

  async execute() {
    await this.assertLockOwnership();
    await this.assertNoUnreconciledCheckpoint();
    if (this.state.tasks.length === 0) {
      if (this.deadlineTimer) clearTimeout(this.deadlineTimer);
      if (await this.isStopped()) {
        this.state.status = 'stopped'; this.state.lastError = this.stopReason;
      } else if (!['provider-limited', 'planning-failed', 'timed-out', 'stopped'].includes(this.state.status)) {
        this.state.status = 'planning-failed';
        this.state.lastError = 'no durable task plan to execute';
      }
      this.state.completedAt = now(); await this.persist(); await this.report(); return this.state;
    }
    if (!Number.isFinite(this.deadlineMs)) this.deadlineMs = Number(this.state.deadlineAt || (Date.now() + this.limits.runTimeoutMs));
    this.armDeadline();
    this.progressTimer = setInterval(() => this.emitProgress(), this.progressIntervalMs);
    this.progressTimer.unref();
    const stopWatching = this.watchStop();
    try {
      while (this.state.tasks.some((t) => !TERMINAL.has(t.status))) {
        if (await this.isStopped()) { this.abort.abort(); for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) t.status = 'stopped'; break; }
        if (this.deadlineExceeded()) { if (!this.abort.signal.aborted) this.abort.abort(); for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = 'run time limit exceeded'; } break; }
        if (this.state.providerLimit) { for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = 'provider usage limit reached; no further calls attempted'; } break; }
        const budgetBlock = this.budgetReason();
        if (budgetBlock) { for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = budgetBlock; } break; }
        try { await this.assertRunTarget(); }
        catch (error) {
          for (const t of this.state.tasks) if (!TERMINAL.has(t.status)) { t.status = 'blocked'; t.lastError = error.message; }
          await this.persist();
          break;
        }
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
      stopWatching();
      clearInterval(this.progressTimer);
      if (this.deadlineTimer) clearTimeout(this.deadlineTimer);
    }
    this.state.status = await this.isStopped() ? 'stopped' : (this.state.tasks.every((t) => t.status === 'completed') && !this.state.budget.unaccountedCalls && !this.state.budget.pendingUsage ? 'completed' : (this.state.providerLimit ? 'provider-limited' : 'completed-with-blockers'));
    this.state.completedAt = now(); await this.persist(); await this.report();
    this.setProgress(this.state.status);
    return this.state;
  }

  async report() {
    await this.assertLockOwnership();
    const lines = ['# Autonomous engineering report', '', `- Run: ${this.state.runId}`, `- Status: ${this.state.status}`, `- Objective: ${this.state.objective}`, `- Started: ${this.state.startedAt}`, `- Finished: ${this.state.completedAt || 'not finished'}`, '', '## Assumptions', '', ...(this.state.assumptions.length ? this.state.assumptions.map((x) => `- ${x}`) : ['- None recorded.']), '', '## Tasks', ''];
    for (const task of this.state.tasks) lines.push(`- **${task.id} — ${task.title}**: ${task.status}; attempts=${task.attempts}${task.commit ? `; commit=${task.commit}` : ''}${task.lastError ? `; error=${task.lastError}` : ''}`);
    const retained = this.state.tasks.flatMap(task => (task.retainedWorkspaces || []).map(item => ({ taskId: task.id, ...item })));
    if (retained.length) {
      lines.push('', '## Retained workspace references (existence and ownership not verified)', '');
      for (const item of retained) lines.push(`- Task ${item.taskId}, attempt ${item.attempt}: ${JSON.stringify(item.directory)} — ${item.reason}`);
    }
    const budget = this.state.budget;
    lines.push('', '## Observed worker usage (not an enforced provider token cap)', '',
      `- Calls reserved: ${budget.workerCallsUsed}`, `- Observed token sum (may be incomplete): ${budget.tokensUsed}`,
      `- Calls with reported usage: ${budget.reportedCalls}`, `- Unmetered calls: ${budget.unmeteredCalls}`,
      `- Calls with unaccounted usage: ${budget.unaccountedCalls}`, `- Pending usage: ${budget.pendingUsage}`, '');
    lines.push('', '## Safety and logs', '', `- Emergency stop observed: ${await this.isStopped() ? this.stopReason : 'none'}`, `- Run-scoped execution logs: ${this.runLogDirectory()}`, `- Legacy log root (if present): ${this.logsDir}`, `- Protected paths: ${PROTECTED.join(', ')}`, '- No remote push or protected-branch operation is performed by the runner.', '');
    await fs.writeFile(this.reportFile, lines.join('\n'), 'utf8');
  }
}
