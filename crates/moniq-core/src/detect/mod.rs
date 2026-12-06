//! Hardware Detection Engine: cihaz envanterini tek seferde çıkarır.
//!
//! Her kaynak bağımsızdır; biri başarısız olursa diğerleri yine çalışır ve
//! hata `Inventory::issues` içine yazılır. Bilinmeyen bilgi uydurulmaz.

pub mod cpu;
pub mod gpu;
#[cfg(windows)]
pub mod net;
pub mod smbios;
pub mod storage;

use crate::identity::{self, IdAllocator};
use moniq_model::{DetectionIssue, Device, DeviceId, DeviceKind, Inventory};

fn issue(inv: &mut Inventory, source: &str, message: impl Into<String>) {
    inv.issues.push(DetectionIssue { source: source.into(), message: message.into() });
}

fn mb_to_text(mb: u64) -> String {
    if mb >= 1024 && mb.is_multiple_of(1024) { format!("{} GB", mb / 1024) } else { format!("{mb} MB") }
}

pub fn bytes_to_text(b: u64) -> String {
    const GB: f64 = 1_000_000_000.0;
    let gb = b as f64 / GB;
    if gb >= 1000.0 { format!("{:.2} TB", gb / 1000.0) } else { format!("{gb:.1} GB") }
}

fn bytes_to_gib_text(b: u64) -> String {
    format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
}

