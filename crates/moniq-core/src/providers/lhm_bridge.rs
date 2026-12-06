//! LibreHardwareMonitor köprüsü (`moniq-lhm-bridge.exe`, .NET 8, PawnIO sürücüsü).
//!
//! Sürücü gerektiren sensörler buradan gelir:
//! - CPU: sıcaklık, voltaj (VID/SVI), güç (SMU/RAPL), gerçek çekirdek saatleri.
//!   Kullanım ve etkin saat `os_cpu` sağlayıcısındadır; köprüde okunmaz.
//! - Anakart: SuperIO / EC sıcaklık, voltaj ve fan RPM. ITE yongalarında LHM'nin genel adları
//!   ("Voltage #1", "Temperature #1", "Fan #1") yonganın pin adlarıyla gösterilir: VIN0..VINn,
//!   TMPIN0..n, FANIN0..n (LHM sensör indeksi = pin numarası). VIN0 "CPU VCORE", FANIN0 "CPU" olarak
//!   adlandırılır (ITE başvuru tasarımındaki bağlantı). LHM'nin 3VSB/VBAT için uyguladığı iç 2:1 bölücü
//!   geri alınır; böylece tüm VIN değerleri aynı ölçekte (pin voltajı) olur. Diğer yongalarda LHM adları kalır.
//! - Bellek: DDR5 SPD hub sıcaklığı, modülün kendi cihazı altında "Core". Bellek kullanımı `os_memory`'dedir.
//! - NVIDIA GPU (NvAPI üzerinden LHM): Hot Spot, Memory Junction, çekirdek voltajı ve Video Engine
//!   kullanımı. Diğer GPU ölçümleri NVML/D3DKMT sağlayıcılarındadır.
//!
//! Yönetici yetkisi yoksa PawnIO'ya erişilemez ve LHM 0 / varsayılan değerler döndürür.
//! Bu değerler gerçek ölçüm olmadığı için o durumda hiçbir sensör yayınlanmaz.

use super::Provider;
use crate::identity::slug;
use moniq_model::{DeviceId, DeviceKind, Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId, SensorKind};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

const PRIORITY: u8 = 20;
const EXE: &str = "moniq-lhm-bridge.exe";
const START_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_TIMEOUT: Duration = Duration::from_secs(3);
/// Keşifteki iki `list` arası.
const DISCOVER_GAP: Duration = Duration::from_millis(250);
const ARGS: [&str; 4] = ["--cpu", "--motherboard", "--memory", "--gpu"];
/// Art arda bu kadar yeniden başlatmadan sonra köprü kapalı kalır (sürekli çöken süreci döndürmeyiz).
const MAX_RESTARTS: u32 = 3;
/// Bu kadar başarılı okumadan sonra yeniden başlatma sayacı sıfırlanır.
const HEALTHY_RESET: u32 = 600;
/// Art arda bu kadar başarısız okuma köprünün takıldığı kabul edilir ve süreç yeniden başlatılır.
const MAX_FAILURES: u32 = 3;

#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Msg {
    Hello { admin: bool },
    List { sensors: Vec<LhmSensor> },
    Ok {},
    Values { values: HashMap<String, Option<f64>> },
    Spd { modules: Vec<SpdDump>, error: Option<String> },
    Error { message: String },
}

/// Köprünün `--spd` kipinde okuduğu bir SPD EEPROM'u (ham içerik; çözümleme `sysinfo::spd`).
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SpdDump {
    pub bus: u32,
    pub address: u8,
    pub index: u32,
    /// RAMSPDToolkit'in JEP106 tablosundan çözdüğü adlar.
    pub module_manufacturer: Option<String>,
    pub dram_manufacturer: Option<String>,
    pub hex: String,
}

impl SpdDump {
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let h = self.hex.as_bytes();
        if !h.len().is_multiple_of(2) {
            return None;
        }
        h.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
    }
}

/// SPD dökümü süresi sınırı: SMBus bayt bayt okunur, bu makinede iki DDR5 modül ~18 sn sürüyor.
const SPD_TIMEOUT: Duration = Duration::from_secs(120);

/// Başarılı SPD okuması süreç boyunca saklanır: EEPROM içeriği çalışırken değişmez ve okuması uzun sürer.
static SPD_CACHE: std::sync::Mutex<Option<Vec<SpdDump>>> = std::sync::Mutex::new(None);

