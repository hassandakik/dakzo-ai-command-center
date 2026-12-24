# Batch 1 continuation — 2026-12-08

## Executive status

Continued from `e2e3d4a305b7e514735a85e59c699c919c55f1da`; no completed
implementation was restarted. This report supersedes the current-status claims
in [the historical checkpoint](BATCH1-IMPLEMENTATION.md), not its retained evidence.

| Workstream | Implemented / integrated | Verified / qualified |
| --- | --- | --- |
| 13 Security | Existing maintenance retained; absolute Git resolution and safe diagnostic bounds added | Maintenance regression verified; production identity, credential and audit qualification incomplete |
| 14 Containment/recovery | Existing controller, Podman and durable recovery retained; checkpoint launcher latency corrected | Both previously failing controller tests pass unchanged; G02 and full containment/recovery qualification blocked |
| 15 Providers | Existing Ollama metadata, budgets, strict proposals and authorized fallback retained | Regression verified; official subscription integrations and complete resource/allowance management incomplete |

Batch 1 remains **partial, not formally qualified**. Batch 2 major implementation
cannot safely begin under the mandatory gates. No gate was waived, no production
release was created and no installed executable was replaced.

## Corrections and cause

`src-tauri/src/development/checkpoint.rs` is the only production source changed:

- Instrumented checkpoint subprocesses showed repeated Git for Windows
  `cmd/git.exe` launcher cost, not a stalled controller or missing state transition.
  One unchanged routing run took 8.59 seconds; its 31 Git calls consumed roughly
  6–7 seconds. Read-only calls commonly took 170–210 ms and commits about 320 ms.
  The extra startup cost left insufficient margin under the existing 10-second
  poll deadline when the suite was loaded.
- Checkpoint operations now resolve absolute PATH entries, reject redirected
  installation ancestors, and select the unique native Git executable in the
  same recognized installation. Here that is `ucrt64/bin/git.exe`. Unknown or
  ambiguous regular layouts retain their resolved launcher. Relative-only PATH
  and redirected installations fail closed; workspace/CWD executable search is
  excluded. Non-Windows selection is unchanged.
- Corrected measurements commonly showed 110–140 ms read-only calls. All Git
  operations, ancestry/content checks, restricted environment, flushes, controller
  budgets, test assertions and poll deadlines remain unchanged. Timing probes
  were removed from production source.
- A separate regression exposed a panic when a multibyte Git error crossed the
  1,000-byte diagnostic cap. Truncation now backs up to a UTF-8 boundary.
- Resolver regressions cover native selection, relative-path rejection, absent
  and ambiguous native fallback, launcher junction rejection and native-binary
  junction rejection. Synthetic executable files are never executed.

Two resolver tests were observed failing before implementation. The multibyte
test separately reproduced the exact prior panic before correction. Final focused
checkpoint tests: 7 passed, 0 failed, 0 ignored. A separate read-only code review
found no critical/important defect; its two optional coverage gaps were addressed.
That review is not the independent reviewer authority required by C9.

This preserves planning, dependency ordering, repair/fallback, protected tests,
checkpoint rollback, restart recovery, cancellation, review, approval, export and
local-only provider policy within the executed regressions. It does not prove
installed-runtime preservation or same-user executable replacement resistance.

## Verification ledger

Final full regression on the corrected source completed successfully.

| Final executed run | Executed | Passed | Failed | Ignored |
| --- | ---: | ---: | ---: | ---: |
| Rust main | 444 | 444 | 0 | 78 |
| Same run, auxiliary Rust | 11 | 11 | 0 | 0 |
| Frontend `npm.cmd test` | 21 | 21 | 0 | 0 |

The final full Rust run took 415.70 seconds (main) and 53.01 seconds (auxiliary),
exit 0. There are 476 passing executed tests across these disjoint final suites.
The earlier clean main run passed 443 in 398.11 seconds and auxiliary 11 in
51.45 seconds, before the additional UTF-8 regression. Focused runs (5 initial
controller/resolver tests and 7 final checkpoint tests) overlap final identities;
do not add them or repeated full runs to the final totals. Historical failed
runs and expected red tests remain evidence, not passes.

