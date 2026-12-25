; Wording for the installer's welcome and finish pages. The pages are
; inserted after this file is included, so these defines are picked up.
!define MUI_WELCOMEPAGE_TITLE "Welcome to Binbo"
!define MUI_WELCOMEPAGE_TEXT "Binbo keeps your cloud drives in one window. Browse and preview files, and sync folders with the drives you connect.$\r$\n$\r$\nClick Next to continue."
!define MUI_FINISHPAGE_TITLE "Binbo is ready"
!define MUI_FINISHPAGE_TEXT "Binbo is installed. Open it and add your first drive."
!define MUI_FINISHPAGE_RUN_TEXT "Open Binbo"

; The daily run is a Windows task, which would outlive the program. An update runs
; the uninstaller too, and Binbo adds the task again when it next starts.
!macro NSIS_HOOK_POSTUNINSTALL
  nsExec::Exec 'schtasks /Delete /TN "Binbo daily sync" /F'
  Pop $0
!macroend
