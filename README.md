# DAKZO v0.1 — foundation source candidate

Status: SOURCE DRAFT / EXECUTION LOCKED / NOT A RELEASE. Based on v3.2 INTERNAL_REVIEW. The owner asked to implement, but did not waive open G00/G01/G02 technical gates. This narrow pre-implementation candidate is for review; no integrated deployment or worker launch authorized. No live provider, real repository, real data, network adapter, credentials, arbitrary execution, or external writes. No existing project modified.

## Implemented in source
- Tauri 2 desktop shell with React and TypeScript; no shell plugin or external service connector.
- Rust in-process preview storage, using the unchanged v3.2 SQLite DDL. A fresh app-local database only; fixed logical synthetic project and plan. The controller checks the migration digest and SQLite integrity and leaves the persistent stop latch set.
- Typed submit/list commands. Submit accepts API version and a canonical UUID idempotency key, not a path or command. Creates a task in CREATED, transitions through PLANNING to BLOCKED, and records the submission in one transaction. No task can be executed through this UI. Same key returns the previous task.
- Dashboard shows actual returned records; failure is displayed rather than replaced with fake success.

## Validation
Run `python tests/test_sql_preview.py` from this directory to reproduce five SQL workflow tests. The tests mirror the preview's SQL and are not execution of Rust or IPC. `tests/BASELINE_RESULTS.txt` contains a fresh run of the 54 v3.2 reference tests. `tests/SQL_RESULTS.txt` contains the five new results. Rust unit tests are present but not run. Rust, Windows SDK and Tauri dependencies are not installed in the authoring environment. No dependency lockfiles or SBOM generated; versions are draft ranges. No Windows build, installer, UI render, process isolation, authenticated controller transport, signed manifest, event hash chain, real fixture count, queue recovery or production authorization verified. Reopen persistence is not crash recovery. The app-local DB is not an encrypted real-data store. A same-user process is not a security boundary. No attempt is made to provide one in this preview. The current in-process controller is a temporary scaffold, not the final separate controller/supervisor architecture.

## Future local build (after scoped gate review)
Use a supported Node LTS and the existing Windows Rust/MSVC toolchain. Review and pin the dependencies, generate lockfiles, inspect licenses and obtain approval for dependency retrieval before executing npm install or cargo build. Then `npm run build`, `cargo test --manifest-path src-tauri/Cargo.toml`, and `npm run tauri -- dev` in a disposable local development folder. These commands are not verified here and are not instructions to run now. Never disable system security to make the build work. The dev server is loopback-only; no runtime service listener is implemented.

## Next acceptance milestone
Resolve scoped C8/C10/C12 review, dependency lock and review, compile on Windows, and verify task persistence through actual UI restart and rejected malformed IPC. Implement separate controller and supervisor, verified fixture creation/handle identity, authenticated IPC, fenced worker result and AppContainer/Job Object containment before enabling dispatch. Preserve stop latch until a specific reviewed release enables the synthetic fixture only. Full v3.2 acceptance catalogue remains authoritative, not replaced by this scaffold.
