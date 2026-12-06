# MONIQ NSIS kurucusunu üretir: LHM köprüsü (.NET 8, framework-dependent), servis (release),
# üçüncü taraf bildirimleri ve Tauri arayüzü. Çıktı: target\release\bundle\nsis\MONIQ_<sürüm>_x64-setup.exe
# Yönetici gerekmez; hiçbir şey kurulmaz.
#
# Güncelleme paketi: kurucu, güncelleme imza anahtarıyla imzalanır (.sig) ve GitHub Releases için latest.json yazılır.
# Anahtar depo DIŞINDA durur: varsayılan %USERPROFILE%\.tauri\moniq-updater.key (+ .password); başka yer için
# MONIQ_SIGNING_DIR. Anahtar kaybolursa kurulu sürümler artık güncelleme alamaz; yedekleyin.
# Kullanım: tools\build-installer.ps1 -Notes "Sürüm notları"
param([string]$Notes = '')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$repo = 'eren-agalar/MONIQ'

$signDir = if ($env:MONIQ_SIGNING_DIR) { $env:MONIQ_SIGNING_DIR } else { Join-Path $env:USERPROFILE '.tauri' }
$keyFile = Join-Path $signDir 'moniq-updater.key'
if (-not (Test-Path $keyFile)) { throw "Güncelleme imza anahtarı yok: $keyFile" }
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $keyFile -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content (Join-Path $signDir 'moniq-updater.password') -Raw).Trim()

function Invoke-Step($name, [scriptblock]$body) {
    Write-Host "== $name" -ForegroundColor Cyan
    # PS 5.1 yerel komutların stderr çıktısını hata kaydına çevirir; başarı çıkış koduna göre ölçülür.
    $ErrorActionPreference = 'Continue'
    & $body 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { throw "$name başarısız (kod $LASTEXITCODE)" }
}

$bridgeOut = Join-Path $root 'target\lhm-bridge'
# Eski çıktı (ör. .pdb) kurucuya girmesin diye klasör temizlenir.
if (Test-Path $bridgeOut) { Remove-Item -Recurse -Force $bridgeOut }
Invoke-Step 'LHM köprüsü' { dotnet publish (Join-Path $root 'bridge\Moniq.LhmBridge') -c Release -o $bridgeOut -p:DebugType=none -nologo }
Invoke-Step 'Servis (release)' { cargo build --release --locked -p moniq-service --manifest-path (Join-Path $root 'Cargo.toml') }
Invoke-Step 'Üçüncü taraf bildirimleri' { python (Join-Path $root 'tools\gen-notices.py') }
Push-Location (Join-Path $root 'app')
try {
    Invoke-Step 'Arayüz ve NSIS kurucusu' { cargo tauri build }
} finally {
    Pop-Location
    $env:TAURI_SIGNING_PRIVATE_KEY = $null
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $null
}

# latest.json: uygulamanın güncelleme denetiminin okuduğu dosya (tauri.conf.json plugins.updater.endpoints).
$version = (Get-Content (Join-Path $root 'app\src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version
$nsis = Join-Path $root 'target\release\bundle\nsis'
$setup = Get-Item (Join-Path $nsis "MONIQ_${version}_x64-setup.exe")
$sig = (Get-Content "$($setup.FullName).sig" -Raw).Trim()
$latest = [ordered]@{
    version   = $version
    notes     = $Notes
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = [ordered]@{
        'windows-x86_64' = [ordered]@{
            signature = $sig
            url       = "https://github.com/$repo/releases/download/v$version/$($setup.Name)"
        }
    }
}
[IO.File]::WriteAllText((Join-Path $nsis 'latest.json'), ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

Get-ChildItem $nsis -File | Select-Object Name, @{n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } }
