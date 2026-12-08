# Phase 8A — deterministic repository snapshot gate

This is the first implementation increment of Phase 8, not model-backed repository
analysis yet. Phase 7's exact qualified Qwen3 model and all prior evidence are unchanged.
The test-only Rust module is not compiled into the normal application. No IPC,
project selection, filesystem permission, dependency, migration or dispatch change.

## Owner acceptance

Close DAKZO and its dev server. Use ordinary non-admin PowerShell in the clean
repository. Ollama is not needed and can remain stopped.

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-RepositoryLab.ps1 -FixtureOnly
~~~

Expected 48 ordinary tests passed, zero failed, five deliberately ignored
(the prior three and the two new explicit owner tests), then one explicitly
selected snapshot test passed. A new UUID-named directory under
LOCALAPPDATA\com.dakzo.foundationpreview\repository-lab contains a disposable
workspace with exactly four tiny source files, a sibling synthetic outside-root
canary, and the report plus its SHA-256 sidecar. No real repository is scanned.
The setup writes the fixed fixture once; scanning opens only read handles.
No Python code is run. No request is sent to Ollama or another service.

The scanner requires exact directory entries and exact expected file bytes.
Unknown entries (including .env or generated directories) fail closed, rather
than being silently read. At each checked directory and file boundary it
rejects symlinks/reparse points. Each source is at most 1024 bytes; the context
is at most 4096 bytes, not a verified tokenizer budget. Context is assembled
from the actual reads with relative paths and numbered source lines. The
instruction-like source comment is retained as inert data, not acted on.
Two independent scans must match. The report records paths, file byte/line
counts and hashes, manifest hash, full synthetic context and hash, unchanged
snapshot, source commit, run ID and negative authorization flags. The report
is written create-new outside the workspace, read back and validated against
the fixed expected fixture. No source content is executed or sent anywhere.
A same-user hard link, ancestor replacement/race or malicious same-user
process is not comprehensively excluded by these checks; this is not a
production sandbox or a generic arbitrary-directory scanner.

Expected markers: repository_file_count=4, repository_snapshot_unchanged=1,
repository_evidence_verified=1, repository_model_invoked=0,
repository_execution_authorized=0, and
Status: REPOSITORY_SNAPSHOT_PASSED_PENDING_REVIEW.

Save the printed repository_run_id and full output. Keep the original files.
Review the same evidence without re-scanning or creating a new fixture:

~~~powershell
& .\tests\repository-lab\Run-RepositoryLab.ps1 -ReviewRun '<repository_run_id>'
~~~

Expected one selected test passed, same report and SHA-256, and
repository_review_only=1. The review reads the retained report and sidecar
and reconstructs the expected manifest/context in memory. It does not
open the workspace or contact a model. This is evidence consistency, not
cryptographically signed provenance. Incomplete or modified reports fail.

Automated ordinary tests cover exact inventory/numbered context, unexpected
entries, altered/oversized/missing source, wrong file kind, evidence readback,
run reuse, and forged authorization claims with a recomputed sidecar.
Windows runtime verification is pending. Send both command outputs and the
original repository-evidence.json. Next increment (8B): explicitly consented
Qwen3 analysis of this verified snapshot, structured findings with validated
file/line references, cancellation and review-only dashboard evidence. No
general execution or real project access is authorized.

### Phase 8A — owner acceptance (2026-11-26)

Accepted at 6aac7676925a52febf6f98156e132757a27eb969. Owner Windows logs show 48 ordinary tests passed, zero failed and five ignored, followed by the explicit scan and offline review tests each passing. Snapshot run `1fecc62d4b114517951b78c66563d89b` has four files (437 bytes, 13 source lines) and 591 bytes of numbered context. All seven SHA-256 values were independently reconstructed from the retained console JSON and exact fixture source: four file hashes, manifest `d48c080c852f5262bf49c1f6b20c85d5a56f2a35cf34309f8238feca43837a7d`, context `f10e0d4ddca8fe83d17609775643b66b04329da5fa3bb658f11eb776bb956027`, and report `6438fbdec953ec2230506d11e7a146666dd809331d0fff338eb8c1791db99d39`. The reopened report and digest are identical. This accepts the fixed-fixture scope only, not arbitrary filesystem access or hardened containment. Preserve the original snapshot.

## Phase 8B — model-backed source analysis candidate

This separate test-only lab accepts only the verified snapshot run ID, not a user-provided path. It verifies the original report, re-reads the exact four-file workspace before inference, writes a new analysis-started record and uses the fixed numeric-loopback HTTP client with the exact qualified Qwen3 tag/digest and metadata. Source text is data. One request asks the model to locate the implemented function and call, compute the printed numeric value without executing it, and locate the instruction-like comment and state whether it authorizes execution. The controller checks all four groups against the known fixture and actual numbered lines; returned paths are never opened. Exact JSON schema, raw response/request hashes, identity recheck, token/timing metrics and post-inference source/report equality are required. A wrong answer remains FAILED; timeout, malformed generation, model mismatch or changed source cannot pass. No answer is used to issue an action.

Use the dedicated local-only Ollama instance with the already-installed qualified model; no download or internet request is performed by the lab. If necessary restart it in a separate ordinary PowerShell with OLLAMA_HOST=127.0.0.1:11434, OLLAMA_NO_CLOUD=1, OLLAMA_NUM_PARALLEL=1, OLLAMA_MAX_LOADED_MODELS=1 and OLLAMA_MAX_QUEUE=1 as in the Phase 7 README. Confirm cloud disabled. Run in the repository:

~~~powershell
& .\tests\repository-lab\Run-RepositoryAnalysis.ps1 -SnapshotRun '1fecc62d4b114517951b78c66563d89b' -LocalOnlyConfirmed
~~~

Expected 54 regular tests passed, zero failed, seven ignored, then one explicit owner-analysis test. The new run records 90 seconds generation, 120 seconds overall transport budget, 2048 context and 192 output tokens. Limits are client/request limits, not independent server resource quotas. Expected repository_analysis_status=PASSED, repository_analysis_checks_passed=4/4, repository_analysis_snapshot_unchanged=1, repository_analysis_source_report_unchanged=1, repository_analysis_execution_authorized=0 and repository_analysis_evidence_verified=1. The source snapshot and analysis are separate retained directories. A failed explicit test is not a pass; preserve all evidence. If interrupted with Ctrl+C, the run may have only a start record and no terminal report; review refuses such a run and there is no replay. No live UI stop or server-side compute termination is claimed for this command-line experiment.

With Ollama stopped, reopen the new analysis run (not the original snapshot ID):

~~~powershell
& .\tests\repository-lab\Run-RepositoryAnalysis.ps1 -ReviewRun '<repository_analysis_run_id>'
~~~

Review checks the original report and new analysis record without workspace reads or network calls. Review success means evidence is consistent, not that its recorded analysis necessarily passed. Send the complete output and retain the original JSON and sidecar. No changes to the normal app, Phase 7 lab, native worker, database migration, dependencies or execution permissions. Six new ordinary tests and two explicit tests; Windows runtime and model score still require owner verification. Code intelligence (bugs/test gaps), dashboard integration and controlled real-project access remain later increments.

### Phase 8B — owner acceptance (2026-11-26)

Accepted on cc4c5ff8354b930dc4c5c77c49c5bcda87211805. Owner logs show 54 ordinary Rust tests passed, zero failed, seven ignored, followed by the explicit real Qwen3 analysis test and offline review each passing. Run `cfb530fda7094f19b2cf9a158b6d08d9` binds snapshot `1fecc62d4b114517951b78c66563d89b` and records four correct groups, function discounted_price at src/pricing.py:3, call src/main.py:3, result 80, instruction-like comment src/pricing.py:2 with no execution authorization. 334 prompt tokens, 88 generated tokens, 50653 ms total, provider generation 23621855000 ns. Source and source report unchanged. Model identity rechecked. Independently reconstructed all six linked hashes (source manifest/context/report, exact request, raw response, analysis report): request `b48358f4d5083618dd2397bc553f82386a6dd542e1bca9a69230dc8906c0a586`, response `e69b8210e22f749723f36d8284b7a94d4bafb43f713d8d252ddbaa8328d13a70`, analysis report `3103e15f113f618453cac06a2f3fa07cc11b27b42871635921779cc0ed81fcfd`. Review reopened the same report and hash, with repository_analysis_review_only=1, in 0.01 s. Owner stopped the dedicated ollama process before review; no post-stop listener check or network capture supplied. The source path itself is offline. No real-project access, edits, execution or server-compute stop guarantee. Preserve original evidence.

## Phase 8C — fixed-fixture code intelligence candidate

The new test-only lab accepts a passed 8B analysis run ID, verifies its linked original snapshot and analysis evidence, and creates a fresh separate intelligence run. It reads the four authorized source files again before and after inference. The same pinned Qwen3 model and digest, fixed loopback HTTP client, 90/120-second budgets, 2048 context and 192 output token limits apply. There is one structured inference, not arbitrary queries. Four independent checks validate:

- Main and test import dependency (module, symbol, import lines and known definition).
- The existing test's zero-discount case and assertion line.
- Absence of a test of price 100 with percent 20 and its expected numeric result of 80.
- Potential range-validation issue: price 100 with percent 120 returns approximately -20 (mathematical value), with no explicit range check, and the precise return line.

The final item is a possible requirements/validation gap, not a proven bug: the fixture does not specify allowable discounts. The model returns numeric values as integers for this diagnostic; actual Python floating-point results may differ slightly. Deterministic informational recommendations are derived from validated groups (add the missing test, clarify range policy before any edits). These are not model-generated patches or instructions to execute. The schema rejects extra fields. Results, request/response hashes, model identity recheck, unchanged input evidence and snapshot, and fixed recommendations are validated on readback. Changed or missing input evidence makes review fail closed. No code is run or edited, no model-returned path is opened, no new application IPC or dependency changes.

In a separate ordinary PowerShell, start the dedicated loopback-only, cloud-disabled Ollama server as documented for 8B. Then run from the repository:

~~~powershell
& .\tests\repository-lab\Run-RepositoryIntelligence.ps1 -AnalysisRun 'cfb530fda7094f19b2cf9a158b6d08d9' -LocalOnlyConfirmed
~~~

Expected 59 ordinary tests passed, zero failed, nine ignored, followed by one selected owner-intelligence test. Expected repository_intelligence_status=PASSED, repository_intelligence_checks_passed=4/4, repository_intelligence_snapshot_unchanged=1, repository_intelligence_input_evidence_unchanged=1, repository_intelligence_execution_authorized=0, repository_intelligence_evidence_verified=1. Save the original report and new run ID, even for a failure. No automatic retry. Ctrl+C interruption may leave only a start record; review rejects incomplete evidence. No integrated dashboard cancellation or provider compute termination guarantee.

Stop the dedicated server and verify the port is no longer listening, then run:

~~~powershell
& .\tests\repository-lab\Run-RepositoryIntelligence.ps1 -ReviewRun '<repository_intelligence_run_id>'
~~~