/// Bu makinenin envanterini çıkarır.
#[cfg(windows)]
pub fn detect_inventory() -> Inventory {
    let mut inv = Inventory::default();
    let mut ids = IdAllocator::default();

    let computer_id = DeviceId::new("computer");
    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Bilgisayar".into());
    inv.devices.push(Device::new(computer_id.clone(), DeviceKind::Computer, host, None));

    // --- SMBIOS: anakart, BIOS, işlemci soketi, bellek modülleri ---
    let table = match smbios::read_raw_table() {
        Ok(raw) => smbios::Table::from_rsmb(&raw).or_else(|| {
            issue(&mut inv, "smbios", "SMBIOS tablosu ayrıştırılamadı");
            None
        }),
        Err(e) => {
            issue(&mut inv, "smbios", e);
            None
        }
    };
    let structs = table.as_ref().map(|t| t.structures()).unwrap_or_default();
    let first = |k: u8| structs.iter().find(|s| s.kind == k);

    // Anakart
    {
        let board = first(2);
        let system = first(1);
        let bios = first(0);
        let manufacturer = board.and_then(|s| s.string(4)).or_else(|| system.and_then(|s| s.string(4)));
        let product = board.and_then(|s| s.string(5)).or_else(|| system.and_then(|s| s.string(5)));
        let name = match (&manufacturer, &product) {
            (Some(m), Some(p)) => format!("{m} {p}"),
            (None, Some(p)) => p.clone(),
            (Some(m), None) => m.clone(),
            (None, None) => "Anakart".into(),
        };
        let mut d = Device::new(ids.alloc("motherboard".into()), DeviceKind::Motherboard, name, Some(computer_id.clone()));
        if let Some(b) = board {
            d.prop("Manufacturer", b.string(4).unwrap_or_default())
                .prop("Model", b.string(5).unwrap_or_default())
                .prop("Revision", b.string(6).unwrap_or_default());
        }
        if let Some(s) = system {
            d.prop("System Manufacturer", s.string(4).unwrap_or_default()).prop("System Product", s.string(5).unwrap_or_default());
        }
        if let Some(b) = bios {
            d.prop("BIOS Vendor", b.string(4).unwrap_or_default())
                .prop("BIOS Version", b.string(5).unwrap_or_default())
                .prop("BIOS Date", b.string(8).unwrap_or_default());
        }
        if let Some(t) = &table {
            d.prop("SMBIOS Version", format!("{}.{}", t.major, t.minor));
        }
        inv.devices.push(d);
    }

    // İşlemci
    {
        let cpuid = cpu::read_cpuid();
        let topo = match cpu::read_topology() {
            Ok(t) => Some(t),
            Err(e) => {
                issue(&mut inv, "cpu-topology", e);
                None
            }
        };
        let sockets: Vec<_> = structs
            .iter()
            .filter(|s| s.kind == 4 && s.byte(0x18).is_some_and(|st| st & 0x40 != 0)) // CPU Socket Populated
            .collect();
        let packages = topo.as_ref().map_or(1, |t| t.packages.max(1));
        for p in 0..packages {
            let name = if cpuid.brand.is_empty() { format!("İşlemci #{p}") } else { cpuid.brand.clone() };
            let mut d = Device::new(ids.alloc(format!("cpu/{p}")), DeviceKind::Cpu, name, Some(computer_id.clone()));
            d.prop("Vendor", cpuid.vendor.clone()).prop("Family / Model / Stepping", format!("{:X}h / {:X}h / {}", cpuid.family, cpuid.model, cpuid.stepping));
            if let Some(t) = &topo {
                // Çok soketli sistemde sayılar soketler arasında eşit bölünür (Windows paket başına vermez).
                d.prop("Cores", (t.cores / packages).to_string()).prop("Threads", (t.threads / packages).to_string());
                if cpuid.hybrid && t.cores_by_efficiency_class.len() > 1 {
                    let parts: Vec<String> =
                        t.cores_by_efficiency_class.iter().enumerate().map(|(i, (_, n))| format!("{n} {}", if i == 0 { "P" } else { "E" })).collect();
                    d.prop("Core Types", parts.join(" + "));
                }
            }
            if let Some(s) = sockets.get(p as usize) {
                d.prop("Socket", s.string(0x04).unwrap_or_default());
                if let Some(mhz) = s.word(0x14).filter(|&v| v > 0) {
                    d.prop("Max Speed (SMBIOS)", format!("{mhz} MHz"));
                }
            }
            d.prop("Instructions", cpuid.features.join(", "));
            inv.devices.push(d);
        }
    }

    // Bellek
    {
        let mut d = Device::new(ids.alloc("memory".into()), DeviceKind::Memory, "Bellek", Some(computer_id.clone()));
        if let Some(total) = total_physical_memory() {
            d.name = format!("Bellek ({})", bytes_to_gib_text(total));
            d.prop("Total (OS)", bytes_to_gib_text(total));
        }
        let slots: u32 = structs.iter().filter(|s| s.kind == 16).filter_map(|s| s.word(0x0D)).map(u32::from).sum();
        let modules: Vec<_> = structs.iter().filter(|s| s.kind == 17 && smbios::memory_size_mb(s).is_some()).collect();
        if slots > 0 {
            d.prop("Slots", format!("{} / {}", modules.len(), slots));
        }
        let mem_id = d.id.clone();
        inv.devices.push(d);

        for m in modules {
            let locator = m.string(0x10).or_else(|| m.string(0x11)).unwrap_or_else(|| format!("Handle {:04X}", m.handle));
            let part = m.string(0x1A);
            let size = smbios::memory_size_mb(m).unwrap_or(0);
            let mtype = m.byte(0x12).and_then(smbios::memory_type_name);
            let (mfr, serial) = (m.string(0x17), m.string(0x18));
            let name = match (&part, mtype) {
                // Sensör ağacındaki adı: üretici, parça numarası ve seri numarası.
                (Some(p), _) if mfr.is_some() => match &serial {
                    Some(s) => format!("{} {p} ({s})", mfr.as_deref().unwrap_or_default()),
                    None => format!("{} {p}", mfr.as_deref().unwrap_or_default()),
                },
                (Some(p), Some(t)) => format!("{locator}: {} {t} {p}", mb_to_text(size)),
                (None, Some(t)) => format!("{locator}: {} {t}", mb_to_text(size)),
                _ => format!("{locator}: {}", mb_to_text(size)),
            };
            let mut md = Device::new(ids.alloc(format!("memory/dimm/{}", identity::slug(&locator))), DeviceKind::MemoryModule, name, Some(mem_id.clone()));
            md.prop("Slot", locator.clone())
                .prop("Size", mb_to_text(size))
                .prop("Type", mtype.unwrap_or_default())
                .prop("Manufacturer", mfr.unwrap_or_default())
                .prop("Part Number", part.unwrap_or_default())
                .prop("Serial", serial.unwrap_or_default());
            if let Some(v) = m.word(0x15).filter(|&v| v > 0 && v != 0xFFFF) {
                md.prop("Speed (rated)", format!("{v} MT/s"));
            }
            if let Some(v) = m.word(0x20).filter(|&v| v > 0 && v != 0xFFFF) {
                md.prop("Speed (configured)", format!("{v} MT/s"));
            }
            if let Some(mv) = m.word(0x26).filter(|&v| v > 0) {
                md.prop("Voltage (configured)", format!("{:.3} V", f64::from(mv) / 1000.0));
            }
            inv.devices.push(md);
        }
    }

    // GPU
    match gpu::enumerate() {
        Ok(gpus) => {
            let gpu_ids = gpu::assign_ids(&gpus);
            for (g, id) in gpus.into_iter().zip(gpu_ids) {
                let mut d = Device::new(id, DeviceKind::Gpu, g.name.clone(), Some(computer_id.clone()));
                d.prop("Vendor", gpu::vendor_name(g.vendor_id).map_or_else(|| format!("{:04X}", g.vendor_id), str::to_owned))
                    .prop("PCI ID", format!("{:04X}:{:04X} SUBSYS {:08X} REV {:02X}", g.vendor_id, g.device_id, g.subsys_id, g.revision));
                if g.dedicated_vram > 0 {
                    d.prop("Dedicated Memory", bytes_to_gib_text(g.dedicated_vram));
                }
                d.prop("Shared Memory", bytes_to_gib_text(g.shared_memory)).prop("Driver Version", g.driver_version.unwrap_or_default());
                inv.devices.push(d);
            }
        }
        Err(e) => issue(&mut inv, "gpu-dxgi", e),
    }

    // Diskler
    let (disks, disk_issues) = storage::enumerate();
    for e in disk_issues {
        issue(&mut inv, "storage", e);
    }
    for k in disks {
        let mut d = Device::new(
            ids.alloc(identity::disk_id(k.serial.as_deref(), k.model.as_deref(), k.index)),
            DeviceKind::Storage,
            k.display_name(),
            Some(computer_id.clone()),
        );
        d.prop("Physical Drive", k.index.to_string())
            .prop("Interface", k.bus.unwrap_or_default())
            .prop("Media", k.media().unwrap_or_default())
            .prop("Capacity", k.size_bytes.map(bytes_to_text).unwrap_or_default())
            .prop("Firmware", k.firmware.clone().unwrap_or_default())
            .prop("Serial", k.serial.clone().unwrap_or_default());
        if k.removable {
            d.prop("Removable", "Yes");
        }
        inv.devices.push(d);
    }

    // Ağ bağdaştırıcıları (bağlı olanlar)
    match net::enumerate() {
        Ok(list) => {
            for a in list {
                let mut d = Device::new(
                    ids.alloc(format!("net/{}", identity::slug(a.guid.trim_matches(|c| c == '{' || c == '}')))),
                    DeviceKind::Network,
                    a.description.clone(),
                    Some(computer_id.clone()),
                );
                d.prop("Connection", a.friendly.clone()).prop("MAC Address", a.mac.clone()).prop("Interface LUID", a.luid.to_string());
                if let Some(s) = a.speed_bps {
                    d.prop("Link Speed", format!("{} Mbps", s / 1_000_000));
                }
                inv.devices.push(d);
            }
        }
        Err(e) => issue(&mut inv, "network", e),
    }

    inv
}

#[cfg(windows)]
fn total_physical_memory() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength doğru ayarlı yapı veriliyor.
    unsafe { GlobalMemoryStatusEx(&mut m).ok().map(|_| m.ullTotalPhys) }
}

#[cfg(not(windows))]
pub fn detect_inventory() -> Inventory {
    let mut inv = Inventory::default();
    issue(&mut inv, "platform", "MONIQ yalnızca Windows'u destekler");
    inv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_text() {
        assert_eq!(mb_to_text(16384), "16 GB");
        assert_eq!(mb_to_text(1500), "1500 MB");
        assert_eq!(bytes_to_text(2_000_398_934_016), "2.00 TB");
        assert_eq!(bytes_to_text(500_107_862_016), "500.1 GB");
    }
}
