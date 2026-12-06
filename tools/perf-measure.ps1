# Performans ölçümü: servis, LHM köprüsü ve arayüzün (WebView2 alt süreçleri dahil) CPU ve bellek kullanımı.
# Yönetici gerekmez; ancak servis SYSTEM olarak çalışıyorsa CPU süresini okumak için yönetici PowerShell gerekir.
# CPU yüzdesi tüm mantıksal çekirdeklere göredir (Görev Yöneticisi'ndeki gibi).
# Bellek iki ölçüyle: özel çalışma kümesi (Görev Yöneticisi "Bellek" sütunu, RAM'de duran özel sayfalar) ve
# özel bayt (commit; WebView2 GPU sürecinde GPU ile paylaşılan ayırmalar dahil olduğu için daha yüksek).
#
#   powershell -File tools\perf-measure.ps1 -Label "servis+arayuz" -Seconds 180
#
# Sonuç ekrana ve -Out CSV dosyasına (her senaryo bir satır) yazılır.
param(
    [string]$Label = 'olcum',
    [int]$Seconds = 180,
    [int]$SampleSec = 5,
    [string]$Out = 'F:\MONIQ\target\perf\perf.csv'
)
$ErrorActionPreference = 'Stop'
$cores = [Environment]::ProcessorCount

# Grup adı → süreç kimlikleri. Arayüz: moniq.exe ve altındaki tüm süreçler (WebView2).
function Get-Groups {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
    $children = @{}
    foreach ($p in $all) { $children[[int]$p.ParentProcessId] += @([int]$p.ProcessId) }
    $tree = {
        param($id)
        $id
        foreach ($c in $children[$id]) { & $tree $c }
    }
    $ui = @($all | Where-Object Name -eq 'moniq.exe' | ForEach-Object { & $tree ([int]$_.ProcessId) })
    [ordered]@{
        servis = @($all | Where-Object Name -eq 'moniq-service.exe' | ForEach-Object { [int]$_.ProcessId })
        kopru  = @($all | Where-Object Name -eq 'moniq-lhm-bridge.exe' | ForEach-Object { [int]$_.ProcessId })
        arayuz = $ui
    }
}

function Get-PrivateWs {
    $m = @{}
    foreach ($x in Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess, WorkingSetPrivate) { $m[[int]$x.IDProcess] = [double]$x.WorkingSetPrivate }
    $m
}

function Measure-Group($ids, $pws) {
    $cpu = 0.0; $ws = 0.0; $priv = 0.0; $n = 0
    foreach ($id in $ids) {
        $p = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $p) { continue }
        $n++
        $ws += $pws[$id] / 1MB
        $priv += $p.PrivateMemorySize64 / 1MB
        if ($null -ne $p.TotalProcessorTime) { $cpu += $p.TotalProcessorTime.TotalSeconds }
    }
    [pscustomobject]@{ Cpu = $cpu; Ws = $ws; Private = $priv; Count = $n }
}

$groups = Get-Groups
$pws = Get-PrivateWs
$start = @{}; foreach ($g in $groups.Keys) { $start[$g] = Measure-Group $groups[$g] $pws }
$t0 = Get-Date
$peak = @{}; $sum = @{}; $wsSum = @{}; $wsPeak = @{}
foreach ($g in $groups.Keys) { $peak[$g] = 0.0; $sum[$g] = 0.0; $wsSum[$g] = 0.0; $wsPeak[$g] = 0.0 }
$samples = 0
while (((Get-Date) - $t0).TotalSeconds -lt $Seconds) {
    Start-Sleep -Seconds $SampleSec
    $samples++
    $pws = Get-PrivateWs
    foreach ($g in $groups.Keys) {
        $m = Measure-Group $groups[$g] $pws
        $sum[$g] += $m.Private
        $wsSum[$g] += $m.Ws
        if ($m.Private -gt $peak[$g]) { $peak[$g] = $m.Private }
        if ($m.Ws -gt $wsPeak[$g]) { $wsPeak[$g] = $m.Ws }
    }
}
$wall = ((Get-Date) - $t0).TotalSeconds

New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
if (-not (Test-Path $Out)) { 'time,label,group,processes,cpu_pct,private_ws_mb_avg,private_ws_mb_peak,private_bytes_mb_avg,private_bytes_mb_peak,seconds' | Set-Content $Out -Encoding utf8 }
$pws = Get-PrivateWs
foreach ($g in $groups.Keys) {
    $end = Measure-Group $groups[$g] $pws
    $pct = if ($wall -gt 0) { ($end.Cpu - $start[$g].Cpu) / $wall / $cores * 100 } else { 0 }
    $avg = if ($samples -gt 0) { $sum[$g] / $samples } else { 0 }
    $wsAvg = if ($samples -gt 0) { $wsSum[$g] / $samples } else { 0 }
    # CSV kültürden bağımsız: ondalık ayırıcı her zaman nokta (Türkçe yerel ayarda virgül sütunları kaydırır).
    $line = [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0},{1},{2},{3},{4:F3},{5:F1},{6:F1},{7:F1},{8:F1},{9:F0}', (Get-Date -Format s), $Label, $g, $end.Count, $pct, $wsAvg, $wsPeak[$g], $avg, $peak[$g], $wall)
    Add-Content $Out $line -Encoding utf8
    '{0,-8} süreç {1}  CPU %{2:F3}  özel çalışma kümesi ort {3:F1} / en çok {4:F1} MB  özel bayt ort {5:F1} / en çok {6:F1} MB' -f $g, $end.Count, $pct, $wsAvg, $wsPeak[$g], $avg, $peak[$g]
}
