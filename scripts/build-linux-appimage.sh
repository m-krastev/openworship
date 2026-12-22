#!/usr/bin/env bash
# Build a portable Linux x86_64 AppImage.
#
#   scripts/build-linux-appimage.sh [--skip-package]
#
# Output:
#   dist/OpenWorship-linux-x86_64.AppImage
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/deps.env

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: build-linux-appimage.sh must run on Linux" >&2
  exit 1
fi

if [[ "${1:-}" != "--skip-package" ]]; then
  scripts/package.sh
fi

src="dist/openworship-linux-x86_64"
[[ -f "$src/openworship" ]] || { echo "error: $src/openworship missing" >&2; exit 1; }

version="${OPENWORSHIP_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"

appdir="dist/OpenWorship.AppDir"
rm -rf "$appdir"
mkdir -p \
  "$appdir/usr/bin" \
  "$appdir/usr/share/applications" \
  "$appdir/usr/share/icons/hicolor/scalable/apps"

cp "$src/openworship" "$appdir/usr/bin/openworship"
chmod +x "$appdir/usr/bin/openworship"

cat > "$appdir/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "${0}")")"
exec "$HERE/usr/bin/openworship" "$@"
EOF
chmod +x "$appdir/AppRun"

cat > "$appdir/openworship.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=OpenWorship
Comment=Fast, lightweight worship projection for churches
Exec=openworship
Icon=openworship
Terminal=false
Categories=AudioVideo;Presentation;
EOF
cp "$appdir/openworship.desktop" "$appdir/usr/share/applications/openworship.desktop"

cat > "$appdir/openworship.svg" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect width="64" height="64" rx="14" fill="#16161a"/>
  <rect x="2" y="2" width="60" height="60" rx="12" fill="none" stroke="#2a2a32" stroke-width="2"/>
  <path d="M32 14v36M20 26h24" stroke="#4f8cff" stroke-width="5" stroke-linecap="round"/>
  <circle cx="48" cy="16" r="4" fill="#ef4444"/>
</svg>
EOF
cp "$appdir/openworship.svg" "$appdir/usr/share/icons/hicolor/scalable/apps/openworship.svg"

# appimagetool and the start-up part it puts into the AppImage: pinned, checked on every run.
mkdir -p vendor-cache
fetch() { # url file sha256
  if [[ ! -f "vendor-cache/$2" ]]; then
    curl -fL -o "vendor-cache/$2.tmp" "$1"
    mv "vendor-cache/$2.tmp" "vendor-cache/$2"
  fi
  echo "$3  vendor-cache/$2" | sha256sum -c -
}
gh=https://github.com/AppImage
fetch "$gh/appimagetool/releases/download/$APPIMAGETOOL_RELEASE/appimagetool-x86_64.AppImage" \
  "appimagetool-$APPIMAGETOOL_RELEASE" "$APPIMAGETOOL_X64_SHA256"
fetch "$gh/type2-runtime/releases/download/$APPIMAGE_RUNTIME_RELEASE/runtime-x86_64" \
  "appimage-runtime-$APPIMAGE_RUNTIME_RELEASE" "$APPIMAGE_RUNTIME_X64_SHA256"
tool="vendor-cache/appimagetool-$APPIMAGETOOL_RELEASE"
chmod +x "$tool"

out="dist/OpenWorship-linux-x86_64.AppImage"
rm -f "$out"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" \
  --runtime-file "vendor-cache/appimage-runtime-$APPIMAGE_RUNTIME_RELEASE" "$appdir" "$out"
chmod +x "$out"
echo "Linux AppImage: $out ($version)"
