# 05 — Klasör ve Modül Yapısı

```
F:\MONIQ\
├─ Cargo.toml                    # Rust workspace
├─ package.json                  # pnpm/npm workspace (UI)
├─ docs\                         # bu raporlar + ADR'ler (docs\adr\0001-…md)
├─ crates\
│  ├─ moniq-model\                 # Ortak veri modeli: Device, Sensor, Reading, Stats, birimler, kararlı kimlikler (serde)
│  ├─ moniq-core\                  # Sensör motoru (kütüphane)
│  │  └─ src\
│  │     ├─ detect\              # Hardware Detection: smbios.rs, cpuid.rs, pci.rs, storage_enum.rs, gpu_enum.rs
│  │     ├─ identity.rs          # Kararlı DeviceId/SensorId üretimi
│  │     ├─ registry.rs          # Sensor Registry + sahiplik/öncelik tablosu
│  │     ├─ scheduler.rs         # Polling tiki, çarpanlar, abonelik kümesi, zaman aşımı
│  │     ├─ stats.rs             # Min/Max/Avg, alt grup toplamları
│  │     ├─ history.rs           # Halka tamponlar
│  │     ├─ compat.rs            # Sağlayıcı aç/kapat, sorunlu donanım listesi
│  │     ├─ logging_csv.rs       # CSV sensör logu
│  │     └─ providers\
│  │        ├─ mod.rs            # Provider trait
│  │        ├─ os_cpu.rs         # Kullanım, frekans (PDH/NtQuerySystemInformation)
│  │        ├─ os_memory.rs      # RAM kullanımı
│  │        ├─ gpu_nvml.rs       # NVIDIA
│  │        ├─ gpu_amd.rs        # ADLX/ADL
│  │        ├─ gpu_intel.rs      # IGCL
│  │        ├─ gpu_d3dkmt.rs     # Üreticiden bağımsız kullanım/VRAM
│  │        ├─ storage_smart.rs  # ATA SMART + NVMe log sayfaları
│  │        ├─ battery.rs, network.rs
│  │        └─ lhm_bridge.rs     # .NET köprü sürecini yönetir
│  ├─ moniq-ipc\                   # Pipe protokolü, mesaj tipleri, sürüm
│  └─ moniq-service\               # Windows servisi (bin): moniq-core'u barındırır, pipe sunucusu
├─ bridge\
│  └─ Moniq.LhmBridge\             # C# .NET 8 konsol: LibreHardwareMonitorLib adaptörü (MPL bileşeni ayrı tutulur)
├─ app\                          # Tauri 2 uygulaması
│  ├─ src-tauri\                 # Rust kabuk: pipe istemcisi, pencereler, tepsi, autostart, ayar dosyası
│  │  └─ installer\hooks.nsh     # NSIS kancaları: servis kur/kaldır, .NET 8/PawnIO bilgisi, kaldırma temizliği
│  └─ src\                       # React + TS
│     ├─ core\                   # sensorStore (Float64Array deposu), ipc client, birim biçimlendirme
│     ├─ components\             # VirtualTreeTable, ValueCell, GraphWindow, SearchBox, StatusBadge
│     ├─ modes\
│     │  ├─ hwmonitor\           # Mode 1 görünümü, menüleri, temaları
│     │  └─ hwinfo\              # Mode 2 görünümü, çoklu tablo, alt çubuk, sensör ayarları
│     ├─ windows\                # overlay\, compact\, graphs\, settings\
│     └─ theme\                  # dark/light + referans-benzeri temalar
├─ tools\                       # build-installer.ps1, gen-notices.py, perf/compat/soak betikleri
├─ LICENSE                       # GPL-3.0 (kurucuda LICENSE.txt)
└─ THIRD-PARTY-NOTICES.txt       # üretilir (tools\gen-notices.py), kurucuyla dağıtılır
```

Testler crate içinde: `crates\moniq-core\tests\replay.rs` (+ `fixtures\recording.json`), `crates\moniq-service\tests\ipc.rs`.

## Modül sınırları (kim kimi kullanır)

```
moniq-model  ◄── moniq-core ◄── moniq-service
    ▲              ▲
    └── moniq-ipc ───┴──────── app/src-tauri ◄── app/src (React)
bridge/Moniq.LhmBridge  ◄─(süreç + stdio)── moniq-core::providers::lhm_bridge
```

- `moniq-model` hiçbir şeye bağımlı değil (yalnızca serde). UI'ın TypeScript tipleri buradan üretilir (`ts-rs` ile) → iki taraf aynı şemayı paylaşır.
- `moniq-core` Windows API'lerini yalnızca `detect` ve `providers` içinde çağırır; geri kalanı platformdan bağımsız ve birim test edilebilir.
- UI yalnızca `moniq-ipc` üzerinden konuşur; motoru doğrudan çağırmaz.
- Test: sağlayıcılar `Provider` trait'i sayesinde kayıtlı gerçek okumalarla (replay) taklit edilebilir — bu yalnızca **testte** kullanılır, uygulamada sahte veri üretmez.
