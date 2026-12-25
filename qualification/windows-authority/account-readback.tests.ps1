$ErrorActionPreference = 'Stop'
$implementation = Join-Path $PSScriptRoot 'account-readback.ps1'
if (Test-Path -LiteralPath $implementation) { . $implementation }

# OS boundaries are replaced with inert fixtures: no accounts, passwords,
# elevation, groups, profiles, or policies are read or changed by these tests.
function New-Fixture([string] $name = 'DAKZO-Owner') {
    $sid = [Security.Principal.SecurityIdentifier]::new('S-1-5-21-111-222-333-1001')
    $account = [pscustomobject]@{ Name = $name; SID = $sid; Enabled = $false }
    return @{
        Name = $name; Sid = $sid.Value; Accounts = @($account); FinalAccounts = @($account)
        Groups = @([pscustomobject]@{ Name = 'Users'; SID = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-545') })
        Members = @{ Users = @([pscustomobject]@{ Name = "MACHINE\$name"; SID = $sid; ObjectClass = 'User'; PrincipalSource = 'Local' }) }
        Reads = 0
    }
}

function Invoke-Fixture($fixture) {
    $readAccount = {
        param($name)
        if ($name -cne $fixture.Name) { throw 'Wrong account query.' }
        $fixture.Reads++
        if ($fixture.Reads -eq 1) { $fixture.Accounts } else { $fixture.FinalAccounts }
    }.GetNewClosure()
    $readGroups = { $fixture.Groups }.GetNewClosure()
    $readMembers = {
        param($name)
        if (-not $fixture.Members.ContainsKey($name)) { throw 'Unreadable group.' }
        $fixture.Members[$name]
    }.GetNewClosure()
    Assert-DakzoAccountReadback -ExpectedName $fixture.Name -CreatedSid $fixture.Sid `
        -ReadAccount $readAccount -ReadGroups $readGroups -ReadMembers $readMembers
}

$cases = @(
    # Each rejection names the missing validation that would incorrectly accept it.
    @{ Name = 'accepts freshly read disabled Owner with Users only'; Valid = $true; Change = {} },
    @{ Name = 'accepts freshly read disabled Run with Users only'; Valid = $true; Change = { $script:fixture = New-Fixture 'DAKZO-Run' } },
    @{ Name = 'rejects enabled account'; Change = { $fixture.Accounts[0].Enabled = $true } },
    @{ Name = 'rejects string false'; Change = { $fixture.Accounts[0].Enabled = 'False' } },
    @{ Name = 'rejects numeric zero'; Change = { $fixture.Accounts[0].Enabled = 0 } },
    @{ Name = 'rejects missing enabled'; Change = { $fixture.Accounts[0].PSObject.Properties.Remove('Enabled') } },
    @{ Name = 'rejects missing account'; Change = { $fixture.Accounts = @() } },
    @{ Name = 'rejects duplicate account rows'; Change = { $fixture.Accounts += $fixture.Accounts[0] } },
    @{ Name = 'rejects wrong exact account name'; Change = { $fixture.Accounts[0].Name = 'DAKZO-Run' } },
    @{ Name = 'rejects case changed account name'; Change = { $fixture.Accounts[0].Name = 'dakzo-owner' } },
    @{ Name = 'rejects replaced account SID'; Change = { $fixture.Accounts[0].SID = [Security.Principal.SecurityIdentifier]::new('S-1-5-21-111-222-333-1002') } },
    @{ Name = 'rejects missing account SID'; Change = { $fixture.Accounts[0].SID = $null } },
    @{ Name = 'rejects forged SID property'; Change = { $fixture.Accounts[0].SID = [pscustomobject]@{ Value = $fixture.Sid } } },
    @{ Name = 'rejects malformed created SID'; Change = { $fixture.Sid = 'not-a-sid' } },
    @{ Name = 'rejects unsupported target name'; Change = { $fixture.Name = 'firas' } },
    @{ Name = 'rejects missing groups'; Change = { $fixture.Groups = @() } },
    @{ Name = 'rejects missing group SID'; Change = { $fixture.Groups[0].SID = $null } },
    @{ Name = 'rejects duplicate group enumeration'; Change = { $fixture.Groups += $fixture.Groups[0] } },
    @{ Name = 'rejects missing Users membership'; Change = { $fixture.Members.Users = @() } },
    @{ Name = 'rejects duplicate membership rows'; Change = { $fixture.Members.Users += $fixture.Members.Users[0] } },
    @{ Name = 'rejects malformed member identity'; Change = { $fixture.Members.Users[0].SID = $null } },
    @{ Name = 'rejects unreadable group'; Change = { $fixture.Members.Remove('Users') } },
    @{ Name = 'rejects unexpected direct group'; Change = {
        $fixture.Groups += [pscustomobject]@{ Name = 'Administrators'; SID = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544') }
        $fixture.Members.Administrators = @($fixture.Members.Users[0])
    } },
    @{ Name = 'accepts unrelated members and groups'; Valid = $true; Change = {
        $fixture.Groups += [pscustomobject]@{ Name = 'Administrators'; SID = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544') }
        $fixture.Members.Administrators = @([pscustomobject]@{ Name = 'MACHINE\firas'; SID = [Security.Principal.SecurityIdentifier]::new('S-1-5-21-111-222-333-1000'); ObjectClass = 'User'; PrincipalSource = 'Local' })
    } },
    @{ Name = 'rejects disappeared final account readback'; Change = { $fixture.FinalAccounts = @() } },
    @{ Name = 'rejects replaced final account readback'; Change = {
        $fixture.FinalAccounts = @([pscustomobject]@{ Name = 'DAKZO-Owner'; SID = [Security.Principal.SecurityIdentifier]::new('S-1-5-21-111-222-333-1002'); Enabled = $false })
    } },
    @{ Name = 'rejects enabled final account readback'; Change = {
        $fixture.FinalAccounts = @([pscustomobject]@{ Name = 'DAKZO-Owner'; SID = [Security.Principal.SecurityIdentifier]::new($fixture.Sid); Enabled = $true })
    } }
)
$passed = 0
$failed = 0
foreach ($case in $cases) {
    $script:fixture = New-Fixture
    & $case.Change
    try {
        $caught = $null
        $result = $null
        try { $result = Invoke-Fixture $fixture } catch { $caught = $_ }
        if ($case.Valid) {
            if ($null -ne $caught) { throw $caught }
            if ($result.Name -cne $fixture.Name -or $result.SID -cne 'S-1-5-21-111-222-333-1001' -or
                $result.Enabled -isnot [bool] -or $result.Enabled -ne $false -or
                @($result.DirectGroupSids).Count -ne 1 -or $result.DirectGroupSids[0] -cne 'S-1-5-32-545' -or
                $fixture.Reads -ne 2) { throw 'Invalid readback result or missing fresh final read.' }
        } else {
            if ($null -eq $caught -or $caught.Exception.Message -notlike 'Account readback:*') {
                throw "Expected explicit readback rejection; received: $caught"
            }
        }
        $passed++
        Write-Output "PASS $($case.Name)"
    } catch {
        $failed++
        Write-Output "FAIL $($case.Name): $($_.Exception.Message)"
    }
}
Write-Output "Account readback: $($cases.Count) executed, $passed passed, $failed failed, 0 skipped."
if ($failed -gt 0) { exit 1 }
