# Bekleyen systemInfo ekleri

Durum: **uygulandı (2026-12-06)**, aşağıda "Uygulama sonucu" bölümüne bakın. Liste, referansla karşılaştırma kaydı olarak duruyor.
Kaynak: kullanıcının 2026-12-06'da gönderdiği referans görünüm ekran görüntüleri (bellek modülü sayfası).
Karşılaştırılan: `moniq-probe --sysinfo` çıktısındaki "DIMM 1: 16 GB DDR5 6000 Series" düğümü.

## Bellek modülü (DDR5, SPD)

Aşağıdakilerin hepsi zaten okunan 1024 baytlık SPD dökümünden (önbellekte) çözülebilir; ek SMBus erişimi gerekmez.
PMIC bilgileri de SPD'deki modül tanım alanından gelir, PMIC'in kendisi okunmaz. Bayt konumları uygulamadan önce
JEDEC JESD400-5 (DDR5 SPD), Intel XMP 3.0 ve AMD EXPO belgelerinden doğrulanmalı.

### Genel modül bilgileri (eksik ya da farklı biçimde olanlar)
- Bellek hızı satırı: "3000.0 MHz (DDR5-6000 / PC5-48000)": saat, DDR5 adı ve PC5 modül adı birlikte.
- Modül seri numarası: onaltılık değerin yanında ondalık karşılığı (referans: "1964185874 (12191375)").
- Modül revizyonu "0.0" biçiminde (bizde "0x00").
- Modül üretim yeri (bizde yok).
- DRAM stepping: "4.8" biçimi (bizde "0x48"). Referans "H-Die" adını da veriyor; bu üreticiye özgü tablo ister,
  kaynak bulunamazsa ad gösterilmez, yalnızca sayı.

### Modül özellikleri
- Rank Mix (simetrik / asimetrik).
- Satır adres bitleri (16), sütun adres bitleri (10).
- Modül yoğunluğu (8192 Mb), Dies Per Package (1).
- Banka grup sayısı ve grup başına banka ayrı satırlar (bizde tek satır "8 / 2").
- Modül cihaz genişliği (x4), DIMM başına kanal (x2), birincil veri yolu genişliği (x32), veri yolu uzantısı (Hiçbiri).
- VDD / VDDQ / VPP için Nominal, Çalıştırılabilir (operable), Dayanıklı (endurant) değerleri (bizde yalnızca nominal).
- Destek bayrakları: Wide Temperature Sense, Bounded Fault, BL32, Non-Standard Core Timings (desteklenmiyor / destekleniyor).

### JEDEC zamanlamaları
- tCKAVGmax (1.00000 ns); tCKAVGmin'in ns + MHz biçimi ("0.41600 ns (2400 MHz)").
- Düşük hızlardaki destekli zamanlamalar: 2400 / 1800 / 1600 MHz için CL-tRCD-tRP-tRAS (bizde yalnızca en yüksek hız).
- Ek DDR5 zamanlamaları: tRFC1dlr, tRFC2dlr, tRFCsbdlr, tRRD_L, tCCD_L, tCCD_L_WR, tCCD_L_WR2 (ikinci yazma RMW değil),
  tFAW, tCCD_L_WTR, tCCD_S_WTR, tRTP. Bu modülde hepsi 0.000 ns.
- tRFC1 / tRFC2 / tRFCsb ayrı satırlar (bizde tek satır).

### SPD hub, PMIC ve termal sensörler (SPD modül ortak alanı)
- SPD hub: üretici (IDT), tür (SPD5118), stepping (2.0).
- PMIC0: var/yok, üretici (IDT), cihaz türü (PMIC5100), stepping (1.0), tür (Small PMIC, Low Current), Secure Mode (devre dışı).
  PMIC1/PMIC2 alanları da varsa aynı biçimde.
- Termal sensör 0 / 1: var/yok.
- DRAM sıcaklık derecesi (Normal (NT): 0-85 °C).
- Isı yayıcı, Vin_bulk Fuse, Vin_bulk TVS, Vin_mgmt TVS: var/yok.
- Modül nominal yüksekliği (31-32 mm), azami kalınlık ön (1-2 mm) / arka (<= 1 mm).

