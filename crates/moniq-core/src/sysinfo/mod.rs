//! systemInfo: donanım bilgi ağacı (Computer → kategori → cihaz → bölüm → Özellik/Açıklama).
//!
//! Kaynaklar: CPUID, Windows işlemci topolojisi, SMBIOS, Configuration Manager cihaz ağacı
//! (PCI, görüntü, monitör EDID, ses, ağ, USB), DXGI, disk sorguları, kayıt defteri.
//! İstek üzerine bir kez toplanır; okunamayan bilgi uydurulmaz, kaynağın hatası `issues` içine yazılır.

mod adl;
pub mod edid;
pub mod spd;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
use moniq_model::InfoNode;
use moniq_model::{DetectionIssue, SystemInfo};

/// FILETIME (1601'den beri 100 ns) → `YYYY-MM-DD`.
pub fn filetime_date(ft: u64) -> String {
    let days = (ft / 10_000_000 / 86_400) as i64 - 134_774; // 1601-01-01 → 1970-01-01
    // Howard Hinnant, civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// pciprop.h bağlantı hızı kodu.
pub fn pcie_speed(code: u32) -> Option<&'static str> {
    Some(match code {
        1 => "2.5 GT/s",
        2 => "5.0 GT/s",
        3 => "8.0 GT/s",
        4 => "16.0 GT/s",
        5 => "32.0 GT/s",
        6 => "64.0 GT/s",
        _ => return None,
    })
}

/// SMBIOS tip 3 kasa türü (DSP0134 7.4.1).
pub fn chassis_name(code: u8) -> String {
    match code & 0x7F {
        3 => "Desktop".into(),
        4 => "Low Profile Desktop".into(),
        5 => "Pizza Box".into(),
        6 => "Mini Tower".into(),
        7 => "Tower".into(),
        8 => "Portable".into(),
        9 => "Laptop".into(),
        10 => "Notebook".into(),
        11 => "Hand Held".into(),
        13 => "All in One".into(),
        14 => "Sub Notebook".into(),
        17 => "Main Server Chassis".into(),
        23 => "Rack Mount Chassis".into(),
        30 => "Tablet".into(),
        31 => "Convertible".into(),
        32 => "Detachable".into(),
        35 => "Mini PC".into(),
        36 => "Stick PC".into(),
        c => format!("Type {c}"),
    }
}

/// SMBIOS tip 16 hata düzeltme türü.
pub fn ecc_name(code: u8) -> Option<&'static str> {
    Some(match code {
        3 => "None",
        4 => "Parity",
        5 => "Single-bit ECC",
        6 => "Multi-bit ECC",
        7 => "CRC",
        _ => return None,
    })
}

/// SMBIOS tip 17 form faktörü.
pub fn form_factor_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0x08 => "DIP",
        0x09 => "DIMM",
        0x0C => "RIMM",
        0x0D => "SODIMM",
        0x0F => "FB-DIMM",
        0x10 => "Die",
        0x11 => "CAMM",
        _ => return None,
    })
}

/// SMBIOS tip 9 veri yolu genişliği (PCIe şerit sayısı).
pub fn slot_width(code: u8) -> Option<&'static str> {
    Some(match code {
        0x08 => "x1",
        0x09 => "x2",
        0x0A => "x4",
        0x0B => "x8",
        0x0C => "x12",
        0x0D => "x16",
        0x0E => "x32",
        _ => return None,
    })
}

/// Kayıt defterindeki "Update Revision" (8 bayt). Intel üst 4 baytta, AMD alt 4 baytta tutar.
pub fn microcode_revision(b: &[u8]) -> Option<u32> {
    let lo = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
    let hi = b.get(4..8).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()));
    [lo, hi].into_iter().find(|&v| v != 0)
}

/// `PCI\VEN_10DE&DEV_2206&...` → (vendor, device).
pub fn pci_ids(hw: &str) -> Option<(u32, u32)> {
    let up = hw.to_ascii_uppercase();
    let hex = |tag: &str| -> Option<u32> {
        let i = up.find(tag)? + tag.len();
        u32::from_str_radix(up.get(i..i + 4)?, 16).ok()
    };
    Some((hex("VEN_")?, hex("DEV_")?))
}

/// Gömülü pci.ids alt kümesi (`tools/gen-pci-gpu.py`).
const GPU_IDS: &str = include_str!("../../data/pci-gpu.ids");

/// Servisin indirdiği daha yeni alt küme; yoksa gömülü kopya kullanılır.
static GPU_IDS_OVERRIDE: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// İndirilmiş alt kümeyi etkinleştirir (`None`: gömülü kopyaya dön).
pub fn set_gpu_ids(text: Option<String>) {
    *GPU_IDS_OVERRIDE.write().unwrap_or_else(|e| e.into_inner()) = text;
}

/// İzlenen GPU satıcıları: NVIDIA, AMD, Intel.
const GPU_VENDORS: [&str; 3] = ["10de", "1002", "8086"];

