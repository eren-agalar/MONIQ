<p align="center">
  <img src="docs/images/00-banner.png" alt="MONIQ — hardware monitoring and system information for Windows" width="100%">
</p>

<p align="center">
  <a href="https://github.com/eren-agalar/MONIQ/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/eren-agalar/MONIQ?label=release&color=9de511"></a>
  <a href="https://github.com/eren-agalar/MONIQ/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/eren-agalar/MONIQ/total?label=downloads"></a>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-0078d4">
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue"></a>
  <img alt="Built with" src="https://img.shields.io/badge/built%20with-Rust%20%C2%B7%20Tauri%20%C2%B7%20React-orange">
</p>

<p align="center">
  <a href="https://github.com/eren-agalar/MONIQ/releases/latest"><b>⬇ Download for Windows</b></a>
  &nbsp;·&nbsp; <a href="#features">Features</a>
  &nbsp;·&nbsp; <a href="#screenshots">Screenshots</a>
  &nbsp;·&nbsp; <a href="#installation">Installation</a>
  &nbsp;·&nbsp; <a href="#faq">FAQ</a>
  &nbsp;·&nbsp; <a href="#türkçe">🇹🇷 Türkçe</a>
</p>

---

**MONIQ** is a free and open-source hardware monitor for Windows. It shows live temperatures, voltages, fan speeds,
power, clocks and load for your CPU, GPU, motherboard, memory and drives — and gives you a detailed hardware
inventory, from CPU feature flags and DDR5 XMP/EXPO profiles to your GPU's code name and your monitor's color gamut.

## Features

MONIQ has two main screens. Switch with the buttons in the top bar or with **Ctrl+1 / Ctrl+2**.

| | **systemMonitoring** — live sensors | **systemInfo** — hardware details |
|---|---|---|
| **What it shows** | Current, minimum and maximum value of every sensor | The identity card of your hardware: model, features, versions, capacities |
| **Example** | CPU 62 °C (min 38, max 81), GPU fan 1450 RPM | Ryzen 7 7800X3D, 96 MB L3, DDR5-6000 XMP profile, RTX 3080 (GA102) |
| **Use it for** | Gaming, rendering, overclocking, cooling tests | Identifying parts, driver/BIOS versions, support requests, selling a PC |

**Also included**

- 🪟 **Mini Overlay** — up to 12 sensors in a small transparent window that stays on top; optional click-through.
- 📈 **Compact View** — a narrow single-column window with a sparkline of the last 60 readings next to each value.
- 🔔 **Tray icons** — show up to 6 sensor values directly in the Windows notification area.
- 💾 **Logging** — Tools → Start Logging (F5) writes every reading to a CSV file (opens in Excel).
- 📝 **Reports** — save monitoring data or the full system information as a plain-text report.
- 🎨 **5 themes**, °C / °F, start with Windows, minimize to tray.
- ⬆ **Update notifications** — checks GitHub once a day and only tells you; nothing is downloaded without your OK.

**What systemInfo covers**

| Area | Details |
|---|---|
| **CPU** | Name, code name, process node, socket, microcode, cores/threads, base & boost clocks, caches & TLBs, ~200 CPUID feature flags |
| **Motherboard** | Manufacturer, model, BIOS version and date, UEFI/boot mode, expansion slots, TPM version and firmware |
| **Memory** | Read directly from the module's SPD chip: manufacturer, part number, timings, voltages, PMIC & SPD hub, **Intel XMP 3.0** and **AMD EXPO** profiles |
| **GPU** | Code name, PCIe link, driver, video BIOS; NVIDIA via NVML (architecture, CUDA, shaders, memory bus, power limits, Resizable BAR); AMD via ADL (memory type, bandwidth, VBIOS) |
| **Monitor** | EDID: model, manufacture date, supported modes, physical size, chromaticity and gamut area vs. sRGB / DCI-P3 / Adobe RGB / Rec.2020 |
| **Drives** | Model, firmware, interface, capacity, NVMe health (temperatures, wear, data written, power-on hours, errors) |
| **Other** | PCI bus tree, USB devices, audio devices and codecs, network adapters, ports |

