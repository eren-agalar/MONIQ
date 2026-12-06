//! NVIDIA GPU sensörleri: NVML (nvml.dll, NVIDIA sürücüsüyle gelir).
//!
//! Yalnızca belgelenmiş NVML fonksiyonları kullanılır. Hotspot, Memory Junction ve GPU
//! voltajı herkese açık NVML'de tüketici kartları için yok; bunlar (yönetici yetkisiyle) LHM köprüsünden gelir.
//! Ayrılmış bellek (D3D) d3dkmt sağlayıcısındadır.

use super::Provider;
use super::dynlib::Library;
use crate::detect::gpu;
use moniq_model::{Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId, SensorKind, Unit};
use std::collections::HashSet;
use std::ffi::c_void;

const PRIORITY: u8 = 30;
const NVML_SUCCESS: i32 = 0;

type Dev = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct PciInfo {
    bus_id_legacy: [u8; 16],
    domain: u32,
    bus: u32,
    device: u32,
    pci_device_id: u32,
    pci_subsystem_id: u32,
    bus_id: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
#[derive(Default)]
struct FanSpeedInfo {
    version: u32,
    fan: u32,
    speed: u32,
}

/// nvmlFanSpeedInfo_v1 = sizeof | (1 << 24)
const FAN_SPEED_INFO_V1: u32 = size_of::<FanSpeedInfo>() as u32 | (1 << 24);

struct Api {
    _lib: Library,
    shutdown: unsafe extern "C" fn() -> i32,
    get_count: unsafe extern "C" fn(*mut u32) -> i32,
    get_handle: unsafe extern "C" fn(u32, *mut Dev) -> i32,
    get_pci: unsafe extern "C" fn(Dev, *mut PciInfo) -> i32,
    get_temp: unsafe extern "C" fn(Dev, u32, *mut u32) -> i32,
    get_util: unsafe extern "C" fn(Dev, *mut Utilization) -> i32,
    get_mem: unsafe extern "C" fn(Dev, *mut Memory) -> i32,
    get_clock: unsafe extern "C" fn(Dev, u32, *mut u32) -> i32,
    get_power: unsafe extern "C" fn(Dev, *mut u32) -> i32,
    get_power_limit: unsafe extern "C" fn(Dev, *mut u32) -> i32,
    get_num_fans: unsafe extern "C" fn(Dev, *mut u32) -> i32,
    get_fan_pct: unsafe extern "C" fn(Dev, u32, *mut u32) -> i32,
    /// R535+ sürücülerde var; eski sürücüde yoksa fan RPM bildirilmez.
    get_fan_rpm: Option<unsafe extern "C" fn(Dev, *mut FanSpeedInfo) -> i32>,
    /// nvmlDeviceGetPcieThroughput(dev, counter 0=TX/1=RX, KB/s)
    get_pcie_tp: Option<unsafe extern "C" fn(Dev, u32, *mut u32) -> i32>,
    get_link_gen: Option<unsafe extern "C" fn(Dev, *mut u32) -> i32>,
    get_replay: Option<unsafe extern "C" fn(Dev, *mut u32) -> i32>,
    /// nvmlDeviceGetCurrentClocksEventReasons (yeni ad) ya da ...ThrottleReasons (eski ad), bit maskesi.
    get_reasons: Option<unsafe extern "C" fn(Dev, *mut u64) -> i32>,
}

impl Api {
    fn load() -> Result<Self, String> {
        let lib = Library::open_system32("nvml.dll")?;
        // SAFETY: imzalar NVML başlığındaki (nvml.h) C prototiplerine birebir karşılık gelir.
        unsafe {
            macro_rules! req {
                ($n:literal) => {
                    lib.sym($n).ok_or(concat!("nvml.dll içinde ", $n, " yok"))?
                };
            }
            let init: unsafe extern "C" fn() -> i32 = req!("nvmlInit_v2");
            let api = Self {
                shutdown: req!("nvmlShutdown"),
                get_count: req!("nvmlDeviceGetCount_v2"),
                get_handle: req!("nvmlDeviceGetHandleByIndex_v2"),
                get_pci: req!("nvmlDeviceGetPciInfo_v3"),
                get_temp: req!("nvmlDeviceGetTemperature"),
                get_util: req!("nvmlDeviceGetUtilizationRates"),
                get_mem: req!("nvmlDeviceGetMemoryInfo"),
                get_clock: req!("nvmlDeviceGetClockInfo"),
                get_power: req!("nvmlDeviceGetPowerUsage"),
                get_power_limit: req!("nvmlDeviceGetEnforcedPowerLimit"),
                get_num_fans: req!("nvmlDeviceGetNumFans"),
                get_fan_pct: req!("nvmlDeviceGetFanSpeed_v2"),
                get_fan_rpm: lib.sym("nvmlDeviceGetFanSpeedRPM"),
                get_pcie_tp: lib.sym("nvmlDeviceGetPcieThroughput"),
                get_link_gen: lib.sym("nvmlDeviceGetCurrPcieLinkGeneration"),
                get_replay: lib.sym("nvmlDeviceGetPcieReplayCounter"),
                get_reasons: lib.sym("nvmlDeviceGetCurrentClocksEventReasons").or_else(|| lib.sym("nvmlDeviceGetCurrentClocksThrottleReasons")),
                _lib: lib,
            };
            let r = init();
            if r != NVML_SUCCESS {
                return Err(format!("nvmlInit_v2 hata kodu {r}"));
            }
            Ok(api)
        }
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        // SAFETY: init başarılıysa Api oluşur; shutdown bir kez çağrılır.
        unsafe {
            (self.shutdown)();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Metric {
    Temp,
    LoadGpu,
    LoadMemCtrl,
    MemFree,
    MemLoad,
    Clock(u32), // 0 graphics, 2 memory, 3 video
    Power,
    PowerLimit,
    FanPct(u32),
    FanRpm(u32),
    /// 0 = TX (GPU'dan), 1 = RX (GPU'ya)
    PcieThroughput(u32),
    PcieLinkSpeed,
    PcieReplay,
    /// Saat düşürme nedeni maskesinde bu bitlerden biri varsa 1.
    Limit(u64),
}

/// (ölçüm, tür, kimlik anahtarı, etiket, alt grup, birim)
type Candidate<'a> = (Metric, SensorKind, &'a str, String, Option<&'a str>, Unit);

struct Entry {
    id: SensorId,
    dev: Dev,
    metric: Metric,
}

pub struct NvmlProvider {
    api: Option<Api>,
    status: ProviderStatus,
    entries: Vec<Entry>,
}

// NVML iş parçacığı güvenlidir; cihaz tanıtıcıları süreç geneli.
unsafe impl Send for NvmlProvider {}

impl NvmlProvider {
    pub fn new() -> Self {
        Self { api: None, status: ProviderStatus::Unavailable("başlatılmadı".into()), entries: Vec::new() }
    }
}

impl Default for NvmlProvider {
    fn default() -> Self {
        Self::new()
    }
}

fn read(api: &Api, dev: Dev, m: Metric) -> Result<f64, i32> {
    let ok = |r: i32| if r == NVML_SUCCESS { Ok(()) } else { Err(r) };
    // SAFETY: dev, NVML'nin verdiği geçerli tanıtıcı; çıktı yapıları nvml.h düzeninde.
    unsafe {
        Ok(match m {
            Metric::Temp => {
                let mut v = 0;
                ok((api.get_temp)(dev, 0 /* NVML_TEMPERATURE_GPU */, &mut v))?;
                v as f64
            }
            Metric::LoadGpu | Metric::LoadMemCtrl => {
                let mut u = Utilization::default();
                ok((api.get_util)(dev, &mut u))?;
                if m == Metric::LoadGpu { u.gpu as f64 } else { u.memory as f64 }
            }
            Metric::MemFree | Metric::MemLoad => {
                let mut mem = Memory::default();
                ok((api.get_mem)(dev, &mut mem))?;
                const MB: f64 = 1024.0 * 1024.0;
                match m {
                    Metric::MemFree => mem.free as f64 / MB,
                    _ if mem.total > 0 => mem.used as f64 * 100.0 / mem.total as f64,
                    _ => return Err(-1),
                }
            }
            Metric::Clock(t) => {
                let mut v = 0;
                ok((api.get_clock)(dev, t, &mut v))?;
                v as f64
            }
            Metric::Power => {
                let mut mw = 0;
                ok((api.get_power)(dev, &mut mw))?;
                mw as f64 / 1000.0
            }
            Metric::PowerLimit => {
                let mut mw = 0;
                ok((api.get_power_limit)(dev, &mut mw))?;
                mw as f64 / 1000.0
            }
            Metric::FanPct(f) => {
                let mut v = 0;
                ok((api.get_fan_pct)(dev, f, &mut v))?;
                v as f64
            }
            Metric::PcieThroughput(c) => {
                let mut kb = 0;
                ok(api.get_pcie_tp.ok_or(-1)?(dev, c, &mut kb))?;
                kb as f64 / 1024.0
            }
            Metric::PcieLinkSpeed => {
                let mut g = 0;
                ok(api.get_link_gen.ok_or(-1)?(dev, &mut g))?;
                // PCIe nesil başına aktarım hızı (GT/s).
                match g {
                    1 => 2.5,
                    2 => 5.0,
                    3 => 8.0,
                    4 => 16.0,
                    5 => 32.0,
                    6 => 64.0,
                    _ => return Err(-1),
                }
            }
            Metric::PcieReplay => {
                let mut v = 0;
                ok(api.get_replay.ok_or(-1)?(dev, &mut v))?;
                v as f64
            }
            Metric::Limit(mask) => {
                let mut r = 0u64;
                ok(api.get_reasons.ok_or(-1)?(dev, &mut r))?;
                f64::from(u8::from(r & mask != 0))
            }
            Metric::FanRpm(f) => {
                let func = api.get_fan_rpm.ok_or(-1)?;
                let mut info = FanSpeedInfo { version: FAN_SPEED_INFO_V1, fan: f, speed: 0 };
                ok(func(dev, &mut info))?;
                info.speed as f64
            }
        })
    }
}

impl Provider for NvmlProvider {
    fn name(&self) -> &'static str {
        "nvml"
    }

    fn discover(&mut self, _inv: &Inventory) -> Vec<SensorDescriptor> {
        let gpus = match gpu::enumerate() {
            Ok(g) => g,
            Err(e) => {
                self.status = ProviderStatus::Unavailable(e);
                return Vec::new();
            }
        };
        if !gpus.iter().any(|g| g.vendor_id == 0x10DE) {
            self.status = ProviderStatus::Unavailable("NVIDIA GPU yok".into());
            return Vec::new();
        }
        let api = match Api::load() {
            Ok(a) => a,
            Err(e) => {
                self.status = ProviderStatus::Unavailable(e);
                return Vec::new();
            }
        };
        let ids = gpu::assign_ids(&gpus);
        let mut out = Vec::new();
        let mut count = 0u32;
        // SAFETY: NVML başlatıldı.
        unsafe {
            if (api.get_count)(&mut count) != NVML_SUCCESS {
                count = 0;
            }
        }
        for i in 0..count {
            let mut dev: Dev = std::ptr::null_mut();
            let mut pci = PciInfo::default();
            // SAFETY: indeks NVML'nin bildirdiği sayı aralığında.
            let ok = unsafe { (api.get_handle)(i, &mut dev) == NVML_SUCCESS && (api.get_pci)(dev, &mut pci) == NVML_SUCCESS };
            if !ok {
                continue;
            }
            let (ven, devid) = (pci.pci_device_id & 0xFFFF, pci.pci_device_id >> 16);
            let Some(device) = gpus
                .iter()
                .zip(&ids)
                .find(|(g, _)| g.vendor_id == ven && g.device_id == devid && g.subsys_id == pci.pci_subsystem_id)
                .map(|(_, id)| id.clone())
            else {
                continue;
            };

            let mut fans = 0u32;
            // SAFETY: geçerli tanıtıcı.
            unsafe {
                if (api.get_num_fans)(dev, &mut fans) != NVML_SUCCESS {
                    fans = 0;
                }
            }
            let mut candidates: Vec<Candidate> = vec![
                (Metric::Temp, SensorKind::Temperature, "core", "GPU".into(), None, Unit::Celsius),
                (Metric::LoadGpu, SensorKind::Load, "total", "GPU".into(), None, Unit::Percent),
                (Metric::LoadMemCtrl, SensorKind::Load, "memory-controller", "Frame Buffer".into(), None, Unit::Percent),
                (Metric::MemLoad, SensorKind::Load, "memory-usage", "Memory".into(), None, Unit::Percent),
                (Metric::MemFree, SensorKind::Data, "memory-free", "Free Memory".into(), None, Unit::MegaByte),
                (Metric::Clock(0), SensorKind::Clock, "core", "Graphics".into(), None, Unit::MegaHertz),
                (Metric::Clock(2), SensorKind::Clock, "memory", "Memory".into(), None, Unit::MegaHertz),
                (Metric::Clock(3), SensorKind::Clock, "video", "Video".into(), None, Unit::MegaHertz),
                (Metric::Power, SensorKind::Power, "total", "GPU".into(), None, Unit::Watt),
                (Metric::PowerLimit, SensorKind::Power, "limit", "Power Limit".into(), None, Unit::Watt),
                (Metric::PcieReplay, SensorKind::Other, "pcie-replay", "PCIe Replay Counter".into(), Some("Counters"), Unit::Count),
                // nvml.h nvmlClocksEventReason*: SwPowerCap 0x4 | HwPowerBrakeSlowdown 0x80; SwThermal 0x20 | HwThermal 0x40.
                (Metric::Limit(0x04 | 0x80), SensorKind::Other, "limit-power", "Power Limit".into(), Some("Performance"), Unit::Count),
                (Metric::Limit(0x20 | 0x40), SensorKind::Other, "limit-temperature", "Temperature Limit".into(), Some("Performance"), Unit::Count),
                (Metric::PcieLinkSpeed, SensorKind::Other, "pcie-link-speed", "PCIe Link Speed".into(), Some("Speed"), Unit::GigaTransferPerSecond),
                // RX: GPU'ya gelen (GPU'nun okuduğu), TX: GPU'dan giden (GPU'nun yazdığı) veri.
                (Metric::PcieThroughput(1), SensorKind::Other, "pcie-read", "PCIe Read Throughput".into(), Some("Speed"), Unit::MegaBytePerSecond),
                (Metric::PcieThroughput(0), SensorKind::Other, "pcie-write", "PCIe Write Throughput".into(), Some("Speed"), Unit::MegaBytePerSecond),
            ];
            let fan_keys: Vec<(String, String)> = (0..fans).map(|f| (format!("fan-{}", f + 1), format!("fan-{}-pct", f + 1))).collect();
            for f in 0..fans {
                candidates.push((Metric::FanRpm(f), SensorKind::Fan, &fan_keys[f as usize].0, format!("FAN #{f}"), Some("Fans"), Unit::Rpm));
                candidates.push((Metric::FanPct(f), SensorKind::FanControl, &fan_keys[f as usize].1, format!("FAN #{f}"), Some("Fans"), Unit::Percent));
            }
            for (metric, kind, key, label, group, unit) in candidates {
                // Yalnızca bu kartta gerçekten okunabilen sensörler bildirilir.
                if read(&api, dev, metric).is_err() {
                    continue;
                }
                let id = SensorId::new(&device, kind, key);
                out.push(SensorDescriptor { id: id.clone(), device: device.clone(), kind, unit, label, group: group.map(str::to_owned), priority: PRIORITY });
                self.entries.push(Entry { id, dev, metric });
            }
        }
        self.status = if out.is_empty() { ProviderStatus::Unavailable("NVML sensör döndürmedi".into()) } else { ProviderStatus::Active };
        self.api = Some(api);
        out
    }

    fn activate(&mut self, owned: &HashSet<SensorId>) {
        self.entries.retain(|e| owned.contains(&e.id));
        if self.entries.is_empty() {
            self.api = None; // NVML'yi kapat
        }
    }

    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        let Some(api) = &self.api else { return };
        for e in &self.entries {
            out.push((
                e.id.clone(),
                match read(api, e.dev, e.metric) {
                    Ok(v) => Reading::Value(v),
                    Err(code) => Reading::Failed(format!("NVML hata kodu {code}")),
                },
            ));
        }
    }

    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }
}

#[repr(C)]
#[derive(Default)]
struct Bar1Memory {
    total: u64,
    free: u64,
    used: u64,
}

/// systemInfo için bir NVIDIA kartının değişmeyen bilgileri (yalnızca belgelenmiş NVML fonksiyonları).
/// Desteklemeyen fonksiyonun satırı yazılmaz.
#[derive(Debug, Clone, Default)]
pub struct StaticInfo {
    pub bus: u32,
    pub vendor_id: u32,
    pub device_id: u32,
    pub rows: Vec<(&'static str, String)>,
    /// nvmlDeviceGetNumGpuCores (CUDA çekirdeği sayısı).
    pub cores: Option<u32>,
    /// nvmlDeviceGetArchitecture (nvml.h NVML_DEVICE_ARCH_*: 6 Turing, 7 Ampere, 8 Ada …).
    pub arch: Option<u32>,
}

/// nvml.h NVML_DEVICE_ARCH_* değerlerinin adı.
pub fn arch_name(a: u32) -> Option<&'static str> {
    Some(match a {
        2 => "Kepler",
        3 => "Maxwell",
        4 => "Pascal",
        5 => "Volta",
        6 => "Turing",
        7 => "Ampere",
        8 => "Ada Lovelace",
        9 => "Hopper",
        _ => return None,
    })
}

/// NVML'den kart başına sabit bilgiler; nvml.dll yoksa ya da başlatılamazsa hata.
pub fn static_info() -> Result<Vec<StaticInfo>, String> {
    type StrFn = unsafe extern "C" fn(Dev, *mut u8, u32) -> i32;
    type U32Fn = unsafe extern "C" fn(Dev, *mut u32) -> i32;
    let api = Api::load()?;
    let lib = &api._lib;
    let text = |buf: &[u8]| String::from_utf8_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]).trim().to_owned();
    let mut out = Vec::new();
    // SAFETY: imzalar nvml.h prototipleriyle aynı; tamponlar NVML'nin belgelediği azami boyuttan (≤ 96 bayt) büyük.
    unsafe {
        let driver: Option<unsafe extern "C" fn(*mut u8, u32) -> i32> = lib.sym("nvmlSystemGetDriverVersion");
        let cuda: Option<unsafe extern "C" fn(*mut i32) -> i32> = lib.sym("nvmlSystemGetCudaDriverVersion_v2");
        let vbios: Option<StrFn> = lib.sym("nvmlDeviceGetVbiosVersion");
        let part: Option<StrFn> = lib.sym("nvmlDeviceGetBoardPartNumber");
        let bus_width: Option<U32Fn> = lib.sym("nvmlDeviceGetMemoryBusWidth");
        let cores: Option<U32Fn> = lib.sym("nvmlDeviceGetNumGpuCores");
        let max_clock: Option<unsafe extern "C" fn(Dev, u32, *mut u32) -> i32> = lib.sym("nvmlDeviceGetMaxClockInfo");
        let default_limit: Option<U32Fn> = lib.sym("nvmlDeviceGetPowerManagementDefaultLimit");
        let constraints: Option<unsafe extern "C" fn(Dev, *mut u32, *mut u32) -> i32> = lib.sym("nvmlDeviceGetPowerManagementLimitConstraints");
        let bar1: Option<unsafe extern "C" fn(Dev, *mut Bar1Memory) -> i32> = lib.sym("nvmlDeviceGetBAR1MemoryInfo");
        let compute: Option<unsafe extern "C" fn(Dev, *mut i32, *mut i32) -> i32> = lib.sym("nvmlDeviceGetCudaComputeCapability");
        let arch_fn: Option<U32Fn> = lib.sym("nvmlDeviceGetArchitecture");

        let mut common = Vec::new();
        let mut buf = [0u8; 96];
        if let Some(f) = driver
            && f(buf.as_mut_ptr(), buf.len() as u32) == NVML_SUCCESS
        {
            common.push(("NVIDIA Driver Version", text(&buf)));
        }
        let mut v = 0i32;
        if let Some(f) = cuda
            && f(&mut v) == NVML_SUCCESS
            && v > 0
        {
            common.push(("CUDA Driver Version", format!("{}.{}", v / 1000, v % 1000 / 10)));
        }

        let mut count = 0u32;
        if (api.get_count)(&mut count) != NVML_SUCCESS {
            count = 0;
        }
        for i in 0..count {
            let mut dev: Dev = std::ptr::null_mut();
            let mut pci = PciInfo::default();
            if (api.get_handle)(i, &mut dev) != NVML_SUCCESS || (api.get_pci)(dev, &mut pci) != NVML_SUCCESS {
                continue;
            }
            let mut rows = common.clone();
            let s = |f: Option<StrFn>, key: &'static str, rows: &mut Vec<(&'static str, String)>| {
                let mut b = [0u8; 96];
                if let Some(f) = f
                    && f(dev, b.as_mut_ptr(), b.len() as u32) == NVML_SUCCESS
                    && !text(&b).is_empty()
                {
                    rows.push((key, text(&b)));
                }
            };
            s(vbios, "Video BIOS Version", &mut rows);
            s(part, "Board Part Number", &mut rows);
            let (mut a, mut b) = (0i32, 0i32);
            if let Some(f) = compute
                && f(dev, &mut a, &mut b) == NVML_SUCCESS
            {
                rows.push(("CUDA Compute Capability", format!("{a}.{b}")));
            }
            let mut u = 0u32;
            let mut arch = None;
            if let Some(f) = arch_fn
                && f(dev, &mut u) == NVML_SUCCESS
            {
                arch = Some(u);
                rows.push(("GPU Architecture", arch_name(u).map_or_else(|| format!("kod {u}"), str::to_owned)));
            }
            let mut core_count = None;
            if let Some(f) = cores
                && f(dev, &mut u) == NVML_SUCCESS
                && u > 0
            {
                core_count = Some(u);
                rows.push(("Number of Unified Shaders", u.to_string()));
            }
            let mut mem = Memory::default();
            if (api.get_mem)(dev, &mut mem) == NVML_SUCCESS && mem.total > 0 {
                rows.push(("Memory Size", format!("{} MBytes", mem.total >> 20)));
            }
            if let Some(f) = bus_width
                && f(dev, &mut u) == NVML_SUCCESS
                && u > 0
            {
                rows.push(("Memory Bus Width", format!("{u}-bit")));
            }
            // nvmlClockType_t: 0 grafik, 2 bellek, 3 video.
            for (key, ty) in [("Maximum Graphics Clock", 0), ("Maximum Memory Clock", 2), ("Maximum Video Clock", 3)] {
                if let Some(f) = max_clock
                    && f(dev, ty, &mut u) == NVML_SUCCESS
                    && u > 0
                {
                    rows.push((key, format!("{u} MHz")));
                }
            }
            if let Some(f) = default_limit
                && f(dev, &mut u) == NVML_SUCCESS
                && u > 0
            {
                rows.push(("Default Power Limit", format!("{:.1} W", f64::from(u) / 1000.0)));
            }
            let (mut lo, mut hi) = (0u32, 0u32);
            if let Some(f) = constraints
                && f(dev, &mut lo, &mut hi) == NVML_SUCCESS
                && hi > 0
            {
                rows.push(("Power Limit Range", format!("{:.1} - {:.1} W", f64::from(lo) / 1000.0, f64::from(hi) / 1000.0)));
            }
            let mut bar = Bar1Memory::default();
            if let Some(f) = bar1
                && f(dev, &mut bar) == NVML_SUCCESS
                && bar.total > 0
            {
                let mb = bar.total >> 20;
                rows.push(("BAR1 Aperture Size", format!("{mb} MBytes")));
                // Yorum: klasik BAR1 256 MB'tır; daha büyük açıklık Resizable BAR'ın etkin olduğunu gösterir.
                rows.push(("Resizable BAR", if mb > 256 { "Enabled (BAR1 > 256 MB)".to_owned() } else { format!("Disabled (BAR1 = {mb} MB)") }));
            }
            out.push(StaticInfo { bus: pci.bus, vendor_id: pci.pci_device_id & 0xFFFF, device_id: pci.pci_device_id >> 16, rows, cores: core_count, arch });
        }
    }
    Ok(out)
}
