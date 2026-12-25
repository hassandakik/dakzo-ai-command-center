# Exact Windows account requests — 2026-12-10

This is an unsigned engineering transcription/request, not a protected decision.
Base: `48b205242c282428667bb2e056430b10676111a5`. No OS changes performed.

## Decisions received and verified

- Owner accepts three accounts: existing `HASSAN\firas` for personal/development/
  trusted maintenance, `DAKZO-Owner` for protected confirmation/Cloudflare custody,
  and `DAKZO-Run` for restricted ordinary execution. The primary stays unchanged.
- Request A is **OWNER_APPROVED_CONDITIONAL**, not execution-ready: approval binds
  `docs/G02-AUTHORITY-NEXT-ACTIONS.md` SHA-256
  `e4a3caebe40ccbfdb1c3e7d5e392913b62f0168f7ab021c190b8dacc14173eaf`.
  Exact bytes verified; that packet and its continuation manifest are unchanged.
- `DAKZO-Run` architecture is accepted; its creation is **NOT YET APPROVED**.
- Owner proposes a separate Claude review session, subject to eligibility checks;
  no current protected reviewer enrollment is confirmed. See `CLAUDE-HANDOFF.md`.
- Read-only `Get-LocalUser` checks found neither account on December 10. Recheck
  immediately before each operation; never recreate/reset an existing identity.

## A. Owner console procedure — held for the required bootstrap review

**Do not execute yet.** The conditional consent does not waive independent review.
Once its exact scope and applicable recording prerequisites are genuinely cleared:

1. From the existing maintenance account, open **Windows PowerShell** with **Run
   as administrator**, privately. Use 64-bit Windows PowerShell; do not elevate
   Codex or change execution policy. Close untrusted apps before maintenance.
2. Independently verify the approved file above has the exact hash, using
   `Get-FileHash -Algorithm SHA256 -LiteralPath 'C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\docs\G02-AUTHORITY-NEXT-ACTIONS.md'`.
   A mismatch means stop, not accept a new digest. Read its Request A block; do
   not fetch/execute remote code or run arbitrary repo scripts as administrator.
3. Paste only that unchanged approved PowerShell block into the private console.
   Enter the new password only at its masked local prompt. It creates one disabled
   standard account and reads back its SID/group membership. Never send the password.
4. Retain the output locally. Expected: `DAKZO-Owner`, disabled, built-in Users only.
   Unexpected membership/error means keep disabled and reconcile before retry.
   Do not enable, sign in, copy browser data, move keys or enroll a real authority.
5. Close the administrator console. Return only account name, enabled/disabled
   result and success/error classification; exact SID can be inspected locally.

The approved original block is not retyped or silently improved here. No account
was created by this guide. Rollback remains retention in disabled state; no deletion
of profiles or credentials. The review must assess this manual bootstrap procedure
and current trusted-maintenance assumption, not infer protection from a username.

## B. Exact new request — prepare disabled DAKZO-Run

**NOT AUTHORIZED / NOT EXECUTED.** Bind approval to this file's exact SHA-256 and
the eventual review finding. Purpose: reserve a separate standard execution identity
without changing the primary account. Required permission: local account creation
and Users membership in the owner's private administrator console only. No service
or batch logon rights, administrator groups, ACL/firewall/security-policy changes,
autologon, password-expiry exceptions, software, networking or profile migration.
Execution remains conditional on applicable independent bootstrap review/recording.

