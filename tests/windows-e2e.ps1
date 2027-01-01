# Windows end-to-end check (on GitHub's Windows runners, 2026-12-26): Zetlyn installed by
# install.ps1 from a local release folder, as a user would get it. Checks: it starts without a
# window, the page, Settings -> About, start at login (the Run key), restart, stop (the kernel ends
# on Ctrl+Break and is not killed), the Start menu entry, an update that keeps data and switch,
# uninstall. Made-up data only, no notifications (ZETLYN_NO_NOTIFY).
#
#   .\tests\windows-e2e.ps1 -Release <folder with v<version>\zetlyn-<version>-x86_64-pc-windows-msvc.zip and SHA256SUMS> -Version <version>
param([Parameter(Mandatory)][string]$Release, [Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Port = 7277
$env:ZETLYN_NO_NOTIFY = '1'
$env:ZETLYN_PORT = "$Port"
$env:ZETLYN_FOLDER = Join-Path $env:RUNNER_TEMP 'zetlyn-e2e'
$env:ZETLYN_OPEN = '0'
$env:ZETLYN_MIN_MEMORY_GB = '1'
$env:ZETLYN_VERSION = $Version
$env:ZETLYN_DOWNLOAD = 'http://127.0.0.1:7259'
$AppDir = Join-Path $env:LOCALAPPDATA 'Programs\Zetlyn'
$Log = Join-Path $env:LOCALAPPDATA 'Zetlyn\Logs\zetlyn.log'
$Run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$Shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Zetlyn.lnk'
$Script = Join-Path $PSScriptRoot '..\install.ps1'
$Base = "http://127.0.0.1:$Port"

$script:failed = 0
$script:passed = 0
function Check([string]$name, [bool]$ok, $detail = '') {
  if ($ok) { $script:passed++; Write-Host "ok   $name" } else { $script:failed++; Write-Host "FAIL $name  <- $detail" }
}
function Up { try { $c = New-Object Net.Sockets.TcpClient; $c.Connect('127.0.0.1', $Port); $c.Close(); $true } catch { $false } }
function Ours { Get-Process -Name zetlyn, kernable -ErrorAction SilentlyContinue | Where-Object { $p = $_.Path; $p -and $p.StartsWith($AppDir, [StringComparison]::OrdinalIgnoreCase) } }
function ZetlynPid { (Get-Process -Name zetlyn -ErrorAction SilentlyContinue | Where-Object { $p = $_.Path; $p -and $p.StartsWith($AppDir, [StringComparison]::OrdinalIgnoreCase) } | Select-Object -First 1).Id }
function WaitUp([int]$seconds = 120) { $i = 0; while (-not (Up) -and $i -lt $seconds * 2) { Start-Sleep -Milliseconds 500; $i++ }; Up }
function WaitGone([int]$seconds = 60) { $i = 0; while ((Ours) -and $i -lt $seconds * 2) { Start-Sleep -Milliseconds 500; $i++ }; -not (Ours) }
function Post([string]$path, $body = @{}) { Invoke-RestMethod -Method Post -Uri "$Base$path" -Headers @{ 'X-Zetlyn' = '1' } -ContentType 'application/json' -Body ($body | ConvertTo-Json -Compress) }
function Get-Api([string]$path) { Invoke-RestMethod -Uri "$Base$path" -Headers @{ 'X-Zetlyn' = '1' } }
function LogText { if (Test-Path $Log) { Get-Content -Raw $Log } else { '' } }

$server = Start-Process -PassThru -WindowStyle Hidden -FilePath python -ArgumentList '-m', 'http.server', '7259', '--bind', '127.0.0.1', '--directory', $Release
Start-Sleep -Seconds 2
try {
  Write-Host '== install'
  & $Script
  Check 'installed and running' (WaitUp) (LogText)
  Check 'the program folder holds zetlyn, zetlynw and kernable' ((Test-Path "$AppDir\zetlyn.exe") -and (Test-Path "$AppDir\zetlynw.exe") -and (Test-Path "$AppDir\kernable.exe"))
  Check 'a Start menu entry' (Test-Path $Shortcut)
  Check 'start at login is off at first' ($null -eq (Get-ItemProperty -Path $Run -Name Zetlyn -ErrorAction SilentlyContinue))

  Write-Host '== the page and Settings -> About'
  $page = Invoke-WebRequest -UseBasicParsing -Uri "$Base/"
  Check 'the page loads' ($page.StatusCode -eq 200 -and $page.Content -match '<title>')
  $a = Get-Api '/api/about'
  Check 'About: Windows' ($a.os -eq 'windows' -and $a.system -match '^Windows') "$($a.os) / $($a.system)"
  Check 'About: installed' ($a.installed -eq $true)
  Check 'About: kernable 0.7.0' ($a.kernable -like 'kernable 0.7.0*') $a.kernable
  Check 'About: the log' ($a.log -and (Test-Path $a.log)) $a.log
  $c = Get-Api '/api/connections'
  Check 'no Mac connections offered' (($c.types | Where-Object { $_.type -like 'macos-*' }).Count -eq 0) (($c.types | ForEach-Object { $_.type }) -join ',')
  $key = (Get-FileHash (Join-Path $env:ZETLYN_FOLDER '.keys\instance.key')).Hash

  Write-Host '== the built-in model on the processor (the smallest, downloaded by Zetlyn)'
  Post '/api/model/pull' @{ model = 'builtin/qwen3-0.6b' } | Out-Null
  $i = 0
  do { Start-Sleep -Seconds 3; $m = Get-Api '/api/model'; $i++ } while (-not $m.pull.done -and $i -lt 200)
  Check 'the model is downloaded and checked' ([bool]$m.pull.done -and -not $m.pull.error) ($m.pull | ConvertTo-Json -Compress)
  $ping = Invoke-RestMethod -Method Post -Uri "$Base/api/model/ping" -Headers @{ 'X-Zetlyn' = '1' } -ContentType 'application/json' -Body '{"model":"builtin/qwen3-0.6b"}' -TimeoutSec 600
  Check 'it answers on the processor, in JSON' ($ping.ok -eq $true -and $ping.answer -match '"ok"\s*:\s*true') ($ping | ConvertTo-Json -Compress)
  Write-Host "     answered in $([math]::Round($ping.seconds, 1)) s"

  Write-Host '== start at login'
  $on = Post '/api/autostart' @{ on = $true }
  $val = (Get-ItemProperty -Path $Run -Name Zetlyn -ErrorAction SilentlyContinue).Zetlyn
  Check 'switched on: the Run key starts zetlynw quietly' ($on.on -eq $true -and $val -like '*zetlynw.exe*--quiet*') $val
  $off = Post '/api/autostart' @{ on = $false }
  Check 'switched off: the Run key value is gone' ($off.on -eq $false -and $null -eq (Get-ItemProperty -Path $Run -Name Zetlyn -ErrorAction SilentlyContinue))

  Write-Host '== restart'
  $old = ZetlynPid
  Post '/api/restart' | Out-Null
  $i = 0; while (((ZetlynPid) -eq $old -or -not (Up)) -and $i -lt 240) { Start-Sleep -Milliseconds 500; $i++ }
  $new = ZetlynPid
  Check 'restarted: a new Zetlyn, the page is back' ($new -and $new -ne $old -and (Up)) "$old -> $new"
  Check 'the restart stopped the kernel cleanly' ((LogText) -match 'kernel stopped \(exit code: 0\)' -and (LogText) -notmatch 'did not stop within') ((LogText) -split "`n" | Select-String 'kernel|stopp' | Select-Object -Last 5)

  Write-Host '== stop'
  $before = ([regex]::Matches((LogText), 'kernel stopped \(exit code: 0\)')).Count
  $t = [Diagnostics.Stopwatch]::StartNew()
  $s = Post '/api/stop'
  Check 'Stop answers: installed, how to start again' ($s.ok -eq $true -and $s.installed -eq $true)
  $gone = WaitGone 30
  Check 'stopped: Zetlyn and its kernel are gone' $gone ((Ours | ForEach-Object { "$($_.Name) $($_.Id)" }) -join ', ')
  $after = ([regex]::Matches((LogText), 'kernel stopped \(exit code: 0\)')).Count
  Check 'the kernel ended on Ctrl+Break, not killed' ($after -eq $before + 1 -and (LogText) -notmatch 'did not stop within') "$($t.Elapsed.TotalSeconds) s"

  Write-Host '== the Start menu entry starts it again'
  $lnk = (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut)
  Start-Process -FilePath $lnk.TargetPath -ArgumentList "$($lnk.Arguments) --quiet"
  Check 'running again' (WaitUp)
  Check 'the same instance (its key unchanged)' ((Get-FileHash (Join-Path $env:ZETLYN_FOLDER '.keys\instance.key')).Hash -eq $key)

  Write-Host '== update (the same command again)'
  Post '/api/autostart' @{ on = $true } | Out-Null
  & $Script
  Check 'updated and running' (WaitUp)
  Check 'start at login kept' ($null -ne (Get-ItemProperty -Path $Run -Name Zetlyn -ErrorAction SilentlyContinue))
  Check 'data kept' ((Get-FileHash (Join-Path $env:ZETLYN_FOLDER '.keys\instance.key')).Hash -eq $key)

  Write-Host '== uninstall'
  & ([scriptblock]::Create((Get-Content -Raw $Script))) uninstall
  Check 'nothing runs' (WaitGone 30)
  Check 'program, Start menu entry and Run key removed' (-not (Test-Path $AppDir) -and -not (Test-Path $Shortcut) -and $null -eq (Get-ItemProperty -Path $Run -Name Zetlyn -ErrorAction SilentlyContinue))
  Check 'your data stays' (Test-Path (Join-Path $env:ZETLYN_FOLDER '.keys\instance.key'))
} finally {
  Ours | Stop-Process -Force -ErrorAction SilentlyContinue
  Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
  Write-Host ''
  Write-Host '== the log'
  Write-Host (LogText)
}
Write-Host "$script:passed passed, $script:failed failed"
if ($script:failed -gt 0) { exit 1 }
