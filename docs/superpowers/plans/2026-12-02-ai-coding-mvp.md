# AI Coding MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add an isolated, bounded, local-AI coding workflow to DAKZO Command Center without modifying the locked preview execution paths.

**Architecture:** A new Rust Tauri state object owns authorization and a single worker thread. The worker creates a bounded disposable copy, calls the existing loopback-only Ollama client for typed plan/edit/repair responses, runs only automatically detected argv-based tests, and publishes immutable snapshots consumed by a separate React panel.

**Tech Stack:** Rust 2021, Tauri 2, serde/serde_json, existing bounded TCP Ollama client, React 19, TypeScript, Node test runner.

**Spec:** `docs/superpowers/specs/2026-12-02-ai-coding-mvp-design.md`

## Global Constraints

- Do not invoke Codex or `tools/autonomous`.
- Never write to the selected source project; all edits target a new application-data disposable workspace.
- Keep existing controller, locked preview, safety panels, and stop latch behavior intact.
- Fixed limits: 200 copied files, 2 MiB copied bytes, 5 model-authored changed files, 3 AI calls, 2 candidate test attempts, 5-minute run deadline.
- UI/model input can never supply an executable command.
- No remote push, dependency install, or source-workspace cleanup.

## Review Focus

- Relative path traversal or symlink input must be rejected before a write.
- Secret/build/dependency files must not enter the disposable copy or model context.
- Cancellation during inference or test execution must publish CANCELLED and never COMPLETED.
- Malformed/oversized model JSON must fail closed without partial edits.
- A failed run may recover only into a fresh run ID and fresh disposable workspace.

---

### Task 1: Pure frontend workflow policy

**Files:**
- Create: `src/development.ts`
- Modify: `tests/frontend/command-center.test.ts`

**Interfaces:**
- Produces: `developmentControls(view, authorized, objective)` and `boundedDevelopmentLogs(lines, limit)`.

- [ ] Write failing tests for start gating, active cancellation, terminal recovery, and bounded logs.
- [ ] Run `npm.cmd test` and confirm the new imports/functions fail.
- [ ] Implement the minimal pure policy helpers.
- [ ] Run `npm.cmd test` and confirm all frontend tests pass.

### Task 2: Bounded workspace and typed provider boundary

**Files:**
- Create: `src-tauri/src/development/mod.rs`
- Create: `src-tauri/src/development/workspace.rs`
- Create: `src-tauri/src/development/provider.rs`
- Modify: `src-tauri/src/model_http.rs`
- Modify: `src-tauri/src/main.rs`

**Interfaces:**
- Produces: canonical `Preparation`, fixed `TestSpec`, bounded `copy_project`, safe `apply_changes`, strict `PlanResponse`/`EditResponse`, and Tauri-visible development request/view types.

- [ ] Write Rust tests for manifest detection, bounded copy exclusions, traversal rejection, strict provider JSON, and authorization binding.
- [ ] Run the focused `development::` tests and confirm missing-module/behavior failures.
- [ ] Implement minimal workspace/provider boundaries and register read-only prepare/status commands.
- [ ] Re-run focused tests and confirm they pass.

### Task 3: Executing workflow, cancellation, repair, and report

**Files:**
- Modify: `src-tauri/src/development/mod.rs`
- Modify: `src-tauri/src/development/workspace.rs`
- Modify: `src-tauri/src/development/provider.rs`
- Modify: `src-tauri/src/main.rs`

**Interfaces:**
- Produces: `DevelopmentController::{prepare,start,recover,status,cancel,create_demo}` and a worker lifecycle from COPYING through terminal report.

- [ ] Write a deterministic fake-provider integration test proving baseline failure, plan/edit, passing candidate test, source immutability, progress/logs, and completion report.
- [ ] Write cancellation and failed-test-then-repair tests and run them red.
- [ ] Implement the worker, scrubbed child execution, deadlines, progress/log updates, one repair, report persistence, and fresh-copy recovery.
- [ ] Run focused Rust tests and confirm all development tests pass.

### Task 4: Command Center development surface

**Files:**
- Modify: `src/main.tsx`
- Modify: `src/style.css`

**Interfaces:**
- Consumes: development Tauri commands/view and Task 1 policy helpers.

- [ ] Add frontend policy tests for any newly discovered UI-state rule and run them red.
- [ ] Add workspace/demo selection, objective/model inputs, authorization, start/cancel/recover, progress/logs, plan, changes, and report UI.
- [ ] Wire the global Emergency stop to development cancellation without weakening existing supervisor stop behavior.
- [ ] Run `npm.cmd test` and `npm.cmd run build`.

### Task 5: End-to-end verification and review

**Files:**
- Modify only files required by a test-proven defect.

**Interfaces:**
- Consumes: all previous task outputs.

- [ ] Run focused development Rust tests, all frontend tests, the production web build, and `cargo build --manifest-path src-tauri/Cargo.toml`.
- [ ] Run the full Rust suite and distinguish new failures from the recorded 7 legacy Git-fixture baseline failures.
- [ ] Review the complete diff against every design success criterion and security limit.
- [ ] Exercise the bundled demo through backend integration coverage and record exact verification evidence.
