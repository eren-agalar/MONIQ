//! Kararlı cihaz kimlikleri.
//!
//! Kimlik, yeniden başlatmada değişmeyen bilgilerden üretilir (seri no, PCI kimliği,
//! SMBIOS yuva adı). LUID, disk sırası gibi oturuma bağlı değerler yalnızca son çare.

use moniq_model::DeviceId;
use std::collections::HashMap;

/// Kimlikte güvenli karakterlere indirger: küçük harf, rakam, `-`, `_`, `.`.
pub fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut dash = false;
    for c in s.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Aynı temel kimlik ikinci kez istenirse `-2`, `-3` ekler (ör. iki aynı model GPU).
#[derive(Default)]
pub struct IdAllocator {
    seen: HashMap<String, u32>,
}

impl IdAllocator {
    pub fn alloc(&mut self, base: String) -> DeviceId {
        let n = self.seen.entry(base.clone()).or_insert(0);
        *n += 1;
        if *n == 1 { DeviceId(base) } else { DeviceId(format!("{base}-{n}")) }
    }
}

pub fn gpu_id(vendor: u32, device: u32, subsys: u32) -> String {
    format!("gpu/pci-{vendor:04x}-{device:04x}-{subsys:08x}")
}

pub fn disk_id(serial: Option<&str>, model: Option<&str>, index: u32) -> String {
    match (serial.map(slug).filter(|s| !s.is_empty()), model.map(slug).filter(|s| !s.is_empty())) {
        (Some(s), Some(m)) => format!("disk/{m}/{s}"),
        (Some(s), None) => format!("disk/{s}"),
        // Seri yoksa sıra numarasına düşülür; bu kimlik disk sırası değişirse değişebilir.
        (None, _) => format!("disk/index-{index}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_normalizes() {
        assert_eq!(slug("  DIMM_A1 / Bank 0 "), "dimm_a1-bank-0");
        assert_eq!(slug("S7HENU0X123456"), "s7henu0x123456");
        assert_eq!(slug("--"), "");
    }

    #[test]
    fn allocator_disambiguates() {
        let mut a = IdAllocator::default();
        assert_eq!(a.alloc("gpu/x".into()).0, "gpu/x");
        assert_eq!(a.alloc("gpu/x".into()).0, "gpu/x-2");
    }

    #[test]
    fn disk_id_prefers_serial() {
        assert_eq!(disk_id(Some("ABC 1"), Some("Samsung 990"), 3), "disk/samsung-990/abc-1");
        assert_eq!(disk_id(None, Some("X"), 3), "disk/index-3");
        assert_eq!(gpu_id(0x10de, 0x2786, 0x51161462), "gpu/pci-10de-2786-51161462");
    }
}
