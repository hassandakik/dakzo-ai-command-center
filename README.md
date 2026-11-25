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
