# Installs Zetlyn on Windows 10 or 11 (x64; Windows 11 on Arm runs it emulated), with the kernable
# it runs on. In PowerShell:
#
#   irm https://zetlyn.com/install.ps1 | iex
#
# - Puts zetlyn.exe, zetlynw.exe and kernable.exe into %LOCALAPPDATA%\Programs\Zetlyn: no
#   administrator rights.
# - Makes the working folder %USERPROFILE%\zetlyn, where your data and models stay.
# - Adds Zetlyn to the Start menu. Start at login stays off until you switch it on in
#   Settings -> About (then Windows starts Zetlyn from the registry's Run key when you log in).
# - Starts Zetlyn without a window and opens it in the browser; the setup there does the rest.
#   Its log goes to %LOCALAPPDATA%\Zetlyn\Logs. The language model runs on the processor.
#
# The same command again updates Zetlyn and keeps your data. To remove it:
#   & ([scriptblock]::Create((irm https://zetlyn.com/install.ps1))) uninstall
#
# Settings (for testing): ZETLYN_VERSION (default: the latest release), ZETLYN_DOWNLOAD (where the
# releases lie; default GitHub), ZETLYN_APP (the program folder), ZETLYN_FOLDER (the working
# folder), ZETLYN_PORT, ZETLYN_OPEN=0 (do not open the browser), ZETLYN_MIN_MEMORY_GB (default 8).

