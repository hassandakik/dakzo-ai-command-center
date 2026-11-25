# Native worker containment test (synthetic-only)
This candidate is based on the tested supervisor commit. It adds a standalone Windows C++ probe in the application repository; it is not invoked by the Tauri UI or Rust controller. Normal dispatch remains locked. No dependency or migration changes.

Run in normal Windows PowerShell from the repository root:
```powershell
& .\tests\native-worker\Run-WorkerLab.ps1
```
If the script is blocked, stop and report the error. Do not alter execution policy or disable security software. Existing Visual Studio Build Tools and SDK are required. The script creates a fresh temporary ACL-protected fixture, compiles locally, grants a newly created AppContainer only read/execute access to the probe and read-only fixture, and launches two workers using security-capability and job-list attributes at creation. Before resume it verifies actual token SID, AppContainer flag, zero capabilities, and job membership. The count worker reads three known synthetic files and checks denial of protected reads/writes and workspace writes. Its success code encodes count 3. The hold worker waits; the host observes it still running and closes the sole kill-on-close Job Object handle, then confirms termination. The host verifies fixture hashes and absence of unexpected files, deletes the AppContainer profile through the native launcher, and removes temporary fixtures. No network connections, arbitrary commands, user data, credentials, AI, GitHub writes, or task DB modifications.

Expected native smoke status: NATIVE_SMOKE_PASSED_PENDING_REVIEW. Share the generated F04A-WORKER-SHARE JSON. If compilation fails or a check fails, share the console error. A failure is not permission to relax ACLs. In a hard crash the unique fixture/profile may remain; do not delete unrelated profiles. The report does not establish actual network enforcement, parent-crash recovery, integrated emergency stop, authenticated IPC, general descendant containment, code trust or production security. The fixture is trusted and the exit-code result is not cryptographic authentication. No actual integrated task execution or completion is implemented in this commit. Native build and runtime have not been run in the authoring environment.

## Error 203 correction
The first Windows run compiled but returned `ERROR_ENVVAR_NOT_FOUND` during CreateProcessW. The original custom environment contained only SystemRoot. This revision explicitly adds LOCALAPPDATA, required for AppContainer profile initialization in observed Windows implementations. The environment remains allowlisted; no full environment inheritance, new capabilities, ACL expansion or security-policy changes. The diagnostic prints variable names only, not values. The cause is strongly suspected but not confirmed on the target machine until the rerun succeeds. Native execution remains unverified for this revision.


## Phase 6B — explicit native lifecycle/resource lab

Run with DAKZO and its development server closed, in normal non-admin PowerShell:

```powershell
& .\tests\native-worker\Run-WorkerLab.ps1 -Lifecycle
```

The original lab (without the switch) and the Rust integration test retain their original success-output contract. This new switch invokes only fixed synthetic test modes; there is no new application IPC or task launch endpoint.

The lab uses Windows Job Objects, read-back of configured limits and AppContainer token/job checks before worker resume. It runs these sequential tests, stopping at the first failure:

1. Memory positive control: commit 8 MiB then 80 MiB under a 128 MiB process-commit cap. The same allocation must fail under a 64 MiB process-commit cap; the 8 MiB allocation must still succeed. Allocations are released. This measures commit, not working-set RAM or GPU memory.
2. User-mode CPU-time budget: one second of cumulative process user time (not CPU percentage); a fixed busy loop must be terminated by the job, with measured process user time and job limit-termination accounting, within a bounded 12-second observation window.
3. Wall deadline: a live hold worker must be terminated with the designated job termination code after a 1-second wait, with elapsed time printed. This is a test watchdog, not an independently running production watchdog.
4. Forced launcher death: a separate trusted launcher owns an inner kill-on-close job and reports its verified, resumed AppContainer worker PID through a fresh owner-only fixture file. The observer obtains a process handle, checks token, outer-job membership and liveness, force-terminates only the launcher, then observes worker exit while keeping the outer guard job open. Finally it verifies the guard's active-process count reaches zero. The outer job is a cleanup fallback, not the mechanism credited for the passing inner-job test.

Every resource worker uses a one-process job with no breakaway flags. The crash observer uses a nested guard job (requires compatible Windows job nesting). The limits are explicit provisional synthetic lab choices, not production policy. This does not test every descendant creation mechanism, arbitrary code, creation-time crash windows, application-controller death, UI or system crash, profile cleanup after the observer itself dies, or TCB/IPC authentication. No networking is attempted. No production or real data is accessed. No release gate is closed.

Expected status: NATIVE_LIFECYCLE_PASSED_PENDING_REVIEW. A shareable F06B-LIFECYCLE-SHARE JSON is written to the home directory with source commit/hash, helper hash, before/after fixture hashes, native outputs and cleanup flags. If checks fail, a started fixture is retained for review; preserve the console and report and do not rerun, delete unrelated profiles, or relax security settings. Native compilation and Windows behavior are not verified by the authoring environment.

### Phase 6B Windows compile correction

The first owner integration run of `e3e08a9` failed at C++ lines 249–254 before any native worker launched. The Windows RPC headers define `small` as a macro; the memory-test allocation locals are renamed to avoid this collision. The two owner scripts now retry cleanup of only their own freshly created fixtures up to five times, and retain/report a locked fixture rather than masking the original compilation error. No ACLs, resource budgets, test acceptance criteria, integration output or application dispatch settings are relaxed. The exact reason for the observed directory lock is not established. Earlier failed fixture paths are not automatically removed. Windows compile and runtime verification remain pending.
