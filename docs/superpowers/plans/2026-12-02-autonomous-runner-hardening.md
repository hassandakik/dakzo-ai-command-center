# Autonomous Runner Hardening Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver a verified, bounded, isolated DAKZO autonomous engineering runner and a real authenticated Codex CLI demonstration.

**Architecture:** Codex edits a fresh detached attempt worktree while the controller retains state and policy authority. Typed verification adapters run direct executable argument arrays, require observed meaningful tests, and permit only verified runner-authored checkpoints to fast-forward the exact run branch.

**Tech Stack:** Node.js ESM, Node test runner, Git CLI, authenticated Codex CLI, Windows process controls.

**Spec:** `docs/superpowers/specs/2026-12-02-autonomous-runner-hardening-design.md`

## Global Constraints

- Preserve `qualification/`, `release/`, `src/`, `src-tauri/`, locked application dispatch, and existing qualification evidence.
- Do not push, elevate privileges, change Windows security policy, bypass Codex sandboxing, access unrelated files, or allow recursive runner launches.
- Use fresh attempt worktrees and direct structured process execution; no planner-authored shell command execution.
- The complete wall-clock limit covers planning, coding, retries, verification, and recovery.
- No success claim without fresh observed evidence.

## Review Focus

- A verifier exits zero but discovers no tests: task must fail.
- A failed worker leaves edits, processes, or Git state: next task must start clean at the verified checkpoint.
- State or branch is changed before resume: recovery must refuse rather than infer.
- Windows selects blocked PowerShell shims or stop kills only the direct child: invocation and process-tree tests must catch both.
- Provider usage is exhausted mid-run: no futile retry or false completion may occur.

---

### Task 1: Structured meaningful verification and attempt isolation

**Files:**
- Create: `tools/autonomous/src/verification.mjs`
- Create: `tools/autonomous/src/workspace.mjs`
- Modify: `tools/autonomous/src/git.mjs`
- Modify: `tools/autonomous/src/runner.mjs`
- Test: `tools/autonomous/test/verification.test.mjs`
- Test: `tools/autonomous/test/runner.test.mjs`

**Interfaces:**
- Produces: `validateVerificationSpecs(specs)`, `runVerification(specs, options)`, and attempt-worktree lifecycle helpers.
- Consumes: `runProcess(command, args, options)` and current Git checkpoint helpers.

- [ ] Write failing tests for missing/empty/skipped suites, unsafe legacy strings, protected authority edits, failure contamination, and successful isolated checkpoints.
- [ ] Run the focused tests and confirm each fails for the intended missing behavior.
- [ ] Implement typed verification adapters, fresh attempt worktrees, protected-path checks, discard-on-failure, and runner-authored checkpoint integration.
- [ ] Run focused tests and the complete runner suite; require at least one observed passed test and zero skipped tests.

### Task 2: Runtime, process-tree, and execution budgets

**Files:**
- Modify: `tools/autonomous/src/process.mjs`
- Modify: `tools/autonomous/src/runner.mjs`
- Modify: `tools/autonomous/src/cli.mjs`
- Test: `tools/autonomous/test/process.test.mjs`
- Test: `tools/autonomous/test/runner.test.mjs`

**Interfaces:**
- Produces: deadline-aware `runProcess`, real descendant termination, and persisted call/token budget accounting.
- Consumes: progress/state persistence and worker usage results.

- [ ] Write failing tests for planning deadline, coding deadline, verification deadline, real child/grandchild stop, worker-call exhaustion, token exhaustion, and provider-limit handling.
- [ ] Run focused tests and confirm expected failures.
- [ ] Implement a persisted total deadline, process-tree termination, bounded output, call/token budgets, and provider-limit terminal state.
- [ ] Run focused tests and the complete runner suite.

### Task 3: Exact recovery, live progress, and reliable Codex invocation

**Files:**
- Modify: `tools/autonomous/src/worker.mjs`
- Modify: `tools/autonomous/src/runner.mjs`
- Modify: `tools/autonomous/src/cli.mjs`
- Modify: `tools/autonomous/src/git.mjs`
- Test: `tools/autonomous/test/worker.test.mjs`
- Test: `tools/autonomous/test/runner.test.mjs`

**Interfaces:**
- Produces: exact checkpoint validation, `progressSnapshot()`, progress callbacks, Windows-native Codex resolution, structured planner output, usage parsing, and provider-limit classification.
- Consumes: persisted run identity, budget, deadline, and checkpoint metadata.

- [ ] Write failing tests for forged task commits, wrong branch/run/base/tree, progress fields, `.cmd` shim avoidance, ignored optional connectors, and recursion marker rejection.
- [ ] Run focused tests and confirm expected failures.
- [ ] Implement strict recovery binding, progress rendering, direct Node invocation of the Codex JS entry point on Windows, minimal Codex configuration, and recursive-launch refusal.
- [ ] Run focused tests and the complete runner suite.

### Task 4: Regression documentation and authenticated end-to-end demonstration

**Files:**
- Modify: `tools/autonomous/README.md`
- Create: `tools/autonomous/test/e2e-authenticated.mjs`
- Create: `tools/autonomous/ENGINEERING-REPORT.md`
- Modify: `tools/autonomous/package.json`

**Interfaces:**
- Produces: repeatable no-remote synthetic repository demo and an evidence-backed engineering report.
- Consumes: public CLI and authenticated local Codex installation.

- [ ] Add a synthetic-repository harness that seeds a meaningful failing test, invokes the real authenticated Codex CLI, requires planning/implementation/repair/continuation, and inspects local checkpoint trailers.
- [ ] Run the complete mock/regression suite with zero failures and zero skips.
- [ ] Run the authenticated demo in a disposable no-remote repository and retain sanitized logs/results only.
- [ ] Diagnose and repair any observed failure using a new failing regression test, then rerun the complete suite and demo.
- [ ] Record actual commands, counts, checkpoints, behavior observed, and any remaining blockers in the engineering report.

## Self-review

All fourteen requested outcomes map to one or more tasks above. Shared interfaces are explicit: Task 1 supplies isolated verification, Task 2 supplies process/deadline/budget enforcement, Task 3 binds those to worker and recovery behavior, and Task 4 exercises the public system. The highest-risk uncovered inputs are listed in Review Focus and each has a named regression in its owning task.
