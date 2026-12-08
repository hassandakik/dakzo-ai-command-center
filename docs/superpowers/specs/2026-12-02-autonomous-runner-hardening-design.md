# Autonomous Runner Hardening Design

## Intent

Continue the existing DAKZO autonomous runner into a production-minded, locally bounded engineering controller that can plan, implement, repair, verify, continue, and checkpoint real tasks without intermediate human intervention. The locked DAKZO application, qualification evidence, release files, remote repositories, Windows policy, and Codex sandbox remain outside the worker's authority.

## Goals

- Treat missing, empty, skipped, or unobserved tests as verification failures.
- Replace planner-authored shell strings with typed verification specifications and direct executable argument arrays.
- Run every attempt and its verification in a fresh detached Git worktree based on the last verified checkpoint.
- Enforce one persisted wall-clock deadline across planning, coding, retries, verification, and recovery.
- Kill real worker process trees on Windows when stopped or timed out.
- Discard failed attempt worktrees so later independent tasks start from a verified checkpoint only.
- Bind recovery to repository identity, run ID, branch, task ID, parent commit, verified tree, and runner-authored commit metadata.
- Keep runner code, policy, state, Git metadata, and verification authority outside worker integration.
- Report current task, phase, elapsed time, attempts, budget, and worker status live and durably.
- Invoke the authenticated Codex CLI reliably on Windows without PowerShell shims or optional connectors.
- Bound tasks, retries, worker calls, observed provider tokens, output capture, and elapsed time; stop cleanly on provider limits.
- Prove the result with regression tests and an authenticated Codex CLI demonstration in a disposable no-remote repository.

## Non-goals

- No changes to the locked Tauri application or application dispatch.
- No remote push, privilege elevation, Windows policy change, sandbox bypass, or connector installation.
- No general-purpose arbitrary-command executor.
- No recursive autonomous runner launches.

## Constraints and anti-goals

- Existing runner work is evolved in place, not rebuilt.
- `qualification/`, `release/`, `src/`, and `src-tauri/` remain untouched.
- Failed task changes must never enter the active branch.
- A zero exit code alone is never proof of meaningful testing.
- Worker output and repository files are untrusted input to the controller.
- A resumed run may not silently rebind to another branch, run, task, or commit.

## Approaches considered

1. **Validate and revert in the active worktree.** Smallest code change, but worker edits can touch live controller state and failed cleanup depends on destructive restoration. Rejected.
2. **One long-lived run worktree.** Separates the active checkout, but failed attempts still contaminate later tasks and recovery boundaries are ambiguous. Rejected.
3. **Fresh attempt worktree plus verified fast-forward checkpoints.** Each attempt starts from the current verified commit, failed worktrees are discarded, and only a runner-authored verified commit advances the branch. Chosen because it gives the strongest isolation and recovery story using existing Git and Codex sandbox primitives.

## Design

The controller owns state in the active repository's ignored `.autonomous/` directory. Each task attempt is created under `.autonomous/worktrees/` as a detached Git worktree at the current verified checkpoint. Codex receives that attempt directory as its only writable root, runs with `workspace-write`, an ephemeral session, ignored optional user config, and a recursion marker. The controller rejects a changed attempt `HEAD`, protected paths, policy changes, or unexpected Git configuration.

Planning emits JSON with typed verification objects, never shell strings. The verified adapter set is deliberately narrow: Node tests plus optional Git diff checking. Node runs with the permission model, read access limited to the attempt worktree and controller-owned reporter, no filesystem writes, no network permission, no child-process permission, and no worker-thread permission. It requires at least one passed test, zero skipped tests, and a complete event summary. Git diff checking can supplement but cannot replace meaningful tests. All verification runs inside the attempt worktree with a minimal environment and the remaining run deadline.

After verification, the controller creates a commit with exact DAKZO run/task/base/verification trailers, records its tree, then fast-forwards the active run branch. Recovery requires the persisted repository identity and branch, validates the complete verified checkpoint chain, and only recognizes an interrupted task checkpoint whose metadata, parent, task, run, and tree all match.

The process layer owns termination. On Windows it uses the structured system `taskkill` executable with `/PID`, `/T`, and `/F` to terminate a child and descendants; tests use real child and grandchild processes. A single persisted deadline aborts planning and active work. Calls and observed tokens are accounted before another provider call is allowed. Provider quota/rate-limit responses become a durable provider-limited terminal result rather than repeated retries.

Live progress is emitted on phase transitions and a bounded interval, persisted in state, and rendered by the CLI. The report records actual task outcomes, checkpoint commits, verification evidence, budgets, and blockers.

## Acceptance evidence

- Regression tests cover every corrected failure mode, including negative verification cases, real process descendants, contamination, forged recovery, protected authority, progress, Windows command resolution, budgets, provider limits, and recursion prevention.
- The full runner suite passes with zero skipped tests.
- An authenticated `codex.cmd` demonstration in a disposable no-remote Git repository shows model planning, implementation, meaningful tests, repair of a seeded defect, continuation, and local checkpoint commits.
