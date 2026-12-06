//! Basit dosya logu: `%ProgramData%\<marka>\logs\service.log`, 5 MB'ta bir yedeğe döner.
//! Konsol kipinde satırlar ayrıca stdout'a yazılır.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_BYTES: u64 = 5 * 1024 * 1024;

static FILE: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);
static ECHO: AtomicBool = AtomicBool::new(false);

/// `%ProgramData%\<marka>`: log ve ayar dosyası. Testlerde `MONIQ_DATA_DIR` ile başka bir klasör verilebilir.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("MONIQ_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join(moniq_ipc::brand::DATA_DIR)
}

pub fn log_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn init(echo: bool) {
    ECHO.store(echo, Ordering::Relaxed);
    let dir = log_dir();
    let path = dir.join("service.log");
    let file = std::fs::create_dir_all(&dir).and_then(|_| OpenOptions::new().create(true).append(true).open(&path));
    match file {
        Ok(f) => *FILE.lock().unwrap_or_else(|e| e.into_inner()) = Some((path, f)),
        Err(e) => eprintln!("log dosyası açılamadı ({}): {e}", path.display()),
    }
}

fn timestamp() -> String {
    #[cfg(windows)]
    {
        // SAFETY: parametresiz, yalnızca yapı döndürür.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
    }
    #[cfg(not(windows))]
    {
        format!("{:?}", std::time::SystemTime::now())
    }
}

pub fn write(level: &str, msg: &str) {
    let line = format!("{} [{level}] {msg}\n", timestamp());
    if ECHO.load(Ordering::Relaxed) {
        print!("{line}");
    }
    let mut guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((path, f)) = guard.as_mut() else { return };
    let _ = f.write_all(line.as_bytes());
    if f.metadata().map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let old = path.with_extension("log.1");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&*path, &old);
        if let Ok(nf) = OpenOptions::new().create(true).append(true).open(&*path) {
            *f = nf;
        }
    }
}

#[macro_export]
macro_rules! info {
    ($($t:tt)*) => { $crate::log::write("INFO", &format!($($t)*)) };
}

#[macro_export]
macro_rules! warn {
    ($($t:tt)*) => { $crate::log::write("WARN", &format!($($t)*)) };
}
