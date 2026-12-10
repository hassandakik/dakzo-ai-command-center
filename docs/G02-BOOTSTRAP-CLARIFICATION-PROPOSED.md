# Initial authority ceremony clarification — PROPOSED, NOT APPROVED

This narrow clarification continues the targeted corrections from development
commit `e3e6e3d83e5a41953b1bcc0aec356e8c8dba8150`. It is not an authority record,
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

## Minimum owner-controlled sequence and exact unavoidable review

The current contracts do **not** authorize an owner-only substitution for the
method reviewer. The exact obligation is C8 `SCOPED_AUTHORIZATION_CONTRACT_C8.md`
**C03**, implemented by `CLOSURE:F00:INVENTORY_SCOPE_REVIEW -> OWNER_F00`.
P12-OD-B in the accepted owner packet's `OWNER_APPROVAL_RECORD.json` permits a
qualified non-authoring alternative to Claude, exact-revision review, recorded
findings and applicable checks; corrective changes require re-verification.
R6 section 5 requires distinct reviewer/author identities and verified competence
and role before admitted decisions. None requires a completed F04 witness trial
merely to inspect source or return technical findings.

The shortest sequence is therefore: attributable technical review now; owner
confirmation of reviewer eligibility and acceptance of the exact initial-ceremony
interpretation; exact reviewed maintenance preparation in the owner's private
console; actual protected identity/custody establishment and owner-controlled root
enrollment; only then protected admission of exact F00 review and owner permission.
The first enrollment derives trust from direct owner identity verification and
out-of-band pinned keys under R6 sections 2–3, **not** an approval signed by the
registry being created. No preexisting enrolled reviewer is needed to produce
technical findings; those findings are not yet an admitted gate record.

There is no currently executable end-to-end procedure: clauses 2–4 above still
need review/acceptance, actual custody is absent, and corrected A/B are not approved.
A manual signed-record ceremony is a proposed initial-root mechanism only, not a
substitute for the live R6 CAS ledger, stop/recovery service or mandatory F04/F05.
If it cannot meet the unchanged protections, the reviewer must identify the exact
minimal amendment; owner acceptance alone cannot declare its protection proven.

Simplest no-extra-cost candidate: a fresh, non-authoring ChatGPT review arrangement
using already available access, with attribution, exact-byte inspection, applicable
checks and declared limitations, followed by owner-confirmed eligibility. This
development session and its subagents are **not** that reviewer. Session separation
alone proves neither competence nor independence. If the available review session
cannot inspect/run the required material, use a qualified non-authoring human
already available at no charge; otherwise the gate remains pending. A reviewer
need not also be the witness custodian. A new paid subscription, extra device or
third cloud service is not imposed by this clarification; actual independent
failure-domain protection still has to be demonstrated.

## One consolidated owner request — two decisions, no account creation

**Decision 1: permit only the synthetic account test runner below**, or retain its
blocked status. Effective Windows PowerShell policy was `Restricted` on 2026-12-10
(all five scopes `Undefined`). Request a one-process `RemoteSigned` exception for
these exact local files, ordinary privileges, no elevation, no persistent policy
change, no Group Policy override, no Unblock-File and no downloaded script execution:

| File under `qualification/windows-authority/` | SHA-256 |
| --- | --- |
| `account-readback.tests.ps1` | `337b8024fc920c111fff0e97b582af72b57e74b9b6491112adbb0e751fa81d55` |
| `account-readback.ps1` | `67c44b1eb2ec0729b09239654c848326b2f41ecaf69879f62cabb45415c202be` |

After explicit approval, recheck both hashes and the unchanged policy scopes, then:

```powershell
& 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File 'C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\qualification\windows-authority\account-readback.tests.ps1'
```

Purpose/evidence: execute the existing 27 injected-fixture readback cases and
record their actual counts. No OS account reader or writer is used. Risk: this
process can execute unsigned local PowerShell; verify exact source and harness
before launch. If policy or file-zone enforcement still denies it, stop; do not
weaken it further. Rollback: exit this child, discard fixture memory, verify policy
scopes unchanged. No accounts, files, services, credentials or ACLs are modified.
This is a **request**, not permission inferred from the development assignment.
The existing hold in `ACCOUNT-CORRECTION.md` remains until explicitly superseded
for this test only. Microsoft's [execution-policy scope documentation](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_execution_policies?view=powershell-5.1)
describes the process-only lifetime; this does not constitute a security qualification.

**Decision 2: identify the non-authoring review arrangement above**, and confirm
eligibility only after its actual evidence is available. No key/credential is
requested. No enrollment approval or unconditional A/B permission is requested.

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
approval of unknown future hashes. Only Decision 1 requests an immediate, scoped
test-process policy exception; no bootstrap OS configuration is authorized.
