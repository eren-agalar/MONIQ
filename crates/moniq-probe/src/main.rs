//! moniq-probe: algılama motorunu ve sensör motorunu komut satırından çalıştırır.
//!
//! Kullanım:
//!   moniq-probe                       cihaz ağacı
//!   moniq-probe --json                cihaz ağacı (JSON)
//!   moniq-probe --sysinfo [--json]    systemInfo bilgi ağacı
//!   moniq-probe --sensors [--ticks N] N tik (varsayılan 3) okuyup sensör tablosunu yazar
//!   moniq-probe --record N [--interval MS]  N tiklik okuma kaydı (JSON, replay testleri için)
//!   moniq-probe --watch               her saniye yeniler (Ctrl+C ile çık)
//!   moniq-probe ... --interval MS     tik aralığı (varsayılan 1000 ms)
//!   moniq-probe --service [--ticks N | --watch]  motoru kendisi çalıştırmaz, servise pipe ile bağlanır

use moniq_core::engine::Engine;
use moniq_ipc::{Client, ProviderInfo, Request, Response, Sample, SensorInfo, Snapshot};
use moniq_model::{Device, DeviceId, Inventory, ProviderStatus};
use std::collections::BTreeMap;
use std::time::Duration;

fn arg_value(args: &[String], name: &str) -> Option<u64> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    if has("--service") {
        if let Err(e) = service_mode(has("--watch"), arg_value(&args, "--ticks").unwrap_or(3).max(1)) {
            eprintln!("servis: {e}");
            std::process::exit(1);
        }
        return;
    }
    if has("--sysinfo") {
        let info = moniq_core::sysinfo::collect();
        if has("--json") {
            println!("{}", serde_json::to_string_pretty(&info).unwrap_or_default());
        } else {
            print_info(&info.root, 0);
            for i in &info.issues {
                println!("! {}: {}", i.source, i.message);
            }
            println!("({} ms)", info.elapsed_ms);
        }
        return;
    }
    let inv = moniq_core::detect_inventory();

    if let Some(n) = arg_value(&args, "--record") {
        let interval = Duration::from_millis(arg_value(&args, "--interval").unwrap_or(1000).max(100));
        let mut engine = Engine::new(&inv, moniq_core::providers::default_providers());
        let mut rec = moniq_core::providers::replay::Recording { interval_ms: interval.as_millis() as u32, ..Default::default() };
        for i in 0..n.max(1) {
            engine.tick();
            if i == 0 {
                rec.descriptors = engine.sensors().map(|s| s.desc.clone()).collect();
            }
            // Bu tikte okunamayan (eskimiş) değer kayda boş yazılır.
            let row = rec.descriptors.iter().map(|d| engine.sensors().find(|s| s.desc.id == d.id).and_then(|s| s.value.filter(|_| !s.stale))).collect();
            rec.ticks.push(row);
            if i + 1 < n {
                std::thread::sleep(interval);
            }
        }
        println!("{}", serde_json::to_string(&rec).unwrap_or_default());
        return;
    }

    if has("--sensors") || has("--watch") {
        let interval = Duration::from_millis(arg_value(&args, "--interval").unwrap_or(1000).max(100));
        let mut engine = Engine::new(&inv, moniq_core::providers::default_providers());
        if has("--watch") {
            loop {
                engine.tick();
                print!("\x1b[2J\x1b[H");
                print_engine(&inv, &engine);
                std::thread::sleep(interval);
            }
        }
        let ticks = arg_value(&args, "--ticks").unwrap_or(3).max(1);
        for i in 0..ticks {
            engine.tick();
            if i + 1 < ticks {
                std::thread::sleep(interval);
            }
        }
        print_engine(&inv, &engine);
        return;
    }

    if has("--json") {
        match serde_json::to_string_pretty(&inv) {
            Ok(s) => println!("{s}"),
            Err(e) => {
                eprintln!("JSON üretilemedi: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    for root in inv.roots() {
        print_tree(&inv, root, 0);
    }
    print_issues(&inv);
}

/// Servise bağlanır; anlık görüntüyü alır, ardından yalnızca değişenleri (delta) uygular.
fn service_mode(watch: bool, ticks: u64) -> std::io::Result<()> {
    let (mut client, welcome) = Client::connect()?;
    if let Response::Welcome { product, service_version, .. } = &welcome {
        eprintln!("bağlandı: {product} servisi {service_version}");
    }
    let Response::Snapshot(snap) = client.call(&Request::Snapshot)? else { return Err(std::io::Error::other("beklenmeyen yanıt")) };
    let mut snap: Snapshot = *snap;
    let mut updates = 0u64;
    let mut changed_total = 0usize;
    loop {
        if watch {
            print!("\x1b[2J\x1b[H");
            print_sensors(&snap.inventory, &snap.sensors, &snap.providers, snap.uptime_s);
        } else if updates >= ticks {
            print_sensors(&snap.inventory, &snap.sensors, &snap.providers, snap.uptime_s);
            println!("\nservis: tik {}, {updates} güncellemede {changed_total} sensör değişikliği alındı (delta)", snap.tick);
            return Ok(());
        }
        let Response::Update(u) = client.call(&Request::Next { after_tick: snap.tick, timeout_ms: 5000 })? else {
            return Err(std::io::Error::other("beklenmeyen yanıt"));
        };
        if u.epoch != snap.epoch {
            return Err(std::io::Error::other("servis yeniden başladı"));
        }
        updates += 1;
        changed_total += u.changed.len();
        for (i, sample) in u.changed {
            if let Some(s) = snap.sensors.get_mut(i as usize) {
                s.sample = sample;
            }
        }
        if let Some(p) = u.providers {
            snap.providers = p;
        }
        snap.tick = u.tick;
        snap.uptime_s = u.uptime_s;
    }
}

fn print_issues(inv: &Inventory) {
    if !inv.issues.is_empty() {
        println!("\nAlgılama uyarıları:");
        for i in &inv.issues {
            println!("  [{}] {}", i.source, i.message);
        }
    }
}

fn print_tree(inv: &Inventory, d: &Device, depth: usize) {
    let pad = "  ".repeat(depth);
    println!("{pad}{} ({:?}, {})", d.name, d.kind, d.id);
    let key_w = d.properties.iter().map(|p| p.key.chars().count()).max().unwrap_or(0);
    for p in &d.properties {
        println!("{pad}    {:<key_w$}  {}", p.key, p.value);
    }
    let id: &DeviceId = &d.id;
    for c in inv.children(id) {
        print_tree(inv, c, depth + 1);
    }
}

fn print_engine(inv: &Inventory, engine: &Engine) {
    let sensors: Vec<SensorInfo> = engine
        .sensors()
        .map(|s| SensorInfo {
            desc: s.desc.clone(),
            owner: s.owner.to_owned(),
            sample: Sample { value: s.value, stale: s.stale, min: s.stats.map(|x| x.min), max: s.stats.map(|x| x.max), avg: s.stats.map(|x| x.avg()) },
        })
        .collect();
    let notes: BTreeMap<_, _> = engine.provider_notes().into_iter().collect();
    let providers: Vec<ProviderInfo> = engine
        .provider_statuses()
        .into_iter()
        .map(|(n, status)| ProviderInfo { name: n.to_owned(), status, notes: notes.get(n).cloned().unwrap_or_default() })
        .collect();
    print_sensors(inv, &sensors, &providers, engine.uptime().as_secs());
}

fn fmt(s: &SensorInfo, v: Option<f64>) -> String {
    match v {
        Some(v) => format!("{:.*} {}", s.desc.unit.decimals(), v, s.desc.unit.symbol()),
        None => "—".into(),
    }
}

fn print_sensors(inv: &Inventory, sensors: &[SensorInfo], providers: &[ProviderInfo], up: u64) {
    println!("{} sensörleri — çalışma süresi {}:{:02}:{:02}\n", moniq_ipc::brand::PRODUCT_NAME, up / 3600, up / 60 % 60, up % 60);
    println!("{:<42} {:>12} {:>12} {:>12} {:>12}  kaynak", "Sensor", "Current", "Minimum", "Maximum", "Average");
    for dev in &inv.devices {
        let mut rows: Vec<&SensorInfo> = sensors.iter().filter(|s| s.desc.device == dev.id).collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|a, b| (a.desc.group.is_some(), &a.desc.group, a.desc.kind).cmp(&(b.desc.group.is_some(), &b.desc.group, b.desc.kind)));
        println!("\n▾ {}", dev.name);
        let mut group: Option<&str> = None;
        for s in rows {
            if s.desc.group.as_deref() != group {
                group = s.desc.group.as_deref();
                if let Some(g) = group {
                    println!("  ▾ {g}");
                }
            }
            let indent = if group.is_some() { "      " } else { "    " };
            let label: String = format!("{indent}{}", s.desc.label).chars().take(42).collect();
            let x = s.sample;
            let cur = if x.stale { format!("({})", fmt(s, x.value)) } else { fmt(s, x.value) };
            println!("{:<42} {:>12} {:>12} {:>12} {:>12}  {}", label, cur, fmt(s, x.min), fmt(s, x.max), fmt(s, x.avg), s.owner);
        }
    }
    println!("\nSağlayıcılar:");
    for p in providers {
        let name = &p.name;
        match &p.status {
            ProviderStatus::Active => println!("  {name:<9} etkin"),
            ProviderStatus::Unavailable(r) => println!("  {name:<9} kullanılamıyor: {r}"),
            ProviderStatus::Disabled => println!("  {name:<9} kapalı"),
        }
        for n in &p.notes {
            println!("  {:<9}   - {n}", "");
        }
    }
    println!("\n(parantez içindeki değer: son tikte okunamadı, son geçerli değer)");
    print_issues(inv);
}

fn print_info(n: &moniq_model::InfoNode, depth: usize) {
    let pad = "  ".repeat(depth);
    println!("{pad}+ {}", n.label);
    for s in &n.sections {
        println!("{pad}    [{}]", s.title);
        for r in &s.rows {
            println!("{pad}      {:<34} {}", r.key, r.value);
        }
    }
    for c in &n.children {
        print_info(c, depth + 1);
    }
}
