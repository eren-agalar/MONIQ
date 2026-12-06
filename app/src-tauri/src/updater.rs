//! Uygulama güncellemesi (tauri-plugin-updater, GitHub Releases'taki latest.json).
//! Yalnızca haber verir: denetim yeni sürümü bildirir, indirme ve kurulum kullanıcı istediğinde yapılır.
//! Paket, tauri.conf.json'daki ortak anahtarla imzası doğrulanmadan kurulmaz.

use std::sync::Mutex;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Son denetimde bulunan, henüz kurulmamış güncelleme.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(serde::Serialize)]
pub struct UpdateInfo {
    version: String,
    current: String,
    notes: Option<String>,
    date: Option<String>,
}

#[tauri::command]
pub async fn check_update(app: AppHandle, pending: State<'_, Pending>) -> Result<Option<UpdateInfo>, String> {
    let update = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone(),
        date: u.date.map(|d| d.date().to_string()),
    });
    *pending.0.lock().map_err(|e| e.to_string())? = update;
    Ok(info)
}

/// Bulunan güncellemeyi indirir, imzasını doğrular ve kurucuyu başlatır (Windows'ta uygulama kapanır).
#[tauri::command]
pub async fn install_update(pending: State<'_, Pending>) -> Result<(), String> {
    let update = pending.0.lock().map_err(|e| e.to_string())?.take().ok_or("önce güncelleme denetlenmeli")?;
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())
}
