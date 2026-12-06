//! Servis ayarları: `%ProgramData%\<marka>\config.json`.
//!
//! Dosya başka bir kullanıcı tarafından önceden oluşturulmuş ya da bozulmuş olabilir; okunan her
//! değer `ServiceConfig::sanitized` ile sınırlanır, okunamazsa varsayılan kullanılır.
//! Yazma önce geçici dosyaya yapılır, sonra yerine taşınır (yarım dosya kalmaz).

use crate::warn;
use moniq_ipc::ServiceConfig;
use std::path::PathBuf;

fn path() -> PathBuf {
    crate::log::data_dir().join("config.json")
}

pub fn load(known: &[&str]) -> ServiceConfig {
    let p = path();
    match std::fs::read(&p) {
        Ok(bytes) => match serde_json::from_slice::<ServiceConfig>(&bytes) {
            Ok(c) => c.sanitized(known),
            Err(e) => {
                warn!("ayar dosyası okunamadı ({}), varsayılanlar kullanılıyor: {e}", p.display());
                ServiceConfig::default()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ServiceConfig::default(),
        Err(e) => {
            warn!("ayar dosyası açılamadı ({}), varsayılanlar kullanılıyor: {e}", p.display());
            ServiceConfig::default()
        }
    }
}

pub fn save(c: &ServiceConfig) -> Result<(), String> {
    let p = path();
    let tmp = p.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(crate::log::data_dir())
        .and_then(|_| std::fs::write(&tmp, body))
        .and_then(|_| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("ayarlar kaydedilemedi ({}): {e}", p.display()))
}
