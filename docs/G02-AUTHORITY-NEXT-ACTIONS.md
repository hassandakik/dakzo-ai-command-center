# G02 authority and reconciliation checkpoint — 2026-12-10

Current actions supersede the account/runtime instructions in older packets, not
their evidence or requirements. No live deployment, account change, F00 collection,
real signing, protected enrollment or qualification occurred in this increment.

## Resolved facts and remaining identity choice

Owner confirms Cloudflare account, verified email, 2FA, recovery-code custody,
Workers Free and no paid subscriptions. Do not repeat those steps. The owner's
latest clarification supersedes the earlier protected-session confirmation:
**no separate protected Windows account exists yet**; `DAKZO-Owner` is proposed.
No additional dashboard configuration or API token is needed before review.

Read-only local-account checks found no `DAKZO-Owner`. An approved check outside
the Codex sandbox, without UAC elevation, mapped the existing profile
`C:\Users\firas.HASSAN` to local account `HASSAN\firas`, a direct member of
Administrators. The process was not elevated. These are different facts:
non-elevated execution does not remove an account's administrative authority.
The sandbox's own identity is not used as host qualification evidence. A denied
sandbox CIM profile query was replaced by a successful narrow registry/SID check.
No broad hardware inventory was performed; no existing identity was modified.

Creating another account alone cannot establish the R6 boundary while ordinary
DAKZO uses an administrator-capable identity. **Keep the primary account unchanged.**
The no-purchase candidate is a separate standard `DAKZO-Owner` for confirmation
and Cloudflare custody, plus a separate standard execution account, proposed
`DAKZO-Run`, for ordinary DAKZO. The existing primary account becomes a trusted
maintenance account, not the ordinary execution identity. The owner must accept
that execution-account choice before its setup is requested. No `DAKZO-Run`
creation is included below; its name/availability must be checked first.

## Exact administrative request A — prepare DAKZO-Owner only

**Status: NOT AUTHORIZED / NOT EXECUTED.** Purpose: establish a separate standard
local sign-in for later owner confirmation and browser credential custody; not
declare it a qualified protected authority. Scope: one new local account named
`DAKZO-Owner`, initially disabled, membership in built-in Users only. No primary
account/group changes, services, ACL changes, network, software or policy changes.

Owner approval must bind this file's hash in `CONTINUATION-MANIFEST.json`.
Execution also requires the applicable independent bootstrap review to confirm
this exact preparation scope; owner consent does not replace that review.
After those prerequisites, the owner runs the following in a private **64-bit Windows
PowerShell administrator console**, not an elevated Codex process. Enter the
password only at its local masked prompt. No password is sent to the agent.
Existing names cause an abort, not reuse, password reset or overwrite.

```powershell
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit Windows PowerShell.' }
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Owner administrator console required.' }
if (Get-LocalUser | Where-Object Name -eq 'DAKZO-Owner') { throw 'DAKZO-Owner already exists; stop for review.' }
$ownerPassword = Read-Host 'New DAKZO-Owner password (local private entry only)' -AsSecureString
try {
    $ownerAccount = New-LocalUser -Name 'DAKZO-Owner' -Password $ownerPassword -Disabled -Description 'DAKZO owner custody preparation; not qualified'
    $usersGroup = Get-LocalGroup -SID 'S-1-5-32-545'
    if (-not (Get-LocalGroupMember -Group $usersGroup.Name | Where-Object { $_.SID.Value -eq $ownerAccount.SID.Value })) {
        Add-LocalGroupMember -Group $usersGroup.Name -Member $ownerAccount
    }
    $ownerAccount | Select-Object Name,Enabled,SID
    Get-LocalGroup | ForEach-Object {
        $group = $_
        if (Get-LocalGroupMember -Group $group.Name | Where-Object { $_.SID.Value -eq $ownerAccount.SID.Value }) {
            $group | Select-Object Name,SID
        }
    }
} finally { $ownerPassword.Dispose() }
```

Expected evidence: new exact SID, `Enabled=False`, Users membership and no other
group membership. Any error or unexpected membership leaves the account disabled;
do not remove unrelated group members or rerun blindly. This is preparatory only:
do not enable/sign in or move cloud credentials yet. Local-account facilities are
already available; the command uses the documented password/disabled parameters.
[Microsoft New-LocalUser](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.localaccounts/new-localuser?view=powershell-5.1).