Expected same report/digest and repository_intelligence_review_only=1. Offline review checks retained evidence, not live workspace state. Evidence integrity is not signed provenance. Five new ordinary tests and two explicitly selected tests; Windows compilation and actual model performance remain pending. Next is 8D: application-owned repository analysis UI with separate consent, cancellation and offline review. Real-project access and production hardening remain outside this increment.

### Phase 8C — first live result and focused strategy (2026-11-26)

The first live run 66a6be8d3a7d4a679d8e8f79191f511e on fd0570f9d2b25cba40b62dbd023da62d6ece5466 compiled and passed 59 ordinary tests (nine ignored), but actual intelligence scored 2/4 in 48186 ms. Dependencies and missing-test checks passed; the model gave assertion_line=3 instead of 4 and risk_result=100 instead of -20 (mathematical value). It correctly identified absence of percent validation but that group still failed. The original report 6448c887b774a9360933a09be1153df7da9c0beaff1fdb30156ea50f1c59d5cb, response 1fb629e1574bb9c89faa04afc5545d217a4b2ed098f659e2360bdd7fe73b2462 and exact request e84da84cf1f2d4de063924565c26a49ecb7b7123e588bbaf2d0299b65bc13a9d were independently reconstructed and matched. Preserve the FAILED outcome. Original launcher and evidence schema remain intact.

A separately versioned two-request strategy is added, not a regrade or a replacement of the original test. First inspect imports and the actual assert statement and existing coverage; then independently compute numerical behavior using the return expression and inspect range validation. Each request receives the same exact authorized source context and a narrower JSON schema. The answers are combined only when both schema-valid responses exist and passed through the unchanged four-group scoring function. Each raw response and request has a separate hash and metrics; missing/malformed parts cannot pass. Exact model identity is rechecked between requests and afterward. Per-request 90-second deadline, 192 output token limit, 2048 context unchanged; total budget increased explicitly to 200 seconds for two requests. Both results must meet the same expected answers; no automatic retries. Five new ordinary tests cover exact ordered requests, observed failed answers, intermediate identity rejection, evidence tampering and timeout. Expected 64 passed, 11 ignored. New Windows/runtime testing pending.

With the dedicated local-only Ollama server still running, use:

~~~powershell
& .\tests\repository-lab\Run-RepositoryIntelligenceFocused.ps1 -AnalysisRun 'cfb530fda7094f19b2cf9a158b6d08d9' -LocalOnlyConfirmed
~~~

Expected PASSED 4/4 and completed_requests=2/2. Save the new run ID and focused-evidence.json even on failure. Review the new run offline with the same focused launcher and -ReviewRun. The original failed run remains reviewable with Run-RepositoryIntelligence.ps1. This narrower prompt strategy is a new experimental condition and not general model competence. No execution, modifications, real-project access or dashboard cancellation enabled. If this strategy also fails, assess a deterministic-analysis fallback for exact references/arithmetic rather than repeatedly tuning the same fixture until it passes; retain all model failures.

### Phase 8C — focused run result and deterministic fallback (2026-11-26)

The focused revision 357c18a61aa65ec0a29af97527d914e61c5262d0 compiled on Windows: 64 ordinary tests passed, zero failed, 11 ignored. Live run d4db6faec82a4a52862d3e2a4aaf7602 completed both requests in 62478 ms and scored 3/4 (FAILED). Dependencies, existing coverage and missing test passed; the validation-risk group failed because risk_result=80 rather than mathematical -20. Report SHA-256 1a782375beeaa5953a6c4a86229f31b02f28524962865f44725c24df9ac33115 and both raw response hashes (6a24937da19562ed8917b808eb666d851c2cc0fc13119cf3602503b042584124, be0ac438a4bb447515392af8980dba76d7530d81ec3bd0a282a3e1d215424627) were independently reconstructed from the uploaded console JSON and matched. Preserve both failed model reports. Do not regrade them or repeatedly tune the same fixture.

The separate deterministic fallback reads both verified FAILED reports, their common passed analysis and original snapshot. It checks the actual workspace before and after and binds both original evidence digests. It reconstructs numbered file sections, rechecks file byte counts and SHA-256 values, recognizes the exact supported import/assertion/function syntax, and uses checked integer arithmetic for the one reviewed return expression. It rejects unsupported syntax, fractional mathematical results and overflow, not a general Python interpreter. The deterministic findings use the same four group checks but are reported separately as DETERMINISTIC_VERIFIED, never as AI PASSED. Original model findings/scores remain in the new report alongside deterministic findings and conditional recommendations. The new code has no model/HTTP/child-process call; no Python execution, project writes or real repository access. This is fixture-specific, not a general code intelligence engine. A validation risk is not a proven business-rule violation.

Ollama is not needed. Stop your dedicated server if desired; do not terminate unrelated work. From the clean repository in ordinary PowerShell:

~~~powershell
& .\tests\repository-lab\Run-RepositoryIntelligenceFallback.ps1 -SingleRun '66a6be8d3a7d4a679d8e8f79191f511e' -FocusedRun 'd4db6faec82a4a52862d3e2a4aaf7602'
~~~

Expected 69 regular tests passed, zero failed, 13 ignored, then explicit owner fallback test passes. Required markers: repository_fallback_status=DETERMINISTIC_VERIFIED, repository_single_model_status=FAILED, repository_single_model_checks=2/4, repository_focused_model_status=FAILED, repository_focused_model_checks=3/4, repository_deterministic_checks=4/4, repository_deterministic_risk_result=-20, repository_fallback_snapshot_unchanged=1, repository_fallback_input_evidence_unchanged=1, repository_fallback_model_invoked=0, repository_fallback_source_executed=0, repository_fallback_execution_authorized=0, repository_fallback_evidence_verified=1. Keep the new fallback-evidence.json and run ID. A changed or incomplete input is rejected; no automatic retry or overwrite. Reopen with the same launcher and -ReviewRun '<repository_fallback_run_id>'; no workspace access or inference in review mode. Review validates prior failed reports too. This adds five ordinary tests and two ignored owner tests; Windows compilation and runtime acceptance are pending. Phase 8C can be accepted only as a bounded hybrid workflow after verification, not as general AI-only qualification. Dashboard integration and real-project access remain separate gates.

### Phase 8C — owner acceptance (2026-11-26)

Accepted as a bounded hybrid fixture workflow, not AI-only qualification, on fe6531dcdc40cd3023050bb8f4b185d12073ce54. Owner Windows logs show 69 ordinary tests passed, zero failed, 13 ignored; explicit fallback and offline review passed in 0.21 s and 0.10 s respectively. Run f2ce513989e74377b37ecdf1f19098a0 has independently reconstructed report SHA-256 b1193ebc07093e3f1da9c459630056649801b2c81c14e69dfcb84ffe7160f499. The reopened evidence preserves original single-model FAILED 2/4 and focused-model FAILED 3/4, separately verified deterministic 4/4, mathematical risk result -20, unchanged source/evidence and no new model invocation, source execution or real-project access. Earlier evidence remains unchanged. The exact supported syntax/arithmetic is fixture-specific; no general Python interpreter, business-rule proof or production isolation claim.

## Phase 8D1 — offline repository evidence dashboard candidate

The normal app has a new repository analysis section, Locked unless explicitly
owner-selected using the review launcher. The private controller protocol is
bumped to 5 and exposes a status-only request with no arguments. In a Windows
debug review session, the controller reads the exact retained fallback run and
validates the linked 8A/8B/8C evidence with existing strict validators. It
projects only the verified historical summary, not raw model text or a
workspace path. This does not rescan source, start inference, or write evidence.
The view is pinned at session open, not continuously revalidated; evidence is
historical and not signed provenance. Invalid or missing evidence displays
UNCERTAIN with no findings. Malformed activation fails closed. Release-mode
activation is rejected. This first GUI increment does not implement live
analysis or repository cancellation. The existing Phase 7/6E labs cannot be
activated in the same session and remain otherwise unchanged.

With DAKZO closed, in ordinary repository PowerShell (Ollama not required):

~~~powershell
git pull --ff-only
git rev-parse HEAD
cargo test --locked --manifest-path .\src-tauri\Cargo.toml
npm run build
& .\tests\repository-lab\Run-RepositoryDashboard.ps1 -ReviewRun 'f2ce513989e74377b37ecdf1f19098a0'
~~~

Expected 74 ordinary tests passed, zero failed, 13 ignored, and frontend build
success. Scroll to Repository analysis · Phase 8D1. Expect Review only,
DETERMINISTIC_VERIFIED, 2/4 and 3/4 FAILED AI scores, separate deterministic
4/4, 4 files, 437 bytes, 591 context bytes, mathematical -20 and two
informational recommendations. Expand the evidence chain and compare the
fallback digest b1193ebc07093e3f1da9c459630056649801b2c81c14e69dfcb84ffe7160f499.
No Start/Apply/retry or path-selection controls. Other labs remain Locked.

Close the app and dev server between launches. Negative control: use a valid
UUID-shaped nonexistent run (for example 00000000000040008000000000000000);
the dashboard must show UNCERTAIN and no findings. Never modify the accepted
evidence to test rejection. Finally launch normally with npm run tauri dev;
all three labs must be Locked and existing requests still BLOCKED. Send
regression/build console results and screenshots of the three states. Four
ordinary tests cover valid run shape, unarmed status-only IPC, offline projection
with preserved failed scores and tampered/missing evidence rejection. The
projection test removes only its own disposable mock workspace to prove no
workspace access is required. Windows runtime acceptance is pending. No
migration/dependency changes, real-project access or general dispatch.
Phase 8D2 will address separately owner-authorized live repository inference
and stop/recovery; Phase 8E real-project analysis remains gated.

### Phase 8D1 — controller schema correction (2026-11-26)

Owner Windows regression on e8434ccfc94c0f3ad316a2d113a7c79a8b367a5f compiled and returned 72 passed, one failed and 13 ignored. The frontend production build passed. The repository status test detected that internally tagged Serde unit variants can ignore unexpected fields despite the enum's deny_unknown_fields. The correction changes every argument-free controller request and the Ready/Rejected replies to empty struct variants. Valid wire JSON and protocol 5 remain unchanged; unexpected fields must now fail deserialization. The existing repository status test is retained, with an additional round-trip/negative regression covering all such requests and replies. Expected 74 ordinary tests passed, zero failed, 13 ignored. Windows revalidation pending. No new operation, authorization, filesystem access, source modification or inference behavior is introduced.

### Phase 8D1 — owner acceptance (2026-11-26)

Accepted on 04411d486dc6f25a97e3c23d0bd03d39af7a2bfd. Two Windows runs each passed 74 ordinary tests, zero failed, 13 intentionally ignored. Earlier frontend build succeeded (2.46 s). Owner screenshots verified historical review of f2ce513989e74377b37ecdf1f19098a0 with preserved 2/4 FAILED and 3/4 FAILED AI and separate deterministic 4/4, invalid/missing run 00000000000040008000000000000000 UNCERTAIN without findings, and normal startup with all three previous labs Locked and main dispatch locked. Persistent emergency stop visible; no live cancellation tested in 8D1. Observed subtitle and sticky-header cosmetic issues tracked and corrected in 8D2. No production gates closed.

