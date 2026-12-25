# Batch 1 development checkpoint — 2026-12-08

Historical checkpoint through `e2e3d4a`. The current continuation results,
resolved controller failures, complete roadmap crosswalk and exact G02 blockers
are in [BATCH1-CONTINUATION.md](BATCH1-CONTINUATION.md). Historical failed runs
below remain evidence, not the current regression status.

This is bounded maintenance of existing v0.2.0 functionality under the owner's
Batch 1 directive. It is not formal acceptance of original Phases 13–15.
Major implementation remains gated by G02. No gate evidence is synthesized.

## Executive status

| Directive workstream | Implementation / integration | Verification / qualification |
| --- | --- | --- |
| 13 Security | Partial: path/policy protection and safe file publication integrated | Focused and first-checkpoint full regressions passed; not formally qualified |
| 14 Containment/recovery | Partial: one-use authorization, revocation and journal redirect checks integrated; execution backend retained | Focused recovery regressions passed; original G02/production qualification pending |
| 15 Providers | Partial: local-only metadata preflight and context/response validation integrated | Mock/HTTP tests and two real local inference probes passed; cloud/subscription integration blocked |

Overall: partially verified maintenance checkpoints, NOT completed/accepted Batch 1.
The latest full Rust regression is not clean; see exact failures below.
Batch 2 must not be treated as cleared by this work. No release, deployment,
installer replacement or stable-branch modification was performed.

## Requirements and gate reconciliation

Located the original v1 and v2.1 engineering archives and the accepted Phase 12
C9 archive in the owner's DAKZO project materials. Reviewed the repository's
historical Claude audit, accepted qualification manifests/review references,
v0.2.0 release documentation, v2.1 roadmap/security/provider contracts and C9
owner acceptance and independent verdict. Source archives remain unmodified
and private; no raw owner runtime evidence is added to Git.

Verified SHA-256:

- C9 candidate: `526a12e51a1e6e6a778e86357113985b655880d2691b9c506ea77442b1a14fef`.
- C9 independent review: `f3b11b0f217206373ee4add4e3153f3bcb99f7b44b8b352f33693dabc8659240`.
- Owner record binds the effective graph to `faee008ff16e0d189dbdc6a11f86d1106053c0fde76fb477a958113d6fe8b536`.

G00/G01 design verdicts are PASS and the owner accepted that exact design on
2026-12-02. The acceptance explicitly states: “Applicable G02 feasibility
requirements and separate owner authorization must be satisfied before Phase
13 major implementation.” Protected gate recording and G02 remain pending in
that record. The current directive supplies implementation authority but
expressly preserves mandatory prerequisites; it is not a G02 waiver. No later
G02 acceptance record was found in the identified project materials.

The original roadmap uses 00–23: original 13 is Recovery hardening,
14 is Memory and context, 15 is Research/docs/personal assistant. Continuation
inspection located the Phase 12 reconciled roadmap assigning completion work
to 12–25 without changing original requirement IDs, assertions or gate timing.
See the complete 235-row crosswalk and continuation report. The earlier
numbering-ambiguity blocker is resolved; original obligations remain. The C9 record
reserves Claude for the final comprehensive product audit; no such audit is
claimed here.

## Security maintenance (directive Phase 13 workstream)

- Exact path validation rejects dot/repeated-separator/trailing-separator aliases
  before platform normalization, preserving protected-path and duplicate checks.
- Rejects Windows device aliases including superscript COM/LPT names, control
  characters, alternate streams and invalid filename metacharacters.
- Model-generated edits cannot target agent/security instructions, Git/agent
  configuration, Tauri capabilities or Tauri permissions.
- Edits publish through a flushed temporary file. Replacement changes the
  directory entry instead of truncating a hardlinked original. Creation uses
  atomic no-clobber publication. A changed target aborts publication.
- Shared redirect checks reject all Windows reparse tags at inspection time.
  Root/ancestor checks protect project inspection, copy, context reads and edits.

The original four regressions all failed before the fixes and passed after them.
A real Windows junction-root regression also failed before correction. All five
pass in the fresh main Rust regression: 431 passed, zero failed, 78 ignored.
`npm.cmd test`: 20 passed, zero failed. `npm.cmd run build`: TypeScript and Vite
passed. The auxiliary Rust suite passed all 11 tests with zero failures or ignored
tests. Rust commands used `--locked --offline -- --test-threads=1`; existing
unused-code warnings remain. Counts above are one full run, not sums of reruns.

