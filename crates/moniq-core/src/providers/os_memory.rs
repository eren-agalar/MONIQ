//! Bellek kullanımı: `GlobalMemoryStatusEx` (yetki gerektirmez).
//!
//! "Virtual" değerler Windows'un taahhüt (commit) sayaçlarıdır: sınır = RAM + sayfa dosyası.

use super::Provider;
use moniq_model::{DeviceId, DeviceKind, Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId, SensorKind, Unit};
use std::collections::HashSet;

const PRIORITY: u8 = 20;
const GB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    PhysUsed,
    PhysAvail,
    PhysLoad,
    VirtUsed,
    VirtAvail,
    VirtLoad,
}

const FIELDS: [(Field, SensorKind, &str, &str); 6] = [
    (Field::PhysUsed, SensorKind::Data, "physical-used", "Used Physical Memory"),
    (Field::PhysAvail, SensorKind::Data, "physical-available", "Available Physical Memory"),
    (Field::PhysLoad, SensorKind::Load, "physical", "Physical Memory Load"),
    (Field::VirtUsed, SensorKind::Data, "virtual-committed", "Committed Virtual Memory"),
    (Field::VirtAvail, SensorKind::Data, "virtual-available", "Available Virtual Memory"),
    (Field::VirtLoad, SensorKind::Load, "virtual", "Virtual Memory Load"),
];

/// (toplam fiziksel, boş fiziksel, taahhüt sınırı, boş taahhüt) bayt.
#[derive(Clone, Copy, Debug)]
pub struct MemStatus {
    pub phys_total: u64,
    pub phys_avail: u64,
    pub commit_limit: u64,
    pub commit_avail: u64,
}

fn value(f: Field, m: &MemStatus) -> Option<f64> {
    let pct = |used: u64, total: u64| (total > 0).then(|| used as f64 * 100.0 / total as f64);
    let phys_used = || m.phys_total.checked_sub(m.phys_avail);
    let virt_used = || m.commit_limit.checked_sub(m.commit_avail);
    match f {
        Field::PhysUsed => Some(phys_used()? as f64 / GB),
        Field::PhysAvail => Some(m.phys_avail as f64 / GB),
        Field::PhysLoad => pct(phys_used()?, m.phys_total),
        Field::VirtUsed => Some(virt_used()? as f64 / GB),
        Field::VirtAvail => Some(m.commit_avail as f64 / GB),
        Field::VirtLoad => pct(virt_used()?, m.commit_limit),
    }
}

fn read_status() -> Result<MemStatus, String> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: dwLength ayarlı, yapı çağrı boyunca yaşar.
    unsafe { GlobalMemoryStatusEx(&mut m) }.map_err(|e| format!("GlobalMemoryStatusEx: {e}"))?;
    Ok(MemStatus { phys_total: m.ullTotalPhys, phys_avail: m.ullAvailPhys, commit_limit: m.ullTotalPageFile, commit_avail: m.ullAvailPageFile })
}

pub struct OsMemoryProvider {
    status: ProviderStatus,
    sensors: Vec<(SensorId, Field)>,
}

impl OsMemoryProvider {
    pub fn new() -> Self {
        Self { status: ProviderStatus::Unavailable("başlatılmadı".into()), sensors: Vec::new() }
    }
}

impl Default for OsMemoryProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for OsMemoryProvider {
    fn name(&self) -> &'static str {
        "os-memory"
    }

    fn discover(&mut self, inv: &Inventory) -> Vec<SensorDescriptor> {
        // Bellek kullanımı anakart altında gösterilir (modüllerin kendi sensörleri ayrı cihazlardadır);
        // anakart algılanamadıysa bellek cihazına bağlanır.
        let pick = |k: DeviceKind| inv.devices.iter().find(|d| d.kind == k).map(|d| d.id.clone());
        let Some(device) = pick(DeviceKind::Motherboard).or_else(|| pick(DeviceKind::Memory)) else {
            self.status = ProviderStatus::Unavailable("bellek cihazı algılanmadı".into());
            return Vec::new();
        };
        let m = match read_status() {
            Ok(m) => m,
            Err(e) => {
                self.status = ProviderStatus::Unavailable(e);
                return Vec::new();
            }
        };
        let out = descriptors(&device, &m);
        self.sensors = out.iter().map(|(d, f)| (d.id.clone(), *f)).collect();
        self.status = ProviderStatus::Active;
        out.into_iter().map(|(d, _)| d).collect()
    }

    fn activate(&mut self, owned: &HashSet<SensorId>) {
        self.sensors.retain(|(id, _)| owned.contains(id));
    }

    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        if self.sensors.is_empty() {
            return;
        }
        let m = read_status();
        for (id, f) in &self.sensors {
            let r = match &m {
                Ok(m) => value(*f, m).map_or_else(|| Reading::Failed("tutarsız bellek sayacı".into()), Reading::Value),
                Err(e) => Reading::Failed(e.clone()),
            };
            out.push((id.clone(), r));
        }
    }

    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }
}

fn descriptors(device: &DeviceId, m: &MemStatus) -> Vec<(SensorDescriptor, Field)> {
    FIELDS
        .iter()
        .filter(|(f, ..)| value(*f, m).is_some())
        .map(|&(f, kind, key, label)| {
            let unit = if kind == SensorKind::Data { Unit::GigaByte } else { Unit::Percent };
            let d = SensorDescriptor {
                id: SensorId::new(device, kind, key),
                device: device.clone(),
                kind,
                unit,
                label: label.into(),
                group: None,
                priority: PRIORITY,
            };
            (d, f)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_usage() {
        let g = 1024 * 1024 * 1024u64;
        let m = MemStatus { phys_total: 16 * g, phys_avail: 4 * g, commit_limit: 32 * g, commit_avail: 8 * g };
        assert_eq!(value(Field::PhysUsed, &m), Some(12.0));
        assert_eq!(value(Field::PhysLoad, &m), Some(75.0));
        assert_eq!(value(Field::VirtLoad, &m), Some(75.0));
        let ds = descriptors(&DeviceId::new("memory"), &m);
        assert_eq!(ds.len(), 6);
        assert_eq!(ds[2].0.id.0, "memory/load/physical");
    }

    #[test]
    fn inconsistent_counters_are_not_published() {
        let m = MemStatus { phys_total: 0, phys_avail: 0, commit_limit: 10, commit_avail: 20 };
        let ds = descriptors(&DeviceId::new("memory"), &m);
        let ids: Vec<&str> = ds.iter().map(|(d, _)| d.id.0.as_str()).collect();
        assert_eq!(ids, ["memory/data/physical-used", "memory/data/physical-available", "memory/data/virtual-available"]);
    }
}
