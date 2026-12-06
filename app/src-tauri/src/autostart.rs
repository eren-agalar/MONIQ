//! Windows ile başlatma: geçerli kullanıcının `Run` anahtarına (HKCU, yönetici gerekmez) bir değer
//! yazar. Uygulama `--minimized` ile başlar ve ana pencereyi göstermeden tepside bekler.
//! Durum kayıt defterinden okunur (tek doğru kaynak); arayüz ayrıca saklamaz.

use serde::Serialize;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = moniq_ipc::brand::PRODUCT_NAME;
pub const MINIMIZED_ARG: &str = "--minimized";

#[derive(Serialize)]
pub struct Autostart {
    enabled: bool,
    /// Kayıtlı komut bu çalışan uygulamayı göstermiyor (uygulama taşınmış olabilir).
    stale: bool,
}

fn command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" {MINIMIZED_ARG}", exe.display()))
}

#[cfg(windows)]
mod reg {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
    use windows::core::HSTRING;

    pub fn get(key: &str, name: &str) -> Result<Option<String>, String> {
        let (k, n) = (HSTRING::from(key), HSTRING::from(name));
        let mut len = 0u32;
        // SAFETY: önce yalnızca boyut sorgulanır; çıktı yerel değişkene yazılır.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &k, &n, RRF_RT_REG_SZ, None, None, Some(&mut len)) };
        if r == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if r != ERROR_SUCCESS {
            return Err(format!("kayıt defteri okunamadı: {r:?}"));
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        // SAFETY: tampon `len` bayt büyüklüğünde.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &k, &n, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
        if r != ERROR_SUCCESS {
            return Err(format!("kayıt defteri okunamadı: {r:?}"));
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(Some(String::from_utf16_lossy(&buf[..end])))
    }

    pub fn set(key: &str, name: &str, value: &str) -> Result<(), String> {
        let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        // SAFETY: veri sonu NUL ile biten UTF-16 dizgesi, boyutu bayt olarak verilir.
        let r = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32)
        };
        if r == ERROR_SUCCESS { Ok(()) } else { Err(format!("kayıt defterine yazılamadı: {r:?}")) }
    }

    pub fn delete(key: &str, name: &str) -> Result<(), String> {
        // SAFETY: yalnızca adlandırılmış değer silinir.
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) };
        if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("kayıt defterinden silinemedi: {r:?}")) }
    }
}

#[cfg(windows)]
#[tauri::command]
pub fn get_autostart() -> Result<Autostart, String> {
    let current = reg::get(RUN_KEY, VALUE)?;
    Ok(Autostart { enabled: current.is_some(), stale: current.is_some_and(|c| Ok(c) != command()) })
}

#[cfg(windows)]
#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<Autostart, String> {
    if enabled {
        reg::set(RUN_KEY, VALUE, &command()?)?
    } else {
        reg::delete(RUN_KEY, VALUE)?
    }
    get_autostart()
}

#[cfg(not(windows))]
#[tauri::command]
pub fn get_autostart() -> Result<Autostart, String> {
    Err("yalnızca Windows'ta desteklenir".into())
}

#[cfg(not(windows))]
#[tauri::command]
pub fn set_autostart(_enabled: bool) -> Result<Autostart, String> {
    get_autostart()
}