### Intel XMP 3.0 (bizde yalnızca "Var")
- Başlık: XMP sürümü (3.0), revizyon (1.2), PMIC sayısı, XMP(OC) PMIC, PMIC OC, PMIC voltaj adımı (5 mV), OC Global Reset.
- Her profil (Enthusiast/Certified, Extreme, kullanıcı profilleri; etkin/devre dışı):
  profil adı, önerilen kanal yapılandırması (1 DIMM per Channel), VDD / VPP / VDDQ / bellek denetleyicisi voltajları,
  tCKAVGmin (ns + MHz), destekli CL'ler, tAA, tRCD, tRP, tRAS, tRC, tRFC1, tRFC2, tRFCsb, tWR,
  düşük hızlardaki destekli zamanlamalar, komut hızı modu, gerçek zamanlı frekans OC, Intel Dynamic Memory Boost.

### AMD EXPO (bizde yalnızca "Var")
- Başlık: EXPO sürümü (0.9), PMIC voltaj adımı (5 mV).
- Profile 0 / Profile 1: DIMMs per Channel, VDD / VDDQ / VPP, tCKAVGmin (ns + MHz), tAA, tRCD, tRP, tRAS, tRC,
  tRFC1, tRFC2, tRFCsb, tWR, destekli modül zamanlamaları (ör. 3000 / 2800 / 2200 MHz için CL-tRCD-tRP-tRAS).

### Kontrol edilecek tutarsızlıklar
- Bizde "SPD Revision 0.9" görünüyor; referans genel bölümde SPD revizyonu göstermiyor, EXPO sürümü 0.9.
  Bayt 1'in doğru okunduğu doğrulanmalı.
- Bizde JEDEC tWR 29.952 ns; referans profillerde 30.000 ns. Yuvarlama ya da ince düzeltme (fine) baytı denetlenmeli.

## Ekran kartı (Video Adapter)

Kaynak: kullanıcının 2026-12-06 ekran görüntüleri (NVIDIA GeForce RTX 3080 ve AMD Radeon iGPU sayfaları).
Eksikler: çip kod adı, revizyon, PCIe satırı biçimi, sürücü sürümü (621.14), VBIOS biçimi (94.02.42.40.2F), shader sayısı,
bellek boyutu / veri yolu genişliği / türü / üreticisi, azami saatler, güç sınırları, Resizable BAR, AMD Radeon yazılım sürümü,
konum yolu, RAMDAC, ROP/TMU/RT/Tensor sayıları, GOP sürümü.

## Monitör

Kaynak: aynı tarihli GB-2728FF ve S27C31x sayfaları. Eksikler: azami boyutun dikey/yatay ayrı satırları, DPMS modları,
sRGB varsayılan, tercih edilen zamanlama, sürekli frekans / GTF, DFP 1.x, kromatiklik koordinatları ve renk gamı
(sRGB 102.739, AdobeRGB 76.162, DCI-P3 75.736, NTSC 72.768, BT.2020 54.336), ayrıntılı modların piksel saati ve görüntü boyutu.

## Uygulama sonucu (2026-12-06)

- **RAM** (`sysinfo/spd.rs`): genel, özellik, JEDEC, bileşen (hub/PMIC/TS, boyutlar), XMP 3.0 ve EXPO bölümleri eklendi.
  Bayt yerleşimi gerçek modül dökümü (fikstür) ve referans değerleriyle doğrulandı; XMP/EXPO blok CRC'leri tutuyor.
  Testler: `ddr5_gercek_modul`, `xmp_ve_expo_profilleri`, `bozuk_xmp_profili_gosterilmez`.
  - `Bayt 1` = 0x09 okunuyor; SPD revizyonu satırı olduğu gibi bırakıldı.
  - JEDEC tWR bu modülde gerçekten 29952 ps; profillerdeki 30000 ps ayrı alan. Yuvarlama sorunu değil.
  - Düşük hız satırları sabit 2800/2400/2000/1600 MHz basamaklarında; referans aracın hangi hızları seçtiği bilinmiyor
    (ör. 1800 / 2200 gösteriyor). Değerler aynı formülle hesaplanır.
