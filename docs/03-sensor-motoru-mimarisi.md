# 03 — Ortak Sensör Motoru Mimarisi

## 1. Süreç modeli

```
┌──────────────────────────┐   named pipe (yerel, ACL'li)   ┌────────────────────────────┐
│ moniq.exe (UI)      │ ◄────────────────────────────► │ moniq-service.exe            │
│ Tauri 2 + React          │   abonelik + delta güncelleme  │ Windows servisi, LocalSystem│
│ normal kullanıcı yetkisi │                                │ Rust: sensör motoru         │
│ HWMonitor/HWiNFO modu,   │                                │  ├ Provider: native (Rust)  │
│ overlay, tepsi, ayarlar  │                                │  └ Provider: lhm-bridge ───┼──► moniq-lhm-bridge.exe
└──────────────────────────┘                                └────────────────────────────┘    (.NET 8, LHM + PawnIO)
```

**Neden ayrı servis?** Sürücüye ve düşük seviyeli donanıma erişim yönetici yetkisi ister. HWiNFO tüm uygulamayı yönetici yapıyor ve her açılışta UAC soruyor. Servis modeli:
- UAC yalnızca kurulumda bir kez sorulur, arayüz hiç yükseltilmez (daha güvenli: web görünümü yönetici değil).
- "Başlangıçta çalıştır" sorunsuz olur (yükseltilmiş uygulamalar Run anahtarıyla başlayamaz).
- Arayüz kapansa da geçmiş toplanmaya devam edebilir (isteğe bağlı).
- Servis yalnızca okuma yapar; dışarıya ağ portu açmaz. Pipe ACL'si yalnızca etkileşimli kullanıcıya ve Admin'e açık.

**Taşınabilir kip (opsiyonel, sonra):** servis kurulmadan, UI yükseltilmiş olarak motoru kendi içinde çalıştırır. Aynı motor kütüphanesi (`moniq-core`) iki şekilde barındırılabilir.

## 2. Katmanlar ve sorumluluklar

| Modül | Sorumluluk | Bilmediği şey |
|---|---|---|
| **Hardware Detection** (`moniq-core::detect`) | Açılışta ve cihaz değişiminde (USB/disk takma, GPU sürücü yenilenmesi) cihaz envanterini çıkarır: SMBIOS, CPUID, PCI, disk listesi, GPU adaptörleri | Sensör değerleri |
| **Hardware Identification** (`moniq-core::identity`) | Her cihaza ve sensöre **kalıcı, kararlı kimlik** verir (ör. `cpu/0/temp/package`, `disk/S6XXNG0R123/temp/0`). Yeniden başlatmada aynı kalır → ayarlar, gizleme, yeniden adlandırma, log sütunları buna bağlanır | Nasıl okunduğu |
| **Providers** (`moniq-core::providers`) | Veriyi gerçekten okuyan adaptörler. Her biri `Provider` trait'ini uygular: `discover()`, `poll(set)`, `capabilities()` | UI, geçmiş |
| **Sensor Registry / Management** | Tek gerçek kaynak: sensör listesi, meta veri (tür, birim, grup, alt grup), **hangi sağlayıcının sahip olduğu**, izleme açık/kapalı | Okuma yöntemi |
| **Scheduler / Data Collection** | Polling saat tiki (varsayılan 1000 ms, ayarlanabilir 250–10 000 ms), sensör başına çarpan (SMART/EC her n tik), yalnızca **abone olunan ve izlenen** sensörleri okur, sağlayıcı başına zaman aşımı. *Uygulamada (aşama 5):* sağlayıcı başına çarpan (`poll_every`, SMART = 5) ve LHM köprüsünde 3 s zaman aşımı + otomatik yeniden başlatma var; arayüze göre dinamik abonelik henüz yok, tüm sahipli sensörler okunuyor (arayüz aşamasında eklenecek) | Ne gösterileceği |
| **Statistics** | Sensör başına Min/Max/Avg (çalışma süresi, sıfırlanabilir), alt grup toplamları | — |
| **History** | Sensör başına sabit boyutlu halka tampon (ör. son 1 saat @1 s = 3600 × f32 ≈ 14 KB/sensör). Grafik ve sparkline buradan beslenir. Diske yazım yalnızca log açıkken (CSV) | — |
| **Device Compatibility** | Sağlayıcıların açılıp kapanması (HWMonitor `USE_*` gibi), bilinen sorunlu donanım listesi, sağlayıcı çökerse otomatik devre dışı bırakma | — |
| **IPC** (`moniq-ipc`) | Mesaj şeması (serde + JSON, 4 bayt uzunluk önekli çerçeve), sürümleme. *Uygulamada (aşama 5):* JSON seçildi — ek bağımlılık yok, ~110 sensörde delta tik başına birkaç KB. Gerekirse `PROTOCOL` artırılıp ikili biçime geçilir. Canlı akış uzun yoklama (`Next{after_tick}`) ile: bağlantı başına eşzamanlı okuma/yazma gerekmez. *Aşama 9:* `PROTOCOL` 2 — `GetConfig`/`SetConfig` (okuma aralığı, kapalı sağlayıcılar); motor yeniden kurulunca ya da aralık değişince `epoch` değişir ve istemci yeni anlık görüntü ister. *systemInfo yenilemesi:* `PROTOCOL` 3 — `SystemInfo` isteği donanım bilgi ağacını (`moniq-model::SystemInfo`) istek üzerine toplayıp döndürür; motoru etkilemez | — |

