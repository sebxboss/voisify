; makensis -DVERSION=2.6.1 -DEXE=path\to\voisify.exe -DOUT=setup.exe voisify.nsi
; For one user, without administrator rights. Same folder, shortcuts and entry in "Installed apps" as VOISIFY 1.x, so it replaces it.
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include nsDialogs.nsh
!define LINKS "Software\Classes\voisify"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\VOISIFY"
!define DATA "$LOCALAPPDATA\app.voisify.desktop"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
Var OnDesk ; the two choices, 1 or 0
Var Autostart
Var Box1
Var Box2
Name "VOISIFY"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\VOISIFY"
InstallDirRegKey HKCU "Software\VOISIFY\VOISIFY" ""
RequestExecutionLevel user
ManifestDPIAware true
BrandingText "VOISIFY ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "VOISIFY"
VIAddVersionKey FileDescription "VOISIFY installer"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright ""

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_WELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_FINISHPAGE_RUN "$INSTDIR\voisify.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open VOISIFY now"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
Page custom Options OptionsLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; What was chosen last time is what is offered now, also for a silent update. A first setup offers the desktop shortcut only.
Function .onInit
  ReadRegStr $0 HKCU "Software\VOISIFY\VOISIFY" ""
  StrCpy $OnDesk 0
  StrCpy $Autostart 0
  ${If} $0 == ""
    ${IfNot} ${Silent}
      StrCpy $OnDesk 1
    ${EndIf}
  ${ElseIf} ${FileExists} "$DESKTOP\VOISIFY.lnk"
    StrCpy $OnDesk 1
  ${EndIf}
  ReadRegStr $0 HKCU "${RUN}" "VOISIFY"
  ${If} $0 != ""
    StrCpy $Autostart 1
  ${EndIf}
  ${GetParameters} $1
  ClearErrors
  ${GetOptions} $1 "/DESKTOP=" $0 ; for silent setups: /S /DESKTOP=1 /AUTOSTART=1
  ${IfNot} ${Errors}
    StrCpy $OnDesk $0
  ${EndIf}
  ClearErrors
  ${GetOptions} $1 "/AUTOSTART=" $0
  ${IfNot} ${Errors}
    StrCpy $Autostart $0
  ${EndIf}
FunctionEnd

Function Options
  !insertmacro MUI_HEADER_TEXT "How do you want to open VOISIFY?" "Both can be changed later."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateCheckbox} 0 8u 100% 12u "Put a &shortcut on the desktop"
  Pop $Box1
  ${NSD_SetState} $Box1 $OnDesk
  ${NSD_CreateCheckbox} 0 34u 100% 12u "&Start VOISIFY together with Windows"
  Pop $Box2
  ${NSD_SetState} $Box2 $Autostart
  ${NSD_CreateLabel} 12u 48u 90% 22u "It then waits quietly next to the clock, without a window, and is there when you want music."
  Pop $0
  ${NSD_CreateLabel} 0 88u 100% 12u "VOISIFY is always in the Start menu."
  Pop $0
  ${NSD_SetFocus} $Box1
  nsDialogs::Show
FunctionEnd
Function OptionsLeave
  ${NSD_GetState} $Box1 $OnDesk
  ${NSD_GetState} $Box2 $Autostart
FunctionEnd

; A running VOISIFY keeps its file locked. Its player ends together with it.
!macro CLOSE
  nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM voisify.exe'
  Pop $0
  ${If} $0 == 0
    Sleep 800
  ${EndIf}
!macroend

Section
  !insertmacro CLOSE
  SetOutPath "$INSTDIR"
  File "/oname=voisify.exe" "${EXE}"
  Delete "$INSTDIR\WebView2Loader.dll" ; 1.x
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\VOISIFY.lnk" "$INSTDIR\voisify.exe"
  ${If} $OnDesk == 1
    CreateShortcut "$DESKTOP\VOISIFY.lnk" "$INSTDIR\voisify.exe"
  ${Else}
    Delete "$DESKTOP\VOISIFY.lnk"
  ${EndIf}
  ${If} $Autostart == 1
    WriteRegStr HKCU "${RUN}" "VOISIFY" '"$INSTDIR\voisify.exe" --tray'
  ${Else}
    DeleteRegValue HKCU "${RUN}" "VOISIFY"
  ${EndIf}
  WriteRegStr HKCU "Software\VOISIFY\VOISIFY" "" "$INSTDIR"
  WriteRegStr HKCU "${LINKS}" "" "URL:VOISIFY" ; "Listen on VOISIFY" on Discord: voisify://track/...
  WriteRegStr HKCU "${LINKS}" "URL Protocol" ""
  WriteRegStr HKCU "${LINKS}\DefaultIcon" "" '"$INSTDIR\voisify.exe"'
  WriteRegStr HKCU "${LINKS}\shell\open\command" "" '"$INSTDIR\voisify.exe" "%1"'
  WriteRegStr HKCU "${UNINST}" "DisplayName" "VOISIFY"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" '"$INSTDIR\voisify.exe"'
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "VOISIFY"
  WriteRegStr HKCU "${UNINST}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" $0
SectionEnd

Section Uninstall
  !insertmacro CLOSE
  Delete "$INSTDIR\voisify.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR" ; only when nothing else is in it
  Delete "$SMPROGRAMS\VOISIFY.lnk"
  Delete "$DESKTOP\VOISIFY.lnk"
  DeleteRegKey HKCU "${UNINST}"
  DeleteRegKey HKCU "${LINKS}"
  DeleteRegKey HKCU "Software\VOISIFY\VOISIFY"
  DeleteRegKey /ifempty HKCU "Software\VOISIFY"
  DeleteRegValue HKCU "${RUN}" "VOISIFY"
  RMDir /r "${DATA}\cache"
  RMDir /r "${DATA}\EBWebView" ; 1.x
  RMDir /r "${DATA}\soloist\cache"
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also remove your VOISIFY settings and disconnect Spotify on this PC?" /SD IDNO IDNO keep
  RMDir /r "${DATA}"
  nsExec::Exec '"$SYSDIR\cmdkey.exe" /delete:VOISIFY/spotify-refresh-token'
  Pop $0
  keep:
SectionEnd