Commands: `cargo test --locked --offline --no-fail-fast --manifest-path
src-tauri/Cargo.toml -- --test-threads=1`; `npm.cmd test`;
`npm.cmd run build`; `cargo build --locked --offline --release --manifest-path
src-tauri/Cargo.toml`.
TypeScript and Vite passed (34 modules). The final Rust test build retained ten
existing unused-code/import warnings. Final release compilation passed, exit 0,
in 2m 12s with 21 existing unused-code/mutability warnings. This is a build result,
not installed-runtime qualification. Raw logs remain in ignored
`evidence/batch1-*.log`, excluded from synchronization.

Built Windows executable: 15,177,216 bytes, SHA-256
`3fc1f52e178fffc33653605282e38e29b348fe143c27a95c996eca6205d97d3c`.
No executable or installer payload is committed.

The [78-test inventory](batch1-ignored-tests.csv) remains applicable. All 78 are
ignored in the default run. Two were explicitly executed and passed at the prior
provider checkpoint, not rerun here; the remaining 76 still lack their required
owner fixtures/authorization or specialized prerequisites. Crash-child tests are
not standalone tests. The retained repair test permitting direct host-code
fallback must not run under this batch's containment rules. No new G02,
installed-desktop, installer, power-cut, network-isolation or model-quality
qualification is claimed.

## Roadmap reconciliation

The original v2.1 roadmap (00–23) remains normative for original requirement
text, acceptance assertions and enforced-from timing. The located Phase 12
reconciled planning roadmap assigns completion ownership to 12–25, explicitly
without overriding those original constraints. These are two different columns,
not competing replacement requirement sets.

[Complete 235-row crosswalk](batch1-roadmap-crosswalk.csv) preserves every original
ID, approved requirement and acceptance assertion verbatim, plus original primary,
feature-test and enforced-from phases. All 235 IDs, texts, acceptance IDs and
original primary phases matched the original catalogue; zero mismatches or
duplicate IDs. Working assignments are provenance-labelled planning metadata,
not proof that any feature, amendment or gate has been accepted.

The working phases are: 12 reconciliation; 13 protected identity/policy/audit;
14 containment/recovery; 15 providers; 16 orchestration; 17 coding;
18 developer/infrastructure integration; 19 memory; 20 desktop/personal assistant;
21 continuous operation/connectors; 22 mobile; 23 system builder;
24 integrated qualification; 25 release acceptance. The working dependency
matrix requires 13 after 12, 14 after 13, 15 after 13/14 and 16 after 15.
Original recovery/memory/research obligations therefore remain represented;
Phase 24 cannot absorb or postpone mandatory earlier safety gates.

Source: owner project materials, `DAKZO-Phase12-Reconciled-20261201T075126Z/docs/phase12`:
`FINAL_IMPLEMENTATION_ROADMAP.md` SHA-256
`9c1d9c7da584ada10b7ed475a405e7a8d382e43d9cb00e4cbe91614eefcab7cc`;
`REQUIREMENTS_TRACEABILITY_MATRIX.csv` SHA-256
`f2018f607d5428a87fd3239617893a83638df83de5df8013cf428d781ea14e61`.
These historical assignments do not supersede the later accepted C9 graph.
The earlier report's request for a new numbering decision is withdrawn.

[102-row implementation reconciliation](batch1-requirements-reconciliation.csv)
now includes all 51 requirements assigned to the three working phases:
17 in 13, 16 in 14, 18 in 15, plus original recovery/memory/research and related
dependencies. Each row retains status, source references, evidence and limits.
No entire original requirement is newly declared qualified.

## G02 assessment and exact outstanding prerequisites