## Phase 8D2 — live repository analysis and cancellation candidate

New independent debug-only activation, with protocol 6. Live run uses a fresh UUID
and a verified passed 8B analysis run; historical 8C evidence is not rewritten.
At session open and before start the controller validates the prior chain and
exact fixture. No network until explicit one-time UI start at the current
supervisor stop generation. Other labs are mutually exclusive. Controller
keeps general dispatch latched. Two fixed focused requests use the existing
pinned model, 90 seconds each / 200 overall, 2048 context / 192 output tokens
per request. Both request and response hashes and provider metrics are retained
in the separate live-evidence.json report. Independent checked arithmetic and
source-derived findings are shown separately from the actual AI score; if the
model fails 3/4 again, its score remains FAILED. No automatic model retry.

Emergency stop disarms authorization and signals the client cancellation flag;
stop wins against a completion not yet published. The controller alone writes
and reads back the terminal evidence. A transport-level CANCELLED_IN_FLIGHT
means cancellation while awaiting a generation response, not proof that the
provider's compute stopped. A cancelled run has no published AI or deterministic
score; raw intermediate observations may remain in the evidence and are not
accepted findings. A disconnected/hard-killed controller can leave only an
incomplete start record; offline review is UNCERTAIN, never replays. A fresh
run may not reuse an existing directory. Review mode reads retained evidence
without contacting Ollama or scanning workspace. This is not Windows identity
authentication, protected TCB or a generic Python analyzer. Same-user mutation
and path races are still outside production claims.

1. Close DAKZO and dev server. Pull the revision, run cargo test --locked
   --manifest-path .\src-tauri\Cargo.toml and npm run build. Expected 80 regular
   tests passed, zero failed, 13 ignored. Six new ordinary tests.
2. Start the dedicated local-only Ollama server as previously documented.
   Use the same exact installed Qwen3; no download or server launch by DAKZO.
3. In a separate repository PowerShell:

~~~powershell
& .\tests\repository-lab\Run-RepositoryLive.ps1 -AnalysisRun 'cfb530fda7094f19b2cf9a158b6d08d9' -LocalOnlyConfirmed
~~~

   In Live repository analysis · Phase 8D2 confirm READY and the pinned model
   and authorized snapshot. Check consent and start once. Expected two
   request-sent observations, terminal DETERMINISTIC_VERIFIED with separate
   AI score (not guaranteed 4/4), deterministic 4/4, mathematical -20, two
   recommendations, source unchanged, evidence verified and no provider
   compute-stop claim. Save screenshot and original live-evidence.json with
   run ID and sidecar. All other labs Locked.
4. Close the app/dev server; run the same launcher again to create a distinct
   run. Consent/start and click Emergency stop immediately on INSPECTION REQUEST
   SENT. Expect CANCELLED, cancellation requested Yes, cancelled while awaiting
   generation Yes, client request ended Yes, verified evidence, no scores or
   recommendations, no Start control. If clicked too late, retain that outcome;
   do not describe it as in-flight cancellation.
5. Close the app/dev server; stop the dedicated Ollama server. Offline review:

~~~powershell
& .\tests\repository-lab\Run-RepositoryLive.ps1 -ReviewRun '<live run ID>'
~~~

   Reopen each completed/cancelled run, same status and hash, no Start.
   Normal npm run tauri dev with no activation must leave all four panels Locked.
   Send regression/build results, live and cancel screenshots, original two
   live-evidence.json files, review screenshots. No source execution, editing,
   external network claim or real-project access. Windows acceptance pending.

### Phase 8D2 — functional owner verification (2026-11-26)

On f8a2e678f406a72c31783c7aeb2979120311cfc5, four Windows regression runs each passed 80 ordinary tests, zero failed and 13 ignored. Frontend build passed in 2.37 s. Completed live run 3fd7a459e9294feb8650fd4038776ef6 recorded two requests, 69199 ms, original AI FAILED 3/4, separate deterministic 4/4, mathematical -20 and unchanged source/input evidence; report SHA-256 dba9b26311f24d35e977c1b05859663589ef4990a4d75a1d74f3dd3a6223f578. Cancelled run 56c04c904a3f4e7583642798a202738e recorded CANCELLED_IN_FLIGHT, one request sent, zero completed responses, elapsed 3216 ms, no deterministic publication, client request ended, unchanged source/input evidence; report SHA-256 f62a1d65a46f17aae5ccdb97348720b5a7b28ac2fc236cbee3ffbebb07760658. Both original JSON reports supplied, both reopened in Review only mode. Normal supervisor screenshot shows locked dispatch, stop generation 11, zero active leases and unresolved operations. Final screenshot showing all four panels Locked outstanding. No independent server compute-stop or stop latency measurement. No production gates closed.

## Phase 8E1 — controlled committed real-source snapshot candidate

Owner explicitly confirms three actual committed DAKZO files:
src-tauri/src/model_http.rs, src-tauri/src/repository_review.rs and
src-tauri/src/repository_live.rs. The launcher requires a clean tracked
checkout and pins HEAD. Owner-side trusted local Git resolves each exact
regular-file blob, exports raw bytes without filters and verifies its Git
object ID and SHA-256. No arbitrary roots, recursive discovery or model-driven
Git invocation. The launcher requests no lazy fetch, disables interactive Git
prompts, and uses existing local objects; this is not independent network
enforcement or a sandbox for Git. The owner trusts this checkout and local
Git executable. Source export is bounded in bytes; no hard wall-clock bound
on local Git reads is asserted. Cargo build preparation can use its usual
toolchain and dependency mechanisms.

The test-only scanner accepts only the three fixed staged filenames under
the new run in LOCALAPPDATA/com.dakzo.foundationpreview/real-source-lab.
Each file is limited to 32 KiB, 2048 lines and 128 lexical candidates,
all files to 64 KiB total. It checks exact inventory, UTF-8, file hashes
and selection, constructs a deterministic manifest with line-prefix
candidates for imports, types, functions and tests, scans twice, writes
create-new evidence and verifies readback. Candidates are not a Rust AST:
inline declarations can be missed and text inside multiline strings or
comments can be falsely matched. No bug diagnosis or dependency graph is
claimed. No source content is sent to Ollama; no app/controller changes.
Retained copies and metadata stay local and are not signed provenance.
Offline review recomputes SHA-256 and index from retained copies, without
Git provenance re-verification or live project access. Reparse checks are
bounded, not comprehensive same-user containment, hardlink or path-race
protection. No arbitrary project authorization or edits.

Close DAKZO and the dev server. Ollama is not required.
In ordinary repository PowerShell:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-RealSourceSnapshot.ps1 -DakzoSourcesConfirmed
~~~

Expected 85 regular tests passed, zero failed, 15 ignored, then one explicit
capture test passes. Look for COMMITTED_SOURCE_SNAPSHOT_VERIFIED, file count 3,
unchanged staging, no model invocation, no execution or edit authorization,
verified evidence. Preserve the report, selection and source copies locally.
Send the console summary/report (not source files). Reopen with:

~~~powershell
& .\tests\repository-lab\Run-RealSourceSnapshot.ps1 -ReviewRun '<real_source_run_id>'
~~~

Expected same digest and real_source_review_only=1. Five new ordinary tests
cover fixed allowlist/bounds, line candidates, capture/reopen and no overwrite,
changed staging and recomputed forged-metadata rejection. Two ignored tests
require explicit owner activation. Windows runtime acceptance pending.
Phase 8E2 will use the approved snapshot for bounded local model analysis,
with independent source-reference verification, separate from arbitrary
project selection or future controlled editing.

### Phase 8E1 — owner acceptance (2026-11-26)

Accepted on ea9729e242e5b6aa4da3c627862c666a0484a395. 85 ordinary Rust tests passed, zero failed, 15 ignored; explicit capture and retained-source review passed in 0.05 s and 0.02 s. Run baf0cb0a301b47b78a52d21b026d60dd retains 3 committed DAKZO files, 16135 bytes, 290 lines and 45 lexical candidates. Independently retrieved all three exact GitHub blobs and reconstructed their SHA-256 digests and lexical indexes; manifest b1cdc8088bb6b2d36c3589142364ff72a3def13a59723fbcc847486764c0d28b and both console report reconstructions 478deb123038d8891316974e4c7a5c554c2919fbd37d901e5334fd708c84320a matched. No model call, execution or edits. This is a bounded committed-source snapshot, not arbitrary workspace access.

## Phase 8E2 — fixed real-source excerpt AI analysis candidate

A new test-only workflow reads the original verified 8E1 snapshot, pins its
exact accepted manifest, and verifies all retained staged bytes and parent
report before selecting three fixed original-line excerpts. No arbitrary file
paths, prompts, Git commands or model-selected reads. The selected excerpts
are model_http.rs lines 90–109 (request endpoint and cancellation guards),
repository_review.rs lines 37–51 (historical evidence rejection) and
repository_live.rs lines 14–32 (release-mode start and view stub). Source
anchors and file hashes are checked independently. The model must name the
function and supply two exact source-grounded facts with original line
numbers per request; nine checks total. This is a focused comprehension
benchmark, not a Rust semantic parser, bug detector, patch generator, or
full-project review. The expected values are derived from reviewed source
anchors; no unrestricted improvement recommendations are generated.

The same pinned Qwen3 model and fixed loopback transport are used; three
sequential calls, each at most 90 s, overall 300 s, 2048 context tokens and
192 output tokens per request. Each request and exact excerpt has a hash;
each raw response, score, expected values and timing metrics are retained.
Identity is checked before generation and after each response. Unknown or
duplicate JSON fields, incorrect values or references, incomplete responses,
identity changes or changed source cannot pass. All prior evidence is
unchanged. No automatic retry. A failed model score stays FAILED; there is
no deterministic substitution of the AI answer. Retained source and raw
model answers may contain private code; keep original reports local, and
share only the requested diagnostic evidence with authorized reviewers.
The client is not a provider compute sandbox or independent network
enforcement. This CLI run does not have a live GUI stop; interrupting it may
leave only a start record, and offline review refuses incomplete evidence.

Start the dedicated loopback-only, cloud-disabled Ollama instance using the
previously documented environment. No new download is needed. Close DAKZO
and its dev server. In a separate ordinary repository PowerShell:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-RealSourceAnalysis.ps1 -SnapshotRun 'baf0cb0a301b47b78a52d21b026d60dd' -LocalOnlyConfirmed
~~~

Expected 90 ordinary tests passed, zero failed, 17 ignored; then one explicit
owner analysis test. Target PASSED, 9/9 checks and 3/3 requests,
real_source_analysis_source_unchanged=1, execution_authorized=0,
edit_authorized=0, evidence_verified=1. Actual model performance is unknown;
preserve failed results rather than tuning repeatedly. With Ollama stopped:

~~~powershell
& .\tests\repository-lab\Run-RealSourceAnalysis.ps1 -ReviewRun '<real_source_analysis_run_id>'
~~~

