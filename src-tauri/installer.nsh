; "Start with Windows" on the last page of the installer, under "Create desktop shortcut".
; It writes the same value as the switch in Settings (tauri-plugin-autostart), and Tauri's
; uninstaller deletes it.
!ifndef STARTUP_KEY
  !define STARTUP_KEY "Software\Microsoft\Windows\CurrentVersion"
!endif

Var StartupBox

!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_PAGE_CUSTOMFUNCTION_SHOW StartupShow
  !define MUI_PAGE_CUSTOMFUNCTION_LEAVE StartupLeave

  Function StartupShow
    ${NSD_CreateCheckbox} 120u 130u 195u 10u "Start with Windows (hidden, in the tray)"
    Pop $StartupBox
    ; As the other two boxes: with a theme the text would ignore the colours.
    SetCtlColors $StartupBox "${MUI_TEXTCOLOR}" "${MUI_BGCOLOR}"
    ; An installation over an older one shows what is set now.
    ReadRegStr $0 HKCU "${STARTUP_KEY}\Run" "${PRODUCTNAME}"
    ${If} $0 != ""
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
