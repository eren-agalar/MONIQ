//! Üreticiden bağımsız GPU sensörleri (her WDDM GPU'su için).
//!
//! - Kullanım ve bellek: PDH `GPU Engine` / `GPU Adapter Memory` sayaçları (Görev Yöneticisi'nin kaynağı).
//! - Sıcaklık, fan, saat: `D3DKMTQueryAdapterInfo` ADAPTERPERFDATA / NODEPERFDATA (WDDM 2.4+).
//!   Bu alanları sürücü doldurur; doldurmayan sürücüde sensör bildirilmez.
//!
//! Üreticinin kendi API'si (NVML) aynı ölçümü verirse orası daha yüksek öncelikle sahip olur.

use super::Provider;
use super::pdh::PdhQuery;
use crate::detect::gpu;
use moniq_model::{DeviceId, Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId, SensorKind, Unit};
use std::collections::{HashMap, HashSet};
use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_NODE_PERFDATA, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter,
    D3DKMTOpenAdapterFromLuid, D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERPERFDATA, KMTQAITYPE_NODEPERFDATA,
};
use windows::Win32::Foundation::LUID;

const PRIORITY: u8 = 10;

/// D3DKMT frekansını MHz'e çevirir. Belgeye göre birim Hz'dir (NVIDIA böyle verir); ancak
/// gözlemlenen AMD sürücüsü doğrudan MHz veriyor (ör. 600, 3000). Hz cinsinden gerçek bir
/// GPU frekansı 10^8'in altına düşmeyeceğinden 10^5'ten küçük değerler MHz kabul edilir.
fn freq_to_mhz(raw: u64) -> Option<f64> {
    match raw {
        0 => None,
        r if r < 100_000 => Some(r as f64),
        r => Some(r as f64 / 1e6),
    }
}

/// PDH örnek adlarındaki LUID biçimi: `luid_0x<High>_0x<Low>`.
fn luid_key(luid: (u32, i32)) -> String {
    format!("luid_0x{:08x}_0x{:08x}", luid.1 as u32, luid.0)
}

/// `pid_1234_luid_0x00000000_0x0000C3D1_phys_0_eng_3_engtype_VideoDecode` → (luid, motor anahtarı, tür)
fn parse_engine_instance(s: &str) -> Option<(String, String, String)> {
    let lower = s.to_ascii_lowercase();
    let l = lower.find("luid_")?;
    let luid = lower.get(l..l + 5 + 10 + 1 + 10)?.to_owned();
    let p = lower.find("_phys_")?;
    lower.find("_eng_")?;
    let t = s.find("_engtype_")?;
    let engine = lower[p..t].to_owned();
    Some((luid, engine, s[t + 9..].to_owned()))
}

/// Motor kullanımlarını adaptör başına toplar: (luid) → (motor → (tür, toplam %)).
fn aggregate_engines(items: &[(String, f64)]) -> HashMap<String, HashMap<String, (String, f64)>> {
    let mut m: HashMap<String, HashMap<String, (String, f64)>> = HashMap::new();
    for (name, v) in items {
        if let Some((luid, engine, kind)) = parse_engine_instance(name) {
            let e = m.entry(luid).or_default().entry(engine).or_insert((kind, 0.0));
            e.1 += v;
        }
    }
    m
}

struct Adapter {
    luid: String,
    handle: u32,
    device: DeviceId,
}

