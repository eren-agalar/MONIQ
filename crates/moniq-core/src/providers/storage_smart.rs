//! Disk sağlık sensörleri: NVMe SMART/Health log sayfası (02h) ve ATA SMART öznitelikleri.
//!
//! - NVMe: `IOCTL_STORAGE_QUERY_PROPERTY` + `StorageDeviceProtocolSpecificProperty` (stornvme).
//! - ATA/SATA: `SMART_RCV_DRIVE_DATA` (READ ATTRIBUTES). Okuma/yazma erişimli tanıtıcı ister,
//!   bu da yönetici yetkisi demektir.
//!
//! USB, RAID ve diğer arayüzlerde SMART okunmaz; bunlar `notes` ile açıklanır, sensör uydurulmaz.

use super::Provider;
use moniq_model::{DeviceId, DeviceKind, Inventory, ProviderStatus, Reading, SensorDescriptor, SensorId, SensorKind, Unit};
use std::collections::HashSet;

const PRIORITY: u8 = 20;
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
pub const NVME_HEALTH_LOG_LEN: usize = 512;

fn u128_at(b: &[u8], o: usize) -> u128 {
    u128::from_le_bytes(b[o..o + 16].try_into().unwrap())
}

/// Kelvin → °C; 0 "uygulanmamış" demektir.
fn kelvin(raw: u16) -> Option<f64> {
    (raw != 0).then(|| f64::from(raw) - 273.15)
}

/// NVMe 1.4 "SMART / Health Information" (log 02h) içinden kullanılan alanlar.
#[derive(Debug, Clone, PartialEq)]
pub struct NvmeHealth {
    pub critical_warning: u8,
    pub composite_temp: Option<f64>,
    pub available_spare: u8,
    pub percentage_used: u8,
    /// Birim: 1000 × 512 bayt.
    pub data_units_read: u128,
    pub data_units_written: u128,
    pub power_cycles: u128,
    pub power_on_hours: u128,
    pub unsafe_shutdowns: u128,
    pub media_errors: u128,
    pub temp_sensors: [Option<f64>; 8],
}

