# soak.csv özeti: ilk ve son saatin bellek ortalaması, ortalama CPU, tutamaç/iş parçacığı değişimi.
param([string]$Csv = 'F:\MONIQ\target\soak\soak.csv')
$rows = Import-Csv $Csv
$cores = [Environment]::ProcessorCount
foreach ($name in 'moniq-service', 'moniq-lhm-bridge') {
    $r = @($rows | Where-Object proc -eq $name)
    if ($r.Count -lt 2) { "${name}: veri yok"; continue }
    $first = $r | Select-Object -First ([Math]::Min(60, $r.Count))
    $last = $r | Select-Object -Last ([Math]::Min(60, $r.Count))
    $hours = ([datetime]$r[-1].time - [datetime]$r[0].time).TotalHours
    $pids = ($r.pid | Sort-Object -Unique).Count
    $cpuPct = 0
    if ($pids -eq 1 -and $hours -gt 0) { $cpuPct = ([double]$r[-1].cpu_s - [double]$r[0].cpu_s) / ($hours * 3600) / $cores * 100 }
    $avg = { param($set, $f) ($set | Measure-Object -Property $f -Average).Average }
    '{0}: {1:F1} saat, {2} süreç kimliği | özel bellek ilk saat {3:F1} MB → son saat {4:F1} MB | çalışma kümesi {5:F1} → {6:F1} MB | CPU ort. %{7:F3} | tutamaç {8} → {9} | iş parçacığı {10} → {11}' -f `
        $name, $hours, $pids, (& $avg $first private_mb), (& $avg $last private_mb), (& $avg $first ws_mb), (& $avg $last ws_mb), $cpuPct, `
        $r[0].handles, $r[-1].handles, $r[0].threads, $r[-1].threads
}
