//! Sensör motoru çekirdeği: sahiplik kaydı, tik zamanlayıcısı (sağlayıcı çarpanları),
//! eskimiş değer, Min/Max/Avg, değişiklik izleme ve sahiplik denetimi.
//!
//! Sahiplik denetimi "bir sensör, tek okuma" kuralını çalışırken kanıtlar: bir sağlayıcı
//! sahibi olmadığı sensörü döndürürse ya da aynı sensör bir tikte iki kez okunursa sayılır.

use crate::providers::Provider;
use moniq_model::{Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId};
use std::collections::{BTreeMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub min: f64,
    pub max: f64,
    sum: f64,
    count: u64,
}

impl Stats {
    fn new(v: f64) -> Self {
        Self { min: v, max: v, sum: v, count: 1 }
    }
    fn push(&mut self, v: f64) {
        self.min = self.min.min(v);
        self.max = self.max.max(v);
        self.sum += v;
        self.count += 1;
    }
    pub fn avg(&self) -> f64 {
        self.sum / self.count as f64
    }
}

/// Bir sensörün motordaki anlık durumu.
#[derive(Debug, Clone)]
pub struct SensorState {
    pub desc: SensorDescriptor,
    pub owner: &'static str,
    /// Son geçerli değer.
    pub value: Option<f64>,
    /// `true` ise son tikte okunamadı; `value` eski değerdir (arayüzde gri).
    pub stale: bool,
    pub last_error: Option<String>,
    pub stats: Option<Stats>,
    /// Değerin, eskime durumunun veya istatistiğin (gösterim hassasiyetinde) en son değiştiği tik.
    pub changed_tick: u64,
    owner_idx: usize,
    reported_avg: Option<f64>,
}

/// "Bir sensör, tek okuma" denetim sayaçları.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Audit {
    pub ticks: u64,
    pub readings: u64,
    /// Sağlayıcının sahibi olmadığı sensör için döndürdüğü okumalar (yok sayılır).
    pub foreign: u64,
    /// Aynı tikte aynı sensör için birden çok okuma.
    pub duplicates: u64,
}

/// Bir sağlayıcının `poll` süreleri (profil çıkarma; son sıfırlamadan beri).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PollTiming {
    pub polls: u64,
    pub total: std::time::Duration,
    pub max: std::time::Duration,
}

impl PollTiming {
    pub fn avg(&self) -> std::time::Duration {
        if self.polls == 0 { std::time::Duration::ZERO } else { self.total / self.polls as u32 }
    }
}

