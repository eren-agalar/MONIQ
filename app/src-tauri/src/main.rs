//! MONIQ masaüstü kabuğu: arayüzü barındırır ve sensör servisine pipe ile bağlanır.
//! Motoru kendisi çalıştırmaz ve yönetici yetkisi istemez.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

mod autostart;
mod aux_window;
mod link;
mod tray;
mod updater;

/// Kullanıcının kaydetme iletişim kutusunda seçtiği yol için uzantı denetimi.
fn checked_path<'a>(path: &'a str, allowed: &[&str]) -> Result<&'a std::path::Path, String> {
    let p = std::path::Path::new(path);
    match p.extension().and_then(|e| e.to_str()) {
        Some(e) if allowed.iter().any(|a| e.eq_ignore_ascii_case(a)) => Ok(p),
        _ => Err(format!("yalnızca {} dosyası yazılabilir", allowed.join("/"))),
    }
}

/// "Save Monitoring Data" (.txt) ve log başlığı (.csv): dosyayı baştan yazar.
#[tauri::command]
fn write_text_file(path: String, contents: String) -> Result<(), String> {
    std::fs::write(checked_path(&path, &["txt", "csv"])?, contents).map_err(|e| e.to_string())
}

/// Sensör logu: her tikte satır ekler. Yalnızca .csv.
#[tauri::command]
fn append_text_file(path: String, contents: String) -> Result<(), String> {
    use std::io::Write;
    let p = checked_path(&path, &["csv"])?;
    let mut f = std::fs::OpenOptions::new().append(true).open(p).map_err(|e| e.to_string())?;
    f.write_all(contents.as_bytes()).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updater::Pending::default())
        .manage(link::Shared::default())
        .manage(tray::TrayState::default())
        .invoke_handler(tauri::generate_handler![
            link::current_state,
            link::reset_stats,
            link::set_subscription,
            link::history,
            link::get_service_config,
            link::set_service_config,
            link::system_info,
            tray::set_close_to_tray,
            tray::set_tray_sensors,
            autostart::get_autostart,
            autostart::set_autostart,
            aux_window::open_aux,
            aux_window::close_aux,
            write_text_file,
            append_text_file,
            updater::check_update,
            updater::install_update
        ])
        .on_window_event(|w, e| match e {
            tauri::WindowEvent::Destroyed => w.app_handle().state::<link::Shared>().unsubscribe(w.label()),
            tauri::WindowEvent::CloseRequested { api, .. }
                if w.label() == "main" && w.app_handle().state::<tray::TrayState>().close_to_tray.load(std::sync::atomic::Ordering::Relaxed) =>
            {
                api.prevent_close();
                let _ = w.hide();
            }
            _ => {}
        })
        .setup(|app| {
            tray::create_main(app.handle())?;
            // Ana pencere gizli oluşturulur; Windows ile başlatıldıysa tepside bekler.
            if !std::env::args().any(|a| a == autostart::MINIMIZED_ARG) {
                tray::show_main(app.handle());
            }
            link::spawn(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("uygulama başlatılamadı");
}
