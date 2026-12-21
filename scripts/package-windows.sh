#!/usr/bin/env bash
# Build the 64-bit Windows package on a Mac (or Linux): OpenWorship cross-compiled with
# mingw-w64, with the official mpv build and PDFium next to it, ready to unzip on the church PC.
#
#   scripts/package-windows.sh
#   -> dist/openworship-windows-x86_64/  (openworship.exe, mpv.exe, vulkan-1.dll, pdfium.dll,
#                                         MPV-LICENSE.txt, PDFIUM-LICENSE.txt, README-WINDOWS.txt)
#   -> dist/openworship-windows-x86_64.zip
#
# Needs Node.js, Rust with the Windows target (rustup target add x86_64-pc-windows-gnu) and
# mingw-w64 (brew install mingw-w64: its gcc links the program, its objdump checks which DLLs
# the program needs), plus curl, unzip, zip and tar.
#
# mpv and PDFium are downloaded once into vendor-cache/ (not in git) and checked against the
# SHA-256 in scripts/deps.env on every run, cached or not. On Windows itself, scripts/package.ps1
# builds the same package with the MSVC toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/deps.env

target=x86_64-pc-windows-gnu
name=openworship-windows-x86_64
out=dist/$name
cache=vendor-cache

die() {
  echo "error: $*" >&2
  exit 1
}
need() {
  command -v "$1" >/dev/null 2>&1 || die "$1 not found. $2"
}
need npm 'Install Node.js.'
need cargo 'Install Rust from https://rustup.rs.'
need x86_64-w64-mingw32-gcc 'Install mingw-w64 (brew install mingw-w64).'
need curl ''
need unzip ''
need zip ''
need tar ''
if command -v rustup >/dev/null 2>&1 && ! rustup target list --installed | grep -qx "$target"; then
  die "Rust has no $target target yet: rustup target add $target"
fi
if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
  need shasum ''
  sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi
objdump=""
for o in x86_64-w64-mingw32-objdump llvm-objdump objdump; do
  if command -v "$o" >/dev/null 2>&1; then
    objdump=$o
    break
  fi
done
[ -n "$objdump" ] || die 'objdump not found (it comes with mingw-w64): it checks the DLLs openworship.exe needs.'

# fetch URL FILE SHA256: download URL into vendor-cache/FILE unless it is there, and check its
# SHA-256 every time. A file with the wrong checksum is renamed to FILE.bad (so the next run
# downloads it again) and the build stops.
fetch() {
  local url=$1 file=$cache/$2 want=$3 got
  mkdir -p "$cache"
  if [ ! -f "$file" ]; then
    echo "Downloading $url"
    curl -fL --retry 3 -o "$file.part" "$url"
    mv "$file.part" "$file"
  fi
  got=$(sha256 "$file")
  if [ "$got" != "$want" ]; then
    mv "$file" "$file.bad"
    die "$file has SHA-256 $got, expected $want (moved to $file.bad; run again to download it again)"
  fi
  echo "Checked $file (SHA-256 $want)"
}

