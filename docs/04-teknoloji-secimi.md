# 04 — Teknoloji Seçim Raporu

Makinedeki araç zinciri (doğrulandı): Rust 1.99.1 / Cargo, Node 22.23.5, .NET SDK 8.0.427 ve 10.0.403.

## 1. Önerilen yığın

| Katman | Seçim | Gerekçe |
|---|---|---|
| Masaüstü kabuk | **Tauri 2** | WebView2 Win10/11'de hazır; Electron'a göre çok daha az RAM ve dağıtım boyutu; çoklu pencere (overlay, compact view), tepsi, autostart, single-instance eklentileri resmi |
| Arayüz | **React + TypeScript + Vite** | İstenen yığın; sanallaştırılmış tablo için olgun ekosistem. Ağaç tablo için hafif bir sanallaştırıcı (`@tanstack/react-virtual`) — tam bir grid kütüphanesine gerek yok |
| Stil | CSS değişkenleri + CSS Modules | Tema değişimi ucuz; ağır UI kitine gerek yok (HWMonitor/HWiNFO yoğunluğu özel bileşen ister) |
| Sensör motoru | **Rust** (`moniq-core`) | Bellek güvenliği, düşük ek yük, uzun süreli kararlılık; `windows` crate ile Win32 API'lerine doğrudan erişim |
| Servis | Rust, `windows-service` crate | Yetkili işi arayüzden ayırır (bkz. 03) |
| IPC | Named pipe + `serde` | Yerel, ACL ile korunabilir, port açmaz |
| Düşük seviyeli donanım | **LibreHardwareMonitorLib (MPL-2.0) + PawnIO**, ayrı .NET 8 köprü süreci | Bkz. §2 |
| Kurulum | Tauri bundler → **NSIS** (servis kurulumu için özel adımlar) | MSI'ye göre servis/sürücü adımları daha esnek |

## 2. Kritik karar: düşük seviyeli donanıma nasıl erişeceğiz?

CPU sıcaklığı/voltajı (MSR), anakart sıcaklık/voltaj/fanları (SuperIO, I/O port), EC ve SPD (SMBus) **kernel sürücüsü olmadan okunamaz**. İki referans uygulama da kendi imzalı sürücüsünü kullanıyor (HWMonitor: gömülü `cpuz166.sys`).

| Seçenek | Kapsam | Risk / maliyet | Karar |
|---|---|---|---|
| A. Kendi sürücümüzü yazmak | Tam kontrol | EV sertifika + Microsoft attestation imzası, HVCI uyumu, güvenlik sorumluluğu. Bu proje için gerçekçi değil | ✗ |
| B. WinRing0 | Geniş | Bilinen açık; Defender "HackTool" diye işaretliyor | ✗ |
| C. **LHM + PawnIO (.NET köprü)** | Çok geniş, yüzlerce anakart/SuperIO/EC desteği, bakımı topluluk yapıyor | .NET runtime bağımlılığı (+~70 MB self-contained ya da framework-dependent), ikinci süreç | ✓ **Önerilen** |
| D. Saf Rust + PawnIO doğrudan | Yalnızca kendi yazdığımız çipler | Her SuperIO/EC için sıfırdan kod: yıllarca iş | Uzun vadede kısmen (ihtiyaç olursa) |

**Öneri: hibrit.**
- **Native Rust sağlayıcıları** (sürücü gerektirmez): CPU kullanımı ve frekans (PDH / `NtQuerySystemInformation` / `CallNtPowerInformation`), RAM (`GlobalMemoryStatusEx` + SMBIOS tip 17), GPU (NVML, ADLX/ADL, IGCL, D3DKMT kullanım/VRAM), disk (SMART ve NVMe log IOCTL'leri, `IOCTL_DISK_PERFORMANCE`), pil, ağ (`GetIfTable2`), anakart/BIOS/chipset (SMBIOS, WMI).
- **LHM köprüsü:** CPU sıcaklık/voltaj/güç (RAPL/SMU), SuperIO sıcaklık/voltaj/fan, EC, SPD/DIMM sıcaklığı. Native sağlayıcının zaten okuduğu sensörler köprüde **kapalı tutulur** ("tek okuma" kuralı, 03 §3).
- Köprü dili C#, ama yalnızca ince bir adaptör (~birkaç yüz satır): LHM'yi başlatır, sensörleri kararlı kimlikle listeler, istenen kümeyi okuyup stdout/pipe üzerinden ikili mesajla verir.

## 3. Lisans değerlendirmesi

| Bileşen | Lisans | Yükümlülük |
|---|---|---|
| LibreHardwareMonitorLib | MPL-2.0 | Değiştirilmemiş kullanım: lisans metni + kaynak bağlantısı dağıtımla gelir. Değiştirirsek yalnızca değişen MPL dosyalarının kaynağını yayımlarız. Kendi kodumuz kapalı/özel kalabilir |
| PawnIO | **Doğrulanmadı** | Uygulama aşaması 2'den önce resmi depodan okunacak; dağıtım ve modül imzası koşulları netleşmeden kurucuya eklenmeyecek |
| Tauri, React, Rust crate'leri | MIT / Apache-2.0 | Atıf dosyası (`THIRD-PARTY-NOTICES`) |
| NVML / ADLX / IGCL başlıkları | Üretici SDK lisansları | DLL'ler sürücüyle gelir, biz dağıtmayız; yalnızca dinamik yükleme |

HWMonitor ve HWiNFO'dan **hiçbir kod, sürücü, ikon veya grafik** alınmaz. Analizden yalnızca hangi Windows/üretici API'lerinin var olduğu ve arayüz düzeni (işlevsel bilgi) kullanıldı.

## 4. Elenen alternatifler
- **Electron:** RAM ve boyut hedeflerine aykırı (sürekli açık izleme aracı için önemli).
- **WPF/WinUI (C#):** LHM ile tek dilde birleşirdi, ama istenen React/TS arayüzü ve Rust motoru bırakılırdı; ayrıca iki mod için web tabanlı tablo esnekliği daha yüksek.
- **Tüm motoru C#'ta yazmak:** Mümkün ve daha az iş; ancak Rust'ın uzun süreli kararlılık/bellek avantajı ve istenen yığın nedeniyle motor Rust'ta, .NET yalnızca köprüde.

## 5. Bilinen riskler
1. PawnIO kurulu değilse veya Windows (HVCI/Memory Integrity, Vulnerable Driver Blocklist) engellerse: düşük seviyeli sensörler `AccessDenied` olarak görünür, uygulama çalışmaya devam eder.
2. Bazı OEM dizüstüleri EC'yi kapalı tutar → sensör yok, açıkça gösterilir.
3. Oyun içi exclusive-fullscreen overlay bu sürümde yok (uiAccess + kod imzalama gerekir).
4. Kod imzalama sertifikası yoksa SmartScreen uyarısı çıkar — dağıtım aşamasında karar verilecek.
