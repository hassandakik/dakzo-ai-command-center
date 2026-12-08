# Phase 4 Final Application Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish DAKZO as a Windows desktop autonomous coding application with multi-language repository intelligence, authorized contained verification, durable reliability, owner approval/export, release packaging, and one consolidated acceptance entry point.

**Architecture:** Extend the existing Rust development controller, durable scheduler, checkpoint store, rootless Podman backend, and React command center in place. Repository profiles describe supported JavaScript/TypeScript, Vite/React, Rust/Cargo, and Tauri layouts; execution remains fixed-profile, offline, resource-bounded, and fail-closed when a verified local image or dependency set is absent. Preserve full-file replacements for compatibility while adding bounded exact-match edits and controlled file creation.

**Tech Stack:** Rust 2021, Tauri 2, React 19, TypeScript 5.8, Vite 6, rootless Podman in WSL 2, local Ollama, PowerShell owner acceptance.

**Spec:** User-provided Phase 4 request dated 2026-12-05, starting at commit `fc8ce70`.

## Global Constraints

- Do not rebuild completed phases, weaken security boundaries, change acceptance expectations, install software, download images/models, commit, or push.
- Never execute AI-generated code on the Windows host; verification uses exact allowlisted commands in verified local images with network disabled.
- Preserve the original repository and running application; self-development operates on a disposable copy.
- Completion requires deterministic compilation/test evidence; AI review never replaces or overrides objective verification.

## Review Focus

- Mixed Tauri repositories must resolve Rust modules, JavaScript/TypeScript imports, manifests, and cross-project context without exposing ignored dependencies or secrets.
- Exact-match edits must reject ambiguous/missing anchors, protected tests, unsafe paths, symlinks, oversized output, and unauthorized creation.
- Missing images or dependency caches must produce precise actionable prerequisites and must never trigger pulls or network access.
- Recovery must bind durable state to the exact checkpoint baseline and must never publish completion after cancellation.
- Review findings and verification evidence must survive failures; incomplete review context must never be reported as complete.

---

### Task 1: Language-aware repository profiles and targeted edits

**Files:**
- Modify: `src-tauri/src/development/intelligence.rs`
- Modify: `src-tauri/src/development/workspace.rs`
- Modify: `src-tauri/src/development/provider.rs`
- Modify: `src-tauri/src/development/sequential.rs`
- Test: colocated Rust unit tests

**Interfaces:**
- Produces: repository profile metadata, Rust module/Cargo/Tauri dependency edges, exact-match replacement operations, and controlled new-file operations.

- [ ] Write failing tests for profile detection, Rust module resolution, TypeScript aliases/JS extensions, exact-match ambiguity, and controlled creation.
- [ ] Run focused Rust tests and observe the expected failures.
- [ ] Implement the minimal profile and edit-operation code while preserving legacy complete replacements.
- [ ] Re-run focused and full Rust tests.

### Task 2: Authorized build and test profiles

**Files:**
- Create: `src-tauri/src/development/profile.rs`
- Modify: `src-tauri/src/development/mod.rs`
- Modify: `src-tauri/src/development/isolation.rs`
- Modify: `src-tauri/src/development/workspace.rs`
- Test: colocated Rust unit tests

**Interfaces:**
- Consumes: repository profile metadata from Task 1.
- Produces: fixed `VerificationProfile` values and contained execution evidence for Node, TypeScript/Vite, Cargo, and Tauri.

- [ ] Write failing tests for deterministic profile selection, fixed commands, immutable acceptance files, no-network Podman arguments, and precise missing-prerequisite errors.
- [ ] Run focused Rust tests and observe the expected failures.
- [ ] Implement offline-only verified-image selection and generic fixed-command execution without host execution or shell interpretation.
- [ ] Re-run focused and full Rust tests.

### Task 3: Durable reliability corrections

**Files:**
- Modify: `src-tauri/src/development/autonomous.rs`
- Modify: `src-tauri/src/development/checkpoint.rs`
- Modify: `src-tauri/src/development/mod.rs`
- Test: `src-tauri/src/development/autonomous_tests.rs`
- Test: colocated controller tests

**Interfaces:**
- Produces: checkpoint-bound recovery, truthful review-context completeness, retained findings/evidence, bounded defect repair, and cancellation-priority terminalization.

- [ ] Write failing regressions for each reliability requirement.
- [ ] Run focused Rust tests and observe the expected failures.
- [ ] Implement the smallest durable-state and workflow changes that satisfy them.
- [ ] Re-run focused and full Rust tests.

### Task 4: Desktop approval, export, and Windows release

**Files:**
- Modify: `src-tauri/src/development/mod.rs`
- Modify: `src-tauri/src/main.rs`
- Modify: `src/main.tsx`
- Modify: `src/development.ts`
- Modify: `src/development.css`
- Modify: `tests/frontend/command-center.test.ts`
- Modify: `src-tauri/tauri.conf.json`

**Interfaces:**
- Produces: explicit approval state, non-overwriting safe export, actionable errors, complete progress/plan/diff/test views, and active Windows bundling.

- [ ] Write failing frontend/Rust tests for approval gating, export path safety, and UI control states.
- [ ] Run tests and observe the expected failures.
- [ ] Implement approval/export commands and integrate them into the existing command center.
- [ ] Enable Windows bundle configuration and re-run frontend/Rust tests and builds.

### Task 5: Consolidated acceptance and release evidence

**Files:**
- Create: `tests/repository-lab/Run-Phase4Acceptance.ps1`
- Modify: `tests/repository-lab/README.md`

**Interfaces:**
- Produces: one owner-only command that runs regressions/builds and, when explicitly authorized with local prerequisites, a real disposable DAKZO self-development objective.

- [ ] Add a fail-closed PowerShell entry point that inventories prerequisites without installing/downloading anything.
- [ ] Run all locally available regression/build checks and attempt the Windows bundle.
- [ ] Run live self-development only when loopback Ollama, an installed authorized model, rootless Podman, and all exact images are already available.
- [ ] Report artifacts, exact test counts, missing prerequisites, and retained evidence paths.
