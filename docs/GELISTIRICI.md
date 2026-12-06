# MONIQ — Geliştirici notları

Kullanıcı tanıtımı: [README.md](../README.md). Bu belge derleme, mimari ve iç ayrıntılar içindir.

Mimari ve kararlar: [00-ozet.md](00-ozet.md)

## Durum
- Aşama 1 — Araştırma ve mimari: tamam
- Aşama 2 — İskelet + donanım algılama: tamam (`moniq-probe`)
- Aşama 3 — CPU ve GPU sensörleri: tamam (`moniq-probe --sensors`)
- Aşama 4 — RAM, anakart, disk sensörleri: tamam
- Aşama 5 — Servis + IPC: kod tamam, 24 saatlik dayanıklılık koşusu bekliyor
- Aşama 6 — İzleme arayüzü (`systemMonitoring`): tamam (logo yer tutucu; marka gelince değişecek)
- Aşama 7 — Sistem bilgisi arayüzü (`systemInfo`): tamam
- Aşama 8 — Mini Overlay + Compact View: tamam
- systemInfo yenilendi (aşama 10 ile 11 arası): sensör tablosu kaldırıldı, donanım bilgi ağacı geldi
- Aşama 11 — Testler ve dağıtım: testler, NSIS kurucu ve THIRD-PARTY-NOTICES tamam; kur → çalıştır → kaldır bu makinede artıksız doğrulandı

## Derleme
Gerekenler: Rust 1.85+ (edition 2024), Windows 10/11 x64.

```powershell
cargo test
cargo run -p moniq-probe                       # cihaz ağacı
cargo run -p moniq-probe -- --json             # cihaz ağacı (JSON)
dotnet publish bridge/Moniq.LhmBridge -c Release -o target/lhm-bridge   # LHM köprüsü (.NET 8 SDK)
cargo run -p moniq-probe -- --sensors          # sensör tablosu (3 tik)
cargo run -p moniq-probe -- --watch            # canlı izleme
cargo run -p moniq-service -- console          # servisi ön planda çalıştır (log konsola da yazılır)
cargo run -p moniq-probe -- --service          # çalışan servise pipe ile bağlan (--watch ile canlı)
```

## Servis
`moniq-service` motoru barındırır ve `\\.\pipe\MONIQ` üzerinden yerel arayüze sunar (ağ portu yok, uzak istemci reddedilir).
Pipe ACL'si: SYSTEM ve Administrators tam, etkileşimli kullanıcılar okuma/yazma. Pipe adını önceden başka bir süreç aldıysa servis başlamaz.

