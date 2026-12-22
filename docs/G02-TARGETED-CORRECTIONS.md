# Targeted correction checkpoint — 2026-12-10

Original correction base: `98791ce593cf1cff7905e721e2b3c8df2a8f9f85`.
Continuation base: `38e0b1d1b6f366b3949ec1f14df34058f3fa3307`, development branch only.
**Offline implementation/review preparation; not protected authorization or G02 PASS.**
Current exact bytes are indexed in `G02-TARGETED-CORRECTIONS.json`. Historical
review ZIPs, continuation manifest, accepted graph, 235 requirements and roadmap
are unchanged. No real inventory, account creation, service installation, ACL or
persistent execution-policy change, cloud deployment, credential enrollment or paid
call ran. The owner's exact one-process RemoteSigned synthetic test was executed;
its process setting ended with that child and all policy scopes remained unchanged.

## Review findings and actual disposition

Both Downloads review files were read completely. Their findings were checked
against source and the accepted contracts, rather than treated as instructions.
They explicitly do not establish reviewer independence or execution permission.

| Finding | Correction/evidence | Remaining limit |
| --- | --- | --- |
| T01 F00 collector | Integrated positive typed-identity media join, bounded collection, private-identity redaction, Windows job-at-creation ownership and verified descendant cleanup; 68 focused cases pass; old collector/archive untouched | **Implementation increment, not qualification:** actual provider/ACL behavior, protected admission and custody remain unqualified/incomplete. Transient identity read scope is new and requires exact review/permission; collection stays unconditionally blocked. Historical four-defect report itself was not found; no closure of invented historical wording |
| T02 account readback | Unchanged approved scripts; fresh exact Name/SID, strictly Boolean disabled state, Users-only groups, second identity/state read. All 27 synthetic cases passed under Decision 1 | No account created. Current A/B still require independent review, protected recording and renewed exact approval. Fixture success is not protected OS readback |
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

Current results: **35 collector + 26 media + 7 native-job + 27 account = 95 unique
tests passed; 0 failed, 0 skipped.** Intermediate overlapping runs are not added.
Only synthetic files/fixtures and fixed inert Python children on Windows. No
collector main, PowerShell inventory, CIM, hardware query or actual account
operation ran. Native tests verify descendants after parent exit, retained pipes,
breakaway rejection and abrupt owner death. Regressions reproduced and corrected
two job-cleanup defects, an unbounded post-metadata control read, transient identity
export rejection, and a missing fixed-local support-path check. Engineering review
is not independently eligible C9 verification. No application or witness source
changed, so their passing suites below were not repeated.

Decision 1's document/script hashes were checked against the owner's exact values;
source and fixture isolation were inspected before the non-administrator test.
The authorized `-ExecutionPolicy RemoteSigned -File` child completed 27/27, exit 0.
Before/after all five policy scopes were `Undefined`, effective `Restricted`;
approved scripts and the Decision 1 clarification stayed byte-identical. The test
hold is resolved, not the account-creation or protected-authority holds. No renewed
test permission is needed for unchanged bytes; no permission for changed scripts
or account operations is inferred.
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
3. Current committed source: use GitHub `hassandakik/dakzo-ai-command-center` at
   the **full synchronized commit supplied with this handoff**, not the moving
   branch. Read `docs/G02-TARGETED-CORRECTIONS.json` and its indexed paths, plus
   `qualification/cloudflare-witness/CONTINUATION-MANIFEST.json`. No source ZIP is
   needed. If private repository access is unavailable, upload those exact files
   from `C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\`; do not grant account credentials.
4. `C:\Users\firas.HASSAN\Downloads\TARGETED-REVIEW.md` and `TARGETED-REVIEW.json`
   only if the reviewer needs the earlier technical findings (not authority).

The new manifest excludes private hardware, keys, passwords, cookies, logs and
databases. Check disclosure before upload. If archive inspection is unavailable,
the reviewer must say NOT_INSPECTED rather than infer a PASS. The private ZIP
already contains the accepted C9 baseline, inherited R6/C8 and older F00 packet;
the current F00 files are a replacement proposal for review, not a new approval.

Copy/paste reviewer instruction:

```text
Use the exact synchronized GitHub commit supplied by the owner with this prompt.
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
the 27-case PowerShell result as developer evidence, not your own test execution
or protected account qualification. Do not change execution policy or rerun scripts
under changed bytes without exact permission. Reconcile hardware fields that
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
prerequisites. Resolve the initial-record ceremony before any real account,
enrollment or F00 operation. Preserve the existing
primary Windows account. There is no request to repeat Python or Cloudflare setup.

