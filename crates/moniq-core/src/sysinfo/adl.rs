//! AMD Display Library (atiadlxx.dll, AMD sürücüsüyle gelir): bellek türü ve video BIOS bilgisi.
//!
//! Yapı tanımları AMD'nin açık ADL SDK başlıklarından (GPUOpen display-library, MIT lisansı):
//! `AdapterInfo` (Windows alanlarıyla), `ADLMemoryInfo3`, `ADLBiosInfo`, `ADL_MAX_PATH` = 256, `ADL_OK` = 0.

use crate::providers::dynlib::Library;
use std::ffi::{c_char, c_int, c_void};

const ADL_MAX_PATH: usize = 256;
const ADL_OK: c_int = 0;

#[repr(C)]
struct AdapterInfo {
    size: c_int,
    adapter_index: c_int,
    udid: [c_char; ADL_MAX_PATH],
    bus_number: c_int,
    device_number: c_int,
    function_number: c_int,
    vendor_id: c_int,
    adapter_name: [c_char; ADL_MAX_PATH],
    display_name: [c_char; ADL_MAX_PATH],
    present: c_int,
    exist: c_int,
    driver_path: [c_char; ADL_MAX_PATH],
    driver_path_ext: [c_char; ADL_MAX_PATH],
    pnp_string: [c_char; ADL_MAX_PATH],
    os_display_index: c_int,
}

#[repr(C)]
struct MemoryInfo3 {
    memory_size: i64,
    memory_type: [c_char; ADL_MAX_PATH],
    memory_bandwidth: i64,
    hyper_memory_size: i64,
    invisible_memory_size: i64,
    visible_memory_size: i64,
    vram_vendor_rev_id: i64,
}

#[repr(C)]
struct BiosInfo {
    part_number: [c_char; ADL_MAX_PATH],
    version: [c_char; ADL_MAX_PATH],
    date: [c_char; ADL_MAX_PATH],
}

type Ctx = *mut c_void;

/// ADL, bazı çağrılarda bu geri çağırmayla bellek ister; burada kullanılan çağrılar arayanın tamponunu kullanır.
/// Ayrılan bellek ADL'ye devredilir (serbest bırakılmaz); bu modüldeki çağrılar onu kullanmadığı için sızıntı olmaz.
extern "system" fn adl_malloc(size: c_int) -> *mut c_void {
    let Ok(layout) = std::alloc::Layout::from_size_align(size.max(1) as usize, 16) else {
        return std::ptr::null_mut();
    };
    // SAFETY: sıfırdan büyük boyutlu geçerli düzen.
    unsafe { std::alloc::alloc_zeroed(layout).cast() }
}

fn text(s: &[c_char]) -> String {
    let b: Vec<u8> = s.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&b).trim().to_owned()
}

/// ADL SDK `enum ADLvRamVendors`.
fn vram_vendor(v: i64) -> Option<&'static str> {
    Some(match v {
        1 => "Samsung",
        2 => "Infineon",
        3 => "Elpida",
        4 => "Etron",
        5 => "Nanya",
        6 => "SK Hynix",
        7 => "Mosel",
        8 => "Winbond",
        9 => "ESMT",
        0xF => "Micron",
        _ => return None,
    })
}

