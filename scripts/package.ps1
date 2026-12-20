# Build OpenWorship on Windows and bundle the official mpv build next to it.
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1
#   -> dist\openworship-windows-<arch>\openworship.exe + mpv.exe
#
# Needs Rust (rustup, MSVC toolchain) and Node.js. Keep the version and checksums in step
# with src/mpv.rs.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$MpvVersion = 'v0.42.0'
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'aarch64' } else { 'x86_64' }
$downloads = @{
  'x86_64'  = @('mpv-v0.42.0-x86_64-pc-windows-msvc.zip',  '8dd69cbab079086765fa5d873c09513b2834b85d146c1301718a757e8c0595ef')
  'aarch64' = @('mpv-v0.42.0-aarch64-pc-windows-msvc.zip', '8e7d12a532dea783d891ee97eeee2c3c052be71e5644abad6dffb615396c035d')
}
$asset, $sha = $downloads[$arch]

Push-Location web
npm ci
npm run build
Pop-Location
cargo build --release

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
  tar -xzf $tgz -C $ptmp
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