Limits: per-file atomicity is not a whole-batch transaction; existing checkpoint
rollback remains responsible for batch recovery. Checks between filesystem calls
do not establish resistance to an adversarial same-user process racing ancestor
replacement. Strong principal isolation/human-presence approval and protected
audit storage remain unqualified. No new credential store or cloud adapter was
enabled.

## Recovery maintenance (directive Phase 14 workstream)

- Launch consumes its preparation token under the controller lock that reserves
  the active run; failed/cancelled continuation requires a newly inspected source
  and fresh explicit authorization. Cancellation also revokes unused preparation.
- Desktop state clears consumed/revoked preparation and explains reauthorization.
- Durable-store create/open/read/write reject redirected roots and ancestors;
  transition reads inspect link metadata instead of following links.
- Added three regressions, each observed failing before correction. Strengthened
  the existing cancellation/recovery test to reject replay before fresh recovery.

Focused locked/offline Rust run: 8 passed, 0 failed, 0 ignored (504 filtered out),
including fresh-authorized continuation, restart recovery, unpublished journal
handling and a real Windows junction redirection. Frontend: 20 passed; TypeScript
and Vite build passed. These overlap earlier/final runs and are not additive.
No new containment backend or owner qualification is claimed. Existing fixed
offline rootless-Podman execution policy is unchanged. Journal path checks do not
provide protected storage against an attacker controlling the local account.

## Provider maintenance (directive Phase 15 workstream)

- Local discovery excludes cloud tags and models reporting remote origins, even
  when a remote model has a local-looking alias. Malformed remote metadata is
  not treated as proof of locality.
- Every production development generation first uses fixed loopback `/api/show`
  with only the selected model name, then validates local origin, completion
  capability and provider-reported context capacity before sending task content.
- The existing 8192-token operational cap is clamped to reported model capacity.
  A conservative UTF-8-byte input estimate includes system/prompt/template bytes,
  a 512-token framing margin and reserved output. Over-budget requests fail
  explicitly instead of silently truncating the objective/security instructions.
  This is an estimate, not exact token counting or proof for arbitrary templates.
- Cancellation/deadline checks surround preflight and generation. Unknown
  completion reasons and remote-origin completions are rejected. Existing bounded
  authorized fallback remains unchanged; no remote/paid adapter was enabled.
- Desktop errors explain metadata, locality and context rejection. A read-only
  code review found no critical/important introduced defects and one minor stale
  approval UI edge after failed worker creation. The edge was verified in source
  and corrected: any failed launch clears displayed preparation/approval.

