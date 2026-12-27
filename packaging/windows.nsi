; The Windows installer: makensis /DVERSION=3.0.0 /DSTAGE=folder /DOUT=file.exe windows.nsi
;
; For the user who runs it, with no administrator needed. PlotTracer 2 is taken off first, by its own uninstaller, which
; leaves the settings folder (%APPDATA%\plottracer) that 3 goes on using. It uses the same uninstall key, so Windows lists one PlotTracer.
Unicode true
!include MUI2.nsh
!include FileFunc.nsh
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\0676893d-6dcd-5709-bf20-80937c3f6a38"
Name "PlotTracer"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\PlotTracer"
InstallDirRegKey HKCU "Software\PlotTracer" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "..\build\icons\plottracer.ico"
!define MUI_UNICON "..\build\icons\plottracer.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\plottracer.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; Runs the command in $0, "folder\uninstaller" and its options, and waits until it is done. An uninstaller started as it
; is copies itself elsewhere and ends at once: its copy would then take off the new program, which is put into the same
; folder. Told the folder with _?= it does not, but cannot remove itself, so a copy of ours is what runs.
Function RunOldUninstaller
  StrCpy $3 1
  ${Do}
    StrCpy $4 $0 1 $3
    ${If} $4 == '"'
    ${OrIf} $4 == ""
      ${Break}
    ${EndIf}
    IntOp $3 $3 + 1
  ${Loop}
  IntOp $4 $3 - 1
  StrCpy $5 $0 $4 1
  IntOp $3 $3 + 1
  StrCpy $6 $0 "" $3
  ${IfNot} ${FileExists} "$5"
    Return
  ${EndIf}
  ${GetParent} "$5" $7
  InitPluginsDir
  CopyFiles /SILENT "$5" "$PLUGINSDIR\old-uninstaller.exe"
  ExecWait '"$PLUGINSDIR\old-uninstaller.exe" $6 _?=$7'
FunctionEnd

!macro TakeOffTwo ROOT
  ReadRegStr $0 ${ROOT} "${KEY}" "QuietUninstallString"
  ReadRegStr $1 ${ROOT} "${KEY}" "DisplayVersion"
  StrCpy $2 $1 2
  ${If} $2 == "2."
  ${AndIf} $0 != ""
    DetailPrint "Taking off PlotTracer $1"
    Call RunOldUninstaller
  ${EndIf}
!macroend

Section
  !insertmacro TakeOffTwo HKCU
  !insertmacro TakeOffTwo HKLM
  SetOutPath "$INSTDIR"
  File /r "${STAGE}\*.*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\PlotTracer.lnk" "$INSTDIR\plottracer.exe"
  CreateShortcut "$DESKTOP\PlotTracer.lnk" "$INSTDIR\plottracer.exe"
  WriteRegStr HKCU "Software\PlotTracer" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayName" "PlotTracer ${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "Publisher" "Katalyst Nord AB"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\plottracer.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0
SectionEnd

Section "Uninstall"
  ; only what was installed: the folder may be one the user chose, with other things in it
  RMDir /r "$INSTDIR\models\ocr-model"
  RMDir /r "$INSTDIR\models\figdet-model"
  RMDir /r "$INSTDIR\models\figtype-model"
  RMDir /r "$INSTDIR\models\marker-model"
  Delete "$INSTDIR\models\NOTICE"
  RMDir "$INSTDIR\models"
  Delete "$INSTDIR\notices\LICENSE.txt"
  Delete "$INSTDIR\notices\NOTICE.txt"
  Delete "$INSTDIR\notices\NOTICE-icons.txt"
  RMDir "$INSTDIR\notices"
  Delete "$INSTDIR\msvcp140.dll"
  Delete "$INSTDIR\msvcp140_1.dll"
  Delete "$INSTDIR\vcruntime140.dll"
  Delete "$INSTDIR\vcruntime140_1.dll"
  Delete "$INSTDIR\plottracer.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\PlotTracer.lnk"
  Delete "$DESKTOP\PlotTracer.lnk"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\PlotTracer"
SectionEnd