/// SPD içeriği; ilk başarılı okumadan sonra önbellekten döner. Aynı anda gelen çağrılar ilk okumayı bekler
/// (SMBus'a tek döküm). Hata önbelleğe alınmaz, sonraki çağrı yeniden dener.
pub fn read_spd_cached() -> Result<Vec<SpdDump>, String> {
    let mut cache = SPD_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = cache.as_ref() {
        return Ok(v.clone());
    }
    let v = read_spd()?;
    *cache = Some(v.clone());
    Ok(v)
}

/// Bellek modüllerinin SPD içeriğini köprüden okur (systemInfo için). SMBus erişimi
/// yönetici yetkisi ve PawnIO ister; yoksa nedeni hata olarak döner.
pub fn read_spd() -> Result<Vec<SpdDump>, String> {
    let path = locate_bridge().ok_or("LHM köprüsü bulunamadı")?;
    let mut bridge = Bridge::spawn(&path, &["--memory", "--spd"])?;
    match bridge.recv(SPD_TIMEOUT) {
        Ok(Msg::Hello { .. }) => {}
        Ok(Msg::Error { message }) => return Err(message),
        Ok(_) => return Err("köprüden beklenmeyen yanıt".into()),
        Err(e) => return Err(bridge.exit_hint().unwrap_or(e)),
    }
    match bridge.recv(SPD_TIMEOUT)? {
        Msg::Spd { modules, error: None } => Ok(modules),
        Msg::Spd { modules, error: Some(e) } if modules.is_empty() => Err(e),
        Msg::Spd { modules, .. } => Ok(modules),
        Msg::Error { message } => Err(message),
        _ => Err("köprüden beklenmeyen yanıt".into()),
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LhmSensor {
    pub id: String,
    pub hw: String,
    pub hw_type: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub hw_name: Option<String>,
    /// LHM sensör indeksi (SuperIO'da pin numarası).
    #[serde(default)]
    pub index: Option<u32>,
    #[serde(default)]
    pub value: Option<f64>,
}

/// LHM'nin gerçek ölçüm vermediği gözlenen sensörler. Bunlar yayınlanmaz.
///
/// - AMD family 19h (Zen 3/4) "Core #N VID": LHM 0.9.6 bu makinede (Ryzen 7 7800X3D) tüm
///   çekirdeklerde sabit 1,550 V döndürdü; aynı değer sürücü erişimi yokken de geldi.
///   Gerçek ölçüm olduğu doğrulanamadığı için gösterilmez (2026-12-05).
pub fn known_bad(cpu_family: Option<u32>, s: &LhmSensor) -> bool {
    cpu_family == Some(0x19) && s.kind == "Voltage" && s.name.starts_with("Core #") && s.name.ends_with(" VID")
}

/// Cihaz özelliğinden ("19h / 61h / 2") işlemci ailesini okur.
fn cpu_family(inv: &Inventory) -> Option<u32> {
    let cpu = inv.devices.iter().find(|d| d.kind == DeviceKind::Cpu)?;
    let v = cpu.properties.iter().find(|p| p.key == "Family / Model / Stepping")?;
    u32::from_str_radix(v.value.split('h').next()?.trim(), 16).ok()
}

/// Köprü sensörlerinin bağlanacağı envanter cihazları.
#[derive(Default)]
pub struct Targets {
    pub cpus: Vec<DeviceId>,
    pub motherboard: Option<DeviceId>,
    pub memory: Option<DeviceId>,
    /// Bellek modülleri (SMBIOS sırasıyla); LHM "DIMM #N" → N. modül.
    pub modules: Vec<DeviceId>,
    /// (ad, cihaz) GPU'lar; LHM donanım adıyla eşlenir.
    pub gpus: Vec<(String, DeviceId)>,
}

impl Targets {
    fn from_inventory(inv: &Inventory) -> Self {
        let first = |k: DeviceKind| inv.devices.iter().find(|d| d.kind == k).map(|d| d.id.clone());
        Self {
            cpus: inv.devices.iter().filter(|d| d.kind == DeviceKind::Cpu).map(|d| d.id.clone()).collect(),
            motherboard: first(DeviceKind::Motherboard),
            memory: first(DeviceKind::Memory),
            modules: inv.devices.iter().filter(|d| d.kind == DeviceKind::MemoryModule).map(|d| d.id.clone()).collect(),
            gpus: inv.devices.iter().filter(|d| d.kind == DeviceKind::Gpu).map(|d| (d.name.clone(), d.id.clone())).collect(),
        }
    }
}

fn descriptor(device: DeviceId, kind: SensorKind, key: &str, label: &str, group: Option<&str>) -> SensorDescriptor {
    SensorDescriptor {
        id: SensorId::new(&device, kind, &slug(key)),
        device,
        kind,
        unit: kind.default_unit(),
        label: label.to_owned(),
        group: group.map(str::to_owned),
        priority: PRIORITY,
    }
}

/// LHM sensörünü MONIQ tanımına çevirir. Köprüde okunmaması gerekenler için `None`.
pub fn map_sensor(s: &LhmSensor, t: &Targets) -> Option<SensorDescriptor> {
    match s.hw_type.as_str() {
        "Cpu" => map_cpu(s, &t.cpus),
        "SuperIO" | "EmbeddedController" => map_board(s, t.motherboard.clone()?),
        "Memory" => map_dimm(s, t),
        "GpuNvidia" => map_gpu(s, t),
        _ => None,
    }
}

/// LHM'nin değere uyguladığı ölçeğin geri alınması gereken sensörler (bkz. modül açıklaması).
pub fn scale_of(s: &LhmSensor) -> f64 {
    let ite = s.hw_type == "SuperIO" && s.hw_name.as_deref().is_some_and(|n| n.starts_with("ITE"));
    if ite && s.kind == "Voltage" && matches!(s.name.as_str(), "+3V Standby" | "CMOS Battery") { 0.5 } else { 1.0 }
}

/// ITE yongasında LHM genel adı → pin adı. Genel ad değilse (LHM'nin anakarta özel eşlemesi) `None`.
fn ite_pin_label(s: &LhmSensor) -> Option<String> {
    let idx = s.index?;
    let generic = |p: &str| s.name.starts_with(p) && s.name[p.len()..].trim().parse::<u32>().is_ok();
    match s.kind.as_str() {
        "Voltage" if generic("Voltage #") || matches!(s.name.as_str(), "+3V Standby" | "CMOS Battery") => {
            Some(if idx == 0 { "CPU VCORE".into() } else { format!("VIN{idx}") })
        }
        "Temperature" if generic("Temperature #") => Some(format!("TMPIN{idx}")),
        "Fan" if generic("Fan #") => Some(if idx == 0 { "CPU".into() } else { format!("FANIN{idx}") }),
        _ => None,
    }
}

/// NVIDIA: yalnızca NVML'de olmayan ölçümler.
fn map_gpu(s: &LhmSensor, t: &Targets) -> Option<SensorDescriptor> {
    let (kind, key, label) = match (s.kind.as_str(), s.name.as_str()) {
        ("Temperature", "GPU Hot Spot") => (SensorKind::Temperature, "hot-spot", "Hot Spot"),
        ("Temperature", "GPU Memory Junction") => (SensorKind::Temperature, "memory-junction", "Memory"),
        ("Voltage", "GPU Core Voltage") => (SensorKind::Voltage, "core", "GPU"),
        ("Load", "GPU Video Engine") => (SensorKind::Load, "video-engine", "Video Engine"),
        _ => return None,
    };
    let name = s.hw_name.as_deref()?;
    let device = t.gpus.iter().find(|(n, _)| n == name)?.1.clone();
    Some(descriptor(device, kind, key, label, None))
}

/// SuperIO/EC: kontrol (fan görev döngüsü) kapsam dışı; kimlikte yonga adı tutulur ki iki yonga çakışmasın.
fn map_board(s: &LhmSensor, device: DeviceId) -> Option<SensorDescriptor> {
    let kind = match s.kind.as_str() {
        "Temperature" => SensorKind::Temperature,
        "Voltage" => SensorKind::Voltage,
        "Fan" => SensorKind::Fan,
        "Current" => SensorKind::Current,
        "Power" => SensorKind::Power,
        _ => return None,
    };
    let chip = s.hw_name.as_deref().unwrap_or(&s.hw);
    let label = if chip.starts_with("ITE") { ite_pin_label(s) } else { None }.unwrap_or_else(|| s.name.clone());
    Some(descriptor(device, kind, &format!("{chip} {}", s.name), &label, Some(chip)))
}

/// Yalnızca SPD hub sıcaklığı. Eşik/çözünürlük değerleri ve zamanlamalar ölçüm değil, sabit SPD verisidir.
/// "DIMM #N" N. bellek modülü cihazına "Core" olarak bağlanır; modül yoksa bellek cihazına.
fn map_dimm(s: &LhmSensor, t: &Targets) -> Option<SensorDescriptor> {
    if !s.hw.starts_with("/memory/dimm/") || s.kind != "Temperature" || !s.name.starts_with("DIMM #") {
        return None;
    }
    let n: usize = s.name["DIMM #".len()..].trim().parse().ok()?;
    match n.checked_sub(1).and_then(|i| t.modules.get(i)) {
        Some(m) => Some(descriptor(m.clone(), SensorKind::Temperature, "spd-hub", "Core", None)),
        None => Some(descriptor(t.memory.clone()?, SensorKind::Temperature, &s.name, &s.name, None)),
    }
}

/// HWMonitor düzenindeki CPU sensör adları; LHM'nin kendi adı değişmeyen kimlik anahtarı olarak kalır.
fn cpu_label(name: &str) -> String {
    if name == "Core (Tctl/Tdie)" {
        return "Package".into();
    }
    if name == "Bus Speed" {
        return "CPU BCLK".into();
    }
    // "CCD1 (Tdie)" → "CCD #0"
    if let Some(n) = name.strip_prefix("CCD").and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse::<u32>().ok()) {
        return format!("CCD #{}", n.saturating_sub(1));
    }
    // "Core #3 (SMU)" → "Core #2"
    if let Some(n) = name.strip_prefix("Core #").and_then(|r| r.strip_suffix(" (SMU)")).and_then(|n| n.parse::<u32>().ok()) {
        return format!("Core #{}", n.saturating_sub(1));
    }
    name.to_owned()
}

fn map_cpu(s: &LhmSensor, cpu_ids: &[DeviceId]) -> Option<SensorDescriptor> {
    let kind = match s.kind.as_str() {
        "Temperature" => SensorKind::Temperature,
        "Voltage" => SensorKind::Voltage,
        "Power" => SensorKind::Power,
        "Current" => SensorKind::Current,
        "Clock" => SensorKind::Clock,
        _ => return None, // Load → os_cpu; Factor/Data şimdilik yok
    };
    // Etkin saatler os_cpu'da (aynı APERF/MPERF ölçümünün işletim sistemi karşılığı): tekrar okunmaz.
    if kind == SensorKind::Clock && s.name.contains("Effective") {
        return None;
    }
    if kind == SensorKind::Clock && s.name == "Cores (Average)" {
        return None; // türetilmiş değer; çekirdek saatlerinden hesaplanır, ayrı ölçüm değil
    }
    // "/amdcpu/0" → 0
    let idx: usize = s.hw.rsplit('/').next()?.parse().ok()?;
    let device = cpu_ids.get(idx)?.clone();
    let per_core = s.name.starts_with("Core #") || s.name.starts_with("CCD");
    let group = match kind {
        SensorKind::Clock if per_core => Some("Core Clocks"),
        SensorKind::Power if per_core => Some("Core Powers"),
        SensorKind::Voltage if per_core => Some("Core VIDs"),
        SensorKind::Temperature if per_core => Some("Core Temperatures"),
        _ => None,
    };
    Some(descriptor(device, kind, &s.name, &cpu_label(&s.name), group))
}

fn locate_bridge() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MONIQ_LHM_BRIDGE").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [dir.join(EXE), dir.join("lhm-bridge").join(EXE), dir.join("..").join("lhm-bridge").join(EXE)].into_iter().find(|p| p.is_file())
}

