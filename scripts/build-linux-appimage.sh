#!/usr/bin/env bash
# Build a portable Linux x86_64 AppImage.
#
#   scripts/build-linux-appimage.sh [--skip-package]
#
# Output:
#   dist/OpenWorship-linux-x86_64.AppImage
set -euo pipefail
cd "$(dirname "$0")/.."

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
  "$appdir/usr/lib" \
  "$appdir/usr/share/applications" \
  "$appdir/usr/share/icons/hicolor/scalable/apps" \
  "$appdir/usr/share/doc/openworship"

cp "$src/openworship" "$appdir/usr/bin/openworship"
chmod +x "$appdir/usr/bin/openworship"

if [[ -f "$src/libpdfium.so" ]]; then
  cp "$src/libpdfium.so" "$appdir/usr/lib/libpdfium.so"
fi
for lic in MPV-LICENSE.txt PDFIUM-LICENSE.txt; do
  [[ -f "$src/$lic" ]] && cp "$src/$lic" "$appdir/usr/share/doc/openworship/$lic"
done

cat > "$appdir/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "${0}")")"
export LD_LIBRARY_PATH="$HERE/usr/lib:${LD_LIBRARY_PATH:-}"
if [[ -f "$HERE/usr/lib/libpdfium.so" ]]; then
  export OPENWORSHIP_PDFIUM="$HERE/usr/lib/libpdfium.so"
fi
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

tool=""
if command -v appimagetool >/dev/null 2>&1; then
  tool="$(command -v appimagetool)"
else
  mkdir -p vendor-cache
  tool="vendor-cache/appimagetool-x86_64.AppImage"
  if [[ ! -x "$tool" ]]; then
    curl -fL -o "$tool" \
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
    chmod +x "$tool"
  fi
fi

out="dist/OpenWorship-linux-x86_64.AppImage"
rm -f "$out"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" "$appdir" "$out"
chmod +x "$out"
echo "Linux AppImage: $out ($version)"
