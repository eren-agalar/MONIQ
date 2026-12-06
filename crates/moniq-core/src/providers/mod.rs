//! Sensör sağlayıcıları: veriyi gerçekten okuyan adaptörler.
//!
//! Yaşam döngüsü: `discover` → (motor sahipleri seçer) → `activate` → her tikte `poll`.
//! Bir sağlayıcı yalnızca `activate` ile kendisine verilen sensörleri okur; sahibi
//! başka sağlayıcı olan bir sensörü asla okumaz ("bir sensör, tek okuma").

use moniq_model::{Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId};
use std::collections::HashSet;

#[cfg(windows)]
pub(crate) mod dynlib;
#[cfg(windows)]
pub mod gpu_d3dkmt;
#[cfg(windows)]
pub mod gpu_nvml;
pub mod lhm_bridge;
#[cfg(windows)]
pub mod os_cpu;
#[cfg(windows)]
pub mod os_memory;
#[cfg(windows)]
pub mod os_system;
#[cfg(windows)]
pub(crate) mod pdh;
pub mod replay;
pub mod storage_smart;

pub trait Provider: Send {
    fn name(&self) -> &'static str;
    /// Bu makinede sunabileceği sensörleri bildirir. Desteklenmeyen sensör bildirilmez.
    fn discover(&mut self, inv: &Inventory) -> Vec<SensorDescriptor>;
    /// Motorun bu sağlayıcıya verdiği sensörler. Boşsa sağlayıcı hiçbir şey okumamalı.
    fn activate(&mut self, owned: &HashSet<SensorId>);
    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>);
    fn status(&self) -> ProviderStatus;
    /// Sağlayıcı etkinken bile okunamayan cihazlar için açıklamalar
    /// (ör. "Disk 2 (USB): SMART desteklenmiyor"). Desteklenmeyen sensör uydurulmaz, burada belirtilir.
    fn notes(&self) -> Vec<String> {
        Vec::new()
    }
    /// Kaç tikte bir okunacağı (SMART gibi yavaş değişen kaynaklar için > 1).
    /// Okunmayan tiklerde bu sağlayıcının sensörleri eskimiş sayılmaz.
    fn poll_every(&self) -> u32 {
        1
    }
}

/// Bu platformdaki varsayılan sağlayıcılar, öncelik eşitliğinde baştaki kazanır.
#[cfg(windows)]
pub fn default_providers() -> Vec<Box<dyn Provider>> {
    vec![
        Box::new(gpu_nvml::NvmlProvider::new()),
        Box::new(os_cpu::OsCpuProvider::new()),
        Box::new(os_memory::OsMemoryProvider::new()),
        Box::new(os_system::OsSystemProvider::new()),
        Box::new(gpu_d3dkmt::D3dkmtProvider::new()),
        Box::new(storage_smart::StorageSmartProvider::new()),
        Box::new(lhm_bridge::LhmBridgeProvider::new()),
    ]
}

#[cfg(not(windows))]
pub fn default_providers() -> Vec<Box<dyn Provider>> {
    Vec::new()
}
