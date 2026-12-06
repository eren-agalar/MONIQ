# Dayanıklılık testi örnekleyicisi: servis ve LHM köprüsünün kaynak kullanımını dakikada bir CSV'ye yazar.
# Yönetici olarak çalışmalı (SYSTEM süreçlerinin CPU süresini okumak için). soak-start.ps1 başlatır.
param([string]$Out = 'F:\MONIQ\target\soak\soak.csv', [int]$Hours = 24, [int]$IntervalSec = 60)
New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
'time,proc,pid,ws_mb,private_mb,cpu_s,handles,threads' | Set-Content $Out -Encoding utf8
$end = (Get-Date).AddHours($Hours)
while ((Get-Date) -lt $end) {
    $t = Get-Date -Format s
    foreach ($name in 'moniq-service', 'moniq-lhm-bridge') {
        foreach ($p in @(Get-Process $name -ErrorAction SilentlyContinue)) {
            # Kültürden bağımsız: Türkçe yerel ayarda ondalık virgül sütunları kaydırır.
            [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0},{1},{2},{3:F1},{4:F1},{5:F2},{6},{7}', $t, $name, $p.Id, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $p.TotalProcessorTime.TotalSeconds, $p.HandleCount, $p.Threads.Count) |
                Add-Content $Out -Encoding utf8
        }
    }
    Start-Sleep -Seconds $IntervalSec
}
