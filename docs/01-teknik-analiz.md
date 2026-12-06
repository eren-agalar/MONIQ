# 01 — Teknik Analiz Raporu

Tarih: 2026-12-05 · Yöntem: yalnızca statik analiz (hiçbir EXE çalıştırılmadı) · Araç: REA 7.0.0 MCP + Python dize/kaynak çözümleyici

## 0. Kapsam ve sınırlar

| Dosya | Ne olduğu | SHA-256 |
|---|---|---|
| `Downloads\Compressed\hwmonitor_1.68\HWMonitor_x64.exe` | HWMonitor 1.68 x64, doğrudan uygulama | `1df76b87…223be1d` |
| `Downloads\Programs\hwi64_860.exe` | **Kurucu**, uygulama değil (32-bit Delphi + Inno Setup) | `a91126cf…bfe791f9` |
| `C:\Program Files\HWiNFO64\HWiNFO64.EXE` | Bu kurucunun kurduğu HWiNFO64 8.60-6120 | `670a7f20…fc9efb3f` |

- İki ürünün de **kaynak koduna erişimimiz yok**. Bulgular PE başlıkları, import tabloları, kaynak bölümü ve dize tablolarından geliyor.
- HWiNFO64.EXE **UPX ile sıkıştırılmış**. Açmadım (koruma/sıkıştırma aşma kapsam dışı). Bu yüzden HWiNFO'nun iç algılama mantığı statik olarak görünmüyor; HWiNFO için ana kaynak üreticinin resmi kılavuzu (`HWiNFO Manual.pdf`, kurulum klasöründe, 66 sayfa) oldu.
- Aşağıda **[G]** = REA/bayt düzeyinde gözlenen, **[B]** = resmi belgeden, **[Ç]** = çıkarım (doğrulanmamış).

## 1. HWMonitor 1.68 (CPUID)

