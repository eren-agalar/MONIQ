//! Servis bağlantısı: anlık görüntüyü alır, delta güncellemeleri uygular ve arayüze olay olarak iletir.
//! Servis yoksa ya da koparsa önce kısa aralıklarla, sonra 2 saniyede bir yeniden dener; durum "moniq://link" olayıyla bildirilir.
//! Ana pencere tüm değişiklikleri alır; yardımcı pencereler (overlay, compact) yalnızca abone oldukları
//! sensörlerin değişikliklerini alır (`set_subscription`). Servise tek bağlantı açılır.

use moniq_ipc::{Client, Request, Response, ServiceConfig, Snapshot, Update};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

#[derive(Clone, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Link {
    Connecting,
    Connected { service_version: String },
    Disconnected { error: String },
}

pub struct Shared {
    state: Mutex<(Link, Option<Snapshot>)>,
    /// Pencere etiketi → abone olunan sensör indeksleri.
    subs: Mutex<HashMap<String, BTreeSet<u32>>>,
}

impl Default for Shared {
    fn default() -> Self {
        Self { state: Mutex::new((Link::Connecting, None)), subs: Mutex::new(HashMap::new()) }
    }
}

impl Shared {
    pub fn unsubscribe(&self, label: &str) {
        self.subs.lock().unwrap_or_else(|e| e.into_inner()).remove(label);
    }

    pub fn snapshot(&self) -> Option<Snapshot> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).1.clone()
    }
}

#[derive(Serialize)]
pub struct ConfigReply {
    config: ServiceConfig,
    /// Servisin bildiği tüm sağlayıcılar (kapalılar dahil).
    providers: Vec<String>,
}

/// Servis ayarları için kısa bağlantı.
fn config_call(req: Request) -> Result<ConfigReply, String> {
    let (mut c, _) = Client::connect().map_err(describe)?;
    match c.call(&req).map_err(|e| e.to_string())? {
        Response::Config { config, providers } => Ok(ConfigReply { config, providers }),
        _ => Err("beklenmeyen yanıt".into()),
    }
}

#[tauri::command]
pub async fn get_service_config() -> Result<ConfigReply, String> {
    tauri::async_runtime::spawn_blocking(|| config_call(Request::GetConfig)).await.map_err(|e| e.to_string())?
}

/// Servis ayarlarını uygular; servis bunları kendi ayar dosyasında saklar.
#[tauri::command]
pub async fn set_service_config(config: ServiceConfig) -> Result<ConfigReply, String> {
    tauri::async_runtime::spawn_blocking(move || config_call(Request::SetConfig { config })).await.map_err(|e| e.to_string())?
}

