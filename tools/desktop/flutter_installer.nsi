; ==============================================================================
; Seaow Music — Unified Flutter Material Design 3 Windows NSIS Installer
;
; Packages the complete Flutter Windows x64 release bundle (`seaow-music.exe`,
; `flutter_windows.dll`, `seaowcore.dll`, `libmpv-2.dll`, `libmpv-source.txt`,
; any additional runtime DLLs, recursive `data/`, and `icons\icon.ico`) into
; `$LOCALAPPDATA\Programs\Seaow Music`.
;
; Enforced invariants:
;   - Per-user install (`RequestExecutionLevel user`, zero UAC elevation needed)
;   - French and English MUI2 localization
;   - Zero browser runtime, zero external JS/Python CLI helpers
;   - Safe termination of running historical `.exe` names excluding self PID
;   - Seamless OTA update mode: when `SEAOW_UPDATE_RESTART` is set, switches to
;     silent mode BEFORE `MUI_LANGDLL_DISPLAY`, clears stale shadow `bin/`,
;     installs the full updated bundle, and automatically relaunches
;     `"$INSTDIR\seaow-music.exe"` on completion
; ==============================================================================

Unicode true
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
SetCompressor /SOLID lzma
RequestExecutionLevel user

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
  !define PRODUCT_VERSION "2.4.10"
!endif
!ifndef VI_VERSION
  !define VI_VERSION "2.4.10.0"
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

!ifndef APP_EXE
  !define APP_EXE "seaow-music.exe"
!endif
!ifndef APP_REG_KEY
  !define APP_REG_KEY "Software\Seaow\Music"
!endif
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

Var IsOtaUpdate

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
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

!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${APP_REG_KEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "InstallerLanguage"

!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "$(LAUNCH_APP)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_RESERVEFILE_LANGDLL

LangString LAUNCH_APP ${LANG_ENGLISH} "Launch ${PRODUCT_NAME}"
LangString LAUNCH_APP ${LANG_FRENCH} "Lancer ${PRODUCT_NAME}"
LangString CLOSING_APP ${LANG_ENGLISH} "Stopping running ${PRODUCT_NAME} instance..."
LangString CLOSING_APP ${LANG_FRENCH} "Fermeture de l'instance ${PRODUCT_NAME} en cours..."
LangString UNINSTALL_SHORTCUT ${LANG_ENGLISH} "Uninstall ${PRODUCT_NAME}"
LangString UNINSTALL_SHORTCUT ${LANG_FRENCH} "Désinstaller ${PRODUCT_NAME}"

Function .onInit
  SetShellVarContext current
  StrCpy $IsOtaUpdate ""
  ReadEnvStr $R0 "SEAOW_UPDATE_RESTART"
  ${If} $R0 != ""
    StrCpy $IsOtaUpdate "1"
    SetSilent silent
  ${EndIf}
  ${IfNot} ${Silent}
    !insertmacro MUI_LANGDLL_DISPLAY
  ${EndIf}
FunctionEnd

Function un.onInit
  SetShellVarContext current
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

!macro CLOSE_ALL_APP_PROCESSES
  ; Exclude the installer's own PID so OTA self-updates staged under legacy names
  ; (such as `%LOCALAPPDATA%\Seaow\Music\bin\SeaowMusic.exe`) never kill themselves.
  System::Call 'kernel32::GetCurrentProcessId() i .r2'
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /FI "PID ne $2" /IM ${APP_EXE}'
  Pop $0
  Pop $1
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /FI "PID ne $2" /IM SeaowMusic.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /FI "PID ne $2" /IM seaowmusic.exe'
  Pop $0
  Pop $1
  Sleep 600
!macroend

Section "Install" SecInstall
  DetailPrint "$(CLOSING_APP)"
  !insertmacro CLOSE_ALL_APP_PROCESSES

  ; Clear any older shadow-updater state and lock/wakeup IPC tokens before installing.
  Delete "$LOCALAPPDATA\Seaow\Music\bin\*.sig"
  Delete "$LOCALAPPDATA\Seaow\Music\bin\*.version"
  RMDir /r "$LOCALAPPDATA\Seaow\Music\bin"
  Delete "$LOCALAPPDATA\Seaow\Music\instance.lock"
  Delete "$LOCALAPPDATA\Seaow\Music\wakeup.signal"

  ; Replace previous Flutter data directory cleanly so stale assets never linger.
  RMDir /r "$INSTDIR\data"

  SetOutPath "$INSTDIR"
  File "${STAGE_DIR}/${APP_EXE}"
  File "${STAGE_DIR}/flutter_windows.dll"
  File "${STAGE_DIR}/seaowcore.dll"
  File "${STAGE_DIR}/libmpv-2.dll"
  File "${STAGE_DIR}/libmpv-source.txt"
  File /nonfatal "${STAGE_DIR}/*.dll"

  CreateDirectory "$INSTDIR\data"
  SetOutPath "$INSTDIR\data"
  File /r "${STAGE_DIR}/data/*"

  CreateDirectory "$INSTDIR\icons"
  SetOutPath "$INSTDIR\icons"
  File "${STAGE_DIR}/icons/icon.ico"
  SetOutPath "$INSTDIR"

  WriteUninstaller "$INSTDIR\uninstall.exe"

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

  ReadEnvStr $R0 "SEAOW_UPDATE_RESTART"
  ${If} $IsOtaUpdate != ""
  ${OrIf} $R0 != ""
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
  Delete "$INSTDIR\*.dll"
  Delete "$INSTDIR\libmpv-source.txt"
  RMDir /r "$INSTDIR\data"
  Delete "$INSTDIR\icons\icon.ico"
  RMDir "$INSTDIR\icons"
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
