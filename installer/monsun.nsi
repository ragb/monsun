; Monsun installer: per-user, no administrator rights needed.
;
; Build with installer\package.ps1, or by hand (after `cargo build --release`):
;   makensis /DVERSION=0.1.0 /DVIVERSION=0.1.0.0 /DEXE=path\to\monsun.exe installer\monsun.nsi
; VERSION may carry a suffix (0.2.0-rc1); VIVERSION must be four numbers.
; Optional: /DOUTFILE=path\to\setup.exe

Unicode true
ManifestDPIAware true

!include MUI2.nsh
!include nsDialogs.nsh
!include LogicLib.nsh
!include FileFunc.nsh

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef VIVERSION
  !define VIVERSION "0.0.0.0"
!endif
!ifndef EXE
  !define EXE "..\target\release\monsun.exe"
!endif
!ifndef OUTFILE
  !define OUTFILE "..\target\monsun-${VERSION}-setup.exe"
!endif

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Monsun"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Name "Monsun"
OutFile "${OUTFILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Monsun"
InstallDirRegKey HKCU "Software\Monsun" "InstallDir"
SetCompressor /SOLID lzma
BrandingText "Monsun ${VERSION}"

VIProductVersion "${VIVERSION}"
VIFileVersion "${VIVERSION}"
VIAddVersionKey "ProductName" "Monsun"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "Monsun setup"
VIAddVersionKey "CompanyName" "Rui Batista"
VIAddVersionKey "LegalCopyright" "Rui Batista"

!define MUI_ICON "..\assets\monsun.ico"
!define MUI_UNICON "..\assets\monsun.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\monsun.exe"
!define MUI_FINISHPAGE_RUN_TEXT "&Start Monsun now"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
Page custom OptionsPage OptionsPageLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; The choices on the Options page; they start from what is there now, so
; an upgrade (also a silent one, /S) keeps them.
Var DesktopShortcut
Var StartAtLogin
Var DesktopBox
Var LoginBox

Function .onInit
  StrCpy $DesktopShortcut ${BST_UNCHECKED}
  ${If} ${FileExists} "$DESKTOP\Monsun.lnk"
    StrCpy $DesktopShortcut ${BST_CHECKED}
  ${EndIf}
  StrCpy $StartAtLogin ${BST_UNCHECKED}
  ReadRegStr $0 HKCU "${RUN_KEY}" "Monsun"
  ${If} $0 != ""
    StrCpy $StartAtLogin ${BST_CHECKED}
  ${EndIf}
FunctionEnd

Function OptionsPage
  !insertmacro MUI_HEADER_TEXT "Options" "Choose shortcuts and how Monsun starts."
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateCheckbox} 0 0 100% 12u "Create a &desktop shortcut"
  Pop $DesktopBox
  ${NSD_SetState} $DesktopBox $DesktopShortcut
  ${NSD_CreateCheckbox} 0 18u 100% 12u "Start Monsun when I &log in (in the notification area)"
  Pop $LoginBox
  ${NSD_SetState} $LoginBox $StartAtLogin
  ${NSD_CreateLabel} 0 40u 100% 24u "A Start menu shortcut is always created. You can change \
      start at login later in Monsun, in its preferences."
  Pop $0
  ${NSD_SetFocus} $DesktopBox
  nsDialogs::Show
FunctionEnd

Function OptionsPageLeave
  ${NSD_GetState} $DesktopBox $DesktopShortcut
  ${NSD_GetState} $LoginBox $StartAtLogin
FunctionEnd

; Ask a running Monsun to quit (it lives in the notification area) so its
; files can be replaced; it takes this PC's player off the server first.
!macro CLOSE_MONSUN un
Function ${un}CloseMonsun
  ${IfNot} ${FileExists} "$INSTDIR\monsun.exe"
    Return
  ${EndIf}
  retry:
  ExecWait '"$INSTDIR\monsun.exe" --exit' $0
  ${If} $0 != 0
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION \
      "Monsun is running and could not be closed. Close it with File > Exit, then choose Retry." \
      /SD IDCANCEL IDRETRY retry
    Abort "Monsun is still running."
  ${EndIf}
FunctionEnd
!macroend
!insertmacro CLOSE_MONSUN ""
!insertmacro CLOSE_MONSUN "un."

Section "Monsun"
  SetOutPath "$INSTDIR"
  Call CloseMonsun
  File "/oname=monsun.exe" "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortcut "$SMPROGRAMS\Monsun.lnk" "$INSTDIR\monsun.exe"
  ${If} $DesktopShortcut == ${BST_CHECKED}
    CreateShortcut "$DESKTOP\Monsun.lnk" "$INSTDIR\monsun.exe"
  ${Else}
    Delete "$DESKTOP\Monsun.lnk"
  ${EndIf}

  ; The same value the app writes (src/autostart.rs).
  ${If} $StartAtLogin == ${BST_CHECKED}
    WriteRegStr HKCU "${RUN_KEY}" "Monsun" '"$INSTDIR\monsun.exe" --tray'
  ${Else}
    DeleteRegValue HKCU "${RUN_KEY}" "Monsun"
  ${EndIf}

  WriteRegStr HKCU "Software\Monsun" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "Monsun"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "Rui Batista"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\monsun.exe,0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  Call un.CloseMonsun

  ; Asked first: forgetting the sign-in needs the program.
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 \
    "Also remove your Monsun settings, logs and saved sign-in?$\r$\n$\r$\nNothing on your \
    Music Assistant server is changed. Choose No to keep them for a later reinstall." \
    /SD IDNO IDNO keep
  ExecWait '"$INSTDIR\monsun.exe" --forget'
  ; The folders `directories` gives Monsun (ProjectDirs "", "", "Monsun").
  RMDir /r "$APPDATA\Monsun"
  RMDir /r "$LOCALAPPDATA\Monsun"
  keep:

  Delete "$INSTDIR\monsun.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\Monsun.lnk"
  Delete "$DESKTOP\Monsun.lnk"
  DeleteRegValue HKCU "${RUN_KEY}" "Monsun"
  DeleteRegValue HKCU "${APPROVED_KEY}" "Monsun"
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "Software\Monsun"
SectionEnd