/// systemInfo bilgi ağacı: servis istek üzerine toplar.
#[tauri::command]
pub async fn system_info() -> Result<moniq_model::SystemInfo, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let (mut c, _) = Client::connect().map_err(describe)?;
        match c.call(&Request::SystemInfo).map_err(|e| e.to_string())? {
            Response::SystemInfo(info) => Ok(*info),
            Response::Error { message } => Err(message),
            _ => Err("beklenmeyen yanıt".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Yardımcı pencere hangi sensörlerin güncellemelerini alacağını bildirir.
#[tauri::command]
pub fn set_subscription(window: WebviewWindow, shared: State<'_, Shared>, sensors: Vec<u32>) {
    shared.subs.lock().unwrap_or_else(|e| e.into_inner()).insert(window.label().to_string(), sensors.into_iter().collect());
}

#[derive(Serialize)]
pub struct History {
    interval_ms: u32,
    values: Vec<Option<f32>>,
}

/// Bir sensörün servis tarafındaki geçmişi (sparkline ilk doluluğu için). Ayrı kısa bağlantı açar.
#[tauri::command]
pub async fn history(index: u32, samples: u32) -> Result<History, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (mut c, _) = Client::connect().map_err(describe)?;
        match c.call(&Request::History { index, samples }).map_err(|e| e.to_string())? {
            Response::History { interval_ms, values, .. } => Ok(History { interval_ms, values }),
            Response::Error { message } => Err(message),
            _ => Err("beklenmeyen yanıt".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ana pencereye tam güncelleme, abonelere yalnızca kendi sensörleri (değişen yoksa olay gönderilmez).
fn dispatch(app: &AppHandle, u: &Update) {
    let _ = app.emit_to("main", "moniq://update", u);
    let subs = app.state::<Shared>().subs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for (label, set) in subs {
        if let Some(f) = filter_update(u, &set) {
            let _ = app.emit_to(label.as_str(), "moniq://update", f);
        }
    }
}

/// Abonenin göreceği güncelleme: yalnızca seçili sensörler; ne değişen ne sağlayıcı durumu varsa None.
fn filter_update(u: &Update, set: &BTreeSet<u32>) -> Option<Update> {
    let changed: Vec<_> = u.changed.iter().filter(|(i, _)| set.contains(i)).cloned().collect();
    (!changed.is_empty() || u.providers.is_some()).then(|| Update { changed, ..u.clone() })
}

#[derive(Serialize)]
pub struct CurrentState {
    link: Link,
    snapshot: Option<Snapshot>,
}

#[tauri::command]
pub fn current_state(shared: State<'_, Shared>) -> CurrentState {
    let s = shared.state.lock().unwrap_or_else(|e| e.into_inner());
    CurrentState { link: s.0.clone(), snapshot: s.1.clone() }
}

#[tauri::command]
pub async fn reset_stats() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let (mut c, _) = Client::connect().map_err(describe)?;
        c.call(&Request::ResetStats).map(|_| ()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn describe(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "servis çalışmıyor (pipe bulunamadı).".into(),
        std::io::ErrorKind::PermissionDenied => "servise erişim izni yok.".into(),
        _ => e.to_string(),
    }
}

fn set_link(app: &AppHandle, link: Link) {
    if let Link::Disconnected { .. } = link {
        app.state::<Shared>().state.lock().unwrap_or_else(|e| e.into_inner()).1 = None;
        crate::tray::refresh(app, None);
    }
    app.state::<Shared>().state.lock().unwrap_or_else(|e| e.into_inner()).0 = link.clone();
    let _ = app.emit("moniq://link", link);
}

/// Bağlantı oturumu: kopana kadar güncellemeleri iletir.
fn session(app: &AppHandle) -> Result<(), String> {
    let (mut client, welcome) = Client::connect().map_err(describe)?;
    let version = match welcome {
        Response::Welcome { service_version, .. } => service_version,
        _ => return Err("beklenmeyen el sıkışma yanıtı".into()),
    };
    set_link(app, Link::Connected { service_version: version });
    let Response::Snapshot(snap) = client.call(&Request::Snapshot).map_err(|e| e.to_string())? else {
        return Err("beklenmeyen yanıt".into());
    };
    let mut snap = *snap;
    let _ = app.emit("moniq://snapshot", &snap);
    app.state::<Shared>().state.lock().unwrap_or_else(|e| e.into_inner()).1 = Some(snap.clone());
    crate::tray::refresh(app, Some(&snap));
    loop {
        let Response::Update(u) = client.call(&Request::Next { after_tick: snap.tick, timeout_ms: 5000 }).map_err(|e| e.to_string())? else {
            return Err("beklenmeyen yanıt".into());
        };
        if u.epoch != snap.epoch {
            return Ok(()); // servis yeniden başladı ya da motor yeniden kuruldu: yeni anlık görüntü
        }
        for (i, s) in &u.changed {
            if let Some(x) = snap.sensors.get_mut(*i as usize) {
                x.sample = *s;
            }
        }
        if let Some(p) = &u.providers {
            snap.providers = p.clone();
        }
        snap.tick = u.tick;
        snap.uptime_s = u.uptime_s;
        app.state::<Shared>().state.lock().unwrap_or_else(|e| e.into_inner()).1 = Some(snap.clone());
        crate::tray::refresh(app, Some(&snap));
        dispatch(app, &u);
    }
}

/// Yeniden deneme aralığı: servis açılışta henüz hazır değilse kısa aralıklarla (ilk ~2 sn), sonra 2 saniyede bir.
fn retry_delay(failures: u32) -> Duration {
    if failures < 8 { Duration::from_millis(250) } else { Duration::from_secs(2) }
}

pub fn spawn(app: AppHandle) {
    std::thread::Builder::new()
        .name("service-link".into())
        .spawn(move || {
            let mut failures = 0u32;
            loop {
                match session(&app) {
                    Ok(()) => failures = 0,
                    Err(e) => {
                        set_link(&app, Link::Disconnected { error: e });
                        std::thread::sleep(retry_delay(failures));
                        failures = failures.saturating_add(1);
                    }
                }
            }
        })
        .expect("bağlantı iş parçacığı başlatılamadı");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yeniden_deneme_araligi() {
        assert_eq!(retry_delay(0), Duration::from_millis(250));
        assert_eq!(retry_delay(7), Duration::from_millis(250));
        assert_eq!(retry_delay(8), Duration::from_secs(2));
    }
    use moniq_ipc::Sample;

    #[test]
    fn abone_yalnizca_secili_sensorleri_alir() {
        let smp = |v| Sample { value: Some(v), ..Default::default() };
        let u = Update { epoch: 1, tick: 7, uptime_s: 7, changed: vec![(0, smp(1.0)), (3, smp(2.0)), (9, smp(3.0))], providers: None };
        let f = filter_update(&u, &BTreeSet::from([3, 4])).unwrap();
        assert_eq!(f.changed, vec![(3, smp(2.0))]);
        assert_eq!((f.tick, f.epoch), (7, 1));
        assert!(filter_update(&u, &BTreeSet::from([5])).is_none());
        assert!(filter_update(&u, &BTreeSet::new()).is_none());
    }
}