& {
  param([string]$Action = '')
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $Repo = 'https://github.com/zetlynhq/zetlyn'
  $Download = if ($env:ZETLYN_DOWNLOAD) { $env:ZETLYN_DOWNLOAD } else { "$Repo/releases/download" }
  $AppDir = if ($env:ZETLYN_APP) { $env:ZETLYN_APP } else { Join-Path $env:LOCALAPPDATA 'Programs\Zetlyn' }
  $Folder = if ($env:ZETLYN_FOLDER) { $env:ZETLYN_FOLDER } else { Join-Path $env:USERPROFILE 'zetlyn' }
  $Port = if ($env:ZETLYN_PORT) { [int]$env:ZETLYN_PORT } else { 7240 }
  $Logs = Join-Path $env:LOCALAPPDATA 'Zetlyn\Logs'
  $Run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  $Shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Zetlyn.lnk'

  function Say([string]$t) { Write-Host $t }
  function Up {
    try { $c = New-Object Net.Sockets.TcpClient; $c.Connect('127.0.0.1', $Port); $c.Close(); return $true } catch { return $false }
  }
  function Ours {
    # Zetlyn's processes from this program folder. The path is read once: a process that ends
    # between two reads has none the second time.
    Get-Process -Name zetlyn, kernable -ErrorAction SilentlyContinue | Where-Object { $p = $_.Path; $p -and $p.StartsWith($AppDir, [StringComparison]::OrdinalIgnoreCase) }
  }
  function Stop-Zetlyn {
    if ((Up) -and (Ours)) {
      try { Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$Port/api/stop" -Headers @{ 'X-Zetlyn' = '1' } -ContentType 'application/json' -Body '{}' | Out-Null } catch {}
    }
    # Zetlyn finishes running work and stops its kernel; Windows replaces no program that runs.
    $i = 0
    while ((Ours) -and $i -lt 120) { Start-Sleep -Milliseconds 500; $i++ }
    Ours | Stop-Process -Force -ErrorAction SilentlyContinue
  }
  function Launch-Args { "--folder `"$Folder`" --port $Port" }

  try {
    if ($Action -eq 'uninstall') {
      Say 'Removing Zetlyn...'
      Stop-Zetlyn
      Remove-ItemProperty -Path $Run -Name Zetlyn -ErrorAction SilentlyContinue
      Remove-Item -Force -ErrorAction SilentlyContinue $Shortcut
      Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $AppDir
      Say 'Zetlyn is removed: the program, its Start menu entry and start at login.'
      Say "Your data stays in $Folder and the log in ${Logs}: delete them yourself if you want them gone."
      return
    }

    Say 'Installing Zetlyn'
    Say ''
    $arch = $env:PROCESSOR_ARCHITECTURE
    if ($arch -ne 'AMD64' -and $arch -ne 'ARM64') { throw "Zetlyn runs on x64 Windows (and emulated on Windows 11 on Arm); this computer is $arch." }
    $build = [int](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuild
    if ($build -lt 17763) { throw 'Zetlyn needs Windows 10 version 1809 or later, or Windows 11.' }
    $memGb = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)
    $drive = (Get-Item $env:USERPROFILE).PSDrive
    $freeGb = [math]::Floor($drive.Free / 1GB)
    Say "  This computer: Windows ($arch), $memGb GB memory, $freeGb GB free"
    if ($freeGb -lt 8) { throw "Zetlyn and its model need about 8 GB free; $freeGb GB are free." }
    $minMem = if ($env:ZETLYN_MIN_MEMORY_GB) { [int]$env:ZETLYN_MIN_MEMORY_GB } else { 8 }
    if ($memGb -lt $minMem) { throw "Zetlyn's model needs at least 8 GB of memory; this computer has $memGb GB." }
    Say '  Note: on Windows the language model runs on the processor: slower than on a Mac (16 GB memory recommended).'
    if ((Test-Path $Folder) -and -not (Test-Path (Join-Path $Folder '.keys\instance.key')) -and (Get-ChildItem -Force $Folder | Select-Object -First 1)) {
      throw "$Folder already holds other files. Move them, or choose another folder: `$env:ZETLYN_FOLDER = '...' first."
    }
    if ((Up) -and -not (Ours)) { throw "another program uses port $Port (another Zetlyn?). Stop it, or choose another port: `$env:ZETLYN_PORT = '...' first." }

    if ($env:ZETLYN_VERSION) {
      $version = $env:ZETLYN_VERSION.TrimStart('v')
    } else {
      $latest = Invoke-RestMethod -Uri 'https://api.github.com/repos/zetlynhq/zetlyn/releases/latest' -Headers @{ 'User-Agent' = 'zetlyn-install' }
      $version = ([string]$latest.tag_name).TrimStart('v')
      if (-not $version) { throw 'found no release of Zetlyn on GitHub.' }
    }
    $name = "zetlyn-$version-x86_64-pc-windows-msvc"
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("zetlyn-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
      Say "  Downloading Zetlyn $version (with kernable)..."
      try { Invoke-WebRequest -UseBasicParsing -Uri "$Download/v$version/$name.zip" -OutFile "$tmp\$name.zip" } catch { throw "cannot download $name.zip (is there a Windows build of $version?)." }
      try { Invoke-WebRequest -UseBasicParsing -Uri "$Download/v$version/SHA256SUMS" -OutFile "$tmp\SHA256SUMS" } catch { throw 'cannot download the checksums of the release.' }
      $want = (Get-Content "$tmp\SHA256SUMS" | Where-Object { $_ -match "\s\*?$([regex]::Escape("$name.zip"))$" } | ForEach-Object { ($_ -split '\s+')[0] }) | Select-Object -First 1
      $got = (Get-FileHash -Algorithm SHA256 "$tmp\$name.zip").Hash.ToLower()
      if (-not $want -or $want.ToLower() -ne $got) { throw "the download does not match the release's checksum: nothing was changed." }
      Say "  Checked: the download matches the release's checksum"
      Expand-Archive -Path "$tmp\$name.zip" -DestinationPath $tmp -Force
      $src = Join-Path $tmp $name
      foreach ($f in 'zetlyn.exe', 'zetlynw.exe', 'kernable.exe') { if (-not (Test-Path (Join-Path $src $f))) { throw 'the release is incomplete.' } }
      $v = & (Join-Path $src 'zetlyn.exe') --version 2>&1
      if ($LASTEXITCODE -ne 0) { throw "this Windows cannot run Zetlyn's program: $v" }

      Stop-Zetlyn
      $new = "$AppDir.new"
      Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $new
      New-Item -ItemType Directory -Path $new | Out-Null
      # The programs, Microsoft's C++ runtime beside them, the licence and the notices.
      Get-ChildItem -File $src | Copy-Item -Destination $new
      Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $AppDir
      New-Item -ItemType Directory -Force -Path (Split-Path $AppDir) | Out-Null
      Move-Item $new $AppDir
    } finally {
      Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tmp
    }
    New-Item -ItemType Directory -Force -Path $Folder, $Logs | Out-Null
    $w = Join-Path $AppDir 'zetlynw.exe'
    Say "  Program: $AppDir"

    # The Start menu's Zetlyn: starts it if it is not running and opens the page.
    $sh = (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut)
    $sh.TargetPath = $w
    $sh.Arguments = Launch-Args
    $sh.WorkingDirectory = $AppDir
    $sh.Description = 'Zetlyn, your personal agent'
    $sh.Save()
    Say '  Start menu: Zetlyn'
    # Start at login: kept as it was, with this program's path.
    $on = $null -ne (Get-ItemProperty -Path $Run -Name Zetlyn -ErrorAction SilentlyContinue)
    if ($on) { Set-ItemProperty -Path $Run -Name Zetlyn -Value "`"$w`" $(Launch-Args) --quiet" }
    Say "  Start at login: $(if ($on) { 'on' } else { 'off (switch it on in Settings -> About)' })"
    Say "  Working folder: $Folder"

    Start-Process -FilePath $w -ArgumentList "$(Launch-Args) --quiet"
    $i = 0
    while (-not (Up)) {
      $i++
      if ($i -ge 240) { throw "Zetlyn did not start. What it wrote: $Logs\zetlyn.log" }
      Start-Sleep -Milliseconds 500
    }
    Say ''
    Say "Zetlyn $version is running: http://127.0.0.1:$Port"
    if ($env:ZETLYN_OPEN -ne '0') {
      Start-Process "http://127.0.0.1:$Port/"
      Say 'The setup continues in your browser.'
    } else {
      Say 'Open it in your browser to set it up.'
    }
  } catch {
    Write-Host ''
    Write-Host "Zetlyn was not installed: $($_.Exception.Message)" -ForegroundColor Red
  }
} @args
