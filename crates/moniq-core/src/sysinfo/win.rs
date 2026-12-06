//! Windows kaynakları: Configuration Manager (cfgmgr32) cihaz ağacı, kayıt defteri,
//! ağ bağdaştırıcıları ve güç durumu. Hepsi yönetici yetkisi olmadan okunabilir.

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
    CM_Open_DevNode_Key, CM_REGISTRY_HARDWARE, CM_REGISTRY_SOFTWARE, CR_BUFFER_SMALL, CR_SUCCESS, RegDisposition_OpenExisting,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_Class, DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_DriverDate, DEVPKEY_Device_DriverInfPath,
    DEVPKEY_Device_DriverProvider, DEVPKEY_Device_DriverVersion, DEVPKEY_Device_FriendlyName, DEVPKEY_Device_HardwareIds, DEVPKEY_Device_LocationPaths,
    DEVPKEY_Device_Manufacturer, DEVPKEY_Device_Parent, DEVPKEY_Device_Service, DEVPROPTYPE,
};
use windows::Win32::Foundation::{DEVPROPKEY, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegQueryValueExW,
};
use windows::core::{GUID, HSTRING, PCWSTR};

const DEVPROP_TYPE_UINT32: u32 = 0x07;
const DEVPROP_TYPE_FILETIME: u32 = 0x10;
const DEVPROP_TYPE_STRING: u32 = 0x12;
const DEVPROP_TYPE_STRING_LIST: u32 = 0x2012;

/// devpkey.h: DEVPKEY_Device_BusNumber / DEVPKEY_Device_Address.
const BUS_NUMBER: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 23 };
const ADDRESS: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 30 };
/// pciprop.h: DEVPKEY_PciDevice_* (BaseClass 3, SubClass 4, ProgIf 5, CurrentLinkSpeed 9, CurrentLinkWidth 10,
/// MaxLinkSpeed 11, MaxLinkWidth 12).
const PCI_FMTID: GUID = GUID::from_u128(0x3ab22e31_8264_4b4e_9af5_a8d2d8e33e62);
const fn pci(pid: u32) -> DEVPROPKEY {
    DEVPROPKEY { fmtid: PCI_FMTID, pid }
}

/// PCI Express bağlantısı (pciprop.h değerleri: hız 1 = 2.5 GT/s … 5 = 32 GT/s).
#[derive(Debug, Clone, Default)]
pub struct PciLink {
    pub class: Option<(u32, u32, u32)>,
    pub max_speed: Option<u32>,
    pub max_width: Option<u32>,
    pub cur_speed: Option<u32>,
    pub cur_width: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct DevNode {
    pub inst: u32,
    pub id: String,
    pub parent: Option<String>,
    pub class: Option<String>,
    pub name: String,
    pub bus_name: Option<String>,
    pub manufacturer: Option<String>,
    pub hardware_id: Option<String>,
    pub bus: Option<u32>,
    pub address: Option<u32>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub driver_provider: Option<String>,
    pub driver_inf: Option<String>,
    pub service: Option<String>,
    pub pci: PciLink,
}

impl DevNode {
    pub fn is(&self, class: &str) -> bool {
        self.class.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(class))
    }
    pub fn enumerator(&self) -> &str {
        self.id.split('\\').next().unwrap_or("")
    }
}