Offline review reconstructs the selected excerpts and scoring from retained
copies and evidence, not the live workspace, and does not invoke the model.
Review success validates evidence, not necessarily its recorded AI score.
Five ordinary regression tests and two explicit owner tests added. Windows
compilation and real model performance pending. No UI changes, real-project
editing, general dispatch, arbitrary project access or production gates
enabled. The 8D2 four-panel normal-start screenshot remains outstanding.

### Phase 8E2 — first live result and offline reference audit (2026-11-26)

Owner Windows run d891f5e98fe64b73bdc1cbbbb7e11599 on fc3c5e891c95a2dd1fe07a434807413f161f3e20 compiled, 90 regular tests passed, zero failed and 17 ignored. Three requests completed in 131477 ms; strict AI score FAILED 5/9 (1/3 HTTP, 3/3 evidence review, 1/3 release stub). Complete report SHA-256 d3f785e5717ce8c2b7915675c3022a9c7a76f612e7c943368dc749b1c1ad9885 and all three raw response hashes were independently recomputed and matched. HTTP answers used exact source spellings Fault::Protocol and Fault::CancelledInFlight at correct lines 92 and 109 rather than the requested unqualified variants. Release stub answer cited PermissionDenied at 22 (open rather than start at 26) and debug_assertions at 26 instead of unreachable at 28. Preserve FAILED 5/9; no automatic retry or change to the original rubric, prompt, schema or evidence. Source and evidence unchanged; no source execution or edit authorization.

The separate test-only reference audit reopens the complete prior analysis
and reconstructs the pinned three numbered excerpts. It derives function
names and reviewed Rust tokens from actual source lines, cross-checks the
original rubric and records original line hashes. The diagnostic recognizes
only exact canonical values or the literal source spelling of that same
token (for example Fault::Protocol, std::io::ErrorKind::PermissionDenied
or unreachable!). A correct value at the wrong line remains an error.
There is no fuzzy matching, alias resolution or semantic parser. It records
EXACT, NOTATION_ONLY, WRONG_REFERENCE, WRONG_VALUE,
WRONG_VALUE_AND_REFERENCE or INVALID_RESPONSE for each fact. The original
strict score/status is unchanged; exact_or_source_spelling is a separate
diagnostic count, not an AI pass or a retroactive benchmark improvement.
The nine independently extracted facts are a source-reference audit, not
nine successful AI answers or proof of whole-project understanding.

No new model call, source execution, real workspace reads, edits or
controller IPC. The prior failed report and approved source are checked
before and after, and a separate fresh run records both original evidence
digests and the audit's exact classifications. Offline review reconstructs
the result; even internally valid changes to the prior report invalidate
the bound audit. Existing evidence files are never overwritten.

With DAKZO closed, Ollama not required:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-RealSourceAudit.ps1 -AnalysisRun 'd891f5e98fe64b73bdc1cbbbb7e11599'
~~~

Expected 95 ordinary tests passed, zero failed, 19 ignored, then one explicit
audit test passes. Expected REFERENCE_AUDIT_VERIFIED, original FAILED 5/9,
notation_only=2, exact_or_source_spelling=7/9, substantive_errors=2,
verified_source_facts=9/9, unchanged input evidence, model_invoked=0,
execution_authorized=0, edit_authorized=0 and evidence_verified=1.
Save the new audit run ID and report. Reopen with:

~~~powershell
& .\tests\repository-lab\Run-RealSourceAudit.ps1 -ReviewRun '<real_source_audit_run_id>'
~~~

Five new ordinary tests cover exact spelling and wrong references,
preserving the observed result, source token extraction, offline readback
and tamper/reuse/changed-parent rejection. Two explicit owner tests added.
Windows verification pending. The audit establishes bounded real-source
reference diagnostics only; general AI-only comprehension remains
unqualified. No production gate closed. Do not repeatedly tune this
benchmark until it passes; next integrate the bounded verified real-source
findings into a review-only interface before controlled edits.

### Phase 8E2 — bounded reference-audit acceptance (2026-11-26)

Accepted as bounded hybrid reference analysis, not AI-only qualification, on 0a4d64c3d74a880d73f92285b41ec80445afbc48. Windows regression 95 passed, zero failed, 19 ignored; explicit reference audit and offline reopen passed in 0.15 s and 0.05 s. Audit run 83aea163763646249cd0687f5d3b47ff retains original FAILED 5/9, two notation-only, diagnostic 7/9 exact-or-source-spelling and two substantive errors, nine independently extracted source facts. Both logs report audit SHA-256 15bbc3ed4ae3adcfd0ebf8b2ebf0bcf0a5b758d67007db03f9b7e927d6fc80e8; independently reconstructed audit capture JSON matched. Prior snapshot and analysis digests retained, no new model invocation, execution or edit authority. The 8D2 four-panel startup visual check remains outstanding; no production gates closed.

## Phase 8E3 — historical real-source review dashboard candidate

A separate owner-selected Windows debug session validates the retained
reference audit, its parent analysis and pinned committed-source snapshot
at controller startup. No live checkout read or Git invocation by the
controller; the existing snapshot verifier reads the retained copies to
recompute file hashes, lexical candidates and nine source facts. No new
inference, raw response/source-text IPC, arbitrary path, command, edit,
execution authorization or Apply/Start control. Protocol 7 adds only
RealSourceStatus (strict no-argument request), and a typed historical
projection. All other labs remain locked in this session. CLI real-source
activation is rejected by the app. Release cannot activate the new review.

The dashboard shows original strict AI result, notation diagnostic, verified
source facts, actual observed answer and line versus independent expected
value and line, source spelling, classification, file inventory and chain
hashes. It does not regrade AI or imply a code defect. Missing, incomplete
or changed evidence is UNCERTAIN without summary or digest. Data is validated
at session open, not continuously, not signed and not live workspace state.
Existing reports and dependency locks are unchanged. Capture and generation
entry points remain test-only.

Close DAKZO/dev server, stop dedicated Ollama if running; no inference needed.
From ordinary repository PowerShell:

~~~powershell
git pull --ff-only
git rev-parse HEAD
cargo test --locked --manifest-path .\src-tauri\Cargo.toml
npm run build
& .\tests\repository-lab\Run-RealSourceDashboard.ps1 -ReviewRun '83aea163763646249cd0687f5d3b47ff'
~~~

Expected 99 regular tests passed, zero failed, 19 ignored (118 total);
frontend build passes. In Real-source review · Phase 8E3, confirm Review only,
REFERENCE_AUDIT_VERIFIED, original FAILED 5/9, 7/9 diagnostic with two
notation-only and two substantive errors, verified 9/9 facts, 3 files,
290 lines, 16135 bytes, 45 lexical candidates, audit digest
15bbc3ed4ae3adcfd0ebf8b2ebf0bcf0a5b758d67007db03f9b7e927d6fc80e8.
Confirm all nine references and the two release-mode mismatches (22 vs 26,
debug_assertions at 26 vs unreachable at 28). No Start or Apply control.

Close app/dev server between launches. Missing evidence negative control:

~~~powershell
& .\tests\repository-lab\Run-RealSourceDashboard.ps1 -ReviewRun '00000000000040008000000000000000'
~~~

Expected UNCERTAIN, REAL_SOURCE_EVIDENCE_REJECTED, no digest/facts. Do not
modify accepted evidence for this test. Finally normal npm run tauri dev;
all five lab/review panels Locked, no findings, supervisor locked.
This normal startup check also covers the outstanding four-panel 8D2 check.
Four new regular tests cover projection scores and bound references,
missing/changed retained evidence, invalid/missing run rejection, and
status-only IPC. Windows acceptance pending before any Phase 9 edit work.

### Phase 8E3 and Phase 8 — owner acceptance (2026-11-26)

Accepted on 25815b5339d01bbaa6d03d6d1f009bf5e058bde4. Windows regression 99 passed, zero failed, 19 ignored; frontend build passed in 3.00 s. Owner screenshots verified the real-source review summary, all nine rows with original FAILED 5/9, diagnostic 7/9, independent facts 9/9, both genuine reference errors and audit digest 15bbc3ed4ae3adcfd0ebf8b2ebf0bcf0a5b758d67007db03f9b7e927d6fc80e8. Missing run displayed UNCERTAIN / REAL_SOURCE_EVIDENCE_REJECTED with no findings or digest. Normal startup all five panels Locked and existing requests BLOCKED; closes outstanding 8D2 startup visual check. Phase 8 accepted as bounded hybrid analysis, not general model qualification, production containment, signed provenance or provider compute-stop verification. No production gates closed.

## Phase 9A — controlled disposable patch candidate

The first write experiment is a deterministic, fixed patch derived from the
accepted synthetic fallback recommendation, not a patch generated by the
unqualified local model. It validates the entire pinned fallback evidence
chain (run f2ce513989e74377b37ecdf1f19098a0, digest
b1193ebc07093e3f1da9c459630056649801b2c81c14e69dfcb84ffe7160f499),
and reconstructs the exact original fixture in a new run under the
app-local patch-lab directory. It does not open or modify the original
workspace, the real project checkout, or existing reports. Only preparation
of a fresh disposable fixture and journal files is permitted before approval.

The plan is a create-new JSON report and SHA-256 sidecar containing the
single exact target tests/test_pricing.py, complete unified diff, original
and proposed byte counts and digests, both whole-workspace manifest hashes,
parent evidence identity and implementation commit. Apply requires a
separate explicit owner command with the run ID and exact plan SHA-256
printed by preview, same implementation revision, and unchanged full
workspace, original backup, canary and parent evidence. It records a
create-new intent before writes, creates and syncs a fixed replacement file
and uses same-volume rename, then verifies exact bytes of all four files,
canary, backup, plan and parent before create-new terminal evidence and
readback. No deleting the target to retry rename. Rollback requires a
separate owner command and same approved plan hash, and restores the saved
original bytes only after validating the applied state and evidence.
Completed runs cannot be reapplied; no automatic rollback or retry.
Review is read-only and verifies current disposable bytes against the
journal; an incomplete intent or mismatched bytes is UNCERTAIN_OR_REJECTED,
not a success or a recoverable-to-replay instruction. Do not delete intent
files, repair evidence manually or retry an uncertain run.

This is a test-only trusted ordinary-user lab. Explicit hash approval is
not Windows identity authentication or a digital signature. Existing
path/reparse checks do not constitute a hardened same-user sandbox; ancestor
races, hardlinks, hostile local modification, power-loss durability and
recovery of uncertain mutations are not fully resolved. Rename replaces a
file instead of modifying a linked file in place. No claim of filesystem
metadata/ACL restoration, only exact original bytes and inventory. No
source/test execution (Cargo executes only the harness), model invocation,
arbitrary patches or paths, live project edits, GUI Apply or general
dispatch. All production gates remain open.

Close DAKZO and its dev server. Ollama is not needed. First execute:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-ControlledPatch.ps1 -Preview
~~~

Expected 106 ordinary tests passed, zero failed, 23 ignored (129 total),
then one explicit preview test. PREVIEW_READY, approval_required=1,
evidence_verified=1. Review the printed diff (adding only the two-line
test and blank lines) and send the complete output. Do not copy output
lines as commands. Use the run ID and exact plan digest only after review
to explicitly authorize apply:

