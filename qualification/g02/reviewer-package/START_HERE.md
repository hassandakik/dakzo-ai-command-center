# Consolidated independent review request — 2026-12-08

This local package supplies exact artifacts, not a PASS or authority enrollment.
Owner controls any sharing with an eligible independent reviewer. It has not been
sent to an external reviewer/service. No raw hardware inventory, private keys,
installer, runtime logs or provider credentials are included.

## Contents and integrity

1. `bootstrap-artifacts-0fcb892.zip`: exact Git bytes from development commit
   `0fcb892a1c2dbebf2cdc61db3823f12bb44b2428`, including all 13 manifest-listed
   artifacts and the original `qualification/g02/bootstrap-review-manifest.json`.
   Original manifest SHA-256:
   `52690416a5214f970dc0f53953718ad42baa7df6584bb6c594b50c7c8511c4e5`.
2. `DAKZO-Phase12-Accepted-Design-Baseline-C9.zip`: unchanged accepted baseline,
   owner acceptance and enclosed C9 candidate/re-review. Baseline SHA-256
   `7a0b32dd9786e302d94dbaf426b6fdf0af27a2eaae3c6edfc28d5961f8749531`.
   Candidate SHA-256 `526a12e51a1e6e6a778e86357113985b655880d2691b9c506ea77442b1a14fef`;
   independent re-review SHA-256
   `f3b11b0f217206373ee4add4e3153f3bcb99f7b44b8b352f33693dabc8659240`.
3. `DAKZO-F00-ReadOnly-Method-Review.zip`: unchanged method, collector, designation,
   original rule/excerpt and review request. Archive SHA-256
   `c72e45db044b6e1149f2e390c49cff1e9d064c6cada3126b19ff9683230bb9f4`.
   Collector SHA-256 `7d76e63095bda6ac5371ce3f738bfb3fa25434db998870f57f9ad8343279dbf0`;
   method SHA-256 `157da7ed5d2402d6eaa73f7140c11a0593e7269b3b81801f6d0d75d39837af8a`.
4. `WITNESS-OPTIONS.md` and `RUNTIME-RECORD.md`: clearly separated new proposals
   and actual installation observations. They do not amend the accepted C9 design.
5. `PACKAGE-MANIFEST.json`: hashes/sizes of every other outer archive entry,
   including this request. Unsigned integrity index; not a protected trust root.

Check outer manifest and original inner manifests before review. Expected C9 graph
digest remains `faee008ff16e0d189dbdc6a11f86d1106053c0fde76fb477a958113d6fe8b536`.
Use accepted owner decisions and historical evidence only for exactly matching
subjects; do not reopen every settled design decision or retarget old runtime PASS.
Do not execute scripts simply because they are in an accepted archive.

## Review tasks and required return

**A — bootstrap engineering review.** Inspect exact offline tools, synthetic tests
and limitations. Evaluate strict parsing/canonicalization, signature domains,
identity/eligibility, scope/parent bindings, revocation/replay/freshness and proposed
witness receipt. Explicitly distinguish these non-authorizing tools from missing
production registry retrieval, full C9 admission, durable witness CAS and recovery.
Confirm permitted bootstrap scope under R6 and C8 C02/C03; assess the proposed
deployment after the owner identifies actual devices/principals. Freeze exact
wire/domain/enrollment/custody rules before real enrollment or OS installation.

**B — F00 method review.** Follow the inner `REVIEW_REQUEST.md`. The owner already
authorized the host/read-only scope and now the separate runtime installation;
neither is exact method approval. Return method PASS or REVISIONS_REQUIRED with
exact collector/method hashes, nonce `55010a2917fc410089d3af2892f8107f`, scope,
eligibility and validity. Expiry **2026-12-09 08:36:50.500723 UTC** is unchanged.
No `F00_PRE_RUN_RECORD.json` is supplied. Do not collect facts or treat local guard
syntax as genuine protected recording. If expired, request a new exact method
packet and review it separately; never extend this one.

**C — authority and trial readiness.** Identify accepted G00/G01 findings that
can be recorded without repeated design review, and exact remaining protected
parents. Validate real independent reviewer eligibility and owner enrollment;
do not sign for another person or issue a PASS without evidence. The 12 mandatory
trial paths and 47 dispositions are in the bootstrap review index. They are
unfrozen inputs, not trial authorization, UNAVAILABLE findings or hidden-oracle
commitments. Preserve build/run dependency order and independent holdout custody.

Return distinct artifact-bound review findings for A/B/C: reviewer identity and
competence/independence evidence, exact reviewed hashes/subjects, verdict per scope,
limitations, corrections, and the protected-record status. Separate draft review
text from genuinely signed/enrolled decisions. Do not infer whole-product or G02
PASS from these items. Final Claude product audit cannot replace early review.

## Required owner sequence

Identify an existing separate witness device/custodian, choose a candidate topology
after review, and separately authorize exact service/account/ACL/network setup
when its real targets and artifact hashes exist. Owner and reviewer retain private
keys. After independent F00 method PASS, approve that exact current method and
obtain genuine protected pre-run records before collection. No installation,
network grant, signing, prototype run or collection is requested by opening this
package. Review-only work can proceed while deployment remains blocked.

The prior 22 focused synthetic tests passed; no claim of a new test run is made
here. The runtime record documents this continuation's actual checks. G02 remains
0 satisfied / 0 pending-actionable / 61 blocked. No architecture is yet qualified.
