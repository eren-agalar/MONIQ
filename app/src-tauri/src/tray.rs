//! Bildirim alanı (tepsi) simgeleri.
//!
//! - Ana simge: her zaman vardır; sol tık ana pencereyi gösterir, menü Göster / Mini Overlay /
//!   Compact View / Çıkış sunar. "Kapatınca tepsiye küçült" açıksa ana pencere kapatılınca gizlenir.
//! - Sensör simgeleri: kullanıcının seçtiği sensörlerin değeri simgeye yazılır (en fazla
//!   `MAX_SENSORS`). Değer yoksa ya da servis bağlı değilse "--" gösterilir; değer uydurulmaz.
//!   Simge yalnızca metin ya da renk değişince yeniden çizilir.

use moniq_ipc::Snapshot;
use moniq_model::Unit;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State};

pub const MAX_SENSORS: usize = 6;
const MAIN_ID: &str = "main";
const SIZE: u32 = 32;

#[derive(Clone, Deserialize)]
pub struct TraySensor {
    /// Kalıcı sensör kimliği (SensorDescriptor.id).
    pub id: String,
    /// Zemin rengi, "#rrggbb".
    pub color: String,
}

#[derive(Default)]
pub struct TrayState {
    pub close_to_tray: AtomicBool,
    items: Mutex<Vec<TraySensor>>,
    fahrenheit: AtomicBool,
    /// Simge kimliği → son çizilen (metin, renk, ipucu).
    drawn: Mutex<HashMap<String, (String, String, String)>>,
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn on_click(app: &AppHandle, e: &TrayIconEvent) {
    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
        show_main(app);
    }
}

