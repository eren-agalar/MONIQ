//! Named pipe sunucusu.
//!
//! - Yalnızca yerel istemciler (`PIPE_REJECT_REMOTE_CLIENTS`); ağ portu yok.
//! - ACL: SYSTEM ve Administrators tam, etkileşimli kullanıcılar okuma/yazma. Servis hesapları,
//!   ağ oturumları ve diğer kullanıcı olmayan kimlikler bağlanamaz.
//! - İlk örnek `FILE_FLAG_FIRST_PIPE_INSTANCE` ile açılır: aynı adı önceden başka bir süreç
//!   açtıysa servis başlamaz (pipe ele geçirmeye karşı).
//! - Servis donanıma yalnızca okuma amaçlı erişir. İstemcinin yazma etkileri: istatistik sıfırlama ve
//!   servis ayarları (okuma aralığı 250–10000 ms, sağlayıcı aç/kapat). Ayar değişikliği istemci süreç
//!   kimliğiyle loglanır; sağlayıcı açmak yalnızca varsayılan sağlayıcı kümesine geri döndürür.

use crate::host::{Command, Shared};
use crate::{info, warn};
use moniq_ipc::{PROTOCOL, Request, Response, brand, read_frame, write_frame};
use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const MAX_CLIENTS: usize = 16;
const MAX_NEXT_WAIT: Duration = Duration::from_secs(10);
const SDDL: &str = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)";

static CLIENTS: AtomicUsize = AtomicUsize::new(0);

#[cfg(windows)]
mod sys {
    use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    pub struct Security {
        sd: PSECURITY_DESCRIPTOR,
    }

