# DAKZO Phase 11C — bounded reliability and crash recovery v1

Parent: accepted Phase 11B v3, run `1264cb6b32c54e919a95c91128be15a9`.

The kit copies the exact retained 106-file accepted candidate to a fresh D11C staging directory. It replaces only `src-tauri/src/supervisor.rs`. The existing authorization, controller protocol, containment broker and Rust 11B implementation remain unchanged. No database migration or new IPC operation is introduced.

## Implementation

- Verify event payload hashes, predecessor links, known event hash domains, payload presence and bounded record size before startup quarantine. Verify the same chain and reconciliation postconditions inside the transaction before committing. A rejected chain prevents normal startup; the existing emergency-stop function is unchanged. These checks detect corruption but cannot authenticate a fully rewritten or truncated history. The existing `init` latches stop before startup recovery. Unknown event hash domains require review.
- Preserve `UNKNOWN` operations and refuse to turn unresolved work into success or confirmed cancellation. No dispatch is enabled by recovery.
- Add five ordinary tests and two explicitly ignored test entry points. The ordinary regression manifest contains 312 tests: 245 expected to pass, 67 intentionally ignored. The explicit owner test runs eight controlled process-death scenarios with the actual SQLite supervisor and the 11A authorization gate. Only the dedicated fixture child is terminated, via its owned process handle. Each child has a finite fallback lifetime; a failed or timed-out outer runner is not proof of process-tree termination.
- Exercise committed PREPARED and SENT operations, uncommitted state, interrupted recovery transaction, intent without receipt, partial intent, partial receipt, and completed receipt. Verify lock exclusion/release, durable rollback, no replay, restart idempotence, identical idempotency-key submission, database integrity, and exact benign workspace quarantine after confirmed child termination. Retain SQLite databases, logs, journal bytes, and case receipts. The workspace routine is test-only; it never deletes or recursively moves arbitrary user data.

## Owner qualification

Close DAKZO. Use ordinary, non-elevated Windows PowerShell 5.1 and the provided checksum-verified ZIP. Keep the accepted 11B source candidate, final evidence ZIP, previous evidence directories and earlier parent source inventories intact. Run `Run-Phase11CQualification.ps1 -QualifyConfirmed`. This is explicit consent to the fixed disposable tests, not a grant for live controller operations. The runner uses offline locked Cargo builds and its own target directory. No Rust toolchain download, network Git, remote push, merge, deployment, or modification of primary worktrees is requested.

Successful runner status: `PHASE_11C_BOUNDED_RECOVERY_PASSED_PENDING_REVIEW`. Upload the new `DAKZO-Phase11C-evidence-<run>.zip` and terminal output. On failure preserve all files and send the output/evidence; do not replay the same run. Test output is captured until each process exits.

## Limits

The new Rust and PowerShell code has not been executed on Windows by the kit author. Passing the bounded qualification does not prove resilience against OS/power loss, authenticated journals or deletion of the entire database/history, production worker descendant/orphan termination, full live application integration, arbitrary workspace cleanup, or production security. The live application and accepted repositories remain unpromoted. The accepted 11B evidence and source are pinned; 11B's contained Cargo/Git actions are not rerun by this kit. A separate independent evidence review is required before acceptance. No test is allowed to convert a prior failed run into success.
