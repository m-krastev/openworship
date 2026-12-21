#!/usr/bin/env bash
# Build OpenWorship and bundle the official mpv build next to it (macOS and Linux).
#
#   scripts/package.sh            -> dist/openworship-<os>-<arch>/
#
# macOS: mpv.app from the mpv project's GitHub release, checked against its SHA-256.
# Linux: mpv has no official Linux binary; the package needs the system mpv (apt install mpv).
# Keep MPV_VERSION and the checksums in step with src/mpv.rs.
set -euo pipefail
cd "$(dirname "$0")/.."

MPV_VERSION=v0.42.0
os=$(uname -s)
# Package for what cargo builds (rustc's host), not the shell's: a Terminal running under
# Rosetta says x86_64 on an Apple-silicon Mac whose Rust builds arm64.
host=$(rustc -vV | sed -n 's/^host: //p')
case "$host" in
  x86_64-*)  arch=x86_64 ;;
  aarch64-*) arch=$([ "$os" = Darwin ] && echo arm64 || echo aarch64) ;;
  *)         arch=${host%%-*} ;;
esac
asset=""
sha=""
case "$os-$arch" in
  Darwin-arm64)  asset=mpv-v0.42.0-macos-15-arm.zip;   sha=be1b8d2445e6880860869c080b8710dee189721f1fa4689840db6a2c10d7be69 ;;
  Darwin-x86_64) asset=mpv-v0.42.0-macos-15-intel.zip; sha=2d2f34350ff844b6014c35f21ca142937275e19c0c673150a8564fcd2f3bfa14 ;;
esac

(cd web && npm ci && npm run build)
cargo build --release

out="dist/openworship-$(echo "$os" | tr '[:upper:]' '[:lower:]')-$arch"
rm -rf "$out"
mkdir -p "$out"
cp target/release/openworship "$out/"

if [ -n "$asset" ]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  curl -fL -o "$tmp/$asset" "https://github.com/mpv-player/mpv/releases/download/$MPV_VERSION/$asset"
  echo "$sha  $tmp/$asset" | shasum -a 256 -c -
  unzip -q "$tmp/$asset" -d "$tmp/mpv"
  tar -xzf "$tmp/mpv/mpv.tar.gz" -C "$out"
  "$out/mpv.app/Contents/MacOS/mpv" --version | head -1
else
  echo "No bundled mpv for $os-$arch: install mpv with the system package manager."
fi

# PDFium (PDF pages for the Presentations tab), from pdfium-binaries, checked against its
# SHA-256. Keep PDFIUM_RELEASE and the checksums in step with src/pdf.rs.
PDFIUM_RELEASE=chromium/8218
pdf_asset=""
pdf_sha=""
case "$os-$arch" in
  Darwin-arm64)  pdf_asset=pdfium-mac-arm64.tgz;   pdf_sha=2252fbdd084c6691da6b53629c2c512fcbe04cd20baae1eae3c4fb573e59f18f ;;
  Darwin-x86_64) pdf_asset=pdfium-mac-x64.tgz;     pdf_sha=29112f4f2ea351b8285ca62dacbcbd825f184f914cbe8486b1de4a4c85013082 ;;
  Linux-x86_64)  pdf_asset=pdfium-linux-x64.tgz;   pdf_sha=56a043d7a70a28d990a6dad6a72c84f7587d41c5ed763c830da58e06e3fcbc3b ;;
esac
if [ -n "$pdf_asset" ]; then
  ptmp=$(mktemp -d)
  curl -fL -o "$ptmp/$pdf_asset" "https://github.com/bblanchon/pdfium-binaries/releases/download/$PDFIUM_RELEASE/$pdf_asset"
  echo "$pdf_sha  $ptmp/$pdf_asset" | shasum -a 256 -c -
  tar -xzf "$ptmp/$pdf_asset" -C "$ptmp"
  cp "$ptmp"/lib/libpdfium.* "$out/"
  cp "$ptmp/LICENSE" "$out/PDFIUM-LICENSE.txt"
  rm -rf "$ptmp"
else
  echo "No PDFium download for $os-$arch: PDF presentations need PDFium (see README)."
fi

cat > "$out/MPV-LICENSE.txt" <<EOF
This package includes mpv $MPV_VERSION (https://mpv.io), an independent program that
OpenWorship starts to play video and audio. mpv is free software under the GNU GPL v2 or
later (parts LGPL). Source code: https://github.com/mpv-player/mpv/releases/tag/$MPV_VERSION
EOF

echo "Packaged: $out"
