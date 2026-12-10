# Targeted correction checkpoint — 2026-12-10

Original correction base: `98791ce593cf1cff7905e721e2b3c8df2a8f9f85`.
Continuation base: `e3e6e3d83e5a41953b1bcc0aec356e8c8dba8150`, development branch only.
**Offline implementation/review preparation; not protected authorization or G02 PASS.**
Current exact bytes are indexed in `G02-TARGETED-CORRECTIONS.json`. Historical
review ZIPs, continuation manifest, accepted graph, 235 requirements and roadmap
are unchanged. No real inventory, account creation, service installation, ACL or
execution-policy change, cloud deployment, credential enrollment or paid call ran.

## Review findings and actual disposition

Both Downloads review files were read completely. Their findings were checked
against source and the accepted contracts, rather than treated as instructions.
They explicitly do not establish reviewer independence or execution permission.

| Finding | Correction/evidence | Remaining limit |
| --- | --- | --- |
| T01 F00 collector | Correction proposal under `qualification/f00/`; bounded concurrent pipe capture, deadlines, redaction and direct-child cleanup now tested with inert Windows children; old collector/archive untouched | **Partially addressed:** positive physical-media association, descendant ownership, actual provider/ACL behavior and protected admission remain unqualified/incomplete. Revised method needs exact review/permission and protected pre-run record; collection stays unconditionally blocked. Historical four-defect report itself was not found; no closure of invented historical wording |
| T02 account readback | Shared `account-readback.ps1`; fresh exact Name/SID, strictly Boolean disabled state, Users-only direct groups, second identity/state read; revised A/B in `ACCOUNT-CORRECTION.md` | Two scripts and two procedure blocks parse; 27 behavioral cases are **not green-verified**, blocked by execution policy. No account created. Changed A/B require fresh exact approval |
| T03 key separation | Canonical DER identity checks exclude receipt key from both roots and every enrolled producer/reader/reviewer | Synthetic keys only; actual custody/eligibility not established |
| T04 derived state/recovery | Explicit dual-signed offline genesis, no automatic state recreation; authenticate complete ordered history and replay registry/revocation/consumption transitions before admission/readback/checkpoint, compare stored derived state; mismatch fails closed | Does not repair corruption or authenticate an empty database as a genuinely new deployment. Complete matching rollback still needs a surviving independent observation |
| T05 current authorization | Live clock, signed issuer-key epoch, current checks after durability barrier; expiry/revocation/same-key rotation reject response; fresh time read after replay | Future trusted clock/registry/service boundary remains unqualified. A recorded proposal is never a new execution grant |
| T06 continuity | Exact one-sided versus matching rollback limitation and initial-record proposal in `G02-BOOTSTRAP-CLARIFICATION-PROPOSED.md` | **Unresolved operational qualification**, not closed by a local hash chain or another same-admin database |
| T07 bounded replay | At most 16 envelopes per page, SQL-side bounds on all fetched variable-length metadata, 8 MiB cumulative envelope cap, 10,000 record cap, pre-commit byte reservation; complete verification before signing | Cloudflare CPU/quota/production durability trials still gated. Exhaustion fails closed; no automatic namespace reset, truncation or upgrade |
| T08 bootstrap/eligibility | Narrow proposed initial-ceremony clarification with exact graph edges, P12-OD-B alternative reviewer, separated technical review/enrollment/admission | Proposal needs eligible independent review and owner acceptance; no fabricated enrollment or waiver |

Witness regression testing also found and corrected two follow-on defects: lookup
time was captured before potentially expensive replay, and oversized non-envelope
SQL fields could be materialized before rejection. Both had failing-then-passing
regressions. A further regression verifies that checkpoint signing is withheld if
the captured history is rolled back during its durability wait. The engineering
reviewer was a development subagent, **not** an
eligible independent C9 reviewer. Its follow-up review did not complete; no
second-pass independent or agent approval is claimed.

### Compatibility and scope

