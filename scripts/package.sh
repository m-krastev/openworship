#!/usr/bin/env bash
# Build OpenWorship and bundle the official mpv build next to it (macOS and Linux).
#
#   scripts/package.sh            -> dist/openworship-<os>-<arch>/
#
# macOS: mpv.app from the mpv project's GitHub release, checked against its SHA-256.
# Linux: mpv has no official Linux binary; the package needs the system mpv (apt install mpv).
# Versions and checksums: scripts/deps.env (shared with package-windows.sh and package.ps1).
# The Windows package is built with scripts/package-windows.sh (on this Mac) or package.ps1.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/deps.env

os=$(uname -s)
# Package for OPENWORSHIP_TARGET if given (e.g. x86_64-apple-darwin when cross-compiling on an
# Apple-silicon Mac), otherwise rustc's host (not uname -m, which lies under Rosetta).
target="${OPENWORSHIP_TARGET:-}"
host="${target:-$(rustc -vV | sed -n 's/^host: //p')}"
case "$host" in
  x86_64-*)  arch=x86_64 ;;
  aarch64-*) arch=$([ "$os" = Darwin ] && echo arm64 || echo aarch64) ;;
  *)         arch=${host%%-*} ;;
esac
asset=""
sha=""
case "$os-$arch" in
  Darwin-arm64)  asset=$MPV_MAC_ARM64_ASSET; sha=$MPV_MAC_ARM64_SHA256 ;;
  Darwin-x86_64) asset=$MPV_MAC_X64_ASSET;   sha=$MPV_MAC_X64_SHA256 ;;
esac

(cd web && npm ci && npm run build)
if [ -n "$target" ]; then
  cargo build --release --target "$target"
  bin="target/$target/release/openworship"
else
  cargo build --release
  bin="target/release/openworship"
fi

out="dist/openworship-$(echo "$os" | tr '[:upper:]' '[:lower:]')-$arch"
rm -rf "$out"
mkdir -p "$out"
cp "$bin" "$out/"

if [ -n "$asset" ]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  curl -fL -o "$tmp/$asset" "https://github.com/mpv-player/mpv/releases/download/$MPV_VERSION/$asset"
  echo "$sha  $tmp/$asset" | shasum -a 256 -c -
  unzip -q "$tmp/$asset" -d "$tmp/mpv"
  tar -xzf "$tmp/mpv/mpv.tar.gz" -C "$out"
  if [ -z "$target" ] || [ "$target" = "$(rustc -vV | sed -n 's/^host: //p')" ]; then
    "$out/mpv.app/Contents/MacOS/mpv" --version | head -1
  fi
else
  echo "No bundled mpv for $os-$arch: install mpv with the system package manager."
fi

# PDFium (PDF pages for the Presentations tab), from pdfium-binaries, checked against its
# SHA-256 (PDFIUM_* in scripts/deps.env).
pdf_asset=""
pdf_sha=""
case "$os-$arch" in
  Darwin-arm64)  pdf_asset=$PDFIUM_MAC_ARM64_ASSET; pdf_sha=$PDFIUM_MAC_ARM64_SHA256 ;;
  Darwin-x86_64) pdf_asset=$PDFIUM_MAC_X64_ASSET;   pdf_sha=$PDFIUM_MAC_X64_SHA256 ;;
  Linux-x86_64)  pdf_asset=$PDFIUM_LINUX_X64_ASSET; pdf_sha=$PDFIUM_LINUX_X64_SHA256 ;;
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
  echo "No PDFium build for $os-$arch: PDF presentations need PDFium next to the program (see README)."
fi

cat > "$out/MPV-LICENSE.txt" <<EOF
This package includes mpv $MPV_VERSION (https://mpv.io), an independent program that
OpenWorship starts to play video and audio. mpv is free software under the GNU GPL v2 or
later (parts LGPL). Source code: https://github.com/mpv-player/mpv/releases/tag/$MPV_VERSION
EOF

echo "Packaged: $out"
