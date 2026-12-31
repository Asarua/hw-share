; Tauri includes this file before it defines BUNDLEID and MAINBINARYNAME.
; Expand those values only when it inserts the installation hooks.
!macro HW_SHARE_SEND_VERB
  !define /redef HW_SHARE_SEND_KEY "Software\Classes\*\shell\${BUNDLEID}.send"
  !define /redef HW_SHARE_SEND_COMMAND '"$INSTDIR\${MAINBINARYNAME}.exe" --send "%1"'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro HW_SHARE_SEND_VERB
  WriteRegStr HKCU "${HW_SHARE_SEND_KEY}" "" "用 ${PRODUCTNAME} 发送"
  WriteRegStr HKCU "${HW_SHARE_SEND_KEY}" "Icon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "${HW_SHARE_SEND_KEY}" "MultiSelectModel" "Document"
  WriteRegStr HKCU "${HW_SHARE_SEND_KEY}\command" "" '${HW_SHARE_SEND_COMMAND}'
  !insertmacro UPDATEFILEASSOC
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro HW_SHARE_SEND_VERB
  ; Keep the verb if another installation has already taken ownership.
  Push $0
  ReadRegStr $0 HKCU "${HW_SHARE_SEND_KEY}\command" ""
  ${If} $0 == '${HW_SHARE_SEND_COMMAND}'
    DeleteRegKey HKCU "${HW_SHARE_SEND_KEY}"
    !insertmacro UPDATEFILEASSOC
  ${EndIf}
  Pop $0
!macroend
