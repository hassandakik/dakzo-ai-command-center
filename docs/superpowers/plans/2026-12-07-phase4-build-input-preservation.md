# Phase 4 Build-Input Preservation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Preserve and verify the exact npm and Cargo manifests/lockfiles from the owner source through the controller workspace, Linux stage, and writable container workspace, failing explicitly before npm or Cargo when an input is missing, invalid, or changed.

**Architecture:** Keep lockfiles excluded from model context, but give production workspace copying a separate build-input contract keyed by the selected verification profile. Validate structure and SHA-256 at the Windows source/workspace boundary, verify Linux readback, and pass the same bounded manifest to the container preflight for read-only source and writable-copy checks before fixed commands begin.

**Tech Stack:** Rust 2021, Node.js 24 preflight, PowerShell owner acceptance, rootless Podman/WSL 2.

**Spec:** User-provided Phase 4 dependency-failure repair request dated 2026-12-07.

## Global Constraints

- Keep `npm ci`; do not regenerate lockfiles or download dependencies.
- Do not rebuild images, weaken containment/source protection, execute generated code on Windows, commit, or push.
- Preserve existing failure evidence and immutable acceptance requirements.

## Review Focus

- Analysis filtering must remain separate from build-workspace preservation.
- TypeScript/React require `package.json` plus `package-lock.json`; Cargo requires `Cargo.toml` plus `Cargo.lock`; Tauri requires both pairs at their actual command cwd paths.
- Malformed JSON, empty/structurally invalid Cargo files, missing inputs, and hash changes must fail before npm/Cargo.
- Linux and container copies must be checked against hashes computed from the controller workspace.
- Diagnostics must identify stage, cwd, path, and reason without exposing file contents.

---

### Task 1: Controller workspace build-input contract

**Files:**
- Modify: `src-tauri/src/development/workspace.rs`
- Modify: `src-tauri/src/development/mod.rs`
- Test: colocated Rust unit tests

**Interfaces:**
- Produces: profile-specific validated build-input records and exact copy preservation.

- [x] Add failing tests proving npm/Cargo input bytes survive `copy_project` and missing/invalid inputs are rejected explicitly.
- [x] Run focused tests and observe expected failures.
- [x] Implement minimal build-input validation and copying without adding lockfiles to model context.
- [x] Re-run focused tests.

### Task 2: Linux and container pre-command verification

**Files:**
- Modify: `src-tauri/src/development/isolation.rs`
- Test: colocated Rust unit tests

**Interfaces:**
- Consumes: validated build-input records from Task 1.
- Produces: Linux readback verification and container source/copy preflight diagnostics before fixed commands.

- [x] Add failing tests for manifest generation, hash-change rejection, command cwd binding, and manifest failure classification.
- [x] Run focused tests and observe expected failures.
- [x] Implement Linux SHA-256 readback and container preflight validation before `spawnSync`.
- [x] Re-run focused tests.

### Task 3: Owner source-copy gate and complete deterministic review

**Files:**
- Modify: `tests/repository-lab/Run-Phase4Acceptance.ps1`
- Test: focused Rust and frontend/acceptance syntax checks

**Interfaces:**
- Consumes: required build-input path contract.
- Produces: original-to-owner-copy hash evidence and the final owner acceptance command.

- [x] Add owner-copy hash checks before production controller launch.
- [x] Run focused regression tests, then inspect the fixed verification sequence for related cwd/environment/profile determinism.
- [x] Perform a final diff review and report retained evidence plus the exact owner command; do not commit.
