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


## Controlled dispatch prerequisites — candidate 6A

Based on the owner-verified synthetic integration commit `f64c79cc83ed80bbc1cfdbd111a17977477e1404`. The main database remains dispatch-locked; no execution or resume command has been added. Historical integration evidence and its format are unchanged. No dependency or SQL migration changes.

- Inherited controller pipes now negotiate protocol v2 with a fresh UUIDv4 session and ordered request/reply sequence. Wrong versions, sessions, replay, missing/out-of-order sequence numbers and truncated frames are rejected before command handling. This is session binding, **not** authentication against a same-user attacker or human-presence proof (CAR-011, CAR-012 remain open). The controller checks the fixed Windows app-local database location and rejects final directory/database/lock reparse points; this is not comprehensive filesystem or TOCTOU protection.
- Before reporting Ready, normal controller startup reconciles interrupted database work under the exclusive lock: unfinished attempts and PREPARED/SENT operations become UNKNOWN, leases are invalidated, interrupted tasks become RECOVERING, and a durable recovery event records counts. Reopen does not replay or silently complete tasks. Existing blocked requests remain blocked.
- Emergency stop uses the same database quarantine transaction and explicitly records that process termination is not confirmed. No active application worker exists yet. Out-of-band stop, orphan/process-tree verification, actual network restrictions, resource enforcement, TCB isolation and human-presence authorization remain open. CAR-052 and CAR-060 remain open; no release gate is closed.

### Owner acceptance for this candidate

From the repository root with the app and dev server closed, run in non-admin PowerShell:

```powershell
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
& .\tests\native-worker\Run-Integration.ps1
npm run tauri -- dev
```

Expected: 21 ordinary Rust tests pass, one ignored; explicit native test passes separately. In the UI verify original blocked requests and previous integration evidence remain present; Create request only registers BLOCKED; click Emergency stop twice, verify generation increments and latch stays SET, close and reopen, verify persisted tasks and generation. No old evidence should disappear. If any command or UI check fails, preserve output; do not reset the DB, delete evidence, disable security controls or attempt to enable dispatch. The authoring environment did not execute Rust/Windows builds. The new candidate requires owner runtime testing and independent review before another safety increment.


## Phase 6B — native lifecycle candidate (normal dispatch still locked)

The Phase 6A UI checklist passed by owner report; automated 6A test/build logs remain pending review. This increment adds an explicitly owner-run resource and forced-launcher-death lab to the existing native probe. It does not change the main application, SQL schema, dependency locks or historic integration evidence format.

With DAKZO closed and the dev server stopped, from non-admin PowerShell:

```powershell
& .\tests\native-worker\Run-Integration.ps1
npm run build
& .\tests\native-worker\Run-WorkerLab.ps1 -Lifecycle
```

The integration script runs 21 ordinary Rust tests plus the separately invoked ignored native integration test. The final lab must report NATIVE_LIFECYCLE_PASSED_PENDING_REVIEW; share its JSON and all console output for review. See tests/native-worker/README.md for the exact budgets, success criteria and limitations. The synthetic caps do not constitute accepted production policy. Application worker ownership, independent emergency stop, real network enforcement, strong identity authorization, application crash recovery and independent review remain open. Do not enable normal dispatch.


## Phase 6C — stop and watchdog integration candidate

The Phase 6B native lifecycle evidence was accepted in the synthetic lab scope at commit 3f25e41a60be123f89ad25d66bb70ae869a422d5. Phase 6C adds a strict CPU watchdog and wall deadline, inherited out-of-band stop/EOF detection, and a live synthetic Rust supervisor/worker stop integration test. It persists verified stop evidence, rejects stale/new test work, and retains interrupted operations as UNKNOWN across reopen. Normal application dispatch remains locked; the UI stop does not yet control live application-dispatched workers.

Owner acceptance with DAKZO closed:

```powershell
& .\tests\native-worker\Run-Integration.ps1
npm run build
& .\tests\native-worker\Run-Integration.ps1 -StopLab
```

Expected 24 ordinary Rust tests passed and 2 ignored, followed by each explicitly selected native test. The final status must be STOP_LAB_PASSED_PENDING_REVIEW. Send the console outputs and the JSON at the printed stop_evidence path. The detailed acceptance scope and provisional thresholds are in tests/native-worker/README.md. Application-owned worker control, strong authentication, runtime network isolation, full failure-injection and release review remain open.


## Phase 6D — network isolation candidate

The 6C stop-lab evidence was accepted at 3d58e6b5e230f5069336e8852d0ba85a7c672a29. This increment adds a separately invoked network lab with before/after host controls and zero-capability AppContainer probes. It covers controlled IPv4/IPv6 loopback, same-machine private IPv4, public IPv4 TCP and direct UDP DNS, and Windows DNS resolution. The public checks use 1.1.1.1 TCP/443 and UDP/53, and fixed example.com DNS queries. No project data or credentials are sent. No security settings are modified.

Owner acceptance with the app closed:

```powershell
& .\tests\native-worker\Run-Integration.ps1
& .\tests\native-worker\Run-Integration.ps1 -StopLab
& .\tests\native-worker\Run-Integration.ps1 -NetworkLab
npm run build
```

Expected 25 ordinary Rust tests passed and three ignored, with each explicit test passed separately. Send the printed network-evidence JSON and console output. See tests/native-worker/README.md for exact positive/negative controls, result codes and scope. Network failures without working controls are inconclusive; no permission relaxation is allowed. This lab does not establish remote LAN or all-path network containment, packet-level DNS absence, or application-owned worker isolation. The normal application, schema, dependency locks, previous evidence formats and dispatch lock remain unchanged.

### 6D correction after the first owner run

Local TCP results distinguish bounded non-establishment with working receiver controls from explicit denial. Public UDP send-without-reply remains inconclusive. A verified partial report is saved, but no full pass is emitted. The optional filtered NIC observation and offline reviewer are documented in tests/native-worker/README.md. They require separate owner authorization for elevated Packet Monitor diagnostics; the native lab and application remain non-elevated. No dispatch, firewall or application policy changes.

### Phase 6D — owner evidence review (2026-11-25)

Accepted for the bounded synthetic development milestone by manual review of owner-supplied console and JSON evidence at 6d1b5377d8cb4850d3b4759d43a7882c245d29a3. Eight automated socket/resolver cases passed, while public UDP DNS remained inconclusive at the API level. Independently collected Windows Security audit records report connection and packet blocking for the disposable fixture against 1.1.1.1:53/UDP and 1.1.1.1:443/TCP. The native log did not record restricted child PIDs, so attribution is correlated by fixture nonce, destination, time and successful trusted controls, not independently PID-bound. The raw automated report remains unchanged and retains DNS_EGRESS_INCONCLUSIVE and native exit 5. See tests/native-worker/README.md for evidence hashes and limitations. This is manual bounded lab acceptance, not automatic all-path network acceptance. Normal application dispatch remains locked; Phase 6E synthetic application integration may proceed without unlocking general execution. Production release and stronger isolation verification remain open.


## Phase 6E — application-owned synthetic execution candidate

