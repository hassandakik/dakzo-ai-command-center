# DAKZO v0.1 — separate controller candidate

Based on the Windows-launched foundation commit ac7aaa72815d4be94eb341164d93f4a6ccd979d6. This revision moves SQLite access into a child invocation of the same executable, with inherited length-prefixed JSON pipes and a 15-second response deadline. Only fixed synthetic list and submit requests are supported. The UI never passes a file path, command or arbitrary operation. The app-local database location is retained. Dispatch remains permanently blocked.

This is a development candidate, not an authenticated transport or a security boundary. Both processes run under the same user; no worker isolation, Job Object, single-instance lock, robust orphan handling, external provider or repository adapter is implemented. The child path argument is not a security boundary. The UI owns the child handle and attempts to kill/reap it on normal shutdown or communication failure. A hard UI crash and multi-instance races are unverified. Reopen persistence is not crash recovery. The existing migration is unchanged.

The original source manifest is retained as tests/BASELINE_MANIFEST.sha256 for historical comparison only; it describes the original package, not this commit. Git commit identity identifies this revision. Both lockfiles are unchanged.

## Windows acceptance (not yet run for this revision)
From the repository root with the existing tools, after dependency/security gate review:
- npm ci --ignore-scripts --no-audit --no-fund
- npm run build
- cargo test --locked --manifest-path src-tauri/Cargo.toml
- npm run tauri -- dev

Verify the three original IDs survive reopening, create a new blocked request, close and relaunch and compare IDs. In Task Manager confirm the additional controller process and check that it exits on normal UI close. Verify controller failure cannot create a false result. No real files, credentials, AI calls, GitHub operations from the application, or dispatch allowed.

Existing SQL/reference results in tests are historical. New frame tests are written but not executed by the authoring environment. Actual Windows build, authenticated IPC and supervisor/containment gates remain outstanding. The full engineering acceptance catalogue and owner-approved restrictions remain authoritative.


## Supervisor increment
Adds cooperative exclusive SQLite lock on a separate lock file, persistent emergency stop, lease invalidation, stop-event append, and dashboard readback of controller PID, stop generation, active leases and unresolved operations. The stop event uses a preview-specific hash representation, not a certified audit-chain implementation. No resume API or task worker is exposed. A stop request does not imply any external effect was cancelled; unresolved operations remain unresolved. Same-user lock is not an OS security boundary. The UI stop control is serialized with other preview calls and is not yet an out-of-band emergency control for running workers.
New Rust tests cover lock exclusion and release, stop generation, event links and reinitialization. They are not run in the authoring environment. Windows acceptance: compile and test; compare controller PID; attempt second instance; click stop twice; reopen and check stop generation and original tasks; verify no worker is started. No AppContainer worker, authenticated transport, Job Object or actual execution yet. Both lockfiles and migration remain unchanged.


## Synthetic integration candidate
The verified native probe is now exercised by a Rust integration test through the actual foundation schema. The normal UI, stop latch, original tasks and dependency locks are unchanged. A separate integration-lab database under the application-local directory receives a real task, attempt, boot-bound lease, PREPARED then SENT intent, and confirmed evidence only after the native process exits, exact native output matches, fixture contents are independently checked, profile cleanup is observed and fixture deletion succeeds. The test opens only its own lab latch and re-latches on completion. A previous unresolved run is moved to recovery/UNKNOWN and blocks further launches; it is not automatically replayed. The dashboard reads a separate test history and verifies persisted evidence hashes before showing a completed count.

Run with DAKZO closed, in normal PowerShell, from the repository root:
```powershell
& .\tests\native-worker\Run-Integration.ps1
```
The script compiles the previously verified native probe using existing MSVC, runs regular Rust tests, and invokes the single ignored Windows integration test. Expected 13 ordinary tests passed (one ignored), then one explicit native test passed and INTEGRATION_TEST_PASSED_PENDING_REVIEW. The report path is printed as integration_evidence. Launch npm run tauri -- dev afterward and check Synthetic integration history for COMPLETED, count 3 and verified readback; original requests must remain blocked. If any test fails, preserve output and do not change Windows security settings.

This is an explicit test-only runner, not dispatch from the dashboard. It is excluded from normal builds with cfg(test); no IPC request can launch it. It uses the same owner-trusted source and compiled fixture as the successful native lab; it is not authenticated IPC, signed code, or a sandbox for arbitrary code. Native output/fixture validation is not cryptographic attestation. The separate test lock is cooperative. The UI stop button does not control this explicit test, which must run with DAKZO closed. The native launcher has a bounded wait and kill attempt; abrupt parent loss and full orphan reconciliation, actual network restrictions, out-of-band integrated emergency stop, resource controls and Windows runtime verification remain outstanding. No release gate is closed by this commit. No full application dispatch, real data, external effects or providers are enabled.
