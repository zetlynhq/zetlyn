; The Windows installer (MILESTONE M1 1.4, decided 2026-12-28: signing later): Zetlyn-<version>-setup.exe,
; built by Inno Setup in .github/workflows/windows.yml from the same files as the zip install.ps1 uses.
; It installs as install.ps1 does, so either way leads to the same Zetlyn:
; - for this user only, no administrator rights: %LOCALAPPDATA%\Programs\Zetlyn;
; - Zetlyn in the Start menu (zetlynw.exe: starts Zetlyn without a window, opens the page);
; - the working folder %USERPROFILE%\zetlyn, made by Zetlyn at its first start; start at login stays
;   off until you switch it on in Settings -> About;
; - uninstalling stops Zetlyn and removes the program, its Start menu entry and start at login;
;   your data stays in %USERPROFILE%\zetlyn.
;
;   iscc /DVersion=0.2.0 /DSource=<folder with zetlyn.exe ...> /DOutput=<folder> scripts\zetlyn.iss

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Source
  #define Source "..\dist\windows"
#endif
#ifndef Output
  #define Output "..\dist"
#endif

[Setup]
AppId={{6E0B5C2A-9C1F-4C55-9B57-5A3E2D7F1A40}
AppName=Zetlyn
AppVersion={#Version}
AppPublisher=Zetlyn
AppPublisherURL=https://zetlyn.com
DefaultDirName={localappdata}\Programs\Zetlyn
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir={#Output}
OutputBaseFilename=Zetlyn-{#Version}-setup
UninstallDisplayName=Zetlyn
UninstallDisplayIcon={app}\zetlyn.exe
LicenseFile={#Source}\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Zetlyn"; Filename: "{app}\zetlynw.exe"; WorkingDir: "{app}"; Comment: "Zetlyn, your personal agent"

[Registry]
; Start at login is Zetlyn's own switch (Settings -> About); uninstalling removes it.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Zetlyn"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\zetlynw.exe"; Description: "Start Zetlyn and open it"; Flags: postinstall nowait skipifsilent

[Code]
// Stops this Zetlyn (the one in {app}) before an update or uninstalling: Windows replaces or removes no
// program that runs. Asked to stop first (its kernel ends cleanly); what still runs after 15 s is ended.
procedure StopZetlyn();
var
  Code: Integer;
  P, Ours, Helper: String;
begin
  // The install folder as a PowerShell string: a quote in it (a user name like O'Brien) doubled,
  // compared as a plain prefix (no wildcards, so [ ] in a path are fine). Review 2027-01-01.
  P := ExpandConstant('{app}') + '\';
  StringChangeEx(P, '''', '''''', True);
  Ours := '(Get-Process zetlyn,kernable -ErrorAction SilentlyContinue | Where-Object { $p = $_.Path; $p -and $p.StartsWith(''' + P + ''', [StringComparison]::OrdinalIgnoreCase) })';
  // zetlynw (the helper that starts Zetlyn, or starts it again after a restart) stops first, so it
  // cannot start Zetlyn again while its files are replaced or removed.
  Helper := '(Get-Process zetlynw -ErrorAction SilentlyContinue | Where-Object { $p = $_.Path; $p -and $p.StartsWith(''' + P + ''', [StringComparison]::OrdinalIgnoreCase) })';
  if not Exec('powershell.exe', '-NoProfile -ExecutionPolicy Bypass -Command "' + Helper + ' | Stop-Process -Force; try { Invoke-RestMethod -Method Post -Uri http://127.0.0.1:7240/api/stop -Headers @{''X-Zetlyn''=''1''} -ContentType application/json -Body ''{}'' -TimeoutSec 5 | Out-Null } catch {}; $i = 0; while ($i -lt 30 -and ' + Ours + ') { Start-Sleep -Milliseconds 500; $i++ }; ' + Ours + ' | Stop-Process -Force; $i = 0; while ($i -lt 20 -and (' + Ours + ' -or ' + Helper + ')) { Start-Sleep -Milliseconds 500; $i++ }"', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Log('Could not run PowerShell to stop Zetlyn')
  else
    Log('Stopping Zetlyn: PowerShell ended with ' + IntToStr(Code));
end;

// An update while Zetlyn runs: it stops first.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopZetlyn();
  Result := '';
end;

// Uninstalling: it stops before its files are removed.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    StopZetlyn();
end;
