//! SMBIOS (DMI) tablo ayrıştırıcı.
//!
//! Kaynak: DMTF DSP0134 SMBIOS Reference Specification. Windows'ta ham tablo
//! `GetSystemFirmwareTable('RSMB')` ile yönetici yetkisi olmadan okunur.
//! Ayrıştırıcı saf Rust'tır; platform çağrısı `read_raw_table` içindedir.

/// Tek bir SMBIOS yapısı: biçimlendirilmiş alan + dize tablosu.
#[derive(Debug, Clone)]
pub struct Structure<'a> {
    pub kind: u8,
    pub handle: u16,
    formatted: &'a [u8],
    strings: Vec<&'a [u8]>,
}

impl<'a> Structure<'a> {
    pub fn byte(&self, off: usize) -> Option<u8> {
        self.formatted.get(off).copied()
    }

    pub fn word(&self, off: usize) -> Option<u16> {
        let b = self.formatted.get(off..off + 2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn dword(&self, off: usize) -> Option<u32> {
        let b = self.formatted.get(off..off + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn qword(&self, off: usize) -> Option<u64> {
        let b = self.formatted.get(off..off + 8)?;
        Some(u64::from_le_bytes(b.try_into().ok()?))
    }

    /// Belirtilen ofsetteki dize indeksini çözer. 0 = dize yok.
    pub fn string(&self, off: usize) -> Option<String> {
        let idx = self.byte(off)? as usize;
        if idx == 0 {
            return None;
        }
        let raw = self.strings.get(idx - 1)?;
        let s: String = raw.iter().map(|&c| if c.is_ascii() { c as char } else { '?' }).collect();
        let s = s.trim().to_owned();
        if s.is_empty() || is_placeholder(&s) { None } else { Some(s) }
    }
}

/// Üreticilerin doldurmadığı yer tutucu değerler: gerçek bilgi değil, gösterilmez.
fn is_placeholder(s: &str) -> bool {
    const P: &[&str] = &[
        "To Be Filled By O.E.M.",
        "To be filled by O.E.M.",
        "Default string",
        "System Product Name",
        "System manufacturer",
        "System Version",
        "Not Specified",
        "None",
        "N/A",
        "0x00000000",
        "Unknown",
    ];
    P.iter().any(|p| s.eq_ignore_ascii_case(p))
}

/// Ham SMBIOS tablosu (RawSMBIOSData başlığı çıkarılmış hali).
pub struct Table {
    pub major: u8,
    pub minor: u8,
    data: Vec<u8>,
}

impl Table {
    /// `GetSystemFirmwareTable('RSMB')` çıktısını ayrıştırır.
    /// Başlık: Used20CallingMethod(1) Major(1) Minor(1) DmiRevision(1) Length(4) + veri.
    pub fn from_rsmb(buf: &[u8]) -> Option<Self> {
        if buf.len() < 8 {
            return None;
        }
        let len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
        let data = buf.get(8..8usize.checked_add(len)?)?.to_vec();
        Some(Self { major: buf[1], minor: buf[2], data })
    }

    pub fn structures(&self) -> Vec<Structure<'_>> {
        let mut out = Vec::new();
        let d = &self.data;
        let mut i = 0usize;
        while i + 4 <= d.len() {
            let kind = d[i];
            let len = d[i + 1] as usize;
            if len < 4 || i + len > d.len() {
                break; // bozuk tablo: kalanını okumayı bırak
            }
            let handle = u16::from_le_bytes([d[i + 2], d[i + 3]]);
            let formatted = &d[i..i + len];
            // Dize tablosu çift NUL ile biter.
            let mut j = i + len;
            let mut strings = Vec::new();
            let mut start = j;
            loop {
                if j >= d.len() {
                    return out;
                }
                if d[j] == 0 {
                    if j == start {
                        // boş dize = tablo sonu (ilk dize boşsa iki NUL art arda)
                        if j + 1 < d.len() && d[j + 1] == 0 && strings.is_empty() {
                            j += 2;
                        } else {
                            j += 1;
                        }
                        break;
                    }
                    strings.push(&d[start..j]);
                    j += 1;
                    start = j;
                } else {
                    j += 1;
                }
            }
            out.push(Structure { kind, handle, formatted, strings });
            if kind == 127 {
                break; // End-of-Table
            }
            i = j;
        }
        out
    }

    pub fn version_at_least(&self, major: u8, minor: u8) -> bool {
        (self.major, self.minor) >= (major, minor)
    }
}

/// Bellek modülü boyutu (MB). Tip 17, ofset 0x0C ve 0x1C (uzatılmış boyut).
pub fn memory_size_mb(s: &Structure) -> Option<u64> {
    let size = s.word(0x0C)?;
    match size {
        0 | 0xFFFF => None, // takılı değil / bilinmiyor
        0x7FFF => s.dword(0x1C).map(|e| (e & 0x7FFF_FFFF) as u64),
        v if v & 0x8000 != 0 => Some(((v & 0x7FFF) as u64) / 1024), // KB birimi
        v => Some(v as u64),
    }
}

/// Tip 17 Memory Type (ofset 0x12) adı.
pub fn memory_type_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0x12 => "DDR",
        0x13 => "DDR2",
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        _ => return None,
    })
}

