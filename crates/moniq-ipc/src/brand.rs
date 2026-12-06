//! Kullanıcıya ve işletim sistemine görünen adlar tek yerde.
//!
//! Ürün adı değişirse yalnızca burada (ve app/src/brand.ts'te) güncellenir.
//! Servis ve pipe adı değişirse eski servis kaldırılıp yenisi kurulmalıdır.

/// Arayüzde ve raporlarda görünen ürün adı.
pub const PRODUCT_NAME: &str = "MONIQ";
/// Windows servis kısa adı (SCM).
pub const SERVICE_NAME: &str = "MoniqService";
/// Hizmetler listesinde görünen ad.
pub const SERVICE_DISPLAY_NAME: &str = "MONIQ Sensor Service";
pub const SERVICE_DESCRIPTION: &str = "Donanım sensörlerini okur ve yerel arayüze sunar. Ağ portu açmaz.";
/// Yerel named pipe yolu.
pub const PIPE_PATH: &str = r"\\.\pipe\MONIQ";
/// %ProgramData% altındaki klasör (ayar ve loglar).
pub const DATA_DIR: &str = "MONIQ";

/// Testler için pipe yolu geçersiz kılma: `MONIQ_PIPE` yalnızca `\\.\pipe\MONIQ-` ile başlıyorsa kabul edilir,
/// böylece kurulu servisin pipe'ıyla çakışmadan ayrı bir örnek çalıştırılabilir.
pub fn pipe_path() -> String {
    std::env::var("MONIQ_PIPE").ok().filter(|p| p.starts_with(r"\\.\pipe\MONIQ-")).unwrap_or_else(|| PIPE_PATH.to_owned())
}