pub struct Engine {
    providers: Vec<Box<dyn Provider>>,
    timings: Vec<PollTiming>,
    sensors: BTreeMap<SensorId, SensorState>,
    started: Instant,
    buf: Vec<(SensorId, Reading)>,
    tick: u64,
    audit: Audit,
    /// Birden çok sağlayıcının önerdiği sensörler: kimlik → kaybedenler.
    contenders: BTreeMap<SensorId, Vec<&'static str>>,
    /// Sağlayıcı başına `discover` süresi (açılış profili).
    discover_times: Vec<(&'static str, std::time::Duration)>,
}

/// Aynı kimliği öneren adaylar arasından sahibi seçer: yüksek öncelik, eşitlikte önce gelen sağlayıcı.
pub fn resolve_owners(candidates: Vec<(usize, SensorDescriptor)>) -> BTreeMap<SensorId, (usize, SensorDescriptor)> {
    let mut chosen: BTreeMap<SensorId, (usize, SensorDescriptor)> = BTreeMap::new();
    for (p, d) in candidates {
        match chosen.get(&d.id) {
            Some((cp, cd)) if cd.priority > d.priority || (cd.priority == d.priority && *cp <= p) => {}
            _ => {
                chosen.insert(d.id.clone(), (p, d));
            }
        }
    }
    chosen
}

impl Engine {
    pub fn new(inv: &Inventory, mut providers: Vec<Box<dyn Provider>>) -> Self {
        // Sağlayıcılar birbirinden bağımsız keşfeder (köprü süreci, PDH, NVML, SMART…): paralel çalıştırılır,
        // açılış en yavaş sağlayıcı kadar sürer. Aday sırası sağlayıcı sırasıyla aynı kalır (eşitlikte önce gelen kazanır).
        let found: Vec<(Vec<SensorDescriptor>, std::time::Duration)> = std::thread::scope(|s| {
            let handles: Vec<_> = providers
                .iter_mut()
                .map(|p| {
                    s.spawn(move || {
                        let t = Instant::now();
                        let d = p.discover(inv);
                        (d, t.elapsed())
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        let discover_times = providers.iter().map(|p| p.name()).zip(found.iter().map(|(_, t)| *t)).collect();
        let mut candidates = Vec::new();
        for (i, (descs, _)) in found.into_iter().enumerate() {
            candidates.extend(descs.into_iter().map(|d| (i, d)));
        }
        let mut proposers: BTreeMap<SensorId, Vec<usize>> = BTreeMap::new();
        for (i, d) in &candidates {
            proposers.entry(d.id.clone()).or_default().push(*i);
        }
        let chosen = resolve_owners(candidates);
        let contenders = proposers
            .into_iter()
            .filter(|(_, v)| v.len() > 1)
            .map(|(id, v)| {
                let owner = chosen[&id].0;
                (id, v.into_iter().filter(|&i| i != owner).map(|i| providers[i].name()).collect())
            })
            .collect();

        let mut owned: Vec<HashSet<SensorId>> = vec![HashSet::new(); providers.len()];
        let mut sensors = BTreeMap::new();
        for (id, (p, desc)) in chosen {
            owned[p].insert(id.clone());
            let owner = providers[p].name();
            sensors.insert(
                id,
                SensorState { desc, owner, value: None, stale: false, last_error: None, stats: None, changed_tick: 0, owner_idx: p, reported_avg: None },
            );
        }
        for (p, set) in providers.iter_mut().zip(&owned) {
            p.activate(set);
        }
        let timings = vec![PollTiming::default(); providers.len()];
        Self { providers, timings, sensors, started: Instant::now(), buf: Vec::new(), tick: 0, audit: Audit::default(), contenders, discover_times }
    }

    /// Bir tik: çarpanı bu tike denk gelen sağlayıcıları okur.
    pub fn tick(&mut self) {
        self.tick += 1;
        let tick = self.tick;
        let mut polled = vec![false; self.providers.len()];
        let mut seen_now: HashSet<SensorId> = HashSet::new();
        for (i, p) in self.providers.iter_mut().enumerate() {
            if !(tick - 1).is_multiple_of(u64::from(p.poll_every().max(1))) {
                continue;
            }
            polled[i] = true;
            self.buf.clear();
            let t0 = Instant::now();
            p.poll(&mut self.buf);
            let took = t0.elapsed();
            let t = &mut self.timings[i];
            t.polls += 1;
            t.total += took;
            t.max = t.max.max(took);
            for (id, reading) in self.buf.drain(..) {
                self.audit.readings += 1;
                let Some(s) = self.sensors.get_mut(&id) else {
                    self.audit.foreign += 1;
                    continue;
                };
                if s.owner_idx != i {
                    self.audit.foreign += 1; // sahibi olmadığı sensörü döndürdü: yok sayılır
                    continue;
                }
                if !seen_now.insert(id) {
                    self.audit.duplicates += 1;
                    continue;
                }
                Self::apply(s, reading, tick);
            }
        }
        // Bu tikte okunması gereken ama dönmeyen sensör eskimiş sayılır.
        for (id, s) in &mut self.sensors {
            if polled[s.owner_idx] && !seen_now.contains(id) && s.value.is_some() && !s.stale {
                s.stale = true;
                s.changed_tick = tick;
            }
        }
        self.audit.ticks += 1;
    }

    fn apply(s: &mut SensorState, reading: Reading, tick: u64) {
        let before = (s.value, s.stale, s.stats.map(|x| (x.min, x.max)));
        match reading {
            Reading::Value(v) if v.is_finite() => {
                s.value = Some(v);
                s.stale = false;
                s.last_error = None;
                match &mut s.stats {
                    Some(st) => st.push(v),
                    None => s.stats = Some(Stats::new(v)),
                }
            }
            Reading::Value(_) => {
                s.stale = s.value.is_some();
                s.last_error = Some("geçersiz sayı".into());
            }
            Reading::Failed(e) => {
                s.stale = s.value.is_some();
                s.last_error = Some(e);
            }
        }
        // Ortalama gösterim hassasiyetinin yarısından fazla kaydıysa değişmiş sayılır.
        let avg = s.stats.map(|x| x.avg());
        let step = 0.5 * 10f64.powi(-(s.desc.unit.decimals() as i32));
        let avg_moved = match (avg, s.reported_avg) {
            (Some(a), Some(r)) => (a - r).abs() >= step,
            (a, r) => a.is_some() != r.is_some(),
        };
        if avg_moved {
            s.reported_avg = avg;
        }
        if avg_moved || before != (s.value, s.stale, s.stats.map(|x| (x.min, x.max))) {
            s.changed_tick = tick;
        }
    }

    pub fn reset_stats(&mut self) {
        for s in self.sensors.values_mut() {
            s.stats = s.value.filter(|_| !s.stale).map(Stats::new);
            s.reported_avg = s.stats.map(|x| x.avg());
            s.changed_tick = self.tick;
        }
        self.started = Instant::now();
    }

    pub fn sensors(&self) -> impl Iterator<Item = &SensorState> {
        self.sensors.values()
    }

    pub fn provider_statuses(&self) -> Vec<(&'static str, ProviderStatus)> {
        self.providers.iter().map(|p| (p.name(), p.status())).collect()
    }

    /// Sağlayıcı başına okunamayan cihaz açıklamaları (boş olanlar dahil değil).
    pub fn provider_notes(&self) -> Vec<(&'static str, Vec<String>)> {
        self.providers.iter().map(|p| (p.name(), p.notes())).filter(|(_, n)| !n.is_empty()).collect()
    }

    /// Son tamamlanan tik numarası (ilk tikten önce 0).
    pub fn current_tick(&self) -> u64 {
        self.tick
    }

    /// Sağlayıcı başına okuma süreleri; `reset` ise sayaçlar sıfırlanır (dönemlik rapor için).
    pub fn poll_timings(&mut self, reset: bool) -> Vec<(&'static str, PollTiming)> {
        let out = self.providers.iter().map(|p| p.name()).zip(self.timings.iter().copied()).collect();
        if reset {
            self.timings.fill(PollTiming::default());
        }
        out
    }

    /// Sağlayıcı başına keşif süresi (paralel çalıştığı için toplamı açılış süresi değildir).
    pub fn discover_times(&self) -> &[(&'static str, std::time::Duration)] {
        &self.discover_times
    }

    pub fn audit(&self) -> Audit {
        self.audit
    }

    /// Birden çok sağlayıcının önerdiği sensörler ve sahibi olmayan (okumayan) sağlayıcılar.
    pub fn contenders(&self) -> &BTreeMap<SensorId, Vec<&'static str>> {
        &self.contenders
    }

    pub fn uptime(&self) -> std::time::Duration {
        self.started.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moniq_model::{DeviceId, SensorKind};

    fn desc(name: &str, prio: u8) -> SensorDescriptor {
        let dev = DeviceId::new("gpu/x");
        SensorDescriptor {
            id: SensorId::new(&dev, SensorKind::Load, name),
            device: dev,
            kind: SensorKind::Load,
            unit: SensorKind::Load.default_unit(),
            label: name.into(),
            group: None,
            priority: prio,
        }
    }

    #[test]
    fn higher_priority_wins_then_first_provider() {
        let c = vec![(1, desc("total", 10)), (0, desc("total", 20)), (2, desc("3d", 10)), (3, desc("3d", 10))];
        let r = resolve_owners(c);
        assert_eq!(r[&desc("total", 0).id].0, 0);
        assert_eq!(r[&desc("3d", 0).id].0, 2);
    }

    /// Her tikte sırayla değer veren sahte sağlayıcı (yalnızca test).
    struct Script {
        steps: Vec<Option<f64>>,
        owned: HashSet<SensorId>,
        polled_unowned: bool,
    }
    impl Provider for Script {
        fn name(&self) -> &'static str {
            "script"
        }
        fn discover(&mut self, _: &Inventory) -> Vec<SensorDescriptor> {
            vec![desc("total", 1), desc("other", 0)]
        }
        fn activate(&mut self, owned: &HashSet<SensorId>) {
            self.owned = owned.clone();
        }
        fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
            let id = desc("total", 0).id;
            if !self.owned.contains(&id) {
                self.polled_unowned = true;
                return;
            }
            match self.steps.remove(0) {
                Some(v) => out.push((id, Reading::Value(v))),
                None => out.push((id, Reading::Failed("hata".into()))),
            }
        }
        fn status(&self) -> ProviderStatus {
            ProviderStatus::Active
        }
    }

    #[test]
    fn stats_and_stale() {
        let p = Script { steps: vec![Some(10.0), Some(30.0), None, Some(20.0)], owned: HashSet::new(), polled_unowned: false };
        let mut e = Engine::new(&Inventory::default(), vec![Box::new(p)]);
        let id = desc("total", 0).id;
        e.tick();
        e.tick();
        e.tick();
        let s = &e.sensors[&id];
        assert_eq!(s.value, Some(30.0));
        assert!(s.stale, "okunamayan tikte son değer eskimiş olmalı");
        e.tick();
        let s = &e.sensors[&id];
        assert!(!s.stale);
        let st = s.stats.unwrap();
        assert_eq!((st.min, st.max, st.avg()), (10.0, 30.0, 20.0));
        e.reset_stats();
        let st = e.sensors[&id].stats.unwrap();
        assert_eq!((st.min, st.max), (20.0, 20.0));
    }

    /// Sahibi olmadığı sensörü de döndüren, yavaş okunan sağlayıcı (yalnızca test).
    struct Rogue {
        every: u32,
        polls: u32,
    }
    impl Provider for Rogue {
        fn name(&self) -> &'static str {
            "rogue"
        }
        fn discover(&mut self, _: &Inventory) -> Vec<SensorDescriptor> {
            vec![desc("slow", 0), desc("total", 0)] // "total" Script'e kaybeder
        }
        fn activate(&mut self, _: &HashSet<SensorId>) {}
        fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
            self.polls += 1;
            out.push((desc("slow", 0).id, Reading::Value(5.0)));
            out.push((desc("total", 0).id, Reading::Value(999.0))); // kural ihlali
        }
        fn status(&self) -> ProviderStatus {
            ProviderStatus::Active
        }
        fn poll_every(&self) -> u32 {
            self.every
        }
    }

    #[test]
    fn multiplier_audit_and_changes() {
        let script = Script { steps: vec![Some(1.0), Some(1.0), Some(1.0), Some(2.0)], owned: HashSet::new(), polled_unowned: false };
        let mut e = Engine::new(&Inventory::default(), vec![Box::new(script), Box::new(Rogue { every: 3, polls: 0 })]);
        let (total, slow) = (desc("total", 0).id, desc("slow", 0).id);
        assert_eq!(e.contenders()[&total], ["rogue"]);
        for _ in 0..4 {
            e.tick();
        }
        // Rogue 1. ve 4. tikte okundu; aradaki tiklerde "slow" eskimiş sayılmaz.
        assert_eq!(e.sensors[&slow].value, Some(5.0));
        assert!(!e.sensors[&slow].stale);
        assert_eq!(e.sensors[&slow].changed_tick, 1, "değer değişmedi");
        // Rogue'un "total" okumaları yok sayıldı ve sayıldı.
        assert_eq!(e.sensors[&total].value, Some(2.0));
        assert_eq!(e.sensors[&total].changed_tick, 4);
        let a = e.audit();
        assert_eq!((a.ticks, a.foreign, a.duplicates), (4, 2, 0));
        // Okuma süreleri: script her tikte, rogue 1. ve 4. tikte; sıfırlamadan sonra boş.
        let t = e.poll_timings(true);
        assert_eq!(t.iter().map(|(n, t)| (*n, t.polls)).collect::<Vec<_>>(), [("script", 4), ("rogue", 2)]);
        assert!(t.iter().all(|(_, t)| t.max >= t.avg()));
        assert!(e.poll_timings(false).iter().all(|(_, t)| t.polls == 0));
    }
}
