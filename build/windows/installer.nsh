; Around the setup made by Tauri (src-tauri/tauri.conf.json).

!define ELECTRON_KEY "Software\c4d9a568-b2e2-54c2-a84d-c88ab6292056"

; The versions made with Electron are in another folder with their own
; uninstaller: it runs first, without a window. It would remove the "Skins"
; folder next to the app, so that one is copied before. Settings, accounts and
; saves are elsewhere and stay. A copy installed for all users needs an
; administrator: it is left to Windows → Installed apps.
!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $R0 HKCU "${ELECTRON_KEY}" "InstallLocation"
  ${If} $R0 != ""
  ${AndIf} $R0 != $INSTDIR
  ${AndIf} ${FileExists} "$R0\Uninstall GarlicTransfer.exe"
    DetailPrint "Removing the previous version"
    ${If} ${FileExists} "$R0\Skins\*.*"
      CreateDirectory "$INSTDIR\Skins"
      CopyFiles /SILENT "$R0\Skins\*.*" "$INSTDIR\Skins"
    ${EndIf}
    ExecWait '"$R0\Uninstall GarlicTransfer.exe" /S /KEEP_APP_DATA /currentuser _?=$R0'
    Delete "$R0\Uninstall GarlicTransfer.exe"
    RMDir "$R0"
  ${EndIf}
!macroend

; An automatic update, from those versions and from the newer ones, starts
; this setup with --force-run: the app opens again.
!macro NSIS_HOOK_POSTINSTALL
  ${GetOptions} $CMDLINE "--force-run" $R0
  ${IfNot} ${Errors}
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
  ${EndIf}
!macroend
