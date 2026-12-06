# Phase 3 Execution Budget Management Implementation Plan

> **For agentic workers:** Implement natively in this session. Do not commit or push.

**Goal:** Replace Phase 3's fixed ten-minute workflow timeout with a finite, configurable, phase-separated project budget that preserves verified checkpoints and can safely continue after renewed authorization.

**Constraints:** Keep planning algorithms, prompts, fixture solutions, immutable acceptance tests, containment, and security validation unchanged. Keep every provider and verifier request finite. Retain the existing owner acceptance command.

**Architecture:** Add a deterministic budget ledger beside the durable scheduler. Runtime orchestration charges planning, implementation, and verification separately while enforcing one authorized project cap. Planning and implementation estimates adapt from task count and measured model throughput. Budget exhaustion becomes a durable interruption at the last verified checkpoint, leaving the active-run marker available for explicitly re-authorized recovery. Surface the ledger in the controller view and align the acceptance harness with the same bounded maximum.

## Review Focus

- Slow planning plus fallback escalation must leave implementation allowance.
- A request deadline must never exceed its phase or project remainder.
- Exhaustion during an unverified task must restore the prior verified checkpoint.
- Cancellation must remain higher priority than pause/resume or budget exhaustion.
- Recovery must skip completed checkpointed tasks and receive a fresh bounded authorization.

### Task 1: Deterministic budget policy and ledger

**Files:**
- Modify: `src-tauri/src/development/autonomous.rs`
- Test: `src-tauri/src/development/autonomous_tests.rs`

- [ ] Add failing tests for phase isolation, slow-model/task-count estimates, finite request deadlines, exhaustion, and renewed authorization.
- [ ] Run the focused tests and confirm the expected failures.
- [ ] Implement the minimal bounded policy and accounting types.
- [ ] Re-run focused tests.

### Task 2: Controller, workflow, checkpoint, and resume integration

**Files:**
- Modify: `src-tauri/src/development/mod.rs`
- Test: `src-tauri/src/development/mod.rs`

- [ ] Add failing orchestration tests for budget interruption, checkpoint preservation, cancellation priority, and resume without replay.
- [ ] Thread one shared authorization budget through routing, new execution, and recovery.
- [ ] Restore the last verified checkpoint before returning a durable `INTERRUPTED` budget result.
- [ ] Preserve `active-run.json` for renewed authorization and avoid terminalizing the project.
- [ ] Re-run focused controller tests.

### Task 3: API, UI, and owner acceptance alignment

**Files:**
- Modify: `src/main.tsx`
- Modify: `tests/frontend/command-center.test.ts`
- Modify: `tests/repository-lab/Run-Phase3AutonomousAcceptance.ps1`

- [ ] Add failing frontend assertions for elapsed time, remaining budget, selected model, and completed tasks.
- [ ] Expose an optional bounded project budget with a 60-minute default/maximum.
- [ ] Make the owner harness use the authorized ceiling plus a small finite shutdown margin and retain failed run evidence under a stable repository evidence directory.
- [ ] Re-run frontend tests.

### Task 4: Verification

- [ ] Run focused Rust regression tests.
- [ ] Run frontend tests and TypeScript/Vite compilation.
- [ ] Run locked Rust compilation.
- [ ] Report commands, exact results, and live acceptance blockers; do not run the long owner acceptance unless its local-only prerequisites are available.
