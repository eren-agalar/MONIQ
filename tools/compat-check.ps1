# Uyumluluk denetimi (yalnızca okur, hiçbir ayarı değiştirmez): Windows sürümü, HVCI/VBS durumu, PawnIO sürücüsü,
# WebView2 ve .NET 8 çalışma zamanları, yetki düzeyi ve MONIQ sağlayıcılarının bu makinedeki durumu.
# Win10 / Win11 ve HVCI açık / kapalı makinelerde ayrı ayrı çalıştırılıp çıktılar karşılaştırılır.
#
#   powershell -ExecutionPolicy Bypass -File tools\compat-check.ps1 [-Probe F:\MONIQ\target\release\moniq-probe.exe]
#
# Sağlayıcı durumu için -Probe verilir: moniq-probe motoru kendi sürecinde 3 tik çalıştırır ve sağlayıcıları listeler.
# Tam sonuç (CPU sıcaklığı, anakart, DIMM) için yönetici PowerShell gerekir; yetkisiz çalıştırmada lhm "kullanılamıyor" görünür.
param(
    [string]$Probe = '',
    [string]$Out = ''
)
$ErrorActionPreference = 'Continue'
$lines = [System.Collections.Generic.List[string]]::new()
function Say([string]$s) { $lines.Add($s); $s }

$os = Get-CimInstance Win32_OperatingSystem
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$ubr = $cv.UBR
Say ("Windows      : {0} (sürüm {1}, yapı {2}.{3})" -f $os.Caption, $cv.DisplayVersion, $os.BuildNumber, $ubr)
$isWin11 = [int]$os.BuildNumber -ge 22000
Say ("Sınıf        : {0}" -f $(if ($isWin11) { 'Windows 11' } else { 'Windows 10' }))

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Say ("Yönetici     : {0}" -f $(if ($admin) { 'evet' } else { 'hayır' }))

# VBS / HVCI: SecurityServicesRunning içinde 2 = HVCI (bellek bütünlüğü) çalışıyor.
try {
    $dg = Get-CimInstance -Namespace root\Microsoft\Windows\DeviceGuard -ClassName Win32_DeviceGuard -ErrorAction Stop
    $vbs = @('kapalı', 'yapılandırılmış, çalışmıyor', 'çalışıyor')[[int]$dg.VirtualizationBasedSecurityStatus]
    $hvci = if ($dg.SecurityServicesRunning -contains 2) { 'açık (çalışıyor)' } elseif ($dg.SecurityServicesConfigured -contains 2) { 'yapılandırılmış, çalışmıyor' } else { 'kapalı' }
    Say ("VBS          : $vbs")
    Say ("HVCI         : $hvci")
} catch {
    Say ("HVCI         : okunamadı ($($_.Exception.Message))")
}

$pawn = Get-Service PawnIO -ErrorAction SilentlyContinue
Say ("PawnIO       : {0}" -f $(if ($pawn) { "kurulu, durum $($pawn.Status)" } else { 'kurulu değil (CPU sıcaklık/voltaj, anakart, DIMM okunamaz)' }))

$wv = @('HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
        'HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}') |
    ForEach-Object { (Get-ItemProperty $_ -ErrorAction SilentlyContinue).pv } | Where-Object { $_ } | Select-Object -First 1
Say ("WebView2     : {0}" -f $(if ($wv) { $wv } else { 'bulunamadı (arayüz açılmaz)' }))

$dotnet = Get-Command dotnet -ErrorAction SilentlyContinue
$rt = if ($dotnet) { (& dotnet --list-runtimes 2>$null | Select-String '^Microsoft\.NETCore\.App 8\.' | ForEach-Object { ($_ -split ' ')[1] }) -join ', ' }
Say (".NET 8       : {0}" -f $(if ($rt) { $rt } else { 'bulunamadı (lhm köprüsü çalışmaz; kendi içinde yayınlanmadıysa)' }))

$svc = Get-Service MoniqService -ErrorAction SilentlyContinue
Say ("MONIQ servisi: {0}" -f $(if ($svc) { "kurulu, durum $($svc.Status)" } else { 'kurulu değil' }))

if ($Probe) {
    if (Test-Path $Probe) {
        Say ''
        Say "Sağlayıcılar (moniq-probe --sensors --ticks 3):"
        $enc = [Console]::OutputEncoding
        [Console]::OutputEncoding = [Text.Encoding]::UTF8  # moniq-probe UTF-8 yazar
        $text = & $Probe --sensors --ticks 3 2>&1 | Out-String
        [Console]::OutputEncoding = $enc
        $i = $text.IndexOf('Sağlayıcılar:')
        foreach ($l in ($(if ($i -ge 0) { $text.Substring($i) } else { $text }) -split "`r?`n")) { if ($l.Trim()) { Say $l } }
    } else {
        Say "moniq-probe bulunamadı: $Probe"
    }
}

if ($Out) {
    New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
    $lines | Set-Content $Out -Encoding utf8
}
