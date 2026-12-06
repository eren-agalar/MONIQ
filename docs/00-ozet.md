# MONIQ — Aşama 1 Özeti (onay bekliyor)

1. [Teknik analiz](01-teknik-analiz.md) — HWMonitor 1.68 ve HWiNFO64 8.60 statik analizi (REA)
2. [Arayüz tasarım planı](02-arayuz-tasarim-plani.md) — HWMonitor Mode, HWiNFO Mode, overlay, compact view
3. [Sensör motoru mimarisi](03-sensor-motoru-mimarisi.md) — tek motor, tek okuma, servis + UI ayrımı
4. [Teknoloji seçimi](04-teknoloji-secimi.md) — Rust + Tauri 2 + React/TS, LHM+PawnIO köprüsü
5. [Klasör ve modül yapısı](05-klasor-modul-yapisi.md)
6. [Yol haritası](06-yol-haritasi.md)

## Onay gereken kararlar
- **K1 — Düşük seviyeli erişim:** LibreHardwareMonitor (MPL-2.0) + PawnIO, ayrı .NET 8 köprü süreci (öneri) vs. yalnızca saf Rust (çok daha dar kapsam).
- **K2 — Süreç modeli:** yetkili Windows servisi + yükseltilmemiş arayüz (öneri) vs. her açılışta UAC soran tek yönetici uygulaması.
- **K3 — İlk sürüm kapsam dışı listesi** (06'nın sonunda): oyun içi OSD, FPS, fan kontrolü, uzaktan izleme.