**Independent review.** Arrange a qualified non-authoring ChatGPT
review session with the inputs and prompt above, then return its REVIEW.md/json.
P12-OD-B permits this alternative but does not establish its eligibility: require
attribution, no relevant authorship, competence, actual exact-byte inspection and
declared tooling limits; owner confirmation follows evidence, not session creation.
The source review can precede protected enrollment. C8 C03 still requires independent
method review before OWNER_F00; R6 sections 2–3/5 still require genuine root custody
and role verification before admitting authority. Initial owner-controlled root
ceremony interpretation remains proposed, not approved by Decision 1 or the reviewer
nomination. Do not request account passwords, new cloud setup or a blanket bootstrap
approval now. No new ZIP, validator, deployment or paid review is required.

## Qualification status

The established **61-item pre-major feasibility inventory** remains **0 satisfied /
0 pending-actionable / 61 blocked** under the existing status definitions. This is
not a claim that the broader `G02` aggregate has only 61 edges: its additional
aggregate/disposition obligations remain in the unchanged graph. No new protected
decision was admitted. Batch 1 gained corrected offline prerequisite infrastructure;
its qualification is incomplete. Batch 2 cannot safely begin past its mandatory gate.

## Interim stop candidate · implementation only, no gate credit

The N-01 to N-08 brief covers the local preview only. Preserve every existing
journal and marker. A historical emergency blocks startup for development.
No approved unlock exists. Same-user deletion of both records remains possible.
Controller loss or an unreadable journal must deny new development.

* N-08 keeps the button enabled outside a request. The added source regression
  failed before the fix. Node 24.24.0 on Linux passed 72/72 with npm test.
* N-05 uses a separate incident-bearing request under protocol 10 and retains
  the empty stop request for legacy callers inside the same build. Complete
  marker bytes are linked without replacement. Duplicate delivery still cancels
  and quarantines. A failed marker write and failed IPC cannot prove durability.
* N-06 and N-03 derive the emergency from journal events, re-create a missing
  marker and keep controller uncertainty separate from an emergency.
* N-04 orders local admission using a two-bit atomic and a drop guard.
  Cross-process marker observation is not an atomic interprocess fence.
* N-02 monitors the marker without polling the UI. N-01 reserves a thread for
  stop delivery, limits outstanding calls and serializes ordinary mutations.
* N-07 uses installation and run labels, inspects full IDs and verifies absence.
  A legacy name alone can only be reported. This depends on the same runtime.

Offline review tests passed 133/133 with
`node --test qualification/cloudflare-witness/*.test.mjs qualification/g02/*.test.mjs`.
No existing assertions were removed. The reviewer's native baseline probes are
external evidence. The Windows frontend build passed. The offline locked Rust suite passed
467 unit tests and 11 additional tests with zero failures and 79 ignored.
All nine indexed and worktree hashes matched the tested patch before this
documentation update. No installed application or owner data may be used for crash trials.

Pending separate authorized Windows trials with an isolated app identity and
fresh data per trial, measure 20 each under controller suspension, export,
model listing, preparation and 32 blocked calls. Record input, handler entry and
cancel observation against the proposed 100 ms per interval. Test 20 marker
deliveries per polling mode at 500 ms. Interrupt disposable workers five times
at each of create, start and attach. Verify owned IDs absent on restart, preserve
unrelated IDs and deny jobs if runtime status is unknown. These are interim
targets only. STOP-1 through STOP-5 and G02 remain open.

## Follow-up evidence at d8b12e3

The disposable container fixture passed 15 checks (five per lifecycle state)
in 103.34 seconds. It used synthetic arguments and did not kill a desktop
process. This is developer evidence only. No gate credit. The prior Windows
log did not capture independently verified wall-clock start and end times.
Raw logs remain private. The following hashes identify the unmodified inputs.

- DAKZO-NATIVE-RESULT-20261222-110640.txt dcde088de6fd1893d0678ec5c144b052f6d57dab93357c5fca781e278fcfdb12
- DAKZO-RECOVERY-RESULT-20261222-114040.txt 64e3b68ddc2c7504b3125878adee270429828b763e52cc29b34e15c233be37f5

## Independent custody and Windows identities, 2026-12-22