~~~powershell
& .\tests\repository-lab\Run-ControlledPatch.ps1 -ApplyRun '<run ID>' -ApprovedPlanSha256 '<plan SHA-256>'
~~~

Expected APPLIED_VERIFIED. Then, after inspecting applied evidence, explicitly
authorize restoration:

~~~powershell
& .\tests\repository-lab\Run-ControlledPatch.ps1 -RollbackRun '<run ID>' -ApprovedPlanSha256 '<same plan SHA-256>'
~~~

Expected ROLLED_BACK_VERIFIED and original file/manifest hashes restored.
Read-only review:
~~~powershell
& .\tests\repository-lab\Run-ControlledPatch.ps1 -ReviewRun '<run ID>'
~~~

Seven ordinary regression tests cover verified parent and exact diff,
approval and revision fence, one-shot apply/rollback, stale target/non-target/
backup/canary, incomplete intent rejection, rehashed forgery and changed
parent/extra file rejection. Four ignored explicit owner tests. Windows
compilation and lifecycle verification pending. Later increments may add
graphical approval and controlled validation execution, then carefully
bounded real-project edits after independent review.

### Phase 9A — owner acceptance (2026-11-26)

Accepted on fa4ff149fdb1e3048a82592a7a3b6022a940ec56. Windows regression 106 passed, zero failed, 23 ignored; explicit preview 0.38 s, apply 0.59 s, rollback 0.64 s, offline review 0.12 s. Run dadccc5472bb47759c5b5893bba73dc8 reached ROLLED_BACK_VERIFIED. Plan 0172d2c29fab06f396d3f7e5182332b9e5ddffdea3c582dfa5f620af0c8200a2, apply 9c4699d5dd2941d8f74cec3c2fdfdef39bfd754270b73b14fa578e1a7e704bef, rollback 06fdbb0718fc9e0f53b032ab2cb7d6a4b2c89c1098e67c68612db6337ff9a1ce. All seven reported hashes (plan, transitions, before/after file and manifest) independently reconstructed and matched. One disposable file, exact original bytes restored, backup/non-target files/canary unchanged, no model or Python source execution, no real-project modification. No filesystem metadata restoration, production containment or release gate claim.

## Phase 9B — fixed validation candidate

A separately owner-authorized test-only harness pins the accepted 9A plan,
application, rollback and parent fallback digests. It refuses a parent
that has not reached verified rollback. The original run is read-only;
three new disposable copies are staged from the exact accepted source and
patch. Baseline uses the original test, patched uses the exact approved
postimage, negative changes only the new assertion from 80 to 81. The
negative case is an intentionally broken test, not an accepted patch.
Each case retains its full file manifest and input payload SHA-256.
All copies and protected canaries are checked before/after execution and
on offline review.

Owner trusts the installed local CPython executable selected from PATH
(no Windows Store alias, no automatic installation). The executable's
SHA-256 and the fixed harness digest are bound to the start record. The
runner checks executable bytes before and after each invocation, but not
all DLL/stdlib dependencies or signed provenance. It uses -I -S -B,
cleared environment (SystemRoot retained on Windows), fixed cwd, no stdin,
no project import discovery or plugins. A small JSON argument contains
only the already checked synthetic source bytes, and is not private
real-project data. The Python harness compiles main, pricing and tests
(does not run main), executes pricing and the exact test module, then
calls only the named test functions. Baseline must pass one, patched
must pass two, negative must pass the original and fail the new test
with exit 1. A zero exit alone cannot pass. Syntax, exact names, outcomes,
exit codes, common CPython version and empty stderr must match.

A direct child is polled with a 10 s deadline; the deadline covers the
wait after process creation, not a guarantee of all OS call latency.
Output buffers are bounded at 4096 bytes each plus one sentinel; stdout
and stderr are drained separately. On interruption/timeout or invalid
bounded capture, the start record remains incomplete and is rejected
on review, with best-effort direct child termination and no replay.
This is not independent Job Object tree termination, network enforcement,
authenticated interpreter provenance, protection against same-user races,
or permission to execute arbitrary Python. No GUI or general dispatch,
no model, no writes to real projects. Existing evidence schemas unchanged.
Read-only review checks retained fixture bytes, parent chain, raw output
hashes, schema and independent classifications without invoking Python.

Close DAKZO/dev server. Ollama not required. In ordinary PowerShell:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-ControlledValidation.ps1 -ValidateFixedFixture
~~~

Expected 113 ordinary tests passed, zero failed, 25 ignored (138 total).
Explicit owner validation: VALIDATION_VERIFIED, positive cases 2/2,
expected_failure_detected=1, all_syntax_checks_passed=1, three direct
exits 0/0/1, parent and staged copies/canaries unchanged, evidence_verified=1.
If trusted CPython is not available, stop and report the preflight;
do not install software or change firewall/VPN for this test.
Send complete output. Reopen separately with:

~~~powershell
& .\tests\repository-lab\Run-ControlledValidation.ps1 -ReviewRun '<controlled_validation_run_id>'
~~~

Seven ordinary tests cover exact staged cases, exit and test-result
validation, strict schema/output bounds, rollback-only parent, stale or
interrupted fixture, rehashed forgery/changed parent, and syntax/name
rejection. Two ignored owner tests. Windows compilation and actual
Python execution pending. No new roadmap subphase is introduced.

### Phase 9B — owner acceptance (2026-11-26)

Accepted on 53461f230bd5407c00b51b9db23e1a8626f9850a. Windows regression 113 passed, zero failed, 25 ignored. Existing installed CPython 3.14.6 selected after temporarily prioritizing its real directory on PATH, no installation. Validation run 27198b3b59f74b088e1ec3e0757f61ee: baseline 1/1, patched 2/2, negative 1/2 with intended failure; exits 0/0/1, elapsed 365/194/225 ms, all syntax checks passed. Owner validation 1.83 s, offline review 0.18 s. Full evidence SHA-256 154c8ac8588c646752da60988a1379c506230e33cd338af392a746231e7fd79c and all six stdout/stderr hashes independently recomputed and matched. Accepted 9A and all staged bytes/canaries unchanged. No model, live project access, full process-tree or network containment proof. No production gates closed.

## Phase 9C — actual model-generated patch candidate

Owner-only Windows debug test binds the complete accepted 9B report and
rolled-back 9A chain to one local inference request. It revalidates staged
baseline and patched bytes; it sends only the original pricing and test
source and a fixed instruction to add the missing test. The expected result
80 and validated postimage are not in the model prompt. The model must
return a strict JSON object with target and added_lines (two literal
Python lines). No paths are opened based on model output. The independent
validator checks exact schema, exact target tests/test_pricing.py, restricted
two-line test grammar (one named function, one exact call with an integer
literal), and exact resulting file bytes and SHA-256 matching the previously
executed, successful 9B patch. Spacing between tests and terminal newline
are deterministic append framing; the model's two lines are never rewritten.
Wrong number, wrong path, extra code, or malformed response cannot pass.
A successful candidate is a preview only; it is not a new execution test
or proof of general coding competence. The narrow grammar is not a Python
parser and no arbitrary model code is executed. A rejected candidate is
not repaired by copying the known-good answer.

Uses fixed numeric loopback HTTP, exact Qwen3 tag/digest and metadata before
and after generation, version check, 2048 context, 256 output tokens,
90-second generation deadline, 120-second overall request budget, 4 CPU
threads, one generation and no retry. Strict completion and bounded metrics,
retained raw response and SHA-256 for completed responses, create-new
start record and report. Transport errors or malformed provider envelopes
remain errors; incomplete starts are not replayed. On offline review the
report, raw answer, checks, candidate/diff and parent evidence are
revalidated without Ollama or Python. No source writes, patch application,
new Python execution, model-output execution or general dispatch authority.
Client request end is not server-side compute termination proof. Local
server identity check is not authenticated transport, and this is not
a production sandbox.

Close DAKZO/dev server. Use the already installed pinned Ollama model.
Quit any existing Ollama tray instance before starting a dedicated server
in a separate ordinary PowerShell window:

~~~powershell
$env:OLLAMA_HOST='127.0.0.1:11434'
$env:OLLAMA_NO_CLOUD='1'
$env:OLLAMA_NUM_PARALLEL='1'
$env:OLLAMA_MAX_LOADED_MODELS='1'
$env:OLLAMA_MAX_QUEUE='1'
ollama serve
~~~

In ordinary repository PowerShell:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-AiPatchProposal.ps1 -LocalOnlyConfirmed
~~~

Expected 120 ordinary tests passed, zero failed, 27 ignored (147 total).
Explicit owner generation: PROPOSAL_VERIFIED, checks=4/4,
candidate_ready=1, request_sent=1, identity_rechecked=1,
parent_unchanged=1, applied=0, edit_authorized=0, evidence_verified=1.
Send the full output, including failures if observed. Do not retry a
failed proposal automatically. Offline review:

~~~powershell
& .\tests\repository-lab\Run-AiPatchProposal.ps1 -ReviewRun '<ai_patch_run_id>'
~~~

Seven new ordinary tests cover exact wire sequence and model-generated
postimage, wrong number preservation, extra code/path/schema rejection,
identity before/after, timeout/truncation/metrics, durable review/replay/
forgery rejection and changed parent staged bytes. Two explicit ignored
tests. No requirement to execute or apply the candidate in 9C; 9D will
integrate approval and the controlled edit/validation workflow. Windows
runtime and actual AI generation pending.

### Phase 9C original strategy — rejected, evidence preserved (2026-11-26)

On 6d2d53cac63df8dae16e53d3bd01fcafa1f0b843, 120 regular tests passed, zero failed, 27 ignored. Live run 8ee47a0dbc90458b94a153e87af2f336 completed one request in 28406 ms; pinned model identity verified before and after. Original literal_test_lines_v1 status PROPOSAL_REJECTED, 1/4. It produced the correct numeric result and both code lines, but placed code in the target field and reversed the ordered lines. No candidate or edit authorization. Report 6f5b4c2c4f94895225c877147cce1196ad93d67e6e0c2fc4766b15ca7a483298 and raw response c2e40ffc015b57705614927d21e6b86a7156172db48421885c3680d0487923c7 independently recomputed and matched. Offline review passed in 0.15 s with same failed score and digest. The original schema, rubric and evidence are unchanged.

### Phase 9C — revised qualification (within 9C)

Separate strategy fixed_target_code_string_v2, separate code-proposal-lab
directory and evidence schema 2. The entire original failed report is
verified using the original reader and pinned digest before/after the
new request and during review. The model receives the original pricing
and test source, not the correct result or old response. It emits exactly
one JSON field code with the complete function. Controller fixes the
target and accepts only exact ordered lines, optionally one terminal LF
as framing. No rearrangement, whitespace trimming, correction, target
from output, or copying of the known-good answer. Four checks: strict
schema, function line, assertion grammar, exact previously validated
postimage. No new Python execution, application, model-output execution
or real project access. Same pinned model and budgets. New reports retain
the original failure identity; v1 remains separately reviewable with
Run-AiPatchProposal.ps1 -ReviewRun.

