# AI Coding MVP Design

## Intent

Deliver a real owner-operated coding workflow inside DAKZO AI Command Center. The owner selects a local project, states an objective, explicitly authorizes a disposable copy, and watches a bounded local-AI workflow plan, edit, test, diagnose, repair, and report its result. The selected source project is never modified.

## Goals

- Select and inspect a local project workspace.
- Bind an expiring authorization token to the canonical project path and an automatically detected test command.
- Use the existing loopback-only Ollama transport directly; never invoke Codex or the standalone nested runner.
- Copy a bounded allowlist of source files into a per-run disposable workspace under DAKZO application data.
- Generate a typed plan, typed whole-file edits, and at most one typed repair through local AI calls.
- Run baseline and candidate tests with a scrubbed environment, output limits, deadlines, and cancellation.
- Expose live phases, progress, bounded logs, stop/cancel, fresh-copy recovery, changed files, and a final report.
- Preserve the locked preview, controller, emergency stop, and historical safety panels.

## Non-goals and anti-goals

- No edits to the owner-selected source project, installed application data, remotes, branches, commits, or pull requests.
- No arbitrary shell strings from the owner or model.
- No nested Codex process and no reuse of `tools/autonomous` as the execution engine.
- No claim of VM/container isolation. The MVP provides a disposable filesystem copy, scrubbed environment, bounded child execution, and explicit UI disclosure.
- No background recovery that silently replays work. Recovery always creates a new run and a fresh disposable copy.

## Constraints

- Keep all new development authority in a separate Tauri state object and separate commands.
- Existing supervisor stop remains fail-closed and also cancels the development worker.
- Source copy: regular allowlisted text files only; skip symlinks, secrets, build outputs, dependencies, VCS metadata, and oversized projects.
- Provider: `127.0.0.1:11434` only, non-streaming Ollama generate API, bounded request/response and deadline.
- Tests: selected from fixed argv templates based on project manifests; never accept a command from the UI or model.
- Limits: one active run, 200 source files, 2 MiB copied bytes, 5 changed files, 3 AI calls, 2 candidate test attempts, 5 minutes per run, bounded log capture.

## Approaches considered

1. Extend the nested Codex runner. Rejected because it is the previously failing architecture and adds recursive agent/process complexity.
2. Add a separate Node sidecar. Viable, but introduces packaging and process-discovery dependencies for the desktop application.
3. Add an in-process Rust orchestrator using the existing bounded Ollama client. Chosen because it reuses a qualified local transport, ships inside the Tauri binary, and keeps path, process, and cancellation policy in one authority boundary.

## Design

`development` is a new backend module with three internal boundaries: workspace authorization/copy and fixed test selection; provider request/typed response validation; and orchestration/state publication. Tauri commands prepare an authorization, create a bundled demo project, start or recover a run, read status, and cancel. A worker thread performs the bounded lifecycle and updates a serializable snapshot after every phase.

The React UI adds a separate "AI Development" panel above historical labs. It requires an absolute path, objective, model, and exact authorization checkbox. It polls the development snapshot with the existing dashboard poll, renders a progress bar/log stream/plan/report, and exposes Cancel or Recover only in appropriate states. The global Emergency stop invokes both the existing supervisor stop and development cancellation.

## Success criteria

- A deterministic backend integration test proves baseline failure, typed planning/editing, passing candidate tests, source immutability, and final report.
- Cancellation and traversal/secret/symlink/limit cases fail closed.
- Frontend tests cover authorization gating, progress, terminal/recovery controls, and log bounding.
- Focused Rust tests, frontend tests, TypeScript/Vite build, and Tauri Rust build pass.
