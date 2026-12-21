# Build OpenWorship on Windows and bundle the official mpv build next to it.
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#   -> dist\openworship-windows-<arch>\  (openworship.exe, mpv.exe and its DLLs, pdfium.dll,
#                                         MPV-LICENSE.txt, PDFIUM-LICENSE.txt, README-WINDOWS.txt)
#
# The same files as scripts/package-windows.sh: keep the two in step.
#
# Needs Windows 10 (1803 or later, for its built-in tar.exe and Windows PowerShell 5.1),
# Rust (rustup, MSVC toolchain) and Node.js. OpenWorship targets 64-bit Windows 10 only, so
# the package is x86_64 (or ARM64). On a Mac, scripts/package-windows.sh builds the same
# package with mingw-w64.
# Versions and checksums come from scripts/deps.env, shared with package.sh and
# package-windows.sh (only its KEY=value lines are read).
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$deps = @{}
foreach ($line in Get-Content (Join-Path $PSScriptRoot 'deps.env')) {
  if ($line -match '^\s*([A-Z0-9_]+)=(\S+)\s*$') { $deps[$Matches[1]] = $Matches[2] }
}
foreach ($key in 'MPV_VERSION', 'MPV_WIN_X64_ASSET', 'MPV_WIN_X64_SHA256', 'PDFIUM_RELEASE', 'PDFIUM_WIN_X64_ASSET', 'PDFIUM_WIN_X64_SHA256') {
  if (-not $deps[$key]) { throw "scripts\deps.env has no $key" }
}

# GitHub only accepts TLS 1.2+, which Windows PowerShell 5.1 doesn't always offer by default.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

# $ErrorActionPreference doesn't cover programs like npm, cargo and tar: check their exit code.
function Invoke-Checked {
  param([Parameter(Mandatory)][string]$Program, [string[]]$Arguments)
  & $Program @Arguments
  if ($LASTEXITCODE -ne 0) { throw "$Program $($Arguments -join ' ') failed (exit code $LASTEXITCODE)" }
}

if (-not (Get-Command tar -ErrorAction SilentlyContinue)) {
  throw 'tar.exe not found: it comes with Windows 10 (1803) and later. It unpacks the PDFium download.'
}

# Package for what cargo builds here (its host target), not for the shell's own bitness
# (PROCESSOR_ARCHITECTURE says x86 in the 32-bit PowerShell of 64-bit Windows).
$hostLine = (& rustc -vV | Select-String '^host: ').Line
if ($LASTEXITCODE -ne 0 -or -not $hostLine) { throw 'rustc not found: install Rust from https://rustup.rs' }
$target = $hostLine.Substring(6).Trim()
$arch = switch -Wildcard ($target) {
  'x86_64-*'  { 'x86_64' }
  'aarch64-*' { 'aarch64' }
  default     { throw "Rust builds for $target here; OpenWorship packages are 64-bit. Use: rustup default stable-x86_64-pc-windows-msvc" }
}

$MpvVersion = $deps['MPV_VERSION']
$downloads = @{
  'x86_64'  = @($deps['MPV_WIN_X64_ASSET'],   $deps['MPV_WIN_X64_SHA256'])
  'aarch64' = @($deps['MPV_WIN_ARM64_ASSET'], $deps['MPV_WIN_ARM64_SHA256'])
}
$asset, $sha = $downloads[$arch]

Push-Location web
try {
  Invoke-Checked npm @('ci')
  Invoke-Checked npm @('run', 'build')
} finally {
  Pop-Location
}
Invoke-Checked cargo @('build', '--release')

$out = "dist\openworship-windows-$arch"
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item target\release\openworship.exe $out

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("openworship-mpv-" + [Guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
  $zip = Join-Path $tmp $asset
  Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/mpv-player/mpv/releases/download/$MpvVersion/$asset" -OutFile $zip
  $got = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
  if ($got -ne $sha) { throw "mpv download checksum $got, expected $sha" }
  Expand-Archive -Path $zip -DestinationPath (Join-Path $tmp 'mpv')
  Copy-Item (Join-Path $tmp 'mpv\mpv.exe') $out
  if (-not (Test-Path (Join-Path $tmp 'mpv\vulkan-1.dll'))) { throw "$asset has no vulkan-1.dll at its top level" }
  # vulkan-1.dll, and any other DLL a later mpv release puts next to mpv.exe.
  Get-ChildItem -Path (Join-Path $tmp 'mpv') -Filter '*.dll' -File | Copy-Item -Destination $out
} finally {
  Remove-Item -Recurse -Force $tmp
}

# PDFium (PDF pages for the Presentations tab), from pdfium-binaries, checked against its
# SHA-256 (PDFIUM_* in scripts\deps.env).
$PdfiumRelease = $deps['PDFIUM_RELEASE']
$pdfDownloads = @{
  'x86_64'  = @($deps['PDFIUM_WIN_X64_ASSET'],   $deps['PDFIUM_WIN_X64_SHA256'])
  'aarch64' = @($deps['PDFIUM_WIN_ARM64_ASSET'], $deps['PDFIUM_WIN_ARM64_SHA256'])
}
$pdfAsset, $pdfSha = $pdfDownloads[$arch]
$ptmp = Join-Path ([IO.Path]::GetTempPath()) ("openworship-pdfium-" + [Guid]::NewGuid())
New-Item -ItemType Directory $ptmp | Out-Null
try {
  $tgz = Join-Path $ptmp $pdfAsset
  Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/bblanchon/pdfium-binaries/releases/download/$PdfiumRelease/$pdfAsset" -OutFile $tgz
  $got = (Get-FileHash -Algorithm SHA256 $tgz).Hash.ToLower()
  if ($got -ne $pdfSha) { throw "PDFium download checksum $got, expected $pdfSha" }
  Invoke-Checked tar @('-xzf', $tgz, '-C', $ptmp)
  Copy-Item (Join-Path $ptmp 'bin\pdfium.dll') $out
  # PDFium's licence, then those of the libraries built into pdfium.dll (as package-windows.sh).
  $lic = @(Get-Content -Encoding UTF8 (Join-Path $ptmp 'LICENSE'))
  $more = Join-Path $ptmp 'licenses'
  if (Test-Path $more) {
    foreach ($f in Get-ChildItem -Path $more -File | Sort-Object Name) {
      $lic += @('', '', "==== $($f.Name) ====", '')
      $lic += @(Get-Content -Encoding UTF8 $f.FullName)
    }
  }
  $lic | Set-Content -Encoding UTF8 (Join-Path $out 'PDFIUM-LICENSE.txt')
} finally {
  Remove-Item -Recurse -Force $ptmp
}

@"
This package includes mpv $MpvVersion (https://mpv.io), an independent program that
OpenWorship starts to play video and audio. mpv is free software under the GNU GPL v2 or
later (parts LGPL). Source code: https://github.com/mpv-player/mpv/releases/tag/$MpvVersion
"@ | Set-Content -Encoding UTF8 (Join-Path $out 'MPV-LICENSE.txt')

# The read-me, shared with package-windows.sh (UTF-8 with a byte order mark, Windows line
# endings, for Notepad).
Get-Content -Encoding UTF8 (Join-Path $PSScriptRoot 'README-WINDOWS.txt') | Set-Content -Encoding UTF8 (Join-Path $out 'README-WINDOWS.txt')

Write-Host "Packaged: $out"