The witness remains an offline candidate; both Worker handlers are still unconditionally
locked. `Ledger` now opens existing explicitly initialized storage; `initializeLedger`
requires a dual-signed `OFFLINE_CANDIDATE_GENESIS` ceremony. This primitive neither
verifies human eligibility nor authorizes creation of a real deployment. Existing
draft databases without the genesis table fail closed; no live migration is supplied.
Command and lookup bodies now require signed `issuer_key_epoch`; `append` takes a
trusted clock function, not a captured time. Old draft envelopes are not silently
upgraded. Root authority is pinned to the deployment configuration/epoch; root
rotation needs separately reviewed migration. Keep historical source and records.

Full schema-9 parent-proof admission, protected registry retrieval, owner grant
validation, stop/lease-generation state machine, protected Windows services/IPC,
independent emergency stop and real checkpoint custody are not implemented by
these corrections. Their original requirements remain mandatory. Historical
application results (476 passing) are not new evidence and were not rerun because
no production application source or dependency lock changed.

## Continuation verification

The current F00 suite executed **28 tests: 28 passed, 0 failed, 0 skipped**. Eighteen
retained cases use synthetic files/inputs, seven launch fixed inert Python children
on Windows, and three test completion-race/cleanup paths using process/thread doubles.
No collector main, PowerShell inventory, CIM, hardware query or actual account
operation ran. New transport tests first failed; an engineering review then found
and reproduced a late-reader-error success race and unsanitized reader-start error.
Both were corrected and the complete affected suite passed. The development
reviewer is not an independently eligible C9 issuer. No production application or
witness source changed, so their passing suites below were not repeated.

Windows account behavioral verification remains blocked: effective policy is
`Restricted`, all five scopes `Undefined`. No dynamic-script workaround, policy
change or alternative runner was used. The exact one-process test permission and
reviewer decision are consolidated in `G02-BOOTSTRAP-CLARIFICATION-PROPOSED.md`.
The proposed F00 method hash changes with the code; its validity window is not
extended and no old approval is reused. Existing archives/continuation manifest
and all accepted requirements/gates remain unchanged. No new review ZIP is made.

## Prior-checkpoint verification record (e3e6e3d; not rerun)

- Affected Node suite: `node --test qualification/g02/*.test.mjs qualification/cloudflare-witness/*.test.mjs` — **63 executed, 63 passed, 0 failed, 0 cancelled, 0 skipped, 0 todo**. This includes 40 ledger, 1 locked-handler and 22 retained qualification tests; intermediate runs are not added again. SQLite experimental warning remains visible.
- `node --check` on ledger and Worker: passed. PowerShell AST: both new scripts and both proposed creation blocks, **0 parse errors**. Syntax is not runtime proof.
- PowerShell behavioral suite: ordinary `-File` run denied before execution. A subagent then attempted an in-memory test-only invocation; it returned **27 failed / 0 passed** because the implementation was not yet present. That workaround was stopped, not accepted as compliant verification. No policy was changed and no account command ran. The completed implementation still needs a policy-compliant synthetic test run; do not run account creation first.
- F00 synthetic suite: **18 executed, 18 passed, 0 failed, 0 skipped** using the already installed absolute Python path with `-I -B`. It imports definitions and uses synthetic temporary files only; no collector main or hardware query. Unicode and truncated-sleep corrections also have failing-then-passing regressions. The new method is a separate unapproved proposal, not an extension of the original December 16 packet.
- The F00 development subagent also ran `npm.cmd test`: **21 frontend tests passed, 0 failed/cancelled/skipped/todo**, exit 0. No rerun or application-regression credit is added; the historical 476-test suite was not repeated. Its preceding `npm test` entrypoint was blocked by PowerShell policy.

## Existing reviewer handoff (reuse; owner decisions are in the clarification)

Reuse the existing package, do not make another ZIP. Only the owner uploads the
selected project files through already available no-extra-cost review access.
No upload is performed by Codex. Full local paths:

