# ADR 0001 — PawnIO sürücüsü kurucuya gömülmez

Tarih: 2026-12-05 · Durum: Kabul edildi

## Bağlam
Düşük seviyeli sensörler (MSR, SuperIO, EC, SMBus) LibreHardwareMonitor üzerinden PawnIO sürücüsüyle okunacak (K1). PawnIO'nun deposundaki lisans metnine göre:
- PawnIO GPL kapsamında; onunla statik/dinamik bağlanan iş "birleşik eser" sayılıyor.
- Telif sahibi bir istisna tanıyor: PawnIO ile **yalnızca device IO control arayüzü üzerinden** konuşan bağımsız modüller ve LGPL kütüphaneler birleşik eser sayılmıyor.
- PawnIO içine yüklenen modüller bu lisansla uyumlu olmalı (öneri: LGPL-2.1).
- Ticari/başka lisans için telif sahibiyle iletişim kurulabiliyor.

## Karar
1. MONIQ PawnIO ile yalnızca IOCTL üzerinden (LHM aracılığıyla) konuşur; PawnIO koduna bağlanmaz.
2. PawnIO sürücüsünü veya kurulumunu **kendi kurucumuza gömmeyiz**. Kurucu ve uygulama, PawnIO yoksa kullanıcıya resmi PawnIO kurulum sayfasını gösterir; kurulum kullanıcının kendi onayıyla ayrı yapılır (OpenRGB ve LHM'nin yaptığı gibi).
3. Kendi PawnIO modülü yazmayız; yalnızca resmi imzalı modüller (LHM'nin kullandıkları) kullanılır.
4. PawnIO yoksa: CPU sıcaklık/voltaj, SuperIO, EC, SPD sensörleri `AccessDenied(DriverMissing)` olarak görünür, geri kalanı çalışır.

## Sonuçlar
- Lisans riski en aza iner; GPL yükümlülüğü bize geçmez.
- Kullanıcıya bir ek kurulum adımı düşer. Arayüzde bunu açıkça anlatan bir "sürücü durumu" göstergesi olacak.
- Not: Bu bir lisans yorumudur, hukuki görüş değildir. Ticari dağıtımdan önce gözden geçirilmeli.

Kaynak: [namazso/PawnIO](https://github.com/namazso/PawnIO) · [OpenRGB PawnIO MR](https://gitlab.com/CalcProgrammer1/OpenRGB/-/merge_requests/2833)
