# Proposal only. No loading-time operations. No account writes.
function Assert-DakzoPreparation {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)][string]$Description,
        [Parameter(Mandatory)][Security.SecureString]$First,
        [Parameter(Mandatory)][Security.SecureString]$Second,
        [scriptblock]$Groups = { Microsoft.PowerShell.LocalAccounts\Get-LocalGroup -ErrorAction Stop },
        [scriptblock]$Members = { param($group) Microsoft.PowerShell.LocalAccounts\Get-LocalGroupMember -Group $group -ErrorAction Stop }
    )
    Set-StrictMode -Version Latest
    $ErrorActionPreference = 'Stop'
    if ([string]::IsNullOrWhiteSpace($Description) -or $Description.Length -gt 48) { throw 'Invalid description.' }
    if ($First.Length -eq 0 -or $First.Length -ne $Second.Length) { throw 'Password confirmation failed.' }
    $a = [IntPtr]::Zero
    $b = [IntPtr]::Zero
    try {
        $a = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($First)
        $b = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($Second)
        $different = 0
        for ($i = 0; $i -lt $First.Length * 2; $i++) {
            $different = $different -bor ([Runtime.InteropServices.Marshal]::ReadByte($a,$i) -bxor [Runtime.InteropServices.Marshal]::ReadByte($b,$i))
        }
        if ($different -ne 0) { throw 'Password confirmation failed.' }
    } finally {
        if ($b -ne [IntPtr]::Zero) { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($b) }
        if ($a -ne [IntPtr]::Zero) { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($a) }
    }
    $seen = @{}
    foreach ($group in @(& $Groups)) {
        $sid = $group.SID.Value
        if (!$sid -or $seen.ContainsKey($sid) -or [string]::IsNullOrWhiteSpace($group.Name)) { throw 'Invalid local group inventory.' }
        $seen[$sid] = $true
        $null = & $Members $group.Name
    }
    if (!$seen.ContainsKey('S-1-5-32-545')) { throw 'Users group missing.' }
}
