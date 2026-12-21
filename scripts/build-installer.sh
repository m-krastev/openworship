#!/usr/bin/env bash
# Build the Windows installer on a Mac or Linux: the program package first
# (scripts/package-windows.sh, mingw-w64), then NSIS (installer/openworship.nsi).
#
#   scripts/build-installer.sh [--skip-package]
#   -> dist/OpenWorship-Setup.exe        (installs per user, no administrator password)
#   -> dist/openworship-windows-x86_64.zip (the same program, to unzip and run)
#
# Needs what package-windows.sh needs, plus NSIS: brew install makensis (macOS) or
# apt-get install nsis (Debian/Ubuntu). The version is Cargo.toml's (or OPENWORSHIP_VERSION).
set -euo pipefail
cd "$(dirname "$0")/.."

command -v makensis >/dev/null 2>&1 || { echo "error: makensis not found (brew install makensis / apt-get install nsis)" >&2; exit 1; }

if [[ "${1:-}" != "--skip-package" ]]; then
  scripts/package-windows.sh
fi
src=dist/openworship-windows-x86_64
[[ -f $src/openworship.exe ]] || { echo "error: $src/openworship.exe missing (run without --skip-package)" >&2; exit 1; }

version=${OPENWORSHIP_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
makensis -V2 -INPUTCHARSET UTF8 \
  -DVERSION="$version" \
  -DSOURCE_DIR="../$src" \
  -DOUT_FILE="../dist/OpenWorship-Setup.exe" \
  installer/openworship.nsi
echo "Installer: dist/OpenWorship-Setup.exe ($version)"
