# ADR 0002 — MONIQ GPL-3.0-or-later ile dağıtılır

Tarih: 2026-12-05 · Durum: Kabul edildi

## Bağlam
Workspace lisans alanında `LicenseRef-MONIQ-Proprietary` yazıyordu, ama depoda lisans dosyası yoktu. Kullanıcı açık kaynak
lisans istedi. Dağıtılan bağımlılıkların lisansları `THIRD-PARTY-NOTICES.txt`'ten tarandı: çoğu MIT / Apache-2.0
(ve Unicode-3.0, Zlib, BSD-3-Clause, Unlicense, 0BSD, CC0 gibi gevşek lisanslar). En sıkısı MPL-2.0: LibreHardwareMonitorLib ve
yardımcı paketleri, toplam 9 NuGet paketi. GPL / LGPL bağımlılık yok.

## Karar
MONIQ'un kendi kodu **GPL-3.0-or-later** ile dağıtılır. Metin `LICENSE`'tadır; gnu.org'daki kanonik
`gpl-3.0.txt` (35 149 bayt) olup bağımsız bir kopyayla karşılaştırıldı. Gerekçe: açık kaynak kalırken kodun kapalı
türevlerinin dağıtılmasını engellemek.

## Uyumluluk
- MIT, Apache-2.0, BSD, Zlib, Unicode-3.0 GPL-3.0 ile uyumludur.
- MPL-2.0 §3.3, paketler "Incompatible With Secondary Licenses" bildirimi (Exhibit B) taşımadığı sürece GPL ile birleşik
  esere izin verir. Paketlerin lisans metinlerinde bu bildirim yalnızca şablon olarak geçiyor, uygulanmış değil. Paketlerin
  kaynak dosyaları burada görülemediği için bu, paket meta verisine dayanan bir değerlendirmedir.
- MPL bileşenleri değiştirilmeden DLL olarak dağıtılır; kaynak adresleri bildirimlerde yazılıdır.
- PawnIO kararında (ADR 0001) değişiklik yok: sürücü gömülmez, kullanıcı ayrıca kurar.

## Sonuçlar
- Kurucu GPL metnini lisans sayfasında gösterir ve kurulum klasörüne `LICENSE.txt` olarak koyar; Hakkında penceresinde
  lisans bildirimi var.
- **İkili dağıtımda karşılık gelen kaynak kodu da sunulmalıdır (GPL-3.0 §6).** Kurucu yayımlanmadan önce kaynak kodun
  açık bir adresi (ör. herkese açık depo) belirlenip README'ye ve Hakkında penceresine yazılmalıdır. Bu adres henüz yok.
- Kod tek sahipliyken sonradan ayrıca ücretli/kapalı bir sürüm de lisanslanabilir (ikili lisans). Bu, dış katkılar için
  katkıcı izni (CLA) alınmasına bağlıdır.