Re-read the accepted C9 owner record, candidate contract/effective graph,
historical qualification manifests, review references and Phase 12 risk register.
The C9 candidate SHA-256 is
`526a12e51a1e6e6a778e86357113985b655880d2691b9c506ea77442b1a14fef`;
independent review SHA-256 is
`f3b11b0f217206373ee4add4e3153f3bcb99f7b44b8b352f33693dabc8659240`;
effective graph SHA-256 is
`faee008ff16e0d189dbdc6a11f86d1106053c0fde76fb477a958113d6fe8b536`.

Owner acceptance on 2026-12-02 accepts G00/G01 **design**, explicitly not protected
gate envelopes or G02 clearance. Its protected authority remains pending.
No later qualifying protected clearance was found in the scoped materials.

`G02_PRE_MAJOR_FEASIBILITY` has exactly 61 direct prerequisites:

| Exact prerequisite family | Count | Required evidence |
| --- | ---: | --- |
| `G01_SIGNED_DECISION` | 1 | Independent protected decision; design acceptance alone is insufficient |
| `F00:host:PASS` | 1 | Host binding, C8 verified inventory and OWNER_F00, independently reviewed |
| F04 and F05 PASS for vm-worker, approval, renderer, parser, witness, synthetic | 12 | Actual isolation/recovery results, case reviews and applicable early metrics |
| F04 and F05 DISPOSITION for native-worker, local-model, chatgpt, codex, claude, git, neon, render, vercel, docker, email, calendar, browser, speech, power, iphone, installer, business, installer-msi | 38 | PASS or exact permitted unavailable/owner-DEFER_DISABLED path; no silent omission |
| F06 local-model; F01 chatgpt; F02 codex; F03 claude; F10 git; F07 power; F08 iphone; F09 installer and installer-msi DISPOSITION | 9 | Capability-specific feasibility or permitted owner disposition |

`G02_PRE_MAJOR` additionally requires `PRE_MAJOR_EVIDENCE`:
`CASE:R5-AT-10-08-S01@planning` and
`CASE:R5-AT-V2-10-08-S01@planning`, and a recorded independent reviewer PASS.
The broader `G02` retains its remaining capability and connector obligations.

F04 vm-worker specifically requires identity, filesystem, process, network,
authority, credential and independent-stop case reviews plus M01/M03/M12/M21.
F05 vm-worker requires durable, unknown-effect, witness, stop and restore case
reviews plus M01/M03/M04/M08/M09. Local account ACL demonstrations, ordinary
unit tests and version queries do not satisfy those production-boundary cases.

C9 requires the protected authority/registry and witness bindings, pre-build
commitment, actual artifact/provenance verification, benchmark binding, exact
owner ARTIFACT_RUN_PERMISSION, raw trials and independent results. The public
fixture/contract self-tests are design checks, not qualifying runtime evidence.
Its narrow 52 N/A subjects do not waive safety tests, missing permission or an
unavailable entire backend. No envelopes, signatures, holdouts, permissions,
waivers or reviewer outcomes were fabricated.

Authorized read-only prerequisite checks found WSL 2.7.14.0, Ubuntu-24.04
running as WSL 2, Podman 4.9.3 and cached tauri-build:1, rust-build:1 and
typescript-vite-build:1 images. Initial sandbox access denial was resolved by the
approved read-only check, not a policy bypass. No container was launched, image
pulled, model downloaded, account created, firewall changed or external API called.
These observations do not verify image provenance, limits, network isolation or
offline cache completeness.

Historical 11A–11F evidence remains bounded. The accepted status and risk records
explicitly leave 11E-04 same-user approval, 11E-05 restart audit anchoring,
11E-06 independent stop, 11E-07 production containment, 11E-08 supply-chain and
11E-09 hostile-renderer risks open. The F04-A account-kit README itself limits
its synthetic ACL probe and requires account creation/admin execution; it was
not rerun under read-only prerequisite authority.

## What remains incomplete