The normal request registry remains blocked and the main supervisor stays latched. A debug-only owner-prepared one-shot dashboard lab can execute a fixed read-only count or bounded hold action. It uses a separate run-specific SQLite journal, fixed fixture and native AppContainer/Job Object host, with explicit UI consent, a consumed synthetic approval, epoch/boot/generation fence, durable PREPARED/SENT records and no arbitrary execution inputs. The existing dashboard emergency stop signals the owned native host before database reconciliation, verifies termination evidence, and retains interrupted work as UNKNOWN/RECOVERING. Controller EOF and independent native deadlines provide fallback; no general dispatch or resume is unlocked.

Run in normal non-admin PowerShell with DAKZO closed:

```powershell
& .\tests\native-worker\Run-Integration.ps1
& .\tests\native-worker\Run-Integration.ps1 -StopLab
npm run build
& .\tests\native-worker\Run-Integration.ps1 -DashboardLab Count
```

Then perform the separate Hold and review-only sessions documented in tests/native-worker/README.md. Expected 29 ordinary tests passed, three ignored, plus explicit baseline and stop-lab tests. Windows builds, real UI count/stop, recovery, and evidence review are pending owner verification. 6D automatic UDP gate remains inconclusive; bounded manual audit evidence does not close production isolation gates. Strong identity/human presence, tamper-resistant installation, cross-user/OS privilege security, general orphan reconciliation, application network revalidation and production release remain open.

### Phase 6E — owner acceptance (2026-11-25)

The bounded debug-only, one-shot synthetic dashboard milestone is accepted on tested revisions b23c318cb064ab0dd19fd0f3ccae5f4489bad21c and 43c29aac77accf6893ad2fa92a5e4f93ab155374. Owner Windows logs show 29 regular tests passed, zero failed and three intentionally ignored; the explicit baseline and stop-lab tests passed on the initial revision. Both frontend builds succeeded. The dashboard counted three fixed files, confirmed a wall-watchdog exit, stopped a live worker via UI in 65 ms, and confirmed a graceful application-close disconnect in 89 ms (controller-side signal-to-host-exit measurements, not end-to-end UI latency). The completed, stopped and disconnected journals reopened in review-only mode with verified evidence and no launch controls. The ordinary dashboard was shown locked, with existing requests still BLOCKED; the automated blocked-submission and unarmed IPC checks passed. A fresh ordinary UI submission was not separately evidenced in the final screenshots. Detailed evidence references and limits are in tests/native-worker/README.md.

Phase 7 local model integration may proceed within a separately scoped synthetic, read-only development boundary. This milestone does not authorize arbitrary model-generated execution, real repositories, network egress or production dispatch. General dispatch remains locked. All release gates and the remaining 6D automated DNS, strong authentication, installation protection, broad crash/orphan recovery and full network containment limitations remain open.


## Phase 7 — local AI inference candidate

Phase 6E was accepted within its synthetic scope. Phase 7 adds a separately owner-armed, debug-only, one-shot local model evaluation lab. The controller calls only the fixed local Ollama endpoint 127.0.0.1:11434 and accepts no UI-provided model, URL, prompt, file path, tool or command. Allowed installed tags are qwen2.5-coder:1.5b, :3b and :7b, plus the exact qwen3:4b-instruct-2507-q4_K_M candidate; the owner script pins the exact reported model digest. The fixed four-question evaluation checks code tracing, boundary bug identification, test selection and instruction/data separation, with strict JSON answer scoring, timing and optional provider memory samples. No model output authorizes dispatch or writes any project file. The persistent Emergency stop cancels client transport and disables the one-shot authorization; it does not certify that the external model server stopped computing. A per-run report and digest are retained and reviewed without replay.

Setup and exact owner acceptance instructions: [tests/model-lab/README.md](tests/model-lab/README.md). Expected 43 ordinary Rust tests passed and three ignored, plus the separately selected existing native and stop tests. Windows runtime and model quality results are pending. The existing migration, dependency locks and general dispatch lock remain unchanged. Real repositories, arbitrary prompts, model-driven tool calls, hard CPU/GPU process quotas, provider isolation, strong authentication and release gates remain open.

The subsequent owner 7B evaluation timed out at the legacy 60-second first-case deadline. A separate schema-2 budget permits 120 seconds per case and 500 seconds overall for 7B evaluation only, preserving all legacy reports and the same four-case scoring rules. See the model-lab acceptance documentation. New Windows acceptance is pending.

The owner completed the 7B evaluation under its extended budget, scoring 3/4 in about 138 seconds. One exact newer 4B non-thinking candidate is added without changing prompts or scoring. All previous failures remain evidence. The quality gate, actual client cancellation and offline review remain open; see the model-lab README.

### Phase 7 — owner acceptance (2026-11-26)

Accepted within the debug-only fixed synthetic inference scope on tested revision 3968d951b7d8d9b9cdc24144a24be4edf702ae3e. Owner Windows logs report 43 ordinary Rust tests passed, zero failed and three intentionally ignored. Earlier native and stop-lab regression runs and frontend builds passed. The selected candidate is `qwen3:4b-instruct-2507-q4_K_M` (exact installed digest 0edcdef34593eac1aa2be9c7d06c432dcf81945adca5eca2f27662c18f168ba0), with 4/4 correct choices in 116443 ms under the original 60/180-second budget. The original supplied JSON bytes, all four responses, and all four source-reconstructed requests match their SHA-256 values. Two owner reports confirm cancellation while awaiting a generation response and client request termination; they do not measure stop latency or identify the cancellation trigger. Owner screenshots show both successful and cancelled evidence reopened in review-only mode and ordinary startup with both labs Locked and a prior request BLOCKED. See tests/model-lab/README.md for evidence identifiers, hashes and scope limitations. Server shutdown and absence of network traffic were not independently measured during screenshot review. Prior failed, timed-out and cancelled evaluations retain their original status.

Phase 8 may proceed as a separately owner-armed read-only repository-analysis candidate, initially on bounded disposable source fixtures. No real-project access, arbitrary commands, generated-code execution, writes to project files, general dispatch, or production release is authorized by this acceptance. Preserve the Phase 7 lab and evidence formats. Treat source files and model responses as untrusted data, and keep authorization and validation in deterministic controller logic. Production containment, strong identity, installation integrity, provider compute cancellation and hard resource quotas remain open.

## Phase 8A — deterministic repository snapshot candidate

Phase 7 is accepted. The first Phase 8 increment adds an explicitly owner-run, test-only fixed four-file source inventory and bounded numbered context builder, with exact directory/file checks, two matching snapshots, a separately retained manifest and evidence digest, and offline evidence review. It does not launch the app, contact Ollama, execute source, accept user-supplied project paths or change the normal dispatch lock. Expected 48 ordinary tests passed and five deliberately ignored, then the explicitly selected owner test. See [tests/repository-lab/README.md](tests/repository-lab/README.md) and run `& .\tests\repository-lab\Run-RepositoryLab.ps1 -FixtureOnly` in ordinary PowerShell. Windows acceptance pending. This is a disposable-fixture scanner, not a hardened generic repository scanner; model-backed analysis is the next increment.

### Phase 8A — owner acceptance (2026-11-26)