- `moniq-service install [--auto] [--start]` / `uninstall` (yönetici): LocalSystem servisi; varsayılan elle başlatma, `--auto` Windows
  ile başlatır (kurucu bunu kullanır), `--start` hemen başlatır. Beklenmedik çıkışta SCM 5 sn sonra iki kez yeniden başlatır.
  `uninstall` servisi durdurur ve kayıt gerçekten silinene kadar bekler. Kurulumda ikili ve `lhm-bridge\` klasörü
  yalnızca yöneticinin yazabildiği bir yerde (Program Files) olmalı; servis köprüyü kendi klasöründen başlatır.
- Log: `%ProgramData%\MONIQ\logs\service.log`. Başlangıçta sahiplik (hangi sensörü hangi sağlayıcı okuyor, kim önerip okumuyor),
  10 dakikada bir denetim sayaçları (sahipsiz/çift okuma) ve servis CPU/bellek kullanımı yazılır.
- LHM köprüsü çökerse ya da 3 okuma üst üste yanıt vermezse yeniden başlatılır; art arda 3 başarısız başlatmadan sonra kapalı kalır.
- Protokol: `crates/moniq-ipc` (4 bayt uzunluk + JSON). Önce `hello`, sonra `snapshot`; canlı değerler `next{after_tick}` ile yalnızca değişenler olarak gelir.
- Ürün/servis/pipe adları tek yerde: `crates/moniq-ipc/src/brand.rs` (marka değişecek).

24 saatlik koşu (yönetici PowerShell): `cargo build --release -p moniq-service`, sonra `tools\soak-start.ps1`; bittiğinde
`tools\soak-stop.ps1` ve `tools\soak-report.ps1`.

CPU sıcaklık/voltaj/güç, anakart (SuperIO) ve DIMM sıcaklığı için köprü **yönetici yetkisi** ve kurulu **PawnIO** sürücüsü ister (bkz. `docs/adr/0001`). Yetki yoksa bu sensörler hiç yayınlanmaz ve sağlayıcı durumu "kullanılamıyor" olarak açıklanır; diğer sensörler çalışır.

## Arayüz (app/)
Tauri 2 + React 19 + TypeScript. Arayüz servise yalnızca pipe üzerinden bağlanır; servis yoksa üstte uyarı çıkar, değerler griye döner
ve 2 sn'de bir yeniden bağlanmayı dener. Uygulama sahte değer üretmez.

```powershell
cd app; npm install
npm test                                     # birim testleri (vitest)
npm run dev                                  # tarayıcı önizlemesi (http://localhost:1430, Vite köprüsü servise bağlanır)
cargo tauri dev                              # masaüstü penceresi (Tauri CLI gerekir)
```

- Üst çubukta iki mod: `systemMonitoring` (Ctrl+1) ve `systemInfo` (Ctrl+2); adlar `app/src/brand.ts` içinde.
  systemInfo'ya geçince ana pencere sol kenarı ve yüksekliği sabit kalarak sağa doğru iki katı genişliğe açılır (ekrana sığacak kadar);
  systemMonitoring'e dönünce önceki boyut ve konumuna gelir. Pencere büyütülmüşse boyutuna dokunulmaz (`app/src/core/modeWindow.ts`).
- systemMonitoring: Bilgisayar → Cihaz → Kategori (Voltages, Temperatures, Fans, Fans PWM, Powers, Currents, Counters, Levels, Clocks,
  Utilization, Performance, Speed) → Sensör; Value/Min/Max. Sağlayıcının `group` alanı "Performance", "Counters" ya da "Speed" ise
  kategori ondan gelir; GB/MB miktarları Utilization altındadır. Kategori ikonları kendi çizimimiz, renkli (`app/src/components/icons.tsx`).
  Ağaç yazısı Segoe UI (Win11'de Segoe UI Variable), 13,5 px, eşit genişlikli rakamlar.
- Klavye: ↑/↓, PageUp/PageDown, Home/End, →/← aç-kapa, + / - / *, Enter/Space, Ctrl+A, Shift ile aralık; Ctrl+F arama, Ctrl+S kaydet, Alt/F10 menü.
- File → Save Monitoring Data: metin raporu (.txt). View: Clear Min/Max, Expand/Collapse All, 5 tema, durum çubuğu.
- Görünüm ayarları `localStorage`'da saklanır. Tüm renkler `app/src/theme/themes.css`, ürün adı `app/src/brand.ts`,
  logo `app/brand/` (değiştirme adımları orada).
- systemInfo: donanım bilgi ağacı (sensör değeri yok; sensörler systemMonitoring'de). Solda Computer → kategori
  (Central Processor(s), Motherboard, Memory, Bus, Video Adapter, Monitor, Drives, Audio, Network, Ports, varsa Smart Battery)
  → aygıt; sağda seçili düğümün "Feature / Description" tablosu, bölüm başlıklarıyla; altta ağaç yolu, toplama süresi, "Yenile".
  Ağaç ve sütun genişliği sürüklenir; ←/→/↑/↓/Home/End/Enter ile gezinme; sağ tık: Copy Line / Value / Section / All,
  Expand/Collapse All. Arama (Ctrl+F) düğüm adında ve satırlarda arar. File → Save System Information düz metin rapor yazar.
  Kaynaklar: CPUID (özellik bayrakları), Windows topoloji ve önbellek bilgisi, kayıt defteri (işletim sistemi, mikrokod),
  SMBIOS (anakart, BIOS, kasa, yuvalar, bellek modülleri), Configuration Manager cihaz ağacı (PCI hiyerarşisi, PCIe bağlantısı,
  sürücü bilgisi, USB ağacı, ses, ağ), monitör EDID'i, DXGI, disk sorguları, GetAdaptersAddresses. Servis istek üzerine toplar
  (`Request::SystemInfo`, bu makinede ~0,4-0,6 s). SPD dökümü yavaştır (tek DDR5 modül ~18 s); servis onu açılışta arka planda
  bir kez okuyup önbelleğe alır, systemInfo istekleri önbellekten yanıtlanır.
  İşlemci düğümü: CPU ID / genişletilmiş CPUID, AMD kod adı ve üretim süreci (yalnızca bilinen aile/model tablosu), platform,
  SMBIOS'tan taban ve azami hız (çarpan × veri yolu), CPUID 8000_0005h/6h'den AMD TLB'leri ve ~200 CPUID özellik bayrağı (yeşil tik / kırmızı çarpı).
  TDP/PPT/TDC/EDC, Tj,max, PBO, SMU sürümü, CPPC sıralaması, cLDO voltajları ve en düşük saat SMU/MSR erişimi ister: "Not Available" altında açıkça yazılır.
  Ek kaynaklar: SPD EEPROM (köprünün `--spd` kipi, RAMSPDToolkit üzerinden SMBus; JEDEC DDR5/DDR4 çözümleme, CRC denetimi;
  yönetici gerekir, yoksa "Okunamadı"), NVMe sağlık günlüğü / ATA S.M.A.R.T., TPM (TBS: sürüm, arayüz; TPM 2.0'da
  GetCapability ile üretici ve ürün yazılımı), video BIOS sürümü (sürücünün `HardwareInformation.BiosString` değeri),
  EDID desteklenen modlar (established, standard, ayrıntılı zamanlamalar; uzantı blokları çözümlenmez), HD Audio codec
  kimlikleri. Okunamayan bilgi uydurulmaz: okunamayan kaynak "Okunamadı" ve alt çubukta uyarı olarak görünür.
  Bellek (DDR5 SPD): modül hızı (DDR5/PC5 adı), adres bitleri, banka yapısı, VDD/VDDQ/VPP, ek DDR5 zamanlamaları, düşük hızlardaki
  CL-tRCD-tRP-tRAS, SPD hub / PMIC / sıcaklık sensörü bilgileri, modül boyutları; Intel XMP 3.0 (başlık + profil 1-2) ve AMD EXPO
  (profil 0-1), her blok kendi CRC'si tutarsa gösterilir. Ekran kartı: revizyon, "PCIe vX x16 @ x16" satırı, konum yolu,
  sürücü anahtarındaki donanım bilgileri (çip türü, RAMDAC, bellek, Radeon yazılım sürümü), GPU kod adı (gömülü pci.ids alt kümesi,
  `tools/gen-pci-gpu.py` ile yenilenir), NVIDIA'da NVML (sürücü/CUDA sürümü, mimari, VBIOS, shader sayısı, bellek veri yolu,
  azami saatler, güç sınırları, BAR1 boyutu; Resizable BAR durumu BAR1 > 256 MB'tan çıkarılan bir yorumdur; SM/Tensor/RT/TMU
  sayıları TU10x/GA10x/AD10x için mimari belgelerindeki SM yapısından "(hesaplanan)" olarak), AMD'de ADL (bellek türü, bant
  genişliği, video BIOS parça numarası/sürümü/tarihi). Monitör: DPMS, sRGB, sürekli frekans, kromatiklik koordinatları ve renk gamı alanı
  (CIE 1931 xy'de üçgen alan oranı; kapsama değildir, 100'ü aşabilir), ayrıntılı zamanlamaların piksel saati ve görüntü boyutu.
  Sınırlar: DDR4 SPD çözümleyicisi gerçek modülde denenmedi, DDR4 XMP 2.0 yalnızca var/yok; ROP sayısı, NVIDIA bellek
  türü/üreticisi ve GOP sürümü gösterilmez (belgelenmiş kaynak yok); JEDEC DDR5 destek bayrakları ve XMP/EXPO ek alanları
  JESD400-5 belgesi olmadan doğrulanamadığı için gösterilmez; ATA S.M.A.R.T. SATA disk
  olmadığı için bu makinede denenmedi. Komut satırı: `moniq-probe --sysinfo [--json]`.
- Tools → Start Logging (F5): seçilen .csv dosyasına her tikte bir satır (yayınlanan tüm sensörler; bayat değer boş hücre).
- Mini Overlay (View → Mini Overlay; sensöre sağ tık → "Overlay'de göster", en çok 12): çerçevesiz, her zaman üstte, saydam zemin
  (opaklık Tools → Options), sürüklenir, konumu hatırlanır, boyutu içeriğe göre ayarlanır. View → "Overlay: Tıklama Geçirgen" açıkken
  fare alttaki pencereye geçer; kip yine View menüsünden kapatılır. Tam ekran (exclusive) oyunların üstüne çizmez.
- Compact View (sağ tık → "Compact View'da göster"): tek sütun ad + değer + son 60 örneklik çizgi grafik (servis geçmişiyle dolar),
  her zaman üstte düğmesi, ekranın sol/sağ kenarına tam yükseklikte yapıştırma, satırdan kaldırma.
- Yardımcı pencereler yalnızca kendi sensörlerinin güncellemelerini alır: kabuk servise tek bağlantı açar, güncellemeyi pencere
  etiketine göre süzer (`app/src-tauri/src/link.rs`, `filter_update` testli). Yayınlanmayan sensör "yok" olarak gösterilir.
- Tools → Options (ayar ekranı):
  - Genel: tema, °C/°F, kullanımı %100 ile sınırla, durum çubuğu, overlay opaklığı (`localStorage`, anında).
  - Başlangıç ve tepsi: Windows ile başlat (`HKCU\...\Run\MONIQ` = `"<exe>" --minimized`, yönetici gerekmez; durum kayıt
    defterinden okunur), kapatınca tepsiye küçült, tepsi sensör simgeleri (renk seçimi, kaldırma).
  - Servis: okuma aralığı (250 ms–10 s) ve sağlayıcı aç/kapat. Servis bunları `%ProgramData%\MONIQ\config.json`'da saklar
    (bozuk ya da elle düzenlenmiş değerler sınırlanır). Sağlayıcı değişikliği motoru yeniden kurar (sensörler yeniden algılanır,
    Min/Max/Avg sıfırlanır); yalnızca aralık değişirse istatistikler korunur, grafik geçmişi temizlenir. Değişiklik istemci süreç
    kimliğiyle servis loguna yazılır. `moniq-service console --interval MS` dosyadaki aralığı yalnızca o çalıştırma için geçersiz kılar.
- Tepsi: ana "M" simgesi her zaman vardır (sol tık pencereyi gösterir; menü: Göster, Mini Overlay, Compact View, Çıkış).
  Sensöre sağ tık → "Tepside göster" (en çok 6): değer renkli simgeye yazılır (en çok 4 karakter; ipucunda tam değer ve birim).
  Değer yoksa ya da servis bağlı değilse simgede "--" görünür.
- Henüz yok: Graphs Window, uyarılar, Profiling Time sütunu (servis sağlayıcı okuma süresini ölçüp logluyor, arayüze henüz göndermiyor).

## Testler
- `cargo test --workspace`: birim testleri; `crates/moniq-core/tests/replay.rs` bu makinede `moniq-probe --record 20 --interval 250`
  ile alınmış gerçek okumaları (`tests/fixtures/recording.json`, disk seri numaraları yer tutucu) donanımsız olarak motordan geçirir;
  `crates/moniq-service/tests/ipc.rs` servisi konsol kipinde ayrı bir pipe (`MONIQ_PIPE=\\.\pipe\MONIQ-test-…`) ve geçici veri
  klasörüyle (`MONIQ_DATA_DIR`) başlatıp protokolün her isteğini uçtan uca dener; kurulu servise dokunmaz.
- Arayüz: `app` içinde `npm test` (vitest), `npx tsc --noEmit`.

## Kurucu (NSIS)
`tools\build-installer.ps1` (yönetici gerekmez, bir şey kurmaz): köprüyü `.pdb` olmadan yayımlar, servisi release derler,
`tools\gen-notices.py` ile `THIRD-PARTY-NOTICES.txt` üretir ve `cargo tauri build` çalıştırır.
Çıktı: `target\release\bundle\nsis\MONIQ_<sürüm>_x64-setup.exe`.

- Makine geneli kurulum (Program Files, yönetici). Kancalar `app\src-tauri\installer\hooks.nsh`:
  kurulumdan önce eski servis kaldırılır; kurulumdan sonra `moniq-service install --auto --start`.
- .NET 8 çalışma zamanı ya da PawnIO eksikse yalnızca bilgi verilir ve resmi adresleri gösterilir; ikisi de kurucuya gömülmez (ADR 0001).
- Kaldırma: servis durdurulup silinir, köprü süreci sonlandırılır, `%ProgramData%\MONIQ\logs` silinir; "uygulama verisini sil"
  seçilirse `config.json` ve arayüz verisi de silinir. Windows ile başlatma kaydı (HKCU Run) kaldırılır. Güncellemede ayarlar korunur.
- `THIRD-PARTY-NOTICES.txt`: dağıtılan Rust crate'leri, npm paketleri ve köprünün NuGet paketleri; lisans metinleri paketlerin kendi
  dosyalarından alınır. Bağımlılık değişince yeniden üretilir.
- Kurucu GPL-3.0 metnini lisans sayfasında gösterir ve kurulum klasörüne `LICENSE.txt` koyar.

## Lisans
MONIQ, GNU Genel Kamu Lisansı sürüm 3 ya da (seçiminize göre) daha sonraki bir sürümle (`GPL-3.0-or-later`) dağıtılır;
metin `LICENSE` dosyasındadır. Üçüncü taraf bileşenler kendi lisanslarıyla dağıtılır (`THIRD-PARTY-NOTICES.txt`); karar ve
uyumluluk notları `docs/adr/0002-lisans-gpl3.md`'de. İkili sürüm dağıtılacaksa kaynak kodun erişim adresi de verilmelidir.

## Performans ve uyumluluk araçları
- `tools\perf-measure.ps1 -Label <ad> -Seconds 180`: servis, LHM köprüsü ve arayüzün (WebView2 dahil) CPU ve bellek ölçümü,
  sonuç `target\perf\perf.csv`. Son ölçümler `docs/03-sensor-motoru-mimarisi.md` §5'te.
- `tools\compat-check.ps1 [-Probe target\release\moniq-probe.exe] [-Out dosya]`: salt okunur uyumluluk raporu (Windows yapısı,
  VBS/HVCI, PawnIO, WebView2, .NET 8, servis, sağlayıcı durumları). Win10/Win11 ve HVCI açık/kapalı makinelerde karşılaştırma için.
- `moniq-service console --report 60`: kaynak kullanımı ve sağlayıcı başına okuma süresi dakikada bir loglanır.

## Sensör sağlayıcıları
| Sağlayıcı | Kaynak | Yetki | Sensörler |
|---|---|---|---|
| `nvml` | nvml.dll (NVIDIA sürücüsü) | yok | GPU sıcaklık, yük, bellek, saatler, güç, fan RPM/%, PCIe bağlantı hızı ve okuma/yazma, PCIe replay sayacı, güç/sıcaklık sınırı |
| `os-cpu` | PDH `Processor Information` | yok | toplam ve iş parçacığı kullanımı, etkin saat |
| `os-memory` | `GlobalMemoryStatusEx` | yok | fiziksel ve sanal (commit) bellek kullanımı ve miktarları (anakart altında) |
| `os-system` | PDH `Thermal Zone Information`, `PhysicalDisk`, `LogicalDisk`; `GetIfEntry2` | yok | ACPI termal bölgeleri, disk etkinliği/okuma/yazma hızı, birim doluluk/boş alan, ağ indirme/yükleme hızı |
| `d3dkmt` | PDH `GPU Engine/Adapter Memory` + D3DKMT perf verisi | yok | her GPU için motor yükleri, bellek; sürücü veriyorsa sıcaklık/saat/voltaj |
| `smart` | NVMe log 02h (`IOCTL_STORAGE_QUERY_PROPERTY`), ATA `SMART_RCV_DRIVE_DATA` | NVMe: yok, ATA: yönetici | disk sıcaklıkları, yedek alan, aşınma, okunan/yazılan veri, çalışma saati, hata sayaçları |
| `lhm` | LibreHardwareMonitorLib 0.9.6 + PawnIO | yönetici | CPU Tctl/Tdie, CCD sıcaklığı, paket ve çekirdek gücü, BCLK; SuperIO/EC sıcaklık, voltaj, fan (pin adlarıyla: VIN/TMPIN/FANIN); DIMM (SPD hub) sıcaklığı modül altında; NVIDIA Hot Spot, bellek sıcaklığı, GPU voltajı, video motoru yükü |

Aynı ölçümü birden çok sağlayıcı verebiliyorsa her sensörün tek sahibi vardır (yüksek öncelik kazanır); diğer sağlayıcı o sensörü okumaz.

## Bilinen sınırlamalar
- NVIDIA tüketici kartlarında Hot Spot, bellek sıcaklığı ve GPU voltajı herkese açık NVML'de yok; yönetici olarak LHM köprüsünden gelir, yoksa gösterilmez.
- Referans görünümdeki şu ölçümlerin bu makinede açık ve güvenli bir kaynağı yok, gösterilmez: CPU VDDCR_VDD/SOC/MISC voltajları,
  Cores (Max)/L3/SoC sıcaklıkları, L3 gücü, PPT sınırı, L3/bellek denetleyicisi/bellek saatleri; AMD PCH sıcaklığı;
  DIMM PMIC voltaj/akım/güçleri (okumak PMIC yazmacı yazmayı gerektirir); AMD iGPU SoC voltaj/sıcaklık, güç ve işlemci saati;
  NVIDIA güç rayı akım/güçleri, PCIe hata sayaçlarının çoğu, Bus Interface yükü ve diğer performans sınırları; Microsoft Remote Display Adapter.
- NVIDIA "PCIe Read/Write Throughput": NVML RX okuma, TX yazma olarak eşlendi (yorum).
- IT8689E pin adları (VIN0 "CPU VCORE", FANIN0 "CPU") anakart üreticisinin genel düzenine göredir; diğer pinler numarasıyla gösterilir.
  LHM'nin +3V Standby ve CMOS Battery için uyguladığı 2:1 bölücü geri alınır, ham pin voltajı gösterilir.
- AMD sürücüsü D3DKMT frekanslarını belgedeki Hz yerine MHz veriyor; büyüklüğe göre ayırt ediliyor.
- LHM 0.9.6, Zen 4'te çekirdek saatlerini (MSR) vermiyor ve Core VID için sabit 1,550 V döndürüyor. İkisi de yayınlanmaz.
- LHM bu anakart (B650 EAGLE / IT8689E) için kanal eşlemesi bilmiyor: bölücü uygulanmamış ham pin voltajları gelir. Tahmini ad (Chipset, +12V…) verilmez.
- ATA SMART kodu birim testli ama bu makinede SATA disk yok; donanımda doğrulanmadı. USB/RAID disklerde SMART okunmaz, sağlayıcı notunda belirtilir.
- SMART her tikte okunur; döner disklerde uyku davranışı henüz ele alınmadı.
- Çok soketli sistemlerde `os-cpu` tüm iş parçacıklarını ilk işlemciye bağlar.

`moniq-probe` yönetici yetkisi istemez. Algılanan: anakart/BIOS (SMBIOS), işlemci (CPUID + Windows topolojisi), bellek modülleri (SMBIOS tip 17), GPU'lar (DXGI), diskler (`IOCTL_STORAGE_QUERY_PROPERTY`). Okunamayan bilgi gösterilmez, uydurulmaz; kaynak hataları "Algılama uyarıları" altında listelenir.

## Crate'ler
| Crate | Görev |
|---|---|
| `moniq-model` | Ortak veri modeli (cihaz, sensör, okuma, sağlayıcı durumu) |
| `moniq-core` | Algılama (`detect`), kimlikler (`identity`), sensör motoru (`engine`), geçmiş (`history`), sağlayıcılar (`providers`) |
| `moniq-ipc` | Servis ↔ arayüz protokolü, istemci, marka adları |
| `moniq-service` | Windows servisi: motor + named pipe sunucusu |
| `moniq-probe` | Komut satırı doğrulama aracı (doğrudan motor ya da `--service`) |
| `app/` + `app/src-tauri` | Masaüstü arayüzü (React) ve Tauri kabuğu (pipe istemcisi) |
| `bridge/Moniq.LhmBridge` | .NET 8 LHM köprüsü (CPU, anakart SuperIO/EC, DIMM sürücü sensörleri) |
