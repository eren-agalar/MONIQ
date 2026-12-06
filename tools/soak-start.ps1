# 24 saatlik dayanıklılık testini başlatır (yönetici). Önce: cargo build --release -p moniq-service
# Servis ikilisi ve köprü, yalnızca yöneticinin yazabildiği bir klasöre kopyalanır: SYSTEM olarak
# çalışan servis, kullanıcının değiştirebildiği bir yoldan program yüklememeli.
$ErrorActionPreference = 'Stop'
$root = 'F:\MONIQ'
$dest = Join-Path $env:ProgramFiles 'MONIQ-test'
New-Item -ItemType Directory -Force $dest, "$dest\lhm-bridge" | Out-Null
Copy-Item "$root\target\release\moniq-service.exe" $dest -Force
Copy-Item "$root\target\lhm-bridge\*" "$dest\lhm-bridge" -Recurse -Force
& "$dest\moniq-service.exe" install
sc.exe start MoniqService | Out-Null
Start-Process powershell -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$root\tools\soak-sample.ps1"
"başladı: $(Get-Date -Format s)" | Set-Content "$root\target\soak\started.txt" -Encoding utf8