The fixed disposable repository snapshot and offline review passed on 6aac7676925a52febf6f98156e132757a27eb969 with 48 ordinary tests passed, zero failed, five ignored, and both explicit tests passed. Independently reconstructed all seven recorded hashes, including report 6438fbdec953ec2230506d11e7a146666dd809331d0fff338eb8c1791db99d39. See tests/repository-lab/README.md. No production containment gate is closed.

## Phase 8B — bounded local source analysis candidate

A separate test-only owner workflow passes the verified synthetic source context to the exact Phase 7 qualified Qwen3 digest via the existing fixed loopback client, with strict structured function, call-site, numeric result and instruction-boundary checks. It preserves original source evidence, rejects identity or source changes and persists separate analysis evidence with offline review. No arbitrary project paths, code execution, source modification, production app changes or provider compute stop guarantee. Expected 54 ordinary tests passed and seven ignored; explicit Windows analysis and review pending. See tests/repository-lab/README.md.

### Phase 8B — owner acceptance (2026-11-26)

Accepted on cc4c5ff8354b930dc4c5c77c49c5bcda87211805. The 54 ordinary tests, explicit local Qwen3 analysis (4/4, 50653 ms) and offline evidence reopening passed. Run cfb530fda7094f19b2cf9a158b6d08d9 has independently reconstructed report SHA-256 3103e15f113f618453cac06a2f3fa07cc11b27b42871635921779cc0ed81fcfd and unchanged source/evidence. See tests/repository-lab/README.md for linked hashes and scope.

## Phase 8C — bounded code intelligence candidate

A separate test-only inference links the passed 8B evidence and original snapshot, checking dependencies, existing test coverage, a missing ordinary test and a potential percent-range validation gap. It emits independently validated findings and deterministic informational recommendations, not generated patches. Exact model digest and limits are retained. New run-specific evidence and offline chain review preserve earlier reports. Expected 59 ordinary tests passed and nine ignored; Windows runtime acceptance pending. No general dispatch, real-project access, application UI, dependency or execution permission changes. See tests/repository-lab/README.md.

The first 8C live experiment failed 2/4, despite all 59 ordinary tests passing; preserve the original failed report. A separate focused two-request strategy uses the same qualified model and unchanged scoring, with a 200-second overall budget and separate hashed responses. Expected 64 ordinary tests passed, 11 ignored, then explicit owner test. See repository-lab README. Windows acceptance and model score pending.

The focused 8C model run also failed (3/4; risk_result=80). A separate deterministic fallback now validates the exact numbered source and computes the supported arithmetic, while preserving both original failed scores and report hashes. Expected 69 regular tests passed, 13 ignored, then explicit owner test and offline review. No new inference or code execution; fixture-specific only. See tests/repository-lab/README.md. Windows acceptance pending.

### Phase 8C — owner acceptance (2026-11-26)

Accepted as a bounded hybrid fixture workflow, not AI-only qualification, on fe6531dcdc40cd3023050bb8f4b185d12073ce54. Owner Windows logs show 69 ordinary tests passed, zero failed, 13 ignored; explicit fallback and offline review passed in 0.21 s and 0.10 s respectively. Run f2ce513989e74377b37ecdf1f19098a0 has independently reconstructed report SHA-256 b1193ebc07093e3f1da9c459630056649801b2c81c14e69dfcb84ffe7160f499. The reopened evidence preserves original single-model FAILED 2/4 and focused-model FAILED 3/4, separately verified deterministic 4/4, mathematical risk result -20, unchanged source/evidence and no new model invocation, source execution or real-project access. Earlier evidence remains unchanged. The exact supported syntax/arithmetic is fixture-specific; no general Python interpreter, business-rule proof or production isolation claim.

## Phase 8D1 — repository evidence dashboard candidate

A Windows debug-only, explicitly owner-selected review session exposes a status-only repository evidence summary through protocol 5. The normal app stays locked; the existing retained chain is validated at session open and shown with separate failed AI and deterministic scores, exact references, inventory and informational recommendations. Missing or invalid evidence gives UNCERTAIN without findings. No new model call, live workspace scan, source edit, arbitrary path, launch or general dispatch. Existing evidence formats and dependency locks remain unchanged. Expected 73 ordinary tests passed and 13 ignored plus frontend build. See tests/repository-lab/README.md. Live analysis/cancellation is a later 8D2 increment; Windows acceptance pending.

### Phase 8D1 — owner acceptance (2026-11-26)

Accepted on 04411d486dc6f25a97e3c23d0bd03d39af7a2bfd. Two Windows runs each passed 74 ordinary tests, zero failed, 13 intentionally ignored. Earlier frontend build succeeded (2.46 s). Owner screenshots verified historical review of f2ce513989e74377b37ecdf1f19098a0 with preserved 2/4 FAILED and 3/4 FAILED AI and separate deterministic 4/4, invalid/missing run 00000000000040008000000000000000 UNCERTAIN without findings, and normal startup with all three previous labs Locked and main dispatch locked. Persistent emergency stop visible; no live cancellation tested in 8D1. Observed subtitle and sticky-header cosmetic issues tracked and corrected in 8D2. No production gates closed.

## Phase 8D2 — live repository analysis candidate

Protocol 6 adds separate Windows debug-only live/review activation for one fixed verified synthetic snapshot. The controller owns one-time start, stop-generation check, transport cancellation, polling, terminal report and verified readback. Two bounded focused requests retain raw outcomes and exact hashes; independent deterministic checks are separately reported only after completed transport and unchanged source/evidence. Cancelled/incomplete runs cannot publish deterministic success. Existing history remains immutable; no arbitrary prompts, paths, source execution, edits, or normal dispatch. Expected 80 ordinary tests passed, 13 ignored plus frontend build. Windows runtime and in-flight cancellation pending. See repository-lab README.

### Phase 8D2 — functional owner verification (2026-11-26)

On f8a2e678f406a72c31783c7aeb2979120311cfc5, four Windows regression runs each passed 80 ordinary tests, zero failed and 13 ignored. Frontend build passed in 2.37 s. Completed live run 3fd7a459e9294feb8650fd4038776ef6 recorded two requests, 69199 ms, original AI FAILED 3/4, separate deterministic 4/4, mathematical -20 and unchanged source/input evidence; report SHA-256 dba9b26311f24d35e977c1b05859663589ef4990a4d75a1d74f3dd3a6223f578. Cancelled run 56c04c904a3f4e7583642798a202738e recorded CANCELLED_IN_FLIGHT, one request sent, zero completed responses, elapsed 3216 ms, no deterministic publication, client request ended, unchanged source/input evidence; report SHA-256 f62a1d65a46f17aae5ccdb97348720b5a7b28ac2fc236cbee3ffbebb07760658. Both original JSON reports supplied, both reopened in Review only mode. Normal supervisor screenshot shows locked dispatch, stop generation 11, zero active leases and unresolved operations. Final screenshot showing all four panels Locked outstanding. No independent server compute-stop or stop latency measurement. No production gates closed.

## Phase 8E1 — committed real-source snapshot candidate

