; OpenWorship installer (NSIS 3). Builds on macOS, Linux or Windows:
;
;   scripts/build-installer.sh        (packages the program first, then runs makensis)
;
; or by hand:  makensis -DVERSION=0.1.0 -DSOURCE_DIR=../dist/openworship-windows-x86_64 \
;                       -DOUT_FILE=../dist/OpenWorship-Setup.exe installer/openworship.nsi
;
; For the user who runs it, without an administrator password: the program goes to
; %LOCALAPPDATA%\Programs\OpenWorship, with a Start menu entry, an optional desktop shortcut and
; an optional "Start with Windows" (the same Run value as Settings > Start with Windows,
; src/autostart.rs). Running a newer installer over it updates it in place: the running
; OpenWorship is closed first (openworship.exe --quit). Settings, devices and the OpenLP data
; live elsewhere (%LOCALAPPDATA%\OpenWorship and OpenLP's Data folder) and are never touched.

Unicode true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef SOURCE_DIR
  !define SOURCE_DIR "..\dist\openworship-windows-x86_64"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\dist\OpenWorship-Setup.exe"
!endif
; VIProductVersion wants four numbers: 0.1.0 -> 0.1.0.0 (a "-dev" suffix is dropped).
!searchparse /noerrors "${VERSION}" "" VER_A "." VER_B "." VER_C
!ifndef VER_A
  !define VER_A 0
!endif
!ifndef VER_B
  !define VER_B 0
!endif
!ifndef VER_C
  !define VER_C 0
!endif
!searchparse /noerrors "${VER_C}" "" VER_C_NUM "-"
!ifndef VER_C_NUM
  !define VER_C_NUM ${VER_C}
!endif

!define APP "OpenWorship"
!define EXE "openworship.exe"
!define URL "https://openworship.hopeforthebalkans.org"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\OpenWorship"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APP}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\OpenWorship"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VER_A}.${VER_B}.${VER_C_NUM}.0"
VIAddVersionKey /LANG=0 "ProductName" "${APP}"
VIAddVersionKey /LANG=0 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "FileDescription" "${APP} Setup"
VIAddVersionKey /LANG=0 "LegalCopyright" "${APP}"

!include "MUI2.nsh"
!include "x64.nsh"

!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "$(RunNow)"

!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Bulgarian first: the installer speaks the language of Windows, else Bulgarian.
!insertmacro MUI_LANGUAGE "Bulgarian"
!insertmacro MUI_LANGUAGE "English"

LangString SecProgram ${LANG_BULGARIAN} "OpenWorship (програмата и запис в менюто Старт)"
LangString SecProgram ${LANG_ENGLISH}   "OpenWorship (the program and a Start menu entry)"
LangString SecDesktop ${LANG_BULGARIAN} "Икона на работния плот"
LangString SecDesktop ${LANG_ENGLISH}   "Desktop shortcut"
LangString SecAutostart ${LANG_BULGARIAN} "Стартирай с Windows (във фонов режим)"
LangString SecAutostart ${LANG_ENGLISH}   "Start with Windows (in the background)"
LangString RunNow ${LANG_BULGARIAN} "Стартирай OpenWorship"
LangString RunNow ${LANG_ENGLISH}   "Start OpenWorship"
LangString Needs64 ${LANG_BULGARIAN} "OpenWorship работи на 64-битов Windows 10 или по-нов."
LangString Needs64 ${LANG_ENGLISH}   "OpenWorship needs 64-bit Windows 10 or later."

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "$(Needs64)"
    Abort
  ${EndIf}
FunctionEnd

; Close a running OpenWorship (an update, or the uninstaller) so its files can be replaced.
!macro StopRunning
  IfFileExists "$INSTDIR\${EXE}" 0 +2
    ExecWait '"$INSTDIR\${EXE}" --quit'
!macroend

; In earlier versions a second program could show the slides. --quit closes it too, but one left
; over from a crash may still run: then it can't be deleted, and it would stay on the projector.
!macro RemoveOldProjector
  ${If} ${FileExists} "$INSTDIR\openworship-projector.exe"
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM openworship-projector.exe'
    Pop $0
    Delete "$INSTDIR\openworship-projector.exe"
    ${If} ${FileExists} "$INSTDIR\openworship-projector.exe"
      ; Windows lets go of its file a moment after it has ended.
      Sleep 1000
      Delete "$INSTDIR\openworship-projector.exe"
    ${EndIf}
    ; Still there: no reason to stop, nothing starts it any more.
    ClearErrors
  ${EndIf}
!macroend

Section "$(SecProgram)" SecProgram
  SectionIn RO
  !insertmacro StopRunning
  SetOutPath "$INSTDIR"
  ; Remove PDFium left over from 0.1.x installs (PDFs now use built-in Windows.Data.Pdf).
  Delete "$INSTDIR\pdfium.dll"
  Delete "$INSTDIR\PDFIUM-LICENSE.txt"
  !insertmacro RemoveOldProjector
  File /r "${SOURCE_DIR}\*"
  WriteUninstaller "$INSTDIR\Uninstall OpenWorship.exe"
  CreateShortCut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}"

  ; Windows Settings > Apps
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall OpenWorship.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall OpenWorship.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "$(SecDesktop)" SecDesktop
  CreateShortCut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}"
SectionEnd

; Off by default. Left off, an earlier choice (or Settings > Start with Windows) stays as it is.
Section /o "$(SecAutostart)" SecAutostart
  WriteRegStr HKCU "${RUN_KEY}" "${APP}" '"$INSTDIR\${EXE}" --no-open'
SectionEnd

Section "Uninstall"
  !insertmacro StopRunning
  ; Only the files the installer put there, then the folder if it is empty: never a whole
  ; folder the user may have chosen.
  Delete "$INSTDIR\${EXE}"
  !insertmacro RemoveOldProjector
  Delete "$INSTDIR\mpv.exe"
  Delete "$INSTDIR\*.dll"
  Delete "$INSTDIR\MPV-LICENSE.txt"
  Delete "$INSTDIR\PDFIUM-LICENSE.txt" ; left over from 0.1.x installs
  Delete "$INSTDIR\README-WINDOWS.txt"
  Delete "$INSTDIR\Uninstall OpenWorship.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "${APP}"
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
