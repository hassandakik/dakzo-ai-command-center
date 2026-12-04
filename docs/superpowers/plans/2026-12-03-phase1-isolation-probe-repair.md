# Phase 1 Isolation Probe Repair Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Repair the Windows AppContainer isolation probe so expected access denial is verified non-destructively and every other failure remains fail-closed with retained diagnostics.

**Architecture:** Replace source-file mutation/restore with open-only permission checks against controller-created synthetic fixtures. Parse structured probe evidence independently from native containment verification, and persist path-free native/probe status records that distinguish initialization failure, missing fixtures, expected denial, and genuine access.

**Tech Stack:** Rust 2021, Node.js ESM probe, Win32/C++17 AppContainer runner, Cargo tests.

**Spec:** User request dated 2026-12-03 (conversation; no repository spec file).

## Global Constraints

- Never modify or restore actual source files to test write access.
- Use synthetic fixtures only and keep the original project immutable.
- Do not weaken AppContainer, token, capability, job, image, cleanup, or evidence checks.
- Do not change Windows policy, elevate, push, or add another development phase.
- Preserve sanitized diagnostics and child exit details under the existing execution-evidence directory.

## Review Focus

- `EACCES`/`EPERM` from an external probe target is expected denial, not evidence that the original project is writable.
- `ENOENT` must be classified as a missing probe fixture, not access denial.
- A native failure before resume must be identifiable as process initialization failure in retained diagnostics.
- Successful permission denial must not by itself bypass the complete native containment verification gate.
- A probe that opens either protected target for writing must remain a genuine isolation failure.

---

### Task 1: Non-destructive structured isolation probe

**Files:**
- Modify: `src-tauri/src/development/isolation.rs`
- Modify: `src-tauri/native/appcontainer_runner.cpp`
- Test: `src-tauri/src/development/isolation.rs`
- Test: `src-tauri/src/development/mod.rs`

**Interfaces:**
- Consumes: existing `dakzo_run_appcontainer` execution boundary and `run_node_test` verifier contract.
- Produces: structured probe parsing/classification, synthetic fixture lifecycle, and sanitized native/probe diagnostic artifacts.

- [x] **Step 1: Write failing regression tests**

Add tests that independently classify denied, missing, malformed/process-failed, and writable probe evidence, and execute the staged probe against synthetic writable fixtures while proving their content and modification timestamps are unchanged.

- [x] **Step 2: Run focused tests to verify RED**

Run: `cargo test --manifest-path src-tauri/Cargo.toml development::isolation::tests -- --nocapture`

Expected: FAIL because structured probe classification and non-destructive probe behavior do not exist.

- [x] **Step 3: Implement the minimal repair**

Use open-only `r+` checks, sanitized error-code JSON, unique controller-created synthetic fixtures, strict evidence parsing, and explicit cleanup. Persist native call fields and the probe verdict without paths; retain `ISOLATION_NOT_VERIFIED` as the fail-closed containment result while preserving the more precise cause in evidence.

- [x] **Step 4: Improve native diagnostic stage reporting**

Extend the Rust/C++ result ABI together so pre-resume initialization/verification stages and Win32/HRESULT values survive in the sanitized native evidence record.

- [x] **Step 5: Verify focused regressions and build**

Run the focused isolation tests, the focused development suite, and `cargo build --manifest-path src-tauri/Cargo.toml`.

- [x] **Step 6: Review the final diff**

Confirm no actual project path is used as a permission target, no probe writes protected targets, containment flags remain required, and only synthetic fixtures plus diagnostic artifacts are added.