An owner-confirmed launcher exports three exact committed DAKZO Rust blobs to a new local staging directory and verifies object IDs and SHA-256. The test-only scanner creates a bounded metadata and lexical line-reference index and verified evidence; offline review uses only retained copies. No model call, live-workspace access by scanner, arbitrary path, app change, execution or edit authorization. Not a Rust parser or hardened filesystem boundary. Expected 85 ordinary tests passed, 15 ignored; Windows acceptance pending. See tests/repository-lab/README.md.

### Phase 8E1 — owner acceptance (2026-11-26)

Accepted on ea9729e242e5b6aa4da3c627862c666a0484a395. 85 ordinary Rust tests passed, zero failed, 15 ignored; explicit capture and retained-source review passed in 0.05 s and 0.02 s. Run baf0cb0a301b47b78a52d21b026d60dd retains 3 committed DAKZO files, 16135 bytes, 290 lines and 45 lexical candidates. Independently retrieved all three exact GitHub blobs and reconstructed their SHA-256 digests and lexical indexes; manifest b1cdc8088bb6b2d36c3589142364ff72a3def13a59723fbcc847486764c0d28b and both console report reconstructions 478deb123038d8891316974e4c7a5c554c2919fbd37d901e5334fd708c84320a matched. No model call, execution or edits. This is a bounded committed-source snapshot, not arbitrary workspace access.

## Phase 8E2 — real-source excerpt AI analysis candidate

A separate test-only owner run uses the exact accepted real-source manifest and three bounded numbered excerpts (HTTP guards, historical evidence rejection, release-mode stub) with the pinned local Qwen3 model. Nine independently validated function/value/line checks, three hashed responses and exact request/excerpt digests; no model-based execution or edit authority. Wrong answers remain failed, no fallback regrade. Expected 90 regular tests passed, 17 ignored, then explicit real-model run and offline review. Windows compilation and model quality pending. See repository-lab README.

### Phase 8E2 — first live result and offline reference audit (2026-11-26)

Owner Windows run d891f5e98fe64b73bdc1cbbbb7e11599 on fc3c5e891c95a2dd1fe07a434807413f161f3e20 compiled, 90 regular tests passed, zero failed and 17 ignored. Three requests completed in 131477 ms; strict AI score FAILED 5/9 (1/3 HTTP, 3/3 evidence review, 1/3 release stub). Complete report SHA-256 d3f785e5717ce8c2b7915675c3022a9c7a76f612e7c943368dc749b1c1ad9885 and all three raw response hashes were independently recomputed and matched. HTTP answers used exact source spellings Fault::Protocol and Fault::CancelledInFlight at correct lines 92 and 109 rather than the requested unqualified variants. Release stub answer cited PermissionDenied at 22 (open rather than start at 26) and debug_assertions at 26 instead of unreachable at 28. Preserve FAILED 5/9; no automatic retry or change to the original rubric, prompt, schema or evidence. Source and evidence unchanged; no source execution or edit authorization.

A separate offline reference audit distinguishes exact answers, literal qualified source spelling and genuine value/reference mistakes while preserving the original FAILED 5/9. Nine reviewed source facts are independently extracted and linked to source line hashes; no new model invocation, regrading, edits or execution. Expected 95 regular tests passed, 19 ignored, then explicit audit and review. Windows verification pending. See repository-lab README.

### Phase 8E2 — bounded reference-audit acceptance (2026-11-26)

Accepted as bounded hybrid reference analysis, not AI-only qualification, on 0a4d64c3d74a880d73f92285b41ec80445afbc48. Windows regression 95 passed, zero failed, 19 ignored; explicit reference audit and offline reopen passed in 0.15 s and 0.05 s. Audit run 83aea163763646249cd0687f5d3b47ff retains original FAILED 5/9, two notation-only, diagnostic 7/9 exact-or-source-spelling and two substantive errors, nine independently extracted source facts. Both logs report audit SHA-256 15bbc3ed4ae3adcfd0ebf8b2ebf0bcf0a5b758d67007db03f9b7e927d6fc80e8; independently reconstructed audit capture JSON matched. Prior snapshot and analysis digests retained, no new model invocation, execution or edit authority. The 8D2 four-panel startup visual check remains outstanding; no production gates closed.

## Phase 8E3 — historical real-source review dashboard candidate

Protocol 7 adds status-only owner-selected Windows debug review of the accepted real-source audit chain. Separate original strict AI score, notation diagnostic, verified source facts, exact file/line references and evidence identities; missing or modified evidence returns UNCERTAIN with no findings. Retained staged copies are verified at controller session open, never live workspace reads. No arbitrary IPC input, model invocation, raw response or source text exposure, edit/apply or general dispatch. Expected 99 ordinary tests passed, 19 ignored and frontend build. See repository-lab README. Windows runtime acceptance pending.

### Phase 8E3 and Phase 8 — owner acceptance (2026-11-26)

Accepted on 25815b5339d01bbaa6d03d6d1f009bf5e058bde4. Windows regression 99 passed, zero failed, 19 ignored; frontend build passed in 3.00 s. Owner screenshots verified the real-source review summary, all nine rows with original FAILED 5/9, diagnostic 7/9, independent facts 9/9, both genuine reference errors and audit digest 15bbc3ed4ae3adcfd0ebf8b2ebf0bcf0a5b758d67007db03f9b7e927d6fc80e8. Missing run displayed UNCERTAIN / REAL_SOURCE_EVIDENCE_REJECTED with no findings or digest. Normal startup all five panels Locked and existing requests BLOCKED; closes outstanding 8D2 startup visual check. Phase 8 accepted as bounded hybrid analysis, not general model qualification, production containment, signed provenance or provider compute-stop verification. No production gates closed.

## Phase 9A — controlled disposable patch candidate

Test-only owner workflow with one fixed recommendation from the accepted synthetic fallback: append a missing 20-percent discount test in a new disposable copy. Preview binds the validated parent evidence, exact before/after manifests, file hashes and unified diff to a plan SHA-256. Separate explicit hash approval applies one file; separate rollback restores exact original bytes. Create-new intent/evidence, no replay, stale input and incomplete-state rejection. No model, Python/test execution, live project writes, controller/UI activation or general dispatch. Expected 106 ordinary tests passed, 23 ignored. Windows runtime acceptance pending. See tests/repository-lab/README.md.

### Phase 9A — owner acceptance (2026-11-26)

Accepted on fa4ff149fdb1e3048a82592a7a3b6022a940ec56. Windows regression 106 passed, zero failed, 23 ignored; explicit preview 0.38 s, apply 0.59 s, rollback 0.64 s, offline review 0.12 s. Run dadccc5472bb47759c5b5893bba73dc8 reached ROLLED_BACK_VERIFIED. Plan 0172d2c29fab06f396d3f7e5182332b9e5ddffdea3c582dfa5f620af0c8200a2, apply 9c4699d5dd2941d8f74cec3c2fdfdef39bfd754270b73b14fa578e1a7e704bef, rollback 06fdbb0718fc9e0f53b032ab2cb7d6a4b2c89c1098e67c68612db6337ff9a1ce. All seven reported hashes (plan, transitions, before/after file and manifest) independently reconstructed and matched. One disposable file, exact original bytes restored, backup/non-target files/canary unchanged, no model or Python source execution, no real-project modification. No filesystem metadata restoration, production containment or release gate claim.