    impl Security {
        pub fn from_sddl(sddl: &str) -> windows::core::Result<Self> {
            let mut sd = PSECURITY_DESCRIPTOR::default();
            // SAFETY: çıktı tanımlayıcısı LocalFree ile Drop'ta serbest bırakılır.
            unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(sddl), SDDL_REVISION_1, &mut sd, None)? };
            Ok(Self { sd })
        }
    }

    impl Drop for Security {
        fn drop(&mut self) {
            // SAFETY: ConvertString... tarafından LocalAlloc ile ayrıldı.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.sd.0)));
            }
        }
    }

    pub fn create_instance(path: &str, sec: &Security, first: bool) -> windows::core::Result<HANDLE> {
        let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sec.sd.0, bInheritHandle: false.into() };
        let mode = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX | FILE_FLAGS_AND_ATTRIBUTES(0) };
        // SAFETY: ad ve güvenlik öznitelikleri çağrı boyunca yaşar.
        let h = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(path),
                mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                Some(&sa),
            )
        };
        if h.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(h)
    }

    /// İstemci bağlanana kadar bekler.
    pub fn accept(h: HANDLE) -> windows::core::Result<()> {
        // SAFETY: geçerli, eşzamanlı (overlapped olmayan) pipe tanıtıcısı.
        match unsafe { ConnectNamedPipe(h, None) } {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Bağlı istemcinin süreç kimliği (log için).
    pub fn client_pid(h: HANDLE) -> Option<u32> {
        let mut pid = 0u32;
        // SAFETY: geçerli, bağlı pipe tanıtıcısı; çıktı yerel değişkene yazılır.
        unsafe { GetNamedPipeClientProcessId(h, &mut pid) }.ok().map(|_| pid)
    }

    pub fn close(h: HANDLE) {
        // SAFETY: geçerli tanıtıcı, bir kez kapatılır.
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

/// Bağlantıları kabul eder; `shared.stopping` ayarlanıp `wake()` çağrılınca döner.
#[cfg(windows)]
pub fn serve(shared: Arc<Shared>) -> Result<(), String> {
    use std::os::windows::io::FromRawHandle;
    let sec = sys::Security::from_sddl(SDDL).map_err(|e| format!("güvenlik tanımlayıcısı: {e}"))?;
    let mut first = true;
    let path = brand::pipe_path();
    info!("pipe dinleniyor: {path}");
    loop {
        let h = sys::create_instance(&path, &sec, first).map_err(|e| {
            if first {
                format!("pipe oluşturulamadı (başka bir süreç aynı adı kullanıyor olabilir): {e}")
            } else {
                format!("pipe örneği oluşturulamadı: {e}")
            }
        })?;
        first = false;
        let accepted = sys::accept(h);
        if shared.stopping.load(Ordering::Relaxed) {
            sys::close(h);
            return Ok(());
        }
        if let Err(e) = accepted {
            warn!("bağlantı kabul edilemedi: {e}");
            sys::close(h);
            continue;
        }
        if CLIENTS.load(Ordering::Relaxed) >= MAX_CLIENTS {
            warn!("istemci sınırı ({MAX_CLIENTS}) dolu, bağlantı reddedildi");
            sys::close(h);
            continue;
        }
        let pid = sys::client_pid(h);
        // SAFETY: tanıtıcının sahipliği File'a geçer; Drop kapatır.
        let file = unsafe { File::from_raw_handle(h.0) };
        let shared = shared.clone();
        CLIENTS.fetch_add(1, Ordering::Relaxed);
        let spawned = std::thread::Builder::new().name("pipe-client".into()).spawn(move || {
            serve_client(file, &shared, pid);
            CLIENTS.fetch_sub(1, Ordering::Relaxed);
        });
        if let Err(e) = spawned {
            CLIENTS.fetch_sub(1, Ordering::Relaxed);
            warn!("istemci iş parçacığı başlatılamadı: {e}");
        }
    }
}

/// Bekleyen `ConnectNamedPipe`'ı uyandırmak için kendi pipe'ına bağlanır.
pub fn wake() {
    let _ = std::fs::OpenOptions::new().read(true).write(true).open(brand::pipe_path());
}

fn serve_client(mut f: File, shared: &Shared, client_pid: Option<u32>) {
    let n = CLIENTS.load(Ordering::Relaxed);
    info!("istemci bağlandı (etkin {n}, süreç {})", client_pid.map_or("?".into(), |p| p.to_string()));
    let mut greeted = false;
    // Okuma hatası: istemci kapattı ya da bozuk çerçeve.
    while let Ok(req) = read_frame::<_, Request>(&mut f) {
        let resp = match (greeted, req) {
            (false, Request::Hello { protocol }) if protocol == PROTOCOL => {
                greeted = true;
                let epoch = shared.published.lock().unwrap_or_else(|e| e.into_inner()).epoch;
                Response::Welcome { protocol: PROTOCOL, service_version: env!("CARGO_PKG_VERSION").into(), product: brand::PRODUCT_NAME.into(), epoch }
            }
            (false, Request::Hello { protocol }) => {
                warn!("protokol uyuşmuyor: istemci {protocol}, servis {PROTOCOL}");
                Response::Error { message: format!("protokol uyuşmuyor: istemci {protocol}, servis {PROTOCOL}") }
            }
            (false, _) => Response::Error { message: "önce Hello gönderilmeli".into() },
            (true, req) => handle(req, shared, client_pid),
        };
        let fatal = matches!(resp, Response::Error { .. }) && !greeted;
        if write_frame(&mut f, &resp).is_err() || fatal {
            break;
        }
    }
    info!("istemci ayrıldı");
}

fn handle(req: Request, shared: &Shared, client_pid: Option<u32>) -> Response {
    match req {
        Request::Hello { .. } => Response::Error { message: "zaten el sıkışıldı".into() },
        Request::Snapshot => Response::Snapshot(Box::new(shared.snapshot())),
        Request::Next { after_tick, timeout_ms } => Response::Update(shared.next(after_tick, Duration::from_millis(u64::from(timeout_ms)).min(MAX_NEXT_WAIT))),
        Request::ResetStats => {
            let (tx, rx) = std::sync::mpsc::channel();
            let sent = shared.commands.lock().unwrap_or_else(|e| e.into_inner()).send(Command::ResetStats(tx)).is_ok();
            match sent && rx.recv_timeout(Duration::from_secs(5)).is_ok() {
                true => Response::Ok,
                false => Response::Error { message: "motor yanıt vermedi".into() },
            }
        }
        Request::GetConfig => {
            let config = shared.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
            Response::Config { config, providers: shared.known_providers.iter().map(|s| s.to_string()).collect() }
        }
        Request::SetConfig { config } => {
            info!("ayar isteği (istemci süreç {}): {config:?}", client_pid.map_or_else(|| "?".into(), |p| p.to_string()));
            let (tx, rx) = std::sync::mpsc::channel();
            let sent = shared.commands.lock().unwrap_or_else(|e| e.into_inner()).send(Command::SetConfig(config, tx)).is_ok();
            match sent.then(|| rx.recv_timeout(Duration::from_secs(5))) {
                Some(Ok(Ok(config))) => Response::Config { config, providers: shared.known_providers.iter().map(|s| s.to_string()).collect() },
                Some(Ok(Err(message))) => Response::Error { message },
                _ => Response::Error { message: "motor yanıt vermedi".into() },
            }
        }
        // Bilgi ağacı istek üzerine toplanır (yaklaşık 0,3–1 s); motoru etkilemez.
        Request::SystemInfo => Response::SystemInfo(Box::new(moniq_core::sysinfo::collect())),
        Request::History { index, samples } => {
            let h = shared.history.read().unwrap_or_else(|e| e.into_inner());
            let interval_ms = shared.published.lock().unwrap_or_else(|e| e.into_inner()).interval_ms;
            match h.as_ref().and_then(|h| h.get(index as usize)) {
                Some(r) => Response::History { index, interval_ms, values: r.last(samples as usize).into_iter().map(|v| (!v.is_nan()).then_some(v)).collect() },
                None => Response::Error { message: format!("sensör indeksi yok: {index}") },
            }
        }
    }
}
