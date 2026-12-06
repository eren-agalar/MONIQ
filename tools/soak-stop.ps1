# Dayanıklılık testini bitirir (yönetici): örnekleyiciyi durdurur, servisi kaldırır, test klasörünü siler.
$root = 'F:\MONIQ'
Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" | Where-Object { $_.CommandLine -like '*soak-sample.ps1*' } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
$dest = Join-Path $env:ProgramFiles 'MONIQ-test'
if (Test-Path "$dest\moniq-service.exe") { & "$dest\moniq-service.exe" uninstall }
Start-Sleep -Seconds 2
Remove-Item $dest -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item "$env:ProgramData\MONIQ\logs\service.log" "$root\target\soak\service.log" -Force -ErrorAction SilentlyContinue
