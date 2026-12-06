<p align="center">
  <img src="app/brand/moniq-logo.png" alt="MONIQ" width="320">
</p>

<p align="center">
  <b>Windows için donanım izleme ve sistem bilgisi aracı</b><br>
  Sıcaklık, voltaj, fan, güç, saat ve yük değerlerini canlı izleyin; işlemciden belleğe, ekran kartından monitöre kadar donanımınızın ayrıntılı dökümünü görün.
</p>

<p align="center">
  <a href="https://github.com/eren-agalar/MONIQ/releases/latest"><img alt="Son sürüm" src="https://img.shields.io/github/v/release/eren-agalar/MONIQ?label=s%C3%BCr%C3%BCm"></a>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64-0078d4">
  <a href="LICENSE"><img alt="Lisans" src="https://img.shields.io/badge/lisans-GPL--3.0--or--later-9de511"></a>
</p>

<p align="center">
  <a href="#indir-ve-kur">İndir</a> ·
  <a href="#neler-yapabilir">Özellikler</a> ·
  <a href="#ekran-görüntüleri">Ekran görüntüleri</a> ·
  <a href="#sık-sorulan-sorular">SSS</a> ·
  <a href="docs/GELISTIRICI.md">Geliştiriciler için</a>
</p>

> **English:** MONIQ is a free, open-source (GPL-3.0) hardware monitor for Windows 10/11 x64. It shows live sensors
> (temperatures, voltages, fans, power, clocks, load) and a detailed system information tree (CPU, memory SPD/XMP/EXPO,
> GPU, monitor EDID, drives, buses). Download the installer from [Releases](https://github.com/eren-agalar/MONIQ/releases/latest).
> The interface is currently Turkish/English mixed; the documentation below is in Turkish.

---

## Neler yapabilir?

MONIQ iki ekrandan oluşur. Üst çubuktaki düğmelerle ya da **Ctrl+1 / Ctrl+2** ile aralarında geçersiniz.

| | **systemMonitoring** — canlı izleme | **systemInfo** — sistem bilgisi |
|---|---|---|
| Ne gösterir | Her sensörün anlık değeri, en düşük ve en yüksek değeri | Donanımın kimlik kartı: model, özellik, sürüm, kapasite |
| Örnek | CPU sıcaklığı 62 °C (min 38, max 81), GPU fan 1450 RPM | Ryzen 7 7800X3D, 96 MB L3, DDR5-6000 XMP profili, RTX 3080 GA102 |
| Ne zaman | Oyun, render, hız aşırtma, soğutma testi | Parça tanıma, sürücü/BIOS sürümü, garanti, satış ilanı |

Bunlara ek olarak:

- **Mini Overlay** — seçtiğiniz en çok 12 sensörü ekranın köşesinde, her zaman üstte duran saydam küçük bir pencerede gösterir.
- **Compact View** — tek sütunluk dar pencere; her sensörün yanında son 60 ölçümün çizgi grafiği.
- **Tepsi simgeleri** — en çok 6 sensörün değeri doğrudan görev çubuğu bildirim alanında, renkli simge olarak.
- **Kayıt (CSV)** — Tools → Start Logging (F5) ile her ölçüm bir satır olarak dosyaya yazılır; Excel'de açılabilir.
- **Rapor** — File menüsünden izleme verisini ya da tüm sistem bilgisini düz metin olarak kaydedin.
- **5 tema**, °C / °F, Windows ile başlatma, kapatınca tepsiye küçültme.
- **Güncelleme bildirimi** — günde bir kez yeni sürüm var mı diye bakar, yalnızca haber verir; siz onaylamadan hiçbir şey indirmez.

### Dürüstlük ilkesi: sahte değer yok

MONIQ okuyamadığı bir değeri **uydurmaz, tahmin etmez**. Bir sensör yoksa listede görünmez; bir bilgi okunamadıysa
"Okunamadı" ya da "Not Available" yazar ve nedenini söyler. Bir değer ölçülmeyip hesaplandıysa (ör. ekran kartındaki
RT çekirdek sayısı) yanında **"(hesaplanan)"** yazar.

---

## Ekran görüntüleri

### Canlı izleme (systemMonitoring)
Bilgisayar → aygıt → kategori (Voltages, Temperatures, Fans, Powers, Clocks, Utilization…) → sensör ağacı.
Her satırda anlık **Value**, en düşük **Min** ve en yüksek **Max** değeri.

![Canlı izleme ekranı](docs/images/01-system-monitoring.png)

### İşlemci
İşlemci adı, kod adı, üretim süreci, soket, mikrokod sürümü, çekirdek/iş parçacığı sayısı, taban ve azami hız,
önbellek ve TLB yapısı.

![İşlemci bilgisi](docs/images/02-cpu.png)

İşlemcinin desteklediği ~200 komut seti ve özellik (SSE, AVX, AVX-512, SVM, SHA…) yeşil tik / kırmızı çarpıyla:

![İşlemci özellik bayrakları](docs/images/03-cpu-flags.png)

### Bellek (RAM)
Bellek çubuğunun üzerindeki SPD çipi doğrudan okunur: üretici, parça numarası, hız, zamanlamalar, voltajlar,
PMIC ve sıcaklık sensörü bilgisi.

![Bellek modülü ayrıntıları](docs/images/04-memory-spd.png)

Hız aşırtma profilleri: **Intel XMP 3.0** ve **AMD EXPO** profillerinin frekansı, voltajı ve zamanlamaları.

![XMP profilleri](docs/images/05-memory-xmp.png)

### Ekran kartı
GPU kod adı, PCIe bağlantısı (ör. "PCIe v4.0 x16 @ x16"), sürücü, video BIOS ve bellek bilgileri.

![Ekran kartı bilgisi](docs/images/06-gpu.png)

NVIDIA kartlarda sürücünün kendi arayüzünden (NVML) mimari, CUDA sürümü, shader sayısı, bellek veri yolu,
güç sınırları ve Resizable BAR durumu. AMD kartlarda ADL üzerinden bellek türü, bant genişliği ve video BIOS bilgisi.

![NVIDIA ayrıntıları](docs/images/07-gpu-nvml.png)

### Monitör
Monitörün kendi bildirdiği EDID verisi: model, üretim tarihi, desteklenen çözünürlük ve yenileme hızları,
fiziksel boyut, renk koordinatları ve sRGB / DCI-P3 / Adobe RGB / Rec.2020'ye göre renk gamı alanı.

![Monitör bilgisi](docs/images/08-monitor.png)

### Ayarlar
Tools → Options: tema, birimler, başlangıç ve tepsi davranışı, güncelleme denetimi, ölçüm aralığı ve hangi
sensör kaynaklarının açık olacağı.

![Ayarlar](docs/images/09-options.png)

### Mini Overlay
Oyun ya da iş sırasında köşede duran küçük pencere. Sürüklenebilir, opaklığı ayarlanabilir, istenirse fare
tıklamalarını alttaki pencereye geçirir.

<p align="center"><img src="docs/images/10-overlay.png" alt="Mini Overlay" width="300"></p>

---

## İndir ve kur

1. [**Releases**](https://github.com/eren-agalar/MONIQ/releases/latest) sayfasından `MONIQ_<sürüm>_x64-setup.exe` dosyasını indirin.
2. Çalıştırın. Kurulum yönetici izni ister (MONIQ, sensörleri okuyan arka plan servisini kurar).
3. Kurulum bitince MONIQ'yu Başlat menüsünden açın.

> **"Windows bilgisayarınızı korudu" uyarısı:** Kurucu henüz bir kod imzalama sertifikasıyla imzalı değil; bu yüzden
> SmartScreen uyarı gösterebilir. **Ek bilgi → Yine de çalıştır** ile devam edebilirsiniz. Şüpheniz varsa kurucuyu
> kaynak koddan kendiniz derleyebilirsiniz ([Geliştiriciler için](docs/GELISTIRICI.md)).

### Sistem gereksinimleri

| | Gerekli mi? | Ne için? |
|---|---|---|
| Windows 10 / 11, 64 bit | **Evet** | — |
| [.NET 8 çalışma zamanı (x64)](https://dotnet.microsoft.com/download/dotnet/8.0) | Önerilir | CPU sıcaklık/voltaj/güç, anakart (fan, voltaj) ve RAM sıcaklığı |
| [PawnIO sürücüsü](https://github.com/namazso/PawnIO) | Önerilir | Yukarıdakilerle aynı: düşük seviyeli donanım erişimi |

.NET 8 ya da PawnIO yoksa kurucu bunu söyler ve resmi indirme adresini gösterir; MONIQ bunları **kendisi kurmaz**.
Eksik olduklarında da MONIQ çalışır: ekran kartı, disk, ağ, bellek kullanımı ve işlemci yükü yine görünür, yalnızca
yukarıdaki sensörler listede yer almaz.

### Güncelleme

MONIQ günde bir kez GitHub'daki son sürüme bakar. Yeni sürüm varsa alt çubukta **"⬆ x.y.z mevcut"** düğmesi çıkar;
tıklayınca sürüm notlarını görür, **İndir ve kur** derseniz güncellenir. İsterseniz **Help → Güncellemeleri denetle…**
ile elle de bakabilir, Tools → Options → Genel'den otomatik denetimi kapatabilirsiniz.
Güncelleme paketleri imzalıdır; imzası tutmayan paket kurulmaz.

### Kaldırma

Windows Ayarlar → Uygulamalar → MONIQ → Kaldır. Servis durdurulup silinir, loglar temizlenir. "Uygulama verisini sil"
seçilirse ayarlar da silinir.

---

## Gizlilik ve güvenlik

- **İnternet bağlantısı yalnızca iki iş için kullanılır,** ikisi de ayarlardan kapatılabilir:
  - Günde bir kez güncelleme denetimi (`github.com`) — varsayılan **açık**.
  - Ayda bir GPU kod adı veri tabanı güncellemesi ([pci-ids.ucw.cz](https://pci-ids.ucw.cz)) — varsayılan **kapalı**
    (kapalıyken kurulumla gelen kopya kullanılır).
- Hiçbir veri, kimlik ya da kullanım istatistiği gönderilmez.
- Servis ağ portu açmaz; arayüzle yalnızca bu bilgisayardaki bir named pipe üzerinden konuşur, uzak bağlantıları reddeder.
- Donanıma yalnızca **okuma** amaçlı erişilir. RAM'in SPD çipi okunurken güvensiz yazma işlemi yapılmaz.

---

## Sık sorulan sorular

**CPU sıcaklığım / fan hızlarım görünmüyor.**
Bu sensörler .NET 8 çalışma zamanı ve PawnIO sürücüsü ister (yukarıdaki tablo). İkisi kuruluysa Tools → Options →
Servis sekmesinde ilgili kaynağın açık olduğunu kontrol edin.

**Bazı değerler "Not Available" ya da "Okunamadı" yazıyor.**
O bilginin bu donanımda açık ve güvenli bir kaynağı yok ya da okuma için izin gerekmiş demektir. MONIQ böyle durumlarda
tahmini bir değer göstermek yerine durumu açıkça yazar.

**Bir değerin yanında "(hesaplanan)" var, ne demek?**
O değer donanımdan okunmadı; okunan başka değerlerden (ör. SM sayısından) üreticinin yayımladığı mimari yapıya göre
hesaplandı.

**Oyunun üstünde overlay görünmüyor.**
Mini Overlay, tam ekran (exclusive fullscreen) oyunların üstüne çizemez. Oyunu "Kenarlıksız pencere" (borderless) kipine alın.

**Arka planda ne kadar kaynak kullanıyor?**
Geliştirme makinesinde 1 sn aralıkla ölçülen: servis ~%0,03 CPU ve ~28 MB, arayüz ~%0,06 CPU ve ~95 MB bellek
(LHM köprüsü bu ölçüme dahil değil). Ölçüm aralığını Tools → Options → Servis'ten
250 ms ile 10 sn arasında değiştirebilirsiniz.

**Hangi donanımlarda denendi?**
Geliştirme makinesi: AMD Ryzen 7 7800X3D, Gigabyte B650, DDR5, NVIDIA RTX 3080, NVMe diskler. Farklı donanımlarda
bazı sensörler eksik ya da farklı adlı olabilir; [Issues](https://github.com/eren-agalar/MONIQ/issues) üzerinden
bildirmeniz çok yardımcı olur (mümkünse File → Save System Information raporunu ekleyin).

---

## Bilinen sınırlamalar

- Bazı ölçümlerin (ör. AMD işlemcide ayrıntılı SoC voltajları, RAM PMIC güç değerleri, NVIDIA güç rayı akımları) bu
  sürümde açık ve güvenli bir okuma yolu yok; bu yüzden gösterilmez. Ayrıntılı liste: [docs/GELISTIRICI.md](docs/GELISTIRICI.md#bilinen-sınırlamalar).
- DDR4 bellek çözümleyicisi ve SATA S.M.A.R.T. okuması gerçek donanımda henüz denenmedi.
- Henüz yok: grafik penceresi, eşik uyarıları.

## Kaynaktan derleme

Rust 1.85+, Node.js, .NET 8 SDK ve Tauri CLI gerekir. Adımlar, mimari, test ve kurucu üretimi için:
[docs/GELISTIRICI.md](docs/GELISTIRICI.md).

## Lisans

MONIQ, **GNU GPL sürüm 3 ya da sonrası** (`GPL-3.0-or-later`) ile dağıtılan özgür yazılımdır — bkz. [LICENSE](LICENSE).
Kullanılan üçüncü taraf bileşenler (LibreHardwareMonitorLib, Tauri, React ve diğerleri) kendi lisanslarıyla dağıtılır:
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Ürün ve marka adları (AMD, Intel, NVIDIA, Windows vb.) sahiplerine aittir ve yalnızca donanımı tanımlamak için kullanılır.