# check_dlls FILE: every DLL that FILE loads must be in the package or be part of Windows 10.
# A MinGW runtime DLL (libgcc_s_seh-1.dll, libwinpthread-1.dll, libstdc++-6.dll) means the
# program was linked against the shared runtime, which the church PC doesn't have.
check_dlls() {
  local file=$1 dll lower bad=0 dlls
  dlls=$("$objdump" -p "$file" | sed -n 's/^[[:space:]]*DLL Name:[[:space:]]*//p' | tr -d '\r' | sort -fu)
  [ -n "$dlls" ] || die "$objdump found no DLL imports in $file: is it a Windows program?"
  for dll in $dlls; do
    if [ -n "$(find "$out" -maxdepth 1 -iname "$dll" -print -quit)" ]; then
      continue
    fi
    lower=$(printf '%s' "$dll" | tr '[:upper:]' '[:lower:]')
    case "$lower" in
      libgcc*.dll | libwinpthread*.dll | libstdc++*.dll | lib*.dll)
        echo "error: $(basename "$file") needs $dll, a MinGW runtime DLL that is not in the package" >&2
        bad=1
        ;;
      api-ms-win-*.dll | kernel32.dll | kernelbase.dll | ntdll.dll | msvcrt.dll | ucrtbase.dll | user32.dll | \
        advapi32.dll | ws2_32.dll | bcrypt.dll | bcryptprimitives.dll | combase.dll | ole32.dll | oleaut32.dll | \
        shell32.dll | shlwapi.dll | iphlpapi.dll | userenv.dll | crypt32.dll | secur32.dll | ncrypt.dll | \
        gdi32.dll | comdlg32.dll | comctl32.dll | dwmapi.dll | uxtheme.dll | winmm.dll | version.dll | \
        powrprof.dll | setupapi.dll | dnsapi.dll | netapi32.dll | dbghelp.dll | imm32.dll | avrt.dll | \
        rpcrt4.dll | wtsapi32.dll | winhttp.dll | mfplat.dll | mf.dll | mfreadwrite.dll | d3d11.dll | d3d9.dll | \
        dxgi.dll | dxva2.dll | dcomp.dll | d2d1.dll | dwrite.dll | opengl32.dll | propsys.dll | ksuser.dll | \
        d3dcompiler_47.dll | hid.dll | cfgmgr32.dll | wintrust.dll | mpr.dll | normaliz.dll | wldap32.dll | \
        msimg32.dll | psapi.dll | synchronization.dll) ;;
      *)
        echo "note: $(basename "$file") loads $dll, which is not in the package: it must come with Windows"
        ;;
    esac
  done
  [ "$bad" = 0 ] || die "$(basename "$file") needs DLLs the package doesn't have (see above)"
  echo "$(basename "$file") needs only: $(echo $dlls)"
}

# 1. The console (embedded into the program).
log=$(mktemp)
trap 'rm -f "$log"' EXIT
(
  cd web
  [ -d node_modules ] || npm ci
  npm run build
) 2>&1 | tee "$log"
grep -q '✓ built' "$log" || die "the web build did not finish (no '✓ built' in its output)"

# 2. The program.
cargo build --release --target "$target"
exe=target/$target/release/openworship.exe
[ -f "$exe" ] || die "$exe was not built"
"$objdump" -f "$exe" | grep -qi 'x86-64' || die "$exe is not a 64-bit Windows program"

# 3. mpv and PDFium, from the cache (downloaded the first time).
fetch "https://github.com/mpv-player/mpv/releases/download/$MPV_VERSION/$MPV_WIN_X64_ASSET" \
  "$MPV_WIN_X64_ASSET" "$MPV_WIN_X64_SHA256"
fetch "https://github.com/bblanchon/pdfium-binaries/releases/download/$PDFIUM_RELEASE/$PDFIUM_WIN_X64_ASSET" \
  "$PDFIUM_WIN_X64_ASSET" "$PDFIUM_WIN_X64_SHA256"

# 4. The package folder.
rm -rf "$out" "dist/$name.zip"
mkdir -p "$out"
cp "$exe" "$out/openworship.exe"

work=$(mktemp -d)
trap 'rm -f "$log"; rm -rf "$work"' EXIT
unzip -q "$cache/$MPV_WIN_X64_ASSET" -d "$work/mpv"
[ -f "$work/mpv/mpv.exe" ] || die "$MPV_WIN_X64_ASSET has no mpv.exe at its top level"
[ -f "$work/mpv/vulkan-1.dll" ] || die "$MPV_WIN_X64_ASSET has no vulkan-1.dll at its top level"
cp "$work/mpv/mpv.exe" "$out/"
# vulkan-1.dll, and any other DLL a later mpv release puts next to mpv.exe.
find "$work/mpv" -maxdepth 1 -iname '*.dll' -exec cp {} "$out/" \;