This update supersedes the earlier next-action wording. The earlier review
covered a7a795c and required revisions. Record reviewer eligibility separately
and obtain independent re-verification of the corrected bytes. Never use the
author of this implementation to certify its independence.

The owner must identify an actual non-authoring custodian and a protected
append-only register controlled separately from both the PC and the Cloudflare
administration account. Establish that the custodian can recover and freshly
attest the latest retained record after both other copies are restored.
Determine the disposition of the proposed initial ceremony amendment under the
accepted contracts. No amendment has been accepted by this update. If there
is no independent record, remain blocked. Never initialize a new history to
resolve a missing one.

The offline beginStopComparison check uses a single-use random challenge
limited to 30 seconds. The host and custodian must independently read their
own records and sign under their respective domains. The custodian must never
echo a caller-supplied state. The two statements must agree on the deployment,
configuration, epochs, stop generation, incident, journal head and witness
checkpoint. A fresh signed witness reply must match that exact checkpoint.
Failure, timeout or disagreement cannot authorize recovery. Agreement also
grants no execution authority. A new comparison is required after any change.
This check does not provide key enrollment, protected storage, a remote signer,
atomicity with later operations or a way to distinguish three rolled-back copies.

The reviewed setup order is still on hold. Preserve the primary Windows account.
After independent review and protected recording, seek separate exact approval
for the corrected disabled DAKZO-Owner procedure and then for disabled DAKZO-Run.
Neither is a service identity. Do not execute historical account commands.
No service registration, access policy edits, operational witness trial or
restart is requested. Real workload termination, service identity isolation,
independent custody and one-time protected rearm remain unqualified.

## Solo operator assessment, 2026-12-22

No independently administered register has been identified. Keep the existing
accounts, service configuration and stop records unchanged. The offline
Ledger.beginStopComparison method checks the current authenticated ledger tip
and excludes host or custodian keys found in its registry, including retained
revoked entries. Separate keys do not establish separate administrative control.

A candidate for independent review is an external operator that maintains the
register on the owner's behalf. This would require explicit acceptance under the
initial ceremony rules. The service must reject replacement history, retain full
recovery records, serialize one-use consumption, sign fresh reads of its own
latest state and remain verifiable if both Windows and Cloudflare are restored.
Prove that the ordinary owner login cannot reset the independent record. Test
loss, rollback, forks and interrupted consumption before relying on it.

[Rekor](https://docs.sigstore.dev/logging/overview/) provides transparency proofs.
Inclusion alone cannot prove the latest private deployment state or exclusive
consumption. Do not publish private records. [Azure confidential ledger](https://learn.microsoft.com/en-us/azure/confidential-ledger/overview)
is customer-managed. A ledger in the owner's own subscription alone does not
demonstrate independent control. Neither option has been qualified or provisioned.
Independent review of the implementation remains a separate requirement.

## Backblaze B2 candidate and owner decisions

The owner accepted evaluating B2, separate Windows accounts and a qualified
non-authoring ChatGPT review. No expenditure is authorized. Even below USD 5,
obtain explicit approval before incurring any charge. Existing account,
service, disclosure, enrollment and production restrictions still apply.

The offline checkArchiveCopy helper verifies one bounded archive object using
a separately trusted manifest, exact version metadata, downloaded bytes and
a trusted observation time. For a future approved trial, compare the specific
file ID, bucket, account, name, length and SHA-256, and require readable
compliance retention through the approved horizon. See the provider's
[metadata contract](https://www.backblaze.com/apidocs/b2-get-file-info) and
[retention modes](https://www.backblaze.com/docs/cloud-storage-object-lock).
No cloud request or credential is part of this helper.

An old version can still pass a matching old manifest. The check provides no
latest-state proof, ordering, one-use consumption, external signature or
independent control. Never substitute the archive for the custodian. Require
independent review of metadata authenticity, version discovery after rollback,
retention renewal, loss of account access, billing limits and recovery from
missing or conflicting versions before any live trial. No automatic fallback
to weaker retention is allowed.

### Additional questions for the non-authoring reviewer

Use the exact revision supplied by the owner. Apply the earlier review
instructions with the current repository name. Assess the solo operator
proposal against the actual accepted clauses. Distinguish retention from
independent control. Identify any qualified zero-cost alternative or explain
which specific guarantees remain missing. Check both the archive helper and
the signed stop comparison. Record inspected hashes, authorship separation,
test results, limitations and the disposition of each outstanding prerequisite.
No changes to live accounts, services, policy, keys or protected records.