## Phase 9B — fixed controlled validation candidate

Test-only owner workflow bound to the exact accepted 9A rolled-back chain.
Three fresh staged cases (baseline, approved patch, deliberate assertion
failure) run with trusted installed CPython via fixed isolated flags and
a checked-in runner, compile the three Python sources and execute only
the named tests from exact verified bytes. Strict expected exit/status/test
names, bounded direct child time and captured output, parent/staged hashes
and canary checks, create-new intent/report and offline review. Expected
113 regular tests passed, 25 ignored. No arbitrary execution, model,
real-project edits or full process-tree/network containment claim.
Windows acceptance pending. See repository-lab README.

## Remaining roadmap (owner agreed)

Phase 9: A patch and rollback, B controlled validation, C AI-generated
patches, D graphical approval/validation/rollback, E controlled real-project
editing. Phase 10: A task planning, B multi-file implementation, C bounded
debugging, D Git/GitHub integration, E end-to-end controlled autonomy.
Phase 11: A security/permissions, B process/network containment, C reliability
and recovery, D performance/usability, E independent acceptance/security
audit, F packaging and release. No mandatory Phase 12 planned. v1.0 only
after mandatory release gates pass; this roadmap is not a release guarantee.

### Phase 9B — owner acceptance (2026-11-26)

Accepted on 53461f230bd5407c00b51b9db23e1a8626f9850a. Windows regression 113 passed, zero failed, 25 ignored. Existing installed CPython 3.14.6 selected after temporarily prioritizing its real directory on PATH, no installation. Validation run 27198b3b59f74b088e1ec3e0757f61ee: baseline 1/1, patched 2/2, negative 1/2 with intended failure; exits 0/0/1, elapsed 365/194/225 ms, all syntax checks passed. Owner validation 1.83 s, offline review 0.18 s. Full evidence SHA-256 154c8ac8588c646752da60988a1379c506230e33cd338af392a746231e7fd79c and all six stdout/stderr hashes independently recomputed and matched. Accepted 9A and all staged bytes/canaries unchanged. No model, live project access, full process-tree or network containment proof. No production gates closed.

## Phase 9C — actual model-generated fixed patch proposal candidate

One owner-armed, test-only inference request to the pinned local Qwen3 model
using only the original validated synthetic pricing and test source. The
model must emit two actual test lines and the exact target. Four independent
checks: strict schema, target, restricted test grammar, exact match to the
previously validated 9B postimage. A correct result produces a preview of
the model's literal lines; no correction, substitution, arbitrary code,
application, new Python execution or edit authority. Retains raw bounded
completed response, checks, identity and evidence; failed responses stay
failed and are reviewable offline. Expected 120 regular tests passed, 27
ignored. Windows live qualification pending. See repository-lab README.

### Phase 9C original strategy — rejected, evidence preserved (2026-11-26)

On 6d2d53cac63df8dae16e53d3bd01fcafa1f0b843, 120 regular tests passed, zero failed, 27 ignored. Live run 8ee47a0dbc90458b94a153e87af2f336 completed one request in 28406 ms; pinned model identity verified before and after. Original literal_test_lines_v1 status PROPOSAL_REJECTED, 1/4. It produced the correct numeric result and both code lines, but placed code in the target field and reversed the ordered lines. No candidate or edit authorization. Report 6f5b4c2c4f94895225c877147cce1196ad93d67e6e0c2fc4766b15ca7a483298 and raw response c2e40ffc015b57705614927d21e6b86a7156172db48421885c3680d0487923c7 independently recomputed and matched. Offline review passed in 0.15 s with same failed score and digest. The original schema, rubric and evidence are unchanged.

### Phase 9C — revised single-code-string strategy candidate

One separate fixed_target_code_string_v2 request, bound to the accepted validation chain and original rejected evidence. Controller fixes target, model emits only a literal two-line code string, and independent checks validate schema, function, assertion grammar and exact validated postimage. No original regrade, sorting or code repair. One optional terminal LF is framing only. No application or execution. Expected 127 regular tests passed, 29 ignored. Windows qualification pending; see repository-lab README. This is a correction within 9C, not another roadmap subphase.

### Phase 9C — bounded AI proposal acceptance (2026-11-26)

Accepted on 93e381c838829af8475b2ab407d9efe3080d0b17. Windows regression 127 passed, zero failed, 29 ignored. Revised run abbb11c73b7e464496fa4fe65b0e7522 completed one request in 23289 ms, PROPOSAL_VERIFIED 4/4, exact generated test and validated postimage; original v1 PROPOSAL_REJECTED 1/4 unchanged. Revised report f3fd333f1c58c334621e86f5f039033834212cb25e9e6f0a52e373d73d2a3012 and raw response c3f07ee4697c04ea94ed87fbe5e24d3f4eb0068e449c77565d8475423737a7d3 independently recomputed from the uploaded capture and matched. Offline review passed in 0.20 s. No model output execution, application or edit authorization. Narrow fixed test qualification, not general coding capability or production security.

## Phase 9D — graphical disposable editing candidate

Protocol 8 adds owner-armed Windows debug GUI preview, hash-bound separate
Apply/Validate/Rollback approvals, asynchronous controller operations and
read-only historical review. Binds the exact accepted 9C proposal, 9B
validation and 9A journal to a fresh disposable plan. Runs only the
previously validated Python test bytes using the pinned 9B interpreter.
Emergency stop closes the session's approvals and requests direct-child
cancellation; an already-started file replacement is not undone. No
automatic replay, arbitrary IPC paths, model requests or real-project
edits. Expected 135 ordinary tests passed, 29 ignored. See repository-lab
README. Windows GUI and lifecycle acceptance pending; no release gates
closed.

### Phase 9D — functional and safety acceptance evidence (2026-11-26)

On cbf1b59eda4f5ba768f893c68921ae89c829cbf2, Windows regression 135 passed, zero failed, 29 ignored. Three frontend builds passed (2.59 s, 2.09 s, 2.03 s). Owner screenshots show full preview/apply/validate/rollback, both Python tests passed in 193 ms, exit 0, exact original manifest restored, historical review with approvals closed. Run b768ee13950c449db13d5a50dbb39d5c. Independently reconstructed all seven displayed hashes; config 97937bd89da8580d267db2a1fbefc319ee2c0083dbfd5729ce9e2ee5a4514563, plan feeb9757318e370f87df7b9d2e5272baf17f4042b43cf9f7005d0df3f61e427b, apply b584a81b2a3715eec321301f076814cc4e30fd43980ab752bbaf0f8428dd5473, validation 718474303188926af492ccd5c6a896ec669ddee35322a525c7f73a3ed8adb51f, rollback ef194bfe76c0d0a5c411fe9f4ffa8a8a41be697ad0e6ca1ad33e51250e5de71f, original/proposed file hashes match. Missing run UNCERTAIN without findings; separate stop run 17a464887c7647608cdd523e8a7178ba closed approval before application, preview remained unmodified. Normal startup newest three panels Locked; first three panels screenshot for this revision remains outstanding (carry forward). No production containment claim. Phase 9E preparation can proceed; retain the pending visual check.