pub fn create_main(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .item(&MenuItemBuilder::with_id("show", "Göster").build(app)?)
        .item(&MenuItemBuilder::with_id("overlay", "Mini Overlay").build(app)?)
        .item(&MenuItemBuilder::with_id("compact", "Compact View").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("quit", "Çıkış").build(app)?)
        .build()?;
    let mut b = TrayIconBuilder::with_id(MAIN_ID)
        .tooltip(moniq_ipc::brand::PRODUCT_NAME)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "show" => show_main(app),
            kind @ ("overlay" | "compact") => {
                // Pencere oluşturma ana iş parçacığını bekletmesin diye ayrı görevde.
                let (app, kind) = (app.clone(), kind.to_string());
                tauri::async_runtime::spawn(async move {
                    let _ = crate::aux_window::open_aux(app, kind).await;
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|t, e| on_click(t.app_handle(), &e));
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

/// Ana pencere kapatılınca gizlensin mi.
#[tauri::command]
pub fn set_close_to_tray(state: State<'_, TrayState>, enabled: bool) {
    state.close_to_tray.store(enabled, Ordering::Relaxed);
}

/// Sensör simgelerini ayarlar: listede olmayanlar kaldırılır, yeniler eklenir.
#[tauri::command]
pub fn set_tray_sensors(app: AppHandle, state: State<'_, TrayState>, sensors: Vec<TraySensor>, fahrenheit: bool) -> Result<(), String> {
    let mut sensors = sensors;
    sensors.truncate(MAX_SENSORS);
    if sensors.iter().any(|s| parse_color(&s.color).is_none()) {
        return Err("renk #rrggbb biçiminde olmalı".into());
    }
    state.fahrenheit.store(fahrenheit, Ordering::Relaxed);
    let old = std::mem::replace(&mut *state.items.lock().unwrap_or_else(|e| e.into_inner()), sensors.clone());
    let mut drawn = state.drawn.lock().unwrap_or_else(|e| e.into_inner());
    for o in old.iter().filter(|o| !sensors.iter().any(|s| s.id == o.id)) {
        let id = icon_id(&o.id);
        let _ = app.remove_tray_by_id(&id);
        drawn.remove(&id);
    }
    drawn.clear(); // birim/renk değişmiş olabilir: hepsi yeniden çizilsin
    for s in sensors.iter().filter(|s| app.tray_by_id(&icon_id(&s.id)).is_none()) {
        let rgba = render("--", parse_color(&s.color).unwrap_or([0, 0, 0]));
        TrayIconBuilder::with_id(icon_id(&s.id))
            .icon(Image::new_owned(rgba, SIZE, SIZE))
            .on_tray_icon_event(|t, e| on_click(t.app_handle(), &e))
            .build(&app)
            .map_err(|e| e.to_string())?;
    }
    drop(drawn);
    refresh(&app, app.state::<crate::link::Shared>().snapshot().as_ref());
    Ok(())
}

fn icon_id(sensor: &str) -> String {
    format!("s:{sensor}")
}

/// Sensör simgelerini güncel değerlerle yeniden çizer (`None`: servis bağlı değil).
pub fn refresh(app: &AppHandle, snap: Option<&Snapshot>) {
    let state = app.state::<TrayState>();
    let items = state.items.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if items.is_empty() {
        return;
    }
    let f = state.fahrenheit.load(Ordering::Relaxed);
    let mut drawn = state.drawn.lock().unwrap_or_else(|e| e.into_inner());
    for item in items {
        let sensor = snap.and_then(|s| s.sensors.iter().find(|x| x.desc.id.0 == item.id));
        let (text, tip) = match (snap, sensor) {
            (None, _) => ("--".to_string(), format!("{}: servis bağlantısı yok", item.id)),
            (Some(_), None) => ("--".to_string(), format!("{}: sensör bulunamadı", item.id)),
            (Some(_), Some(s)) => match s.sample.value {
                Some(v) => {
                    let (v, sym) = convert(v, s.desc.unit, f);
                    let stale = if s.sample.stale { " (eski)" } else { "" };
                    (short_text(v, s.desc.unit), format!("{}: {:.*} {sym}{stale}", s.desc.label, s.desc.unit.decimals(), v))
                }
                None => ("--".to_string(), format!("{}: değer yok", s.desc.label)),
            },
        };
        let id = icon_id(&item.id);
        let key = (text.clone(), item.color.clone(), tip.clone());
        if drawn.get(&id) == Some(&key) {
            continue;
        }
        let Some(tray) = app.tray_by_id(&id) else { continue };
        let _ = tray.set_icon(Some(Image::new_owned(render(&text, parse_color(&item.color).unwrap_or([0, 0, 0])), SIZE, SIZE)));
        // Windows ipucu sınırı 127 karakter.
        let _ = tray.set_tooltip(Some(tip.chars().take(127).collect::<String>()));
        drawn.insert(id, key);
    }
}

fn convert(v: f64, unit: Unit, fahrenheit: bool) -> (f64, &'static str) {
    match unit {
        Unit::Celsius if fahrenheit => (v * 9.0 / 5.0 + 32.0, "°F"),
        u => (v, u.symbol()),
    }
}

/// Simgeye sığan en fazla dört karakter: küçük değerlerde ondalık, büyüklerde tam sayı ya da "k".
fn short_text(v: f64, unit: Unit) -> String {
    let a = v.abs();
    if a >= 9999.5 {
        format!("{:.0}k", v / 1000.0)
    } else if a < 10.0 && unit == Unit::Volt {
        format!("{v:.2}")
    } else if a < 10.0 && unit.decimals() > 0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

fn parse_color(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

/// 3×5 piksellik yazı tipi; her satır 3 bit (soldan sağa). Nokta 1 piksel genişliğinde.
fn glyph(c: char) -> Option<(u32, [u8; 5])> {
    let g = match c {
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [7, 1, 7, 4, 7],
        '3' => [7, 1, 7, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '5' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 1, 1, 1],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        '-' => [0, 0, 7, 0, 0],
        'k' => [4, 5, 6, 5, 5],
        '.' => return Some((1, [0, 0, 0, 0, 1])),
        _ => return None,
    };
    Some((3, g))
}

/// Metni renkli kare zemine çizer (RGBA, SIZE×SIZE). Yazı rengi zemine göre siyah ya da beyaz.
fn render(text: &str, bg: [u8; 3]) -> Vec<u8> {
    let glyphs: Vec<_> = text.chars().filter_map(glyph).collect();
    let width: u32 = glyphs.iter().map(|g| g.0).sum::<u32>() + glyphs.len().saturating_sub(1) as u32;
    let scale = (1..=6).rev().find(|s| width * s <= SIZE - 2 && 5 * s <= SIZE - 2).unwrap_or(1);
    let luma = 0.299 * f64::from(bg[0]) + 0.587 * f64::from(bg[1]) + 0.114 * f64::from(bg[2]);
    let fg = if luma > 140.0 { [0, 0, 0] } else { [255, 255, 255] };
    let mut px = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for _ in 0..SIZE * SIZE {
        px.extend_from_slice(&[bg[0], bg[1], bg[2], 255]);
    }
    let x0 = (SIZE - width * scale) / 2;
    let y0 = (SIZE - 5 * scale) / 2;
    let mut x = x0;
    for (w, rows) in glyphs {
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..w {
                if bits >> (w - 1 - col) & 1 == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let (px_x, px_y) = (x + col * scale + dx, y0 + row as u32 * scale + dy);
                        let i = ((px_y * SIZE + px_x) * 4) as usize;
                        px[i..i + 3].copy_from_slice(&fg);
                    }
                }
            }
        }
        x += (w + 1) * scale;
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kisa_metin_dort_karaktere_sigar() {
        assert_eq!(short_text(45.3, Unit::Celsius), "45");
        assert_eq!(short_text(4654.0, Unit::MegaHertz), "4654");
        assert_eq!(short_text(1.254, Unit::Volt), "1.25");
        assert_eq!(short_text(3.04, Unit::Percent), "3.0");
        assert_eq!(short_text(12345.0, Unit::Rpm), "12k");
        assert_eq!(short_text(-5.0, Unit::Count), "-5");
    }

    #[test]
    fn cizim_boyutu_ve_renk() {
        let px = render("45", [255, 255, 255]);
        assert_eq!(px.len(), (SIZE * SIZE * 4) as usize);
        // Beyaz zeminde yazı siyah: en az bir siyah piksel var.
        assert!(px.chunks(4).any(|p| p[..3] == [0, 0, 0]));
        assert_eq!(parse_color("#9de511"), Some([0x9d, 0xe5, 0x11]));
        assert_eq!(parse_color("9de511"), None);
    }
}
