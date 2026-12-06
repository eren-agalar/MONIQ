//! Motoru barındıran iş parçacığı ve istemcilerle paylaşılan durum.
//!
//! Motor tek bir iş parçacığında çalışır; her tikten sonra istemcilerin okuyacağı kopyayı
//! (`Published`) günceller ve bekleyen `Next` isteklerini uyandırır. İstemciler motoru
//! doğrudan çağırmaz; istatistik sıfırlama ve ayar değişikliği gibi komutlar kanal üzerinden gelir.
//!
//! Sağlayıcı aç/kapat motoru yeniden kurar: `epoch` değişir, istemciler yeni anlık görüntü ister.
//! Yalnızca aralık değişirse motor (ve istatistikler) korunur; geçmiş farklı aralıkla karışmasın diye
//! temizlenir ve yine `epoch` değişir (anlık görüntüdeki `interval_ms` güncellenir).

use crate::{info, warn};
use moniq_core::engine::{Engine, SensorState};
use moniq_core::history::History;
use moniq_ipc::{ProviderInfo, Sample, SensorInfo, ServiceConfig, Snapshot, Update};
use moniq_model::{Inventory, ProviderStatus, SensorDescriptor};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Geçmiş kapasitesi (tik). 1 s aralıkta son 1 saat.
pub const HISTORY_CAPACITY: usize = 3600;
/// Kaynak, denetim ve okuma süresi logunun varsayılan aralığı.
pub const REPORT_EVERY: Duration = Duration::from_secs(600);

pub enum Command {
    ResetStats(Sender<()>),
    SetConfig(ServiceConfig, Sender<Result<ServiceConfig, String>>),
    Stop,
}

pub struct Published {
    pub epoch: u64,
    pub tick: u64,
    pub interval_ms: u32,
    pub uptime_s: u64,
    pub inventory: Arc<Inventory>,
    pub descs: Arc<Vec<(SensorDescriptor, String)>>,
    pub samples: Vec<Sample>,
    pub changed: Vec<u64>,
    pub providers: Vec<ProviderInfo>,
    pub providers_changed: u64,
    /// Motor hazır olana kadar false (ilk tik).
    pub ready: bool,
}

pub struct Shared {
    pub published: Mutex<Published>,
    pub tick_cv: Condvar,
    pub history: RwLock<Option<History>>,
    pub commands: Mutex<Sender<Command>>,
    pub stopping: AtomicBool,
    /// Geçerli (uygulanmış) ayarlar.
    pub config: Mutex<ServiceConfig>,
    /// Bu platformdaki tüm sağlayıcıların adları, varsayılan sırayla.
    pub known_providers: Vec<&'static str>,
}

fn new_epoch(old: u64) -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    now.max(old + 1)
}

impl Shared {
    pub fn new(config: ServiceConfig, known_providers: Vec<&'static str>, commands: Sender<Command>) -> Arc<Self> {
        Arc::new(Self {
            published: Mutex::new(Published {
                epoch: new_epoch(0),
                tick: 0,
                interval_ms: config.interval_ms,
                uptime_s: 0,
                inventory: Arc::new(Inventory::default()),
                descs: Arc::new(Vec::new()),
                samples: Vec::new(),
                changed: Vec::new(),
                providers: Vec::new(),
                providers_changed: 0,
                ready: false,
            }),
            tick_cv: Condvar::new(),
            history: RwLock::new(None),
            commands: Mutex::new(commands),
            stopping: AtomicBool::new(false),
            config: Mutex::new(config),
            known_providers,
        })
    }

    /// Motor ilk tiki tamamlayana kadar (en fazla 60 s) bekler; algılama birkaç saniye sürebilir.
    pub fn snapshot(&self) -> Snapshot {
        let guard = self.published.lock().unwrap_or_else(|e| e.into_inner());
        let (p, _) = self
            .tick_cv
            .wait_timeout_while(guard, Duration::from_secs(60), |p| !p.ready && !self.stopping.load(Ordering::Relaxed))
            .unwrap_or_else(|e| e.into_inner());
        Snapshot {
            epoch: p.epoch,
            tick: p.tick,
            interval_ms: p.interval_ms,
            uptime_s: p.uptime_s,
            inventory: (*p.inventory).clone(),
            sensors: p.descs.iter().zip(&p.samples).map(|((d, o), s)| SensorInfo { desc: d.clone(), owner: o.clone(), sample: *s }).collect(),
            providers: p.providers.clone(),
        }
    }

    /// `after_tick`ten sonraki tiki bekler ve o tikten bu yana değişenleri döndürür.
    /// Motor yeniden kurulursa (`epoch` değişir) beklemeden döner.
    pub fn next(&self, after_tick: u64, timeout: Duration) -> Update {
        let guard = self.published.lock().unwrap_or_else(|e| e.into_inner());
        let epoch = guard.epoch;
        let (p, _) = self
            .tick_cv
            .wait_timeout_while(guard, timeout, |p| p.tick <= after_tick && p.epoch == epoch && !self.stopping.load(Ordering::Relaxed))
            .unwrap_or_else(|e| e.into_inner());
        Update {
            epoch: p.epoch,
            tick: p.tick,
            uptime_s: p.uptime_s,
            changed: p.changed.iter().zip(&p.samples).enumerate().filter(|(_, (c, _))| **c > after_tick).map(|(i, (_, s))| (i as u32, *s)).collect(),
            providers: (p.providers_changed > after_tick).then(|| p.providers.clone()),
        }
    }
}

