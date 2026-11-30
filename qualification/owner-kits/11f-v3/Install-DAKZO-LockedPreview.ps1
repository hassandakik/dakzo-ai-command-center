# Local, side-by-side installer for the locked preview only. No elevation,
# downloads, services, registry changes, execution-policy changes, or data deletion.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][ValidateSet('Install','Verify','Launch','Retire','Restore')][string]$Action,
    [Parameter(Mandatory=$true)][ValidatePattern('^[0-9a-f]{64}$')][string]$ExpectedManifestSha256,
    [switch]$Confirmed,
    [ValidatePattern('^[0-9a-f]{32}$')][string]$QualificationRun
)
$ErrorActionPreference='Stop';Set-StrictMode -Version 2.0
if(!$Confirmed){throw 'Explicit -Confirmed required.'}
function Sha([string]$p){(Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant()}
function Plain([string]$p,[bool]$dir){$i=Get-Item -LiteralPath $p -Force;if($i.PSIsContainer -ne $dir -or ($i.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Unexpected path type: $p"}}
function NewDir([string]$p){if(Test-Path -LiteralPath $p){throw "Destination already exists: $p"};[void](New-Item -ItemType Directory -Path $p);Plain $p $true}
function EnsureDir([string]$p){if(!(Test-Path -LiteralPath $p)){NewDir $p};Plain $p $true}
function AssertClosed{if(@(Get-Process -Name 'dakzo-foundation' -ErrorAction SilentlyContinue).Count -gt 0){throw 'Close all DAKZO windows and controllers normally before installation, launch or rollback.'}}
$package=$PSScriptRoot;Plain $package $true
$manifest=Join-Path $package 'package-manifest.json';Plain $manifest $false
if((Sha $manifest) -cne $ExpectedManifestSha256){throw 'Package manifest digest differs.'}
$m=[IO.File]::ReadAllText($manifest)|ConvertFrom-Json
if($m.schema -ne 1 -or $m.version -cne '0.1.0' -or $m.run_id -cnotmatch '^[0-9a-f]{32}$' -or $m.identifier -cne 'com.dakzo.releasepreview11f' -or $m.channel -cne 'locked-owner-preview' -or !$m.preview_only -or $m.production_release_authorized -or $m.general_execution_authorized){throw 'Package scope differs.'}
$names=@('dakzo-foundation.exe','Install-DAKZO-LockedPreview.ps1','README.txt','DEPENDENCIES.json','RELEASE-LIMITATIONS.json')
function VerifyPackage([string]$dir){
    Plain $dir $true;$mf=Join-Path $dir 'package-manifest.json';Plain $mf $false
    if((Sha $mf) -cne $ExpectedManifestSha256){throw 'Installed manifest differs.'}
    $actual=@(Get-ChildItem -LiteralPath $dir -Force)
    if($actual.Count -ne ($names.Count+1) -or @($m.files).Count -ne $names.Count){throw 'Package inventory count differs.'}
    $seen=@{};foreach($r in $m.files){if($r.path -cnotin $names -or $seen.ContainsKey($r.path) -or $r.sha256 -cnotmatch '^[0-9a-f]{64}$' -or $r.bytes -le 0 -or $r.bytes -gt 256MB){throw 'Package manifest record invalid.'};$seen[$r.path]=$true;$f=Join-Path $dir $r.path;Plain $f $false;if((Get-Item -LiteralPath $f).Length -ne $r.bytes -or (Sha $f) -cne $r.sha256){throw "Package file differs: $($r.path)"}}
    foreach($i in $actual){if($i.Name -cne 'package-manifest.json' -and $i.Name -cnotin $names){throw 'Unexpected package entry.'}}
}
VerifyPackage $package
$local=[Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData);Plain $local $true
if($QualificationRun){
    if($QualificationRun -cne $m.run_id){throw 'Qualification run differs.'}
    $stage=Join-Path $env:TEMP ('D11F-'+$QualificationRun);Plain $stage $true
    $root=Join-Path $stage 'install-test'
}else{$root=Join-Path $local 'DAKZO-LockedPreview'}
EnsureDir $root;$versions=Join-Path $root 'versions';$retired=Join-Path $root 'retired';EnsureDir $versions;EnsureDir $retired
$installed=Join-Path $versions $m.run_id;$archive=Join-Path $retired $m.run_id
if($Action -eq 'Install'){
    AssertClosed
    if((Test-Path -LiteralPath $installed) -or (Test-Path -LiteralPath $archive)){throw 'This exact preview version already exists. Use Verify or Restore; no overwrite.'}
    $pending=Join-Path $root ('pending-'+$m.run_id);NewDir $pending
    foreach($n in ($names+@('package-manifest.json'))){[IO.File]::Copy((Join-Path $package $n),(Join-Path $pending $n),$false)}
    VerifyPackage $pending;[IO.Directory]::Move($pending,$installed);VerifyPackage $installed
    Write-Host "phase11f_install_verified=$installed"
}elseif($Action -eq 'Verify'){
    VerifyPackage $installed;Write-Host "phase11f_install_verified=$installed"
}elseif($Action -eq 'Launch'){
    AssertClosed;VerifyPackage $installed
    if(@(Get-ChildItem Env:|Where-Object {$_.Name -match '^(DAKZO_|WEBVIEW2_|TAURI_)'}).Count){throw 'Unexpected lab or WebView override variable is present. Use a clean ordinary PowerShell session.'}
    Start-Process -FilePath (Join-Path $installed 'dakzo-foundation.exe') -WorkingDirectory $installed
}elseif($Action -eq 'Retire'){
    AssertClosed;VerifyPackage $installed;if(Test-Path -LiteralPath $archive){throw 'Retired version already exists.'};[IO.Directory]::Move($installed,$archive);VerifyPackage $archive
    if(Test-Path -LiteralPath $installed){throw 'Retire did not remove installed version path.'}
    Write-Host "phase11f_retire_verified=$archive"
}elseif($Action -eq 'Restore'){
    AssertClosed;VerifyPackage $archive;if(Test-Path -LiteralPath $installed){throw 'Installed version already exists.'};[IO.Directory]::Move($archive,$installed);VerifyPackage $installed
    if(Test-Path -LiteralPath $archive){throw 'Restore did not remove retired version path.'}
    Write-Host "phase11f_restore_verified=$installed"
}
# App data and all previous versions are deliberately retained.
