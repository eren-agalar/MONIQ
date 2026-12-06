//! GPU algılama: DXGI adaptör listesi (yönetici yetkisi gerekmez).

#[derive(Debug, Clone, Default)]
pub struct GpuInfo {
    pub name: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub subsys_id: u32,
    pub revision: u32,
    pub dedicated_vram: u64,
    pub shared_memory: u64,
    /// Kullanıcı modu sürücü sürümü (ör. 32.0.15.6094).
    pub driver_version: Option<String>,
    /// Oturuma özgü adaptör kimliği (yeniden başlatmada değişir; yalnızca çalışma anında eşleme için).
    pub luid: (u32, i32),
}

/// GPU'lara kararlı cihaz kimliği verir. Algılama ve sağlayıcılar aynı fonksiyonu kullanır,
/// böylece aynı GPU her yerde aynı kimliği alır.
pub fn assign_ids(gpus: &[GpuInfo]) -> Vec<moniq_model::DeviceId> {
    let mut a = crate::identity::IdAllocator::default();
    gpus.iter().map(|g| a.alloc(crate::identity::gpu_id(g.vendor_id, g.device_id, g.subsys_id))).collect()
}

pub fn vendor_name(id: u32) -> Option<&'static str> {
    Some(match id {
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x5143 => "Qualcomm",
        _ => return None,
    })
}

/// UMD sürüm sayısını "a.b.c.d" biçimine çevirir.
pub fn format_driver_version(v: i64) -> String {
    let v = v as u64;
    format!("{}.{}.{}.{}", v >> 48, (v >> 32) & 0xFFFF, (v >> 16) & 0xFFFF, v & 0xFFFF)
}

#[cfg(windows)]
pub fn enumerate() -> Result<Vec<GpuInfo>, String> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND, IDXGIDevice, IDXGIFactory1};
    use windows::core::Interface;

    // SAFETY: COM nesneleri windows crate tarafından sayılır; açıkça serbest bırakma gerekmez.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(|e| format!("CreateDXGIFactory1: {e}"))?;
        let mut out = Vec::new();
        for i in 0.. {
            let adapter = match factory.EnumAdapters1(i) {
                Ok(a) => a,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(format!("EnumAdapters1({i}): {e}")),
            };
            let desc = adapter.GetDesc1().map_err(|e| format!("GetDesc1: {e}"))?;
            if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue; // Microsoft Basic Render Driver vb.: donanım değil
            }
            let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_owned();
            let driver_version = adapter.CheckInterfaceSupport(&IDXGIDevice::IID).ok().map(format_driver_version);
            out.push(GpuInfo {
                name,
                vendor_id: desc.VendorId,
                device_id: desc.DeviceId,
                subsys_id: desc.SubSysId,
                revision: desc.Revision,
                dedicated_vram: desc.DedicatedVideoMemory as u64,
                shared_memory: desc.SharedSystemMemory as u64,
                driver_version,
                luid: (desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart),
            });
        }
        Ok(drop_virtual_twins(out, |g| adapter_address(g.luid)))
    }
}

fn valid_pci(a: Option<(u32, u32, u32)>) -> bool {
    a.is_some_and(|(_, d, f)| d < 32 && f < 8)
}

/// Uzak masaüstü oturumunda DXGI, fiziksel GPU'yu ikinci bir LUID ile (geçersiz PCI konumlu dolaylı
/// ekran bağdaştırıcısı) yeniden listeler. Aynı PCI kimlikli ve geçerli konumlu bir eşi olan böyle
/// kayıtlar atılır; eşi olmayan kayıt (ör. konumu sorgulanamayan tek GPU) korunur.
fn drop_virtual_twins(list: Vec<GpuInfo>, addr: impl Fn(&GpuInfo) -> Option<(u32, u32, u32)>) -> Vec<GpuInfo> {
    let valid: Vec<bool> = list.iter().map(|g| valid_pci(addr(g))).collect();
    let same = |a: &GpuInfo, b: &GpuInfo| (a.vendor_id, a.device_id, a.subsys_id) == (b.vendor_id, b.device_id, b.subsys_id);
    list.iter()
        .enumerate()
        .filter(|&(i, g)| valid[i] || !list.iter().enumerate().any(|(j, h)| j != i && valid[j] && same(g, h)))
        .map(|(_, g)| g.clone())
        .collect()
}

/// Adaptörün PCI konumu (bus, device, function). Uzak masaüstü / dolaylı ekran bağdaştırıcıları
/// gibi fiziksel olmayan kayıtlarda sorgu başarısız olabilir.
pub fn adapter_address(luid: (u32, i32)) -> Option<(u32, u32, u32)> {
    use windows::Wdk::Graphics::Direct3D::{
        D3DKMT_ADAPTERADDRESS, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID, D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid,
        D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERADDRESS,
    };
    use windows::Win32::Foundation::LUID;
    let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: LUID { LowPart: luid.0, HighPart: luid.1 }, hAdapter: 0 };
    // SAFETY: yerel yapılar verilir; açılan tanıtıcı kapatılır.
    unsafe {
        D3DKMTOpenAdapterFromLuid(&mut open).ok().ok()?;
        let mut a = D3DKMT_ADAPTERADDRESS::default();
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: open.hAdapter,
            Type: KMTQAITYPE_ADAPTERADDRESS,
            pPrivateDriverData: (&mut a as *mut D3DKMT_ADAPTERADDRESS).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTERADDRESS>() as u32,
        };
        let ok = D3DKMTQueryAdapterInfo(&mut q).is_ok();
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter });
        ok.then_some((a.BusNumber, a.DeviceNumber, a.FunctionNumber))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uzak_masaustu_ikizi_atilir() {
        let g = |name: &str, dev: u32, luid: u32| GpuInfo { name: name.into(), vendor_id: 0x10DE, device_id: dev, luid: (luid, 0), ..Default::default() };
        let list = vec![g("A", 0x2206, 1), g("B", 0x164E, 2), g("A", 0x2206, 3), g("C", 0x1111, 4)];
        let addr = |x: &GpuInfo| match x.luid.0 {
            1 => Some((1, 0, 0)),
            2 => Some((17, 0, 0)),
            3 => Some((0, 0xFFFF, 0xFFFF)),
            _ => None,
        };
        let kept: Vec<u32> = drop_virtual_twins(list, addr).iter().map(|x| x.luid.0).collect();
        assert_eq!(kept, [1, 2, 4], "eşi olmayan, konumu bilinmeyen GPU korunur");
    }

    #[test]
    fn driver_version_format() {
        let v: i64 = (32i64 << 48) | (15 << 16) | 6094;
        assert_eq!(format_driver_version(v), "32.0.15.6094");
    }
}
