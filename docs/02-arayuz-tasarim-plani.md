# 02 — Arayüz Tasarım Planı

İki mod tek pencerede: üst çubukta **HWMonitor Mode / HWiNFO Mode** geçişi (arayüzdeki adları `systemMonitoring` / `systemInfo`; referans uygulama adları ekranda geçmez) (kısayol `Ctrl+1` / `Ctrl+2`). Mod değişince sensör motoru durmaz, aynı canlı veri kaynağına başka bir görünüm bağlanır. Son seçilen mod hatırlanır.

**Görsel kaynak kuralı:** Aşağıdaki düzen, EXE kaynaklarından (menü, diyalog, sütun ve kategori adları) ve HWiNFO resmi kılavuzundan çıkarıldı. Piksel düzeyindeki ayrıntılar (satır yüksekliği, ikon boyutu, renk tonları) EXE'den elde edilemiyor; bunlar uygulama aşamasında herkese açık ekran görüntüleriyle karşılaştırılarak ayarlanacak ve bu belgede "doğrulanacak" diye işaretli. Logolar, ikon setleri ve özel grafikler kopyalanmayacak; MONIQ kendi ikon setini ve marka kimliğini kullanacak.

## Ortak bileşenler (iki modun paylaştığı)

| Bileşen | Görev |
|---|---|
| `VirtualTreeTable` | Sanallaştırılmış ağaç tablo (binlerce satırda bile yalnızca görünen satırlar çizilir), katlama, klavye gezinme, çoklu seçim, yeniden boyutlanan sütunlar |
| `ValueCell` | Birimli biçimlendirme (°C/°F, V, RPM, W, MHz, %), "okunamadı" durumu (gri + son değer), değişim vurgusu |
| `SensorStatusBadge` | Desteklenmiyor / erişim yok / sürücü yok / hata durumlarını açıkça gösterir |
| `GraphWindow` | Tek sensör ya da çoklu sensör grafiği (canvas tabanlı, geçmiş tamponundan beslenir) |
| `SearchBox` | Sensör adı, cihaz ve kategoriye göre filtre (iki modda da) |
| `ThemeProvider` | Koyu / açık / sistem; CSS değişkenleri ile |

## MODE 1 — HWMonitor Mode

Referans: CPUID HWMonitor 1.68.

### Düzen
```
┌ MONIQ ─ [HWMonitor | HWiNFO] ──────────────── [ara…] ─┐
│ File  View  Tools  Help                                      │
├──────────────────────────────────────┬─────────┬──────┬──────┤
│ Sensor                               │ Value   │ Min  │ Max  │
├──────────────────────────────────────┼─────────┼──────┼──────┤
│ ▾ 🖥 DESKTOP-XXXX                     │         │      │      │
│   ▾ ▣ ASUS ROG STRIX B650-A           │         │      │      │
│     ▾ 🌡 Temperatures                 │         │      │      │
│         CPU                          │ 45 °C   │ 38 °C│ 71 °C│
│         System                       │ 33 °C   │ 31 °C│ 35 °C│
│     ▸ ⚡ Voltages                     │         │      │      │
│     ▸ ◎ Fans                          │         │      │      │
│   ▾ ▣ AMD Ryzen 7 7800X3D             │         │      │      │
│     ▸ ⚡ Voltages  ▸ 🌡 Temperatures  ▸ 🔌 Powers  ▸ ⏱ Clocks  ▸ % Utilization
│   ▸ ▣ NVIDIA GeForce RTX 4070         │         │      │      │
│   ▸ ▣ Samsung SSD 990 PRO 2TB         │         │      │      │
├──────────────────────────────────────┴─────────┴──────┴──────┤
│ Ready                                                  NUM   │
└──────────────────────────────────────────────────────────────┘
```
(Model adları yalnızca örnek; gerçek değerler motordan gelir, sahte veri gösterilmez.)

### Kurallar (EXE'den gözlenen)
- Dört sütun: **Sensor / Value / Min / Max**. Ortalama yok (o HWiNFO modunda).
- Hiyerarşi: Bilgisayar → Cihaz (anakart, CPU, GPU, disk, pil…) → Kategori → Sensör.
- Kategori sırası ve adları HWMonitor'daki sınıflardan: Voltages, Temperatures, Fans, Fans PWM, Currents, Powers, Clocks, Utilization, Capacities, Levels, Counters, Speed, Performance. Boş kategori gösterilmez.
- Menü: **File** (Save Monitoring Data `Ctrl+S` → .txt rapor, Exit) · **View** (Clear Min/Max, Graphs Window, Add Selection to Graph, Theme, Status Bar) · **Tools** (Start Logging `F5`, Options) · **Help** (About).
- Tema seçenekleri HWMonitor'daki dörtlünün karşılığı: Classic, Grey/Purple, Grey/Orange, Blue + MONIQ Dark.
- Options: sıcaklık birimi, "kullanımı %100'le sınırla", log yolu, logdan sonra klasörü aç.
- Sütun genişlikleri ve açık/kapalı düğümler kalıcı (HWMonitor `HDITEM%d` gibi).
- Graphs Window: seçili sensörleri ekle, ızgara düzeninde birden çok grafik, saydamlık ayarı.

### Farklılaştırma (küçük görsel fark)
- Kendi ikon setimiz (çizgi ikonlar), Segoe UI Variable / 13px tablo yazısı, 1px yumuşak ayraçlar, seçili satırda vurgu rengi MONIQ mavisi, koyu tema. Satır yüksekliği ve yoğunluk referansa yakın (≈18–20px, doğrulanacak).