fn wide_to_string(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

fn prop_raw(inst: u32, key: &DEVPROPKEY) -> Option<(u32, Vec<u8>)> {
    let mut ty = DEVPROPTYPE(0);
    let mut len = 0u32;
    // SAFETY: önce boyut sorgulanır (tampon yok), sonra o boyutta tampon verilir.
    unsafe {
        let r = CM_Get_DevNode_PropertyW(inst, key, &mut ty, None, &mut len, 0);
        if r != CR_BUFFER_SMALL || len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        (CM_Get_DevNode_PropertyW(inst, key, &mut ty, Some(buf.as_mut_ptr()), &mut len, 0) == CR_SUCCESS).then_some((ty.0, buf))
    }
}

fn prop_string(inst: u32, key: &DEVPROPKEY) -> Option<String> {
    let (ty, b) = prop_raw(inst, key)?;
    if ty != DEVPROP_TYPE_STRING && ty != DEVPROP_TYPE_STRING_LIST {
        return None;
    }
    let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    // Dize listesinde ilk öğe alınır.
    let s = wide_to_string(&w).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

fn prop_u32(inst: u32, key: &DEVPROPKEY) -> Option<u32> {
    let (ty, b) = prop_raw(inst, key)?;
    (ty == DEVPROP_TYPE_UINT32 && b.len() >= 4).then(|| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn prop_date(inst: u32, key: &DEVPROPKEY) -> Option<String> {
    let (ty, b) = prop_raw(inst, key)?;
    if ty != DEVPROP_TYPE_FILETIME || b.len() < 8 {
        return None;
    }
    let ft = u64::from_le_bytes(b[..8].try_into().ok()?);
    Some(super::filetime_date(ft))
}

/// Bu anda bağlı (present) tüm cihazlar.
pub fn devnodes() -> Result<Vec<DevNode>, String> {
    let mut buf: Vec<u16>;
    // SAFETY: liste boyutu alınır, o boyutta tampon verilir; arada cihaz eklenirse yeniden denenir.
    unsafe {
        let mut tries = 0;
        loop {
            let mut len = 0u32;
            let r = CM_Get_Device_ID_List_SizeW(&mut len, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT);
            if r != CR_SUCCESS {
                return Err(format!("CM_Get_Device_ID_List_Size: {}", r.0));
            }
            buf = vec![0u16; len as usize];
            let r = CM_Get_Device_ID_ListW(PCWSTR::null(), &mut buf, CM_GETIDLIST_FILTER_PRESENT);
            if r == CR_SUCCESS {
                break;
            }
            tries += 1;
            if r != CR_BUFFER_SMALL || tries > 3 {
                return Err(format!("CM_Get_Device_ID_List: {}", r.0));
            }
        }
    }
    let ids: Vec<String> = buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let mut inst = 0u32;
        // SAFETY: NUL ile biten örnek kimliği verilir.
        if unsafe { CM_Locate_DevNodeW(&mut inst, &HSTRING::from(id.as_str()), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
            continue;
        }
        let name = prop_string(inst, &DEVPKEY_Device_FriendlyName).or_else(|| prop_string(inst, &DEVPKEY_Device_DeviceDesc)).unwrap_or_else(|| id.clone());
        let is_pci = id.starts_with("PCI\\");
        out.push(DevNode {
            inst,
            parent: prop_string(inst, &DEVPKEY_Device_Parent),
            class: prop_string(inst, &DEVPKEY_Device_Class),
            name,
            bus_name: prop_string(inst, &DEVPKEY_Device_BusReportedDeviceDesc),
            manufacturer: prop_string(inst, &DEVPKEY_Device_Manufacturer),
            hardware_id: prop_string(inst, &DEVPKEY_Device_HardwareIds),
            bus: is_pci.then(|| prop_u32(inst, &BUS_NUMBER)).flatten(),
            address: is_pci.then(|| prop_u32(inst, &ADDRESS)).flatten(),
            driver_version: prop_string(inst, &DEVPKEY_Device_DriverVersion),
            driver_date: prop_date(inst, &DEVPKEY_Device_DriverDate),
            driver_provider: prop_string(inst, &DEVPKEY_Device_DriverProvider),
            driver_inf: prop_string(inst, &DEVPKEY_Device_DriverInfPath),
            service: prop_string(inst, &DEVPKEY_Device_Service),
            pci: if is_pci {
                PciLink {
                    class: match (prop_u32(inst, &pci(3)), prop_u32(inst, &pci(4)), prop_u32(inst, &pci(5))) {
                        (Some(a), Some(b), Some(c)) => Some((a, b, c)),
                        _ => None,
                    },
                    cur_speed: prop_u32(inst, &pci(9)),
                    cur_width: prop_u32(inst, &pci(10)),
                    max_speed: prop_u32(inst, &pci(11)),
                    max_width: prop_u32(inst, &pci(12)),
                }
            } else {
                PciLink::default()
            },
            id,
        });
    }
    Ok(out)
}

fn query_value(key: HKEY, name: &str) -> Option<Vec<u8>> {
    let n = HSTRING::from(name);
    let mut len = 0u32;
    // SAFETY: boyut sorgusu, ardından o boyutta tampon.
    unsafe {
        if RegQueryValueExW(key, &n, None, None, None, Some(&mut len)) != ERROR_SUCCESS || len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        (RegQueryValueExW(key, &n, None, None, Some(buf.as_mut_ptr()), Some(&mut len)) == ERROR_SUCCESS).then(|| {
            buf.truncate(len as usize);
            buf
        })
    }
}

/// Cihazın donanım (`Device Parameters`) ya da sürücü anahtarından bir değer.
fn devnode_value(inst: u32, software: bool, name: &str) -> Option<Vec<u8>> {
    let mut key = HKEY::default();
    let which = if software { CM_REGISTRY_SOFTWARE } else { CM_REGISTRY_HARDWARE };
    // SAFETY: anahtar yalnızca okuma için açılır ve kapatılır.
    unsafe {
        if CM_Open_DevNode_Key(inst, KEY_READ.0, 0, RegDisposition_OpenExisting, &mut key, which) != CR_SUCCESS {
            return None;
        }
        let v = query_value(key, name);
        let _ = RegCloseKey(key);
        v
    }
}

pub fn monitor_edid(inst: u32) -> Option<Vec<u8>> {
    devnode_value(inst, false, "EDID")
}

/// Görüntü sürücüsünün kendi sürücü anahtarına yazdığı video BIOS dizgesi
/// (`HardwareInformation.BiosString`; NVIDIA ve AMD sürücüleri yazar, biçim üreticiye özgüdür).
pub fn video_bios(inst: u32) -> Option<String> {
    driver_text(inst, "HardwareInformation.BiosString")
}

/// Sürücü anahtarındaki bir dizge (REG_SZ ya da UTF-16 REG_BINARY); denetim karakterleri atılır.
pub fn driver_text(inst: u32, name: &str) -> Option<String> {
    let b = devnode_value(inst, true, name)?;
    let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let s: String = wide_to_string(&w).chars().filter(|c| !c.is_control() && *c != '\u{FFFD}').collect();
    let s = s.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Sürücü anahtarındaki bir QWORD / DWORD değeri.
pub fn driver_number(inst: u32, name: &str) -> Option<u64> {
    let b = devnode_value(inst, true, name)?;
    match b.len() {
        8 => Some(u64::from_le_bytes(b[..8].try_into().ok()?)),
        4 => Some(u64::from(u32::from_le_bytes(b[..4].try_into().ok()?))),
        _ => None,
    }
}

/// DEVPKEY_Device_LocationPaths: ilk konum yolu (ör. "PCIROOT(0)#PCI(0101)#PCI(0000)").
pub fn location_path(inst: u32) -> Option<String> {
    prop_string(inst, &DEVPKEY_Device_LocationPaths)
}

/// TPM bilgisi: TBS (tbs.dll). Sürüm ve arayüz `Tbsi_GetDeviceInfo`'dan; üretici ve ürün yazılımı
/// TPM 2.0'da TPM2_GetCapability(TPM_PROPERTIES) ile TPM'in kendisinden okunur.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tpm {
    pub version: u32,
    pub interface: u32,
    pub revision: u32,
    pub props: Option<TpmProps>,
    /// Özellikler okunamadıysa nedeni.
    pub props_error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TpmProps {
    pub manufacturer: String,
    pub vendor: String,
    pub firmware: String,
}

/// TCG TPM 2.0 Part 2: TPM_PT_MANUFACTURER (0x105) … TPM_PT_FIRMWARE_VERSION_2 (0x10C).
const TPM_PT_MANUFACTURER: u32 = 0x105;

fn tpm_get_capability_command() -> Vec<u8> {
    let mut c = Vec::with_capacity(22);
    c.extend_from_slice(&0x8001u16.to_be_bytes()); // TPM_ST_NO_SESSIONS
    c.extend_from_slice(&22u32.to_be_bytes());
    c.extend_from_slice(&0x0000_017Au32.to_be_bytes()); // TPM_CC_GetCapability
    c.extend_from_slice(&6u32.to_be_bytes()); // TPM_CAP_TPM_PROPERTIES
    c.extend_from_slice(&TPM_PT_MANUFACTURER.to_be_bytes());
    c.extend_from_slice(&8u32.to_be_bytes());
    c
}

/// GetCapability yanıtını çözer. Yanıt kodu sıfır değilse ya da yapı eksikse hata döner.
pub(crate) fn parse_tpm_properties(r: &[u8]) -> Result<TpmProps, String> {
    let be = |o: usize| r.get(o..o + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]));
    let rc = be(6).ok_or("yanıt çok kısa")?;
    if rc != 0 {
        return Err(format!("TPM yanıt kodu 0x{rc:X}"));
    }
    if be(11) != Some(6) {
        return Err("beklenmeyen yetenek türü".into());
    }
    let count = be(15).ok_or("yanıt çok kısa")? as usize;
    let mut v = std::collections::HashMap::new();
    for i in 0..count {
        let (Some(k), Some(x)) = (be(19 + i * 8), be(23 + i * 8)) else { return Err("yanıt çok kısa".into()) };
        v.insert(k, x);
    }
    let ascii = |x: u32| x.to_be_bytes().iter().filter(|c| c.is_ascii_graphic() || **c == b' ').map(|&c| c as char).collect::<String>();
    let manufacturer = v.get(&TPM_PT_MANUFACTURER).map(|&x| ascii(x).trim().to_owned()).ok_or("üretici özelliği yok")?;
    let vendor = (0x106..=0x109).filter_map(|k| v.get(&k)).map(|&x| ascii(x)).collect::<String>().trim().to_owned();
    let firmware = match (v.get(&0x10B), v.get(&0x10C)) {
        (Some(a), Some(b)) => format!("{}.{}.{}.{}", a >> 16, a & 0xFFFF, b >> 16, b & 0xFFFF),
        (Some(a), None) => format!("{}.{}", a >> 16, a & 0xFFFF),
        _ => String::new(),
    };
    Ok(TpmProps { manufacturer, vendor, firmware })
}

pub fn tpm() -> Result<Tpm, String> {
    use windows::Win32::System::TpmBaseServices::{
        TBS_COMMAND_LOCALITY_ZERO, TBS_COMMAND_PRIORITY_NORMAL, TBS_CONTEXT_PARAMS, TBS_CONTEXT_PARAMS2, TBS_CONTEXT_VERSION_TWO, TPM_DEVICE_INFO,
        Tbsi_Context_Create, Tbsi_GetDeviceInfo, Tbsip_Context_Close, Tbsip_Submit_Command,
    };
    const TBS_E_TPM_NOT_FOUND: u32 = 0x8028_400F;
    let mut info = TPM_DEVICE_INFO::default();
    // SAFETY: yapı boyutu ve yerel yapı verilir.
    let r = unsafe { Tbsi_GetDeviceInfo(size_of::<TPM_DEVICE_INFO>() as u32, (&mut info as *mut TPM_DEVICE_INFO).cast()) };
    match r {
        0 => {}
        TBS_E_TPM_NOT_FOUND => return Err("TPM bulunamadı (yok ya da firmware'de kapalı)".into()),
        e => return Err(format!("Tbsi_GetDeviceInfo: 0x{e:08X}")),
    }
    let mut t = Tpm { version: info.tpmVersion, interface: info.tpmInterfaceType, revision: info.tpmImpRevision, ..Default::default() };
    if t.version != 2 {
        t.props_error = Some("üretici bilgisi yalnızca TPM 2.0 için okunuyor".into());
        return Ok(t);
    }
    let mut params = TBS_CONTEXT_PARAMS2 { version: TBS_CONTEXT_VERSION_TWO, ..Default::default() };
    params.Anonymous.asUINT32 = 1 << 2; // includeTpm20
    let mut ctx = std::ptr::null_mut();
    // SAFETY: TBS_CONTEXT_PARAMS2, sürüm alanıyla başlayan TBS_CONTEXT_PARAMS genişlemesidir; bağlam sonunda kapatılır.
    unsafe {
        let r = Tbsi_Context_Create((&params as *const TBS_CONTEXT_PARAMS2).cast::<TBS_CONTEXT_PARAMS>(), &mut ctx);
        if r != 0 {
            t.props_error = Some(format!("TBS bağlamı açılamadı: 0x{r:08X}"));
            return Ok(t);
        }
        let mut out = vec![0u8; 512];
        let mut len = out.len() as u32;
        let r = Tbsip_Submit_Command(ctx, TBS_COMMAND_LOCALITY_ZERO, TBS_COMMAND_PRIORITY_NORMAL, &tpm_get_capability_command(), out.as_mut_ptr(), &mut len);
        let _ = Tbsip_Context_Close(ctx);
        if r != 0 {
            t.props_error = Some(format!("TPM komutu gönderilemedi: 0x{r:08X}"));
            return Ok(t);
        }
        out.truncate(len as usize);
        match parse_tpm_properties(&out) {
            Ok(p) => t.props = Some(p),
            Err(e) => t.props_error = Some(e),
        }
    }
    Ok(t)
}

/// Ağ bağdaştırıcısının GetAdaptersAddresses'teki adı (`{GUID}`).
pub fn net_cfg_instance_id(inst: u32) -> Option<String> {
    let b = devnode_value(inst, true, "NetCfgInstanceId")?;
    let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    Some(wide_to_string(&w))
}

pub fn hklm_string(key: &str, name: &str) -> Option<String> {
    let (k, n) = (HSTRING::from(key), HSTRING::from(name));
    let mut len = 0u32;
    // SAFETY: boyut sorgusu, ardından o boyutta tampon.
    unsafe {
        if RegGetValueW(HKEY_LOCAL_MACHINE, &k, &n, RRF_RT_REG_SZ, None, None, Some(&mut len)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        if RegGetValueW(HKEY_LOCAL_MACHINE, &k, &n, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) != ERROR_SUCCESS {
            return None;
        }
        let s = wide_to_string(&buf).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }
}

pub fn hklm_dword(key: &str, name: &str) -> Option<u32> {
    let mut v = 0u32;
    let mut len = 4u32;
    // SAFETY: 4 baytlık hedef.
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some((&mut v as *mut u32).cast()), Some(&mut len))
    };
    (r == ERROR_SUCCESS).then_some(v)
}

pub fn hklm_binary(key: &str, name: &str) -> Option<Vec<u8>> {
    let (k, n) = (HSTRING::from(key), HSTRING::from(name));
    let mut len = 0u32;
    // SAFETY: boyut sorgusu, ardından o boyutta tampon.
    unsafe {
        if RegGetValueW(HKEY_LOCAL_MACHINE, &k, &n, RRF_RT_REG_BINARY, None, None, Some(&mut len)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        (RegGetValueW(HKEY_LOCAL_MACHINE, &k, &n, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) == ERROR_SUCCESS).then_some(buf)
    }
}

/// UEFI mi, eski BIOS mu (GetFirmwareType).
pub fn firmware_type() -> Option<&'static str> {
    use windows::Win32::System::SystemInformation::{FIRMWARE_TYPE, FirmwareTypeBios, FirmwareTypeUefi, GetFirmwareType};
    let mut t = FIRMWARE_TYPE(0);
    // SAFETY: çıktı yerel değişkene yazılır.
    unsafe { GetFirmwareType(&mut t).ok()? };
    if t == FirmwareTypeUefi {
        Some("UEFI")
    } else if t == FirmwareTypeBios {
        Some("Legacy BIOS")
    } else {
        None
    }
}

#[derive(Debug, Clone)]
pub struct Adapter {
    pub name: String,
    pub friendly: String,
    pub mac: String,
    pub speed_bps: Option<u64>,
    pub up: bool,
    pub mtu: u32,
}

pub fn adapters() -> Result<Vec<Adapter>, String> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    let flags = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut len = 16 * 1024u32;
    for _ in 0..3 {
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let head = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: hizalı tampon ve boyutu verilir; dönen bağlı liste tamponun içindedir.
        let r = unsafe { GetAdaptersAddresses(0, flags, None, Some(head), &mut len) };
        if r == 111 {
            continue; // ERROR_BUFFER_OVERFLOW: len güncellendi
        }
        if r != 0 {
            return Err(format!("GetAdaptersAddresses: {r}"));
        }
        let mut out = Vec::new();
        let mut p = head as *const IP_ADAPTER_ADDRESSES_LH;
        while !p.is_null() {
            // SAFETY: liste öğeleri tamponun içinde, `Next` ile bağlı.
            let a = unsafe { &*p };
            let mac_len = (a.PhysicalAddressLength as usize).min(8);
            out.push(Adapter {
                // SAFETY: işaretçiler API tarafından NUL ile biten dizgelere ayarlanır.
                name: unsafe { a.AdapterName.to_string().unwrap_or_default() },
                friendly: unsafe { a.FriendlyName.to_string().unwrap_or_default() },
                mac: a.PhysicalAddress[..mac_len].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("-"),
                speed_bps: Some(a.TransmitLinkSpeed).filter(|&s| s != 0 && s != u64::MAX),
                up: a.OperStatus == IfOperStatusUp,
                mtu: a.Mtu,
            });
            p = a.Next;
        }
        return Ok(out);
    }
    Err("GetAdaptersAddresses: tampon yetersiz".into())
}

pub struct Power {
    pub ac_online: Option<bool>,
    pub percent: Option<u8>,
    pub charging: bool,
    pub seconds_left: Option<u32>,
}

/// Pil yoksa `None`.
pub fn battery() -> Option<Power> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: çıktı yerel yapıya yazılır.
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    if s.BatteryFlag == 128 || s.BatteryFlag == 255 {
        return None;
    }
    Some(Power {
        ac_online: match s.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        percent: (s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent),
        charging: s.BatteryFlag & 8 != 0,
        seconds_left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TCG TPM 2.0 Part 2/3 düzenine göre kurulmuş GetCapability yanıtı (gerçek cihaz dökümü değildir).
    fn response(rc: u32, props: &[(u32, u32)]) -> Vec<u8> {
        let mut r = Vec::new();
        r.extend_from_slice(&0x8001u16.to_be_bytes());
        r.extend_from_slice(&0u32.to_be_bytes());
        r.extend_from_slice(&rc.to_be_bytes());
        r.push(0); // moreData
        r.extend_from_slice(&6u32.to_be_bytes());
        r.extend_from_slice(&(props.len() as u32).to_be_bytes());
        for (k, v) in props {
            r.extend_from_slice(&k.to_be_bytes());
            r.extend_from_slice(&v.to_be_bytes());
        }
        let len = r.len() as u32;
        r[2..6].copy_from_slice(&len.to_be_bytes());
        r
    }

    #[test]
    fn tpm_ozellikleri() {
        assert_eq!(tpm_get_capability_command().len(), 22);
        let r = response(
            0,
            &[(0x105, u32::from_be_bytes(*b"AMD\0")), (0x106, u32::from_be_bytes(*b"AMD ")), (0x107, 0), (0x10B, 0x0003_0055), (0x10C, 0x0000_0002)],
        );
        let p = parse_tpm_properties(&r).unwrap();
        assert_eq!(p, TpmProps { manufacturer: "AMD".into(), vendor: "AMD".into(), firmware: "3.85.0.2".into() });
        assert!(parse_tpm_properties(&response(0x101, &[])).unwrap_err().contains("0x101"));
        assert!(parse_tpm_properties(&r[..20]).is_err());
    }
}
