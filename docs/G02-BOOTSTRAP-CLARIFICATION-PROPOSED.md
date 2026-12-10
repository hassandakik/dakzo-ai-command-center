# Initial authority ceremony clarification — PROPOSED, NOT APPROVED

This narrow clarification accompanies the targeted corrections to development
commit `98791ce593cf1cff7905e721e2b3c8df2a8f9f85`. It is not an authority record,
gate waiver, permission to collect inventory, or permission to configure Windows
or Cloudflare. All 235 original requirements and the accepted graph remain intact.

## What is circular, and what is not

The accepted graph itself is not being declared cyclic. Its relevant exact edges are:

- `CLOSURE:F00:INVENTORY_SCOPE_REVIEW` requires `C8:F00:DESIGNATION`.
- `OWNER_F00` requires that method review and designation.
- `C8:F00:RAW` requires `OWNER_F00`; independent verification and host binding
  follow actual collection, before `F00:host:PASS`.
- `F04:witness:PLAN_FREEZE` requires `G01_SIGNED_DECISION`, `BIND:witness`,
  and `F00:host:PASS`. Build and run permissions still follow their graph edges.

C8 C03 deliberately does not make F00 permission depend on G01 or later runtime
qualification. R6 sections 1–3 and 5 nevertheless require genuine protected
identity, custody, recording and recovery for admitted authority. The initial
identity-verification ceremony in R6 section 2 is a trust-root operation, not a
decision the not-yet-enrolled registry can authenticate about itself.

An operational demand for an already qualified F04/F05 witness before any initial
enrollment or F00 pre-run record creates an extra dependency loop. Conversely,
writing an unsigned JSON file or calling a local initializer cannot resolve it.
The missing item is an approved, independently reviewed initial ceremony and
available custody/recording arrangements, not another validator or design audit.

## Minimal interpretation/amendment for independent review

1. **Technical review can precede enrollment.** Review exact artifacts, method,
   proposed ceremony and failure model without granting execution rights. Record
   attribution, authorship separation, actual checks, limitations and findings.
   The owner then confirms eligible reviewer scope under P12-OD-B. Enrollment
   is a later, distinct operation. No reviewer may self-certify eligibility.
2. **Separate maintenance preparation from gate admission.** An eligible reviewer
   and owner may consider exact, manually executed maintenance requests for the
   initial protected identities/custody. Creating a disabled standard account is
   not an F04 PASS, a protected session, permission to enable it, or permission to
   install a service. Revised A/B still need exact review, completed synthetic
   verification and renewed scoped approval. The owner acts in the private trusted
   maintenance console; Codex is not elevated. This clause is a proposal, not an
   assertion that the existing conditional A approval covers changed procedures.
3. **Freeze a minimal initial ceremony before real enrollment.** Bind verified
   owner and eligible reviewer identities, distinct key custody, deployment identity,
   graph/policy/subject hashes, roles, scope, epochs, expiry/revocation, exact artifact
   hashes and attributable approvals. Establish a genuinely protected initial record
   and retained independently authenticated copies before admitting any decision.
   Custody and recording must be evidenced, not inferred from signatures alone.
4. **Resolve initial recording explicitly, not by silently deploying the prototype.**
   If no existing compliant recording service is available, the reviewer must assess
   a narrowly scoped manual initial-record ceremony with independently held signed
   records outside the host disk/ordinary account failure domain, using already
   available protected custodian resources. A review chat, GitHub commit, local hash
   chain, second Cloudflare object, or owner-controlled duplicate alone is not that
   boundary. Actual independent custodian availability is not established here.
   If this requires an amendment to R6's operational recording mechanism, return
   exact amendment language and impact for owner acceptance; do not claim it already
   satisfies R6. Until accepted and demonstrated, pre-run recording remains blocked.
5. **Admit historical design only within its genuine scope.** Reuse accepted
   G00/G01 findings and owner eligibility decisions for their exact subjects.
   The historical reviewer is OpenAI dot, not Claude. Do not mint signatures for
   that reviewer, transfer its eligibility, backdate records, or convert technical
   findings into runtime PASS. A newly eligible issuer must attest its actual review
   and evidence lineage through the admitted parent-proof rules.
6. **F00 and witness trials remain ordered.** Revised exact method review, fresh
   exact owner permission and genuine protected pre-run recording precede collection.
   Unknown hardware fields remain unknown. Only verified F00 and the other exact
   graph prerequisites permit the later frozen witness prototype build/run. No
   early production endpoint, real external effects or mandatory PASS substitution.

## Continuity decision the reviewer must make

Cloudflare plus a protected host checkpoint can detect a one-sided rollback if
the other authenticated observation survives. Restoring both to matching earlier
state is indistinguishable from genuinely earlier state without another surviving
observation. No code change can prove otherwise. Freeze whether that simultaneous
event/adversarial administrator is in the required failure model; cite R6 rather
than assuming an additional service is always mandatory or always unnecessary.

If required, identify an actually available independent custody arrangement at
zero additional cost. If none exists, report UNRESOLVED; do not automatically
defer the compulsory witness PASS. When continuity is uncertain, preserve records,
lock protected admission, and use reviewed reconciliation or an explicitly reviewed
new isolated deployment with old effects fenced. Never reset to sequence zero or
re-arm on owner consent alone. Local emergency stop must not depend on the cloud.

## One consolidated owner/reviewer request — review only now

**Operation/purpose:** arrange a qualified, non-authoring targeted review of the
correction supplement and this initial-ceremony clarification. Claude is not
mandatory for this intermediate review: P12-OD-B permits a qualified alternative.
The comprehensive final Claude audit remains separate. A separate AI session alone
does not establish eligibility; the supplied ChatGPT review explicitly lacks it.

**Scope/artifacts:** reuse the existing private review ZIP and continuation manifest;
add only the current files indexed by `G02-TARGETED-CORRECTIONS.json`. That new index
supersedes old source hashes for this correction review, not historical approvals.
No private package is uploaded by Codex. Exact upload paths and the reviewer prompt
are in `G02-TARGETED-CORRECTIONS.md`.

**Permissions/risks:** document/source review and synthetic tests only. No paid API,
account creation, service/ACL/policy change, real key generation, hardware collection,
cloud deployment or production permission. Keep sensitive custody material out of
chat. Disclosure is limited to the owner's selected project review materials.

**Required output:** artifact hashes; attributable review identity and independence
limitations; eligibility evidence for owner confirmation; per-finding verdict and
actual checks; ACCEPT/REVISE/UNRESOLVED for each clause above with contract citations;
an exact initial-record custody proposal or a clear unavailable prerequisite; exact
F00 method disposition. No invented signatures, enrollment or gate records.

**Cleanup/rollback:** this review creates no deployed state. Reject or revise the
proposal while retaining the historical artifacts. Later maintenance, enrollment,
F00 and deployment each need their exact post-review authorization, not blanket
approval of unknown future hashes. No immediate OS operation is requested.
