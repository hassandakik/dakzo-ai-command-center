# G02 bootstrap tooling checkpoint — 2026-12-08

Continued from synchronized `5c5ffb96d72b2dc50f77fe47bbd23dd5453f9a4e`.
**G02: 0 satisfied, 0 pending-actionable, 61 blocked direct prerequisites.**
These are qualification statuses, not test results. No direct prerequisite has
gained its missing protected/independent evidence. Accepted G00/G01 design
decisions remain valid in their existing scope; their protected recording remains
absent. No shared upstream *qualification* blocker was resolved by synthetic code.

## Implemented and verified increment

- Offline strict JSON/canonical-byte and Ed25519 decision preflight, bound to
  supplied exact hashes, parent references, eligibility, epochs, revocation,
  freshness and replay context. No signing API or private-key persistence.
- Offline proposed witness receipt preflight binds exact event/predecessor and
  detects altered signatures, forks, gaps and mismatched generations. It does
  not implement or prove independent durable witness storage.
- Read-only review-input preparation for the 12 compulsory F04/F05 paths and all
  47 optional dispositions. The minimized index preserves 318 selected original
  nodes/edges. None is an approval, benchmark freeze or UNAVAILABLE finding.
- One exact Python 3.14.10 installation request with official source/digest,
  destination, flags, integrity checks, permissions and rollback. No download or
  install occurred; unchanged F00 collector/method hashes are retained.
- Hash-bound unsigned review manifest and LF checkout attributes for reproducible
  artifact bytes. The manifest is an integrity index, not authenticated authority.

This addresses engineering gaps in preflight checks and actionable preparation,
not production permission enforcement. All successful preflight outputs retain
`authorizes_execution:false`; caller-provided registry JSON cannot grant trust.
These tools are deliberately not connected to the application authorization path.

## Scope and remaining prerequisites

The accepted C9 graph and inherited R6 protected-profile/recovery and C8 C02/C03
contracts were inspected. Scope is no-effect offline preparation with ephemeral
synthetic identities. No bootstrap service, ACL/account, protected session, real
key, witness deployment, gated prototype or runtime trial was created/executed.
C9 schema-9 admission and complete recursive graph/raw-evidence verification are
not implemented here. Proposed R6 signature domains and witness wire profile
require independent freeze; test-only domains are not normative additions.

Real authority enrollment still requires eligible independent review, identified
protected principals/session/key custody and an independent witness failure
domain. Those missing concrete inputs prevent an honest exact OS deployment
request. Full registry retrieval, atomic nonce consumption, durable witness CAS,
rotation/recovery and authenticated admission remain required, not waived.

The [exact action package](G02-EXACT-ACTIONS.md) consolidates the remaining owner
and reviewer work in dependency order. The existing F00 method expires
2026-12-09 08:36:50.500723 UTC; no existing expiry was edited. Its collector must
not run until exact method review/approval and genuine protected records exist.
If expiry precedes authorization, a separately named fresh method packet needs
fresh review and approval. Raw inventory remains local/private.

All 47 dispositions remain NOT_ESTABLISHED. Candidate supported paths and missing
evidence are recorded individually, not automatically declared UNAVAILABLE.
The 12 compulsory PASS paths still require genuine permitted trials and review;
synthetic tests and historical evidence identity do not satisfy those gates.

## Verification

Final focused command: `node --test qualification/g02/*.test.mjs`.
**22 tests executed, 22 passed, 0 failed, 0 cancelled, 0 skipped, 0 todo.**
This comprises 9 retained inspector tests and 13 new bootstrap/preparation tests.
Overlapping red/green and reviewer reruns are not added to these totals.
The actual SHA-pinned C9 `prepare.mjs --index` output was compared by deep equality
with the committed index: exact match, 12 trials, 47 dispositions, 318 nodes.

Read-only engineering review reported no Critical/Important findings. Its minor
sparse-array serialization finding was corrected with a failing-then-passing
regression. Date-rejection fixtures were re-signed and use timestamp-specific
assertions so an invalid signature cannot mask a missing date check. This review
is not the eligible independent C9 review or an owner approval.

Production source, dependency locks, all 235 original requirements and the
reconciled Phase 12–25 roadmap remain unchanged. The prior 476-pass production
regression and 78 ignored Rust tests are historical evidence, not new results;
the full regression/build/installer/containment trials were not repeated.
No dependency remediation or new security-boundary qualification is claimed.

## Batch and synchronization status

Batch 1 workstreams 13, 14 and 15 remain partially implemented/integrated and
not formally qualified. Their exact outstanding production work remains in
[the preceding action package](G02-OWNER-ACTION-PACKAGE.md#batch-1-implementation-versus-qualification).
**Batch 2 is not cleared.** No requirement is dropped or moved past an early gate.

Only source, synthetic tests and minimized review artifacts belong in this
checkpoint. Actual accepted archives, graph inputs, keys, private evidence and
runtime data remain excluded. Preserve the disabled default push URL; synchronize
only by authorized normal explicit-URL push after checking the remote development
ref. Exact resulting commit and remote readback are reported in the handoff.