#[cfg(windows)]
pub fn read_raw_table() -> Result<Vec<u8>, String> {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};
    // SAFETY: önce boyut sorulur, sonra o boyutta tampon verilir.
    unsafe {
        let need = GetSystemFirmwareTable(RSMB, 0, None);
        if need == 0 {
            return Err(format!("GetSystemFirmwareTable boyut sorgusu başarısız: {}", windows::core::Error::from_thread()));
        }
        let mut buf = vec![0u8; need as usize];
        let got = GetSystemFirmwareTable(RSMB, 0, Some(&mut buf));
        if got == 0 || got > need {
            return Err("GetSystemFirmwareTable okuma başarısız".into());
        }
        buf.truncate(got as usize);
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tip 0 (BIOS) + tip 17 (bellek) + tip 127 içeren yapay tablo.
    fn sample() -> Vec<u8> {
        let mut t = Vec::new();
        // Tip 0, uzunluk 0x18: vendor=1, version=2, date=3
        let mut bios = vec![0u8; 0x18];
        bios[0] = 0;
        bios[1] = 0x18;
        bios[4] = 1;
        bios[5] = 2;
        bios[8] = 3;
        t.extend(&bios);
        t.extend(b"American Megatrends\0" as &[u8]);
        t.extend(b"3201\0" as &[u8]);
        t.extend(b"01/02/2026\0\0" as &[u8]);
        // Tip 17, uzunluk 0x28: size=16384 MB, locator=1, type=DDR5, speed=6000, part=2
        let mut mem = vec![0u8; 0x28];
        mem[0] = 17;
        mem[1] = 0x28;
        mem[0x0C..0x0E].copy_from_slice(&16384u16.to_le_bytes());
        mem[0x10] = 1;
        mem[0x12] = 0x22;
        mem[0x15..0x17].copy_from_slice(&6000u16.to_le_bytes());
        mem[0x1A] = 2;
        t.extend(&mem);
        t.extend(b"DIMM_A1\0Default string\0\0" as &[u8]);
        // Tip 17, dize tablosu boş, takılı değil
        let mut empty = vec![0u8; 0x28];
        empty[0] = 17;
        empty[1] = 0x28;
        t.extend(&empty);
        t.extend(b"\0\0" as &[u8]);
        // Tip 127
        t.extend([127u8, 4, 0, 0, 0, 0]);

        let mut rsmb = vec![0u8, 3, 6, 0];
        rsmb.extend((t.len() as u32).to_le_bytes());
        rsmb.extend(t);
        rsmb
    }

    #[test]
    fn parses_structures_and_strings() {
        let table = Table::from_rsmb(&sample()).unwrap();
        assert!(table.version_at_least(3, 0));
        let s = table.structures();
        assert_eq!(s.iter().map(|x| x.kind).collect::<Vec<_>>(), [0, 17, 17, 127]);
        assert_eq!(s[0].string(4).as_deref(), Some("American Megatrends"));
        assert_eq!(s[0].string(5).as_deref(), Some("3201"));
        assert_eq!(s[0].string(8).as_deref(), Some("01/02/2026"));
        assert_eq!(s[1].string(0x10).as_deref(), Some("DIMM_A1"));
        assert_eq!(s[1].string(0x1A), None, "yer tutucu dize gösterilmemeli");
        assert_eq!(memory_size_mb(&s[1]), Some(16384));
        assert_eq!(memory_type_name(s[1].byte(0x12).unwrap()), Some("DDR5"));
        assert_eq!(memory_size_mb(&s[2]), None, "boş yuva boyut vermemeli");
    }

    #[test]
    fn rejects_truncated_buffer() {
        let mut b = sample();
        b.truncate(20);
        assert!(Table::from_rsmb(&b).is_none());
    }

    #[test]
    fn extended_and_kb_sizes() {
        let mut f = vec![0u8; 0x22];
        f[0] = 17;
        f[1] = 0x22;
        f[0x0C..0x0E].copy_from_slice(&0x7FFFu16.to_le_bytes());
        f[0x1C..0x20].copy_from_slice(&65536u32.to_le_bytes());
        let s = Structure { kind: 17, handle: 0, formatted: &f, strings: vec![] };
        assert_eq!(memory_size_mb(&s), Some(65536));
        f[0x0C..0x0E].copy_from_slice(&(0x8000u16 | 2048).to_le_bytes());
        let s = Structure { kind: 17, handle: 0, formatted: &f, strings: vec![] };
        assert_eq!(memory_size_mb(&s), Some(2));
    }
}