pub fn parse_nvme_health(b: &[u8]) -> Option<NvmeHealth> {
    if b.len() < NVME_HEALTH_LOG_LEN {
        return None;
    }
    let w = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let mut temp_sensors = [None; 8];
    for (i, t) in temp_sensors.iter_mut().enumerate() {
        *t = kelvin(w(200 + i * 2));
    }
    Some(NvmeHealth {
        critical_warning: b[0],
        composite_temp: kelvin(w(1)),
        available_spare: b[3],
        percentage_used: b[5],
        data_units_read: u128_at(b, 32),
        data_units_written: u128_at(b, 48),
        power_cycles: u128_at(b, 112),
        power_on_hours: u128_at(b, 128),
        unsafe_shutdowns: u128_at(b, 144),
        media_errors: u128_at(b, 160),
        temp_sensors,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtaAttr {
    pub id: u8,
    pub current: u8,
    pub worst: u8,
    pub raw: u64,
}

/// SMART READ DATA (512 bayt): ofset 2'den itibaren 30 × 12 baytlık öznitelik tablosu.
pub fn parse_ata_attributes(b: &[u8]) -> Vec<AtaAttr> {
    let mut out = Vec::new();
    for i in 0..30 {
        let o = 2 + i * 12;
        let Some(e) = b.get(o..o + 12) else { break };
        if e[0] == 0 {
            continue;
        }
        let mut raw = [0u8; 8];
        raw[..6].copy_from_slice(&e[5..11]);
        out.push(AtaAttr { id: e[0], current: e[3], worst: e[4], raw: u64::from_le_bytes(raw) });
    }
    out
}

/// Bir disk sensörünün değeri nereden okunur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Src {
    NvmeCompositeTemp,
    NvmeTempSensor(usize),
    NvmeSpare,
    NvmeUsed,
    /// 100 − Percentage Used (kalan dayanıklılık).
    NvmeHealth,
    NvmeRead,
    NvmeWritten,
    NvmePowerOnHours,
    NvmePowerCycles,
    NvmeUnsafeShutdowns,
    NvmeMediaErrors,
    NvmeCriticalWarning,
    /// ATA öznitelik kimliği; sıcaklıkta ham değerin düşük baytı, sayaçlarda düşük 32 bit.
    AtaTemp(u8),
    AtaCount(u8),
}

fn nvme_value(s: Src, h: &NvmeHealth) -> Option<f64> {
    let gib = |units: u128| units as f64 * 512_000.0 / GIB;
    Some(match s {
        Src::NvmeCompositeTemp => h.composite_temp?,
        Src::NvmeTempSensor(i) => h.temp_sensors[i]?,
        Src::NvmeSpare => f64::from(h.available_spare),
        Src::NvmeUsed => f64::from(h.percentage_used),
        Src::NvmeHealth => (100.0 - f64::from(h.percentage_used)).max(0.0),
        Src::NvmeRead => gib(h.data_units_read),
        Src::NvmeWritten => gib(h.data_units_written),
        Src::NvmePowerOnHours => h.power_on_hours as f64,
        Src::NvmePowerCycles => h.power_cycles as f64,
        Src::NvmeUnsafeShutdowns => h.unsafe_shutdowns as f64,
        Src::NvmeMediaErrors => h.media_errors as f64,
        Src::NvmeCriticalWarning => f64::from(h.critical_warning),
        _ => return None,
    })
}

fn ata_value(s: Src, attrs: &[AtaAttr]) -> Option<f64> {
    let find = |id: u8| attrs.iter().find(|a| a.id == id);
    match s {
        Src::AtaTemp(id) => find(id).map(|a| (a.raw & 0xFF) as f64).filter(|&t| t > 0.0 && t < 125.0),
        Src::AtaCount(id) => find(id).map(|a| (a.raw & 0xFFFF_FFFF) as f64),
        _ => None,
    }
}

fn nvme_sensors(h: &NvmeHealth) -> Vec<(Src, SensorKind, Unit, String, String)> {
    let mut v = Vec::new();
    let mut add = |s: Src, kind: SensorKind, unit: Unit, key: &str, label: &str| {
        if nvme_value(s, h).is_some() {
            v.push((s, kind, unit, key.to_owned(), label.to_owned()));
        }
    };
    add(Src::NvmeCompositeTemp, SensorKind::Temperature, Unit::Celsius, "composite", "Assembly");
    for i in 0..8 {
        add(Src::NvmeTempSensor(i), SensorKind::Temperature, Unit::Celsius, &format!("sensor-{}", i + 1), &format!("Sensor {}", i + 1));
    }
    add(Src::NvmeSpare, SensorKind::Other, Unit::Percent, "available-spare", "Available Spare");
    add(Src::NvmeUsed, SensorKind::Other, Unit::Percent, "percentage-used", "Percentage Used");
    add(Src::NvmeHealth, SensorKind::Other, Unit::Percent, "health-status", "Health Status");
    add(Src::NvmeRead, SensorKind::Data, Unit::GigaByte, "data-read", "Data Read");
    add(Src::NvmeWritten, SensorKind::Data, Unit::GigaByte, "data-written", "Data Written");
    add(Src::NvmePowerOnHours, SensorKind::Other, Unit::Count, "power-on-hours", "Power-On-Hours");
    add(Src::NvmePowerCycles, SensorKind::Other, Unit::Count, "power-cycles", "Power Cycle Count");
    add(Src::NvmeUnsafeShutdowns, SensorKind::Other, Unit::Count, "unsafe-shutdowns", "Unsafe Shutdowns");
    add(Src::NvmeMediaErrors, SensorKind::Other, Unit::Count, "media-errors", "Media Errors");
    add(Src::NvmeCriticalWarning, SensorKind::Other, Unit::Count, "critical-warning", "Critical Warning");
    v
}

fn ata_sensors(attrs: &[AtaAttr]) -> Vec<(Src, SensorKind, Unit, String, String)> {
    let mut v = Vec::new();
    // 194 yoksa 190 (Airflow Temperature) kullanılır; ikisi aynı ölçüm olarak tek sensördür.
    if let Some(src) = [Src::AtaTemp(194), Src::AtaTemp(190)].into_iter().find(|&s| ata_value(s, attrs).is_some()) {
        v.push((src, SensorKind::Temperature, Unit::Celsius, "drive".to_owned(), "Assembly".to_owned()));
    }
    for (id, key, label) in [
        (5u8, "reallocated-sectors", "Reallocated Sectors"),
        (9, "power-on-hours", "Power-On-Hours"),
        (12, "power-cycles", "Power Cycle Count"),
        (197, "pending-sectors", "Current Pending Sectors"),
        (198, "uncorrectable-sectors", "Offline Uncorrectable"),
        (199, "crc-errors", "UDMA CRC Errors"),
    ] {
        if ata_value(Src::AtaCount(id), attrs).is_some() {
            v.push((Src::AtaCount(id), SensorKind::Other, Unit::Count, key.to_owned(), label.to_owned()));
        }
    }
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Proto {
    Nvme,
    Ata,
}

struct Disk {
    index: u32,
    proto: Proto,
    sensors: Vec<(SensorId, Src)>,
}

pub struct StorageSmartProvider {
    status: ProviderStatus,
    disks: Vec<Disk>,
    notes: Vec<String>,
}

impl StorageSmartProvider {
    pub fn new() -> Self {
        Self { status: ProviderStatus::Unavailable("başlatılmadı".into()), disks: Vec::new(), notes: Vec::new() }
    }
}

impl Default for StorageSmartProvider {
    fn default() -> Self {
        Self::new()
    }
}

enum Data {
    Nvme(Box<NvmeHealth>),
    Ata(Vec<AtaAttr>),
}

fn read(index: u32, proto: Proto) -> Result<Data, String> {
    match proto {
        Proto::Nvme => {
            sys::nvme_health_log(index).and_then(|b| parse_nvme_health(&b).ok_or_else(|| "kısa NVMe log sayfası".into())).map(|h| Data::Nvme(Box::new(h)))
        }
        Proto::Ata => sys::ata_smart_data(index).map(|b| Data::Ata(parse_ata_attributes(&b))),
    }
}

fn value(src: Src, d: &Data) -> Option<f64> {
    match d {
        Data::Nvme(h) => nvme_value(src, h),
        Data::Ata(a) => ata_value(src, a),
    }
}

impl Provider for StorageSmartProvider {
    fn name(&self) -> &'static str {
        "smart"
    }

    fn discover(&mut self, inv: &Inventory) -> Vec<SensorDescriptor> {
        let prop = |d: &moniq_model::Device, k: &str| d.properties.iter().find(|p| p.key == k).map(|p| p.value.clone());
        let mut out = Vec::new();
        for dev in inv.devices.iter().filter(|d| d.kind == DeviceKind::Storage) {
            let Some(index) = prop(dev, "Physical Drive").and_then(|v| v.parse::<u32>().ok()) else {
                continue;
            };
            let bus = prop(dev, "Interface").unwrap_or_else(|| "bilinmeyen arayüz".into());
            let proto = match bus.as_str() {
                "NVMe" => Proto::Nvme,
                "ATA" | "SATA" => Proto::Ata,
                _ => {
                    self.notes.push(format!("{} ({bus}): bu arayüzde SMART okunmuyor", dev.name));
                    continue;
                }
            };
            let data = match read(index, proto) {
                Ok(d) => d,
                Err(e) => {
                    self.notes.push(format!("{}: {e}", dev.name));
                    continue;
                }
            };
            let list = match &data {
                Data::Nvme(h) => nvme_sensors(h),
                Data::Ata(a) => ata_sensors(a),
            };
            if list.is_empty() {
                self.notes.push(format!("{}: SMART verisinde tanınan öznitelik yok", dev.name));
                continue;
            }
            let mut disk = Disk { index, proto, sensors: Vec::new() };
            for (src, kind, unit, key, label) in list {
                let d = descriptor(&dev.id, kind, unit, &key, &label);
                disk.sensors.push((d.id.clone(), src));
                out.push(d);
            }
            self.disks.push(disk);
        }
        self.status = if out.is_empty() {
            ProviderStatus::Unavailable(if self.notes.is_empty() { "disk algılanmadı".into() } else { "hiçbir diskte SMART okunamadı".into() })
        } else {
            ProviderStatus::Active
        };
        out
    }

    fn activate(&mut self, owned: &HashSet<SensorId>) {
        for d in &mut self.disks {
            d.sensors.retain(|(id, _)| owned.contains(id));
        }
        self.disks.retain(|d| !d.sensors.is_empty());
    }

    fn poll(&mut self, out: &mut Vec<(SensorId, Reading)>) {
        for d in &self.disks {
            let data = read(d.index, d.proto);
            for (id, src) in &d.sensors {
                let r = match &data {
                    Ok(data) => value(*src, data).map_or_else(|| Reading::Failed("öznitelik bu okumada yok".into()), Reading::Value),
                    Err(e) => Reading::Failed(e.clone()),
                };
                out.push((id.clone(), r));
            }
        }
    }

    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }

    fn notes(&self) -> Vec<String> {
        self.notes.clone()
    }

    /// Sağlık logu ve SMART öznitelikleri yavaş değişir; 5 tikte bir okunur.
    fn poll_every(&self) -> u32 {
        5
    }
}

fn descriptor(device: &DeviceId, kind: SensorKind, unit: Unit, key: &str, label: &str) -> SensorDescriptor {
    SensorDescriptor {
        id: SensorId::new(device, kind, key),
        device: device.clone(),
        kind,
        unit,
        label: label.into(),
        group: (key == "health-status").then(|| "Counters".to_owned()),
        priority: PRIORITY,
    }
}

#[cfg(windows)]
pub(crate) mod sys {
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{IOCTL_STORAGE_QUERY_PROPERTY, SMART_RCV_DRIVE_DATA};
    use windows::core::HSTRING;

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: CreateFileW'den gelen geçerli tanıtıcı, bir kez kapatılır.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    fn open(index: u32, access: u32) -> windows::core::Result<Handle> {
        let path = HSTRING::from(format!(r"\\.\PhysicalDrive{index}"));
        // SAFETY: yol HSTRING olarak çağrı boyunca yaşar.
        unsafe { CreateFileW(&path, access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).map(Handle) }
    }

    fn ioctl(h: &Handle, code: u32, input: &[u8], output: &mut [u8]) -> windows::core::Result<u32> {
        let mut ret = 0u32;
        // SAFETY: tamponlar çağrı boyunca yaşar, uzunluklar tampon boyutlarıdır.
        unsafe {
            DeviceIoControl(
                h.0,
                code,
                Some(input.as_ptr().cast()),
                input.len() as u32,
                Some(output.as_mut_ptr().cast()),
                output.len() as u32,
                Some(&mut ret),
                None,
            )?;
        }
        Ok(ret)
    }

    /// NVMe log sayfası 02h (512 bayt).
    ///
    /// Giriş: STORAGE_PROPERTY_QUERY{PropertyId, QueryType} + STORAGE_PROTOCOL_SPECIFIC_DATA(40 bayt) + veri.
    /// Çıkış: STORAGE_PROTOCOL_DATA_DESCRIPTOR{Version, Size} + aynı 40 baytlık yapı + veri.
    pub fn nvme_health_log(index: u32) -> Result<Vec<u8>, String> {
        const SPEC: usize = 40;
        let h = open(index, 0).map_err(|e| format!("disk açılamadı: {e}"))?;
        let mut last_err = String::new();
        // 50 = StorageDeviceProtocolSpecificProperty, 49 = StorageAdapterProtocolSpecificProperty
        for property_id in [50u32, 49] {
            let mut buf = vec![0u8; 8 + SPEC + super::NVME_HEALTH_LOG_LEN];
            let put = |b: &mut [u8], o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
            put(&mut buf, 0, property_id);
            put(&mut buf, 4, 0); // PropertyStandardQuery
            put(&mut buf, 8, 3); // ProtocolTypeNvme
            put(&mut buf, 12, 2); // NVMeDataTypeLogPage
            put(&mut buf, 16, 2); // NVME_LOG_PAGE_HEALTH_INFO
            put(&mut buf, 24, SPEC as u32); // ProtocolDataOffset (yapının başından)
            put(&mut buf, 28, super::NVME_HEALTH_LOG_LEN as u32);
            let input = buf.clone();
            match ioctl(&h, IOCTL_STORAGE_QUERY_PROPERTY, &input, &mut buf) {
                Ok(_) => {
                    let get = |o: usize| u32::from_le_bytes(buf[o..o + 4].try_into().unwrap()) as usize;
                    let (off, len) = (8 + get(8 + 16), get(8 + 20));
                    if len < super::NVME_HEALTH_LOG_LEN || off + super::NVME_HEALTH_LOG_LEN > buf.len() {
                        return Err(format!("NVMe yanıtı beklenmeyen boyutta (ofset {off}, uzunluk {len})"));
                    }
                    return Ok(buf[off..off + super::NVME_HEALTH_LOG_LEN].to_vec());
                }
                Err(e) => last_err = e.to_string(),
            }
        }
        Err(format!("NVMe sağlık logu okunamadı: {last_err}"))
    }

    /// ATA SMART READ DATA. SENDCMDINPARAMS (paketli, 32 bayt) → SENDCMDOUTPARAMS (16 + 512).
    pub fn ata_smart_data(index: u32) -> Result<Vec<u8>, String> {
        let h = open(index, GENERIC_READ.0 | GENERIC_WRITE.0).map_err(|e| {
            if e.code() == windows::Win32::Foundation::E_ACCESSDENIED {
                "SMART için yönetici yetkisi gerekli".to_owned()
            } else {
                format!("disk açılamadı: {e}")
            }
        })?;
        let mut input = [0u8; 32];
        input[0..4].copy_from_slice(&512u32.to_le_bytes()); // cBufferSize
        input[4..11].copy_from_slice(&[0xD0, 1, 1, 0x4F, 0xC2, 0xA0, 0xB0]); // IDEREGS: READ ATTRIBUTES
        let mut output = vec![0u8; 16 + 512];
        let ret = ioctl(&h, SMART_RCV_DRIVE_DATA, &input, &mut output).map_err(|e| format!("SMART okunamadı: {e}"))?;
        if (ret as usize) < output.len() || output[4] != 0 {
            return Err(format!("SMART okunamadı (sürücü hatası {}, {ret} bayt)", output[4]));
        }
        Ok(output[16..].to_vec())
    }
}

