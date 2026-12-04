# DAKZO autonomous engineering runner

This standalone development tool is not connected to the locked DAKZO application and does not enable application dispatch. It plans with the authenticated Codex CLI, runs every coding attempt in a fresh detached Git worktree under Codex `workspace-write`, performs structured verification, and advances the selected local development branch only with a verified runner-authored checkpoint commit.

## Safety model

- Planner output contains typed verification objects, never shell command strings.
- Test verification directly launches the allowlisted Node adapter with argument arrays and requires at least one observed pass, zero skips, and a complete result summary. Node permissions limit reads to the attempt/reporter and grant no writes, network, child processes, or worker threads; Git diff checking is supplemental only.
- Each retry starts from the last verified commit. Failed worktrees are discarded, so independent tasks cannot inherit failed edits.
- `.git/`, `.autonomous/`, `.codex/`, `.agents/`, `tools/autonomous/`, `qualification/`, `release/`, `src/`, `src-tauri/`, and runner-policy instruction files cannot be integrated from worker output.
- The runner state and verification authority remain outside the worker worktree. Codex runs ephemerally with an explicit noninteractive `never` approval policy and `workspace-write`; optional user configuration/connectors are ignored and sandbox bypass flags are never used.
- Checkpoint commits bind the run ID, task ID, parent commit, verification digest, and tree. Resume refuses repository or branch rebinding and unverified branch movement.
- One persisted deadline covers planning, coding, retries, and verification. Worker calls, observed provider tokens, output, tasks, and retries are bounded.
- Emergency stop is persistent. On Windows, active child processes and descendants are terminated through structured `taskkill.exe /PID ... /T /F` execution.
- `DAKZO_AUTONOMOUS_ACTIVE` prevents workers from recursively launching another runner.

## Usage

Start from a clean non-protected development branch:

```powershell
node tools/autonomous/bin/dakzo-autonomous.mjs start `
  --objective "Implement the requested engineering change and meaningful tests" `
  --max-tasks 12 --max-retries 2 --max-worker-calls 40 `
  --max-total-tokens 500000 --run-timeout-ms 14400000
```

Use `resume` only for the exact saved repository and branch. Use `status` for the durable snapshot. `stop` latches emergency stop from another terminal; `clear-stop` is the only way to clear it. Live stderr lines show task, elapsed seconds, attempts, and worker phase.

The Windows launcher resolves the npm `codex.cmd` shim to its JavaScript entry and invokes it directly with Node, avoiding PowerShell execution-policy failures without changing Windows security. The approval policy is passed as a global Codex option before the `exec` subcommand, as required by Codex CLI 0.154.0.

## Verification

```powershell
npm.cmd test --prefix tools/autonomous
```

The authenticated disposable demonstration is separate because it consumes provider capacity and requires endpoint access:

```powershell
npm.cmd run test:e2e --prefix tools/autonomous
```

It creates a no-remote temporary Git repository, proves a seeded test fails, requests a repair followed by a separate feature/test task, and accepts success only after exact checkpoint and final-test inspection. Its sanitized result is written to `tools/autonomous/evidence/authenticated-demo-result.json`; the temporary repository is removed unless `DAKZO_KEEP_E2E=1` is set.