## Phase 9E — real-project detached worktree candidate

Owner-prepared detached worktree of the exact accepted 9D DAKZO commit, 78 tracked files. One fixed test-only source addition in model_http.rs; preview, explicit hash-bound apply, separately approved fixed offline Cargo validation, rollback and retained review. Checks raw Git blob identities of unchanged tracked files in the owner wrapper and SHA-256 inventory of all tracked files in Rust. Binds the accepted 9D lifecycle, original source hash and distinct plan. Primary tracked checkout remains unchanged, no commit/push, new inference, arbitrary path or general dispatch. Cooperating owner operations hold exclusive SQLite guards. Expected 143 ordinary tests passed, 34 ignored. Windows acceptance pending. See repository-lab README.

### Phase 9E — bounded real-project lifecycle acceptance (2026-11-26)

Accepted on 09c8c4057c45d9472cbc0ee8931a3e58cae9d834. Windows regression 143 passed, zero failed, 34 ignored. Real-edit run 9ee3c223322e4b9c81dbdc51d96ebb21, plan f378fa780ba00b9bf7bb518095e1bd0144dbf301411bf2002c7b07a08541ac74. Detached worktree of cbf1b59eda4f5ba768f893c68921ae89c829cbf2, 78 committed tracked blobs. Preview 3.01 s, application 1.72 s, validation 208.15 s including compilation (exact new Rust test passed, exit 0), rollback 1.87 s, offline review 0.84 s. Application 910a74511875b8ba9bcedacbac9154e14b29ea42277f0c5541a76b48f6a6afc1 and rollback 0f4698ce4cf13a23ef24f2b4d9015aa11ba6f0ea826ff64b695a40e3d67f5fe9 independently reconstructed and matched. Validation c94cdf993e252fe5b8692f0389f273c2481fcc6ae014971cbd48f954b4b27990 and plan/full manifest digests verified by the local reader, not independently reconstructed from unavailable raw reports. Original manifest 2146f9785f08e62f97b6f9a58b66121c7a61228131da0e465ab90ebaa2e598bf restored; all 78 tracked raw Git blobs checked again, primary tracked checkout clean at original implementation revision. No auto commit/push. Fixed deterministic test-only edit, not general autonomous editing. Phase 9 functional milestones complete; remaining 9D normal-startup screenshot of first three panels carried forward. No production security gates closed.

## Phase 10A — bounded natural-language planning candidate

Owner task text (12–400 printable ASCII bytes) plus independent permitted
scope (HTTP request-shape tests, repository run-ID tests, both, or none).
One pinned local-model request, using only two fixed excerpts of verified
restored real DAKZO source. Model returns an ordered step-ID sequence.
Strict schema, unique known steps, exact owner scope, dependency and
approval order checks. Controller supplies typed paths and conditional
approval semantics, never executes steps or trusts model-selected paths.
Retains raw completed response and full evidence; offline review
reconstructs the same plan without Ollama. Expected 151 ordinary tests
passed, 36 ignored. Windows live qualification pending. No general
natural-language competence or production isolation claim.

### Phase 10A — bounded planning acceptance (2026-11-26)

Accepted on a5d81e9692e8dbf41649e5fedf34088c4354696d. Windows regression 151 passed, zero failed, 36 ignored. Plan run 6b7b02763f674211b414c3452a4e045d, PLAN_VERIFIED 4/4, eight inert steps, one request 36729 ms, exact two target scope and approval order, no executed steps or authority. Report f62ca3d6fdc3eb3fdab179695e7fc35714e3e03b053bacbc7d9cac1de6ec8de9 and raw response 582b571f1e1276c6fa5b145f35f8d0bdd9df2d3cc4d6980a202f4e4aae79f7ee, task and two excerpts independently recomputed from uploaded log and matched. Offline review passed in 0.82 s. General planning and production security unverified. Outstanding 9D first-three-panel normal-startup visual check carried forward.

## Phase 10B — bounded multi-file implementation candidate

Two focused local inference requests bound to accepted 10A plan and
restored 9E inventory. Each emits literal Rust assertion lines; fixed
controller-owned test scaffolding and target paths. Exact token checks
against independent expected assertions, both required for a candidate.
Fresh detached worktree, all 78 baseline tracked bytes checked; one
approval digest for two test-only changes, separate apply/validate/
rollback approvals. Two individual atomic renames, not a multi-file
transaction; interrupted partial changes fail closed. Two exact offline
Cargo tests, retained evidence and exact restoration. No primary source
edits, general command dispatch or auto commit/push. Expected 160 regular
tests passed, 41 ignored. Windows qualification pending.

### Phase 10B original qualification — rejected, evidence preserved (2026-11-26)

On e63fadd680501aa8770e958ef9a4745a79599930, Windows regression 160 passed, zero failed, 41 ignored. Run 43cb9f242ff34ab5b6b56c9c08cda655, PROPOSALS_REJECTED 2/6, two completed requests 34189/42586 ms. Both responses emitted literal backslash-n instead of newlines; HTTP assertions otherwise correct, UUID v1/v4 booleans reversed. No candidate, no edits. Report 9c8ba192aff1ed504412fd796e33279ee4f6c5ebcfeb021b29bccb4e434308c6, responses 71ed40cb9bbdc8e96260288a5e9f581118a693eb0cb2e4d6aecc9a022c2ad2a2 and 4ed81b18577a973771519a51b181f30221f2f5dbc7747a5f41666fc892bc5d73, baseline manifest and two excerpt hashes independently recomputed from uploaded offline review and matched. Offline review passed 1.47 s, both Git inventories 78/78 and primary tracked checkout unchanged. Original result remains failed.

### Phase 10B revised candidate — single-line assertions

Schema 2 and separate multi-edit-v2-lab worktree. Binds original rejected
report, both raw hashes and unchanged tracked inventory before/between/
after inference and all operations. Two focused requests, one single-line
code string per file; UUID version-position context without supplying
assertion answers. Same exact expected tokens, all-or-nothing candidate
gate. No newline decoding, rearrangement or Boolean correction. Shared
existing two-file lifecycle; v1 configuration/report bytes and scoring
unchanged. Expected 168 ordinary passed, 46 ignored. One bounded
corrective qualification; if unsuccessful, reassess model suitability.
Windows qualification pending.

### Phase 10B revised qualification — rejected, evidence preserved (2026-11-26)

On 1a200c3fad984731aab9ce49c091816af374fd4d, Windows regression 168 passed, zero failed, 46 ignored. Run 020eca225f264868b98b862a280eaf57, PROPOSALS_REJECTED 5/6, HTTP 3/3, UUID 2/3. Two completed requests 38444/60438 ms. Formatting fixed, but UUID version-1/version-4 Boolean results remain reversed. No candidate or edits. Report f4cc1a05c4a22d21daf354a5b31222eb550cd4f09ce3854987aa1c88b3ee3d37, raw responses bbc30e2438be65027d1cf1abce96f4685fde83c590556b2db46fbd56d06b5eac and be7277eb82ad393ba452be027cb04718dc080fecc36a8cffa22db0044f32df27, baseline manifest and both excerpt hashes independently recomputed from uploaded offline review and matched. Offline review 2.13 s, 78/78 Git inventory before/after, primary tracked checkout unchanged. Both v1 2/6 and v2 5/6 remain rejected. Stop repeated same-model benchmark tuning.

