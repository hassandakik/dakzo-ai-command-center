[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][switch]$LocalOnlyConfirmed,
    [ValidatePattern('^[A-Za-z0-9._:-]{1,64}$')][string]$Model = 'qwen2.5-coder:3b',
    [ValidatePattern('^$|^[A-Za-z0-9._:-]{1,64}$')][string]$FallbackModel = '',
    [ValidateRange(1,60)][int]$ProjectBudgetMinutes = 60,
    [ValidatePattern('^$|^[0-9a-fA-F-]{36}$')][string]$ContinueRunId = ''
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run from the ordinary owner account, not elevated PowerShell.' }
if (!$LocalOnlyConfirmed) { throw 'Confirm Ollama is local-only and cloud routing is disabled.' }
$listeners = @()
try {
    $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop | ForEach-Object { [pscustomobject]@{ Address = $_.LocalAddress; ProcessId = $_.OwningProcess } })
} catch [Microsoft.Management.Infrastructure.CimException] {
    $listeners = @(netstat.exe -ano -p tcp | ForEach-Object {
        if ($_ -match '^\s*TCP\s+(\S+):11434\s+\S+\s+LISTENING\s+(\d+)\s*$') { [pscustomobject]@{ Address = $Matches[1].Trim('[',']'); ProcessId = [int]$Matches[2] } }
    })
}
if (!$listeners -or @($listeners | Where-Object { $_.Address -notin @('127.0.0.1','::1') }).Count) { throw 'Ollama must listen only on loopback.' }
foreach ($listener in $listeners) {
    if ((Get-Process -Id $listener.ProcessId -ErrorAction Stop).ProcessName -ine 'ollama') { throw 'Unexpected process owns port 11434.' }
}
$manifest = Join-Path $repo 'src-tauri\Cargo.toml'
$env:DAKZO_OWNER_ACCEPTANCE_MODEL = $Model
if ($FallbackModel) { $env:DAKZO_OWNER_ACCEPTANCE_FALLBACK_MODEL = $FallbackModel }
$evidenceRoot = Join-Path $repo 'tests\repository-lab\evidence\phase3'
New-Item -ItemType Directory -Force -Path $evidenceRoot | Out-Null
$env:DAKZO_OWNER_ACCEPTANCE_RUNS = $evidenceRoot
$env:DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS = [string]($ProjectBudgetMinutes * 60)
if ($ContinueRunId) { $env:DAKZO_OWNER_CONTINUATION_RUN = $ContinueRunId }
Push-Location $repo
try {
    $testName = if ($ContinueRunId) { 'development::tests::owner_phase3_continue_failed_in_production_podman' } else { 'development::tests::owner_phase3_multibatch_in_production_podman' }
    & cargo test --locked --manifest-path $manifest $testName -- --ignored --exact --nocapture --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'Phase 3 autonomous acceptance failed closed. Retain the run evidence and do not report success.' }
    Write-Host 'Status: PHASE3_AUTONOMOUS_ACCEPTANCE_PASSED'
} finally {
    Remove-Item Env:DAKZO_OWNER_ACCEPTANCE_MODEL -ErrorAction SilentlyContinue
    Remove-Item Env:DAKZO_OWNER_ACCEPTANCE_FALLBACK_MODEL -ErrorAction SilentlyContinue
    Remove-Item Env:DAKZO_OWNER_ACCEPTANCE_RUNS -ErrorAction SilentlyContinue
    Remove-Item Env:DAKZO_OWNER_ACCEPTANCE_BUDGET_SECONDS -ErrorAction SilentlyContinue
    Remove-Item Env:DAKZO_OWNER_CONTINUATION_RUN -ErrorAction SilentlyContinue
    Pop-Location
}
