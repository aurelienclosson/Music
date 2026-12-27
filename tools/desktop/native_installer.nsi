; ==============================================================================
; Seaow Music — Pure-Rust Single-Process Windows NSIS Installer
;
; Installs strictly the single-process Rust/GPU executable (`seaow-music.exe`
; with built-in Symphonia + Opus + WASAPI audio) and app icon (`icons\icon.ico`)
; into `$LOCALAPPDATA\Programs\Seaow Music` with zero external DLLs.
;
; Enforced invariants:
;   - Per-user install (`RequestExecutionLevel user`, zero UAC elevation needed)
;   - French and English MUI2 localization
;   - Zero browser runtime, zero JS/Python CLI helpers
;   - Clean process termination of running `seaow-music.exe` before upgrade/remove
;   - Start Menu + Desktop shortcuts, Add/Remove Programs uninstall registration,
;     and optional launch of `seaow-music.exe` on completion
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

!define APP_EXE "seaow-music.exe"
!define APP_REG_KEY "Software\Seaow\Music"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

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
  ${IfNot} ${Silent}
    !insertmacro MUI_LANGDLL_DISPLAY
  ${EndIf}
FunctionEnd

Function un.onInit
  SetShellVarContext current
  !insertmacro MUI_UNGETLANGUAGE
FunctionEnd

!macro CLOSE_ALL_APP_PROCESSES
  ; Every executable name ever shipped, including the self-update copy kept in the user profile.
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /IM ${APP_EXE}'
  Pop $0
  Pop $1
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /IM SeaowMusic.exe'
  Pop $0
  Pop $1
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /T /IM seaowmusic.exe'
  Pop $0
  Pop $1
  Sleep 600
!macroend

Section "Install" SecInstall
  DetailPrint "$(CLOSING_APP)"
  !insertmacro CLOSE_ALL_APP_PROCESSES
  ; The freshly installed version supersedes any older self-update copy.
  RMDir /r "$LOCALAPPDATA\Seaow\Music\bin"
  Delete "$LOCALAPPDATA\Seaow\Music\instance.lock"
  Delete "$LOCALAPPDATA\Seaow\Music\wakeup.signal"

  SetOutPath "$INSTDIR"
  ; Clean up any legacy external audio DLL left by older installs.
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\libmpv-source.txt"
  File "${STAGE_DIR}/${APP_EXE}"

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
SectionEnd

Section "Uninstall"
  DetailPrint "$(CLOSING_APP)"
  !insertmacro CLOSE_ALL_APP_PROCESSES
  RMDir /r "$LOCALAPPDATA\Seaow\Music\bin"

  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\libmpv-source.txt"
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
