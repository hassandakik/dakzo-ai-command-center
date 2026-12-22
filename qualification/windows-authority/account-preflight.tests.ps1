# Only synthetic values and injected group readers. Requires separate review.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'account-preflight.ps1')
$groups = {
    [pscustomobject]@{ Name='Users'; SID=[pscustomobject]@{ Value='S-1-5-32-545' } }
    [pscustomobject]@{ Name='Other'; SID=[pscustomobject]@{ Value='S-1-5-32-544' } }
}
$ok = { param($name) }
$broken = { param($name) if ($name -eq 'Other') { throw 'Group unavailable.' } }
function Test-PreparationCase($size, $last, $reader, $expected) {
    $a = [Security.SecureString]::new()
    $b = [Security.SecureString]::new()
    try {
        $a.AppendChar([char]65)
        $b.AppendChar([char]$last)
        $actual = 'success'
        try {
            Assert-DakzoPreparation -Description ('x' * $size) -First $a -Second $b -Groups $groups -Members $reader
        } catch { $actual = $_.Exception.Message }
        if ($actual -cne $expected) { throw 'Unexpected preparation outcome.' }
    } finally { $a.Dispose(); $b.Dispose() }
}
Test-PreparationCase 48 65 $ok 'success'
Test-PreparationCase 49 65 $ok 'Invalid description.'
Test-PreparationCase 48 66 $ok 'Password confirmation failed.'
Test-PreparationCase 48 65 $broken 'Group unavailable.'
'Four synthetic preparation checks passed.'