mkdir -p "$work/pdfium"
tar -xzf "$cache/$PDFIUM_WIN_X64_ASSET" -C "$work/pdfium"
[ -f "$work/pdfium/bin/pdfium.dll" ] || die "$PDFIUM_WIN_X64_ASSET has no bin/pdfium.dll"
cp "$work/pdfium/bin/pdfium.dll" "$out/"
{
  cat "$work/pdfium/LICENSE"
  # pdfium-binaries also lists the licences of the libraries built into pdfium.dll.
  if [ -d "$work/pdfium/licenses" ]; then
    for f in "$work/pdfium/licenses"/*; do
      [ -f "$f" ] || continue
      printf '\n\n==== %s ====\n\n' "$(basename "$f")"
      cat "$f"
    done
  fi
} >"$out/PDFIUM-LICENSE.txt"

# Text files for Notepad: UTF-8 with a byte order mark, Windows line endings.
crlf() {
  printf '\357\273\277'
  awk '{ printf "%s\r\n", $0 }'
}

crlf >"$out/MPV-LICENSE.txt" <<EOF
This package includes mpv $MPV_VERSION (https://mpv.io), an independent program that
OpenWorship starts to play video and audio. mpv is free software under the GNU GPL v2 or
later (parts LGPL). Source code: https://github.com/mpv-player/mpv/releases/tag/$MPV_VERSION
EOF

crlf >"$out/README-WINDOWS.txt" <<'EOF'
OpenWorship for Windows (64-bit Windows 10)
===========================================

Starting
1. Unzip the whole folder to a place where it can stay, for example C:\OpenWorship.
   Keep all the files together: don't run openworship.exe from inside the zip.
2. Close OpenLP (OpenWorship works on OpenLP's own data in %APPDATA%\openlp\data), then
   double-click openworship.exe. The console opens in the browser (Chrome or Edge).
   - If Windows says "Windows protected your PC", choose More info, then Run anyway.
   - If Windows Firewall asks, allow private networks, so phones can use the remote.
3. View > Show display on screen opens the projector window. After that it opens there by
   itself whenever that screen is connected.
To stop OpenWorship: File > Quit OpenWorship.

What is in the folder
  openworship.exe        OpenWorship
  mpv.exe, vulkan-1.dll  mpv, which plays videos and song audio
  pdfium.dll             PDFium, which draws the pages of PDF presentations
  MPV-LICENSE.txt, PDFIUM-LICENSE.txt   their licences
If videos, song audio or PDF presentations say something is missing, unzip the whole package
again into the same folder as openworship.exe.

Updating: quit OpenWorship and replace these files with the new ones. Songs, Bibles, themes and
settings stay in the OpenLP data folder and are not touched.
Problems: the log is %LOCALAPPDATA%\OpenWorship\openworship.log


OpenWorship за Windows (64-битов Windows 10)
============================================

Стартиране
1. Разархивирайте цялата папка на място, където ще остане, например C:\OpenWorship.
   Дръжте всички файлове заедно: не пускайте openworship.exe от вътрешността на zip файла.
2. Затворете OpenLP (OpenWorship работи със самите данни на OpenLP в %APPDATA%\openlp\data),
   после щракнете два пъти върху openworship.exe. Пултът се отваря в браузъра (Chrome или Edge).
   - Ако Windows каже „Windows protected your PC“, изберете More info, после Run anyway.
   - Ако защитната стена на Windows попита, разрешете частните мрежи, за да работи
     дистанционното от телефон.
3. Изглед > Покажи прожекцията на екран отваря прозореца за прожекция. След това той се
   отваря там сам, когато този екран е свързан.
Спиране на OpenWorship: Файл > Изход от OpenWorship.

Какво има в папката
  openworship.exe        OpenWorship
  mpv.exe, vulkan-1.dll  mpv, който пуска видеата и аудиото към песните
  pdfium.dll             PDFium, който изчертава страниците на PDF презентациите
  MPV-LICENSE.txt, PDFIUM-LICENSE.txt   техните лицензи
Ако видеата, аудиото към песните или PDF презентациите съобщават, че нещо липсва,
разархивирайте целия пакет отново в същата папка като openworship.exe.

Обновяване: затворете OpenWorship и заменете тези файлове с новите. Песните, Библиите, темите
и настройките са в папката с данни на OpenLP и не се променят.
При проблем: дневникът е %LOCALAPPDATA%\OpenWorship\openworship.log
EOF

# 5. Nothing the package doesn't have: the MinGW runtime must be linked in, not a DLL.
check_dlls "$out/openworship.exe"
check_dlls "$out/mpv.exe"
check_dlls "$out/pdfium.dll"

# 6. The zip, with the folder inside it.
(cd dist && zip -qrX "$name.zip" "$name")

echo
ls -l "$out"
echo "Packaged: $out and dist/$name.zip"
