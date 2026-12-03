; Tauri NSIS 설치 파일 훅. 설치 폴더를 사용자 PATH에 넣고(CLI vectio.exe), 보내기 메뉴를 만든다.
; 실제 작업은 함께 설치되는 integrate.ps1이 한다. 실패해도 설치·삭제는 계속한다.

!macro VECTIO_INTEGRATE ARGS
  Push $0
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\integrate.ps1" -InstallDir "$INSTDIR" -AppExe "$INSTDIR\${MAINBINARYNAME}.exe" ${ARGS}'
  Pop $0
  Pop $0
  ; 열려 있는 탐색기·새 터미널이 바뀐 PATH를 읽게 알린다(HWND_BROADCAST, WM_SETTINGCHANGE)
  SendMessage 0xFFFF 0x001A 0 "STR:Environment" /TIMEOUT=5000
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro VECTIO_INTEGRATE ""
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro VECTIO_INTEGRATE "-Uninstall"
!macroend