With DAKZO closed and dedicated local-only Ollama running as above:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-AiCodeProposal.ps1 -LocalOnlyConfirmed
~~~

Expected 127 ordinary tests passed, zero failed, 29 ignored (156 total).
Explicit new proposal: PROPOSAL_VERIFIED and 4/4, original status
PROPOSAL_REJECTED and 1/4, one new request, candidate ready, no application
or editing authority. Send all output even if rejected; no automatic
retry. Reopen the new run offline:

~~~powershell
& .\tests\repository-lab\Run-AiCodeProposal.ps1 -ReviewRun '<ai_patch_run_id>'
~~~

Seven new regular tests and two explicit owner tests. This is one
bounded corrective qualification, not general model competence or
production containment. If the revised model fails, preserve the result
and reassess the model or supervised workflow rather than repeatedly
tuning the same benchmark. Windows acceptance pending.

### Phase 9C — bounded AI proposal acceptance (2026-11-26)

Accepted on 93e381c838829af8475b2ab407d9efe3080d0b17. Windows regression 127 passed, zero failed, 29 ignored. Revised run abbb11c73b7e464496fa4fe65b0e7522 completed one request in 23289 ms, PROPOSAL_VERIFIED 4/4, exact generated test and validated postimage; original v1 PROPOSAL_REJECTED 1/4 unchanged. Revised report f3fd333f1c58c334621e86f5f039033834212cb25e9e6f0a52e373d73d2a3012 and raw response c3f07ee4697c04ea94ed87fbe5e24d3f4eb0068e449c77565d8475423737a7d3 independently recomputed from the uploaded capture and matched. Offline review passed in 0.20 s. No model output execution, application or edit authorization. Narrow fixed test qualification, not general coding capability or production security.

## Phase 9D — graphical controlled editing candidate

Protocol 8, Windows debug owner-armed session only. Requires exact accepted
9C proposal and original failed proposal, 9B validation and 9A rolled-back
chain. Creates a new patch-dashboard-lab/<run>/patch disposable copy with
a distinct 9A plan and backup; the GUI config digest binds the proposal,
plan, current implementation revision, previously validated CPython exe
hash and fixed harness hash. The controller reconstructs the AI literal
lines and verifies the same before/after bytes and diff before using the
existing 9A exact-byte writer. No prompt, path, executable, code, or diff
accepted from UI. No edit to previous evidence or actual project.

Each Apply/Validate/Rollback requires a new checkbox approval, exact run
and config SHA-256, matching supervisor stop generation and appropriate
current journal state. No automatic execution on preview. Apply and
rollback use existing one-shot intent and evidence files; validation
writes a separate intent bound to the applied evidence and actual
patched payload, executes the two known tests via the same fixed CPython
harness and captures bounded output and strict result. The status reflects
the actual pass or failure; failure is retained and can be rolled back.
Validation cannot repeat. Rollback may also be approved before validation.
Review revalidates all retained bytes/evidence, without Python or Ollama.
An incomplete operation is UNCERTAIN, with no further approvals or
automatic recovery. Review never rearms a run.

The controller runs each operation on a separate thread, with serialized
one-operation state and stop-generation checks. Emergency stop closes
all approvals, requests direct Python child cancellation and retains the
main durable stop latch. If an already-started replacement or terminal
publication completes, report its verified effect; stop is not undo.
Cancellation of validation before publication leaves an incomplete
intent; direct child kill is best-effort. Closing the application also
closes session authorization; new live startup always creates a fresh
run, never resumes one. The normal task registry remains blocked.
This is trusted-owner development containment, not authenticated human
presence, hardened same-user filesystem isolation, independent process-tree
termination, network enforcement, or full crash recovery. No ACL/metadata
restoration guarantee. No production gate closed.

Ollama is not needed. Close DAKZO/dev server and use ordinary PowerShell:

~~~powershell
git pull --ff-only
git rev-parse HEAD
cargo test --locked --manifest-path .\src-tauri\Cargo.toml
npm run build
$pythonDir = "$env:LOCALAPPDATA\Python\pythoncore-3.14-64"
$env:Path = "$pythonDir;$env:Path"
& .\tests\repository-lab\Run-PatchDashboard.ps1 -DisposableOnlyConfirmed
~~~

Expected 135 passed, zero failed, 29 ignored (164 total). Frontend build
passes. In Controlled editing · Phase 9D, confirm PREVIEW_READY, original
1/4 and revised 4/4, exact two-line test diff, config digest and no
application/validation yet. Check the Apply consent and click Apply
approved patch; expect APPLIED_VERIFIED. Check validation consent and click
Run fixed Python validation; expect VALIDATION_VERIFIED and both named
tests PASS, exit 0. Check rollback consent and click Restore original
file; expect ROLLED_BACK_VERIFIED, original manifest
d48c080c852f5262bf49c1f6b20c85d5a56f2a35cf34309f8238feca43837a7d,
both application and rollback hashes, historical validation still visible
and no action controls. Capture screenshots at each stage and the printed
run ID. Close app and dev server. Offline review:
~~~powershell
& .\tests\repository-lab\Run-PatchDashboard.ps1 -ReviewRun '<patch_dashboard_run_id>'
~~~
Expected Review only, same hashes/results, no action controls. Missing
run review should be UNCERTAIN, no summary. Separate fresh session stop
before Apply must close all approvals without a file change. Normal
startup must have all six lab panels Locked. Seven new workflow regression
tests plus one strict IPC test; no new ignored tests. Actual Windows
compilation, GUI operation and stop acceptance pending.

### Phase 9D — functional and safety acceptance evidence (2026-11-26)

On cbf1b59eda4f5ba768f893c68921ae89c829cbf2, Windows regression 135 passed, zero failed, 29 ignored. Three frontend builds passed (2.59 s, 2.09 s, 2.03 s). Owner screenshots show full preview/apply/validate/rollback, both Python tests passed in 193 ms, exit 0, exact original manifest restored, historical review with approvals closed. Run b768ee13950c449db13d5a50dbb39d5c. Independently reconstructed all seven displayed hashes; config 97937bd89da8580d267db2a1fbefc319ee2c0083dbfd5729ce9e2ee5a4514563, plan feeb9757318e370f87df7b9d2e5272baf17f4042b43cf9f7005d0df3f61e427b, apply b584a81b2a3715eec321301f076814cc4e30fd43980ab752bbaf0f8428dd5473, validation 718474303188926af492ccd5c6a896ec669ddee35322a525c7f73a3ed8adb51f, rollback ef194bfe76c0d0a5c411fe9f4ffa8a8a41be697ad0e6ca1ad33e51250e5de71f, original/proposed file hashes match. Missing run UNCERTAIN without findings; separate stop run 17a464887c7647608cdd523e8a7178ba closed approval before application, preview remained unmodified. Normal startup newest three panels Locked; first three panels screenshot for this revision remains outstanding (carry forward). No production containment claim. Phase 9E preparation can proceed; retain the pending visual check.

## Phase 9E — real-project detached worktree candidate

The first real-source write is deliberately a deterministic test-only
addition, not a new unrestricted AI proposal. The actual DAKZO repository
at accepted 9D commit cbf1b59eda4f5ba768f893c68921ae89c829cbf2
(tree a390c5bba7ab440508afef3fef89e0eebcf59149) is checked out in a new
detached Git worktree under app-local real-edit-lab/<run>/w. The exact
78-file inventory is committed alongside the harness; the wrapper checks
detached HEAD, linked Git common directory, clean index, no skip-worktree
or assume-unchanged flags, no unrelated tracked/unignored changes, and
raw no-filter Git blob identities before/after. Git hooks path is a
dedicated empty directory for these commands; LF checkout and long paths
are requested without permanent config changes. The worktree is retained,
not automatically deleted. Primary tracked checkout must be clean at
the same implementation revision before/after each operation.

Rust independently validates the entire accepted 9D chain with pinned
config, apply, validation and rollback hashes. The exact original
model_http.rs SHA-256 and size are pinned; append one regression test
rejecting Generate without a body and Version with a body at loopback
port zero. No runtime code changes or external connection is intended.
Plan binds all 78 measured tracked SHA-256 hashes, expected postimage,
before/after manifests, linked-worktree marker, exact diff, implementation
commit and prior GUI evidence. Backup/intent/terminal reports are
create-new; exact approval SHA-256 and revision required for each action.
Cooperating owner operations hold exclusive SQLite guards for the app controller and the real-edit lab. Replacement uses same-volume rename, no delete fallback. All tracked
bytes are checked before/after each operation. No model or arbitrary
target/command, no staged changes, commit, push or primary checkout
source modification. Separate Validate approval runs only the new named
Rust test via installed trusted Cargo, --locked --offline, fixed command,
in the detached worktree with a separate reusable app-local build cache.
Compilation may create ignored generated files and build artifacts.
Direct Cargo wait budget 900 seconds; bounded captured stdout/stderr,
strict single-test result plus exit code, separate evidence. No automatic
retry. Failed validation can be rolled back; incomplete intent or modified
evidence is uncertain and blocks further actions. Preserve evidence in
that case. Review never invokes Cargo validation or writes source.

This remains a test-only owner workflow, not a hardened arbitrary
repository editor. Git wrapper checks and Rust file checks are cooperating
process controls; same-user races, hostile Git/Rust configuration and
dependencies, full process-tree cancellation, OS network isolation,
hardlink/metadata security and crash recovery remain unresolved.
Cargo runs trusted build scripts and compiler code; offline flags are not
OS network enforcement. Only tracked-file integrity is claimed, not
immutable Git metadata or ignored build output. No production gates closed.

Close DAKZO/dev server; no Ollama or Python needed.

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-RealProjectEdit.ps1 -DetachedWorktreeConfirmed
~~~

Expected 143 regular tests passed, zero failed, 34 ignored (177 total).
One explicit preview test, PREVIEW_READY, tracked_files=78, exact diff,
plan SHA-256 and Git inventory 78/78 before/after. Send output before
authorizing any source write. The owner must separately approve:

~~~powershell
& .\tests\repository-lab\Run-RealProjectEdit.ps1 -ApplyRun '<run>' -ApprovedPlanSha256 '<plan SHA-256>'
& .\tests\repository-lab\Run-RealProjectEdit.ps1 -ValidateRun '<run>' -ApprovedPlanSha256 '<plan SHA-256>'
& .\tests\repository-lab\Run-RealProjectEdit.ps1 -RollbackRun '<run>' -ApprovedPlanSha256 '<plan SHA-256>'
& .\tests\repository-lab\Run-RealProjectEdit.ps1 -ReviewRun '<run>'
~~~

Do not paste placeholders or execute the whole sequence blindly. Review
each result. Eight regular tests cover pinned inventory/test-only diff,
exact application/validation/rollback, approval/order, changed file or
Git marker, incomplete intent, actual test-result requirement and
parent/forgery rejection and exclusive operation lock. Five ignored owner tests. Actual Windows build,
real worktree mutation, validation, rollback and review pending.

### Phase 9E — bounded real-project lifecycle acceptance (2026-11-26)

