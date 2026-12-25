# Offline-prepared readback only. Loading defines a function; it performs no reads
# or changes. Call only under the separately reviewed/approved owner procedure.
function Assert-DakzoAccountReadback {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory = $true)][string] $ExpectedName,
        [Parameter(Mandatory = $true)][string] $CreatedSid,
        [scriptblock] $ReadAccount = { param($name) Microsoft.PowerShell.LocalAccounts\Get-LocalUser -Name $name -ErrorAction Stop },
        [scriptblock] $ReadGroups = { Microsoft.PowerShell.LocalAccounts\Get-LocalGroup -ErrorAction Stop },
        [scriptblock] $ReadMembers = { param($name) Microsoft.PowerShell.LocalAccounts\Get-LocalGroupMember -Group $name -ErrorAction Stop }
    )
    Set-StrictMode -Version Latest
    $ErrorActionPreference = 'Stop'
    try {
        if ($ExpectedName -cnotin @('DAKZO-Owner', 'DAKZO-Run')) { throw 'Unsupported account name.' }
        $expectedSid = [Security.Principal.SecurityIdentifier]::new($CreatedSid)
        if ($expectedSid.Value -cne $CreatedSid -or $CreatedSid -notmatch '^S-1-5-21-\d+-\d+-\d+-\d+$') {
            throw 'Expected a canonical newly created local-account SID.'
        }
        $memberships = [Collections.Generic.List[string]]::new()
        # Check again after enumeration: a replaced/deleted/enabled identity must
        # not pass using the earlier account object. This is not an atomic OS snapshot.
        foreach ($phase in 0, 1) {
            $accounts = @(& $ReadAccount $ExpectedName)
            if ($accounts.Count -ne 1) { throw 'Missing or ambiguous account readback.' }
            $account = $accounts[0]
            if ($account.Name -isnot [string] -or $account.Name -cne $ExpectedName -or
                $account.SID -isnot [Security.Principal.SecurityIdentifier] -or $account.SID.Value -cne $CreatedSid) {
                throw 'Account identity differs from the created name/SID.'
            }
            if ($account.Enabled -isnot [bool] -or $account.Enabled -ne $false) {
                throw 'Fresh account readback is not strictly disabled.'
            }
            if ($phase -eq 1) { continue }
            $groups = @(& $ReadGroups)
            if ($groups.Count -eq 0) { throw 'Missing group enumeration.' }
            $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
            foreach ($group in $groups) {
                if ($group.Name -isnot [string] -or [string]::IsNullOrWhiteSpace($group.Name) -or
                    $group.SID -isnot [Security.Principal.SecurityIdentifier]) { throw 'Malformed group readback.' }
                if (-not $seen.Add($group.SID.Value)) { throw 'Duplicate group readback.' }
                $matches = 0
                foreach ($member in @(& $ReadMembers $group.Name)) {
                    if ($member.SID -isnot [Security.Principal.SecurityIdentifier]) { throw 'Malformed member identity.' }
                    if ($member.SID.Value -ceq $CreatedSid) { $matches++ }
                }
                if ($matches -gt 1) { throw 'Duplicate account membership readback.' }
                if ($matches -eq 1) { $memberships.Add($group.SID.Value) }
            }
            if ($memberships.Count -ne 1 -or $memberships[0] -cne 'S-1-5-32-545') {
                throw 'Expected exactly built-in Users direct membership.'
            }
        }
        [pscustomobject]@{
            Name = $ExpectedName; SID = $CreatedSid; Enabled = $false
            DirectGroupSids = $memberships.ToArray()
        }
    } catch {
        throw "Account readback: $($_.Exception.Message) Stop for review; no automatic repair or retry."
    }
}
