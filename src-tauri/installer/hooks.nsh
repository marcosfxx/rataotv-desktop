; Fecha uma instância em execução antes de substituir o executável.
!macro NSIS_HOOK_PREINSTALL
  nsExec::ExecToLog 'taskkill /F /IM rataotv-desktop.exe'
  nsExec::ExecToLog 'taskkill /F /IM RataoTV.exe'
  nsExec::ExecToLog 'taskkill /F /IM "RatãoTV.exe"'
  Sleep 700

  ; Se a pasta escolhida exigir administrador (ex.: E:\Program Files), instala
  ; no perfil do usuário em vez de falhar ao escrever o executável.
  CreateDirectory "$INSTDIR"
  ClearErrors
  FileOpen $0 "$INSTDIR\.rataotv-write-test" w
  IfErrors ratao_write_failed
  FileClose $0
  Delete "$INSTDIR\.rataotv-write-test"
  Goto ratao_write_done

  ratao_write_failed:
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\RatãoTV"
    CreateDirectory "$INSTDIR"
    DetailPrint "A pasta original não permite escrita. Instalando em $INSTDIR"

  ratao_write_done:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'taskkill /F /IM rataotv-desktop.exe'
  nsExec::ExecToLog 'taskkill /F /IM RataoTV.exe'
  Sleep 500
!macroend