fn sample(s: &SensorState) -> Sample {
    Sample { value: s.value, stale: s.stale, min: s.stats.map(|x| x.min), max: s.stats.map(|x| x.max), avg: s.stats.map(|x| x.avg()) }
}

/// Tüm bilinen sağlayıcılar varsayılan sırayla; motorda olmayanlar (kapatılanlar) `Disabled`.
fn providers(engine: &Engine, known: &[&'static str]) -> Vec<ProviderInfo> {
    let mut notes: BTreeMap<_, _> = engine.provider_notes().into_iter().collect();
    let mut statuses: BTreeMap<_, _> = engine.provider_statuses().into_iter().collect();
    known
        .iter()
        .map(|&name| ProviderInfo {
            name: name.to_owned(),
            status: statuses.remove(name).unwrap_or(ProviderStatus::Disabled),
            notes: notes.remove(name).unwrap_or_default(),
        })
        .collect()
}

/// systemInfo'nun en yavaş parçası olan SPD dökümünü motor hazır olduktan sonra arka planda okur;
/// arayüz systemInfo'yu açtığında sonuç önbellekte olur. Okuma yalnızca SMBus'tan okumadır.
fn prefetch_spd() {
    let spawned = std::thread::Builder::new().name("spd-prefetch".into()).spawn(|| {
        let t = Instant::now();
        match moniq_core::providers::lhm_bridge::read_spd_cached() {
            Ok(m) => info!("SPD önbelleğe alındı: {} modül ({} ms)", m.len(), t.elapsed().as_millis()),
            Err(e) => warn!("SPD önceden okunamadı (systemInfo açılınca yeniden denenir): {e}"),
        }
    });
    if let Err(e) = spawned {
        warn!("SPD okuma iş parçacığı başlatılamadı: {e}");
    }
}

fn build_engine(inv: &Inventory, config: &ServiceConfig) -> Engine {
    let providers = moniq_core::providers::default_providers().into_iter().filter(|p| !config.disabled_providers.iter().any(|d| d == p.name())).collect();
    Engine::new(inv, providers)
}

/// "Bir sensör, tek okuma" kanıtı: sahip dağılımı ve birden çok sağlayıcının önerdiği sensörler.
fn log_ownership(engine: &Engine) {
    let mut per_owner: BTreeMap<&str, usize> = BTreeMap::new();
    for s in engine.sensors() {
        *per_owner.entry(s.owner).or_default() += 1;
    }
    let total: usize = per_owner.values().sum();
    info!("sahiplik: {total} sensör, sağlayıcı başına {per_owner:?}");
    let owners: BTreeMap<_, _> = engine.sensors().map(|s| (&s.desc.id, s.owner)).collect();
    for (id, losers) in engine.contenders() {
        info!("sahiplik: {id} → okuyan {} | önerip okumayan {}", owners.get(id).copied().unwrap_or("?"), losers.join(", "));
    }
    for (name, status) in engine.provider_statuses() {
        info!("sağlayıcı {name}: {status:?}");
    }
    for (name, notes) in engine.provider_notes() {
        for n in notes {
            info!("sağlayıcı {name} notu: {n}");
        }
    }
}

/// Motoru çalıştırır; `Stop` komutu ya da `stopping` bayrağıyla döner.
pub fn run(shared: Arc<Shared>, commands: Receiver<Command>, report_every: Duration) {
    let started = Instant::now();
    let inv = moniq_core::detect_inventory();
    info!("donanım algılama: {} ms", started.elapsed().as_millis());
    for i in &inv.issues {
        warn!("algılama [{}]: {}", i.source, i.message);
    }
    let mut config = shared.config.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut usage = crate::usage::Sampler::new();
    let mut first = true;

    'rebuild: while !shared.stopping.load(Ordering::Relaxed) {
        if !first {
            // Bekleyen istemciler eski epoch ile uyanır ve yeni anlık görüntüyü motor hazır olunca alır.
            let mut p = shared.published.lock().unwrap_or_else(|e| e.into_inner());
            p.ready = false;
            p.epoch = new_epoch(p.epoch);
            drop(p);
            shared.tick_cv.notify_all();
        }
        let built = Instant::now();
        let mut engine = build_engine(&inv, &config);
        info!(
            "motor hazır: {} cihaz, {} sensör ({} ms), kapalı sağlayıcılar {:?}",
            inv.devices.len(),
            engine.sensors().count(),
            if first { started.elapsed() } else { built.elapsed() }.as_millis(),
            config.disabled_providers
        );
        info!("keşif süreleri: {}", engine.discover_times().iter().map(|(n, t)| format!("{n} {} ms", t.as_millis())).collect::<Vec<_>>().join(", "));
        if first {
            prefetch_spd();
        }
        log_ownership(&engine);
        first = false;

        let descs: Vec<(SensorDescriptor, String)> = engine.sensors().map(|s| (s.desc.clone(), s.owner.to_owned())).collect();
        let n = descs.len();
        {
            let mut p = shared.published.lock().unwrap_or_else(|e| e.into_inner());
            p.inventory = Arc::new(inv.clone());
            p.descs = Arc::new(descs);
            p.samples = vec![Sample::default(); n];
            p.changed = vec![0; n];
            p.interval_ms = config.interval_ms;
            p.tick = 0;
            p.providers = Vec::new();
        }
        *shared.history.write().unwrap_or_else(|e| e.into_inner()) = Some(History::new(n, HISTORY_CAPACITY));

        let mut interval = Duration::from_millis(u64::from(config.interval_ms));
        let mut last_providers = Vec::new();
        let mut next_report = Instant::now() + report_every;
        let mut deadline = Instant::now();
        while !shared.stopping.load(Ordering::Relaxed) {
            engine.tick();
            if let Some(h) = shared.history.write().unwrap_or_else(|e| e.into_inner()).as_mut() {
                h.record(&engine);
            }
            let prov = providers(&engine, &shared.known_providers);
            {
                let mut p = shared.published.lock().unwrap_or_else(|e| e.into_inner());
                p.tick = engine.current_tick();
                p.uptime_s = engine.uptime().as_secs();
                for (i, s) in engine.sensors().enumerate() {
                    p.samples[i] = sample(s);
                    p.changed[i] = s.changed_tick;
                }
                if prov != last_providers {
                    if !last_providers.is_empty() {
                        for (old, new) in last_providers.iter().zip(&prov) {
                            if old.status != new.status {
                                warn!("sağlayıcı {} durumu değişti: {:?} → {:?}", new.name, old.status, new.status);
                            }
                        }
                    }
                    p.providers = prov.clone();
                    p.providers_changed = engine.current_tick();
                    last_providers = prov;
                }
                p.ready = true;
            }
            shared.tick_cv.notify_all();

            if Instant::now() >= next_report {
                next_report += report_every;
                let a = engine.audit();
                info!("denetim: {} tik, {} okuma, sahipsiz okuma {}, aynı tikte çift okuma {}", a.ticks, a.readings, a.foreign, a.duplicates);
                info!("kaynak: {}", usage.report());
                let timings: Vec<String> = engine
                    .poll_timings(true)
                    .into_iter()
                    .map(|(n, t)| format!("{n} ort {:.2} ms en çok {:.2} ms", t.avg().as_secs_f64() * 1e3, t.max.as_secs_f64() * 1e3))
                    .collect();
                info!("okuma süresi: {}", timings.join(", "));
            }

            deadline += interval;
            let now = Instant::now();
            if deadline < now {
                deadline = now; // tik aralığını aşan okuma: biriktirmeden devam et
            }
            loop {
                match commands.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(Command::ResetStats(reply)) => {
                        engine.reset_stats();
                        info!("istatistikler sıfırlandı");
                        let _ = reply.send(());
                    }
                    Ok(Command::SetConfig(new, reply)) => {
                        let new = new.sanitized(&shared.known_providers);
                        if new == config {
                            let _ = reply.send(Ok(new));
                            continue;
                        }
                        if let Err(e) = crate::config::save(&new) {
                            warn!("{e}");
                            let _ = reply.send(Err(e));
                            continue;
                        }
                        info!(
                            "ayarlar değişti: aralık {} → {} ms, kapalı sağlayıcılar {:?} → {:?}",
                            config.interval_ms, new.interval_ms, config.disabled_providers, new.disabled_providers
                        );
                        let rebuild = new.disabled_providers != config.disabled_providers;
                        config = new.clone();
                        *shared.config.lock().unwrap_or_else(|e| e.into_inner()) = new.clone();
                        let _ = reply.send(Ok(new));
                        if rebuild {
                            let a = engine.audit();
                            info!("motor yeniden kuruluyor: {} tik, sahipsiz okuma {}, çift okuma {}", a.ticks, a.foreign, a.duplicates);
                            continue 'rebuild;
                        }
                        interval = Duration::from_millis(u64::from(config.interval_ms));
                        *shared.history.write().unwrap_or_else(|e| e.into_inner()) = Some(History::new(n, HISTORY_CAPACITY));
                        let mut p = shared.published.lock().unwrap_or_else(|e| e.into_inner());
                        p.interval_ms = config.interval_ms;
                        p.epoch = new_epoch(p.epoch);
                        drop(p);
                        shared.tick_cv.notify_all();
                        deadline = Instant::now();
                        break;
                    }
                    Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => {
                        shared.stopping.store(true, Ordering::Relaxed);
                        break;
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                }
            }
        }
        let a = engine.audit();
        info!("motor durdu: {} tik, sahipsiz okuma {}, çift okuma {}; {}", a.ticks, a.foreign, a.duplicates, usage.report());
    }
    shared.tick_cv.notify_all();
}
