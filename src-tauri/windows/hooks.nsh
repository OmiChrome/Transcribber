; Transcribber keeps its own autostart entry (HKCU Run) and rewrites it on every start.
; Remove it together with the app, so Windows does not try to start a file that is gone.
; An update runs the old uninstaller too; the entry stays then, so autostart survives the update.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Transcribber"
  ${EndIf}
!macroend