#[cfg(not(windows))]
pub(crate) mod sys {
    pub fn nvme_health_log(_: u32) -> Result<Vec<u8>, String> {
        Err("yalnızca Windows".into())
    }
    pub fn ata_smart_data(_: u32) -> Result<Vec<u8>, String> {
        Err("yalnızca Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nvme_health() {
        let mut b = vec![0u8; 512];
        b[1..3].copy_from_slice(&313u16.to_le_bytes()); // 39.85 °C
        b[3] = 100;
        b[5] = 3;
        b[48..64].copy_from_slice(&2_097_152u128.to_le_bytes()); // 2_097_152 × 512 000 B
        b[128..144].copy_from_slice(&1234u128.to_le_bytes());
        b[202..204].copy_from_slice(&320u16.to_le_bytes()); // sensör 2
        let h = parse_nvme_health(&b).unwrap();
        assert!((h.composite_temp.unwrap() - 39.85).abs() < 1e-9);
        assert_eq!(h.temp_sensors[0], None, "0 K = uygulanmamış");
        assert!(h.temp_sensors[1].is_some());
        assert_eq!(h.power_on_hours, 1234);
        assert!((nvme_value(Src::NvmeWritten, &h).unwrap() - 1000.0).abs() < 1e-9);
        let keys: Vec<String> = nvme_sensors(&h).into_iter().map(|s| s.3).collect();
        assert!(keys.contains(&"sensor-2".to_owned()) && !keys.contains(&"sensor-1".to_owned()));
        assert!(parse_nvme_health(&b[..100]).is_none());
    }

    #[test]
    fn parses_ata_attributes() {
        let mut b = vec![0u8; 512];
        let mut put = |slot: usize, id: u8, raw: u64| {
            let o = 2 + slot * 12;
            b[o] = id;
            b[o + 3] = 100;
            b[o + 4] = 100;
            b[o + 5..o + 11].copy_from_slice(&raw.to_le_bytes()[..6]);
        };
        put(0, 9, 0x0000_0002_0000_1F40); // üst baytlarda üreticiye özgü bilgi
        put(1, 194, 0x0028_0012_0024); // 36 °C, min/maks paketli
        let a = parse_ata_attributes(&b);
        assert_eq!(a.len(), 2);
        assert_eq!(ata_value(Src::AtaCount(9), &a), Some(8000.0));
        assert_eq!(ata_value(Src::AtaTemp(194), &a), Some(36.0));
        let s = ata_sensors(&a);
        assert_eq!(s.iter().map(|x| x.3.as_str()).collect::<Vec<_>>(), ["drive", "power-on-hours"]);
    }
}
