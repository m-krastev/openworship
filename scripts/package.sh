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
arch=$(uname -m)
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

cat > "$out/MPV-LICENSE.txt" <<EOF
This package includes mpv $MPV_VERSION (https://mpv.io), an independent program that
OpenWorship starts to play video and audio. mpv is free software under the GNU GPL v2 or
later (parts LGPL). Source code: https://github.com/mpv-player/mpv/releases/tag/$MPV_VERSION
EOF

echo "Packaged: $out"
