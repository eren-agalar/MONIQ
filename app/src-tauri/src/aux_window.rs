//! Yardımcı pencereler: Mini Overlay (çerçevesiz, her zaman üstte, saydam, görev çubuğunda yok) ve
//! Compact Sensor View (dar yan panel). İkisi de aynı arayüz paketini `window.__MONIQ_VIEW__` ile açar.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Pencereyi açar; zaten açıksa öne getirir.
#[tauri::command]
pub async fn open_aux(app: AppHandle, kind: String) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(&kind) {
        w.show().map_err(|e| e.to_string())?;
        return w.set_focus().map_err(|e| e.to_string());
    }
    let script = format!("window.__MONIQ_VIEW__ = {kind:?};");
    let b = WebviewWindowBuilder::new(&app, &kind, WebviewUrl::App("index.html".into())).initialization_script(&script);
    let b = match kind.as_str() {
        "overlay" => b
            .title("MONIQ Overlay")
            .inner_size(230.0, 150.0)
            .min_inner_size(120.0, 40.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true),
        "compact" => b.title("MONIQ Compact").inner_size(300.0, 480.0).min_inner_size(180.0, 120.0),
        _ => return Err(format!("bilinmeyen pencere: {kind}")),
    };
    b.build().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn close_aux(app: AppHandle, kind: String) -> Result<(), String> {
    match app.get_webview_window(&kind) {
        Some(w) => w.close().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}
