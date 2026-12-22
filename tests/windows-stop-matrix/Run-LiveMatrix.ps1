# DAKZO isolated fault test: deliberately hangs and terminates disposable test controllers and closes test UI processes. Normal Windows PowerShell, no admin.
& {
 $ErrorActionPreference='Stop'
 $repo=Join-Path $env:USERPROFILE 'DAKZO-AUTONOMOUS'
 $base='c76137ebf86452f027ea90eef89f99e581b9a052'
 $root=Join-Path $env:TEMP ('dakzo-stop-'+[guid]::NewGuid().ToString('N').Substring(0,8))
 $wt=Join-Path $root 'wt'
 $log=Join-Path $env:USERPROFILE ('Downloads\DAKZO-LIVE-MATRIX-'+(Get-Date -Format yyyyMMdd-HHmmss)+'.txt')
 function Write-DakzoLog([string]$line) { Add-Content -LiteralPath $log -Value $line -Encoding UTF8; Write-Host $line }
 function Invoke-DakzoCheck([string]$exe,[string[]]$arguments) {
   $ErrorActionPreference='Continue'
   $lines=@(& $exe @arguments 2>&1 | ForEach-Object {$_.ToString()})
   $code=$LASTEXITCODE
   foreach($line in $lines){ if($line -notmatch '^\s*(Compiling |Fresh |Checking |System.Management.Automation.RemoteException|test .* \.\.\. ok$)'){Write-DakzoLog ($line.Replace($env:USERPROFILE,'<home>'))} }
   if($code -ne 0){throw "$exe exit $code"}
   return ($lines -join [Environment]::NewLine)
 }
 try {
  if(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Use non-elevated PowerShell'}
  if(!(Test-Path -LiteralPath $repo)){throw 'Missing DAKZO checkout'}
  New-Item -Type Directory -Path $root | Out-Null
  $patch=Join-Path $root 'stop.patch'
  $packed=[Convert]::FromBase64String(@'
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
'@)
  $mem=[IO.MemoryStream]::new($packed)
  $zip=[IO.Compression.GZipStream]::new($mem,[IO.Compression.CompressionMode]::Decompress)
  $out=[IO.File]::Create($patch)
  try {$zip.CopyTo($out)} finally {$out.Dispose();$zip.Dispose();$mem.Dispose()}
  $digest=(Get-FileHash -LiteralPath $patch -Algorithm SHA256).Hash
  if($digest -ne 'b63495aad4e1aa1f06a78d8810195e2b20b07237737f65abab46c50bb8b5b972'){throw 'Patch digest mismatch'}
  Write-DakzoLog "Start UTC $([datetime]::UtcNow.ToString('o'))"
  Write-DakzoLog "Patch $digest"
  $null=Invoke-DakzoCheck git @('-C',$repo,'fetch','--no-tags','https://github.com/hassandakik/dakzo-ai-command-center.git','refs/heads/development/autonomous-engine')
  $null=Invoke-DakzoCheck git @('-C',$repo,'-c','core.autocrlf=false','worktree','add','--detach',$wt,$base)
  Push-Location -LiteralPath $wt
  try {
   if((Invoke-DakzoCheck git @('rev-parse','HEAD')) -ne $base){throw 'Wrong base'}
   $null=Invoke-DakzoCheck git @('-c','core.autocrlf=false','apply','--cached','--check',$patch)
   $null=Invoke-DakzoCheck git @('-c','core.autocrlf=false','apply','--cached',$patch)
   $expected=@{
    'src-tauri/src/controller.rs' = 'f30d9b19adee3071ee499a13ff7a2b62f96960a1'
    'src-tauri/src/development/mod.rs' = 'c8961c4cbbdb3e65b5dacee9f53cf21b3dc83cd0'
    'src-tauri/src/live.rs' = 'df214b3102688eb56f31c6541f08e16c90294818'
    'src-tauri/src/main.rs' = '5ffde95ecbc0e9f33ef123b8dc6559de84b5a80e'
    'src-tauri/src/supervisor.rs' = 'd2e3a2459762b61b25095fa778a64f8d12971340'
    'src/main.tsx' = '0c43f2c70e4eeb70497ab42184a1b7947b34e813'
   }
   foreach($path in $expected.Keys){
     Write-DakzoLog "Checking $path"
     if((Invoke-DakzoCheck git @('rev-parse',(':'+$path))) -ne $expected[$path]){throw "Wrong index $path"}
     $null=Invoke-DakzoCheck git @('-c','core.autocrlf=false','checkout-index','-f','--',$path)
     if((Invoke-DakzoCheck git @('hash-object','--no-filters',$path)) -ne $expected[$path]){throw "Wrong bytes $path"}
   }
   $null=Invoke-DakzoCheck git @('-c','core.whitespace=cr-at-eol','diff','--cached','--check')
   $null=Invoke-DakzoCheck cargo @('--version')
   Write-DakzoLog 'Isolated, instrumented WebView2. Automated DOM clicks, injected worker stalls, synthetic cancellation token. No G02 credit.'
   $modules=Join-Path $repo 'node_modules'
   if((git -C $repo rev-parse HEAD:package-lock.json) -ne (git rev-parse HEAD:package-lock.json)){throw 'Different dependency lock'}
   Copy-Item -LiteralPath $modules -Destination (Join-Path $wt 'node_modules') -Recurse -Force
   $conf=Join-Path $wt 'src-tauri\tauri.conf.json'
   $cfg=Get-Content $conf -Raw | ConvertFrom-Json
   $cfg.identifier='com.dakzo.stoptrial'
   $cfg.app.windows[0].title='DAKZO STOP TEST - DO NOT INTERACT'
   $cfg.build.PSObject.Properties.Remove('devUrl')
   [IO.File]::WriteAllText($conf,($cfg|ConvertTo-Json -Depth 20))
   $null=Invoke-DakzoCheck npm.cmd @('run','build')
   $target=Join-Path $root 'target'
   Write-Host 'Building isolated desktop test. This may take several minutes.'
   $null=Invoke-DakzoCheck cargo @('build','--locked','--offline','--manifest-path','src-tauri/Cargo.toml','--bin','dakzo-foundation','--target-dir',$target)
   $exe=Join-Path $target 'debug\dakzo-foundation.exe'
   $hz=[Diagnostics.Stopwatch]::Frequency
   Write-DakzoLog "QPC Hz=$hz binary=$((Get-FileHash $exe).Hash) benchmarks=100/100/500 ms"
   function Start-TrialApp([string]$arg){
    $info=[Diagnostics.ProcessStartInfo]::new()
    $info.FileName=$binary
    $info.Arguments=$arg
    $info.WorkingDirectory=$dir
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    foreach($key in @($info.EnvironmentVariables.Keys)){
     if($key -match '^(DAKZO_|WEBVIEW2_)'){$info.EnvironmentVariables.Remove($key)}
    }
    $info.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER']=Join-Path $dir ('view'+$arg)
    $proc=[Diagnostics.Process]::Start($info)
    $null=$proc.Handle
    return $proc
   }
   function Stop-TrialApp($proc){
    if($null -ne $proc -and !$proc.HasExited){
     $proc.Kill()
     if(!$proc.WaitForExit(8000)){throw 'Test app did not exit'}
    }
   }
   function Read-TrialEvent([string]$name){
    $path=Join-Path $dir $name
    if([IO.File]::Exists($path)){
     try { $v=[IO.File]::ReadAllText($path); if($v -match '^\d+$'){return [long]$v} }catch{}
    }
    return 0
   }
   function Wait-TrialEvent([string]$name,$proc){
    $timer=[Diagnostics.Stopwatch]::StartNew()
    while($timer.Elapsed.TotalSeconds -lt 30){
     $v=Read-TrialEvent $name
     if($v){return $v}
     if($proc.HasExited){throw "Exited before $name code=$($proc.ExitCode)"}
     if((Read-TrialEvent 'unsafe') -or (Read-TrialEvent 'unavailable')){throw "Unexpected startup state waiting for $name"}
     Start-Sleep -Milliseconds 25
    }
    throw "Timeout waiting for $name"
   }
   $maxA=0;$maxB=0;$maxC=0;$miss=0;$count=0
   foreach($i in 1..20){
    foreach($mode in @('prepare','export','models','batch','poll','kill','hang')){
     $dir=Join-Path $root "$mode-$i"
     $null=New-Item -ItemType Directory -Path $dir
     $binary=Join-Path $dir 'dakzo-foundation.exe'
     $null=New-Item -ItemType HardLink -Path $binary -Target $exe
     Get-ChildItem (Join-Path $target 'debug\*.dll') | Copy-Item -Destination $dir
     [IO.File]::WriteAllText((Join-Path $dir 'case'),$mode)
     $app=$null;$other=$null;$again=$null
     try{
      Write-Host "Trial $i/20 $mode"
      $app=Start-TrialApp ''
      $null=Wait-TrialEvent 'ready' $app
      if($mode -in 'kill','hang'){
       $fault=if($mode -eq 'kill'){'killed'}else{'suspended'}
       $start=Wait-TrialEvent $fault $app
       $detect=Wait-TrialEvent 'detected' $app
       $loss=Wait-TrialEvent 'loss_cancel' $app
       $c=1000.0*($loss-$detect)/$hz
       if($detect -lt $start -or $c -lt 0 -or (Read-TrialEvent 'entered')){throw 'Invalid loss sequence'}
       if($mode -eq 'hang'){
        $end=Wait-TrialEvent 'resumed' $app
        if($loss -ge $end){throw 'No cancellation during suspension'}
       }
       $other=Start-TrialApp '--second'
       $null=Wait-TrialEvent 'refused' $other
       if($app.HasExited){throw 'First process exited prematurely'}
       Stop-TrialApp $other
       $expect='reacquired'
       $maxC=[Math]::Max([double]$maxC,[double]$c)
       if($c -gt 500){$miss++}
       Write-DakzoLog "$mode $i fault=$start detected=$detect cancel=$loss detectionToCancelMs=$c second=refused"
      }else{
       $entered=Wait-TrialEvent 'entered' $app
       $clock=Wait-TrialEvent 'clock' $app
       $js=Wait-TrialEvent 'click' $app
       $round=Wait-TrialEvent 'round' $app
       $cancel=Wait-TrialEvent 'cancel' $app
       $marker=Wait-TrialEvent 'marker' $app
       $journal=Wait-TrialEvent 'journal' $app
       if($mode -eq 'poll'){
        $suspend=Wait-TrialEvent 'suspended' $app
        $poll=Wait-TrialEvent 'polling' $app
        $resume=Wait-TrialEvent 'resumed' $app
        if($poll -lt $suspend -or $clock -lt $poll -or $cancel -ge $resume){throw 'Suspension did not overlap stop'}
       }
       $a=1000.0*($entered-$clock)/$hz
       $b=1000.0*($cancel-$entered)/$hz
       if($a -lt 0 -or $b -lt 0 -or $marker -lt $cancel -or $journal -lt $cancel){throw 'Invalid stop sequence'}
       $maxA=[Math]::Max([double]$maxA,[double]$a)
       $maxB=[Math]::Max([double]$maxB,[double]$b)
       if($a -gt 100 -or $b -gt 100){$miss++}
       Write-DakzoLog "$mode $i jsClickUs=$js syncRoundUs=$round preClick=$clock entered=$entered cancel=$cancel marker=$marker journal=$journal clickUpperMs=$a handlerToCancelMs=$b"
       $expect='locked'
      }
      Stop-TrialApp $app
      Start-Sleep -Milliseconds 800
      $again=Start-TrialApp '--restart'
      $null=Wait-TrialEvent $expect $again
      Write-DakzoLog "$mode $i restart=$expect"
      $count++
     }catch{
      Write-DakzoLog "$mode $i events=$((Get-ChildItem -File $dir -Name) -join ',')"
      throw
     }finally{
      if((Read-TrialEvent 'suspended') -and !(Read-TrialEvent 'resumed')){Start-Sleep -Seconds 5}
      Stop-TrialApp $other
      Stop-TrialApp $again
      Stop-TrialApp $app
     }
    }
   }
   Write-DakzoLog "Trials=$count worstClickUpperMs=$maxA worstHandlerToCancelMs=$maxB worstDetectionToCancelMs=$maxC benchmarkMisses=$miss"
  } finally { Pop-Location }
 } catch {Write-DakzoLog ("STOPPED line "+$_.InvocationInfo.ScriptLineNumber+' '+$_.Exception.Message)}
 finally {Write-DakzoLog "End UTC $([datetime]::UtcNow.ToString('o'))"; Write-Host "Return $log"; Write-Host "Retained temporary trial data in $root"}
}
