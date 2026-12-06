//! İşletim sistemi sayaçları (yönetici gerekmez):
//! - ACPI termal bölgeleri (PDH `Thermal Zone Information`, Kelvin): anakart altında, ACPI adıyla (ör. `\_TZ.TZ10`).
//! - Disk etkinliği ve aktarım hızı (PDH `PhysicalDisk`) ile birim doluluk/boş alan (PDH `LogicalDisk`).
//!   PhysicalDisk örnek adı "0 C:" biçimindedir: disk numarası envanterdeki "Physical Drive" ile eşlenir.
//! - Ağ indirme/yükleme hızı (GetIfEntry2 bayt sayaçlarının farkı).

use super::Provider;
use super::pdh::PdhQuery;
use moniq_model::{DeviceId, DeviceKind, Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId, SensorKind, Unit};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

const PRIORITY: u8 = 20;

#[derive(Clone, Debug, PartialEq)]
enum Src {
    /// Termal bölge örnek adı.
    Zone(String),
    /// PhysicalDisk örneği: etkinlik, okuma, yazma.
    Activity(String),
    Read(String),
    Write(String),
    /// LogicalDisk örneği ("C:"): doluluk yüzdesi ve boş alan.
    Used(String),
    Free(String),
    NetDown(u64),
    NetUp(u64),
}

struct Counters {
    zone: usize,
    /// Anlık sayaç: örnek adlarını ilk toplamada verir (oran sayaçları vermez).
    queue: usize,
    idle: usize,
    read: usize,
    write: usize,
    free_pct: usize,
    free_mb: usize,
}

pub struct OsSystemProvider {
    query: Option<(PdhQuery, Counters)>,
    status: ProviderStatus,
    sensors: Vec<(SensorId, Src)>,
    /// Ağ arayüzü LUID → (önceki gelen, giden bayt, zaman)
    net_prev: HashMap<u64, (u64, u64, Instant)>,
}

impl OsSystemProvider {
    pub fn new() -> Self {
        Self { query: None, status: ProviderStatus::Unavailable("başlatılmadı".into()), sensors: Vec::new(), net_prev: HashMap::new() }
    }

    fn open() -> Result<(PdhQuery, Counters), String> {
        let mut q = PdhQuery::new()?;
        let c = Counters {
            zone: q.add(r"\Thermal Zone Information(*)\Temperature")?,
            queue: q.add(r"\PhysicalDisk(*)\Current Disk Queue Length")?,
            idle: q.add(r"\PhysicalDisk(*)\% Idle Time")?,
            read: q.add(r"\PhysicalDisk(*)\Disk Read Bytes/sec")?,
            write: q.add(r"\PhysicalDisk(*)\Disk Write Bytes/sec")?,
            free_pct: q.add(r"\LogicalDisk(*)\% Free Space")?,
            free_mb: q.add(r"\LogicalDisk(*)\Free Megabytes")?,
        };
        q.collect()?;
        Ok((q, c))
    }
}

impl Default for OsSystemProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// "0 C: D:" → (0, ["C:", "D:"]); "_Total" → None.
fn disk_instance(name: &str) -> Option<(u32, Vec<String>)> {
    let mut it = name.split_whitespace();
    let n = it.next()?.parse().ok()?;
    Some((n, it.map(str::to_owned).collect()))
}

fn sensor(device: &DeviceId, kind: SensorKind, unit: Unit, key: &str, label: String, group: Option<&str>) -> SensorDescriptor {
    SensorDescriptor {
        id: SensorId::new(device, kind, &crate::identity::slug(key)),
        device: device.clone(),
        kind,
        unit,
        label,
        group: group.map(str::to_owned),
        priority: PRIORITY,
    }
}

fn if_octets(luid: u64) -> Option<(u64, u64)> {
    use windows::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    let mut row = MIB_IF_ROW2::default();
    row.InterfaceLuid.Value = luid;
    // SAFETY: satırın LUID alanı ayarlı yerel yapı verilir.
    unsafe { GetIfEntry2(&mut row).ok().ok()? };
    Some((row.InOctets, row.OutOctets))
}

