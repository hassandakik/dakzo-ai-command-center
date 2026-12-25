# T02 account readback correction proposal

Prepared offline against `98791ce593cf1cff7905e721e2b3c8df2a8f9f85`.
**HOLD: ACCOUNT CREATION NOT AUTHORIZED / NOT EXECUTED.**
Synthetic readback verification completed on 2026-12-10 under the owner's exact
Decision 1 permission: 27 executed, 27 passed, 0 failed, 0 skipped. This clears
only the synthetic-test hold; independent review, protected recording and renewed
exact approval of the corrected A/B procedures remain outstanding.
This is an unsigned engineering correction, not protected authority or qualification.
The current protected-authority/reviewer-enrollment gap remains open.

Historical artifacts are preserved byte-for-byte:

| Historical artifact | SHA-256 |
| --- | --- |
| `docs/G02-AUTHORITY-NEXT-ACTIONS.md` (old A) | `e4a3caebe40ccbfdb1c3e7d5e392913b62f0168f7ab021c190b8dacc14173eaf` |
| `qualification/windows-authority/SETUP-REQUESTS.md` (old B) | `e4e442d68434c11c869323711b752b9b287626839671c9b264001a1c92080ccb` |

Old A's conditional approval applies only to its historical bytes. **It does not
authorize revised A below.** Revised A requires renewed exact conditional owner
approval binding this document and the readback source; revised B separately
requires exact owner approval. Applicable independent bootstrap review and recording
prerequisites must actually be satisfied for either procedure. Resolve the protected
enrollment dependency under the operative contracts; this document creates no exemption.
The approved source/harness hashes remained unchanged during verification. No
further policy exception is inferred for revised scripts or account creation.
No account procedure may be run merely because synthetic tests pass.

## Common reviewed readback source

The single implementation for both procedures is the complete readable file
[`account-readback.ps1`](account-readback.ps1), SHA-256
`67c44b1eb2ec0729b09239654c848326b2f41ecaf69879f62cabb45415c202be`.
It defines `Assert-DakzoAccountReadback`, has no load-time actions, and has no
account-writing commands. Its optional readers exist to replace only OS reads in
synthetic tests. The owner procedures use its built-in module-qualified OS readers;
do not supply alternate readers during owner readback.

## 2026-12-22 revision, still on hold

This revision requires fresh review and exact approval. The historical 27
tests covered the readback helper only. The new synthetic preparation tests
are separate and have not been executed on Windows.

Use one owner-protected, read-only, non-reparse staging directory inaccessible
for writes by the development identity. If protection cannot be established,
stop. Verify this document, the unchanged readback helper and the new
account-preflight.ps1 (SHA-256 `953d136d924c94ed679c59f9609a9a04d2791398bacd7bc441f699fe898df69f`) against independently held approved
digests. Keep the same protected copies throughout inspection and execution.
Never switch back to a working checkout. Inspect and paste the full reviewed
preflight function from that directory as well. Do not override either
function's readers. Each password is confirmed privately. Comparison uses
temporary unmanaged buffers that are zeroed on exit. Use normal Windows
password expiry policy and never request a non-expiring password. Recheck
expiry before any separately approved activation.