struct Bridge {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
}

impl Bridge {
    fn spawn(path: &PathBuf, args: &[&str]) -> Result<Self, String> {
        let mut cmd = Command::new(path);
        cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(|e| format!("{} başlatılamadı: {e}", path.display()))?;
        let stdin = child.stdin.take().ok_or("stdin yok")?;
        let stdout = child.stdout.take().ok_or("stdout yok")?;
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("lhm-bridge-reader".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { child, stdin, rx })
    }

    /// Köprü el sıkışmadan çıktıysa nedeni: .NET barındırıcısının belgelenmiş çıkış kodları
    /// (0x80008083 çalışma zamanı yok, 0x80008096 gereken framework yok).
    fn exit_hint(&mut self) -> Option<String> {
        let code = (0..10).find_map(|_| match self.child.try_wait() {
            Ok(Some(st)) => Some(st.code()),
            _ => {
                std::thread::sleep(Duration::from_millis(50));
                None
            }
        })??;
        Some(match code as u32 {
            0x8000_8083 | 0x8000_8096 => ".NET 8 çalışma zamanı (Microsoft.NETCore.App 8.x, x64) bulunamadı; LHM köprüsü çalışamıyor".into(),
            c => format!("köprü süreci el sıkışmadan çıktı (çıkış kodu 0x{c:08X})"),
        })
    }