| Workstream | Actual remaining work | Blocking condition / next authorized prerequisite |
| --- | --- | --- |
| 13 | Production principal isolation/authenticated IPC and genuine owner presence; protected expiring/revocable grants and policy authority; Windows secret storage/provider separation; sensitivity classification and approved context release; protected external audit anchor/history and recovery | C9 protected G01/F00/F04/F05/authority setup and exact prototype permissions, independent evidence and G02 decision; then production implementation. Local hashes are not tamper-proof against local-storage control |
| 14 | Qualified backend process-tree/independent stop and cleanup under load/crash; complete negative network/escape tests; dynamic concurrency and CPU/RAM/storage reserve management; generalized external-effect reconciliation and checkpoint restoration qualification | Actual F04/F05 bound artifacts and reviewed runtime evidence. WSL/Podman availability and mock/fixed-profile tests are insufficient. No uncontrolled host fallback |
| 15 | Official subscription eligibility/authentication and replaceable adapters; allowances/reset/reserves and zero-spend enforcement; full capability/benchmark/resource model selection, model load/unload and controlled upgrade; cloud-dependent queues/reconnect and session recovery | F01/F02/F03/F06 and shared F04/F05 dispositions plus approved scopes/credentials. Unsupported providers stay disabled; consumer access is not API permission and unknown cost is not zero |

These are still Batch 1 obligations, not work silently moved to 16–25. Existing
bounded implementations reduce the gap but do not close whole requirements.
No further gated major feature was implemented merely because unit tests pass.

The glib advisory remains open for the GTK dependency family: transitive
`tauri -> gtk 0.18.2 -> glib 0.18.5`, with parallel runtime/Wry/Tao paths.
The [current advisory](https://github.com/advisories/GHSA-wrw7-89jp-8q8g)
still affects >=0.15.0,<0.20.0 and patches 0.20.0. A fresh locked/offline Windows
inverse graph printed no glib dependency. Prior Linux graph verification stopped
on missing offline atk 0.18.2. No compatible upgrade/backport was established;
forcing 0.20 cannot satisfy GTK's 0.18 constraint. No suppression or unrelated
upgrade was made. Linux/BSD compatible remediation/verification remains required;
Windows exclusion is not a fix for those targets.

## Local checkpoint and synchronization

Branch: `development/autonomous-engine`. Origin fetch identity was verified and
fetched; its default push URL remains exactly `DISABLED`. Fresh read-only remote
inspection found no development ref. Remote main is
`56b8346387d2e7e5174f23ea4aac42cd08ec52ff`; local main remains unchanged.
No force push, alternate-URL push, main/release change or deployment occurred.

History retained: `19d5309` security; `5fe666d` recovery;
`e2e3d4a` providers; this continuation adds verified checkpoint corrections and
requirements/gate reconciliation. The commit containing this report is the
continuation checkpoint; its exact ID is reported after committing.

The existing owner GitHub-Sync-v1 kit was inspected, not executed. It pins an
obsolete main base and publishes main, development/phase11e-qualified,
locked-preview and a tag. It is not an approved mechanism for this development-only
checkpoint. Do not modify or reuse it to bypass DISABLED. Synchronization needs a
separately approved owner-operated mechanism targeting only the exact development
commit; verify the remote ref and source readback afterward. No runtime logs,
archives, credentials, databases, models, caches or generated workspaces are staged.

Whitespace and single-file Rust formatting checks passed. A limited
changed-content credential-pattern screen found zero matches; this is not a
comprehensive secret-scanning certification.

## Continuation boundary

Next safe qualification step is to establish the missing C9 protected authority
and exact F00/prototype permissions with the designated owner/reviewer, then run
the bound feasibility cases and resolve their results. Source maintenance can
continue without claiming clearance; major Batch 2 work cannot.

After Batch 1 gates and remaining work are genuinely complete, retain the mapped
16–25 obligations: orchestration, general coding, integrations, memory,
desktop/personal assistant, continuous operation/connectors, mobile, system
builder, integrated final qualification and final release acceptance. Earlier
security/recovery/provider obligations and original gate timing remain binding.