Once every hold above is cleared, use the existing maintenance account's private
64-bit Windows PowerShell administrator console. Do not elevate Codex. Independently
verify this document's newly approved hash and the source hash with `Get-FileHash
-Algorithm SHA256 -LiteralPath <exact-path>`, inspect both complete files, then
manually paste the exact reviewed function definition from `account-readback.ps1`
into that console. This is a proposed exact, reviewed manual procedure, not permission
to dynamically load arbitrary repository scripts or change execution policy. Any hash
mismatch means stop and obtain review of the changed bytes, never accept a new digest
automatically. Paste only the separately approved A or B block below, not both by default.

No password is included in source, logs, tests, agent messages, or output. Passwords
are entered only at the masked prompt in the owner's private console and disposed
in `finally`. Existing Windows password policy remains in effect. The existing
`HASSAN\firas` identity, its groups/profile/password, and all other existing accounts
are untouched. No services, ACLs, policies, rights, software, network settings,
autologon, enablement, sign-in, credential migration or profile initialization is authorized.

## Revised A: create disabled DAKZO-Owner only

```powershell
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit Windows PowerShell.' }
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Owner administrator console required.' }
if (Microsoft.PowerShell.LocalAccounts\Get-LocalUser -ErrorAction Stop | Where-Object Name -eq 'DAKZO-Owner') { throw 'DAKZO-Owner already exists; stop for review.' }
if (-not (Get-Command Assert-DakzoAccountReadback -CommandType Function -ErrorAction Stop)) { throw 'Reviewed readback function required.' }
$description = 'DAKZO owner custody preparation; not qualified'
$ownerPassword = Read-Host 'New DAKZO-Owner password' -AsSecureString
try {
    $confirm = Read-Host 'Repeat new password' -AsSecureString
    try {
        Assert-DakzoPreparation -Description $description -First $ownerPassword -Second $confirm
    } finally { if ($null -ne $confirm) { $confirm.Dispose() } }
    $created = @(Microsoft.PowerShell.LocalAccounts\New-LocalUser -Name 'DAKZO-Owner' -Password $ownerPassword -Disabled -Description $description -ErrorAction Stop)
    if ($created.Count -ne 1 -or $created[0].Name -cne 'DAKZO-Owner' -or $created[0].SID -isnot [Security.Principal.SecurityIdentifier]) { throw 'Invalid creation identity; stop for review.' }
    $createdSid = $created[0].SID.Value
    $usersGroup = Microsoft.PowerShell.LocalAccounts\Get-LocalGroup -SID 'S-1-5-32-545' -ErrorAction Stop
    if (-not (Microsoft.PowerShell.LocalAccounts\Get-LocalGroupMember -Group $usersGroup.Name -ErrorAction Stop | Where-Object { $_.SID.Value -ceq $createdSid })) {
        Microsoft.PowerShell.LocalAccounts\Add-LocalGroupMember -Group $usersGroup.Name -Member $created[0] -ErrorAction Stop
    }
    Assert-DakzoAccountReadback -ExpectedName 'DAKZO-Owner' -CreatedSid $createdSid
} finally { $ownerPassword.Dispose() }
```

## Revised B: create disabled DAKZO-Run only

```powershell
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit Windows PowerShell.' }
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Owner administrator console required.' }
if (Microsoft.PowerShell.LocalAccounts\Get-LocalUser -ErrorAction Stop | Where-Object Name -eq 'DAKZO-Run') { throw 'DAKZO-Run already exists; stop for review.' }
if (-not (Get-Command Assert-DakzoAccountReadback -CommandType Function -ErrorAction Stop)) { throw 'Reviewed readback function required.' }
$description = 'DAKZO restricted run preparation'
$runPassword = Read-Host 'New DAKZO-Run password' -AsSecureString
try {
    $confirm = Read-Host 'Repeat new password' -AsSecureString
    try {
        Assert-DakzoPreparation -Description $description -First $runPassword -Second $confirm
    } finally { if ($null -ne $confirm) { $confirm.Dispose() } }
    $created = @(Microsoft.PowerShell.LocalAccounts\New-LocalUser -Name 'DAKZO-Run' -Password $runPassword -Disabled -Description $description -ErrorAction Stop)
    if ($created.Count -ne 1 -or $created[0].Name -cne 'DAKZO-Run' -or $created[0].SID -isnot [Security.Principal.SecurityIdentifier]) { throw 'Invalid creation identity; stop for review.' }
    $createdSid = $created[0].SID.Value
    $usersGroup = Microsoft.PowerShell.LocalAccounts\Get-LocalGroup -SID 'S-1-5-32-545' -ErrorAction Stop
    if (-not (Microsoft.PowerShell.LocalAccounts\Get-LocalGroupMember -Group $usersGroup.Name -ErrorAction Stop | Where-Object { $_.SID.Value -ceq $createdSid })) {
        Microsoft.PowerShell.LocalAccounts\Add-LocalGroupMember -Group $usersGroup.Name -Member $created[0] -ErrorAction Stop
    }
    Assert-DakzoAccountReadback -ExpectedName 'DAKZO-Run' -CreatedSid $createdSid
} finally { $runPassword.Dispose() }
```

## Readback and stop behavior

Success returns the exact name and newly created SID, Boolean `Enabled=False`, and
only direct group SID `S-1-5-32-545` (built-in Users, regardless of localization).
Missing/ambiguous/stale account identity, non-Boolean or enabled state, malformed
identity data, unreadable groups, missing Users or additional membership throws.
All groups are enumerated; a second fresh account read follows membership checks.
This is sequential readback, not an atomic SAM snapshot or proof against a concurrent
administrator. Protection, profile/logon rights, indirect privileges and later changes
still require their separate reviews and qualification.

Retain successful readback locally; return only account name, disabled verification
and success/error classification. Exact SID stays available locally for later reviewed
steps. Close the console afterward. On any error, stop; do not enable, sign in, retry,
reset passwords, delete accounts/profiles, remove unrelated memberships or automatically
repair. Creation requests disabled state, but if readback fails **do not claim the
actual current state is disabled**. Retain the failed attempt's evidence and obtain
scoped review before recovery. No account deletion or primary-account change is included.

## Actual verification and limitations

- Both new PowerShell files: parsed with the PowerShell AST parser, zero syntax errors.
- `account-readback.tests.ps1`: 27 prepared behavioral cases using synthetic account,
  group and member objects; no OS command boundary is exercised. Tests do not grep
  source. Coverage includes both account names, false/string/zero/missing Enabled,
  exact name/SID, malformed and missing readback, additional/missing groups, unrelated
  members, and replacement/disappearance/enablement during final readback.
- The initial ordinary `powershell.exe -NoProfile -NonInteractive -File ...` run was
  denied by the current script execution policy before tests ran. An attempted
  scriptblock invocation of the initial test-only bytes then produced **27 executed,
  0 passed, 27 failed, 0 skipped**, all because the implementation did not yet exist.
  That workaround was stopped as a permissible route when the policy constraint was
  clarified; it is disclosed, not treated as policy-compliant verification. No execution
  policy was changed and no OS account command was called.
- The completed harness was subsequently run using ordinary dot-sourcing and the
  owner's exact process-only RemoteSigned authorization: **27 passed, 0 failed,
  0 skipped**, exit 0. The test process was non-administrator. Complete source and
  both hashes were checked first; every OS reader was replaced by a fixture.
  No account reader/writer, credential or ACL operation ran. Before and afterward,
  MachinePolicy/UserPolicy/Process/CurrentUser/LocalMachine were all `Undefined`,
  effective policy `Restricted`; both approved script hashes were unchanged.

Exact command used under Decision 1 (not permission for any changed script):

```text
& 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoLogo -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File 'C:\Users\firas.HASSAN\DAKZO-AUTONOMOUS\qualification\windows-authority\account-readback.tests.ps1'
```

No persistent policy or Group Policy change was made. This result establishes
fixture behavior, not protected OS account readback or independent qualification.
G02 remains 0/61; no account preparation or gate admission has occurred.