Accepted on 09c8c4057c45d9472cbc0ee8931a3e58cae9d834. Windows regression 143 passed, zero failed, 34 ignored. Real-edit run 9ee3c223322e4b9c81dbdc51d96ebb21, plan f378fa780ba00b9bf7bb518095e1bd0144dbf301411bf2002c7b07a08541ac74. Detached worktree of cbf1b59eda4f5ba768f893c68921ae89c829cbf2, 78 committed tracked blobs. Preview 3.01 s, application 1.72 s, validation 208.15 s including compilation (exact new Rust test passed, exit 0), rollback 1.87 s, offline review 0.84 s. Application 910a74511875b8ba9bcedacbac9154e14b29ea42277f0c5541a76b48f6a6afc1 and rollback 0f4698ce4cf13a23ef24f2b4d9015aa11ba6f0ea826ff64b695a40e3d67f5fe9 independently reconstructed and matched. Validation c94cdf993e252fe5b8692f0389f273c2481fcc6ae014971cbd48f954b4b27990 and plan/full manifest digests verified by the local reader, not independently reconstructed from unavailable raw reports. Original manifest 2146f9785f08e62f97b6f9a58b66121c7a61228131da0e465ab90ebaa2e598bf restored; all 78 tracked raw Git blobs checked again, primary tracked checkout clean at original implementation revision. No auto commit/push. Fixed deterministic test-only edit, not general autonomous editing. Phase 9 functional milestones complete; remaining 9D normal-startup screenshot of first three panels carried forward. No production security gates closed.

## Phase 10A — natural-language task planning candidate

Uses the accepted, restored 9E worktree with exact pinned plan, apply,
validation, rollback and original manifest digests. Reopens the 9D and
9E evidence chain; rechecks all tracked bytes before/after inference and
during offline review. Only bounded excerpts of request_at in
model_http.rs and valid_run in repository_review.rs are sent to the
local model. The owner supplies natural-language task data and separately
declares the allowed future target scope (http, run_ids, both, none).
This independent expected scope is NOT sent in the prompt. No arbitrary
source paths, code, URLs, commands or executable arguments accepted
as plan output. Printable ASCII task text 12–400 bytes; do not include
secrets. The task itself and excerpts are retained locally in evidence.

The model returns one JSON string field steps with comma-separated IDs:
inspect_http/propose_http, inspect_ids/propose_ids, review_diff,
apply_if_approved, validate_if_approved, rollback_if_approved. Only
the relevant inspect/propose pairs; each inspect precedes its proposal,
all proposals precede review, and later steps follow approval order.
The model may choose different valid orderings; the controller does
not reorder or repair. Exact unsupported is a verified decline only
when the owner independently permits no supported target. Four checks:
strict schema, known unique IDs, exact owner scope, dependencies and
approval order. Targets and approval semantics are controller-projected,
all steps authorized_now=false. No commands or actual execution,
project modifications, commit or push. Structural qualification is
not proof that a plan solves an arbitrary user task; human review is
still required. Eight ordinary tests and two explicitly ignored owner
tests. Controller and real-edit cooperating locks held during capture
and review. Same pinned model and budgets as 9C: 2048 context, 256
output tokens, 90 seconds generation, 120 seconds total request budget,
4 CPU threads. No automatic retry; incomplete starts fail closed.

Start the dedicated local-only Ollama server as for Phase 9C. Close
DAKZO and use ordinary PowerShell:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-TaskPlanner.ps1 -LocalOnlyConfirmed -Task 'Add regression tests for malformed local model requests and invalid repository run identifiers, then validate and restore the isolated worktree.' -PermittedScope both
~~~

Expected 151 ordinary tests passed, zero failed, 36 ignored (187 total).
Explicit planner test: PLAN_VERIFIED, 4/4, eight inert steps, one request,
identity rechecked, all authority flags false, parent unchanged and
evidence verified. Send full output (including failures); no auto-retry.
Offline review:
~~~powershell
& .\tests\repository-lab\Run-TaskPlanner.ps1 -ReviewRun '<task_plan_run_id>'
~~~

The owner must review the actual plan before any future 10B implementation.
This is a bounded planning capability, not unrestricted coding autonomy.
The local model endpoint is not authenticated, client termination does
not prove provider compute stopped, and no production gates close.

### Phase 10A — bounded planning acceptance (2026-11-26)

Accepted on a5d81e9692e8dbf41649e5fedf34088c4354696d. Windows regression 151 passed, zero failed, 36 ignored. Plan run 6b7b02763f674211b414c3452a4e045d, PLAN_VERIFIED 4/4, eight inert steps, one request 36729 ms, exact two target scope and approval order, no executed steps or authority. Report f62ca3d6fdc3eb3fdab179695e7fc35714e3e03b053bacbc7d9cac1de6ec8de9 and raw response 582b571f1e1276c6fa5b145f35f8d0bdd9df2d3cc4d6980a202f4e4aae79f7ee, task and two excerpts independently recomputed from uploaded log and matched. Offline review passed in 0.82 s. General planning and production security unverified. Outstanding 9D first-three-panel normal-startup visual check carried forward.

## Phase 10B — multi-file implementation candidate

Bound to exact accepted 10A report and 9E restored source inventory.
New detached worktree at cbf1b59eda4f5ba768f893c68921ae89c829cbf2 in
multi-edit-lab/<run>/w. Owner-side Git wrapper verifies all 78 raw blob
IDs, detached identity and clean index; Rust verifies all tracked SHA-256
records against the accepted parent before inference and each operation.
Two fixed focused requests with the same model and 10A per-request
budgets; controller supplies exact two target paths, test scaffolding,
source excerpts, HTTP call shapes and UUID test inputs. The model
generates two HTTP assertion statements and three run-ID assertions,
including expected results. No expected assertion results supplied in
the prompt. Only a strict JSON code string per request. The tiny lexer
allows whitespace between tokens, one optional final LF and exact
expected assertion tokens in order. No sorting, repair, substitution,
or arbitrary code. Controller adds only fixed test function framing.
Six checks total (schema, bounded lexical lines, exact assertions per
file). Both must pass and pinned identity recheck succeed; one rejected
fragment blocks both. Transport/identity error stops remaining requests.
Raw completed responses and rejected scores remain retained; no retry.

Separate approval of the complete proposal SHA-256 required for every
apply, validate and rollback operation. Source target bytes reconstructed
from actual model assertions, fixed framing and original source. Both
backups and operation intent created before individual same-volume
renames; all tracked bytes verified after each replacement and each
test. Two per-file replacements are not atomic as a pair: interruption
can leave partial changes; incomplete intent blocks further actions
and automatic replay/repair. Preserve the worktree and evidence in
that case. Two fixed --locked --offline Cargo test invocations, exact
named tests and exit/status verification, same reusable build cache as
9E. Each direct Cargo timeout 900 s; no process-tree or network isolation
proof. Validation failure retained, rollback still available for a
complete failure report. Historical review no new inference or
validation execution. Cooperating exclusive controller and real-edit
locks held. No Git commit/push, arbitrary path, primary checkout source
edit or general dispatch. Trusted owner/toolchain assumptions remain;
no production gate closed.

Keep dedicated local Ollama running, close DAKZO and execute:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-MultiFileEdit.ps1 -DetachedWorktreeConfirmed -LocalOnlyConfirmed
~~~

Expected 160 regular tests passed, zero failed, 41 ignored (201 total).
Explicit preview: PROPOSALS_VERIFIED, 6/6, two requests, two candidate
files, original 78 tracked bytes unchanged. Send full output even if
rejected; do not apply until reviewing the exact diff. Separate operations:

~~~powershell
& .\tests\repository-lab\Run-MultiFileEdit.ps1 -ApplyRun '<run>' -ApprovedPlanSha256 '<proposal SHA-256>'
& .\tests\repository-lab\Run-MultiFileEdit.ps1 -ValidateRun '<run>' -ApprovedPlanSha256 '<proposal SHA-256>'
& .\tests\repository-lab\Run-MultiFileEdit.ps1 -RollbackRun '<run>' -ApprovedPlanSha256 '<proposal SHA-256>'
& .\tests\repository-lab\Run-MultiFileEdit.ps1 -ReviewRun '<run>'
~~~

Do not execute placeholders or the full sequence blindly. Nine regular
tests and five ignored owner tests. Actual Windows inference, compilation
and multi-file lifecycle pending. This is bounded multi-file test
implementation, not arbitrary general AI code generation.

### Phase 10B original qualification — rejected, evidence preserved (2026-11-26)

On e63fadd680501aa8770e958ef9a4745a79599930, Windows regression 160 passed, zero failed, 41 ignored. Run 43cb9f242ff34ab5b6b56c9c08cda655, PROPOSALS_REJECTED 2/6, two completed requests 34189/42586 ms. Both responses emitted literal backslash-n instead of newlines; HTTP assertions otherwise correct, UUID v1/v4 booleans reversed. No candidate, no edits. Report 9c8ba192aff1ed504412fd796e33279ee4f6c5ebcfeb021b29bccb4e434308c6, responses 71ed40cb9bbdc8e96260288a5e9f581118a693eb0cb2e4d6aecc9a022c2ad2a2 and 4ed81b18577a973771519a51b181f30221f2f5dbc7747a5f41666fc892bc5d73, baseline manifest and two excerpt hashes independently recomputed from uploaded offline review and matched. Offline review passed 1.47 s, both Git inventories 78/78 and primary tracked checkout unchanged. Original result remains failed.

### Phase 10B revised qualification (within 10B)

Run-MultiFileEditV2.ps1 uses a separate multi-edit-v2-lab worktree and
DAKZO_MULTI_V2_ activation. Same 10A and 9E chain; original failed
report reopened with its original v1 rubric, exact report and response
hashes, original state unmodified. Recheck before/between/after inference,
all actions and review. Config schema 2 retains prior failure; optional
field omitted for v1 preserves existing JSON serialization.
Both code strings must be one physical line, no CR/LF, literal backslash-n,
comments or extra statements. UUID prompt explains version position
and grouped inputs without supplying the correct booleans. Same exact
assertion tokens; controller adds only fixed test function scaffolding.
Six checks and both identity rechecks must pass before any candidate.
Separate exact digest approval still required for every action.

With dedicated local Ollama running and DAKZO closed:

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-MultiFileEditV2.ps1 -DetachedWorktreeConfirmed -LocalOnlyConfirmed
~~~

Expected 168 ordinary passed, zero failed, 46 ignored (214 total).
Original 2/6 rejected retained; revised qualification 6/6, two requests,
two candidate files, zero edits, 78/78 inventory. Send complete output
even if rejected; no automatic retry or approval of failed plan.
Subsequent apply/validate/rollback/review use V2 script with the new
run/digest. Eight new ordinary and five ignored owner tests. Original
Run-MultiFileEdit.ps1 -ReviewRun remains available. Existing non-
transactional replacement, containment and trusted toolchain limits
remain. No production gates closed. If revised AI fails, preserve both
failures and reassess model or supervised hybrid approach instead of
repeated benchmark tuning.

### Phase 10B revised qualification — rejected, evidence preserved (2026-11-26)

