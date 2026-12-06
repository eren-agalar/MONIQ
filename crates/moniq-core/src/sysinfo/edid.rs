//! EDID 1.x temel blok ayrıştırıcı (VESA E-EDID). Monitörün kendisinin bildirdiği bilgi;
//! okunamayan ya da geçersiz alan gösterilmez.

/// (dikey en az/en çok Hz), (yatay en az/en çok kHz), en yüksek piksel saati (MHz).
pub type Range = ((u16, u16), (u16, u16), Option<u16>);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edid {
    pub manufacturer: String,
    pub product_code: u16,
    pub serial: Option<u32>,
    pub name: Option<String>,
    pub serial_text: Option<String>,
    /// (hafta, yıl); hafta 0 = belirtilmemiş, 0xFF = model yılı.
    pub week: u8,
    pub year: u16,
    pub version: (u8, u8),
    pub digital: bool,
    pub bit_depth: Option<u8>,
    pub interface: Option<&'static str>,
    /// Görünür alan (cm).
    pub size_cm: Option<(u8, u8)>,
    pub gamma: Option<f32>,
    /// Tercih edilen mod: genişlik, yükseklik, yenileme (Hz).
    pub preferred: Option<(u32, u32, f64)>,
    /// Dikey (Hz) ve yatay (kHz) aralık, en yüksek piksel saati (MHz).
    pub range: Option<Range>,
    pub extensions: u8,
    pub checksum_ok: bool,
    /// Temel blokta bildirilen modlar: "G x Y @ Hz" (VESA established, standard ve ek ayrıntılı zamanlamalar).
    /// Uzantı bloklarındaki (CEA-861 vb.) modlar burada yer almaz.
    pub modes: Vec<(String, &'static str)>,
    /// Bayt 24: özellik desteği (DPMS, renk türü, sRGB, tercih edilen zamanlama, sürekli frekans).
    pub features: u8,
    /// Bayt 20 bit 0 (EDID 1.3 dijital): VESA DFP 1.x uyumlu.
    pub dfp1x: bool,
    /// Bayt 25-34: kırmızı, yeşil, mavi, beyaz noktanın CIE 1931 (x, y) koordinatları (10 bit).
    pub chroma: Option<[(f64, f64); 4]>,
    /// Ayrıntılı zamanlamalar: genişlik, yükseklik, yenileme (Hz), piksel saati (MHz), görüntü boyutu (mm).
    pub detailed: Vec<Detailed>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Detailed {
    pub width: u32,
    pub height: u32,
    pub hz: f64,
    pub clock_mhz: f64,
    pub size_mm: Option<(u32, u32)>,
}

/// Standart renk uzaylarının ana renkleri (CIE 1931 xy): sRGB / Rec.709, Adobe RGB (1998), DCI-P3, NTSC (1953), Rec.2020.
pub const GAMUTS: [(&str, [(f64, f64); 3]); 5] = [
    ("sRGB", [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)]),
    ("Adobe RGB", [(0.64, 0.33), (0.21, 0.71), (0.15, 0.06)]),
    ("DCI-P3", [(0.68, 0.32), (0.265, 0.69), (0.15, 0.06)]),
    ("NTSC", [(0.67, 0.33), (0.21, 0.71), (0.14, 0.08)]),
    ("BT.2020", [(0.708, 0.292), (0.170, 0.797), (0.131, 0.046)]),
];

fn triangle_area(p: &[(f64, f64); 3]) -> f64 {
    let [(a, b), (c, d), (e, f)] = *p;
    (a * (d - f) + c * (f - b) + e * (b - d)).abs() / 2.0
}

impl Edid {
    pub fn diagonal_inches(&self) -> Option<f64> {
        let (h, v) = self.size_cm?;
        Some((f64::from(h).powi(2) + f64::from(v).powi(2)).sqrt() / 2.54)
    }

    /// Monitör RGB üçgeninin standart uzayın üçgenine CIE 1931 xy alan oranı (%); kapsama (kesişim) değildir,
    /// bu yüzden 100'ü aşabilir.
    pub fn gamut_ratio(&self, standard: &[(f64, f64); 3]) -> Option<f64> {
        let c = self.chroma?;
        let own = triangle_area(&[c[0], c[1], c[2]]);
        (own > 0.0).then(|| 100.0 * own / triangle_area(standard))
    }
}

/// VESA E-EDID 1.4, tablo 3.18: bayt 35–37'deki established timing bitleri (en yüksek bit önce).
const ESTABLISHED: [&str; 17] = [
    "720 x 400 @ 70 Hz",
    "720 x 400 @ 88 Hz",
    "640 x 480 @ 60 Hz",
    "640 x 480 @ 67 Hz",
    "640 x 480 @ 72 Hz",
    "640 x 480 @ 75 Hz",
    "800 x 600 @ 56 Hz",
    "800 x 600 @ 60 Hz",
    "800 x 600 @ 72 Hz",
    "800 x 600 @ 75 Hz",
    "832 x 624 @ 75 Hz",
    "1024 x 768 @ 87 Hz (interlaced)",
    "1024 x 768 @ 60 Hz",
    "1024 x 768 @ 70 Hz",
    "1024 x 768 @ 75 Hz",
    "1280 x 1024 @ 75 Hz",
    "1152 x 870 @ 75 Hz",
];

fn modes(b: &[u8], v13: bool) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    for (i, m) in ESTABLISHED.iter().enumerate() {
        if b[35 + i / 8] & (0x80 >> (i % 8)) != 0 {
            out.push(((*m).to_owned(), "Established"));
        }
    }
    // Standard timings: 8 × 2 bayt; 01 01 kullanılmıyor demektir.
    for s in b[38..54].chunks(2) {
        if s[0] <= 1 {
            continue;
        }
        let w = (u32::from(s[0]) + 31) * 8;
        let h = match s[1] >> 6 {
            0 if v13 => w * 10 / 16,
            0 => w,
            1 => w * 3 / 4,
            2 => w * 4 / 5,
            _ => w * 9 / 16,
        };
        out.push((format!("{w} x {h} @ {} Hz", u32::from(s[1] & 0x3F) + 60), "Standard"));
    }
    out
}