## 3. "Bir sensör, tek okuma" kuralı

- Her sensörün Registry'de **tek bir sahibi** var. CPU paket sıcaklığını hem native hem LHM sağlayıcısı okuyabilse bile, keşif aşamasında **öncelik tablosu** sahibi seçer (ör. GPU: NVML > NVAPI > LHM; disk SMART: native IOCTL > LHM; CPU sıcaklık/voltaj, SuperIO, EC, SPD: LHM).
- Seçilmeyen sağlayıcı o sensörü hiç okumaz (sadece "yedek aday" olarak kaydedilir; sahip hata verirse devralabilir).
- UI'da iki mod aynı `SensorSnapshot` akışına abone olur. HWMonitor modu Min/Max'ı, HWiNFO modu Min/Max/Avg'yi aynı istatistik nesnesinden okur. Min/Max sıfırlama da tek yerde yapılır (iki mod arasında ortak; ayrı sıfırlama istenirse "görünüm başına başlangıç zamanı" ile çözülür, okuma tekrarlanmaz).

## 4. Veri modeli

```rust
struct Device {
    id: DeviceId,              // kararlı: "cpu/0", "gpu/pci-10de-2786-0", "disk/<seri>"
    kind: DeviceKind,          // Computer, Motherboard, Cpu, Gpu, Memory, Storage, Battery, Network, Psu, Cooler
    name: String,              // "AMD Ryzen 7 7800X3D"
    parent: Option<DeviceId>,
    static_info: Vec<(String, String)>,  // BIOS sürümü, chipset, kanal sayısı, NVMe sürümü…
}

struct Sensor {
    id: SensorId,              // "cpu/0/temperature/package"
    device: DeviceId,
    kind: SensorKind,          // Temperature, Voltage, Fan, FanPwm, Current, Power, Clock, Load, Data, Throughput, Level, Counter, Timing, Health, Other
    group: Option<String>,     // HWiNFO alt grubu: "Core Clocks"
    label: String,
    unit: Unit,
    owner: ProviderId,
    poll_multiplier: u16,      // SMART/EC için >1
}

enum Reading {
    Value { v: f64, t: Instant },
    Stale { last: f64, since: Instant },   // okunamadı → gri + son değer
    Unsupported,                            // donanım bu sensörü vermiyor
    AccessDenied { reason: AccessIssue },   // sürücü yok, yetki yok, sağlayıcı kapalı
}

struct Stats { min: f64, max: f64, sum: f64, count: u64, since: Instant }
```

- **Sahte veri yok:** bir değer yoksa `Unsupported` ya da `AccessDenied` gösterilir; UI bunu "—" ve açıklayıcı ToolTip ile verir ("PawnIO sürücüsü kurulu değil", "Bu anakart fan RPM bildirmiyor").
- Görünüm eşlemesi: HWMonitor modu `Device → SensorKind kategorisi → Sensor`; HWiNFO modu `Device(grup) → group(alt grup) → Sensor`. İkisi de aynı listeden türetilir.

## 5. Güncelleme akışı ve performans