1. `C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\evidence\g02-cloudflare-review-20261209\DAKZO-G02-Cloudflare-Review-20261209.zip`
2. `C:\Users\firas.HASSAN\Downloads\DAKZO AI COMMAND CENTER\DAKZO-Phase12-Owner-Approved-Review-Packet.zip`
3. `C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\qualification\cloudflare-witness\CONTINUATION-MANIFEST.json` (historical supplement, not current source index).
4. `C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\docs\G02-TARGETED-CORRECTIONS.json` and every current relative path in its `artifacts` list, resolved beneath `C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\`.
5. `C:\Users\firas.HASSAN\Downloads\TARGETED-REVIEW.md` and `TARGETED-REVIEW.json` (technical input, not authority).

The new manifest excludes private hardware, keys, passwords, cookies, logs and
databases. Check disclosure before upload. If archive inspection is unavailable,
the reviewer must say NOT_INSPECTED rather than infer a PASS. The private ZIP
already contains the accepted C9 baseline, inherited R6/C8 and older F00 packet;
the current F00 files are a replacement proposal for review, not a new approval.

Copy/paste reviewer instruction:

```text
Perform a targeted DAKZO correction and initial protected-authority ceremony review,
not the final product audit. Do not author the implementation, execute inventory,
change accounts/policies/services, create real keys, deploy, spend, or sign on
anyone else's behalf. Use only existing no-additional-cost review access.

First disclose actual reviewer/session attribution, relevant authorship involvement,
competence and tool limitations. Apply P12-OD-B and accepted C9/R6/C8: an independent
non-authoring alternative to Claude is permitted for intermediate review; a separate
AI session alone does not establish eligibility. Identify evidence needed for the
owner's eligibility confirmation and later protected issuer enrollment separately.

Hash the current files against G02-TARGETED-CORRECTIONS.json; preserve historical
ZIP and continuation-manifest hashes. Review exact current source, not the older
archived collector/ledger. Trace accepted C9, R6 sections 1–3/5–6, C8 C02/C03 and
P12-OD-B from their actual files. Reuse genuine G00/G01 design evidence only within
its original scope. The unsigned ChatGPT findings are technical input, not authority.

Independently verify T01–T08 and the new correction tests. Give separate verdicts
for the four F00 defect categories, account readback, receipt-key separation,
authenticated replay/derived state, expiry/epoch races and bounded recovery. Mark
PowerShell runtime verification incomplete until actually run through a compliant
runner; do not change or bypass execution policy. Reconcile hardware fields that
remain UNKNOWN; do not manufacture an SSD association or capability.

Review G02-BOOTSTRAP-CLARIFICATION-PROPOSED.md clause by clause. Distinguish the
acyclic accepted graph from a circular operational demand for a fully qualified
witness before initial enrollment/F00. Return exact minimal interpretation or
amendment text and real initial-record custody requirements. Do not waive records
or authorize a gated witness prototype early. Assess matching host/cloud rollback
against the required failure model and name any genuinely available independent
surviving observation; otherwise retain the blocker. No automatic witness deferral.

Return REVIEW.md and REVIEW.json containing: inspected hashes and missing inputs;
reviewer attribution/independence/eligibility evidence and limitations; per-finding
CONFIRMED_FIXED / REVISIONS_REQUIRED / UNVERIFIED with file/line evidence; exact
commands and executed/passed/failed/skipped counts; clause-specific bootstrap
ACCEPT/REVISE/UNRESOLVED with contract citations; revised F00 method verdict;
remaining exact owner/custodian actions. Include authorizes_execution:false,
protected_enrollment_established:false unless genuine externally verifiable records
actually establish it, and an explicit distinction between technical review and
formal gate admission. Do not fabricate identity, signatures, independence, PASS
records or external test results. Return files to the owner; no external upload.
```

After review, renew exact A/B permissions only for corrected bytes and satisfied
prerequisites. Resolve compliant account-test execution and the initial-record
ceremony before any real account/enrollment/F00 operation. Preserve the existing
primary Windows account. There is no request to repeat Python or Cloudflare setup.

## Qualification status

The established **61-item pre-major feasibility inventory** remains **0 satisfied /
0 pending-actionable / 61 blocked** under the existing status definitions. This is
not a claim that the broader `G02` aggregate has only 61 edges: its additional
aggregate/disposition obligations remain in the unchanged graph. No new protected
decision was admitted. Batch 1 gained corrected offline prerequisite infrastructure;
its qualification is incomplete. Batch 2 cannot safely begin past its mandatory gate.