## MODE 2 — HWiNFO Mode

Referans: HWiNFO64 Sensors penceresi (resmi kılavuz bölüm 10).

### Düzen
```
┌ MONIQ ─ [HWMonitor | HWiNFO] ───────────────────── [ara…] ─┐
├───────────────────────────────┬─────────┬─────────┬─────────┬─────────┤
│ Sensor                        │ Current │ Minimum │ Maximum │ Average │
├───────────────────────────────┼─────────┼─────────┼─────────┼─────────┤
│ ▾ ▣ System: ASUS B650-A        │         │         │         │         │
│     Virtual Memory Load       │ 31.2 %  │ 30.8 %  │ 33.0 %  │ 31.5 %  │
│ ▾ ▣ CPU [#0]: AMD Ryzen 7…     │         │         │         │         │
│   ▾ Core Clocks               │ 4 812   │ 3 600   │ 5 050   │ 4 701   │  ← alt grup (katlanabilir)
│       Core 0 Clock            │ 4 850   │ 3 600   │ 5 050   │ 4 720   │
│       …                       │         │         │         │         │
│     CPU Package Power         │ 48.3 W  │ 21.0 W  │ 88.5 W  │ 44.9 W  │
│ ▸ ▣ GPU [#0]: NVIDIA RTX 4070  │         │         │         │         │
│ ▸ ▣ S.M.A.R.T.: Samsung 990…   │         │         │         │         │
│ ▸ ▣ Drive: Samsung 990…        │         │         │         │         │
│ ▸ ▣ Network: Intel I226-V      │         │         │         │         │
├───────────────────────────────┴─────────┴─────────┴─────────┴─────────┤
│ [+tablo][−tablo] [⟲ sıfırla] [● log] [⚙ ayarlar] [💾 kapat]  ⏱ 0:12:44 │
└──────────────────────────────────────────────────────────────────────┘
```

### Kurallar (kılavuzdan)
- Sütunlar: **Sensor / Current / Minimum / Maximum / Average**, isteğe bağlı **Profiling Time** (grup okuma süresi ms).
- Üç seviye: Grup → Alt grup → Değer. Katlanmış alt grubun satırı: Current = anlık ortalama, Min/Max = toplananların min/max'ı, Average = çalışma süresi ortalaması.
- Gruplar: System, CPU, Memory Timings, Memory DIMMs, Motherboard (SuperIO/EC), GPU, S.M.A.R.T., Drives, Battery, Network. (WHEA ve PresentMon sonraki sürüme.)
- Okunamayan değer: gri + son başarılı değer. İzleme kapalı öğe: kırmızı ✕ simgesi.
- Değişen değer vurgusu (isteğe bağlı), ToolTip açıklamaları.
- **Çoklu tablo:** pencereyi sağa genişleten ikinci/üçüncü tablo sütunu.
- Alt çubuk: tablo ekle/kaldır, min/max/avg + zamanlayıcı sıfırla, log başlat/durdur (CSV), sensör ayarları, kaydet ve kapat, **çalışma süresi sayacı**.
- Çoklu seçim (Ctrl/Shift); `Del` izlemeyi kapat, `Ins` aç, `Shift+Del` gizle, `F2` yeniden adlandır; sürükle-bırak sıralama ("Sabit sıra" kapalıyken).
- Sağ tık: Grafik göster (çift tık), tepsiye ekle/çıkar, izlemeyi aç/kapat, yeniden adlandır, gizle, loga dahil et/çıkar.
- Sensör ayarları sekmeleri (ilk sürüm): **Genel** (polling, filtreler, sütunlar, birim, log), **Düzen** (gizli öğeler, özgün sıraya dön), **Özelleştir** (etiket, renk, eşik, birim, ondalık, çarpan/ofset), **Tepsi**, **Overlay**, **Uyarılar**. (RTSS, Logitech LCD, Gadget kapsam dışı.)

### Farklılaştırma
- HWiNFO'nun klasik Win32 görünümü yerine düz tablo, ince ayraçlar, grup başlıklarında yumuşak zemin rengi, kendi ikonlarımız, aynı bilgi yoğunluğu.

## Ek görünümler

| Görünüm | Tanım |
|---|---|
| **Mini Overlay** | Ayrı, çerçevesiz, her zaman üstte, sürüklenebilir küçük pencere; seçilen 3–12 sensör; saydamlık; tıklama-geçirgen kip. Oyun içi tam ekran (exclusive fullscreen) üstüne çizim **yok** — bu uiAccess + imza + Program Files gerektirir; ileride değerlendirilir. Kenarlıksız pencereli oyunlarda çalışır. |
| **Compact Sensor View** | Tek sütunlu, kategorisiz, sabitlenmiş sensör listesi (ad + değer + küçük sparkline). Yan panel gibi ekran kenarına yapıştırılabilir. |
| **Tepsi** | Seçili sensör değeri tepsi ikonuna metin olarak çizilir (birden çok ikon), sağ tık menüsü: aç / overlay / çıkış. |
| **Ayarlar** | Genel (dil, tema, başlangıçta çalış, tepsiye küçült), Sensörler (polling, SMART/EC çarpanı, sağlayıcı aç/kapat, 0 RPM fan, negatif sıcaklık), Görünüm, Log, Hakkında. |
