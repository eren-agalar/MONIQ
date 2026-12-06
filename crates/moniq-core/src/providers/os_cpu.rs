//! İşletim sistemi CPU sayaçları (PDH): mantıksal işlemci kullanımı ve etkin saat.
//!
//! Etkin saat = `Processor Frequency` × `% Processor Performance` / 100. Görev Yöneticisi'nin
//! "Hız" değeriyle aynı kaynak; donanım saat ölçümü değildir. Gerçek çekirdek saatleri
//! (MSR) LHM köprüsünden "Core Clocks" olarak gelir.

use super::Provider;
use super::pdh::PdhQuery;
use moniq_model::{DeviceKind, Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId, SensorKind};
use std::collections::{HashMap, HashSet};

const PRIORITY: u8 = 20;

pub struct OsCpuProvider {
    query: Option<PdhQuery>,
    status: ProviderStatus,
    /// PDH örnek adı ("0,3" / "_Total") → (kullanım sensörü, saat sensörü)
    load_ids: HashMap<String, SensorId>,
    clock_ids: HashMap<String, SensorId>,
    owned: HashSet<SensorId>,
    idx_time: usize,
    idx_perf: usize,
    idx_freq: usize,
}

impl OsCpuProvider {
    pub fn new() -> Self {
        Self {
            query: None,
            status: ProviderStatus::Unavailable("başlatılmadı".into()),
            load_ids: HashMap::new(),
            clock_ids: HashMap::new(),
            owned: HashSet::new(),
            idx_time: 0,
            idx_perf: 0,
            idx_freq: 0,
        }
    }

    fn open() -> Result<(PdhQuery, usize, usize, usize), String> {
        let mut q = PdhQuery::new()?;
        let t = q.add(r"\Processor Information(*)\% Processor Time")?;
        let p = q.add(r"\Processor Information(*)\% Processor Performance")?;
        let f = q.add(r"\Processor Information(*)\Processor Frequency")?;
        q.collect()?;
        Ok((q, t, p, f))
    }
}

impl Default for OsCpuProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// "0,5" → Some("5"), grup > 0 ise "1-5"; toplam örnekleri None.
fn thread_name(instance: &str) -> Option<String> {
    let (g, n) = instance.split_once(',')?;
    if n.starts_with('_') {
        return None;
    }
    let (g, n): (u32, u32) = (g.parse().ok()?, n.parse().ok()?);
    Some(if g == 0 { n.to_string() } else { format!("{g}-{n}") })
}

impl Provider for OsCpuProvider {
    fn name(&self) -> &'static str {
        "os-cpu"
    }

    fn discover(&mut self, inv: &Inventory) -> Vec<SensorDescriptor> {
        let Some(cpu) = inv.devices.iter().find(|d| d.kind == DeviceKind::Cpu) else {
            self.status = ProviderStatus::Unavailable("işlemci algılanmadı".into());
            return Vec::new();
        };
        let (q, t, p, f) = match Self::open() {
            Ok(v) => v,
            Err(e) => {
                self.status = ProviderStatus::Unavailable(e);
                return Vec::new();
            }
        };
        // Frekans anlık sayaçtır; ilk toplamada örnek listesini verir.
        let instances: Vec<String> = q.array(f, true).into_iter().map(|(n, _)| n).collect();
        let mut threads: Vec<(String, String)> = instances.iter().filter_map(|i| thread_name(i).map(|n| (i.clone(), n))).collect();
        threads.sort_by_key(|(_, n)| n.split('-').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());

        let mut out = Vec::new();
        let mk = |kind: SensorKind, key: String, label: String, group: Option<&str>| SensorDescriptor {
            id: SensorId::new(&cpu.id, kind, &key),
            device: cpu.id.clone(),
            kind,
            unit: kind.default_unit(),
            label,
            group: group.map(str::to_owned),
            priority: PRIORITY,
        };
        let total = mk(SensorKind::Load, "total".into(), "Processor".into(), None);
        self.load_ids.insert("_Total".into(), total.id.clone());
        out.push(total);
        for (inst, n) in &threads {
            let l = mk(SensorKind::Load, format!("thread-{n}"), format!("Thread #{n} Usage"), Some("Core Usage"));
            self.load_ids.insert(inst.clone(), l.id.clone());
            out.push(l);
            let c = mk(SensorKind::Clock, format!("thread-{n}-effective"), format!("Thread #{n} Effective Clock"), Some("Core Effective Clocks"));
            self.clock_ids.insert(inst.clone(), c.id.clone());
            out.push(c);
        }
        self.query = Some(q);
        (self.idx_time, self.idx_perf, self.idx_freq) = (t, p, f);
        self.status = ProviderStatus::Active;
        out
    }

    fn activate(&mut self, owned: &HashSet<SensorId>) {
        self.owned = owned.clone();
        if owned.is_empty() {
            self.query = None; // hiçbir şeye sahip değilse sorguyu kapat, okuma yapma
        }
    }

    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        let Some(q) = &mut self.query else { return };
        if let Err(e) = q.collect() {
            for id in &self.owned {
                out.push((id.clone(), Reading::Failed(e.clone())));
            }
            return;
        }
        for (inst, v) in q.array(self.idx_time, false) {
            if let Some(id) = self.load_ids.get(&inst).filter(|id| self.owned.contains(*id)) {
                out.push((id.clone(), Reading::Value(v.clamp(0.0, 100.0))));
            }
        }
        if self.clock_ids.values().any(|id| self.owned.contains(id)) {
            let freq: HashMap<String, f64> = q.array(self.idx_freq, true).into_iter().collect();
            for (inst, perf) in q.array(self.idx_perf, true) {
                if let (Some(id), Some(f)) = (self.clock_ids.get(&inst).filter(|id| self.owned.contains(*id)), freq.get(&inst)) {
                    out.push((id.clone(), Reading::Value(f * perf / 100.0)));
                }
            }
        }
    }

    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::thread_name;

    #[test]
    fn instance_names() {
        assert_eq!(thread_name("0,5").as_deref(), Some("5"));
        assert_eq!(thread_name("1,2").as_deref(), Some("1-2"));
        assert_eq!(thread_name("0,_Total"), None);
        assert_eq!(thread_name("_Total"), None);
    }
}
