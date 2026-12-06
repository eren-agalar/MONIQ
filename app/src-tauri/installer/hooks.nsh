; MONIQ kurucu kancaları (Tauri NSIS şablonu bunları uygun yerlerde çağırır).
; Servis LocalSystem olarak kurulur; kurucu perMachine olduğu için zaten yönetici yetkisiyle çalışır.
; PawnIO bu kurucuya gömülmez (docs/adr/0001): yalnızca eksikse resmi sayfası gösterilir.

!define MONIQ_SERVICE_EXE "$INSTDIR\moniq-service.exe"
Var MoniqData ; %ProgramData%\MONIQ (servis ayarı ve logları)
!define MONIQ_DATA "$MoniqData"
!macro MONIQ_DATA_INIT
  ReadEnvStr $MoniqData PROGRAMDATA
  StrCpy $MoniqData "$MoniqData\MONIQ"
!macroend
!define MONIQ_TR 1055 ; Türkçe LANGID

; Servisi ve köprüyü durdurur. Servis kurulu değilse `uninstall` hata döner; yok sayılır.
!macro MONIQ_STOP_SERVICE
  ${If} ${FileExists} "${MONIQ_SERVICE_EXE}"
    nsExec::ExecToLog '"${MONIQ_SERVICE_EXE}" uninstall'
    Pop $0
  ${EndIf}
  ; Servis köprüyü kapatır; asılı kalmış bir kopya dosyaları kilitlemesin diye yine de sonlandırılır.
  nsExec::ExecToLog '"$SYSDIR\taskkill.exe" /F /IM moniq-lhm-bridge.exe'
  Pop $0
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Güncelleme ya da yeniden kurulum: eski servis dosyalar değişmeden önce kaldırılır.
  !insertmacro MONIQ_STOP_SERVICE
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro MONIQ_DATA_INIT
  nsExec::ExecToLog '"${MONIQ_SERVICE_EXE}" install --auto --start'
  Pop $0
  ${If} $0 != 0
    ${If} $LANGUAGE = ${MONIQ_TR}
      MessageBox MB_ICONEXCLAMATION|MB_OK "MONIQ sensör servisi kurulamadı ya da başlatılamadı (kod $0).$\r$\nArayüz servis olmadan sensör gösteremez. Ayrıntı: ${MONIQ_DATA}\logs\service.log" /SD IDOK
    ${Else}
      MessageBox MB_ICONEXCLAMATION|MB_OK "The MONIQ sensor service could not be installed or started (code $0).$\r$\nThe interface cannot show sensors without it. Details: ${MONIQ_DATA}\logs\service.log" /SD IDOK
    ${EndIf}
  ${EndIf}

  ; LHM köprüsü .NET 8 çalışma zamanına bağlıdır (framework-dependent). Yoksa yalnızca bilgi verilir.
  FindFirst $1 $2 "$PROGRAMFILES64\dotnet\shared\Microsoft.NETCore.App\8.*"
  FindClose $1
  ${If} $2 == ""
    ${If} $LANGUAGE = ${MONIQ_TR}
      MessageBox MB_ICONINFORMATION|MB_OK ".NET 8 çalışma zamanı (x64) bulunamadı.$\r$\nCPU sıcaklık/voltaj, anakart ve DIMM sensörleri bu olmadan okunamaz; diğer sensörler çalışır.$\r$\nResmi indirme: https://dotnet.microsoft.com/download/dotnet/8.0" /SD IDOK
    ${Else}
      MessageBox MB_ICONINFORMATION|MB_OK "The .NET 8 runtime (x64) was not found.$\r$\nCPU temperature/voltage, motherboard and DIMM sensors cannot be read without it; other sensors work.$\r$\nOfficial download: https://dotnet.microsoft.com/download/dotnet/8.0" /SD IDOK
    ${EndIf}
  ${EndIf}

  ; PawnIO sürücüsü (LHM'nin düşük seviye erişimi) ayrı kurulur; burada yalnızca varlığı denetlenir.
  SetRegView 64
  ClearErrors
  ReadRegStr $1 HKLM "SYSTEM\CurrentControlSet\Services\PawnIO" "ImagePath"
  ${If} ${Errors}
    ${If} $LANGUAGE = ${MONIQ_TR}
      MessageBox MB_ICONINFORMATION|MB_OK "PawnIO sürücüsü kurulu değil.$\r$\nCPU sıcaklık/voltaj, anakart ve DIMM sensörleri için gereklidir; MONIQ onu kurmaz.$\r$\nResmi kaynak: https://github.com/namazso/PawnIO" /SD IDOK
    ${Else}
      MessageBox MB_ICONINFORMATION|MB_OK "The PawnIO driver is not installed.$\r$\nIt is required for CPU temperature/voltage, motherboard and DIMM sensors; MONIQ does not install it.$\r$\nOfficial source: https://github.com/namazso/PawnIO" /SD IDOK
    ${EndIf}
  ${EndIf}
  SetRegView lastused
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Güncellemede de çalışır: yeni sürümün kurucusu servisi yeniden kaydeder.
  !insertmacro MONIQ_STOP_SERVICE
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro MONIQ_DATA_INIT
  ${If} $UpdateMode <> 1
    ; Servis logları her kaldırmada silinir; ayar dosyası yalnızca "uygulama verisini sil" seçilirse.
    RMDir /r "${MONIQ_DATA}\logs"
    ${If} $DeleteAppDataCheckboxState = 1
      Delete "${MONIQ_DATA}\config.json"
    ${EndIf}
    RMDir "${MONIQ_DATA}" ; yalnızca boşsa
  ${EndIf}
!macroend