- UI abonelik bildirir: "görünürdeki sensörler + overlay + tepsi + log". Motor yalnızca bu kümeyi (+ istatistik için izlenenleri) okur. Pencere küçültülüp yalnızca tepsi açıksa sadece tepsi sensörleri okunur.
- Servis → UI yalnızca **değişen** değerleri gönderir (delta), tik başına tek mesaj.
- UI tarafında React state'e her tikte tüm ağaç yazılmaz: değerler sabit bir `Float64Array` deposuna yazılır, yalnızca görünür hücreler yeniden çizilir (sanallaştırma + seçici abonelik).
- Hedefler (ölçülecek, söz değil): boşta servis < %0,5 CPU, < 40 MB RAM; UI < 150 MB RAM (WebView2 dahil); 24 saatlik koşuda bellek büyümesi yok.
- Sağlayıcı başına zaman aşımı ve "profiling time" ölçümü (HWiNFO'daki gibi) → yavaş sensör UI'ı kilitlemez.
  *Aşama 10:* motor sağlayıcı başına `poll` süresini ölçer (`Engine::poll_timings`); servis bunu kaynak satırıyla birlikte loglar
  (`moniq-service console --report 60` ile dakikalık). Zaman aşımı henüz yok.

### Ölçülen değerler (aşama 10, 2026-12-05)
Release derleme, Win10 Enterprise LTSC 21H2 (19044), Ryzen 7 7800X3D (8 çekirdek, SMT kapalı: 8 mantıksal işlemci), RTX 3080, HVCI açık.
`tools/perf-measure.ps1`, her senaryo 155 s; sonuçlar `target/perf/perf.csv`. CPU tüm çekirdeklere göre yüzde.
"Özel ÇK" = özel çalışma kümesi (Görev Yöneticisi "Bellek" sütunu); "özel bayt" = commit.

| Senaryo | Servis CPU | Servis özel ÇK / bayt | Arayüz CPU | Arayüz özel ÇK / bayt (7 süreç) |
|---|---|---|---|---|
| A: yalnız servis, istemci yok, 1 s | %0,025 | 28 / 29 MB | — | — |
| B: systemMonitoring görünür, 1 s | %0,013 | 27 / 29 MB | %0,057 | 93 / 191 MB |
| C: systemInfo görünür, 1 s | %0,027 | 27 / 29 MB | %0,062 | 95 / 185 MB |
| D: tepside gizli, 1 s | %0,014 | 27 / 29 MB | %0,064 | 97 / 186 MB |
| E: systemInfo görünür, 250 ms | %0,062 | 27 / 30 MB | %0,164 | 102 / 191 MB |

- Servis hedefleri (< %0,5 CPU, < 40 MB) tüm senaryolarda sağlanıyor.
- Arayüz < 150 MB hedefi özel çalışma kümesiyle sağlanıyor (93–104 MB). Commit 185–194 MB; bunun ~92 MB'ı WebView2 GPU
  sürecinde (GPU ile paylaşılan ayırmalar), MONIQ'in kendi süreci 5 MB, sayfa (renderer) ~40 MB. GPU hızlandırmasını kapatmak
  commit'i düşürebilir ama overlay saydamlığı ve çizim maliyeti denenmeden değiştirilmedi.
- Tepside gizliyken arayüz belleği düşmüyor (WebView2 askıya alınmıyor); CPU zaten ihmal edilebilir düzeyde.
- Sağlayıcı okuma süresi (tik başına ortalama / en çok): nvml 0,5 / 1,6 ms (bir kez 13 ms), os-cpu 0,1 / 0,3 ms, os-memory < 0,01 ms,
  d3dkmt 0,9–1,2 / 2,5 ms, smart 8 / 10 ms (her tikte değil).
- **Ölçülmeyen:** LHM köprüsü. Ölçüm yetkisiz kabukta yapıldı; köprü PawnIO'ya erişemediği için çalışmadı. Köprü dahil ölçüm yönetici
  PowerShell'de `moniq-service console` + `tools\perf-measure.ps1` ile ya da kurulu servisle (aşama 5 koşusu) yapılmalı.

### Açılış süreleri (2026-12-05, yönetici servis, bu makine)
| Ölçüm | Önce | Sonra | Değişiklik |
|---|---|---|---|
| Servis: motor hazır | 3405 ms | 1743 ms | sağlayıcı keşfi paralel; köprüde bellek grubu ayrı `Computer` ile paralel açılır; keşifteki iki LHM örneği arası 1000 → 250 ms |
| LHM köprüsü: başlatma → ilk liste | ~1850 ms | ~1250-1500 ms | bellek grubu (SMBus SPD taraması ~1,2 s) paralel |
| Uygulama systemInfo'da açılış → ağaç | 19-24 s | ~0,6 s (soğuk 1,6 s) | SPD dökümü (tek DDR5 modül ~18 s, SMBus bayt bayt) servis açılışında arka planda okunup önbelleğe alınır |
| Uygulama systemMonitoring'de açılış → sensör satırları | — | ~0,16 s | dinleyiciler paralel kurulur; servis yoksa ilk 2 s boyunca 250 ms'de bir yeniden bağlanır |

Keşif süreleri servis günlüğünde (`keşif süreleri: …`), SPD önbelleği `SPD önbelleğe alındı` satırında. ReadyToRun derlemesi
köprüde ~50 ms kazandırdı, boyutu 5,1 → 8,4 MB büyüttüğü için kullanılmadı. SPD'yi word/blok okuma ile hızlandırmak SPD hub sayfa
yazmacını kendimiz yönetmeyi gerektirdiği için yapılmadı.

## 6. Hata yönetimi
- Sağlayıcı paniği/çökmesi (özellikle .NET köprü süreci) motoru düşürmez: köprü ayrı süreç, servis onu izler ve geri başlatır; art arda çökmede sağlayıcıyı kapatıp UI'a bildirir.
- Sürücü yüklenemezse: native sağlayıcılar (GPU, disk, kullanım, RAM) çalışmaya devam eder; CPU sıcaklığı gibi sensörler `AccessDenied(DriverMissing)` olarak görünür.
- Tüm hatalar yapılandırılmış log'a (`tracing`, dönen dosya) yazılır.