```powershell
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit Windows PowerShell.' }
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Owner administrator console required.' }
if (Get-LocalUser | Where-Object Name -eq 'DAKZO-Run') { throw 'DAKZO-Run already exists; stop for review.' }
$runPassword = Read-Host 'New DAKZO-Run password (local private entry only)' -AsSecureString
try {
    $runAccount = New-LocalUser -Name 'DAKZO-Run' -Password $runPassword -Disabled -Description 'DAKZO restricted execution preparation; not qualified'
    $usersGroup = Get-LocalGroup -SID 'S-1-5-32-545'
    if (-not (Get-LocalGroupMember -Group $usersGroup.Name | Where-Object { $_.SID.Value -eq $runAccount.SID.Value })) {
        Add-LocalGroupMember -Group $usersGroup.Name -Member $runAccount
    }
    $memberships = @(Get-LocalGroup | ForEach-Object {
        $group = $_
        if (Get-LocalGroupMember -Group $group.Name | Where-Object { $_.SID.Value -eq $runAccount.SID.Value }) { $group }
    })
    if ($memberships.Count -ne 1 -or $memberships[0].SID.Value -ne 'S-1-5-32-545') {
        throw 'Unexpected membership; account remains disabled. Stop for review.'
    }
    Get-LocalUser -Name 'DAKZO-Run' | Select-Object Name,Enabled,SID
    $memberships | Select-Object Name,SID
} finally { $runPassword.Dispose() }
```

Expected effects/evidence: one new SAM identity/password hash and Windows audit
entries, disabled account, Users membership only; no profile until sign-in. Any
partial failure leaves it disabled; no blind retry or cleanup of unrelated objects.
Recovery: retain disabled and inspect. Later disabling prevents new sign-ins, not
termination of existing sessions. Permanent removal requires separate exact-SID
approval after confirming no keys/data/use; never recursively delete user profiles.
Password stays private; existing Windows password policy applies unchanged.
[Documented account parameters](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.localaccounts/new-localuser?view=powershell-5.1).

## C. One later installation/enablement request — not ready for approval

Combine the following into one exact artifact-bound installation transaction only
after reviewed scope, real SIDs, permitted builds and immutable hashes exist:

| Boundary | Required installation/configuration and verification |
| --- | --- |
| Service binaries and identities | Separate constrained controller, supervisor, broker and watchdog identities; reviewed binaries under `C:\Program Files\DAKZO Authority`; explicit SCM control DACLs; ordinary account cannot alter/start privileged control paths; no desktop EXE masquerading as a service |
| Filesystem | Per-service directories under `C:\ProgramData\DAKZO Authority`; no ordinary/worker write to binaries, policy, keys, ledger or checkpoint; exact SID allowlists, safe handles/reparse checks and before/after ACL evidence; never apply blanket ACLs to the primary profile/workspace |
| IPC and confirmation | Local typed bounded pipes with explicit peer/logon-session checks, per-endpoint minimal rights, first-instance/remote-client protections and pinned service keys; owner account alone does not authenticate a transaction |
| Credentials and continuity | Per-service protected keys plus restrictive ACLs, protected encrypted records; no cloud administrator token in runtime; protected host checkpoint plus reviewed independent witness/replica custody; no machine-wide secret as account isolation |
| Restricted execution and stop | No credentials copied to `DAKZO-Run`; no admin/service/batch/remote privileges; no UAC elevation of ordinary DAKZO; start admission DENY; supervisor/watchdog local emergency stop survives controller/cloud loss; actual VM/backend and denied-access tests required |

No service binary, SDDL, SID or deployment hash is invented. No broad `sc.exe`,
`icacls`, rights-assignment or enablement command is approved by A/B. Standard Users
membership is NOT a complete sandbox, network restriction or R6 boundary. Do not
move untrusted generated-code execution to the host under this account as a fallback.
The trusted maintenance account can administer the machine and remains in the trust
base; this arrangement does not protect against a malicious machine administrator.
[Service identity](https://learn.microsoft.com/en-us/windows/win32/services/service-user-accounts),
[explicit pipe security](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights).

## Current gate boundary

No installed protected authority, eligible enrolled reviewer or independent third
continuity custodian has been established. A separate public log or custodian is
not silently provisioned. No available evidence proves detection of matching host
and cloud rollback; missing continuity remains fail-closed. Review must determine
the exact initial enrollment path under C9/R6/C8. If that scope is not authorized,
an explicit independently reviewed clarification is required, not a self-issued
bootstrap exemption. F00 method is unchanged and expires December 16, 09:48:35 UTC;
technical method review can proceed now, without inventory or service installation.
G02 remains 0 satisfied / 0 pending-actionable / 61 blocked. Account choices resolve
owner decisions, not qualification nodes. No existing passing suite is rerun here.
