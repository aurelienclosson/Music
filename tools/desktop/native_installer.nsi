; ==============================================================================
; Seaow Music — Spotify-Style Zero-Click Windows NSIS Installer (`mizu` engine)
;
; Double-clicking installs immediately with zero prompts, zero checkboxes, and
; zero wizard pages — cleans any previous channel/legacy binaries, installs the
; 2-file pure-Rust payload (`SeaowMusic.exe` + `icons\icon.ico`), launches
; `SeaowMusic.exe` automatically, and closes itself immediately.
;
; Enforced invariants:
;   - Per-user install (`RequestExecutionLevel user`, zero UAC elevation needed)
;   - Zero-click Spotify-style progress install (`AutoCloseWindow true`, no
;     Welcome / Directory / Finish / Language-picker dialogs)
;   - Silent `SEAOW_UPDATE_RESTART` / `/S` auto-upgrade + clean channel switch
;   - Clean process termination & deletion of legacy `seaow-music.exe`,
;     `seaowmusic.exe`, `seaowmizu.exe`, `*.dll`, and Flutter `data/`
;   - Preserves user account & settings in `$LOCALAPPDATA\Seaow\Music`
; ==============================================================================

Unicode true
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
SetCompressor /SOLID lzma
RequestExecutionLevel user
AutoCloseWindow true
ShowInstDetails nevershow
ShowUninstDetails nevershow

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!ifndef PRODUCT_NAME
  !define PRODUCT_NAME "Seaow Music"
!endif
!ifndef PUBLISHER
  !define PUBLISHER "Seaow"
!endif
!ifndef PRODUCT_VERSION
  !define PRODUCT_VERSION "2.5.0-nightly.2"
!endif
!ifndef VI_VERSION
  !define VI_VERSION "2.5.0.0"
!endif
!ifndef HOMEPAGE
  !define HOMEPAGE "https://music.seaow.com"
!endif
!ifndef COPYRIGHT
  !define COPYRIGHT "Copyright (c) 2026 Seaow"
!endif

!ifndef STAGE_DIR
  !error "STAGE_DIR must be defined via -DSTAGE_DIR=<path>"
!endif
!ifndef ICON_FILE
  !error "ICON_FILE must be defined via -DICON_FILE=<path>"
!endif
!ifndef OUT_FILE
  !error "OUT_FILE must be defined via -DOUT_FILE=<path>"
!endif

!define APP_EXE "SeaowMusic.exe"
!define APP_REG_KEY "Software\Seaow\Music"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

Var UpdateRestartFlag
Var NoLaunchFlag

Name "${PRODUCT_NAME}"
BrandingText "${COPYRIGHT}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\${PRODUCT_NAME}"
InstallDirRegKey HKCU "${APP_REG_KEY}" "InstallDir"

VIProductVersion "${VI_VERSION}"
VIAddVersionKey "ProductName" "${PRODUCT_NAME}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileDescription" "${PRODUCT_NAME} Installer"
VIAddVersionKey "LegalCopyright" "${COPYRIGHT}"
VIAddVersionKey "FileVersion" "${PRODUCT_VERSION}"
VIAddVersionKey "ProductVersion" "${PRODUCT_VERSION}"

!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_HEADER_TRANSPARENT_TEXT

; Zero-click Spotify-style flow: straight to install progress, auto-launch, auto-close.
!insertmacro MUI_PAGE_INSTFILES

!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

LangString CLOSING_APP ${LANG_ENGLISH} "Installing ${PRODUCT_NAME}..."
LangString CLOSING_APP ${LANG_FRENCH} "Installation de ${PRODUCT_NAME}..."
LangString UNINSTALL_SHORTCUT ${LANG_ENGLISH} "Uninstall ${PRODUCT_NAME}"
LangString UNINSTALL_SHORTCUT ${LANG_FRENCH} "Désinstaller ${PRODUCT_NAME}"

Function .onInit
  SetShellVarContext current
  ; Auto-detect OS UI language silently (French when primary lang ID == 0x0C, English otherwise).
  System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
  IntOp $0 $0 & 0x3FF
  ${If} $0 == 0x0C
    StrCpy $LANGUAGE ${LANG_FRENCH}
  ${Else}
    StrCpy $LANGUAGE ${LANG_ENGLISH}
  ${EndIf}

  ReadEnvStr $UpdateRestartFlag "SEAOW_UPDATE_RESTART"
  ReadEnvStr $NoLaunchFlag "SEAOW_NO_LAUNCH"
  ${If} $UpdateRestartFlag != ""
    SetSilent silent
  ${EndIf}
