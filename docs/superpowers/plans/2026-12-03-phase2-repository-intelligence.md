# Phase 2 Repository Intelligence Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans for implementation.

**Goal:** Add scalable repository intelligence, model-aware targeted context, installed Ollama model selection, and verified multi-file development to the accepted desktop workflow.

**Architecture:** Add one deterministic Rust repository index/graph module and pass its bounded summaries through the existing controller. Reuse all Phase 1 mutation, Podman verification, checkpoint, rollback, and stop paths.

**Tech Stack:** Rust, serde/serde_json, Tauri 2, React/TypeScript, Node built-in test runner.

## Constraints

Preserve locked preview controls, source protection, immutable tests, the rootless Podman verifier, and local Git checkpoints. Do not install dependencies, pull models, push, or accept unsupported test runners.

## Review Focus

- Nested ignore rules and secret-like content must never enter staging or prompts.
- Large repositories must fail at explicit safe bounds, not exhaust memory or silently truncate protection checks.
- Relative imports with extensions, index files, and reverse dependants must expand correctly.
- A model removed after UI discovery must be rejected at start with a clear error.
- Planned test-file edits or more than five coordinated changes must remain rejected.

---

### Task 1: Repository index and context graph

**Files:**
- Create: `src-tauri/src/development/intelligence.rs`
- Modify: `src-tauri/src/development/mod.rs`
- Modify: `src-tauri/src/development/workspace.rs`

**Interfaces:**
- Produces `scan(Path) -> RepositoryIndex`, `select_context(...) -> ContextSelection`, and `render_context(...) -> String`.
- Provides safe included paths to the existing disposable copier.

- [ ] Write tests for ignore/secret/binary exclusion, language/symbol/import extraction, relationship resolution, large bounded inventories, objective ranking, dependency expansion, and budget enforcement.
- [ ] Run the focused tests and confirm they fail because the module API is absent.
- [ ] Implement the scanner, graph, summaries, selector, and prompt renderer.
- [ ] Update workspace inspection/copy limits and policy integration without changing verification semantics.
- [ ] Run focused tests and confirm they pass.

### Task 2: Installed model discovery and dependency-aware plans

**Files:**
- Modify: `src-tauri/src/development/provider.rs`
- Modify: `src-tauri/src/model_http.rs`
- Modify: `src-tauri/src/development/mod.rs`
- Modify: `src-tauri/src/main.rs`

**Interfaces:**
- Produces `discover_models()` and an additive `development_models` command.
- Extends plan tasks with IDs/dependencies and validates dependency references.

- [ ] Write failing parser/validation tests for installed model lists, unavailable models, and invalid plan dependency graphs.
- [ ] Implement bounded `/api/tags` parsing, availability recheck, model-aware prompt limits, and plan validation.
- [ ] Integrate initial and targeted context selection into planning, implementation, and repair prompts.
- [ ] Run focused provider/workflow tests.

### Task 3: Desktop repository intelligence experience

**Files:**
- Modify: `src/main.tsx`
- Modify: `src/development.ts`
- Modify: `src/style.css`
- Modify: `tests/frontend/command-center.test.ts`

**Interfaces:**
- Renders the repository summary and selected context returned by the Rust workflow.
- Uses installed models as the only selectable options and presents discovery/start errors.

- [ ] Write failing frontend tests for model-selection state and development error mapping.
- [ ] Add installed-model loading/selection and repository/context/relationship panels.
- [ ] Preserve emergency-stop markup and behavior unchanged.
- [ ] Run the frontend tests and TypeScript build check.

### Task 4: Multi-file acceptance fixture and verification

**Files:**
- Create: `tests/fixtures/phase2-node/package.json`
- Create: `tests/fixtures/phase2-node/src/catalog.js`
- Create: `tests/fixtures/phase2-node/src/pricing.js`
- Create: `tests/fixtures/phase2-node/src/summary.js`
- Create: `tests/fixtures/phase2-node/test/order.test.js`
- Modify: `src-tauri/src/development/mod.rs`

**Interfaces:**
- Fixture requires coordinated changes to all three source modules.
- Acceptance asserts red baseline, green candidate, immutable originals/tests, checkpoint evidence, rollback, and backend cleanup evidence.

- [ ] Add the failing fixture and acceptance tests.
- [ ] Run focused acceptance tests to observe the red baseline and green disposable candidate.
- [ ] Run all focused Rust/frontend tests while iterating.
- [ ] Run the full regression suite exactly once.
- [ ] Build the desktop application and record the actual result.
