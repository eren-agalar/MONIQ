//! Ağ bağdaştırıcıları (GetAdaptersAddresses): yalnızca bağlı (Up) ve geri döngü olmayanlar.
//! Filtre/WFP ara katmanları bu API'de listelenmez.

#[derive(Debug, Clone)]
pub struct NetAdapter {
    /// `{GUID}`; cihaz kimliği için kalıcı.
    pub guid: String,
    pub luid: u64,
    /// Sürücünün bildirdiği ad (ör. "Realtek PCIe GbE Family Controller").
    pub description: String,
    pub friendly: String,
    pub mac: String,
    pub speed_bps: Option<u64>,
}

pub fn enumerate() -> Result<Vec<NetAdapter>, String> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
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
            p = a.Next;
            if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
                continue;
            }
            let mac_len = (a.PhysicalAddressLength as usize).min(8);
            out.push(NetAdapter {
                // SAFETY: işaretçiler API tarafından NUL ile biten dizgelere ayarlanır.
                guid: unsafe { a.AdapterName.to_string().unwrap_or_default() },
                // SAFETY: Luid birliğinin Value alanı her zaman geçerlidir.
                luid: unsafe { a.Luid.Value },
                description: unsafe { a.Description.to_string().unwrap_or_default() },
                friendly: unsafe { a.FriendlyName.to_string().unwrap_or_default() },
                mac: a.PhysicalAddress[..mac_len].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("-"),
                speed_bps: Some(a.TransmitLinkSpeed).filter(|&s| s != 0 && s != u64::MAX),
            });
        }
        return Ok(out);
    }
    Err("GetAdaptersAddresses: tampon yetersiz".into())
}
