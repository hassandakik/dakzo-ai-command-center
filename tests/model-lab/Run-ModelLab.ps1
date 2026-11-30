# Explicit owner-run local inference experiment; not production authorization.
[CmdletBinding()]
param(
    [ValidateSet('qwen2.5-coder:1.5b','qwen2.5-coder:3b','qwen2.5-coder:7b','qwen3:4b-instruct-2507-q4_K_M')]
    [string]$Model = 'qwen2.5-coder:1.5b',
    [ValidateSet('Evaluate','Cancel')][string]$Mode = 'Evaluate',
    [switch]$LocalOnlyConfirmed,
    [string]$ReviewRun
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Use normal non-administrator PowerShell.' }
if (Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue) { throw 'Close DAKZO and its dev server first.' }
$vars = @('DAKZO_MODEL_RUN','DAKZO_MODEL_MODE','DAKZO_MODEL_NAME','DAKZO_MODEL_DIGEST','DAKZO_MODEL_COMMIT')
foreach ($key in $vars + @('DAKZO_DASHBOARD_RUN','DAKZO_DASHBOARD_MODE')) {
    if ([Environment]::GetEnvironmentVariable($key,'Process')) { throw "Inherited lab activation detected: $key" }
}
if ($ReviewRun -and ($LocalOnlyConfirmed -or $PSBoundParameters.ContainsKey('Model') -or $PSBoundParameters.ContainsKey('Mode'))) {
    throw 'Review is a separate offline mode; do not supply evaluation parameters.'
}
function Get-LocalJson([string]$Route) {
    if ($Route -notin @('/api/version','/api/tags')) { throw 'Unexpected route' }
    $result = & curl.exe --silent --show-error --fail --noproxy '*' --max-time 5 --max-filesize 262144 ("http://127.0.0.1:11434" + $Route)
    if ($LASTEXITCODE -ne 0) { throw 'Local Ollama preflight failed. Confirm the owner-started local server is available.' }
    $result | Out-String | ConvertFrom-Json
}
Push-Location $repo
try {
    if ($ReviewRun) {
        if ($ReviewRun -cnotmatch '^[a-f0-9]{32}$') { throw 'Use the original 32-character model_run_id.' }
        $dir = Join-Path $env:LOCALAPPDATA "com.dakzo.foundationpreview\model-lab\$ReviewRun"
        if (!(Test-Path -LiteralPath (Join-Path $dir 'config.json') -PathType Leaf)) { throw 'No saved model run.' }
        $env:DAKZO_MODEL_RUN = $ReviewRun
        $env:DAKZO_MODEL_MODE = 'review'
        Write-Host "Review only; no inference or API requests authorized: $ReviewRun"
    } else {
        if (!$LocalOnlyConfirmed) { throw 'Start the owner-controlled Ollama server in local-only mode and confirm its log before using -LocalOnlyConfirmed.' }
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty) { throw 'Model lab requires a clean tracked checkout.' }
        $commit = (& git rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or $commit -cnotmatch '^[a-f0-9]{40}$') { throw 'Cannot identify source commit.' }
        $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 11434 -ErrorAction Stop)
        if (!$listeners -or @($listeners | Where-Object { $_.LocalAddress -notin @('127.0.0.1','::1') }).Count) {
            throw 'Ollama must listen only on loopback; do not change firewall or VPN settings.'
        }
        if (!(@($listeners | Where-Object { $_.LocalAddress -eq '127.0.0.1' }).Count)) { throw 'IPv4 loopback listener unavailable.' }
        foreach ($listener in $listeners) {
            $proc = Get-Process -Id $listener.OwningProcess -ErrorAction Stop
            if ($proc.ProcessName -ine 'ollama') { throw 'Unexpected process owns the model endpoint.' }
        }
        $version = Get-LocalJson '/api/version'
        $tags = Get-LocalJson '/api/tags'
        $entry = @($tags.models | Where-Object { $_.name -ceq $Model })
        if ($entry.Count -ne 1) { throw "Expected exactly one installed local tag: $Model. Pull it separately if authorized." }
        $item = $entry[0]
        $expectedFamily = if ($Model -ceq 'qwen3:4b-instruct-2507-q4_K_M') { 'qwen3' } else { 'qwen2' }
        if ($expectedFamily -ceq 'qwen3' -and $item.details.quantization_level -cne 'Q4_K_M') { throw 'Expected the exact Qwen3 Q4_K_M quantization.' }
        if ($item.digest -cnotmatch '^[a-f0-9]{64}$' -or $item.size -le 0 -or $item.size -gt 8000000000 -or
            $item.remote_host -or $item.remote_model -or $item.details.format -cne 'gguf' -or $item.details.family -cne $expectedFamily) {
            throw 'Model metadata rejected; do not substitute a remote model.'
        }
        # No installation, model download, or service launch in this script.
        & cargo test --locked --manifest-path (Join-Path $repo 'src-tauri\Cargo.toml')
        if ($LASTEXITCODE -ne 0) { throw 'Regular tests failed; inference not authorized.' }
        $current = (& git rev-parse HEAD).Trim()
        $dirty = & git status --porcelain --untracked-files=no
        if ($LASTEXITCODE -ne 0 -or $dirty -or $current -cne $commit) { throw 'Checkout changed during preparation.' }
        $env:DAKZO_MODEL_RUN = [guid]::NewGuid().ToString('N')
        $env:DAKZO_MODEL_MODE = $Mode.ToLowerInvariant()
        $env:DAKZO_MODEL_NAME = $Model
        $env:DAKZO_MODEL_DIGEST = $item.digest
        $env:DAKZO_MODEL_COMMIT = $commit
        Write-Host "model_run_id=$env:DAKZO_MODEL_RUN"
        Write-Host "model_mode=$Mode"
        Write-Host "model_name=$Model"
        Write-Host "model_digest=$($item.digest)"
        Write-Host "ollama_version=$($version.version)"
        Write-Host "model_bytes=$($item.size)"
        Write-Host "model_directory=$env:LOCALAPPDATA\com.dakzo.foundationpreview\model-lab\$env:DAKZO_MODEL_RUN"
        Write-Host 'Model inference will not start until the fixed-action checkbox and Start local AI evaluation are used.'
        if ($Mode -eq 'Cancel') { Write-Host 'Click Emergency stop as soon as INFERENCE REQUEST SENT appears. Do not take screenshots until after cancellation.' }
    }
    & npm.cmd run tauri dev
    if ($LASTEXITCODE -ne 0) { throw 'Application exit was unsuccessful; retain run files for review.' }
    Write-Host 'Model lab session ended. Keep the original run and report; no automatic retry.'
} finally {
    foreach ($key in $vars) { Remove-Item "Env:$key" -ErrorAction SilentlyContinue }
    Pop-Location
}