/// Bir AMD GPU'nun ADL bilgileri; PCI veri yolu numarasıyla cihaz ağacına eşlenir.
#[derive(Debug, Clone, Default)]
pub struct AdlInfo {
    pub bus: u32,
    pub rows: Vec<(&'static str, String)>,
}

pub fn read() -> Result<Vec<AdlInfo>, String> {
    type Create = unsafe extern "C" fn(extern "system" fn(c_int) -> *mut c_void, c_int, *mut Ctx) -> c_int;
    type Destroy = unsafe extern "C" fn(Ctx) -> c_int;
    type Count = unsafe extern "C" fn(Ctx, *mut c_int) -> c_int;
    type Infos = unsafe extern "C" fn(Ctx, *mut AdapterInfo, c_int) -> c_int;
    type Mem = unsafe extern "C" fn(Ctx, c_int, *mut MemoryInfo3) -> c_int;
    type Bios = unsafe extern "C" fn(Ctx, c_int, *mut BiosInfo) -> c_int;
    let lib = Library::open_system32("atiadlxx.dll")?;
    let mut out: Vec<AdlInfo> = Vec::new();
    // SAFETY: imzalar ADL SDK prototipleriyle aynı; tamponlar SDK'daki yapı boyutlarında ve sıfırla başlatılır.
    unsafe {
        let create: Create = lib.sym("ADL2_Main_Control_Create").ok_or("ADL2_Main_Control_Create yok")?;
        let destroy: Destroy = lib.sym("ADL2_Main_Control_Destroy").ok_or("ADL2_Main_Control_Destroy yok")?;
        let count: Count = lib.sym("ADL2_Adapter_NumberOfAdapters_Get").ok_or("ADL2_Adapter_NumberOfAdapters_Get yok")?;
        let infos: Infos = lib.sym("ADL2_Adapter_AdapterInfo_Get").ok_or("ADL2_Adapter_AdapterInfo_Get yok")?;
        let mem: Option<Mem> = lib.sym("ADL2_Adapter_MemoryInfo3_Get");
        let bios: Option<Bios> = lib.sym("ADL2_Adapter_VideoBiosInfo_Get");
        let mut ctx: Ctx = std::ptr::null_mut();
        let r = create(adl_malloc, 0, &mut ctx);
        if r != ADL_OK {
            return Err(format!("ADL2_Main_Control_Create hata kodu {r}"));
        }
        let mut n: c_int = 0;
        if count(ctx, &mut n) == ADL_OK && n > 0 {
            let mut list: Vec<AdapterInfo> = (0..n).map(|_| std::mem::zeroed()).collect();
            let size = (size_of::<AdapterInfo>() * list.len()) as c_int;
            if infos(ctx, list.as_mut_ptr(), size) == ADL_OK {
                for a in &list {
                    // Bir GPU birden çok ADL dizini taşıyabilir; veri yolu başına ilk dizin yeterli.
                    // ADL satıcı kimliğini onaltılık kodun ondalık rakamlarıyla verir (AMD için 1002, 0x3EA).
                    if a.vendor_id != 1002 || out.iter().any(|o| o.bus == a.bus_number as u32) {
                        continue;
                    }
                    let mut rows = Vec::new();
                    let mut m: MemoryInfo3 = std::mem::zeroed();
                    if let Some(f) = mem
                        && f(ctx, a.adapter_index, &mut m) == ADL_OK
                    {
                        let ty = text(&m.memory_type);
                        if !ty.is_empty() {
                            rows.push(("Memory Type", ty));
                        }
                        if m.memory_size > 0 {
                            rows.push(("Memory Size (ADL)", format!("{} MBytes", m.memory_size >> 20)));
                        }
                        if m.memory_bandwidth > 0 {
                            rows.push(("Memory Bandwidth", format!("{:.1} GB/s", m.memory_bandwidth as f64 / 1000.0)));
                        }
                        if let Some(v) = vram_vendor(m.vram_vendor_rev_id) {
                            rows.push(("Memory Vendor", v.to_owned()));
                        }
                    }
                    let mut b: BiosInfo = std::mem::zeroed();
                    if let Some(f) = bios
                        && f(ctx, a.adapter_index, &mut b) == ADL_OK
                    {
                        for (key, v) in [
                            ("Video BIOS Part Number", text(&b.part_number)),
                            ("Video BIOS Version (ADL)", text(&b.version)),
                            ("Video BIOS Date", text(&b.date)),
                        ] {
                            if !v.is_empty() {
                                rows.push((key, v));
                            }
                        }
                    }
                    out.push(AdlInfo { bus: a.bus_number as u32, rows });
                }
            }
        }
        destroy(ctx);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sdk_yapi_boyutlari() {
        // ADL SDK yapılarının Windows x64 boyutları (int 4, long long 8, char[256]).
        assert_eq!(size_of::<AdapterInfo>(), 4 * 2 + 256 + 4 * 4 + 256 * 2 + 4 * 2 + 256 * 3 + 4);
        assert_eq!(size_of::<MemoryInfo3>(), 8 + 256 + 8 * 5);
        assert_eq!(size_of::<BiosInfo>(), 256 * 3);
        assert_eq!(vram_vendor(0xF), Some("Micron"));
        assert_eq!(vram_vendor(0), None);
    }
}