- **Ekran kartı** (`collect.rs` `video`, `gpu_nvml::static_info`, `win::driver_text`): revizyon, PCIe satırı, konum yolu,
  "Driver Hardware Information" ve "NVIDIA (NVML)" bölümleri. Resizable BAR satırı BAR1 boyutundan çıkarılan bir yorumdur.
- **Monitör** (`edid.rs`): özellik baytı, kromatiklik, gam alanı oranı (referansla birebir; test `renk_gami_referansla_ayni`),
  ayrıntılı zamanlamalar.

### İkinci tur (2026-12-06, kullanıcı "hepsine başla")
- GPU kod adı ve model: pci.ids alt kümesi `crates/moniq-core/data/pci-gpu.ids` (`tools/gen-pci-gpu.py`, sürüm 2026.12.04).
- NVIDIA: `nvmlDeviceGetArchitecture` ile mimari; SM/Tensor/RT/TMU, TU10x/GA10x/AD10x için SM yapısından hesaplanır
  ve "(hesaplanan)" diye işaretlenir (test `nvidia_birim_hesabi`: RTX 3080 → 68 / 272 / 68 / 272).
- AMD: ADL (`sysinfo/adl.rs`): bellek türü, boyutu, bant genişliği, VBIOS parça no / sürüm / tarih; bellek üreticisi
  sürücü bildirirse. ADL satıcı kimliğini ondalık (1002) verir.
- RAM: bayt 235 veri yolu uzantısı satırı (memtest86+ `spd.c` ile aynı alan).

### Neden hâlâ eksik (ikinci turdan sonra)
- JEDEC DDR5 bayrakları (Wide Temperature Sense, Bounded Fault, BL32, Non-Standard Core Timings), DRAM sıcaklık derecesi,
  ısı yayıcı, Vin_bulk / Vin_mgmt, PMIC tipi (Small / Low Current) ve Secure Mode: bu modülde ilgili bitlerin hepsi
  "desteklenmiyor / yok" durumunda, yani ekran görüntüsünden bit konumu çıkarılamaz. Açık kaynaklarda (memtest86+ spd.c,
  coreboot) bu baytlar çözülmüyor; i2c-tools decode-dimms indirilemedi (403). Kesin konumlar JESD400-5'te
  (JEDEC sitesinden ücretsiz üyelikle indirilebilir). Belge gelince eklenebilir.
- XMP 3.0 başlık ekleri (PMIC sayısı, PMIC OC, voltaj adımı, OC Global Reset), profil kanal yapılandırması, komut hızı,
  gerçek zamanlı OC, Dynamic Memory Boost; EXPO DIMM/kanal ve voltaj adımı: Intel XMP 3.0 belgesi herkese açık değil,
  değerlerin çoğu sıfır olduğundan tek modülle eşlenemez.
- ROP: SM'den değil GPC yapısından gelir; NVML vermez.
- NVIDIA bellek türü/üreticisi, GOP sürümü: belgelenmiş API yok; doğrudan GPU register okuması gerekir (yapılmaz).
- "H-Die" adı: üreticiye özgü tablo; açık kaynak bulunamadı.

### Kaynağı olmadığı için yapılmayanlar (ilk tur)
- RAM: Wide Temperature Sense / Bounded Fault / BL32 / Non-Standard Core Timings bayrakları, DRAM sıcaklık derecesi,
  ısı yayıcı, Vin_bulk / Vin_mgmt, PMIC Secure Mode, XMP PMIC yetenek baytları, profil adları (kullanıcı adı), kanal
  yapılandırması, komut hızı, Dynamic Memory Boost, "H-Die" adı, modül cihaz genişliği x4 satırı. Bu alanların bayt anlamı
  elimizdeki belgelerle doğrulanamadı; yanlış değer göstermemek için eklenmedi.
- Ekran kartı: çip kod adı (GA102 vb.; pci.ids gibi bir veri tabanı gerekir), ROP/TMU/RT/Tensor sayıları, bellek türü ve
  üreticisi, GOP sürümü, ASIC bilgisi, BIOS proje adı, SLI, DCH (belgelenmiş açık bir kaynak yok).
- Monitör: uzantı bloklarındaki (CEA-861 / DisplayID) modlar.