Protocol sources: [Ollama API](https://raw.githubusercontent.com/ollama/ollama/main/docs/api.md)
and [official response types](https://raw.githubusercontent.com/ollama/ollama/main/api/types.go),
checked 2026-12-08. Preflight is not an OS egress boundary against a compromised
local server or concurrent model replacement. No broader provider-isolation claim.

Focused provider/HTTP/model-lab run: 37 passed, 0 failed, 3 ignored. Six new
provider regressions were observed failing before correction; a real mock-loopback
HTTP test additionally checks the model-only metadata POST. Adding the route first
exposed three exhaustive-match compiler errors in laboratory mocks; explicit
unexpected-route rejection fixed these without relaxing laboratory assertions.

Two existing ignored tests were then explicitly executed against the installed
`qwen2.5-coder:3b`: planning and pricing-from-diagnostics, both passed. The server
reported completion capability, qwen2 architecture, 32768 context and absent
remote-host/model fields. Planning selected three permitted source targets, zero
protected targets (203 output tokens, 86619 ms); pricing produced one validated
target on attempt one (53 output tokens, 41233 ms). No generated code was executed,
no model downloaded and no cloud call made. This verifies these local requests,
not broad model quality, cancellation of server compute, or formal G02 acceptance.

## Regression diagnosis

Full-regression diagnosis: the first post-provider run had 432 passed, 9 failed,
78 ignored. Eight failures were historical laboratory fixture drift: tests included
current `model_http.rs` while demanding the immutable Phase 9E preimage. Those
test inputs now use the exact 9821-byte historical Git blob, SHA-256
`91d2235e489bb00a49484e2cadeda1ae8fabb05d8c8925fe47543f123d5c9b5d`.
All original expected hashes, assertions and production laboratory validators
remain unchanged. Read-only review independently confirmed that provenance and
the correction. The affected laboratory suite then passed 74, failed 0, ignored 34.

The remaining initial failure was the semantic-fallback test's 10-second polling
deadline. The unchanged test passed an isolated diagnostic run in 9.42 seconds;
its assertions and timeout were not relaxed. This timing sensitivity is retained
in the evidence rather than erased. The initial failed full run did not reach the
auxiliary test binary; it is not counted as a successful full regression.

The corrected full run (`--no-fail-fast -- --test-threads=1`) completed with
439 main tests passed, 2 failed, 78 ignored in 651.63 seconds. Its auxiliary
binary passed all 11 tests in 69.63 seconds. All eight historical-fixture failures
and the initial semantic-fallback failure passed in this run. The two failures
were the unchanged 10-second polling deadlines in
`failed_recovery_baseline_restores_durable_candidate_and_explicit_original_can_retry`
and `production_controller_routes_ineffective_test_result_to_fallback_repair`.
Both had passed the previous full run. Diagnostic assertions now include the
last controller state on timeout; deadlines, acceptance assertions and production
execution budgets remain unchanged. This full run is FAILED, not a clean pass.

One bounded diagnostic rerun of those two tests passed recovery and failed routing
(1 passed, 1 failed, 517 filtered out; 41.39 seconds). At the routing deadline,
status was REVIEWING, error was None, and logs showed the authorized fallback
repair had been applied before verified-diff/security review. This establishes
the last observed state, not eventual successful completion or the root cause of
the latency. No deadline, safety assertion, fsync or protection was relaxed to
obtain a pass. The controller timing regression remains unresolved. A read-only
process query found no Node command line identifying these DAKZO fixtures; this
is not proof of process-tree cleanup because Node arguments may omit its cwd.

## Original requirement coverage

[95-row reconciliation](batch1-requirements-reconciliation.csv) preserves original
requirement and acceptance IDs from the 235-row v2.1 catalogue, original text and
phase numbering, source references, evidence and explicit limitations. It covers
the directive's security/provider/recovery dependencies and the original roadmap's
13/14/15 obligations. No original assertion is replaced by these maintenance tests.
Rows marked partial or unverified are not original acceptance passes. Remaining
mandatory Batch 1/gate work is not silently deferred to Phase 24.

## Historical verification ledger at e2e3d4a

| Check | Executed | Passed | Failed | Ignored / not executed |
| --- | ---: | ---: | ---: | ---: |
| Corrected full Rust main suite | 441 | 439 | 2 | 78 ignored |
| Same run, auxiliary Rust suite | 11 | 11 | 0 | 0 |
| Separately authorized local-provider tests | 2 | 2 | 0 | 517 filtered out |
| Final frontend regression | 21 | 21 | 0 | 0 |
| Two-test controller diagnostic rerun (overlaps main) | 2 | 1 | 1 | 517 filtered out |

Focused provider (37 passed), historical-lab (74 passed), initial checkpoints and
diagnostic reruns overlap the above test identities and must not be added to them.
Of the default 78 ignored tests, two were explicitly run; 76 remain unexecuted.
Final `npm.cmd run build` passed TypeScript checking and Vite (34 modules).
The main/auxiliary Rust test binaries compiled successfully with locked offline
dependencies; existing warnings were retained. `cargo build --locked --offline
--release --manifest-path src-tauri/Cargo.toml --bin dakzo-foundation` passed in
3m 26s (21 existing unused-code/mutability warnings). Windows executable:
15,178,752 bytes, SHA-256
`5e1c782a31ad1b97610f336747660af710d01d08a4f47413aec70818f50ef81a`.
This is a compile/build result, not installed-runtime qualification.
No installed desktop/installer or
mandatory G02 production qualification pass is claimed. Logs are retained locally
under ignored `evidence/batch1-*.log`, not uploaded as owner runtime artifacts.

## Dependency finding

The current [GHSA-wrw7-89jp-8q8g advisory](https://github.com/advisories/GHSA-wrw7-89jp-8q8g)
still identifies `glib >=0.15.0,<0.20.0` as affected and `0.20.0` as patched.
The lockfile contains `glib 0.18.5`. It is transitive, not a direct DAKZO dependency.

`cargo tree --locked --offline --manifest-path src-tauri/Cargo.toml --target
x86_64-pc-windows-msvc -i glib` completed with nothing to print: glib is absent
from the configured Windows production dependency graph. Cached exact Tauri
2.12.7, tauri-runtime 2.12.4, tauri-runtime-wry 2.12.5, Wry 0.57.4 and Tao 0.37.3
manifests require GTK 0.18 on Linux/BSD targets. The lockfile chain includes
`tauri -> gtk 0.18.2 -> glib 0.18.5`, with parallel runtime/Wry/Tao GTK paths.
This does not remove the Linux/BSD advisory or qualify Linux execution paths.

The Linux target tree command stopped because offline cache lacks `atk 0.18.2`.
No dependency download, broad upgrade, advisory suppression or incompatible
glib override was performed. A 0.20 override cannot satisfy the 0.18 dependency
family. Compatible remediation remains open pending an upstream-compatible
upgrade/backport and Linux verification. Lockfiles are unchanged.

## Ignored tests

[Exact 78-test inventory](batch1-ignored-tests.csv) records each test, its source,
declared prerequisite, scope classification and disposition. Two local-provider
tests passed in a separate explicit run; the other 76 remain unexecuted, not passes.
Historical owner kits require exact retained fixtures/evidence; internal
crash children must not be invoked independently. The retained repair test with
a host-code fallback is not safe to invoke under this batch's containment rules.
Live qualification requires applicable G02 evidence; ordinary regressions do
not substitute for that evidence.

## Source control constraints

Started with a clean local `main` at `72dd199`; fetched origin. Remote `main`
advanced to `56b8346` with README-only changes. The local development branch
started at `95ef2ea2e6ac00ab8f78357885eefbe8d612f2cb`. Switched to
`development/autonomous-engine`; stable branches, tags and releases remain
unchanged. Origin's deliberately disabled push destination remains `DISABLED`.
No alternate URL push will bypass it. A fresh `git ls-remote origin
refs/heads/development/autonomous-engine` returned no matching ref on 2026-12-08;
the remote development branch is absent, not a verified synchronized commit.
Verified commits remain local for an
owner-operated approved synchronization mechanism.

Local maintenance checkpoints:

1. `19d530939372657d8e67b6686f74b0019e8d48ec` — security boundaries.
2. `5fe666dd3192b6c7c42255446a97ff2eebbd2091` — fresh recovery authorization.
3. This checkpoint, `fix: harden local AI provider preflight and budgets` — provider
   safeguards, historical fixture restoration, diagnostics and consolidated
   reconciliation. Focused verification passed; full-suite timing limits remain.

Final read-only remote check still found no development ref; remote main remains
`56b8346387d2e7e5174f23ea4aac42cd08ec52ff`. Local main remains
`72dd199420838cdba588a9de2dfbcd2836e47bb7`. The historical locked-preview branch
was not present locally and was not created or modified. Whitespace checks passed
and changed-line credential-pattern screening found zero matches; this limited
screen is not a comprehensive secret-scanning certification.

## Remaining blockers and continuation

- **Original gates and scope:** C9 accepts design but leaves G02 pending.
  Continuation inspection resolved the numbering distinction using the Phase 12
  reconciled completion roadmap. Protected G02 evidence remains required before
  major implementation or Batch 2 acceptance; maintenance does not satisfy it.
- **Controller timing verification (resolved in continuation):** the two failures
  recorded above were corrected through native Git resolution with unchanged
  deadlines and assertions. See BATCH1-CONTINUATION.md for fresh full regression
  results. Those passes do not establish production cleanup/performance qualification.
- **Linux/BSD dependency:** glib 0.18.5 remains affected. Exact cached manifests
  establish GTK 0.18 constraints; Linux tree verification was blocked by missing
  offline atk 0.18.2. A compatible upstream correction and authorized Linux
  dependency/target verification are required; Windows graph exclusion is not a
  remediation of the other target.
- **Provider/credential qualification:** required official subscription adapters,
  protected credential storage and live entitlement/cost controls are not supplied
  by this local-only maintenance. Missing official eligibility, authorization and
  G02 proof cannot be replaced by consumer-session tokens or paid API fallback.
- **Synchronization:** origin push remains deliberately DISABLED and the remote
  development ref was absent. Use an approved owner-operated synchronization
  mechanism; do not override this destination.

The 95-row catalogue identifies the original memory, research/personal-assistant,
protected audit/credential and broader recovery obligations still unverified.
They are retained, not silently moved to Phase 24 or declared prerequisites for
later phases satisfied. Production containment, installed-desktop behavior and
the 76 unexecuted specialized tests still require their recorded qualification
conditions. Existing controller, scheduler, rollback, review/approval/export and
local model architecture remain in place; broad operational preservation is not
claimed beyond the executed regression evidence.