/// Tam pci.ids dosyasından "satıcı aygıt kod-adı [model]" alt kümesini üretir (tools/gen-pci-gpu.py ile aynı kural).
/// Dosya beklenen biçimde değilse (çok az girdi) `None`: bozuk ya da yarım indirme kullanılmaz.
pub fn pci_gpu_subset(full: &str) -> Option<String> {
    let mut out = String::from("# The PCI ID Repository (https://pci-ids.ucw.cz/) alt kümesi; GPL-2.0-or-later veya BSD-3-Clause.\n");
    let mut vendor: Option<&str> = None;
    let mut count = 0;
    for line in full.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            if line.starts_with("C ") {
                break; // aygıt sınıfları bölümü
            }
            vendor = line.get(..4);
            continue;
        }
        let Some(v) = vendor.filter(|v| GPU_VENDORS.contains(v)) else { continue };
        if line.starts_with("\t\t") {
            continue;
        }
        let (Some(dev), Some(name)) = (line.get(1..5), line.get(7..)) else { continue };
        let valid = dev.chars().all(|c| c.is_ascii_hexdigit()) && name.len() < 200 && !name.chars().any(char::is_control);
        if valid && name.contains(" [") && name.ends_with(']') {
            out.push_str(&format!("{v} {} {name}\n", dev.to_ascii_lowercase()));
            count += 1;
        }
    }
    (count >= 1000).then_some(out)
}

/// pci.ids alt kümesinden GPU kod adı ve model: ("GA102", "GeForce RTX 3080").
pub fn gpu_codename(vendor: u32, device: u32) -> Option<(String, String)> {
    let key = format!("{vendor:04x} {device:04x} ");
    let find = |data: &str| {
        let rest = data.lines().find_map(|l| l.strip_prefix(key.as_str()))?;
        let (code, model) = rest.split_once(" [")?;
        Some((code.trim().to_owned(), model.strip_suffix(']')?.to_owned()))
    };
    let over = GPU_IDS_OVERRIDE.read().unwrap_or_else(|e| e.into_inner());
    over.as_deref().and_then(find).or_else(|| find(GPU_IDS))
}

pub fn yes_no(b: bool) -> &'static str {
    if b { "Yes" } else { "No" }
}

pub(crate) fn issue(issues: &mut Vec<DetectionIssue>, source: &str, message: impl Into<String>) {
    issues.push(DetectionIssue { source: source.into(), message: message.into() });
}

#[cfg(windows)]
mod collect;

/// Bu makinenin donanım bilgi ağacını toplar.
pub fn collect() -> SystemInfo {
    let start = std::time::Instant::now();
    #[cfg(windows)]
    let (mut root, issues) = collect::run();
    #[cfg(not(windows))]
    let (mut root, issues) = {
        let mut issues = Vec::new();
        issue(&mut issues, "platform", "MONIQ yalnızca Windows'u destekler");
        (InfoNode::new("computer", "Computer", "computer"), issues)
    };
    root.prune();
    SystemInfo { root, issues, elapsed_ms: start.elapsed().as_millis().min(u128::from(u32::MAX)) as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_kod_adi() {
        let s = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(gpu_codename(0x10DE, 0x2206), s("GA102", "GeForce RTX 3080"));
        assert_eq!(gpu_codename(0x1002, 0x164E), s("Raphael", "Radeon 610M"));
        assert_eq!(gpu_codename(0x10DE, 0xFFFF), None);
    }

    #[test]
    fn pci_ids_alt_kumesi() {
        let mut full = String::from("# yorum\n10de  NVIDIA Corporation\n\t2206  GA102 [GeForce RTX 3080]\n\t\t1458 4037  alt sistem\n\t0001  köşeli parantezsiz\n");
        full.push_str("1234  Başka satıcı\n\t0001  X [Y]\n1002  AMD\n");
        for i in 0..1000 {
            full.push_str(&format!("\t{i:04x}  Chip{i} [Model {i}]\n"));
        }
        full.push_str("C 00  Unclassified device\n\t00  Non-VGA [X]\n");
        let s = pci_gpu_subset(&full).unwrap();
        assert!(s.contains("10de 2206 GA102 [GeForce RTX 3080]\n") && s.contains("1002 03e7 Chip999 [Model 999]\n"));
        assert!(!s.contains("1234") && !s.contains("alt sistem") && !s.contains("Non-VGA"));
        assert!(pci_gpu_subset("10de  NVIDIA\n\t2206  GA102 [GeForce RTX 3080]\n").is_none(), "çok az girdi reddedilir");
    }

    #[test]
    fn filetime_to_date() {
        // 2023-03-15 00:00:00 UTC = 1678838400 s Unix.
        let ft = (1_678_838_400u64 + 11_644_473_600) * 10_000_000;
        assert_eq!(filetime_date(ft), "2023-03-15");
        assert_eq!(filetime_date(116_444_736_000_000_000), "1970-01-01");
    }

    #[test]
    fn decoders() {
        assert_eq!(pcie_speed(4), Some("16.0 GT/s"));
        assert_eq!(pcie_speed(9), None);
        assert_eq!(chassis_name(0x83), "Desktop");
        assert_eq!(chassis_name(99), "Type 99");
        assert_eq!(microcode_revision(&[12, 18, 96, 10, 0, 0, 0, 0]), Some(0x0A60_120C));
        assert_eq!(microcode_revision(&[0, 0, 0, 0, 0x29, 0x01, 0, 0]), Some(0x129));
        assert_eq!(pci_ids(r"PCI\VEN_10DE&DEV_2206&SUBSYS_38971462&REV_A1"), Some((0x10DE, 0x2206)));
        assert_eq!(pci_ids("USB\\VID_046D"), None);
    }
}
