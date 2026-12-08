# DAKZO Autonomous Engine engineering report

Date: 2026-12-02
Branch: `development/autonomous-engine`

## Delivered

- Verification is typed and allowlisted; planner-authored shell strings are rejected. The Node adapter requires observed tests, at least one pass, zero skips, and a complete summary. Its permission profile grants no filesystem writes, network, child processes, or worker threads, and limits reads to the attempt/reporter. Missing verification and empty suites fail.
- Every attempt runs in a fresh detached Git worktree. Failed attempts are removed, and only a runner-authored commit that passed verification can fast-forward the active development branch.
- The persisted total deadline covers planning, coding, retries, and verification. Configurable bounds cover tasks, retries, worker calls, observed tokens, captured output, per-task time, and total time.
- Windows stop/timeout uses structured `taskkill.exe` process-tree termination. A regression launched a real Node child and heartbeat descendant and observed both PIDs and the heartbeat stop.
- Recovery is bound to repository path/Git directory, branch, run ID, task ID, parent commit, verification digest, commit, and tree. Forged task subjects and branch rebinding are rejected.
- Worker worktrees cannot integrate changes to runner code, state, policy, verification authority, qualification/release content, or locked application paths.
- Live progress reports current task, elapsed time, attempts, phase, and budget. State and the final run report persist the latest snapshot.
- Windows Codex launch resolves the npm `.cmd` shim to the Codex JavaScript entry and invokes Node directly. It sets the global noninteractive approval policy before `exec`, preserves `workspace-write`, ignores optional user configuration/connectors, runs ephemerally, and sets a recursion guard.
- Provider rate/quota responses stop retries and become `provider-limited`; other planning transport failures become durable `planning-failed` reports.

## Observed verification

- Initial inherited suite: 9 passed, 0 failed, 0 skipped.
- Final command: `npm.cmd test --prefix tools/autonomous`.
- Final result before the final security review: 30 passed, 0 failed, 0 cancelled, 0 skipped, duration 49.286 seconds. The final result is recorded below after the added rename and verifier-permission regressions.
- Regression coverage includes false success, structured verification, isolated contamination, authority protection, real process descendants, all deadline phases, call/token budgets, provider limits, exact recovery, progress, Windows invocation, and recursion refusal.
- `git diff --check` completed without whitespace errors.
- No files under `qualification/`, `release/`, `src/`, or `src-tauri/` were modified.

## Authenticated Codex demonstration

The preserved real authenticated `codex-cli 0.154.0` demonstration is at `C:\Users\FIRAS~1.HAS\AppData\Local\Temp\dakzo-authenticated-e2e-8vu4rr`; its sanitized summary remains in `tools/autonomous/evidence/authenticated-demo-result.json`. Planning succeeded and created the intended two ordered tasks. Each of the three repair attempts ran with both the process working directory and Codex `--cd` set to that attempt's detached worktree.

The implementation invocation combined `--sandbox workspace-write` with `--ignore-user-config` but did not set a noninteractive approval policy. Codex CLI 0.154.0 accepts that policy only as a global option before `exec`. Every attempted PowerShell inspection was therefore rejected as blocked by policy, the model reported read-only access, no edit command was attempted, and the unchanged rounding implementation remained in all three worktrees. Codex still ended each model turn with process exit code 0, which the runner treated as successful worker execution before separately failing verification.

The runner now supplies global `--ask-for-approval never` before `exec` while retaining `workspace-write`, and rejects a zero-exit coding turn with no implementation changes before verification. The durable attempt history records the resulting failure together with the worker-output tail, so policy errors are not lost behind a later verification or checkpoint error. No authenticated demonstration was relaunched from this Codex session.

## Remaining blockers

1. The corrected authenticated end-to-end path has not been rerun; this session was intentionally limited to read-only forensic inspection and local regression verification.
2. This managed workspace grants read-only access to the existing `.git` directory. `git add` previously failed with `index.lock: Permission denied`, so the source changes could not be committed here. Disposable test repositories remained writable and created their local checkpoint commits normally.

## Final security-review verification

- Added staged protected-path rename parsing, case-insensitive Windows protection, exact protected instruction-file matching, and a verifier escape test that attempts to overwrite the active repository.
- Final command: `npm.cmd test --prefix tools/autonomous`, followed by syntax checks for the runner, verifier, and worker and `git diff --check`.
- Current suite result: 35 passed, 0 failed, 0 cancelled, 0 skipped, duration 56.318 seconds. This includes regressions for global approval-option ordering, exact attempt-worktree selection, zero-exit/no-edit worker failures, and durable failure evidence.
