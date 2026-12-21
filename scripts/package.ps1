# Build OpenWorship on Windows and bundle the official mpv build next to it.
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#   -> dist\openworship-windows-<arch>\openworship.exe + mpv.exe
#
# Needs Rust (rustup, MSVC toolchain), Node.js and tar.exe, which means Windows 10 (1803) or
# later on the build machine: current Rust and Node.js don't run on older Windows anyway.
# The package is 64-bit (x86_64 or ARM64): mpv publishes no 32-bit Windows build.
# Keep the versions and checksums in step with src/mpv.rs and src/pdf.rs.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

# GitHub only accepts TLS 1.2+, which Windows PowerShell 5.1 doesn't offer by default.
# (3072 = Tls12, written as a number so older .NET versions without the name accept it.)
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072

# $ErrorActionPreference doesn't cover programs like npm, cargo and tar: check their exit code.
function Invoke-Checked {
  param([Parameter(Mandatory)][string]$Program, [string[]]$Arguments)
  & $Program @Arguments
  if ($LASTEXITCODE -ne 0) { throw "$Program $($Arguments -join ' ') failed (exit code $LASTEXITCODE)" }
}

if (-not (Get-Command tar -ErrorAction SilentlyContinue)) {
  throw 'tar.exe not found: it comes with Windows 10 (1803) and later. It unpacks the PDFium download.'
}

# Package for what cargo builds here (its host target), not for the shell's own bitness: a
# 32-bit PowerShell on 64-bit Windows still builds a 64-bit OpenWorship, and vice versa.
$hostLine = (& rustc -vV | Select-String '^host: ').Line
if ($LASTEXITCODE -ne 0 -or -not $hostLine) { throw 'rustc not found: install Rust from https://rustup.rs' }
$target = $hostLine.Substring(6).Trim()
$arch = switch -Wildcard ($target) {
  'x86_64-*'  { 'x86_64' }
  'aarch64-*' { 'aarch64' }
  default     { throw "Rust builds for $target here: only 64-bit packages are made (mpv has no 32-bit Windows build). Install the x86_64-pc-windows-msvc toolchain: rustup default stable-x86_64-pc-windows-msvc" }
}

$MpvVersion = 'v0.42.0'
$downloads = @{
  'x86_64'  = @('mpv-v0.42.0-x86_64-pc-windows-msvc.zip',  '8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef')
  'aarch64' = @('mpv-v0.42.0-aarch64-pc-windows-msvc.zip', '8e7d12a532dea783d891ee97eeee2c3c052be71e5644abad6dffb615396c035d')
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
  Copy-Item (Join-Path $tmp 'mpv\vulkan-1.dll') $out
} finally {
  Remove-Item -Recurse -Force $tmp
}

# PDFium (PDF pages for the Presentations tab), from pdfium-binaries, checked against its
# SHA-256. Keep the release and checksums in step with src/pdf.rs.
$PdfiumRelease = 'chromium/8218'
$pdfDownloads = @{
  'x86_64'  = @('pdfium-win-x64.tgz',   'b2618ee0062c49b784d42457f8ec9a7fa600f2068f3a3da29abed81966eae6ec')
  'aarch64' = @('pdfium-win-arm64.tgz', '72514821b33ee659bbd7715ccfdd8764130045255a3220bf3081b2181d9a16de')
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
  Copy-Item (Join-Path $ptmp 'LICENSE') (Join-Path $out 'PDFIUM-LICENSE.txt')
} finally {
  Remove-Item -Recurse -Force $ptmp
}

@"
This package includes mpv $MpvVersion (https://mpv.io), an independent program that
OpenWorship starts to play video and audio. mpv is free software under the GNU GPL v2 or
later (parts LGPL). Source code: https://github.com/mpv-player/mpv/releases/tag/$MpvVersion
"@ | Set-Content -Encoding UTF8 (Join-Path $out 'MPV-LICENSE.txt')

Write-Host "Packaged: $out"