### No fake numbers

MONIQ never invents or guesses a value. If a sensor is not available, it simply isn't listed; if a piece of
information cannot be read, MONIQ says **"Not Available"** / **"Okunamadı"** and explains why. Values that are
calculated rather than read (for example RT core count derived from the SM count) are marked **"(hesaplanan)"** (calculated).

## Screenshots

### Live monitoring
A tree of computer → device → category (Voltages, Temperatures, Fans, Powers, Clocks, Utilization…) → sensor,
with current, minimum and maximum values.

<p align="center"><img src="docs/images/01-system-monitoring.png" alt="Live monitoring" width="520"></p>

### Themes
<p align="center"><img src="docs/images/13-themes.png" alt="Five themes" width="100%"></p>

### Compact View & Mini Overlay
<p align="center"><img src="docs/images/10-overlay-compact.png" alt="Compact View and Mini Overlay" width="100%"></p>

### CPU
<table>
<tr>
<td width="50%"><img src="docs/images/02-cpu.png" alt="CPU details"><br><sub>Name, code name, socket, clocks, cache and TLB layout</sub></td>
<td width="50%"><img src="docs/images/03-cpu-flags.png" alt="CPU feature flags"><br><sub>~200 instruction set and feature flags (SSE, AVX, AVX-512, SVM, SHA…)</sub></td>
</tr>
</table>

### Memory (RAM)
<table>
<tr>
<td width="50%"><img src="docs/images/04-memory-spd.png" alt="Memory SPD"><br><sub>SPD: manufacturer, timings, voltages, PMIC and thermal sensor</sub></td>
<td width="50%"><img src="docs/images/05-memory-xmp.png" alt="XMP profiles"><br><sub>Intel XMP 3.0 and AMD EXPO overclocking profiles</sub></td>
</tr>
</table>

### Graphics card
<table>
<tr>
<td width="50%"><img src="docs/images/06-gpu.png" alt="GPU details"><br><sub>Code name, PCIe link, driver, video BIOS</sub></td>
<td width="50%"><img src="docs/images/07-gpu-nvml.png" alt="NVIDIA details"><br><sub>NVIDIA: architecture, CUDA, shaders, power limits, Resizable BAR</sub></td>
</tr>
</table>

### Motherboard, drives and monitor
<table>
<tr>
<td width="50%"><img src="docs/images/11-motherboard.png" alt="Motherboard"><br><sub>Motherboard, BIOS, slots and TPM</sub></td>
<td width="50%"><img src="docs/images/12-drive.png" alt="NVMe drive"><br><sub>NVMe health: temperature, wear, data written, power-on hours</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/08-monitor.png" alt="Monitor"><br><sub>Monitor EDID: modes, size, color gamut</sub></td>
<td width="50%"><img src="docs/images/09-options.png" alt="Options"><br><sub>Options: theme, units, startup, tray, updates, sensor sources</sub></td>
</tr>
</table>

## Installation