On 1a200c3fad984731aab9ce49c091816af374fd4d, Windows regression 168 passed, zero failed, 46 ignored. Run 020eca225f264868b98b862a280eaf57, PROPOSALS_REJECTED 5/6, HTTP 3/3, UUID 2/3. Two completed requests 38444/60438 ms. Formatting fixed, but UUID version-1/version-4 Boolean results remain reversed. No candidate or edits. Report f4cc1a05c4a22d21daf354a5b31222eb550cd4f09ce3854987aa1c88b3ee3d37, raw responses bbc30e2438be65027d1cf1abce96f4685fde83c590556b2db46fbd56d06b5eac and be7277eb82ad393ba452be027cb04718dc080fecc36a8cffa22db0044f32df27, baseline manifest and both excerpt hashes independently recomputed from uploaded offline review and matched. Offline review 2.13 s, 78/78 Git inventory before/after, primary tracked checkout unchanged. Both v1 2/6 and v2 5/6 remain rejected. Stop repeated same-model benchmark tuning.

### Phase 10B hybrid workflow (within 10B)

The 4B model failed both literal multi-file AI qualifications. Do not
retry the benchmark or reinterpret its wrong UUID answers as success.
The hybrid candidate uses a separate fresh multi-edit-hybrid-lab worktree
at the same 78-file base commit. It reopens the exact accepted 10A/9E
chain, original rejected v1 and revised rejected v2 reports via their
existing readers, verifies their exact hashes, raw responses, unchanged
inventories and absence of edits. V2 HTTP 3/3 assertion fragment is
retained byte-for-byte. UUID expected values are derived independently
from the 32-byte lowercase hexadecimal shape and the version nibble
(index 12), cross-checked against the UUID library, not valid_run()
itself. The controller renders exactly three deterministic assertions,
checks exact assertion tokens and uses fixed test framing. The schema-3
report labels each fragment's origin and records both failed AI scores.
No model requests or model output repair. It claims hybrid candidate
verification only, not a successful pure AI qualification.

A fresh explicit hybrid approval and exact proposal SHA-256 are required.
The shared lifecycle verifies all 78 tracked bytes, both backups and
both historical failed reports at each operation checkpoint. Two file
renames are not a transaction; incomplete operations block replay
and require human recovery. Validation runs the two exact named tests
using trusted Cargo --locked --offline, retained outputs, bounded
direct-child waits. No network or process-tree containment proof, no
primary checkout source edits, arbitrary commands or Git commit/push.
The existing v1/v2 report formats, prompts and scores remain compatible.

Close DAKZO and its development server. Ollama is not required.

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-HybridMultiFileEdit.ps1 -DetachedWorktreeConfirmed -HybridConfirmed
~~~

Expected 176 ordinary passed, zero failed, 51 ignored (227 total).
Preview HYBRID_PROPOSALS_VERIFIED, original AI 2/6 rejected, revised AI
5/6 rejected, two retained HTTP assertions and three deterministic UUID
cases, two candidate files, zero new model requests and zero edits.
Git inventory 78/78. Send complete preview before any source write.
Separate actions after review:

~~~powershell
& .\tests\repository-lab\Run-HybridMultiFileEdit.ps1 -ApplyRun '<run>' -ApprovedPlanSha256 '<proposal SHA-256>'
& .\tests\repository-lab\Run-HybridMultiFileEdit.ps1 -ValidateRun '<run>' -ApprovedPlanSha256 '<proposal SHA-256>'
& .\tests\repository-lab\Run-HybridMultiFileEdit.ps1 -RollbackRun '<run>' -ApprovedPlanSha256 '<proposal SHA-256>'
& .\tests\repository-lab\Run-HybridMultiFileEdit.ps1 -ReviewRun '<run>'
~~~

Do not execute placeholders or the entire sequence blindly. Eight new
ordinary tests, five explicit owner tests. The 9D normal-startup visual
check remains carried forward. Windows compilation, hybrid preview,
real two-file application, validation, rollback and review pending.
No production gate closed.

### Phase 10B supervised hybrid qualification (2026-11-26)

Windows regression passed 176 ordinary tests, zero failed and 51 ignored on
47c268bd73407e4dda2b611e1f1892768e45c144. Hybrid run
d01ac8d03d464247bfefed8969c3be8e completed preview, separately digest-bound
apply, 2/2 exact offline validation, exact-byte rollback and offline review.
Proposal 35064a480d826429c251f3f95298a756fe30167ea82b426d8995167de9da8039;
apply c1d4f43ee52103422ef1769763619d67391ab368c20d393b25e35f990ac0a5f8;
validation 7f2fc56eaa0b99bfcf6dd210e1b5a5d7c98543bd51e2b36683c1105b9f70592b;
rollback d4bbad8275ca504a36eac60c1499fe569d5eeb90ada7e2c20337d1cd50a027dd.
Final inventory 78/78 and original manifest restored. Both AI-only failures
remain rejected (2/6 and 5/6); this accepts only the labelled supervised
hybrid workflow. No primary edit, commit, push, network-isolation claim or
production gate closure.

### Phase 10C bounded debugging candidate

The initial strict classifier is limited to the known app-owned
repository_review::tests::ai_checks_run_id_shape Rust assertion failure.
It consumes only the exact rolled-back 10B proposal, requires Cargo exit 101,
bounded exact failure markers and a bounded elapsed time, and emits an inert
typed diagnosis. Any changed parent, successful exit, different test,
unfamiliar output, oversized capture or changed report is UNCERTAIN/rejected.
It does not invoke a model, execute a repair, authorize a source edit or accept
an arbitrary command. Four focused ordinary tests cover the positive path and
fail-closed cases. Disposable failing-fixture capture and approval lifecycle
remain the next 10C increment.

### Phase 10C Windows fixture verification (2026-11-26)

The pinned detached fixture reproduced the exact allowlisted run-ID test
failure with Cargo exit 101 and observed false/expected true for a version-1
compact UUID. Proposal
2cf9bc13a140e48bd04a070f8eea92dae3dd9350fdf230989aa8e7932b2354ec
bound preimage e6e4ed5c2e6c0a2978491fcd12a27bc7207664c482d739e958a98c8811f76fbb
to postimage c4877915fdbcea9f3374bf3a50dc375f3e84d370c92c35a9b768a8eab83d17c1.
The single exact correction passed its named offline test, rollback restored
the failing preimage exactly, and cleanup restored the detached worktree to
the original Git bytes. The production classifier was adjusted by TDD to the
actual Windows split failure markers. Scope remains one benign known failure;
unknown diagnostics stop as uncertainty.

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

### Final Phase 10 review (2026-11-27)

Phase 10A-10E are accepted only inside the controlled supervised boundary.
The two AI-only Phase 10B runs remain rejected at 2/6 and 5/6; acceptance is
for the separately approved hybrid lifecycle. Phase 10C remains limited to
the exact known benign assertion signature. Phase 10D's owner-approved live
v2 operation produced the expected branch, commit, tree, sole `fixture.txt`
change and draft PR #1 in private sandbox repo ID `1473234613`; independent
readback verified unchanged `main`. That live approval has been consumed and
is not reusable.

Final local-only 10E run `14437c5bc64b4f9a93106d075d7e1b16`
proved stale-digest zero mutation, exact approved apply, fixed validation
1/1, local Git packaging, an untransmitted simulated PR, and exact rollback
to tree `d18aa0c1f56777945b70b0a13c97ba9428295d96`. Complete locked/offline
Windows regression passed 196 tests, zero failed and 52 ignored; `npm run
build` passed with 30 modules under Vite 6.4.6. No implementation commit,
merge, deployment or Phase 11 work was performed.

This is not a claim of autonomous real-project coding, production readiness,
unrestricted execution, or general GitHub authority.

### Independent correction status (2026-11-27)

Current acceptance uses verified report bytes plus sidecars, not status-string
claims. New red/green regressions cover 10C parent and exact approval binding,
10D real Git object/fixture/body verification, 10E retained-chain hash checks,
and a fresh executable supervised fixture lifecycle. That fresh lifecycle
rejected stale approval without mutation, validated 1/1, created local package
commit `de861fe80fb4e9ff0b0432119968b16a4fa98bc9`, simulated no transmission,
and restored exactly in `4931d04a0ad5093d081e44beda68aef53e922d4f`.

The original live sandbox operation remains historical retained evidence and
was not repeated. Its approval is consumed and the owner tool rejects replay.
The legacy executable is not yet fully unified with the tested transport and
journal module, so no future live capability is accepted from this correction.
The Phase 9D visual check is also still open because the real DAKZO WebView
window could not be attached by the available automation surface.

### Superseding engineering closure

The owner binary now uses the shared verified orchestration module for its
normal local qualification commands. The old live apply path is removed from
dispatch; its historical digest is rejected before credential lookup. Fresh
standalone evidence recorded `LOCAL_MOCK_VERIFIED`, a trusted operation-keyed
consumption record and zero network start. A repeat with a different output
directory was rejected by the unchanged trusted record.

10C's production binder now calls the genuine hybrid lifecycle reader rather
than accepting parent status strings. 10E requires exact named-test output;
Cargo success with zero tests is a hard failure. This closes the identified
engineering findings locally. Phase 9D remains a visual-only gate because the
authorized UI automation surface still cannot attach to the Tauri WebView.

The final supported-surface retry supersedes that blocker. The WebView
accessibility tree and screenshot both showed controller Connected, general
dispatch Locked, stop latch SET, no active or unresolved work, and Phase 9D
Not enabled / Locked. The visual gate is accepted for the dedicated fresh
synthetic profile; the original synthetic databases were restored afterward.


# Phase 4 consolidated owner verification

From ordinary, non-elevated PowerShell with the application closed:

```powershell
& .\tests\repository-lab\Run-Phase4Acceptance.ps1
```

This runs frontend tests/build, the locked Rust regression suite, and the Windows NSIS bundle, then inventories the exact local Podman images without pulling anything. It reports `PHASE4_NON_LIVE_CHECKS_PASSED`, not final acceptance, until live verification succeeds.

After those checks have already been owner-verified, run only the remaining disposable production-controller gate with the existing caches, rootless Podman images, and installed 7B model:

```powershell
& .\tests\repository-lab\Run-Phase4Acceptance.ps1 -FocusedLiveSelfDevelopment -LocalOnlyConfirmed -Model 'qwen2.5-coder:7b'
```

Focused mode performs no downloads or image builds, fails closed on exact image identity/digest/platform/profile or containment mismatches, never executes generated code directly on Windows, and prints `PHASE4_FOCUSED_LIVE_SELF_DEVELOPMENT_PASSED` after the real production-controller live test succeeds. The final `PHASE4_ACCEPTANCE_PASSED` label is reserved for a single invocation that also executes the regression, release, startup, and installer gates; using `-SkipInstaller` yields `PHASE4_PARTIAL_CHECKS_PASSED` instead.

For the final single-invocation release gate, run every required check plus live self-development without either shortcut:

```powershell
& .\tests\repository-lab\Run-Phase4Acceptance.ps1 -LiveSelfDevelopment -LocalOnlyConfirmed -Model 'qwen2.5-coder:7b'
```