FunctionEnd

Function un.onInit
  SetShellVarContext current
  System::Call 'kernel32::GetUserDefaultUILanguage() i .r0'
  IntOp $0 $0 & 0x3FF
  ${If} $0 == 0x0C
    StrCpy $LANGUAGE ${LANG_FRENCH}
  ${Else}
    StrCpy $LANGUAGE ${LANG_ENGLISH}
  ${EndIf}
FunctionEnd

!macro CLOSE_ALL_APP_PROCESSES
  ; Exclude the installer's own PID so silent OTA self-updates never kill themselves.
  System::Call 'kernel32::GetCurrentProcessId() i .r2'
  ; Stop canonical and every legacy executable name safely before swapping files.
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /FI "PID ne $2" /IM ${APP_EXE}'
  Pop $0
  Pop $1
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /FI "PID ne $2" /IM seaow-music.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /FI "PID ne $2" /IM seaowmusic.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /FI "PID ne $2" /IM seaowmizu.exe'
  Pop $0
  Pop $1
  Sleep 500
!macroend

Section "Install" SecInstall
  DetailPrint "$(CLOSING_APP)"
  !insertmacro CLOSE_ALL_APP_PROCESSES
  ; Clear legacy staged binaries and stale lock/signal files (never touches user profile/settings).
  RMDir /r "$LOCALAPPDATA\Seaow\Music\bin"
  Delete "$LOCALAPPDATA\Seaow\Music\instance.lock"
  Delete "$LOCALAPPDATA\Seaow\Music\wakeup.signal"

  SetOutPath "$INSTDIR"
  ; Clean every previous executable, legacy Flutter DLL/data residue, and obsolete external audio DLL.
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\seaow-music.exe"
  Delete "$INSTDIR\seaowmusic.exe"
  Delete "$INSTDIR\seaowmizu.exe"
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\libmpv-source.txt"
  Delete "$INSTDIR\*.dll"
  RMDir /r "$INSTDIR\data"
  RMDir /r "$INSTDIR\icons"

  File "${STAGE_DIR}/${APP_EXE}"

  CreateDirectory "$INSTDIR\icons"
  SetOutPath "$INSTDIR\icons"
  File "${STAGE_DIR}/icons/icon.ico"
  SetOutPath "$INSTDIR"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Refresh Start Menu & Desktop shortcuts cleanly.
  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall ${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Désinstaller ${PRODUCT_NAME}.lnk"
  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" \
    "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icons\icon.ico" 0
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\$(UNINSTALL_SHORTCUT).lnk" \
    "$INSTDIR\uninstall.exe" "" "$INSTDIR\icons\icon.ico" 0
  CreateShortcut "$DESKTOP\${PRODUCT_NAME}.lnk" \
    "$INSTDIR\${APP_EXE}" "" "$INSTDIR\icons\icon.ico" 0

  WriteRegStr HKCU "${APP_REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icons\icon.ico"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${HOMEPAGE}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLUpdateInfo" "${HOMEPAGE}"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" $0

  ; Spotify-style instant launch after install or silent OTA update.
  ${If} $NoLaunchFlag == ""
    Exec '"$INSTDIR\${APP_EXE}"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  DetailPrint "$(CLOSING_APP)"
  !insertmacro CLOSE_ALL_APP_PROCESSES
  RMDir /r "$LOCALAPPDATA\Seaow\Music\bin"
  Delete "$LOCALAPPDATA\Seaow\Music\instance.lock"
  Delete "$LOCALAPPDATA\Seaow\Music\wakeup.signal"

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\seaow-music.exe"
  Delete "$INSTDIR\seaowmusic.exe"
  Delete "$INSTDIR\seaowmizu.exe"
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\libmpv-source.txt"
  Delete "$INSTDIR\*.dll"
  RMDir /r "$INSTDIR\data"
  RMDir /r "$INSTDIR\icons"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\$(UNINSTALL_SHORTCUT).lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall ${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Désinstaller ${PRODUCT_NAME}.lnk"
  RMDir "$SMPROGRAMS\${PRODUCT_NAME}"

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "${APP_REG_KEY}"
SectionEnd