Risk: a new SAM identity/password hash and normal Windows audit entries. No user
profile is initialized until sign-in. Rollback: the account starts disabled;
retain it disabled while investigating. If later enabled under separate consent,
`Disable-LocalUser -Name 'DAKZO-Owner'` revokes new sign-ins but does not terminate
existing sessions. Do not delete an account/profile or destroy keys as cleanup.
Permanent removal requires a separate exact-SID, no-use/no-key confirmation.

**Required action:** approve or decline request A; separately choose whether
ordinary DAKZO may use a new standard execution account instead of the unchanged
primary account. These choices do not authorize full bootstrap, enablement,
credential migration, service installation or a gated prototype.

## Minimum service boundary still needing review and implementation

The current Rust supervisor is an in-process preview, not an installed protected
SCM service. No DAKZO service or protected `DAKZO Authority` Program Files/ProgramData
root was found. No reviewed service executable hashes exist to approve for install.
Do not register the desktop executable as a substitute service.

Proposed distinct least-privilege controller/supervisor/broker/watchdog service
identities must have explicit service DACLs, protected read-only binaries under
`C:\Program Files\DAKZO Authority`, and separated data/key/checkpoint ACLs under
`C:\ProgramData\DAKZO Authority`. Exact SID-specific ACLs, service commands and
executable hashes follow actual identity creation, independent bootstrap review
and permitted build; they are **not executable authorization requests today**.
No LocalSystem shortcut, broad shared writable root or inherited ordinary-user
write permission is proposed. [Service identities](https://learn.microsoft.com/en-us/windows/win32/services/service-user-accounts).

Required IPC: explicit local named-pipe DACLs, reject remote clients, first-instance
ownership, OS-verified peer SID/logon session and pinned service identity; no
frontend-supplied identity or default DACL. Required keys: service-identity protected
storage plus restrictive file ACLs; machine-wide DPAPI is not user isolation.
Owner/reviewer keys remain outside the worker. Runtime gets only its distinct
receipt key, never Cloudflare administrator credentials. Independent local stop
and watchdog must kill/deny without cloud availability, never auto-rearm, and be
measured against R6/C8 early-gate oracles. None is qualified by account creation.
[Pipe defaults](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights),
[DPAPI scope](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata).

## Continuity decision — no false third anchor

Cloudflare plus protected host checkpoint remains the primary two-domain candidate.
It can detect one-domain restore only when the other retains an authenticated
newer state. Simultaneous rollback to matching old states is indistinguishable
without an independent surviving observation. Same-admin Cloudflare storage and
an administrator-editable Git branch do not solve that problem.

Two zero-additional-purchase possibilities need actual custody/protocol evidence:

- An eligible independent custodian using an already available separate account
  and device can retain authenticated checkpoints **and complete recovery records**.
  No such custodian has been designated. Occasional email/manual copies are not
  continuous latest-state admission acknowledgments; availability, freshness and
  reconciliation must be frozen and tested before relying on this arrangement.
- A separately operated public transparency service such as Sigstore Rekor is
  a candidate for publishing signed commitments, not a proven private witness or
  complete replay store. Public metadata disclosure, supported payload/authentication,
  fresh/latest-head protocol, quotas and operational suitability remain unverified.
  No upload, account integration or new tool installation is authorized or performed.
  [Rekor's transparency purpose](https://docs.sigstore.dev/logging/overview/).

Neither option is declared compliant or silently selected. R6 loss of witness and
all authenticated replicas requires a locked continuity incident, not new genesis,
reset approvals or automatic replay. The independent reviewer must resolve exact
failure-domain/custody applicability; an approval cannot make missing history known.
Cloudflare Free supports SQLite DOs and rejects operations exceeding free limits;
it does not supply this third-domain protocol. No paid fallback is permitted.
[Free limits](https://developers.cloudflare.com/durable-objects/platform/pricing/).

## Implemented offline increment and exact review handoff

New `Ledger.reconcile` uses a fresh signed, bounded, scope-bound lookup with current
writer/reader authority, a retained independent anchor and a durability barrier.
It rechecks expiry/revocation/key epoch after the barrier; returns the exact stored
request and signed non-authorizing readback, never replays an effect. A writer
cannot read another writer's record. Unknown/hidden is not proof of no external
effect. Historical records are linked through the retained checkpoint, not merely
self-hashed. An engineering review caught that linkage defect; its regression
failed before the correction and passed afterward. Follow-up automated review was
unavailable; no independent C9 review is claimed.

Still absent: authenticated paginated full recovery, R6 effect/lease/stop state
machine, C9 recursive proof admission, protected registry/clock/client custody,
trusted readback consumer and reviewed transport. The Worker remains hard-locked
503 and does not call this library. No prototype build, emulator or cloud run.

Reuse the existing private archive, unchanged:
`evidence/g02-cloudflare-review-20261209/DAKZO-G02-Cloudflare-Review-20261209.zip`,
SHA-256 `05316e9573972c8c557744cb4dcb1f637b48363ebb86812f6844f36bc963ac67`.
Give the reviewer this note plus the two current source/test files pinned in
`qualification/cloudflare-witness/CONTINUATION-MANIFEST.json` as a small supplement.
The old `REVIEW-MANIFEST.json` describes **archived baseline bytes**, not the changed
checkout. No archive is regenerated or uploaded; owner controls private delivery.

Copy and paste to the proposed reviewer:

> Perform a targeted prerequisite review, not the final product audit. Verify the
> supplied original archive and continuation manifest against exact artifact bytes.
> Use accepted C9 and inherited PROTECTED_PROFILES_AND_RECOVERY_R6.md and C8 C02/C03;
> retain all 235 requirements and every mandatory gate. First report reviewer
> authorship separation, competence and actual owner-authorized issuer/role/scope,
> key epoch, validity and revocation evidence from protected registry/witness
> custody. A separate AI session alone does not establish eligibility. Without
> that evidence, return technical findings only, not a qualification or signature.
> Review permitted bootstrap scope; proposed Windows identity/service/IPC/key/stop
> boundaries; Cloudflare registry/enrollment/revocation; signed reconciliation and
> historical linkage; full recovery gaps; independent checkpoint custody and
> simultaneous host/cloud rollback. Identify a genuinely supportable zero-cost
> continuity arrangement or preserve the blocker. Separately review the exact F00
> method hash below under C8 C03, reusing existing designation and consent. Reuse
> accepted G00/G01 evidence only where exact applicability holds. Return artifact-
> bound defects and necessary corrections; distinguish technical findings from
> eligible authority/method decisions. Do not grant build/deploy/run permission,
> fabricate protected records or substitute this review for later qualification.

Reviewer eligibility is currently **UNVERIFIED**, not automatically satisfied by
Claude or another model. Actual qualified issuer enrollment and genuine protected
records remain necessary. Developer-generated signatures are not a substitute.

## F00 and verification checkpoint

Unchanged fresh method SHA-256:
`0822a5390a7011aaf875a7c274615d393fd301f18d5f4df2017e86527535e5d6`;
nonce `4bbcc9e9ee8d469c9092d7eb8e56d1e5`; expires **2026-12-16 09:48:35 UTC**.
Collector hash remains `7d76e63095bda6ac5371ce3f738bfb3fa25434db998870f57f9ad8343279dbf0`.
Independent exact-method review, then exact owner approval and genuine protected
pre-run recording remain required. Python is installed; no reinstall or collector
run. If the window expires, prepare a new proposal; never edit an approval's expiry.

`node --test qualification/g02/*.test.mjs qualification/cloudflare-witness/*.test.mjs`:
**48 executed, 48 passed, 0 failed/cancelled/skipped/todo**; 22 retained bootstrap
tests plus 26 witness tests. Ten new witness tests; overlapping runs not added.
Synthetic keys and real in-memory Node SQLite with controlled barriers, not
Cloudflare durability, Windows protection or independent qualification. SQLite's
experimental warning remains visible. Production source/dependency locks untouched;
historical 476 application passes not repeated or claimed as new evidence.

G02: **0 satisfied / 0 pending-actionable / 61 blocked** direct prerequisites.
Owner preparation actions above are not newly satisfied graph nodes. Batch 1 has
an additional verified offline implementation increment, not qualified authority
or witness infrastructure. Batch 2 remains gated. All original requirements remain.