fn text(d: &[u8]) -> Option<String> {
    let s: String = d.iter().take_while(|&&c| c != 0x0A).map(|&c| if c.is_ascii_graphic() || c == b' ' { c as char } else { ' ' }).collect();
    let s = s.trim().to_owned();
    (!s.is_empty()).then_some(s)
}

pub fn parse(b: &[u8]) -> Option<Edid> {
    if b.len() < 128 || b[0..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return None;
    }
    let m = u16::from_be_bytes([b[8], b[9]]);
    let letter = |v: u16| char::from(b'@' + (v & 0x1F) as u8);
    let mut e = Edid {
        manufacturer: [letter(m >> 10), letter(m >> 5), letter(m)].iter().collect(),
        product_code: u16::from_le_bytes([b[10], b[11]]),
        serial: Some(u32::from_le_bytes([b[12], b[13], b[14], b[15]])).filter(|&s| s != 0),
        week: b[16],
        year: 1990 + u16::from(b[17]),
        version: (b[18], b[19]),
        digital: b[20] & 0x80 != 0,
        size_cm: (b[21] > 0 && b[22] > 0).then_some((b[21], b[22])),
        gamma: (b[23] != 0xFF).then(|| (f32::from(b[23]) + 100.0) / 100.0),
        extensions: b[126],
        checksum_ok: b[..128].iter().fold(0u8, |a, &x| a.wrapping_add(x)) == 0,
        modes: modes(b, (b[18], b[19]) >= (1, 3)),
        features: b[24],
        dfp1x: b[20] & 0x80 != 0 && (b[18], b[19]) < (1, 4) && b[20] & 0x01 != 0,
        ..Default::default()
    };
    // Kromatiklik: bayt 25 = R/G alt bitleri, 26 = B/W alt bitleri, 27-34 = üst 8 bitler.
    let c = |hi: u8, lo: u8| f64::from((u16::from(hi) << 2) | u16::from(lo & 3)) / 1024.0;
    let chroma = [
        (c(b[27], b[25] >> 6), c(b[28], b[25] >> 4)),
        (c(b[29], b[25] >> 2), c(b[30], b[25])),
        (c(b[31], b[26] >> 6), c(b[32], b[26] >> 4)),
        (c(b[33], b[26] >> 2), c(b[34], b[26])),
    ];
    e.chroma = chroma.iter().any(|&(x, y)| x > 0.0 || y > 0.0).then_some(chroma);
    if e.digital && (e.version.0, e.version.1) >= (1, 4) {
        e.bit_depth = match (b[20] >> 4) & 0x07 {
            1 => Some(6),
            2 => Some(8),
            3 => Some(10),
            4 => Some(12),
            5 => Some(14),
            6 => Some(16),
            _ => None,
        };
        e.interface = match b[20] & 0x0F {
            1 => Some("DVI"),
            2 => Some("HDMI-a"),
            3 => Some("HDMI-b"),
            4 => Some("MDDI"),
            5 => Some("DisplayPort"),
            _ => None,
        };
    }
    for i in 0..4 {
        let d = &b[54 + i * 18..72 + i * 18];
        let clock = u16::from_le_bytes([d[0], d[1]]);
        if clock != 0 {
            let ha = u32::from(d[2]) | (u32::from(d[4] & 0xF0) << 4);
            let hb = u32::from(d[3]) | (u32::from(d[4] & 0x0F) << 8);
            let va = u32::from(d[5]) | (u32::from(d[7] & 0xF0) << 4);
            let vb = u32::from(d[6]) | (u32::from(d[7] & 0x0F) << 8);
            let total = f64::from((ha + hb) * (va + vb));
            if total > 0.0 {
                let hz = f64::from(clock) * 10_000.0 / total;
                if e.preferred.is_none() {
                    e.preferred = Some((ha, va, hz));
                }
                e.modes.push((format!("{ha} x {va} @ {hz:.0} Hz"), "Detailed"));
                let mm = (u32::from(d[12]) | (u32::from(d[14] & 0xF0) << 4), u32::from(d[13]) | (u32::from(d[14] & 0x0F) << 8));
                e.detailed.push(Detailed { width: ha, height: va, hz, clock_mhz: f64::from(clock) / 100.0, size_mm: (mm.0 > 0 && mm.1 > 0).then_some(mm) });
            }
            continue;
        }
        match d[3] {
            0xFC => e.name = text(&d[5..18]),
            0xFF => e.serial_text = text(&d[5..18]),
            0xFD => {
                // EDID 1.4: d[4] bit 1/0 dikey en çok/en az +255, bit 3/2 yatay en çok/en az +255.
                let f = d[4];
                let add = |v: u8, on: bool| u16::from(v) + if on { 255 } else { 0 };
                e.range = Some((
                    (add(d[5], f & 0x03 == 0x03), add(d[6], f & 0x02 != 0)),
                    (add(d[7], f & 0x0C == 0x0C), add(d[8], f & 0x08 != 0)),
                    (d[9] > 0).then(|| u16::from(d[9]) * 10),
                ));
            }
            _ => {}
        }
    }
    Some(e)
}