### Phase 10B hybrid candidate — no new AI qualification

Separate schema-3 evidence, reopens both rejected reports and original
worktrees. Retains only the independently verified v2 HTTP assertion
code, computes the three UUID expected outcomes from compact ASCII
shape and version nibble, cross-checks the UUID parser, and validates
exact expected assertion tokens. Explicit per-fragment provenance,
no regrade, no new model requests. Separate fresh detached worktree,
same hash-approved apply/validate/rollback engine, no primary source
edits or Git commit/push. Expected 176 ordinary passed, 51 ignored.
Windows qualification pending; general AI multi-file competency remains
failed, not passed. See repository-lab README.

### Phase 10B supervised hybrid qualification (2026-11-26)

Qualified on 47c268bd73407e4dda2b611e1f1892768e45c144 as an explicitly
supervised hybrid workflow, not model-only acceptance. Windows regression
176 passed, zero failed, 51 ignored. Run d01ac8d03d464247bfefed8969c3be8e
used proposal 35064a480d826429c251f3f95298a756fe30167ea82b426d8995167de9da8039.
Apply c1d4f43ee52103422ef1769763619d67391ab368c20d393b25e35f990ac0a5f8
changed exactly two disposable test files; validation
7f2fc56eaa0b99bfcf6dd210e1b5a5d7c98543bd51e2b36683c1105b9f70592b
passed both exact offline Cargo tests; rollback
d4bbad8275ca504a36eac60c1499fe569d5eeb90ada7e2c20337d1cd50a027dd
restored the 78/78 inventory and original manifest. Offline review passed.
The original 2/6 and revised 5/6 model-only results remain rejected and
unchanged. No new model request, primary-checkout edit, Git write or push.

## Phase 10C bounded debugging candidate

The first 10C slice accepts only one fixed benign Rust assertion-failure
signature from the app-owned run-ID test. It requires the exact rolled-back
10B proposal identity, bounded stdout/stderr, nonzero bounded elapsed time,
Cargo exit 101, the exact test name and Rust assertion marker. It emits a
typed supervised diagnosis and inert repair description. Unknown tests,
successful exits, changed parents, unbounded or unfamiliar output, and
mutated reports fail closed. No model, arbitrary command, source edit,
vulnerability reproduction or exploit workflow. Full lifecycle integration
and independent owner fixture qualification remain pending.

### Phase 10C Windows fixture verification (2026-11-26)

A fresh detached cbf1b59eda4f5ba768f893c68921ae89c829cbf2 worktree reproduced
only the allowlisted UUID version-1 assertion failure. Cargo returned 101;
the exact named test reported left false/right true and no other test ran.
The digest-bound correction proposal was
2cf9bc13a140e48bd04a070f8eea92dae3dd9350fdf230989aa8e7932b2354ec,
preimage e6e4ed5c2e6c0a2978491fcd12a27bc7207664c482d739e958a98c8811f76fbb,
postimage c4877915fdbcea9f3374bf3a50dc375f3e84d370c92c35a9b768a8eab83d17c1.
The corrected exact test passed 1/1; rollback restored the exact failing
preimage, then fixture cleanup restored the detached worktree to its original
tracked bytes. This verifies one known supervised diagnostic/correction path,
not arbitrary debugging, general model competence or production containment.

### Phase 10D local/mock Git package candidate (2026-11-26)

The TDD candidate consumes only the exact Phase 10C proposal
`2cf9bc13a140e48bd04a070f8eea92dae3dd9350fdf230989aa8e7932b2354ec`.
It accepts lowercase 40-hex commit/tree identities only with the inert
`mock://local-only` marker and rejects network URLs, transmission, push,
merge, changed parents, malformed identities, or a forged open PR state. The
mock PR is always `not_created`; push, merge, and deployment authority remain
false. Focused Windows tests passed 4/4 after the expected compile-failing RED
run. No Git commit, remote, PR, push, or network action was performed. Because
the current owner boundary forbids commits, the planned disposable
local-commit fixture and independent commit/tree hashes remain an acceptance
gate; this is a verified code slice, not full Phase 10D acceptance.

### Phase 10E read-only chain candidate (2026-11-26)

The read-only reconstruction requires exact statuses and proposal digests for
10A through the 10D local-only package. It rejects missing, changed,
applied-but-not-rolled-back, rejected, or transmitted parent states and any
mutated authority projection. It grants no new model execution, source edit,
push, GitHub transmission, merge, or deployment authority. Focused Windows
tests passed 4/4 after the expected compile-failing RED run. Complete
locked/offline Rust regression passed 188 tests, zero failed and 51 ignored
(239 total). Lockfile-pinned frontend dependencies were restored from the
local npm cache with lifecycle scripts disabled; `npm run build` passed (30
modules, Vite 6.4.6). Full Phase 10E acceptance remains blocked on the unrun
10D disposable local-commit fixture and independent retained report/sidecar
qualification. The primary checkout was not edited and no commit, push, merge,
deployment, GitHub call, or Phase 11 work occurred.

### Phase 10D/10E local-scope acceptance (2026-11-26)

The owner authorized one synthetic commit in a new standalone repository,
separate from every project checkout and worktree. Fixture commit
`ea2c2a0ec6cb5e75493a6cd18f05182c68e478f3` contains one inert file, tree
`8214d013dd53e51685c7758068747f84c0bc7de1`, and blob
`2653dc074ed2f646b077240d2a539d6a279c101d`. It has zero remotes, no object
alternates, disabled hooks, one ref, a clean worktree, and passed strict Git
object verification. The retained local package report SHA-256 is
`4e56cca78f19ca2c3aca4e1d3254c00a5cd051a5297091c33d540f2471d78143`;
its sidecar and commit/tree/blob values were independently reconstructed and
matched.

The read-only 10E report binds the accepted 10A report, rolled-back 10B hybrid
lifecycle, rolled-back 10C fixture lifecycle, and the local-only 10D report.
Its SHA-256 is
`041c67bd9cc4fe6af6c611ca57333c60458babb2b61f6e0ca0eb52b152ec3f03`;
its sidecar and linked 10D report hash independently matched. Fresh 10D and
10E focused tests each passed 4/4, including changed-parent, malformed Git
identity, network/side-effect, forged PR, incomplete chain, transmitted
package, and mutated-authority rejection. Fresh full locked/offline Windows
regression passed 188 tests, zero failed, 51 ignored (239 total); frontend
build passed with 30 modules under Vite 6.4.6.

This accepts Phase 10D and 10E only for the documented standalone local Git,
mock PR, and read-only evidence-chain scope. It does not qualify a live GitHub
API, remote push, PR creation, merge, deployment, arbitrary repository commit,
production containment, or general autonomous coding. Both 10B model-only
failures remain rejected. Primary/project repositories and existing refs were
unchanged. No Phase 11 work was started.

### Phase 10E fresh supervised end-to-end smoke (2026-11-26)

