//! Sensör servisi: motoru barındırır ve named pipe üzerinden yerel arayüze sunar.
//!
//! Kullanım:
//!   moniq-service                     (SCM tarafından) Windows servisi olarak çalışır
//!   moniq-service console [--interval MS] [--report S]  ön planda çalışır, log ayrıca konsola yazılır (Ctrl+C);
//!                                     --report: kaynak/okuma süresi logu aralığı (varsayılan 600 s, profil için)
//!
//! Okuma aralığı ve kapalı sağlayıcılar `%ProgramData%\<marka>\config.json`'dan okunur; arayüz
//! `SetConfig` ile değiştirir. `--interval` yalnızca o çalıştırma için dosyadaki aralığı geçersiz kılar.
//!   moniq-service install [--auto] [--start]  servisi kaydeder (yönetici); --auto Windows ile başlar, --start hemen başlatır
//!   moniq-service uninstall           servisi durdurup kaldırır (yönetici)

mod config;
mod host;
mod log;
mod pciids;
mod pipe;
#[cfg(windows)]
mod svc;
mod usage;

use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Servisi durduran geri çağırma.
pub type Stopper = Box<dyn Fn() + Send + Sync>;

/// Motor ve pipe sunucusunu başlatır, `stop` tetiklenene kadar bekler.
/// `interval_override`: komut satırından verilen aralık (dosyaya yazılmaz).
pub fn run_host(interval_override: Option<u32>, report_every: std::time::Duration, stop: impl FnOnce(Stopper)) -> Result<(), String> {
    let known: Vec<&'static str> = moniq_core::providers::default_providers().iter().map(|p| p.name()).collect();
    let mut config = config::load(&known);
    if let Some(ms) = interval_override {
        config.interval_ms = ms;
        config = config.sanitized(&known);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    info!(
        "başlıyor: {} {} (süreç {}), aralık {} ms, kapalı sağlayıcılar {:?}",
        moniq_ipc::brand::PRODUCT_NAME,
        env!("CARGO_PKG_VERSION"),
        std::process::id(),
        config.interval_ms,
        config.disabled_providers
    );
    let shared = host::Shared::new(config, known, tx.clone());

    pciids::spawn(shared.clone());
    let engine_shared = shared.clone();
    let engine = std::thread::Builder::new().name("engine".into()).spawn(move || host::run(engine_shared, rx, report_every)).map_err(|e| e.to_string())?;

    let stopper_shared = shared.clone();
    let tx_stop = std::sync::Mutex::new(tx);
    stop(Box::new(move || {
        stopper_shared.stopping.store(true, Ordering::Relaxed);
        let _ = tx_stop.lock().unwrap_or_else(|e| e.into_inner()).send(host::Command::Stop);
        stopper_shared.tick_cv.notify_all();
        pipe::wake();
    }));

    let served = pipe::serve(shared.clone());
    if let Err(e) = &served {
        warn!("{e}");
        shared.stopping.store(true, Ordering::Relaxed);
        let _ = shared.commands.lock().unwrap_or_else(|e| e.into_inner()).send(host::Command::Stop);
    }
    let _ = engine.join();
    info!("durdu");
    served
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<u32>().ok());
    let interval = flag("--interval");
    let report = flag("--report").map_or(host::REPORT_EVERY, |s| std::time::Duration::from_secs(u64::from(s.clamp(10, 86_400))));
    let result = match args.first().map(String::as_str) {
        Some("console") => {
            log::init(true);
            run_host(interval, report, |stop| {
                let stop: Arc<dyn Fn() + Send + Sync> = Arc::from(stop);
                // Ctrl+C: standart girişten "q" ile de durdurulabilir; işletim sistemi sinyali süreci zaten sonlandırır.
                std::thread::spawn(move || {
                    let mut line = String::new();
                    while std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
                        if line.trim() == "q" {
                            stop();
                            return;
                        }
                        line.clear();
                    }
                });
            })
        }
        #[cfg(windows)]
        Some("install") => svc::install(args.iter().any(|a| a == "--auto"), args.iter().any(|a| a == "--start")),
        #[cfg(windows)]
        Some("uninstall") => svc::uninstall(),
        #[cfg(windows)]
        None => svc::dispatch(),
        _ => Err("bilinmeyen komut; kullanım: moniq-service [console [--interval MS] [--report S] | install [--auto] [--start] | uninstall]".into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
