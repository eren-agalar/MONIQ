//! Kayıttan oynatma sağlayıcısı: gerçek bir makinede `moniq-probe --record` ile alınmış okumaları
//! tik tik geri verir. Motorun (sahiplik, istatistik, eskime) donanımsız test edilmesi içindir;
//! varsayılan sağlayıcılar arasında yoktur ve canlı veri yerine asla kullanılmaz.

use super::Provider;
use moniq_model::{Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// `ticks[t][i]`: t. tikte `descriptors[i]` sensörünün değeri; `None` = o tikte okunamadı.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recording {
    pub interval_ms: u32,
    pub descriptors: Vec<SensorDescriptor>,
    pub ticks: Vec<Vec<Option<f64>>>,
}

pub struct ReplayProvider {
    rec: Recording,
    next: usize,
    owned: HashSet<SensorId>,
}

impl ReplayProvider {
    pub fn new(rec: Recording) -> Self {
        Self { rec, next: 0, owned: HashSet::new() }
    }
}

impl Provider for ReplayProvider {
    fn name(&self) -> &'static str {
        "replay"
    }
    fn discover(&mut self, _: &Inventory) -> Vec<SensorDescriptor> {
        self.rec.descriptors.clone()
    }
    fn activate(&mut self, owned: &HashSet<SensorId>) {
        self.owned = owned.clone();
    }
    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        let Some(row) = self.rec.ticks.get(self.next) else { return };
        self.next += 1;
        for (d, v) in self.rec.descriptors.iter().zip(row) {
            if self.owned.contains(&d.id) {
                out.push((d.id.clone(), v.map_or_else(|| Reading::Failed("kayıtta değer yok".into()), Reading::Value)));
            }
        }
    }
    fn status(&self) -> ProviderStatus {
        ProviderStatus::Active
    }
}