#[derive(Clone, Copy, PartialEq)]
enum Metric {
    LoadTotal,
    LoadEngine(&'static str),
    DedicatedUsed,
    SharedUsed,
    Temp,
    FanRpm,
    MemClock,
    CoreClock,
    CoreVoltage,
}

const ENGINE_TYPES: &[(&str, &str, &str)] = &[
    ("3D", "3d", "3D"),
    ("Copy", "copy", "Copy"),
    ("VideoDecode", "video-decode", "Video Decode"),
    ("VideoEncode", "video-encode", "Video Encode"),
    ("Compute_0", "compute", "Compute"),
];

pub struct D3dkmtProvider {
    status: ProviderStatus,
    adapters: Vec<Adapter>,
    query: Option<PdhQuery>,
    idx_engine: usize,
    idx_dedicated: usize,
    idx_shared: usize,
    entries: Vec<(SensorId, usize, Metric)>, // (sensör, adaptör indeksi, ölçüm)
}

impl D3dkmtProvider {
    pub fn new() -> Self {
        Self {
            status: ProviderStatus::Unavailable("başlatılmadı".into()),
            adapters: Vec::new(),
            query: None,
            idx_engine: 0,
            idx_dedicated: 0,
            idx_shared: 0,
            entries: Vec::new(),
        }
    }

    fn perf(&self, a: &Adapter) -> Option<D3DKMT_ADAPTER_PERFDATA> {
        let mut d = D3DKMT_ADAPTER_PERFDATA::default();
        query_info(a.handle, KMTQAITYPE_ADAPTERPERFDATA, &mut d).then_some(d)
    }

    fn node(&self, a: &Adapter) -> Option<D3DKMT_NODE_PERFDATA> {
        let mut d = D3DKMT_NODE_PERFDATA::default(); // NodeOrdinal 0 = genelde 3D motoru
        query_info(a.handle, KMTQAITYPE_NODEPERFDATA, &mut d).then_some(d)
    }

    fn read_kmt(&self, a: &Adapter, m: Metric) -> Option<f64> {
        match m {
            Metric::Temp => self.perf(a).map(|p| p.Temperature as f64 / 10.0).filter(|&t| t > 0.0),
            Metric::FanRpm => self.perf(a).map(|p| p.FanRPM as f64),
            Metric::MemClock => self.perf(a).and_then(|p| freq_to_mhz(p.MemoryFrequency)),
            Metric::CoreClock => self.node(a).and_then(|n| freq_to_mhz(n.Frequency)),
            Metric::CoreVoltage => self.node(a).map(|n| n.Voltage as f64 / 1000.0).filter(|v| (0.3..2.0).contains(v)),
            _ => None,
        }
    }
}

impl Default for D3dkmtProvider {
    fn default() -> Self {
        Self::new()
    }
}

fn query_info<T>(handle: u32, ty: windows::Wdk::Graphics::Direct3D::KMTQUERYADAPTERINFOTYPE, data: &mut T) -> bool {
    let mut q =
        D3DKMT_QUERYADAPTERINFO { hAdapter: handle, Type: ty, pPrivateDriverData: (data as *mut T).cast(), PrivateDriverDataSize: size_of::<T>() as u32 };
    // SAFETY: tampon T boyutunda ve çağrı boyunca yaşıyor.
    unsafe { D3DKMTQueryAdapterInfo(&mut q).is_ok() }
}

impl Drop for D3dkmtProvider {
    fn drop(&mut self) {
        for a in &self.adapters {
            let c = D3DKMT_CLOSEADAPTER { hAdapter: a.handle };
            // SAFETY: tanıtıcı bir kez kapatılır.
            unsafe {
                let _ = D3DKMTCloseAdapter(&c);
            }
        }
    }
}

impl Provider for D3dkmtProvider {
    fn name(&self) -> &'static str {
        "d3dkmt"
    }

    fn discover(&mut self, _inv: &Inventory) -> Vec<SensorDescriptor> {
        let gpus = match gpu::enumerate() {
            Ok(g) => g,
            Err(e) => {
                self.status = ProviderStatus::Unavailable(e);
                return Vec::new();
            }
        };
        let ids = gpu::assign_ids(&gpus);
        for (g, id) in gpus.iter().zip(ids) {
            let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: LUID { LowPart: g.luid.0, HighPart: g.luid.1 }, hAdapter: 0 };
            // SAFETY: geçerli yapı; başarılıysa tanıtıcı Drop'ta kapatılır.
            if unsafe { D3DKMTOpenAdapterFromLuid(&mut open) }.is_ok() {
                self.adapters.push(Adapter { luid: luid_key(g.luid), handle: open.hAdapter, device: id });
            }
        }

