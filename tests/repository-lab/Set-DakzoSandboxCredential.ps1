[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$expectedRepository = 'Hassan-Merhi/dakzo-integration-sandbox.git'
$git = (Get-Command git -ErrorAction Stop).Source
$managerVersion = & $git credential-manager --version
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($managerVersion)) {
    throw 'The trusted Git for Windows Credential Manager is unavailable.'
}
$secret = Read-Host 'Enter the repository-scoped fine-grained token locally' -AsSecureString
$pointer = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret)
try {
    $token = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($pointer)
    $inputRecord = @(
        'protocol=https'
        'host=github.com'
        "path=$expectedRepository"
        'username=Hassan-Merhi'
        "password=$token"
        ''
    ) -join "`n"
    $inputRecord | & $git credential-manager store
    if ($LASTEXITCODE -ne 0) { throw 'Credential Manager rejected the repository-scoped credential.' }
}
finally {
    if ($null -ne $token) { $token = $null }
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($pointer)
    $secret.Dispose()
}

Write-Host 'Stored a path-scoped credential for the dedicated DAKZO sandbox; the token was not printed.'