### 1.1 PE yapısı ve teknoloji
- [G] PE32+, x86-64, image base `0x140000000`; bölümler `.text .rdata .data .pdata .rsrc`; overlay yalnızca Authenticode tablosu (12 280 B). Paketleyici yok. (ev_2e3c80e1…)
- [G] Sertifika zinciri: imzalayan **CPUID (FR)**, Sectigo Public Code Signing CA **EV** R36. Geçerlilik doğrulanmadı, yalnızca yapı okundu. (ev_b0ecb0af…)
- [G] Sertleştirme: ASLR (dynamic_base) **kapalı**, NX kapalı, CFG kapalı. Eski bir derleme zinciri. (ev_a537c087…)
- [G] Manifest: `requestedExecutionLevel = highestAvailable`, DPI-aware (system), Win7–Win11 supportedOS.
- [G] Teknoloji: **C++ / MFC, statik bağlı** (USER32'den `CreateDialogIndirectParamW`, `WinHelpW`, `SetWindowsHookExW`; MFC'ye özgü `Software\Classes\`, Policies anahtarları; diyalog fontu `MS Shell Dlg`). UI GDI ile kendisi çiziliyor (GDI32: `ExtTextOutW`, `PatBlt`, `CreatePatternBrush`…).
- [G] İmport DLL'leri (ev_07343969…): ADVAPI32 (Reg*, **`CreateServiceW`, `StartServiceA`, `ControlService`, `DeleteService`**, `AdjustTokenPrivileges`), KERNEL32, USER32, GDI32, COMDLG32, WINSPOOL, SHELL32, SHLWAPI, ole32 (**`CoInitializeSecurity`, `CoSetProxyBlanket`, `CoCreateInstance`** → WMI), OLEAUT32, WINMM, IPHLPAPI (ağ hızı), gecikmeli OLEACC.

### 1.2 Donanım algılama mekanizması
- [G] **Gömülü çekirdek sürücüsü.** RCDATA 107/108/109 = üç ayrı PE (`MZ`): `cpuz166_x32.sys`, `cpuz166_x64.sys`, `cpuz166_ia64.sys` (PDB yolu `c:\cpuid2\cpuidsdk\driver\sys_cpuz_166\…`). Cihaz adı `\Device\cpuz166`, sembolik bağ `\DosDevices\Global\CPUZ166`, SDDL `D:P(A;;GA;;;BA)(A;;GA;;;SY)` (yalnızca Admin+SYSTEM).
- [Ç] Akış: uygulama sürücüyü diske çıkarır → SCM ile servis olarak kurar/başlatır (`CreateServiceW`/`StartServiceA`) → `\\.\%s` ile açıp IOCTL gönderir. Sürücü MSR, PCI config, I/O port (SuperIO/LPC), SMBus erişimini sağlıyor olmalı.
- [G] INI anahtarları (`hwmonitorw.ini`, bölüm `[HWMonitor]`) erişim katmanlarını tek tek açıp kapatıyor: `USE_ACPI, USE_SMBUS, USE_SMART, USE_LPCIO, USE_DISPLAY, USE_USBXPRESS, USE_PDH, USE_WMI`, ayrıca `THEME, TEMP_UNIT, LIMIT_USAGE, AUTO_OPEN_LOG, LOGSPATH, UPDATES, HDITEM%d` (sütun genişlikleri), `GRAPHWINDOW=…`. **Bu, MONIQ'teki "sağlayıcı aç/kapat" ayarı için iyi bir model.**
- [G] Dizelerde görülen kaynak katmanları:

| Katman | Kanıt (dize) |
|---|---|
| CPU | `Tjmax`, `VID (Max)`, `P-Cores / E-Cores / LP-Cores (Max)`, `Package Power Limit #1/#2`, `Package Power Tracking (PPT)`, CPUID seviyeleri |
| SuperIO / LPC | `LPCIO Vendor/Model/Chip ID`, `Nuvoton`, `Fintek F718xx`, `Winbond`, `SMSC LPC47…`, `ITE` |
| SMBus / SPD | `SMBus Controller`, `SPD registers`, `JEDEC/XMP/EXPO/EPP timings table`, `Min tRCD/tRP/tRAS…` |
| ACPI / Üretici | `\\.\ATKACPI` (Asus ACPI), `Asus WMI`, `Microsoft WMI` |
| NVIDIA | `nvml.dll` (`nvmlDeviceGetTemperature`, `…GetPowerUsage`, `…GetClockInfo`, `…GetFieldValues`), `nvapi64.dll` (`nvapi_QueryInterface`) |
| AMD GPU | `atiadlxx.dll` (`ADL_Overdrive5/6/N_*`, `ADL2_OverdriveN_*`) |
| Intel GPU | `ControlLib.dll` (IGCL: `ctlEnumTemperatureSensors`…), `ze_loader.dll` (oneAPI Level Zero: `zesDeviceEnumFans`…) |
| Genel GPU | `D3DKMTQueryStatistics`, `D3DKMTOpenAdapterFromDeviceName`, `DXCore.dll`, `DXGI.dll` |
| Disk | `\\.\PhysicalDrive%d`, `\\.\Scsi%d:`, `NVMe Drive %d`, `Access_JMicron_SMART`, `CSMISAS`, `smart_raw`, `Rotation speed`, `Write IOPS`, `PCIe Link Speed` |
| OS sayaçları | `pdh.dll` (`PdhGetFormattedCounterValue`), `NtQuerySystemInformation`, `PowrProf.dll`, `GetSystemPowerStatus` |
| Ağ | `GetIfEntry`, `GetAdaptersInfo`, `Upload Speed`, `Download Speed` |

### 1.3 Sensör kategorileri ve veri modeli
- [G] Kategori etiketleri (yan yana tablo): **Voltages, Temperatures, Fans, Currents, Powers, Fans PWM, Capacities, Case Open, Levels, Counters, Clocks, Speed, Performance, Noise, Utilization**, ayrıca `Sensor class %X` (bilinmeyen sınıf için yedek).
- [G] Sütunlar: **Sensor / Value / Min / Max**. Ortalama sütunu yok.
- [G] GPU sıcaklık alt adları: `[Hot Spot]`, `[Hot Spot #2]`, `[Memory Junction]`.
- [G] Min/Max yönetimi: menüde `Clear Min/Max`. Kalıcı geçmiş yok; `Save Monitoring Data` (Ctrl+S) ile `.txt` rapor, `Start Logging (F5)`.

### 1.4 Arayüz ve etkileşim (kaynaklardan)
- [G] Menü: File (Save Monitoring Data, Exit) · View (Clear Min/Max, Graphs Window, Add Selection to Graph, **Theme: Windows classic / Grey/Purple / Grey/Orange / Blue**, Status Bar) · Tools (Start Logging F5, Restart, Options, güncelleme denetimleri, BENCHLAB Telemetry) · Help.
- [G] Diyaloglar: About, **Options** (General: sıcaklık birimi, "Limit Utilization to 100%"; Logging: log yolu, klasörü otomatik aç), **Graphs penceresi** (16 grafik yuvası, "s" ile ayar), **Graphs Settings** (eğri yönetimi, renk, büyük font, saydamlık kaydırıcısı), AMD Power Management.
- [Ç] Ana pencere: tek bir ağaç-liste (kök = bilgisayar adı → cihaz → kategori → sensör). Bu genel bilinen görünüm; ekran görüntüsüyle doğrulanacak (bkz. 02).

## 2. HWiNFO64 8.60 (REALiX)

### 2.1 Kurucu (hwi64_860.exe)
- [G] PE32 x86, bölümler `.text .itext .data .bss .idata .didata .edata .tls .rdata .reloc .rsrc` → **Delphi** derlemesi. 20,4 MB overlay, ilk baytlar `zlb\x1a…` → **Inno Setup** sıkıştırılmış veri (ev_9293d5da…). Uygulama analizi kurulu EXE üzerinden yapıldı.

### 2.2 HWiNFO64.EXE yapısı
- [G] PE32+ x86-64, bölümler **`UPX0`, `UPX1`, `.rsrc`** → UPX ile paketli (ev_7ad94f26…). Import tablosu açıcı stub'ın tipik "DLL başına tek fonksiyon" düzeninde (ev_a721cb8f…), gerçek kullanım listesi değil. Ama DLL kümesi yine de ipucu veriyor:
  - `tdh.dll` + ADVAPI32 `OpenTraceW` → **ETW** tüketimi (PresentMon/FPS, olay izleme)
  - `WINTRUST.dll` `WinVerifyTrust` → imza doğrulama
  - `gdiplus`, `MSIMG32 AlphaBlend`, `UxTheme` → özel çizim, tema
  - `WS2_32` → uzaktan sensör izleme (Remote Sensor Monitoring)
  - `WTSAPI32`, `NETAPI32`, `MPR`, `CRYPT32`, `OLEACC`
- [G] Sertleştirme: ASLR kapalı, NX açık, HIGH_ENTROPY_VA açık, CFG enstrümantasyonu açık (ev_8ea7a04b…).
- [G] Sürüm: `8.60-6120`, şirket REALiX s.r.o. Kaynak türleri: `AFX_DIALOG_LAYOUT` (→ **MFC/C++**), **`DRV`** (gömülü sürücü), **`ETW`**, `DAT`, `EXE`, `LIC`, `PNG`, `SHD`.
- [G] Manifest: **`requireAdministrator` + `uiAccess="true"`**, Common Controls 6. Kılavuza göre uiAccess, oyun üstü OSD'nin tam ekran pencerelerin üstüne çizilebilmesi için; Windows bunu yalnızca imzalı ve "güvenli klasörde" (Program Files) çalışan EXE'ye verir. [B]
- REA `inspect_pe_resources` kaynak ağacını reddetti (UPX sonrası RVA dosyaya karşılık gelmiyor); sürüm/manifest bayt düzeyinde okundu.

### 2.3 Sensör motoru (resmi kılavuz, bölüm 6 ve 10) [B]
- **Kernel sürücüsü** program açılınca otomatik kurulur, kapanınca kaldırılır; "Persistent Driver" seçeneğiyle kalıcı olabilir.
- Erişim seçenekleri: EC desteği, CorsairLink/Asetek, SW SMI, Intel ME, Low-level PCI (Win10/11'de önerilmez), IDE/SATA tarama modu, SMBus/I2C cihaz hariç tutma, GPU I2C, NVAPI/ADL kontrolü.
- **Polling:** global periyot varsayılan **2000 ms**. Disk S.M.A.R.T. (yalnızca ATA, NVMe değil) ve EC sensörleri "her n döngüde bir" okunabilir.
- **Okunamayan değer:** gri gösterilir, son başarılı değer kalır.
- **0 RPM fan mantığı:** ilk okumada 0 RPM olan fan gösterilmez; bir kez sıfır dışı değer görülünce listede kalır (seçenekle kapatılabilir).
- Negatif sıcaklık varsayılan olarak geçersiz sayılır (sub-zero seçeneği).
- Sensör grupları: System, CPU, Memory Timings, Memory DIMMs, S.M.A.R.T., Drives, GPU, Battery, Network, WHEA, PresentMon.
- Filtre türleri: Temperatures, Voltages, Fans, Currents, Powers, Clocks, Usages, Others.
- Profiling Time sütunu: her grubun okunma süresi (ms).
- Paylaşımlı bellek (Pro), CSV log (`-l`, `-poll_rate=n`), uzaktan izleme (en çok 50 bağlantı).

### 2.4 Sensör penceresi arayüzü [B]
- Sütunlar: **Sensor, Current, Minimum, Maximum, Average** (+ isteğe bağlı Profiling Time).
- Üç seviye: **Sensör grubu → Alt grup → Değer**. Grup ve alt grup okla katlanır. Katlanmış alt grubun satırında: Current = toplananların anlık ortalaması, Min/Max = toplananların çalışma süresi min/max'ı, Average = çalışma süresi ortalaması.
- Alt araç çubuğu: tablo ekle (sağa yeni sütun-tablo), tablo kaldır, uzak bağlantılar, **min/max/avg ve zamanlayıcı sıfırla**, log başlat/durdur, sensör ayarları, kaydet ve kapat. Ayrıca **çalışma süresi sayacı**.
- Çoklu seçim (Ctrl/Shift). Kısayollar: `Del` izlemeyi kapat, `Ins` aç, `Shift+Del` gizle, `F2` yeniden adlandır. Sürükle-bırak ile sıralama ("Fixed Order" kapalıyken).
- Sağ tık menüsü: Show Graph (çift tık varsayılanı), tepsiye ekle/çıkar, izlemeyi aç/kapat, yeniden adlandır, gizle, loga dahil et/çıkar, ayar sekmelerine kısayollar.
- Değişen değeri vurgulama (Current sütununda farklı arka plan), ToolTip açıklamaları.
- Grafik penceresi: ölçek min/max düzenlenebilir, anlık değer, seri/arka plan/ızgara rengi, Auto fit, Reset; denetim alanı tıklayınca gizlenir.
- Sensör ayar sekmeleri: General, Layout (gizli öğeler, Restore Original Order), Customize (etiket, renk, eşik, birim adı, ondalık, çarpan/ofset), Tray Icon, OSD, OSD (RTSS), Alerts, Logitech LCD, Gadget.

## 3. Açık kaynak ve belge araştırması

- **LibreHardwareMonitor (LHM):** C#/.NET, **MPL-2.0** (dosya düzeyinde copyleft: değiştirdiğimiz LHM dosyalarının kaynağını yayımlamak zorundayız; kendi kodumuz serbest). NuGet `LibreHardwareMonitorLib` 0.9.6 görülüyor.
- LHM eski sürümlerde **WinRing0** sürücüsünü kullanıyordu; bu sürücü bilinen bir güvenlik açığı taşıyor ve antivirüsler "HackTool" olarak işaretliyor. LHM değişiklik geçmişinde **"Swap WinRing0 to PawnIO"** ve "Use PawnIO driver directly" var. PawnIO, ham donanım erişimini doğrudan açmak yerine imzalı Pawn modülleri çalıştıran bir sürücü. **PawnIO'nun lisans koşullarını henüz doğrulamadım** — uygulama aşamasından önce kontrol edilecek.
- Tauri 2 + Rust + LHM .NET "sidecar" deseni birkaç açık projede kullanılıyor (PulseDesk, SysMonitor, SensorView, `lhm-sys`, `lhm-service`). Hepsi topluluk projesi, olgunlukları değişken.

## 4. MONIQ için sonuçlar

1. **Her iki referans da imzalı bir kernel sürücüsüne dayanıyor.** CPU sıcaklığı/voltajı, SuperIO fanları, EC ve SPD gibi verileri sürücüsüz okumak mümkün değil. Kendi sürücümüzü yazıp imzalatmak (EV sertifika + Microsoft attestation) bu projenin kapsamında gerçekçi değil → **mevcut imzalı ve güvenli bir sürücü (PawnIO) üzerinden giden LHM** en sağlam yol.
2. Sürücü gerektirmeyen kaynaklar (NVML, ADL, IGCL, D3DKMT, PDH, `NtQuerySystemInformation`, SMART IOCTL, WMI/SMBIOS) doğrudan Windows API'leriyle okunabiliyor. HWMonitor da tam olarak bunları kullanıyor.
3. Erişim katmanlarını tek tek kapatabilme (HWMonitor `USE_*`, HWiNFO erişim seçenekleri) sorunlu donanımlarda kararlılık için şart → MONIQ'te "sağlayıcı aç/kapat".
4. Yavaş/riskli sensörlere (ATA SMART, EC) ayrı polling çarpanı, okunamayan değer için "son değer + gri" ve 0 RPM fan mantığı doğrudan benimsenmeli.
5. Yetki: HWiNFO tüm uygulamayı yönetici yapıyor. Biz **yetkili işi ayrı bir servise** verip arayüzü normal kullanıcı olarak çalıştıracağız (bkz. 03).

## Kanıt kimlikleri (REA)
HWMonitor: imports `ev_073439699ff4…`, hardening `ev_a537c08729d8…`, overlay `ev_2e3c80e1185d…`, resources `ev_99ee2c0588f9…`, certificates `ev_b0ecb0afa447…`
Kurucu: imports `ev_450e2c7d8a31…`, hardening `ev_362338057042…`, overlay `ev_9293d5da5e4a…`
HWiNFO64.EXE: imports `ev_a721cb8f22d0…`, hardening `ev_8ea7a04b5c1a…`, overlay `ev_7ad94f2660f1…`

Kaynaklar: [LibreHardwareMonitor (GitHub)](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) · [NuGet LibreHardwareMonitorLib](https://www.nuget.org/packages/LibreHardwareMonitorLib) · [OpenRGB PawnIO MR](https://gitlab.com/CalcProgrammer1/OpenRGB/-/merge_requests/2833) · [PulseDesk](https://github.com/Vaggiri/Pulse-Desk) · [SensorView](https://github.com/Zektopic/sensorview) · [lhm-sys](https://docs.rs/crate/lhm-sys/0.1.0/source/README.md) · [lhm-service](https://lib.rs/crates/lhm-service)
