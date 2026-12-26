# Windows: puts the kernable kernel Zetlyn is built for next to Zetlyn's executable (as
# get-kernable.sh does on macOS and Linux): the official release from kernable.com, checked
# against the checksum below.
#
#   .\get-kernable.ps1               into target\release\ (next to target\release\zetlyn.exe)
#   .\get-kernable.ps1 <folder>      into another folder
param([string]$Dest = '')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Version = '0.7.0'
# SHA-256 of the release archive (https://kernable.com/download/0.7.0/SHA256SUMS, 2026-12-26).
$Sum = '5a91974f24b497c279a1749fb4a21bc023e96b3964a9fe316cdfbd7dd6c0c9cf'
$Name = "kernable-$Version-x86_64-pc-windows-msvc"

if (-not $Dest) { $Dest = Join-Path $PSScriptRoot 'target\release' }
$exe = Join-Path $Dest 'kernable.exe'
if ((Test-Path $exe) -and ((& $exe --version 2>$null) -match "^kernable $([regex]::Escape($Version)) ")) { return }

Write-Host "getting kernable $Version (x86_64-pc-windows-msvc)..."
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("kernable-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  Invoke-WebRequest -UseBasicParsing -Uri "https://kernable.com/download/$Version/$Name.zip" -OutFile "$tmp\$Name.zip"
  $got = (Get-FileHash -Algorithm SHA256 "$tmp\$Name.zip").Hash.ToLower()
  if ($got -ne $Sum) { throw "get-kernable: $Name.zip does not match its checksum" }
  Expand-Archive -Path "$tmp\$Name.zip" -DestinationPath $tmp -Force
  $found = Get-ChildItem -Recurse -Path $tmp -Filter kernable.exe | Select-Object -First 1
  if (-not $found) { throw 'get-kernable: kernable.exe is not in the archive' }
  New-Item -ItemType Directory -Force -Path $Dest | Out-Null
  Copy-Item $found.FullName $exe -Force
  Write-Host "kernable $Version is next to Zetlyn: $exe"
} finally {
  Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tmp
}
