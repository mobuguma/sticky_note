; 앱이 등록한 로그온 작업(Windows 시작 시 실행)을 언인스톨할 때 지운다.
; 업데이트 설치 중에 옛 버전을 지울 때는 남겨 둔다(새 버전이 같은 이름으로 다시 등록한다).
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    nsExec::Exec '"$SYSDIR\schtasks.exe" /Delete /TN "Sticky Note" /F'
    Pop $0
  ${EndIf}
!macroend
