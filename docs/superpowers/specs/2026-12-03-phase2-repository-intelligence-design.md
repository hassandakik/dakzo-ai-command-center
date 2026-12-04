# Phase 2 Repository Intelligence Design

## Intent

Extend the accepted autonomous development workflow so an owner can authorize a realistic repository, understand what DAKZO detected, select an installed local Ollama model, and perform a coordinated multi-file repair without exposing the whole repository to the model or weakening the existing verification boundary.

## Goals

- Build a bounded, ignore-aware source inventory with languages, symbols, imports, and resolved source relationships.
- Rank objective-relevant files and expand context through dependency edges within a model-aware budget.
- Discover installed Ollama models without downloading anything and reject unavailable selections explicitly.
- Reuse the existing disposable workspace, rootless Podman verifier, immutable-test checks, Git checkpoints, rollback, and emergency stop.
- Show repository intelligence, selected context, plan dependencies, progress, and changed files in the existing development panel.
- Prove the milestone with a realistic Node fixture whose repair spans at least three source files.

## Non-goals and anti-goals

- No redesign of the locked preview, supervisor, containment backend, checkpoint format, or rollback contract.
- No package installation, model pull, remote push, arbitrary test command, or unsupported-runner success claim.
- No repository-wide prompt and no staging of dependencies, generated output, binaries, secret files, or symlinks.

## Constraints

The source project remains read-only. All edits remain in a bounded disposable copy. Node's built-in test runner remains the only accepted verifier. Test files are immutable and both the baseline and candidate execute through the existing rootless Podman/WSL 2 backend. Existing untracked implementation-support directories are not incorporated into this milestone.

## Approaches

1. **Additive Rust index and context selector (chosen).** Scan once into a structured graph, reuse that policy for staging, and expose bounded summaries to the UI. This preserves the trusted workflow and gives deterministic context selection.
2. Shell out to Git/ripgrep/tree-sitter. This offers richer parsing but adds tool availability and process-boundary risk, conflicts with the no-install constraint, and complicates Windows/WSL containment.
3. Let Ollama choose files from a complete repository dump. This is simple but violates context minimization and does not scale.

## Design

`development/intelligence.rs` owns safe walking, root `.gitignore` matching, secret/generated/binary exclusion, language classification, lightweight symbol/import extraction, relationship resolution, repository summaries, objective ranking, dependency expansion, and prompt assembly. Hard file/count/byte/depth limits fail closed. The UI receives a capped display inventory while selection operates on the full bounded index.

The planning prompt contains the repository outline plus an objective-ranked context set. After parsing the plan, its named files become expansion seeds and the implementation/repair prompt is rebuilt with their related definitions and imports. Model capacity is conservatively derived from the installed model name and prompt size remains independently bounded by the broker.

Ollama `/api/tags` is read through the existing loopback-only HTTP client. The UI uses the returned list as a selector. Start/recovery rechecks availability so stale selections fail with `MODEL_UNAVAILABLE`; no pull route exists.

The plan schema gains stable task IDs and dependency IDs while retaining backward-compatible defaults for existing Phase 1 responses. The implementation remains a single coordinated bounded edit response, preserving the five-file ceiling and immutable tests.

## Acceptance

A committed Node fixture contains service, pricing, and formatting modules plus an immutable acceptance test. The baseline fails; a three-source-file candidate passes. Tests assert ignore/secret/binary exclusion, graph extraction, bounded context selection, model response parsing and availability, dependency-aware plans, unchanged source/tests, checkpoints/rollback, and cleanup evidence through the existing backend integration seam.
