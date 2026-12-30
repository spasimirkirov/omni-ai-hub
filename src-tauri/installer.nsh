; "Start with Windows" on the last page of the installer, under "Create desktop shortcut".
; It writes the same value as the switch in Settings (tauri-plugin-autostart), and Tauri's
; uninstaller deletes it.
!ifndef STARTUP_KEY
  !define STARTUP_KEY "Software\Microsoft\Windows\CurrentVersion"
!endif

Var StartupBox
; What the box shows at first, 1 or 0
Var StartupWas

!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_CUSTOMFUNCTION_GUIINIT StartupRead
  !define MUI_PAGE_CUSTOMFUNCTION_SHOW StartupShow
  !define MUI_PAGE_CUSTOMFUNCTION_LEAVE StartupLeave

  ; On for a new installation, as it was for one over an older version. Read before the first page:
  ; when the older version is uninstalled on the way, its setting goes with it.
  Function StartupRead
    StrCpy $StartupWas 1
    ReadRegStr $0 HKCU "${STARTUP_KEY}\Uninstall\${PRODUCTNAME}" "UninstallString"
    ReadRegStr $1 HKCU "${STARTUP_KEY}\Run" "${PRODUCTNAME}"
    ${If} $0 != ""
    ${AndIf} $1 == ""
      StrCpy $StartupWas 0
    ${EndIf}
  FunctionEnd

  Function StartupShow
    ${NSD_CreateCheckbox} 120u 130u 195u 10u "Start with Windows (hidden, in the tray)"
    Pop $StartupBox
    ; As the other two boxes: with a theme the text would ignore the colours.
    SetCtlColors $StartupBox "${MUI_TEXTCOLOR}" "${MUI_BGCOLOR}"
    ${If} $StartupWas = 1
      ${NSD_Check} $StartupBox
    ${EndIf}
  FunctionEnd

  Function StartupLeave
    ${NSD_GetState} $StartupBox $0
    ${If} $0 = ${BST_CHECKED}
      WriteRegStr HKCU "${STARTUP_KEY}\Run" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --hidden'
      ; Turned off earlier in Task Manager: on again.
      DeleteRegValue HKCU "${STARTUP_KEY}\Explorer\StartupApproved\Run" "${PRODUCTNAME}"
    ${Else}
      DeleteRegValue HKCU "${STARTUP_KEY}\Run" "${PRODUCTNAME}"
    ${EndIf}
  FunctionEnd
!macroend