    fn recv(&self, timeout: Duration) -> Result<Msg, String> {
        match self.rx.recv_timeout(timeout) {
            Ok(line) => serde_json::from_str(&line).map_err(|e| format!("köprü yanıtı çözülemedi: {e}")),
            Err(RecvTimeoutError::Timeout) => Err("köprü zaman aşımı".into()),
            Err(RecvTimeoutError::Disconnected) => Err("köprü süreci sonlandı".into()),
        }
    }

    fn request(&mut self, cmd: &str, timeout: Duration) -> Result<Msg, String> {
        // Önceki zaman aşımından kalan geç yanıtları at; yoksa yanıtlar istekle kayar.
        while self.rx.try_recv().is_ok() {}
        writeln!(self.stdin, "{cmd}").and_then(|_| self.stdin.flush()).map_err(|e| format!("köprüye yazılamadı: {e}"))?;
        match self.recv(timeout)? {
            Msg::Error { message } => Err(message),
            m => Ok(m),
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = writeln!(self.stdin, "quit");
        let _ = self.stdin.flush();
        // Kısa süre bekle, kapanmazsa sonlandır.
        for _ in 0..20 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Bir MONIQ sensörünün LHM kaynağı.
#[derive(Debug, Clone, PartialEq)]
enum Src {
    /// LHM sensörü ve değere uygulanacak çarpan.
    One(String, f64),
    /// LHM sensörlerinin toplamı (ör. çekirdek güçlerinden "Cores"); biri okunamazsa toplam da yok.
    Sum(Vec<String>),
}

impl Src {
    fn ids(&self) -> Vec<&String> {
        match self {
            Src::One(id, _) => vec![id],
            Src::Sum(ids) => ids.iter().collect(),
        }
    }

    fn value(&self, values: &HashMap<String, Option<f64>>) -> Option<f64> {
        let get = |id: &String| values.get(id).copied().flatten();
        match self {
            Src::One(id, k) => get(id).map(|v| v * k),
            Src::Sum(ids) => ids.iter().map(get).sum(),
        }
    }
}

pub struct LhmBridgeProvider {
    bridge: Option<Bridge>,
    status: ProviderStatus,
    /// MONIQ sensör kimliği → LHM kaynağı
    map: HashMap<SensorId, Src>,
    path: Option<PathBuf>,
    restarts: u32,
    healthy_polls: u32,
    failures: u32,
}

impl LhmBridgeProvider {
    pub fn new() -> Self {
        Self {
            bridge: None,
            status: ProviderStatus::Unavailable("başlatılmadı".into()),
            map: HashMap::new(),
            path: None,
            restarts: 0,
            healthy_polls: 0,
            failures: 0,
        }
    }

    fn subscribe(&mut self) -> Result<(), String> {
        let Some(bridge) = &mut self.bridge else { return Err("köprü yok".into()) };
        let mut ids: Vec<&String> = self.map.values().flat_map(Src::ids).collect();
        ids.sort();
        ids.dedup();
        let cmd = format!("sub {}", serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()));
        bridge.request(&cmd, START_TIMEOUT).map(|_| ())
    }

    /// Çöken ya da takılan köprüyü yeniden başlatır ve aynı sensörlere abone olur.
    fn restart(&mut self) -> Result<(), String> {
        let path = self.path.clone().ok_or("köprü yolu yok")?;
        self.restarts += 1;
        self.healthy_polls = 0;
        self.failures = 0;
        let bridge = Bridge::spawn(&path, &ARGS)?;
        match bridge.recv(START_TIMEOUT)? {
            Msg::Hello { admin: true } => {}
            Msg::Hello { admin: false } => return Err("yeniden başlatılan köprüde yönetici yetkisi yok".into()),
            other => return Err(format!("beklenmeyen ilk mesaj: {other:?}")),
        }
        self.bridge = Some(bridge);
        self.subscribe()?;
        self.status = ProviderStatus::Active;
        Ok(())
    }

    fn fail_all(&self, out: &mut Vec<(SensorId, Reading)>, e: &str) {
        out.extend(self.map.keys().map(|id| (id.clone(), Reading::Failed(e.to_owned()))));
    }
}

impl Default for LhmBridgeProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl Provider for LhmBridgeProvider {
    fn name(&self) -> &'static str {
        "lhm"
    }

    fn discover(&mut self, inv: &Inventory) -> Vec<SensorDescriptor> {
        let targets = Targets::from_inventory(inv);
        let Some(path) = locate_bridge() else {
            self.status = ProviderStatus::Unavailable(format!("{EXE} bulunamadı"));
            return Vec::new();
        };
        self.path = Some(path.clone());
        let mut bridge = match Bridge::spawn(&path, &ARGS) {
            Ok(b) => b,
            Err(e) => {
                self.status = ProviderStatus::Unavailable(e);
                return Vec::new();
            }
        };
        match bridge.recv(START_TIMEOUT) {
            Ok(Msg::Hello { admin: true, .. }) => {}
            Ok(Msg::Hello { admin: false, .. }) => {
                self.status = ProviderStatus::Unavailable(
                    "yönetici yetkisi yok: PawnIO sürücüsüne erişilemiyor; CPU sıcaklık/voltaj/güç, anakart ve DIMM sensörleri okunamıyor".into(),
                );
                return Vec::new();
            }
            Ok(Msg::Error { message }) => {
                self.status = ProviderStatus::Unavailable(message);
                return Vec::new();
            }
            Ok(other) => {
                self.status = ProviderStatus::Unavailable(format!("beklenmeyen ilk mesaj: {other:?}"));
                return Vec::new();
            }
            Err(e) => {
                self.status = ProviderStatus::Unavailable(bridge.exit_hint().unwrap_or(e));
                return Vec::new();
            }
        }
        // İki örnek alınır: bazı sensörler (enerji sayacından hesaplanan güçler) ilk güncellemede henüz değer vermez;
        // iki okuma arasındaki fark yeterlidir, aralığın uzunluğu gerekmez (açılışı kısa tutmak için 250 ms).
        // Hiçbir örnekte değer vermeyen sensör bu donanımda desteklenmiyor demektir ve yayınlanmaz.
        let mut sensors: Vec<LhmSensor> = Vec::new();
        let mut has_value: HashSet<String> = HashSet::new();
        for i in 0..2 {
            if i > 0 {
                std::thread::sleep(DISCOVER_GAP);
            }
            match bridge.request("list", START_TIMEOUT) {
                Ok(Msg::List { sensors: list }) => {
                    has_value.extend(list.iter().filter(|s| s.value.is_some_and(f64::is_finite)).map(|s| s.id.clone()));
                    sensors = list;
                }
                Ok(other) => {
                    self.status = ProviderStatus::Unavailable(format!("beklenmeyen yanıt: {other:?}"));
                    return Vec::new();
                }
                Err(e) => {
                    self.status = ProviderStatus::Unavailable(e);
                    return Vec::new();
                }
            }
        }
        let family = cpu_family(inv);
        let mut out = Vec::new();
        // Çekirdek başına SMU güçleri → işlemci başına toplam "Cores".
        let mut core_powers: HashMap<DeviceId, Vec<String>> = HashMap::new();
        for s in sensors.iter().filter(|s| has_value.contains(&s.id) && !known_bad(family, s)) {
            if let Some(d) = map_sensor(s, &targets) {
                if s.hw_type == "Cpu" && s.kind == "Power" && s.name.starts_with("Core #") && s.name.ends_with("(SMU)") {
                    core_powers.entry(d.device.clone()).or_default().push(s.id.clone());
                }
                self.map.insert(d.id.clone(), Src::One(s.id.clone(), scale_of(s)));
                out.push(d);
            }
        }
        for (device, ids) in core_powers {
            let d = descriptor(device, SensorKind::Power, "cores-total", "Cores", None);
            self.map.insert(d.id.clone(), Src::Sum(ids));
            out.push(d);
        }
        self.status = if out.is_empty() { ProviderStatus::Unavailable("LHM sensör bildirmedi".into()) } else { ProviderStatus::Active };
        self.bridge = Some(bridge);
        out
    }

    fn activate(&mut self, owned: &HashSet<SensorId>) {
        self.map.retain(|id, _| owned.contains(id));
        if self.bridge.is_none() {
            return;
        }
        if self.map.is_empty() {
            self.bridge = None; // köprüyü kapat
            self.path = None; // yeniden başlatma da yok
            return;
        }
        if let Err(e) = self.subscribe() {
            self.status = ProviderStatus::Unavailable(e);
            self.bridge = None;
        }
    }

    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        if self.map.is_empty() {
            return;
        }
        if self.bridge.is_none() {
            if self.path.is_none() || self.restarts >= MAX_RESTARTS {
                return; // kalıcı olarak kapalı; durum mesajı nedenini söyler
            }
            if let Err(e) = self.restart() {
                self.bridge = None;
                self.status = ProviderStatus::Unavailable(format!("köprü yeniden başlatılamadı ({}/{MAX_RESTARTS}): {e}", self.restarts));
                self.fail_all(out, &e);
                return;
            }
        }
        let Some(bridge) = &mut self.bridge else { return };
        match bridge.request("poll", POLL_TIMEOUT) {
            Ok(Msg::Values { values }) => {
                self.failures = 0;
                self.healthy_polls += 1;
                if self.healthy_polls >= HEALTHY_RESET {
                    self.restarts = 0;
                }
                for (id, src) in &self.map {
                    let r = match src.value(&values) {
                        Some(v) => Reading::Value(v),
                        None => Reading::Failed("LHM değer döndürmedi".into()),
                    };
                    out.push((id.clone(), r));
                }
            }
            Ok(other) => {
                self.failures += 1;
                self.fail_all(out, &format!("beklenmeyen yanıt: {other:?}"));
            }
            Err(e) => {
                self.failures += 1;
                self.fail_all(out, &e);
                if e.contains("sonlandı") || self.failures >= MAX_FAILURES {
                    // Drop süreci kapatır; sonraki tikte yeniden başlatılır.
                    self.bridge = None;
                    self.status = ProviderStatus::Unavailable(format!("köprü durdu: {e}"));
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
    use super::*;

    fn s(kind: &str, name: &str) -> LhmSensor {
        LhmSensor {
            id: format!("/amdcpu/0/x/{name}"),
            hw: "/amdcpu/0".into(),
            hw_type: "Cpu".into(),
            kind: kind.into(),
            name: name.into(),
            hw_name: None,
            index: None,
            value: None,
        }
    }

    #[test]
    fn mapping_rules() {
        let cpus = Targets { cpus: vec![DeviceId::new("cpu/0")], ..Default::default() };
        let t = map_sensor(&s("Temperature", "Core (Tctl/Tdie)"), &cpus).unwrap();
        assert_eq!((t.id.0.as_str(), t.label.as_str()), ("cpu/0/temperature/core-tctl-tdie", "Package"), "kimlik değişmez, ad HWMonitor düzeninde");
        assert_eq!(map_sensor(&s("Temperature", "CCD1 (Tdie)"), &cpus).unwrap().label, "CCD #0");
        assert_eq!(map_sensor(&s("Power", "Core #3 (SMU)"), &cpus).unwrap().label, "Core #2");
        assert_eq!(map_sensor(&s("Clock", "Bus Speed"), &cpus).unwrap().label, "CPU BCLK");
        let c = map_sensor(&s("Clock", "Core #3"), &cpus).unwrap();
        assert_eq!((c.id.0.as_str(), c.group.as_deref()), ("cpu/0/clock/core-3", Some("Core Clocks")));
        assert!(map_sensor(&s("Load", "CPU Total"), &cpus).is_none(), "kullanım os_cpu'da");
        assert!(map_sensor(&s("Clock", "Core #1 (Effective)"), &cpus).is_none(), "etkin saat os_cpu'da");
        assert!(map_sensor(&s("Factor", "Core #1"), &cpus).is_none());
        let gpus = Targets { gpus: vec![("NVIDIA GeForce RTX 3080".into(), DeviceId::new("gpu/0"))], ..Default::default() };
        let gpu = |kind: &str, name: &str| LhmSensor { hw_type: "GpuNvidia".into(), hw_name: Some("NVIDIA GeForce RTX 3080".into()), ..s(kind, name) };
        assert!(map_sensor(&gpu("Temperature", "GPU Core"), &gpus).is_none(), "NVML'de olan GPU ölçümü köprüden okunmaz");
        let hs = map_sensor(&gpu("Temperature", "GPU Hot Spot"), &gpus).unwrap();
        assert_eq!((hs.id.0.as_str(), hs.label.as_str()), ("gpu/0/temperature/hot-spot", "Hot Spot"));
        assert_eq!(map_sensor(&gpu("Temperature", "GPU Memory Junction"), &gpus).unwrap().label, "Memory");
    }

    #[test]
    fn board_and_dimm_mapping() {
        let t = Targets {
            motherboard: Some(DeviceId::new("motherboard")),
            memory: Some(DeviceId::new("memory")),
            modules: vec![DeviceId::new("memory/dimm/dimm-1")],
            ..Default::default()
        };
        let sio = |kind: &str, name: &str, index: u32| LhmSensor {
            id: format!("/lpc/it8689e/0/x/{name}"),
            hw: "/lpc/it8689e/0".into(),
            hw_type: "SuperIO".into(),
            kind: kind.into(),
            name: name.into(),
            hw_name: Some("ITE IT8689E".into()),
            index: Some(index),
            value: None,
        };
        let f = map_sensor(&sio("Fan", "Fan #2", 1), &t).unwrap();
        assert_eq!((f.id.0.as_str(), f.label.as_str(), f.group.as_deref()), ("motherboard/fan/ite-it8689e-fan-2", "FANIN1", Some("ITE IT8689E")));
        assert_eq!(map_sensor(&sio("Fan", "Fan #1", 0), &t).unwrap().label, "CPU");
        assert_eq!(map_sensor(&sio("Voltage", "Voltage #1", 0), &t).unwrap().label, "CPU VCORE");
        assert_eq!(map_sensor(&sio("Temperature", "Temperature #1", 0), &t).unwrap().label, "TMPIN0");
        let vsb = sio("Voltage", "+3V Standby", 7);
        assert_eq!((map_sensor(&vsb, &t).unwrap().label.as_str(), scale_of(&vsb)), ("VIN7", 0.5), "LHM'nin 2:1 bölücüsü geri alınır");
        assert_eq!(scale_of(&sio("Voltage", "Voltage #2", 1)), 1.0);
        assert!(map_sensor(&sio("Control", "Fan #1", 0), &t).is_none(), "fan kontrolü kapsam dışı");
        let dimm = |kind: &str, name: &str| LhmSensor {
            id: "/memory/dimm/1/x".into(),
            hw: "/memory/dimm/1".into(),
            hw_type: "Memory".into(),
            kind: kind.into(),
            name: name.into(),
            hw_name: None,
            index: None,
            value: None,
        };
        let d1 = map_sensor(&dimm("Temperature", "DIMM #1"), &t).unwrap();
        assert_eq!((d1.id.0.as_str(), d1.label.as_str()), ("memory/dimm/dimm-1/temperature/spd-hub", "Core"));
        assert_eq!(map_sensor(&dimm("Temperature", "DIMM #2"), &t).unwrap().id.0, "memory/temperature/dimm-2", "modülü olmayan DIMM bellek cihazına");
        assert!(map_sensor(&dimm("Temperature", "Thermal Sensor High Limit"), &t).is_none(), "eşik değeri ölçüm değil");
        assert!(map_sensor(&dimm("Timing", "tAA (CAS Latency Time)"), &t).is_none());
        let mut ram = dimm("Load", "Memory");
        ram.hw = "/ram".into();
        assert!(map_sensor(&ram, &t).is_none(), "bellek kullanımı os_memory'de");
    }

    #[test]
    fn zen_vid_is_excluded() {
        assert!(known_bad(Some(0x19), &s("Voltage", "Core #3 VID")));
        assert!(!known_bad(Some(0x19), &s("Voltage", "SoC")));
        assert!(!known_bad(Some(0x6), &s("Voltage", "Core #3 VID")));
    }

    #[test]
    fn parses_bridge_messages() {
        let m: Msg = serde_json::from_str(r#"{"type":"hello","admin":false,"lhm":"0.9.6.0"}"#).unwrap();
        assert!(matches!(m, Msg::Hello { admin: false, .. }));
        let m: Msg = serde_json::from_str(r#"{"type":"values","values":{"/a/0/t/1":41.5,"/a/0/t/2":null}}"#).unwrap();
        let Msg::Values { values } = m else { panic!() };
        assert_eq!(values["/a/0/t/1"], Some(41.5));
        assert_eq!(values["/a/0/t/2"], None);
    }
}
