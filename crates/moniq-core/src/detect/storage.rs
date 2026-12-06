//! Disk algılama: `\\.\PhysicalDriveN` üzerinde yalnızca FILE_ANY_ACCESS IOCTL'leri.
//! Erişim hakkı 0 ile açıldığı için yönetici yetkisi gerekmez. SMART ve NVMe sağlık logu
//! `providers::storage_smart` sağlayıcısında okunur.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiskInfo {
    pub index: u32,
    pub vendor: Option<String>,
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub serial: Option<String>,
    pub bus: Option<&'static str>,
    pub removable: bool,
    pub size_bytes: Option<u64>,
    /// `Some(false)` = arama gecikmesi yok (SSD), `Some(true)` = döner disk (HDD).
    pub seek_penalty: Option<bool>,
}

impl DiskInfo {
    pub fn media(&self) -> Option<&'static str> {
        match (self.bus, self.seek_penalty) {
            (Some("NVMe"), _) => Some("SSD (NVMe)"),
            (_, Some(false)) => Some("SSD"),
            (_, Some(true)) => Some("HDD"),
            _ => None,
        }
    }

    pub fn display_name(&self) -> String {
        match (&self.vendor, &self.model) {
            (Some(v), Some(m)) if !m.to_ascii_lowercase().starts_with(&v.to_ascii_lowercase()) => {
                format!("{v} {m}")
            }
            (_, Some(m)) => m.clone(),
            (Some(v), None) => v.clone(),
            _ => format!("Disk {}", self.index),
        }
    }
}

pub fn bus_name(code: u32) -> Option<&'static str> {
    Some(match code {
        1 => "SCSI",
        2 => "ATAPI",
        3 => "ATA",
        4 => "IEEE 1394",
        6 => "Fibre Channel",
        7 => "USB",
        8 => "RAID",
        9 => "iSCSI",
        10 => "SAS",
        11 => "SATA",
        12 => "SD",
        13 => "MMC",
        14 => "Virtual",
        15 => "File Backed Virtual",
        16 => "Storage Spaces",
        17 => "NVMe",
        18 => "SCM",
        19 => "UFS",
        _ => return None,
    })
}

/// STORAGE_DEVICE_DESCRIPTOR ayrıştırır.
/// Ofsetler: RemovableMedia(+10) VendorIdOffset(+12) ProductIdOffset(+16)
/// ProductRevisionOffset(+20) SerialNumberOffset(+24) BusType(+28).
pub fn parse_device_descriptor(buf: &[u8], into: &mut DiskInfo) {
    let u32_at = |o: usize| buf.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let str_at = |o: usize| -> Option<String> {
        let off = u32_at(o)? as usize;
        if off == 0 || off >= buf.len() {
            return None;
        }
        let end = buf[off..].iter().position(|&c| c == 0).map_or(buf.len(), |p| off + p);
        let s: String = buf[off..end].iter().map(|&c| if c.is_ascii_graphic() || c == b' ' { c as char } else { ' ' }).collect();
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        (!s.is_empty()).then_some(s)
    };
    into.removable = buf.get(10).is_some_and(|&b| b != 0);
    into.vendor = str_at(12);
    into.model = str_at(16);
    into.firmware = str_at(20);
    into.serial = str_at(24).map(|s| s.trim_end_matches('.').to_owned());
    into.bus = u32_at(28).and_then(bus_name);
}

#[cfg(windows)]
pub fn enumerate() -> (Vec<DiskInfo>, Vec<String>) {
    use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_STORAGE_QUERY_PROPERTY};
    use windows::core::HSTRING;

    const MAX_DRIVES: u32 = 32;
    let mut disks = Vec::new();
    let mut issues = Vec::new();

    for index in 0..MAX_DRIVES {
        let path = HSTRING::from(format!(r"\\.\PhysicalDrive{index}"));
        // SAFETY: tanıtıcı her yolda kapatılır; tamponlar çağrı boyunca yaşar.
        unsafe {
            let h = match CreateFileW(&path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) {
                Ok(h) => h,
                Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() || e.code() == ERROR_PATH_NOT_FOUND.to_hresult() => {
                    continue;
                }
                Err(e) => {
                    issues.push(format!("PhysicalDrive{index} açılamadı: {e}"));
                    continue;
                }
            };

            let mut info = DiskInfo { index, ..Default::default() };
            let query = |property_id: u32, out: &mut [u8]| -> bool {
                // STORAGE_PROPERTY_QUERY: PropertyId(u32) QueryType(u32 = PropertyStandardQuery) AdditionalParameters[1]
                let mut q = [0u8; 12];
                q[0..4].copy_from_slice(&property_id.to_le_bytes());
                let mut ret = 0u32;
                DeviceIoControl(
                    h,
                    IOCTL_STORAGE_QUERY_PROPERTY,
                    Some(q.as_ptr().cast()),
                    q.len() as u32,
                    Some(out.as_mut_ptr().cast()),
                    out.len() as u32,
                    Some(&mut ret),
                    None,
                )
                .is_ok()
            };

            let mut desc = [0u8; 1024];
            if query(0 /* StorageDeviceProperty */, &mut desc) {
                parse_device_descriptor(&desc, &mut info);
            } else {
                issues.push(format!("PhysicalDrive{index}: aygıt tanımlayıcısı okunamadı"));
            }

            let mut seek = [0u8; 12];
            if query(7 /* StorageDeviceSeekPenaltyProperty */, &mut seek) {
                info.seek_penalty = Some(seek[8] != 0);
            }

            // DISK_GEOMETRY_EX: Geometry(24 bayt) + DiskSize(i64)
            let mut geo = [0u8; 256];
            let mut ret = 0u32;
            if DeviceIoControl(h, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, None, 0, Some(geo.as_mut_ptr().cast()), geo.len() as u32, Some(&mut ret), None).is_ok()
                && ret >= 32
            {
                let size = i64::from_le_bytes(geo[24..32].try_into().unwrap());
                if size > 0 {
                    info.size_bytes = Some(size as u64);
                }
            }

            let _ = CloseHandle(h);
            disks.push(info);
        }
    }
    (disks, issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_descriptor() {
        let mut b = vec![0u8; 128];
        b[10] = 0;
        b[12..16].copy_from_slice(&0u32.to_le_bytes()); // vendor yok
        b[16..20].copy_from_slice(&64u32.to_le_bytes());
        b[20..24].copy_from_slice(&96u32.to_le_bytes());
        b[24..28].copy_from_slice(&104u32.to_le_bytes());
        b[28..32].copy_from_slice(&17u32.to_le_bytes());
        b[64..64 + 24].copy_from_slice(b"Samsung SSD 990 PRO 2TB\0");
        b[96..96 + 8].copy_from_slice(b"4B2QJXD\0");
        b[104..104 + 16].copy_from_slice(b"S7HENU0X123456.\0");
        let mut d = DiskInfo::default();
        parse_device_descriptor(&b, &mut d);
        assert_eq!(d.vendor, None);
        assert_eq!(d.model.as_deref(), Some("Samsung SSD 990 PRO 2TB"));
        assert_eq!(d.serial.as_deref(), Some("S7HENU0X123456"));
        assert_eq!(d.bus, Some("NVMe"));
        assert_eq!(d.media(), Some("SSD (NVMe)"));
        assert_eq!(d.display_name(), "Samsung SSD 990 PRO 2TB");
    }
}
