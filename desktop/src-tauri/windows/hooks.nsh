!macro NSIS_HOOK_POSTINSTALL
  ; Enable automatic background startup on fresh installs; preserve user opt-out on upgrades.
  ${If} $ExistingVersion == ""
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WhisperLM" '"$INSTDIR\${MAINBINARYNAME}.exe" --startup'
  ${Else}
    ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WhisperLM"
    ${If} $0 != ""
      WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WhisperLM" '"$INSTDIR\${MAINBINARYNAME}.exe" --startup'
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "WhisperLM"
!macroend