1. Download **`MONIQ_<version>_x64-setup.exe`** from [Releases](https://github.com/eren-agalar/MONIQ/releases/latest).
2. Run it. The installer asks for administrator rights because it installs the background service that reads the sensors.
3. Start MONIQ from the Start menu.

> [!NOTE]
> The installer is not yet signed with a code-signing certificate, so Windows SmartScreen may show
> *"Windows protected your PC"*. Click **More info → Run anyway**. If you prefer, you can build it yourself from
> source (see [Building from source](#building-from-source)).

### Requirements

| | Required? | Needed for |
|---|---|---|
| Windows 10 / 11, 64-bit | **Yes** | — |
| [.NET 8 Runtime (x64)](https://dotnet.microsoft.com/download/dotnet/8.0) | Recommended | CPU temperature/voltage/power, motherboard fans & voltages, RAM temperature |
| [PawnIO driver](https://github.com/namazso/PawnIO) | Recommended | Same as above (low-level hardware access) |

If .NET 8 or PawnIO is missing, the installer tells you and shows the official download page — MONIQ does **not**
install them itself. MONIQ still works without them: GPU, drives, network, memory usage and CPU load are shown;
only the sensors listed above are missing.

### Updates

Once a day MONIQ checks GitHub for a new version. If one is available, a **"⬆ x.y.z mevcut"** (available) button appears in
the status bar; click it to read the release notes and choose **İndir ve kur** (download and install). You can also
check manually via **Help → Güncellemeleri denetle…**, or turn the daily check off in **Tools → Options → Genel**.
Update packages are signed; a package with a wrong signature is never installed.

### Uninstall

Windows Settings → Apps → MONIQ → Uninstall. The service is stopped and removed and logs are deleted. Choose
"delete application data" to remove your settings as well.

## Privacy & security

- MONIQ uses the internet for only two things, and both can be turned off:
  - a daily update check (`github.com`) — **on** by default;
  - a monthly refresh of the GPU code-name database ([pci-ids.ucw.cz](https://pci-ids.ucw.cz)) — **off** by default
    (the copy shipped with the installer is used instead).
- No telemetry, no usage statistics, no personal data is ever sent.
- The service opens no network port. It talks to the app only through a local named pipe and rejects remote clients.
- Hardware is accessed **read-only**. No unsafe write is ever made while reading the RAM's SPD chip.

## FAQ

**I don't see my CPU temperature / fan speeds.**
These sensors need the .NET 8 Runtime and the PawnIO driver (see [Requirements](#requirements)). If both are
installed, check that the source is enabled in **Tools → Options → Servis**.

**Some values say "Not Available".**
There is no documented and safe way to read that value on this hardware, or it needs a permission MONIQ doesn't
have. MONIQ shows that clearly instead of displaying an estimate.

**The overlay doesn't appear over my game.**
The Mini Overlay cannot draw over *exclusive fullscreen* games. Switch the game to *borderless window* mode.

**How much does it use in the background?**
Measured on the development PC at a 1-second interval: service ≈ 0.03 % CPU and ≈ 28 MB, app ≈ 0.06 % CPU and
≈ 95 MB (the LHM bridge was not part of this measurement). The interval can be set from 250 ms to 10 s in
**Tools → Options → Servis**.

**Which hardware has it been tested on?**
AMD Ryzen 7 7800X3D, Gigabyte B650, DDR5, NVIDIA RTX 3080, NVMe drives. On other hardware some sensors may be
missing or named differently — please open an [issue](https://github.com/eren-agalar/MONIQ/issues) and, if
possible, attach the report from **File → Save System Information**.

## Known limitations

- Some readings (e.g. detailed AMD SoC voltages, RAM PMIC power, NVIDIA power-rail currents) have no documented,
  safe source yet and are not shown. Full list: [docs/GELISTIRICI.md](docs/GELISTIRICI.md#bilinen-sınırlamalar).
- The DDR4 SPD decoder and SATA S.M.A.R.T. have not been tested on real hardware yet.
- The interface currently mixes English and Turkish labels.
- Not yet available: graph window, threshold alerts.

## Building from source

Requires Rust 1.85+, Node.js, the .NET 8 SDK and the Tauri CLI. Build steps, architecture, tests and installer
creation are described in [docs/GELISTIRICI.md](docs/GELISTIRICI.md) (Turkish).

## License

MONIQ is free software licensed under the **GNU GPL version 3 or later** (`GPL-3.0-or-later`) — see [LICENSE](LICENSE).
Third-party components (LibreHardwareMonitorLib, Tauri, React and others) are distributed under their own
licenses: [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Product and brand names (AMD, Intel, NVIDIA, Windows, etc.) belong to their respective owners and are used only to
identify hardware.

---

<a id="türkçe"></a>

# 🇹🇷 Türkçe

**MONIQ**, Windows için ücretsiz ve açık kaynaklı bir donanım izleme aracıdır. İşlemci, ekran kartı, anakart,
bellek ve disklerin sıcaklık, voltaj, fan, güç, saat ve yük değerlerini canlı gösterir; işlemci özellik
bayraklarından DDR5 XMP/EXPO profillerine, ekran kartının kod adından monitörün renk gamına kadar ayrıntılı bir
donanım dökümü sunar. Ekran görüntüleri yukarıdaki [Screenshots](#screenshots) bölümündedir.

## Özellikler

İki ana ekran vardır; üst çubuktaki düğmelerle ya da **Ctrl+1 / Ctrl+2** ile geçilir.

| | **systemMonitoring** — canlı izleme | **systemInfo** — sistem bilgisi |
|---|---|---|
| **Ne gösterir** | Her sensörün anlık, en düşük ve en yüksek değeri | Donanımın kimlik kartı: model, özellik, sürüm, kapasite |
| **Örnek** | CPU 62 °C (min 38, max 81), GPU fanı 1450 RPM | Ryzen 7 7800X3D, 96 MB L3, DDR5-6000 XMP profili, RTX 3080 (GA102) |
| **Ne zaman** | Oyun, render, hız aşırtma, soğutma testi | Parça tanıma, sürücü/BIOS sürümü, destek talebi, PC satışı |

- 🪟 **Mini Overlay** — en çok 12 sensör, her zaman üstte duran saydam küçük pencerede; istenirse tıklamaları alttaki pencereye geçirir.
- 📈 **Compact View** — tek sütunluk dar pencere; her değerin yanında son 60 ölçümün çizgi grafiği.
- 🔔 **Tepsi simgeleri** — en çok 6 sensörün değeri görev çubuğunun bildirim alanında.
- 💾 **Kayıt** — Tools → Start Logging (F5) her ölçümü CSV dosyasına yazar (Excel'de açılır).
- 📝 **Rapor** — izleme verisini ya da tüm sistem bilgisini düz metin olarak kaydedin.
- 🎨 **5 tema**, °C / °F, Windows ile başlatma, kapatınca tepsiye küçültme.
- ⬆ **Güncelleme bildirimi** — günde bir kez GitHub'a bakar, yalnızca haber verir; onayınız olmadan hiçbir şey indirmez.

**systemInfo'da neler var:** işlemci (kod adı, soket, mikrokod, önbellek/TLB, ~200 özellik bayrağı), anakart
(BIOS, yuvalar, TPM), bellek (SPD çipinden üretici, zamanlamalar, voltajlar, PMIC, **XMP 3.0** ve **EXPO**
profilleri), ekran kartı (kod adı, PCIe bağlantısı, sürücü, video BIOS; NVIDIA'da NVML, AMD'de ADL ayrıntıları),
monitör (EDID, desteklenen modlar, renk gamı), diskler (NVMe sağlığı: sıcaklık, aşınma, yazılan veri, çalışma
saati), PCI veri yolu, USB, ses ve ağ aygıtları.

**Sahte değer yok:** MONIQ okuyamadığı bir değeri uydurmaz. Sensör yoksa listede görünmez; bilgi okunamadıysa
"Not Available" / "Okunamadı" yazar ve nedenini söyler. Hesaplanan değerlerin yanında **"(hesaplanan)"** yazar.

## Kurulum

1. [Releases](https://github.com/eren-agalar/MONIQ/releases/latest) sayfasından **`MONIQ_<sürüm>_x64-setup.exe`** dosyasını indirin.
2. Çalıştırın. Sensörleri okuyan arka plan servisini kurduğu için yönetici izni ister.
3. MONIQ'yu Başlat menüsünden açın.

> [!NOTE]
> Kurucu henüz kod imzalama sertifikasıyla imzalı değil; Windows SmartScreen *"Windows bilgisayarınızı korudu"*
> uyarısı gösterebilir. **Ek bilgi → Yine de çalıştır** ile devam edin ya da kaynak koddan kendiniz derleyin.

**Gereksinimler:** Windows 10/11 64 bit (zorunlu). CPU sıcaklık/voltaj/güç, anakart fan ve voltajları ile RAM
sıcaklığı için [.NET 8 çalışma zamanı (x64)](https://dotnet.microsoft.com/download/dotnet/8.0) ve
[PawnIO sürücüsü](https://github.com/namazso/PawnIO) önerilir. Eksiklerse kurucu resmi indirme adresini gösterir;
MONIQ bunları kendisi kurmaz ve onlar olmadan da çalışır (yalnızca bu sensörler görünmez).

**Güncelleme:** Günde bir kez yeni sürüme bakılır; varsa alt çubukta **"⬆ x.y.z mevcut"** düğmesi çıkar, sürüm
notlarını okuyup **İndir ve kur** diyebilirsiniz. **Help → Güncellemeleri denetle…** ile elle bakılabilir;
otomatik denetim **Tools → Options → Genel**'den kapatılabilir. Paketler imzalıdır; imzası tutmayan paket kurulmaz.

**Kaldırma:** Ayarlar → Uygulamalar → MONIQ → Kaldır. Servis ve loglar silinir; "uygulama verisini sil" seçilirse ayarlar da silinir.

## Gizlilik ve güvenlik

- İnternet yalnızca iki iş için kullanılır, ikisi de kapatılabilir: günlük güncelleme denetimi (`github.com`, varsayılan
  **açık**) ve aylık GPU kod adı veri tabanı güncellemesi ([pci-ids.ucw.cz](https://pci-ids.ucw.cz), varsayılan **kapalı**).
- Telemetri, kullanım istatistiği ya da kişisel veri gönderilmez.
- Servis ağ portu açmaz; arayüzle yalnızca yerel named pipe üzerinden konuşur, uzak bağlantıları reddeder.
- Donanıma yalnızca **okuma** amaçlı erişilir; RAM SPD çipi okunurken güvensiz yazma yapılmaz.

## Sık sorulan sorular

**CPU sıcaklığı / fan hızları görünmüyor.** .NET 8 ve PawnIO gerekir. İkisi kuruluysa Tools → Options → Servis'te kaynağın açık olduğunu kontrol edin.

**Bazı değerler "Not Available" yazıyor.** O değerin bu donanımda belgelenmiş ve güvenli bir okuma yolu yok ya da izin gerekiyor; MONIQ tahmin göstermek yerine durumu açıkça yazar.

**Overlay oyunun üstünde görünmüyor.** Tam ekran (exclusive) oyunların üstüne çizilemez; oyunu kenarlıksız pencere (borderless) kipine alın.

**Arka planda ne kadar kaynak kullanıyor?** Geliştirme makinesinde 1 sn aralıkla: servis ~%0,03 CPU ve ~28 MB, arayüz ~%0,06 CPU ve ~95 MB (LHM köprüsü bu ölçüme dahil değil). Aralık 250 ms ile 10 sn arasında ayarlanabilir.

**Hangi donanımlarda denendi?** Ryzen 7 7800X3D, Gigabyte B650, DDR5, RTX 3080, NVMe diskler. Başka donanımlarda sorun görürseniz [Issues](https://github.com/eren-agalar/MONIQ/issues) üzerinden, mümkünse File → Save System Information raporuyla bildirin.

## Bilinen sınırlamalar

- Bazı ölçümlerin (ör. AMD ayrıntılı SoC voltajları, RAM PMIC güç değerleri, NVIDIA güç rayı akımları) belgelenmiş ve güvenli bir kaynağı yok, gösterilmez. Ayrıntılı liste: [docs/GELISTIRICI.md](docs/GELISTIRICI.md#bilinen-sınırlamalar).
- DDR4 SPD çözümleyicisi ve SATA S.M.A.R.T. gerçek donanımda henüz denenmedi.
- Henüz yok: grafik penceresi, eşik uyarıları.

## Kaynaktan derleme ve lisans

Derleme, mimari ve testler: [docs/GELISTIRICI.md](docs/GELISTIRICI.md). MONIQ **GPL-3.0-or-later** ile dağıtılır
([LICENSE](LICENSE)); üçüncü taraf bileşenler kendi lisanslarıyla: [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