#[cfg(test)]
pub(crate) fn sample() -> Vec<u8> {
    let mut b = vec![0u8; 128];
    b[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
    // "DEL" = 4,5,12 → 00100 00101 01100
    let m: u16 = (4 << 10) | (5 << 5) | 12;
    b[8..10].copy_from_slice(&m.to_be_bytes());
    b[10..12].copy_from_slice(&0xA0B1u16.to_le_bytes());
    b[12..16].copy_from_slice(&12345u32.to_le_bytes());
    b[16] = 20;
    b[17] = 32; // 2022
    b[18] = 1;
    b[19] = 4;
    b[20] = 0x80 | (3 << 4) | 5; // dijital, 10 bit, DisplayPort
    b[21] = 60;
    b[22] = 34;
    b[23] = 120; // 2.20
    // 2560x1440 @ ~144 Hz: clock 580.08 MHz, hblank 160, vblank 41
    let d = &mut b[54..72];
    d[0..2].copy_from_slice(&58_008u16.to_le_bytes());
    d[2] = (2560 & 0xFF) as u8;
    d[3] = 160;
    d[4] = ((2560 >> 8) as u8) << 4;
    d[5] = (1440 & 0xFF) as u8;
    d[6] = 41;
    d[7] = ((1440 >> 8) as u8) << 4;
    let n = &mut b[72..90];
    n[3] = 0xFC;
    n[5..18].copy_from_slice(b"TEST MON 27\n ");
    // Aralık: 48–280 Hz (en çok +255), 255–510 kHz (ikisi de +255).
    let r = &mut b[90..108];
    r[3] = 0xFD;
    r[4] = 0x02 | 0x0C;
    r[5] = 48;
    r[6] = 25;
    r[7] = 0;
    r[8] = 255;
    r[9] = 65;
    b[35] = 0x20; // 640x480@60
    b[36] = 0x08; // 1024x768@60
    // Gerçek bir monitörün (MSD GB-2728FF) kromatiklik baytları.
    b[24] = 0x3B;
    b[25..35].copy_from_slice(&[0x90, 0x55, 0xA7, 0x55, 0x53, 0xA0, 0x28, 0x13, 0x50, 0x54]);
    b[54 + 12] = (597 & 0xFF) as u8;
    b[54 + 13] = (336 & 0xFF) as u8;
    b[54 + 14] = (((597 >> 8) as u8) << 4) | (336 >> 8) as u8;
    b[38..54].fill(0x01);
    b[38] = (1920 / 8 - 31) as u8;
    b[39] = 0xC0; // 16:9, 60 Hz
    let sum = b[..127].iter().fold(0u8, |a, &x| a.wrapping_add(x));
    b[127] = 0u8.wrapping_sub(sum);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_block() {
        let e = parse(&sample()).unwrap();
        assert_eq!(e.manufacturer, "DEL");
        assert_eq!(e.product_code, 0xA0B1);
        assert_eq!(e.serial, Some(12345));
        assert_eq!((e.week, e.year), (20, 2022));
        assert_eq!(e.interface, Some("DisplayPort"));
        assert_eq!(e.bit_depth, Some(10));
        assert_eq!(e.name.as_deref(), Some("TEST MON 27"));
        assert!(e.checksum_ok);
        assert_eq!(e.range, Some(((48, 280), (255, 510), Some(650))));
        let (w, h, hz) = e.preferred.unwrap();
        assert_eq!((w, h), (2560, 1440));
        assert!((hz - 144.0).abs() < 0.5, "{hz}");
        assert!((e.diagonal_inches().unwrap() - 27.2).abs() < 0.1);
        assert!((e.gamma.unwrap() - 2.2).abs() < 1e-6);
        let m: Vec<_> = e.modes.iter().map(|(m, k)| format!("{m} ({k})")).collect();
        assert_eq!(
            m,
            ["640 x 480 @ 60 Hz (Established)", "1024 x 768 @ 60 Hz (Established)", "1920 x 1080 @ 60 Hz (Standard)", "2560 x 1440 @ 144 Hz (Detailed)"]
        );
    }

    #[test]
    fn renk_gami_referansla_ayni() {
        let e = parse(&sample()).unwrap();
        let c = e.chroma.unwrap();
        assert!((c[0].0 - 0.6543).abs() < 1e-4 && (c[3].1 - 0.3291).abs() < 1e-4, "{c:?}");
        // Referans aracın aynı monitör için gösterdiği değerler.
        let got: Vec<String> = GAMUTS.iter().map(|(_, g)| format!("{:.3}", e.gamut_ratio(g).unwrap())).collect();
        assert_eq!(got, ["102.739", "76.162", "75.736", "72.768", "54.336"]);
        assert_eq!(e.features, 0x3B);
        let d = &e.detailed[0];
        assert_eq!((d.width, d.height, d.size_mm), (2560, 1440, Some((597, 336))));
        assert!((d.clock_mhz - 580.08).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_header() {
        assert!(parse(&[0u8; 128]).is_none());
        assert!(parse(&sample()[..100]).is_none());
    }
}
