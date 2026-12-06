//! İsteğe bağlı GPU kod adı veri tabanı güncellemesi (ayar: `pci_ids_update`, varsayılan kapalı).
//!
//! Açıksa ayda bir https://pci-ids.ucw.cz/v2.2/pci.ids indirilir, GPU satıcılarının alt kümesi
//! `%ProgramData%\<marka>\pci-gpu.ids` dosyasına yazılır ve systemInfo onu kullanır. Yalnızca HTTPS, boyut sınırlı;
//! dosya beklenen biçimde değilse (bozuk / yarım) kullanılmaz ve gömülü kopya geçerli kalır.
//! Kapalıyken servis dış sunucuya hiç bağlanmaz.

use crate::host::Shared;
use crate::{info, warn};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

const HOST: &str = "pci-ids.ucw.cz";
const PATH: &str = "/v2.2/pci.ids";
/// Tam dosya ~1,7 MB; sınır bozuk ya da beklenmedik yanıtı keser.
const MAX_BYTES: usize = 16 << 20;
const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);
/// Başarısız indirmeden sonra yeniden deneme.
const RETRY: Duration = Duration::from_secs(12 * 3600);

fn file() -> PathBuf {
    crate::log::data_dir().join("pci-gpu.ids")
}

fn age(p: &std::path::Path) -> Option<Duration> {
    let m = std::fs::metadata(p).ok()?.modified().ok()?;
    SystemTime::now().duration_since(m).ok()
}

fn load_existing() -> bool {
    match std::fs::read_to_string(file()) {
        Ok(t) if t.lines().filter(|l| !l.starts_with('#')).count() >= 1000 => {
            moniq_core::sysinfo::set_gpu_ids(Some(t));
            true
        }
        _ => false,
    }
}

fn update() -> Result<usize, String> {
    let body = https_get(HOST, PATH)?;
    let text = String::from_utf8(body).map_err(|_| "yanıt UTF-8 değil".to_owned())?;
    let subset = moniq_core::sysinfo::pci_gpu_subset(&text).ok_or("yanıt beklenen pci.ids biçiminde değil")?;
    let count = subset.lines().filter(|l| !l.starts_with('#')).count();
    let p = file();
    let tmp = p.with_extension("ids.tmp");
    std::fs::create_dir_all(crate::log::data_dir())
        .and_then(|_| std::fs::write(&tmp, &subset))
        .and_then(|_| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("{} yazılamadı: {e}", p.display()))?;
    moniq_core::sysinfo::set_gpu_ids(Some(subset));
    Ok(count)
}

/// Ayarı izleyen arka plan iş parçacığı: dakikada bir ayara bakar, indirme ayda bir yapılır.
pub fn spawn(shared: Arc<Shared>) {
    let r = std::thread::Builder::new().name("pci-ids".into()).spawn(move || {
        let enabled = shared.config.lock().unwrap_or_else(|e| e.into_inner()).pci_ids_update;
        // Daha önce indirilmiş dosya hemen kullanılır; ilk indirme denemesi servis açılışından bir dakika sonra.
        let mut loaded = enabled && load_existing();
        let mut last_try: Option<SystemTime> = None;
        loop {
            for _ in 0..60 {
                if shared.stopping.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
            let enabled = shared.config.lock().unwrap_or_else(|e| e.into_inner()).pci_ids_update;
            if !enabled {
                if loaded {
                    moniq_core::sysinfo::set_gpu_ids(None);
                    loaded = false;
                    info!("GPU kod adı güncellemesi kapatıldı; gömülü veri kullanılıyor");
                }
            } else {
                if !loaded {
                    loaded = load_existing();
                }
                let due = age(&file()).is_none_or(|a| a > MAX_AGE);
                let may_retry = last_try.and_then(|t| t.elapsed().ok()).is_none_or(|e| e > RETRY);
                if due && may_retry {
                    last_try = Some(SystemTime::now());
                    match update() {
                        Ok(n) => {
                            loaded = true;
                            info!("GPU kod adı veri tabanı güncellendi: {n} girdi ({HOST})");
                        }
                        Err(e) => warn!("GPU kod adı veri tabanı güncellenemedi ({HOST}): {e}"),
                    }
                }
            }
        }
    });
    if let Err(e) = r {
        warn!("pci-ids iş parçacığı başlatılamadı: {e}");
    }
}

/// WinHTTP ile HTTPS GET (sistem proxy ayarları kullanılır). Yalnızca 200 yanıtı kabul edilir.
fn https_get(host: &str, path: &str) -> Result<Vec<u8>, String> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR, w};

    struct Handle(*mut std::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: WinHTTP tanıtıcısı bir kez kapatılır.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let check = |h: *mut std::ffi::c_void, what: &str| {
        if h.is_null() { Err(format!("{what}: {}", windows::core::Error::from_thread())) } else { Ok(Handle(h)) }
    };
    // SAFETY: tanıtıcılar Handle ile kapatılır; tamponlar okunan bayt sayısı kadar kullanılır.
    unsafe {
        let session = check(WinHttpOpen(w!("MONIQ"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "WinHttpOpen")?;
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000);
        let connect = check(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0), "WinHttpConnect")?;
        let request = check(
            WinHttpOpenRequest(connect.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE),
            "WinHttpOpenRequest",
        )?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| format!("istek gönderilemedi: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("yanıt alınamadı: {e}"))?;
        let mut status = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("durum kodu okunamadı: {e}"))?;
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let mut body = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read).map_err(|e| format!("okuma hatası: {e}"))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read as usize]);
            if body.len() > MAX_BYTES {
                return Err("yanıt çok büyük".into());
            }
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    /// Ağ ister; elle: `cargo test -p moniq-service canli_indirme -- --ignored`.
    #[test]
    #[ignore]
    fn canli_indirme() {
        let body = super::https_get(super::HOST, super::PATH).unwrap();
        let subset = moniq_core::sysinfo::pci_gpu_subset(std::str::from_utf8(&body).unwrap()).unwrap();
        assert!(subset.contains("10de 2206 GA102 [GeForce RTX 3080]"));
        assert!(super::https_get(super::HOST, "/v2.2/yok-boyle-bir-dosya").unwrap_err().starts_with("HTTP 4"));
    }
}
