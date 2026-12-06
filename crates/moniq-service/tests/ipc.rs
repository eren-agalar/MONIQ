//! Uçtan uca IPC testi: gerçek servis ikilisi konsol kipinde, kurulu servisle çakışmayan ayrı bir
//! pipe adı (`MONIQ_PIPE`) ve geçici veri klasörüyle (`MONIQ_DATA_DIR`) başlatılır; `moniq-ipc`
//! istemcisi protokolün her isteğini dener. Donanıma bağlı değerler değil, sözleşme doğrulanır.
#![cfg(windows)]

use moniq_ipc::{Client, PROTOCOL, Request, Response, ServiceConfig};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn connect(deadline: Duration) -> (Client<std::fs::File>, Response) {
    let start = Instant::now();
    loop {
        match Client::connect() {
            Ok(c) => return c,
            Err(e) if start.elapsed() < deadline => {
                let _ = e;
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => panic!("servise bağlanılamadı: {e}"),
        }
    }
}

#[test]
fn protokol_uctan_uca() {
    let pipe = format!(r"\\.\pipe\MONIQ-test-{}", std::process::id());
    let data = std::env::temp_dir().join(format!("moniq-ipc-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    // SAFETY: bu test ikilisinde ortam değişkenini okuyan başka iş parçacığı yok (tek test).
    unsafe { std::env::set_var("MONIQ_PIPE", &pipe) };

    let child = Command::new(env!("CARGO_BIN_EXE_moniq-service"))
        .args(["console", "--interval", "250"])
        .env("MONIQ_PIPE", &pipe)
        .env("MONIQ_DATA_DIR", &data)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("servis başlatılamadı");
    let _service = Service(child);

    let (mut c, welcome) = connect(Duration::from_secs(30));
    let Response::Welcome { protocol, product, epoch, .. } = welcome else { panic!("Welcome beklendi: {welcome:?}") };
    assert_eq!((protocol, product.as_str()), (PROTOCOL, "MONIQ"));

    // Motor algılamayı bitirene kadar anlık görüntü hazır olmayabilir.
    let start = Instant::now();
    let snap = loop {
        match c.call(&Request::Snapshot) {
            Ok(Response::Snapshot(s)) if s.tick > 0 => break s,
            _ if start.elapsed() < Duration::from_secs(60) => std::thread::sleep(Duration::from_millis(250)),
            other => panic!("anlık görüntü alınamadı: {other:?}"),
        }
    };
    assert_eq!(snap.epoch, epoch);
    assert_eq!(snap.interval_ms, 250);
    assert!(!snap.providers.is_empty());
    assert!(snap.inventory.devices.iter().any(|d| d.id.as_str() == "computer"));

    // Uzun yoklama yeni bir tik döndürmeli.
    match c.call(&Request::Next { after_tick: snap.tick, timeout_ms: 5000 }).unwrap() {
        Response::Update(u) => assert!(u.tick > snap.tick && u.epoch == snap.epoch),
        r => panic!("Update beklendi: {r:?}"),
    }

    // Geçmiş: var olan sensör için en çok istenen kadar örnek, olmayan için hata.
    if !snap.sensors.is_empty() {
        match c.call(&Request::History { index: 0, samples: 5 }).unwrap() {
            Response::History { values, interval_ms, .. } => assert!(values.len() <= 5 && interval_ms == 250),
            r => panic!("History beklendi: {r:?}"),
        }
    }
    assert!(c.call(&Request::History { index: u32::MAX, samples: 5 }).is_err());

    assert!(matches!(c.call(&Request::ResetStats).unwrap(), Response::Ok));

    // Ayarlar: sınır dışı aralık kırpılır, bilinmeyen sağlayıcı atılır; değişiklik dosyaya yazılır
    // ve sağlayıcı değişikliği motoru yeniden kurar (yeni epoch).
    let Response::Config { config, providers } = c.call(&Request::GetConfig).unwrap() else { panic!("Config beklendi") };
    assert_eq!(config.interval_ms, 250);
    assert!(providers.iter().any(|p| p == "smart"));
    let want = ServiceConfig { interval_ms: 50, disabled_providers: vec!["smart".into(), "yok-boyle-bir-saglayici".into()], pci_ids_update: true };
    let Response::Config { config, .. } = c.call(&Request::SetConfig { config: want }).unwrap() else { panic!("Config beklendi") };
    assert_eq!(config, ServiceConfig { interval_ms: 250, disabled_providers: vec!["smart".into()], pci_ids_update: true });
    let saved: ServiceConfig = serde_json::from_str(&std::fs::read_to_string(data.join("config.json")).expect("ayar dosyası yazılmadı")).unwrap();
    assert_eq!(saved, config);
    let start = Instant::now();
    let rebuilt = loop {
        match c.call(&Request::Snapshot) {
            Ok(Response::Snapshot(s)) if s.epoch != epoch && s.tick > 0 => break s,
            _ if start.elapsed() < Duration::from_secs(60) => std::thread::sleep(Duration::from_millis(250)),
            other => panic!("yeniden kurulum görülmedi: {other:?}"),
        }
    };
    assert!(rebuilt.providers.iter().any(|p| p.name == "smart" && p.status == moniq_model::ProviderStatus::Disabled));

    // systemInfo bilgi ağacı.
    match c.call(&Request::SystemInfo).unwrap() {
        Response::SystemInfo(info) => {
            assert_eq!(info.root.id, "computer");
            assert!(info.root.children.iter().any(|n| n.id == "cpu"));
        }
        r => panic!("SystemInfo beklendi: {r:?}"),
    }

    // Yanlış protokol sürümüyle el sıkışma reddedilir.
    let f = std::fs::OpenOptions::new().read(true).write(true).open(&pipe).unwrap();
    let mut old = Client::new(f);
    assert!(old.call(&Request::Hello { protocol: PROTOCOL - 1 }).is_err());

    drop(c);
    drop(_service);
    let _ = std::fs::remove_dir_all(&data);
}