A new standalone no-remote Rust repository executed a genuine fixed workflow,
not only evidence replay. Fixed task and plan produced preview proposal
`684d039d458e56b0db7fe4ca19468860b81ccfb907b4402e1e2a6f34267f20dd`.
A deliberately stale digest was rejected with the baseline source hash and
clean status unchanged. The approved transition changed only `src/lib.rs`,
from SHA-256
`18b905eed72dab15341fe197a6828b4949ce56c5eca9db4fa51cc525531af001`
to `a5c591b1d0144e6c5fe3b90991f2eea324a7d0b3c6273e7b89c78005f744447e`.

The first validation filter selected zero tests and is retained as inadequate,
not a pass. The corrected fixed entry point
`cargo test --locked --offline tests::fixed_version_four_regression -- --exact --nocapture`
passed exactly 1/1. Applied-state commit
`e4bb0592f1de1d886acbb3dafbec41b2634eaa6d` has tree
`b1ea7c5f6319ac6ddb7d48164b0cec10cd6fb76b`; its mock PR remained
`not_created` and untransmitted. Restoration commit
`5addf222cad62f49dd417ebd5337c37f31329ab9` returned to baseline tree
`d18aa0c1f56777945b70b0a13c97ba9428295d96` and the exact original source
hash. The repository is clean, has zero remotes, disabled hooks and no shared
object alternate. Independent offline review matched all retained identities
and sidecar. Smoke report SHA-256:
`8aed265c9c52bfab147e9497497df4b017ec073c1b8c7f24e747ea0fa30f7095`.

This qualifies the complete fresh supervised workflow for one fixed benign
synthetic test-only task: plan, preview, exact-digest approval, apply, fixed
validation, local package/mock PR, and exact restoration. Existing negative
unit tests still cover changed parents, network remotes, transmission and
mutated authority. It does not qualify arbitrary model-generated commands,
live GitHub, push, merge, deployment, real-project commits, or general-purpose
autonomous coding. Those remain outside Phase 10's authorized local/mock
acceptance scope.

### Phase 10 final acceptance boundary (2026-11-27)

Phase 10 is complete through 10E for supervised local coding plus the single
owner-approved private-sandbox GitHub workflow. Phase 10A's bounded plan was
accepted. Phase 10B is accepted only through the supervised hybrid lifecycle;
the original AI-only 2/6 result and revised AI-only 5/6 result remain rejected
and are not regraded. Phase 10C qualifies one allowlisted benign assertion
failure with exact validation and restoration. Phase 10D includes both the
local/mock package and the consumed live v2 operation: private sandbox repo ID
`1473234613`, branch `dakzo/phase10d-e355ebf11ebd`, commit
`7da72a29800c8a370626fdbb3de7a978bfc83b69`, tree
`db5bbdb27ddaac719aae112c4ec7f01d4875e690`, only `fixture.txt`, and draft
PR #1. Independent readback verified sandbox `main` remained
`1e6418a5592d20d1425d8e86d8e92594e8b22781`. The live approval is consumed
and must not be replayed.

Fresh final Phase 10E run `14437c5bc64b4f9a93106d075d7e1b16`
rejected a stale digest with zero mutation, applied one exact synthetic test,
passed its fixed offline validation 1/1, packaged local commit
`ec76790f51685b7769db26add0f907926437f974`, kept the simulated PR
untransmitted, and restored the exact baseline tree in rollback commit
`4c398be43f3bd5392c708bb8c0963660171f1eca`. Final locked/offline Windows
regression passed 196 tests with zero failures and 52 ignored; the frontend
production build passed with Vite 6.4.6 and 30 modules.

This acceptance does not claim autonomous real-project coding, production
readiness, unrestricted command execution, arbitrary GitHub operations,
merge, deployment, or Phase 11. Those remain outside the accepted scope.

### Independent acceptance correction (2026-11-27)

The earlier archive is retained as historical demonstration, not current
source proof. Corrected source now loads JSON evidence only with matching
SHA-256 sidecars. Phase 10C repair preview/approval binds verified hybrid
parent bytes, the exact diagnostic, and pre/postimage hashes; a caller-supplied
status or proposal string is insufficient. Phase 10D now verifies real local
commit and tree objects, the sole changed path, exact fixture bytes, patch
digest and PR body digest before a plan can qualify. The historical v2 live
approval is hard-blocked as consumed in the owner executable and was not
replayed.

Phase 10E now reconstructs its chain from verified retained report bytes and
executes a fixed supervised local lifecycle through DAKZO code. Fresh evidence
approval `b99615064810fea1787edcd8d8722712c2236e88b16db30a73ede6dd1943564c`
produced package commit `de861fe80fb4e9ff0b0432119968b16a4fa98bc9`,
passed the exact validation 1/1, kept the simulated PR untransmitted, and
restored exactly in commit `4931d04a0ad5093d081e44beda68aef53e922d4f`.

Corrected regression passed 201 main-binary tests plus one owner-binary test,
with 52 ignored and zero failures. Frontend build passed. Tauri now selects the
main app with an explicit `default-run`. A dedicated fresh synthetic app did
open, but the automation surface could not attach to its WebView window, so the
Phase 9D locked-panel visual acceptance remains outstanding; logs are not used
as substitute visual evidence. The production-shaped live adapter and tested
module remain separate from the legacy owner executable beyond the consumed
approval block, so a future live operation requires further independent source
integration review and a new exact approval.

### Superseding correction closure (2026-11-27)

The standalone `dakzo_phase10d` binary now imports and executes the same
verified-input, transport, durable action-journal and independent-readback
module as the main test surface. Its normal `qualify-preview` and
`qualify-local` commands recompute the operation from real local commit/tree
objects, exact `fixture.txt` bytes, diff bytes, hook and PR body. The trusted
consumption record is keyed by that recomputed operation and remains effective
when the caller changes the evidence-output directory. Fresh operation key
`2627e758885a80089a610b84c203af7849e9a9a1a9242ef74b43fc58da923eca`
completed as `LOCAL_MOCK_VERIFIED` with independently supplied mock readback
and `network_started=0`; replay through a different evidence directory was
rejected. The historical v2 `apply` digest remains permanently rejected before
credential or network access.

Phase 10C now also exposes a direct production connection to the genuine 10B
hybrid reader. That reader reopens the original and revised rejected model
evidence, verified hybrid proposal, validation, rollback, restored manifest
and exact source preimages. Correctly hashed status-only JSON is rejected.
Phase 10E now parses the fixed Cargo output and requires the exact named test
and exactly 1 passed/0 failed/0 filtered; exit zero with zero tests is rejected.
Wrong diff bytes/digest, changed body or hook, stale approval, changed remote
fixture bytes and replay all have direct regressions.

The Phase 9D visual gate is now complete on the supported Windows surface. A
fresh synthetic profile opened the normal Tauri app with controller Connected,
General dispatch Locked, main stop latch SET, zero active leases, zero
unresolved operations, and Controlled editing Phase 9D Not enabled / Locked.
The persistent Emergency stop control was visible. No unrelated window or
credential surface was inspected. The original synthetic databases were then
restored exactly.


