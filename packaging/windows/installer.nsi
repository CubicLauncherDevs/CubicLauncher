Unicode true
!include "MUI2.nsh"

!ifndef PRODUCT_VERSION
!define PRODUCT_VERSION "39.0.0-beta.3"
!endif

!define PRODUCT_NAME "CubicLauncher"
!define PRODUCT_PUBLISHER "CubicLauncherDevs"
!define PRODUCT_EXE "cubiclauncher.exe"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\CubicLauncher"
!define ROOT "${__FILEDIR__}\..\.."

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "${ROOT}\dist\windows\CubicLauncher-Setup.exe"
InstallDir "$LOCALAPPDATA\CubicLauncher"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
RequestExecutionLevel user

SetCompressor /SOLID lzma

!define MUI_ICON "${ROOT}\assets\app-icons\icon.ico"
!define MUI_UNICON "${ROOT}\assets\app-icons\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "${ROOT}\assets\windows\installer-sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "${ROOT}\assets\windows\installer-sidebar.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "${ROOT}\assets\windows\installer-header.bmp"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${PRODUCT_EXE}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "English"

Section "CubicLauncher" SEC_MAIN
  SetShellVarContext current

  ; Reemplaza una instalación anterior de Tauri sin tocar %USERPROFILE%\.cubic.
  IfFileExists "$LOCALAPPDATA\cubiclauncher\uninstall.exe" old_tauri done_tauri
  old_tauri:
    ExecWait '"$LOCALAPPDATA\cubiclauncher\uninstall.exe" /S'
  done_tauri:

  nsExec::ExecToLog 'taskkill /F /IM ${PRODUCT_EXE}'

  SetOutPath "$INSTDIR"
  File "${ROOT}\target\release\cubiclauncher.exe"

  SetOutPath "$INSTDIR\resources\assets\icons"
  File /r "${ROOT}\assets\icons\*.*"
  SetOutPath "$INSTDIR\resources\assets\images"
  File /r "${ROOT}\assets\images\*.*"
  SetOutPath "$INSTDIR\resources\assets\themes"
  File /r "${ROOT}\assets\themes\*.*"
  SetOutPath "$INSTDIR\resources\assets\fonts"
  File /r "${ROOT}\assets\fonts\*.*"
  SetOutPath "$INSTDIR\resources\assets\i18n"
  File /r "${ROOT}\assets\i18n\*.*"

  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}"
  CreateShortcut "$DESKTOP\${PRODUCT_NAME}.lnk" "$INSTDIR\${PRODUCT_EXE}"
  CreateShortcut "$SMPROGRAMS\${PRODUCT_NAME}\Desinstalar.lnk" "$INSTDIR\uninstall.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${PRODUCT_EXE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1

  ; La página de fin ejecuta el exe con el $OUTDIR actual (el último SetOutPath
  ; fue resources\assets\i18n); volver a $INSTDIR evita que un fallback al cwd
  ; escriba datos dentro de los assets.
  SetOutPath "$INSTDIR"
SectionEnd

Section "Uninstall"
  SetShellVarContext current

  ; Rescate: versiones con el home mal resuelto dejaron los datos en
  ; $INSTDIR\.cubic. Sin datos en la home se mueve todo; con settings pero
  ; sin instancias, se rescata solo la carpeta de instancias.
  IfFileExists "$PROFILE\.cubic\settings\settings.cub" rescue_instances
  IfFileExists "$INSTDIR\.cubic\settings\settings.cub" 0 done_rescue
  Rename "$INSTDIR\.cubic" "$PROFILE\.cubic"
  Goto done_rescue
  rescue_instances:
  IfFileExists "$PROFILE\.cubic\instances\*.*" done_rescue
  IfFileExists "$INSTDIR\.cubic\instances\*.*" 0 done_rescue
  Rename "$INSTDIR\.cubic\instances" "$PROFILE\.cubic\instances"
  done_rescue:

  Delete "$DESKTOP\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\${PRODUCT_NAME}.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Desinstalar.lnk"
  RMDir "$SMPROGRAMS\${PRODUCT_NAME}"

  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
SectionEnd