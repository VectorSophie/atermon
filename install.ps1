# SPDX-License-Identifier: AGPL-3.0-only
# Install atermon on Windows from GitHub releases into %LOCALAPPDATA%\atermon\bin, verifying the SHA-256 checksum.
#   irm https://github.com/VectorSophie/atermon/releases/download/TAG/install.ps1 | iex
# env: ATERMON_VERSION (tag; default: the release this script came from, or `latest` from a checkout),
#      ATERMON_BIN_DIR, ATERMON_BASE_URL (mirror)
# `irm | iex` runs this in the caller's session: everything stays in a script block, so neither the error
# preference nor any variable is left behind in the user's shell.
& {
  $ErrorActionPreference = 'Stop'
  $repo = 'VectorSophie/atermon'
  $version = if ($env:ATERMON_VERSION) { $env:ATERMON_VERSION } else { 'latest' }
  $binDir = if ($env:ATERMON_BIN_DIR) { $env:ATERMON_BIN_DIR } else { Join-Path $env:LOCALAPPDATA 'atermon\bin' }
  if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw "atermon: no prebuilt binary for $($env:PROCESSOR_ARCHITECTURE); see README for building from source" }
  $t = 'x86_64-pc-windows-msvc'
  $base = if ($env:ATERMON_BASE_URL) { $env:ATERMON_BASE_URL }
          elseif ($version -eq 'latest') { "https://github.com/$repo/releases/latest/download" }
          else { "https://github.com/$repo/releases/download/$version" }
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ("atermon-" + [Guid]::NewGuid())
  New-Item -ItemType Directory $tmp | Out-Null
  try {
    foreach ($f in "atermon-$t.zip", 'SHA256SUMS') { Invoke-WebRequest -UseBasicParsing "$base/$f" -OutFile (Join-Path $tmp $f) }
    $want = (Get-Content (Join-Path $tmp 'SHA256SUMS') | Where-Object { $_ -match " atermon-$t\.zip$" }) -split '\s+' | Select-Object -First 1
    $got = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp "atermon-$t.zip")).Hash.ToLower()
    if (-not $want -or $got -ne $want.ToLower()) { throw "atermon: checksum mismatch for atermon-$t.zip" }
    Expand-Archive (Join-Path $tmp "atermon-$t.zip") (Join-Path $tmp 'x')
    New-Item -ItemType Directory -Force $binDir | Out-Null
    Copy-Item (Join-Path $tmp 'x\atermon.exe') (Join-Path $binDir 'atermon.exe') -Force
    Write-Host "installed $(& (Join-Path $binDir 'atermon.exe') --version) to $binDir\atermon.exe"
    if (($env:Path -split ';') -notcontains $binDir) { Write-Host "note: $binDir is not on your PATH (add it in Settings > Environment Variables)" }
  } finally { Remove-Item -Recurse -Force $tmp }
}
