#!/usr/bin/env bash
# Build a macOS .app bundle and compressed .dmg (Apple Silicon or Intel).
#
#   scripts/build-macos-dmg.sh [--skip-package]
#   OPENWORSHIP_TARGET=x86_64-apple-darwin scripts/build-macos-dmg.sh
#
# Output:
#   dist/OpenWorship-macos-arm64.dmg  (aarch64-apple-darwin)
#   dist/OpenWorship-macos-x64.dmg    (x86_64-apple-darwin)
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: build-macos-dmg.sh must run on macOS" >&2
  exit 1
fi

target="${OPENWORSHIP_TARGET:-}"
host="${target:-$(rustc -vV | sed -n 's/^host: //p')}"
case "$host" in
  aarch64-*) pkg_arch="arm64"; dmg_arch="arm64" ;;
  x86_64-*)  pkg_arch="x86_64"; dmg_arch="x64" ;;
  *)         echo "error: unsupported macOS target: $host" >&2; exit 1 ;;
esac

if [[ "${1:-}" != "--skip-package" ]]; then
  scripts/package.sh
fi

src="dist/openworship-darwin-$pkg_arch"
[[ -f "$src/openworship" ]] || { echo "error: $src/openworship missing" >&2; exit 1; }

version="${OPENWORSHIP_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
short_version="${version%%-*}"

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

app="$stage/OpenWorship.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

cp "$src/openworship" "$app/Contents/MacOS/openworship"
chmod +x "$app/Contents/MacOS/openworship"

cp installer/openworship.icns "$app/Contents/Resources/openworship.icns"
if [[ -d "$src/mpv.app" ]]; then
  cp -R "$src/mpv.app" "$app/Contents/Resources/mpv.app"
fi
if [[ -f "$src/MPV-LICENSE.txt" ]]; then
  cp "$src/MPV-LICENSE.txt" "$app/Contents/Resources/"
fi

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>OpenWorship</string>
  <key>CFBundleExecutable</key>
  <string>openworship</string>
  <key>CFBundleIconFile</key>
  <string>openworship</string>
  <key>CFBundleIdentifier</key>
  <string>org.hopeforthebalkans.openworship</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>OpenWorship</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${short_version}</string>
  <key>CFBundleVersion</key>
  <string>${version}</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <!-- In the menu bar, not in the Dock (src/tray_mac.rs). -->
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

# Ad-hoc sign so Apple Silicon runs the bundle without SIGKILL.
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"

ln -s /Applications "$stage/Applications"

dmg="dist/OpenWorship-macos-$dmg_arch.dmg"
rm -f "$dmg"
hdiutil create -volname "OpenWorship" -srcfolder "$stage" -ov -format UDZO "$dmg"
echo "macOS DMG: $dmg ($version)"