        let pdh = (|| -> Result<(PdhQuery, usize, usize, usize), String> {
            let mut q = PdhQuery::new()?;
            let e = q.add(r"\GPU Engine(*)\Utilization Percentage")?;
            let d = q.add(r"\GPU Adapter Memory(*)\Dedicated Usage")?;
            let s = q.add(r"\GPU Adapter Memory(*)\Shared Usage")?;
            q.collect()?;
            Ok((q, e, d, s))
        })();

        let mut out = Vec::new();
        let mut push =
            |entries: &mut Vec<(SensorId, usize, Metric)>, ai: usize, dev: &DeviceId, kind: SensorKind, key: &str, label: &str, unit: Unit, m: Metric| {
                let id = SensorId::new(dev, kind, key);
                out.push(SensorDescriptor { id: id.clone(), device: dev.clone(), kind, unit, label: label.into(), group: None, priority: PRIORITY });
                entries.push((id, ai, m));
            };

        let mut entries = Vec::new();
        let pdh_ok = pdh.is_ok();
        for (ai, a) in self.adapters.iter().enumerate() {
            if pdh_ok {
                push(&mut entries, ai, &a.device, SensorKind::Load, "total", "GPU", Unit::Percent, Metric::LoadTotal);
                for (ty, key, label) in ENGINE_TYPES {
                    push(&mut entries, ai, &a.device, SensorKind::Load, key, label, Unit::Percent, Metric::LoadEngine(ty));
                }
                push(&mut entries, ai, &a.device, SensorKind::Data, "dedicated-used", "Dedicated Memory", Unit::MegaByte, Metric::DedicatedUsed);
                push(&mut entries, ai, &a.device, SensorKind::Data, "shared-used", "Shared Memory", Unit::MegaByte, Metric::SharedUsed);
            }
            let kmt: [(SensorKind, &str, &str, Unit, Metric); 5] = [
                (SensorKind::Temperature, "core", "GPU", Unit::Celsius, Metric::Temp),
                (SensorKind::Fan, "fan-1", "FAN #0", Unit::Rpm, Metric::FanRpm),
                (SensorKind::Clock, "memory", "Memory", Unit::MegaHertz, Metric::MemClock),
                (SensorKind::Clock, "core", "Graphics", Unit::MegaHertz, Metric::CoreClock),
                (SensorKind::Voltage, "core", "GPU", Unit::Volt, Metric::CoreVoltage),
            ];
            for (kind, key, label, unit, m) in kmt {
                // Fan 0 RPM ilk okumada geçerli olabilir (durmuş fan) ama sürücü desteğini kanıtlamaz: bildirilmez.
                if self.read_kmt(a, m).is_some_and(|v| v > 0.0) {
                    push(&mut entries, ai, &a.device, kind, key, label, unit, m);
                }
            }
        }
        self.entries = entries;
        match pdh {
            Ok((q, e, d, s)) => {
                self.query = Some(q);
                (self.idx_engine, self.idx_dedicated, self.idx_shared) = (e, d, s);
            }
            Err(e) if out.is_empty() => {
                self.status = ProviderStatus::Unavailable(e);
                return out;
            }
            Err(_) => {}
        }
        self.status = ProviderStatus::Active;
        out
    }

    fn activate(&mut self, owned: &HashSet<SensorId>) {
        self.entries.retain(|(id, _, _)| owned.contains(id));
        let needs_pdh =
            self.entries.iter().any(|(_, _, m)| matches!(m, Metric::LoadTotal | Metric::LoadEngine(_) | Metric::DedicatedUsed | Metric::SharedUsed));
        if !needs_pdh {
            self.query = None;
        }
    }

    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        let mut engines = HashMap::new();
        let mut dedicated: HashMap<String, f64> = HashMap::new();
        let mut shared: HashMap<String, f64> = HashMap::new();
        let mut pdh_err = None;
        if let Some(q) = &mut self.query {
            match q.collect() {
                Ok(()) => {
                    engines = aggregate_engines(&q.array(self.idx_engine, true));
                    let by_luid = |items: Vec<(String, f64)>| {
                        let mut m: HashMap<String, f64> = HashMap::new();
                        for (n, v) in items {
                            let n = n.to_ascii_lowercase();
                            if let Some(l) = n.find("luid_").and_then(|i| n.get(i..i + 26)) {
                                *m.entry(l.to_owned()).or_default() += v;
                            }
                        }
                        m
                    };
                    dedicated = by_luid(q.array(self.idx_dedicated, true));
                    shared = by_luid(q.array(self.idx_shared, true));
                }
                Err(e) => pdh_err = Some(e),
            }
        }
        for (id, ai, m) in &self.entries {
            let a = &self.adapters[*ai];
            let r = match m {
                Metric::LoadTotal | Metric::LoadEngine(_) | Metric::DedicatedUsed | Metric::SharedUsed if pdh_err.is_some() => {
                    Reading::Failed(pdh_err.clone().unwrap_or_default())
                }
                Metric::LoadTotal => {
                    // Görev Yöneticisi ile aynı: en yoğun motorun kullanımı. Hiç örnek yoksa GPU boştadır.
                    let v = engines.get(&a.luid).map_or(0.0, |e| e.values().map(|(_, v)| *v).fold(0.0, f64::max));
                    Reading::Value(v.min(100.0))
                }
                Metric::LoadEngine(ty) => {
                    let v = engines.get(&a.luid).map_or(0.0, |e| e.values().filter(|(k, _)| k == ty).map(|(_, v)| *v).fold(0.0, f64::max));
                    Reading::Value(v.min(100.0))
                }
                Metric::DedicatedUsed => Reading::Value(dedicated.get(&a.luid).copied().unwrap_or(0.0) / 1048576.0),
                Metric::SharedUsed => Reading::Value(shared.get(&a.luid).copied().unwrap_or(0.0) / 1048576.0),
                _ => match self.read_kmt(a, *m) {
                    Some(v) => Reading::Value(v),
                    None => Reading::Failed("D3DKMT değer döndürmedi".into()),
                },
            };
            out.push((id.clone(), r));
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
    fn engine_parsing_and_aggregation() {
        let items = vec![
            ("pid_100_luid_0x00000000_0x0000C3D1_phys_0_eng_0_engtype_3D".to_string(), 20.0),
            ("pid_200_luid_0x00000000_0x0000C3D1_phys_0_eng_0_engtype_3D".to_string(), 15.0),
            ("pid_200_luid_0x00000000_0x0000C3D1_phys_0_eng_3_engtype_VideoDecode".to_string(), 50.0),
            ("pid_300_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_3D".to_string(), 5.0),
        ];
        let m = aggregate_engines(&items);
        let a = &m[&luid_key((0xC3D1, 0))];
        assert_eq!(a.len(), 2);
        let three_d: f64 = a.values().filter(|(k, _)| k == "3D").map(|(_, v)| *v).sum();
        assert_eq!(three_d, 35.0);
        assert_eq!(m[&luid_key((0xAAAA, 0))].len(), 1);
    }

    #[test]
    fn frequency_units() {
        assert_eq!(freq_to_mhz(1_980_000_000), Some(1980.0)); // NVIDIA: Hz
        assert_eq!(freq_to_mhz(600), Some(600.0)); // AMD: MHz
        assert_eq!(freq_to_mhz(0), None);
    }

    #[test]
    fn luid_format() {
        assert_eq!(luid_key((0xC3D1, 0)), "luid_0x00000000_0x0000c3d1");
    }
}