impl Provider for OsSystemProvider {
    fn name(&self) -> &'static str {
        "os-system"
    }

    fn discover(&mut self, inv: &Inventory) -> Vec<SensorDescriptor> {
        let (q, c) = match Self::open() {
            Ok(v) => v,
            Err(e) => {
                self.status = ProviderStatus::Unavailable(e);
                return Vec::new();
            }
        };
        let mut out = Vec::new();
        let prop = |d: &moniq_model::Device, k: &str| d.properties.iter().find(|p| p.key == k).map(|p| p.value.clone());

        // Termal bölgeler: anlık sayaç, ilk toplamadan sonra değer verir.
        if let Some(board) = inv.devices.iter().find(|d| d.kind == DeviceKind::Motherboard) {
            for (name, k) in q.array(c.zone, true) {
                if k > 0.0 {
                    let d = sensor(&board.id, SensorKind::Temperature, Unit::Celsius, &format!("acpi {name}"), name.clone(), None);
                    self.sensors.push((d.id.clone(), Src::Zone(name)));
                    out.push(d);
                }
            }
        }

        // Diskler: oran sayaçları ilk toplamada değer vermez; örnek adları yüzde/boş alan sayaçlarından da alınır.
        let instances: Vec<(u32, Vec<String>)> = q.array(c.queue, true).iter().filter_map(|(n, _)| disk_instance(n)).collect();
        for d in inv.devices.iter().filter(|d| d.kind == DeviceKind::Storage) {
            let Some(index) = prop(d, "Physical Drive").and_then(|v| v.parse::<u32>().ok()) else { continue };
            let Some((_, letters)) = instances.iter().find(|(n, _)| *n == index) else { continue };
            let inst = std::iter::once(index.to_string()).chain(letters.iter().cloned()).collect::<Vec<_>>().join(" ");
            for l in letters {
                let lower = l.to_lowercase();
                let used = sensor(&d.id, SensorKind::Load, Unit::Percent, &format!("used {l}"), format!("Used Space ({lower})"), None);
                let free = sensor(&d.id, SensorKind::Data, Unit::GigaByte, &format!("free {l}"), format!("Available Capacity ({lower})"), None);
                self.sensors.push((used.id.clone(), Src::Used(l.clone())));
                self.sensors.push((free.id.clone(), Src::Free(l.clone())));
                out.extend([used, free]);
            }
            let act = sensor(&d.id, SensorKind::Load, Unit::Percent, "activity", "Activity".into(), None);
            let rd = sensor(&d.id, SensorKind::Other, Unit::MegaBytePerSecond, "read-rate", "Read Rate".into(), Some("Speed"));
            let wr = sensor(&d.id, SensorKind::Other, Unit::MegaBytePerSecond, "write-rate", "Write Rate".into(), Some("Speed"));
            self.sensors.push((act.id.clone(), Src::Activity(inst.clone())));
            self.sensors.push((rd.id.clone(), Src::Read(inst.clone())));
            self.sensors.push((wr.id.clone(), Src::Write(inst)));
            out.extend([act, rd, wr]);
        }

        // Ağ: GetIfEntry2 okunabilen bağdaştırıcılar.
        for d in inv.devices.iter().filter(|d| d.kind == DeviceKind::Network) {
            let Some(luid) = prop(d, "Interface LUID").and_then(|v| v.parse::<u64>().ok()) else { continue };
            let Some((i, o)) = if_octets(luid) else { continue };
            self.net_prev.insert(luid, (i, o, Instant::now()));
            let down = sensor(&d.id, SensorKind::Other, Unit::MegaBitPerSecond, "download", "Download Speed".into(), Some("Speed"));
            let up = sensor(&d.id, SensorKind::Other, Unit::MegaBitPerSecond, "upload", "Upload Speed".into(), Some("Speed"));
            self.sensors.push((down.id.clone(), Src::NetDown(luid)));
            self.sensors.push((up.id.clone(), Src::NetUp(luid)));
            out.extend([down, up]);
        }

        self.status = if out.is_empty() { ProviderStatus::Unavailable("okunabilir sayaç yok".into()) } else { ProviderStatus::Active };
        self.query = Some((q, c));
        out
    }

    fn activate(&mut self, owned: &HashSet<SensorId>) {
        self.sensors.retain(|(id, _)| owned.contains(id));
        if self.sensors.is_empty() {
            self.query = None;
        }
    }

    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        let Some((q, c)) = &mut self.query else { return };
        if let Err(e) = q.collect() {
            out.extend(self.sensors.iter().map(|(id, _)| (id.clone(), Reading::Failed(e.clone()))));
            return;
        }
        let map = |idx: usize| q.array(idx, true).into_iter().collect::<HashMap<String, f64>>();
        let (zone, idle, read, write, free_pct, free_mb) = (map(c.zone), map(c.idle), map(c.read), map(c.write), map(c.free_pct), map(c.free_mb));
        let now = Instant::now();
        let mut net: HashMap<u64, Option<(f64, f64)>> = HashMap::new();
        for (_, src) in &self.sensors {
            if let Src::NetDown(l) | Src::NetUp(l) = src
                && !net.contains_key(l)
            {
                let rate = if_octets(*l).and_then(|(i, o)| {
                    let prev = self.net_prev.insert(*l, (i, o, now));
                    let (pi, po, pt) = prev?;
                    let dt = now.duration_since(pt).as_secs_f64();
                    (dt > 0.0).then(|| (i.saturating_sub(pi) as f64 * 8.0 / 1e6 / dt, o.saturating_sub(po) as f64 * 8.0 / 1e6 / dt))
                });
                net.insert(*l, rate);
            }
        }
        for (id, src) in &self.sensors {
            let v = match src {
                Src::Zone(n) => zone.get(n).map(|k| k - 273.15),
                Src::Activity(n) => idle.get(n).map(|i| (100.0 - i).clamp(0.0, 100.0)),
                Src::Read(n) => read.get(n).map(|b| b / 1_048_576.0),
                Src::Write(n) => write.get(n).map(|b| b / 1_048_576.0),
                Src::Used(l) => free_pct.get(l).map(|f| 100.0 - f),
                Src::Free(l) => free_mb.get(l).map(|m| m / 1024.0),
                Src::NetDown(l) => net.get(l).copied().flatten().map(|r| r.0),
                Src::NetUp(l) => net.get(l).copied().flatten().map(|r| r.1),
            };
            out.push((id.clone(), v.map_or_else(|| Reading::Failed("sayaç değer vermedi".into()), Reading::Value)));
        }
    }

    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_ornek_adi() {
        assert_eq!(disk_instance("0 C:"), Some((0, vec!["C:".into()])));
        assert_eq!(disk_instance("2 D: E:"), Some((2, vec!["D:".into(), "E:".into()])));
        assert_eq!(disk_instance("3"), Some((3, vec![])));
        assert_eq!(disk_instance("_Total"), None);
    }
}
