Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!define APP "Vaultpack"
!define EXE "vaultpack.exe"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"
; build.ps1 passes /DVERSION=<version from Cargo.toml>.
!ifndef VERSION
  !define VERSION "0.0.0"
!endif
Name "${APP}"
OutFile "..\dist\Vaultpack-Setup.exe"
InstallDir "$PROGRAMFILES64\${APP}"
; Reinstalls and updates go to the folder chosen the first time.
InstallDirRegKey HKLM "${UNINST}" "InstallLocation"
RequestExecutionLevel admin

; Set when the app starts this installer to update itself: Vaultpack-Setup.exe /S /UPDATE /D=<folder>
Var Updating

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  IfErrors +2 0
    StrCpy $Updating 1
FunctionEnd

; The app quits right after starting the update; wait (up to 20 s) until its exe can be replaced.
Function WaitForApp
  StrCpy $R2 0
  loop:
    ClearErrors
    FileOpen $R3 "$INSTDIR\${EXE}" a
    IfErrors 0 free
    IntOp $R2 $R2 + 1
    IntCmp $R2 100 free
    Sleep 200
    Goto loop
  free:
    FileClose $R3
FunctionEnd
SetCompressor /SOLID lzma

!define MUI_ICON "..\crates\vaultpack-app\assets\vaultpack.ico"
!define MUI_UNICON "..\crates\vaultpack-app\assets\vaultpack.ico"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  StrCmp $Updating 1 0 +2
    Call WaitForApp
  SetOutPath "$INSTDIR"
  File "..\target\release\${EXE}"
  File "..\crates\vaultpack-app\assets\vpk.ico"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCR ".vpk" "" "Vaultpack.Archive"
  WriteRegStr HKCR "Vaultpack.Archive" "" "Vaultpack Archive"
  WriteRegStr HKCR "Vaultpack.Archive\DefaultIcon" "" "$INSTDIR\vpk.ico"
  WriteRegStr HKCR "Vaultpack.Archive\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}" "DisplayName" "${APP}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKLM "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST}" "InstallLocation" "$INSTDIR"
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  ; After an in-app update, open the new version. Going through Explorer starts it as the
  ; signed-in user rather than with this installer's administrator rights.
  StrCmp $Updating 1 0 +2
    Exec '"$WINDIR\explorer.exe" "$INSTDIR\${EXE}"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\vpk.ico"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCR ".vpk"
  DeleteRegKey HKCR "Vaultpack.Archive"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"
SectionEnd
