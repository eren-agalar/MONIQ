//! SPD (Serial Presence Detect) çözümleyicisi: JEDEC DDR5 (JESD400-5) ve DDR4 (JESD21-C 4.1.2.L) temel bölümü.
//!
//! Ham baytlar LHM köprüsünden gelir (RAMSPDToolkit, SMBus). Okumanın bozuk olmadığı JEDEC CRC-16
//! (CCITT, başlangıç 0) ile doğrulanır; CRC tutmazsa hiçbir değer gösterilmez.
//! DDR5'te Intel XMP 3.0 ve AMD EXPO profilleri de çözülür; her blok kendi CRC'si tutuyorsa gösterilir.
//! XMP 3.0 / EXPO blok yerleşimi gerçek bir modülün dökümü, referans araç değerleri ve blok CRC'leriyle
//! doğrulandı (tests/fixtures/spd-ddr5.hex). DDR4 XMP 2.0 profilleri çözülmez, yalnızca imzası bildirilir.

use moniq_model::InfoNode;

/// JEDEC SPD CRC-16 (polinom 0x1021, başlangıç 0).
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

fn le16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn bcd(v: u8) -> Option<u8> {
    let (h, l) = (v >> 4, v & 0x0F);
    (h < 10 && l < 10).then_some(h * 10 + l)
}

fn ascii(b: &[u8]) -> String {
    b.iter().map(|&c| if (0x20..0x7F).contains(&c) { c as char } else { ' ' }).collect::<String>().trim().to_owned()
}

fn ns(ps: u32) -> String {
    format!("{:.3} ns", f64::from(ps) / 1000.0)
}

/// JEDEC hız sınıfı (MT/s), en yakın 100'e yuvarlanmış.
fn speed_grade(tck_ps: u32) -> u32 {
    if tck_ps == 0 {
        return 0;
    }
    ((2_000_000.0 / f64::from(tck_ps)) / 100.0).round() as u32 * 100
}

/// Zamanlamanın saat çevrimi karşılığı (JEDEC yuvarlama: %0,3 düzeltme payıyla yukarı).
fn clocks(t_ps: u32, tck_ps: u32) -> u32 {
    if tck_ps == 0 {
        return 0;
    }
    ((u64::from(t_ps) * 1000 / u64::from(tck_ps) + 997) / 1000) as u32
}

/// Saat çevrimi, CAS gecikmesi için çifte yuvarlanır (DDR5 CL'leri çifttir).
fn cl_clocks(t_ps: u32, tck_ps: u32) -> u32 {
    clocks(t_ps, tck_ps).next_multiple_of(2)
}

/// Bir hızdaki CL-tRCD-tRP-tRAS.
fn timing_set(tck_ps: u32, taa: u32, trcd: u32, trp: u32, tras: u32) -> String {
    format!("{}-{}-{}-{}", cl_clocks(taa, tck_ps), clocks(trcd, tck_ps), clocks(trp, tck_ps), clocks(tras, tck_ps))
}

/// Profil hızı ve altındaki standart DDR5 saatlerinde (MHz) zamanlama satırları.
fn timing_rows(s: &mut moniq_model::InfoSection, tck: u32, taa: u32, trcd: u32, trp: u32, tras: u32) {
    if tck == 0 {
        return;
    }
    let own = speed_grade(tck) / 2;
    s.row(&format!("Supported Module Timing at {own}.0 MHz"), timing_set(tck, taa, trcd, trp, tras));
    for mhz in [2800u32, 2400, 2000, 1600].into_iter().filter(|&m| m < own) {
        let t = (1_000_000 + mhz / 2) / mhz; // ps
        s.row(&format!("Supported Module Timing at {mhz}.0 MHz"), timing_set(t, taa, trcd, trp, tras));
    }
}

/// tCK: "0.41600 ns (2400 MHz)".
fn tck_text(tck: u32) -> String {
    format!("{:.5} ns ({} MHz)", f64::from(tck) / 1000.0, speed_grade(tck) / 2)
}

/// XMP 3.0 / EXPO voltaj kodu: bit 6:5 tam volt, bit 4:0 × 0,05 V.
fn xmp_volt(v: u8) -> String {
    format!("{:.2} V", f64::from((v >> 5) & 3) + f64::from(v & 0x1F) * 0.05)
}

/// Yarım bayt sürüm/revizyon: 0x48 → "4.8".
fn nibbles(v: u8) -> String {
    format!("{}.{}", v >> 4, v & 0x0F)
}

/// JEDEC DDR5 voltaj kodu (bayt 16-18): bit 7:4 nominal, 3:2 çalıştırılabilir, 1:0 dayanıklı; yalnızca 0 kodu tanımlı.
fn ddr5_volt(v: u8, base: &str) -> String {
    let f = |code: u8| if code == 0 { base.to_owned() } else { format!("kod {code}") };
    format!("Nominal: {}, Operable: {}, Endurant: {}", f(v >> 4), f((v >> 2) & 3), f(v & 3))
}

/// SPD hub / PMIC / sıcaklık sensörü üreticisi için bilinen JEP106 kodları; diğerleri kodla gösterilir.
fn jep106_known(cont: u8, code: u8) -> String {
    let name = match ((cont & 0x7F) + 1, code) {
        (1, 0xB3) => Some("IDT (Renesas)"),
        (1, 0xAD) => Some("SK Hynix"),
        (1, 0xCE) => Some("Samsung"),
        (1, 0x2C) => Some("Micron"),
        _ => None,
    };
    jep106(cont, code, name)
}

fn date(year: u8, week: u8) -> Option<String> {
    let (y, w) = (bcd(year)?, bcd(week)?);
    (w > 0 && w <= 53).then(|| format!("Hafta {w} / {}", 2000 + u32::from(y)))
}

fn jep106(cont: u8, code: u8, name: Option<&str>) -> String {
    let id = format!("bank {}, 0x{code:02X}", (cont & 0x7F) + 1);
    match name.filter(|n| !n.trim().is_empty()) {
        Some(n) => format!("{n} ({id})"),
        None => format!("JEP106 {id}"),
    }
}

/// SPD içeriğini düğüme bölümler halinde ekler. Tanınmayan bellek türünde ya da CRC hatasında `Err`.
pub fn describe(n: &mut InfoNode, b: &[u8], module_mfr: Option<&str>, dram_mfr: Option<&str>) -> Result<(), String> {
    match b.get(2) {
        Some(0x12) if b.len() >= 1024 => ddr5(n, b, module_mfr, dram_mfr),
        Some(0x0C) if b.len() >= 512 => ddr4(n, b, module_mfr, dram_mfr),
        Some(t) => Err(format!("desteklenmeyen SPD bellek türü 0x{t:02X} ({} bayt)", b.len())),
        None => Err("SPD boş".into()),
    }
}

fn ddr5(n: &mut InfoNode, b: &[u8], module_mfr: Option<&str>, dram_mfr: Option<&str>) -> Result<(), String> {
    let (calc, stored) = (crc16(&b[0..510]), le16(b, 510));
    if calc != stored {
        return Err(format!("SPD CRC hatası (hesaplanan 0x{calc:04X}, kayıtlı 0x{stored:04X}); okuma güvenilir değil"));
    }
    let density_gb = match b[4] & 0x1F {
        1 => Some(4),
        2 => Some(8),
        3 => Some(12),
        4 => Some(16),
        5 => Some(24),
        6 => Some(32),
        7 => Some(48),
        8 => Some(64),
        _ => None,
    };
    let monolithic = b[4] >> 5 == 0;
    let width = 4u32 << (b[6] >> 5).min(3);
    let ranks = u32::from((b[234] >> 3) & 7) + 1;
    let primary = 8u32 << (b[235] & 7).min(3);
    let subch = u32::from((b[235] >> 5) & 3) + 1;
    let module_type = match b[3] & 0x0F {
        1 => "RDIMM".to_owned(),
        2 => "UDIMM".to_owned(),
        3 => "SO-DIMM".to_owned(),
        4 => "LRDIMM".to_owned(),
        t => format!("kod 0x{t:X}"),
    };

    let g = n.section("SPD: General Module Information");
    g.row("Memory Type", "DDR5 SDRAM").row("Module Type", module_type).row("SPD Revision", format!("{}.{}", b[1] >> 4, b[1] & 0x0F));
    // Kapasite yalnızca tek kalıplı (monolithic) yongalarda hesaplanır; 3DS yığınlarında gösterilmez.
    if let (Some(d), true) = (density_gb, monolithic) {
        let gb = subch * (primary / width) * d * ranks / 8;
        g.row("Module Size", format!("{gb} GB"));
    }
    g.row("Module Manufacturer", jep106(b[512], b[513], module_mfr));
    if let Some(d) = date(b[515], b[516]) {
        g.row("Manufacturing Date", d);
    }
    let serial = u32::from_le_bytes([b[517], b[518], b[519], b[520]]);
    g.row("Manufacturing Location", b[514].to_string())
        .row("Serial Number", format!("{serial} ({:02X}{:02X}{:02X}{:02X})", b[517], b[518], b[519], b[520]))
        .row("Part Number", ascii(&b[521..551]))
        .row("Module Revision", nibbles(b[551]))
        .row("DRAM Manufacturer", jep106(b[552], b[553], dram_mfr))
        .row("DRAM Stepping", nibbles(b[554]))
        .row("SPD CRC", "Geçerli");
    // Modülün en hızlı tanımlı hızı (JEDEC ya da doğrulanmış XMP/EXPO profili).
    let fastest = std::iter::once(u32::from(le16(b, 20)))
        .chain(xmp_profiles(b).iter().map(|p| p.tck))
        .chain(expo_profiles(b).iter().map(|p| p.tck))
        .filter(|&t| t > 0)
        .min();
    if let Some(tck) = fastest {
        let mts = speed_grade(tck);
        g.row("Memory Speed", format!("{}.0 MHz (DDR5-{mts} / PC5-{})", mts / 2, mts * 8));
    }

    let c = n.section("SPD: Module Characteristics");
    if let Some(d) = density_gb {
        c.row("SDRAM Density per Die", format!("{d} Gb"));
    }
    // Bayt 4 bit 7:5: 000 tek kalıp, 010/011/100/101 = 2/4/8/16 kalıplı 3DS yığın.
    let dies = match b[4] >> 5 {
        0 => Some(1),
        2 => Some(2),
        3 => Some(4),
        4 => Some(8),
        5 => Some(16),
        _ => None,
    };
    c.row("Die Package", if monolithic { "Monolithic".to_owned() } else { format!("kod 0x{:X} (çok kalıplı)", b[4] >> 5) });
    if let Some(d) = dies {
        c.row("Dies per Package", d.to_string());
    }
    c.row("Row Address Bits", (u32::from(b[5] & 0x1F) + 16).to_string())
        .row("Column Address Bits", (u32::from(b[5] >> 5) + 10).to_string())
        .row("Device Width", format!("x{width}"))
        .row("Bank Groups", (1u32 << (b[7] >> 5).min(3)).to_string())
        .row("Banks per Group", (1u32 << (b[7] & 7).min(2)).to_string())
        .row("Ranks", ranks.to_string())
        .row("Rank Mix", if b[234] & 0x40 != 0 { "Asymmetric" } else { "Symmetric" })
        .row("Sub-Channels per DIMM", subch.to_string())
        .row("Primary Bus Width per Sub-Channel", format!("{primary} bit"))
        .row("ECC", if (b[235] >> 3) & 3 == 0 { "Yok" } else { "Var" })
        // Bayt 235 bit 4:3 (memtest86+ spd.c ile aynı alan): 0 = uzantı yok; diğer kodların bit sayısı doğrulanmadı.
        .row(
            "Bus Width Extension",
            match (b[235] >> 3) & 3 {
                0 => "None".to_owned(),
                e => format!("kod {e} (ECC)"),
            },
        );
    for (key, off, base) in [("Module Voltage (VDD)", 16, "1.1 V"), ("Module Voltage (VDDQ)", 17, "1.1 V"), ("Module Voltage (VPP)", 18, "1.8 V")] {
        c.row(key, ddr5_volt(b[off], base));
    }

    // Modül ortak alanı (bayt 192-239): SPD hub, PMIC'ler, sıcaklık sensörleri, fiziksel boyutlar.
    let m = n.section("SPD: Module Components");
    let device = |m: &mut moniq_model::InfoSection, name: &str, off: usize, types: &[&str]| {
        let kind = b[off + 2];
        if kind & 0x80 == 0 {
            m.row(name, "Not Present");
            return;
        }
        let ty = types.get(usize::from(kind & 0x0F)).map_or_else(|| format!("kod {}", kind & 0x0F), |s| (*s).to_owned());
        m.row(name, "Present")
            .row(&format!("{name} Manufacturer"), jep106_known(b[off], b[off + 1]))
            .row(&format!("{name} Type"), ty)
            .row(&format!("{name} Stepping"), nibbles(b[off + 3]));
    };
    device(m, "SPD Hub", 194, &["SPD5118", "ESPD5216"]);
    device(m, "PMIC0", 198, &["PMIC5000", "PMIC5010", "PMIC5100"]);
    device(m, "PMIC1", 202, &["PMIC5000", "PMIC5010", "PMIC5100"]);
    device(m, "PMIC2", 206, &["PMIC5000", "PMIC5010", "PMIC5100"]);
    device(m, "Thermal Sensor 0", 210, &[]);
    device(m, "Thermal Sensor 1", 214, &[]);
    // Bayt 230 bit 4:0: n → (n+14, n+15] mm; bayt 231: ön (bit 3:0) / arka (bit 7:4) azami kalınlık n → (n, n+1] mm.
    let h = u32::from(b[230] & 0x1F);
    if h > 0 {
        m.row("Module Nominal Height", format!("{} - {} mm", h + 14, h + 15));
    }
    let thick = |v: u8| if v == 0 { "<= 1 mm".to_owned() } else { format!("{} - {} mm", v, v + 1) };
    m.row("Module Maximum Thickness (Front)", thick(b[231] & 0x0F)).row("Module Maximum Thickness (Back)", thick(b[231] >> 4));

    let tck = u32::from(le16(b, 20));
    let t = |off: usize| u32::from(le16(b, off));
    let (taa, trcd, trp, tras, trc, twr) = (t(30), t(32), t(34), t(36), t(38), t(40));
    let j = n.section("SPD: JEDEC Timings");
    if tck > 0 {
        let mts = speed_grade(tck);
        j.row("Maximum JEDEC Speed", format!("DDR5-{mts} ({:.1} MHz, tCK {} ps)", 1_000_000.0 / f64::from(tck), tck));
        j.row("Timings (CL-tRCD-tRP-tRAS)", format!("{}-{}-{}-{} @ DDR5-{mts}", clocks(taa, tck), clocks(trcd, tck), clocks(trp, tck), clocks(tras, tck)));
        j.row("Minimum SDRAM Cycle Time (tCKAVGmin)", tck_text(tck));
    }
    let tckmax = t(22);
    if tckmax > 0 {
        j.row("Maximum SDRAM Cycle Time (tCKAVGmax)", format!("{:.5} ns", f64::from(tckmax) / 1000.0));
    }
    let cls: Vec<String> = (0..40).filter(|i| b[24 + i / 8] & (1 << (i % 8)) != 0).map(|i| (20 + 2 * i).to_string()).collect();
    if !cls.is_empty() {
        j.row("Supported CAS Latencies", cls.join(", "));
    }
    j.row("tAA (CAS Latency Time)", ns(taa))
        .row("tRCD (RAS to CAS Delay)", ns(trcd))
        .row("tRP (Row Precharge)", ns(trp))
        .row("tRAS (Active to Precharge)", ns(tras))
        .row("tRC (Active to Active/Refresh)", ns(trc))
        .row("tWR (Write Recovery)", ns(twr))
        .row("tRFC1 / tRFC2 / tRFCsb", format!("{} / {} / {} ns", le16(b, 42), le16(b, 44), le16(b, 46)))
        .row("tRFC1_dlr / tRFC2_dlr / tRFCsb_dlr", format!("{} / {} / {} ns", le16(b, 48), le16(b, 50), le16(b, 52)));
    // Bayt 70-93: üçer baytlık (ps değeri + en az saat çevrimi) bankalar arası gecikmeler.
    for (key, off) in [
        ("tRRD_L (Activate to Activate, Same Bank Group)", 70),
        ("tCCD_L (Read to Read, Same Bank Group)", 73),
        ("tCCD_L_WR (Write to Write, Same Bank Group)", 76),
        ("tCCD_L_WR2 (Write to Write, Second Write not RMW)", 79),
        ("tFAW (Four Activate Window)", 82),
        ("tCCD_L_WTR (Write to Read, Same Bank Group)", 85),
        ("tCCD_S_WTR (Write to Read, Different Bank Group)", 88),
        ("tRTP (Read to Precharge)", 91),
    ] {
        j.row(key, ns(t(off)));
    }
    timing_rows(j, tck, taa, trcd, trp, tras);

    xmp3(n, b);
    expo(n, b);
    Ok(())
}

/// Bir hız profili (XMP 3.0 ya da EXPO).
#[derive(Debug, Clone, Default, PartialEq)]
struct Profile {
    title: String,
    vdd: u8,
    vddq: u8,
    vpp: u8,
    /// Yalnızca XMP: bellek denetleyicisi voltajı.
    vmemctrl: Option<u8>,
    tck: u32,
    /// Yalnızca XMP: desteklenen CAS gecikmesi bit maskesi (5 bayt, bit i → CL 20+2i).
    cls: Option<[u8; 5]>,
    taa: u32,
    trcd: u32,
    trp: u32,
    tras: u32,
    trc: u32,
    twr: u32,
    trfc: [u16; 3],
}

fn crc_ok(b: &[u8], start: usize, len: usize) -> bool {
    crc16(&b[start..start + len]) == le16(b, start + len)
}

/// XMP 3.0: başlık 0x280 (64 bayt, CRC 0x2BE), profiller 0x2C0 / 0x300 / 0x340 (64'er bayt, CRC +62).
/// Başlık bayt 3: etkin profil bitleri. Profil: +0 VPP, +1 VDD, +2 VDDQ, +4 bellek denetleyicisi voltajı,
/// +5 tCK, +7..+11 CL maskesi, +13 tAA, +15 tRCD, +17 tRP, +19 tRAS, +21 tRC, +23 tWR, +25/+27/+29 tRFC1/2/sb.
fn xmp_profiles(b: &[u8]) -> Vec<Profile> {
    const NAMES: [&str; 3] = ["Enthusiast/Certified Profile", "Extreme Profile", "Profile 3"];
    if b.len() < 0x380 || b[0x280..0x282] != [0x0C, 0x4A] || !crc_ok(b, 0x280, 62) {
        return Vec::new();
    }
    let expo_here = &b[0x340..0x344] == b"EXPO";
    (0..3)
        .filter(|&i| b[0x283] & (1 << i) != 0 && !(i == 2 && expo_here))
        .map(|i| (i, 0x2C0 + 0x40 * i))
        .filter(|&(_, o)| crc_ok(b, o, 62))
        .map(|(i, o)| {
            let w = |k: usize| u32::from(le16(b, o + k));
            Profile {
                title: NAMES[i].to_owned(),
                vpp: b[o],
                vdd: b[o + 1],
                vddq: b[o + 2],
                vmemctrl: Some(b[o + 4]),
                tck: w(5),
                cls: Some([b[o + 7], b[o + 8], b[o + 9], b[o + 10], b[o + 11]]),
                taa: w(13),
                trcd: w(15),
                trp: w(17),
                tras: w(19),
                trc: w(21),
                twr: w(23),
                trfc: [le16(b, o + 25), le16(b, o + 27), le16(b, o + 29)],
            }
        })
        .collect()
}

/// EXPO: 0x340 "EXPO", +4 sürüm, profiller 0x34A ve 0x372 (40'ar bayt), CRC 0x3BE (0x340-0x3BD üzerinden).
/// Profil: +0 VDD, +1 VDDQ, +2 VPP, +4 tCK, +6 tAA, +8 tRCD, +10 tRP, +12 tRAS, +14 tRC, +16 tWR, +18/+20/+22 tRFC1/2/sb.
fn expo_profiles(b: &[u8]) -> Vec<Profile> {
    if b.len() < 0x3C0 || &b[0x340..0x344] != b"EXPO" || !crc_ok(b, 0x340, 126) {
        return Vec::new();
    }
    [0x34A, 0x372]
        .into_iter()
        .enumerate()
        .filter(|&(_, o)| le16(b, o + 4) > 0)
        .map(|(i, o)| {
            let w = |k: usize| u32::from(le16(b, o + k));
            Profile {
                title: format!("Profile {i}"),
                vdd: b[o],
                vddq: b[o + 1],
                vpp: b[o + 2],
                vmemctrl: None,
                tck: w(4),
                cls: None,
                taa: w(6),
                trcd: w(8),
                trp: w(10),
                tras: w(12),
                trc: w(14),
                twr: w(16),
                trfc: [le16(b, o + 18), le16(b, o + 20), le16(b, o + 22)],
            }
        })
        .collect()
}

fn profile_section(n: &mut InfoNode, heading: &str, p: &Profile) {
    let s = n.section(&format!("{heading}: {}", p.title));
    s.row("Module VDD Voltage", xmp_volt(p.vdd)).row("Module VDDQ Voltage", xmp_volt(p.vddq)).row("Module VPP Voltage", xmp_volt(p.vpp));
    if let Some(v) = p.vmemctrl {
        s.row("Memory Controller Voltage", xmp_volt(v));
    }
    s.row("Minimum SDRAM Cycle Time (tCKAVGmin)", tck_text(p.tck));
    if let Some(m) = p.cls {
        let cls: Vec<String> = (0..40).filter(|i| m[i / 8] & (1 << (i % 8)) != 0).map(|i| (20 + 2 * i).to_string()).collect();
        if !cls.is_empty() {
            s.row("Supported CAS Latencies", cls.join(", "));
        }
    }
    s.row("tAA (CAS Latency Time)", ns(p.taa))
        .row("tRCD (RAS to CAS Delay)", ns(p.trcd))
        .row("tRP (Row Precharge)", ns(p.trp))
        .row("tRAS (Active to Precharge)", ns(p.tras))
        .row("tRC (Active to Active/Refresh)", ns(p.trc))
        .row("tRFC1 / tRFC2 / tRFCsb", format!("{} / {} / {} ns", p.trfc[0], p.trfc[1], p.trfc[2]))
        .row("tWR (Write Recovery)", ns(p.twr));
    timing_rows(s, p.tck, p.taa, p.trcd, p.trp, p.tras);
}

fn xmp3(n: &mut InfoNode, b: &[u8]) {
    let present = b[0x280..0x282] == [0x0C, 0x4A];
    let s = n.section("SPD: Intel Extreme Memory Profile (XMP)");
    if !present {
        s.row("XMP", "Yok");
        return;
    }
    if !crc_ok(b, 0x280, 62) {
        s.row("XMP", "Var, ancak başlık CRC'si tutmuyor; profiller gösterilmez");
        return;
    }
    s.row("XMP Version", nibbles(b[0x282])).row("XMP Revision", nibbles(b[0x289]));
    for p in xmp_profiles(b) {
        profile_section(n, "XMP", &p);
    }
}

fn expo(n: &mut InfoNode, b: &[u8]) {
    let s = n.section("SPD: AMD Extended Profiles for Overclocking (EXPO)");
    if &b[0x340..0x344] != b"EXPO" {
        s.row("EXPO", "Yok");
        return;
    }
    if !crc_ok(b, 0x340, 126) {
        s.row("EXPO", "Var, ancak CRC tutmuyor; profiller gösterilmez");
        return;
    }
    s.row("EXPO Version", nibbles(b[0x344]));
    for p in expo_profiles(b) {
        profile_section(n, "EXPO", &p);
    }
}

fn ddr4(n: &mut InfoNode, b: &[u8], module_mfr: Option<&str>, dram_mfr: Option<&str>) -> Result<(), String> {
    let (calc, stored) = (crc16(&b[0..126]), le16(b, 126));
    if calc != stored {
        return Err(format!("SPD CRC hatası (hesaplanan 0x{calc:04X}, kayıtlı 0x{stored:04X}); okuma güvenilir değil"));
    }
    let density_mb: Option<u32> = match b[4] & 0x0F {
        0 => Some(256),
        1 => Some(512),
        2 => Some(1024),
        3 => Some(2048),
        4 => Some(4096),
        5 => Some(8192),
        6 => Some(16384),
        7 => Some(32768),
        8 => Some(12288),
        9 => Some(24576),
        _ => None,
    };
    let monolithic = b[6] & 0x80 == 0;
    let width = 4u32 << (b[12] & 7).min(3);
    let ranks = u32::from((b[12] >> 3) & 7) + 1;
    let primary = 8u32 << (b[13] & 7).min(3);
    let module_type = match b[3] & 0x0F {
        1 => "RDIMM".to_owned(),
        2 => "UDIMM".to_owned(),
        3 => "SO-DIMM".to_owned(),
        4 => "LRDIMM".to_owned(),
        t => format!("kod 0x{t:X}"),
    };

    let g = n.section("SPD: General Module Information");
    g.row("Memory Type", "DDR4 SDRAM").row("Module Type", module_type).row("SPD Revision", format!("{}.{}", b[1] >> 4, b[1] & 0x0F));
    if let (Some(d), true) = (density_mb, monolithic) {
        let mb = (primary / width) * d / 8 * ranks;
        g.row("Module Size", if mb.is_multiple_of(1024) { format!("{} GB", mb / 1024) } else { format!("{mb} MB") });
    }
    g.row("Module Manufacturer", jep106(b[320], b[321], module_mfr));
    if let Some(d) = date(b[323], b[324]) {
        g.row("Manufacturing Date", d);
    }
    g.row("Serial Number", format!("{:02X}{:02X}{:02X}{:02X}", b[325], b[326], b[327], b[328]))
        .row("Part Number", ascii(&b[329..349]))
        .row("Revision Code", format!("0x{:02X}", b[349]))
        .row("DRAM Manufacturer", jep106(b[350], b[351], dram_mfr))
        .row("DRAM Stepping", format!("0x{:02X}", b[352]))
        .row("SPD CRC", "Geçerli");

    let c = n.section("SPD: Module Characteristics");
    if let Some(d) = density_mb {
        c.row("SDRAM Density per Die", if d >= 1024 { format!("{} Gb", d / 1024) } else { format!("{d} Mb") });
    }
    c.row("Die Package", if monolithic { "Monolithic".to_owned() } else { format!("{} kalıp", ((b[6] >> 4) & 7) + 1) })
        .row("Device Width", format!("x{width}"))
        .row("Bank Groups / Banks per Group", format!("{} / {}", [1, 2, 4, 4][usize::from(b[4] >> 6)], 4u32 << ((b[4] >> 4) & 3).min(1)))
        .row("Ranks", ranks.to_string())
        .row("Primary Bus Width", format!("{primary} bit"))
        .row("ECC", if (b[13] >> 3) & 3 == 0 { "Yok" } else { "Var" });
    if b[11] & 1 != 0 {
        c.row("Nominal VDD", "1.2 V");
    }

    // Orta zaman tabanı (MTB) 125 ps, ince taban (FTB) 1 ps; FTB düzeltmesi işaretli bayttır.
    if b[17] != 0 {
        return Err("tanınmayan DDR4 zaman tabanı".into());
    }
    let mtb = |v: u32, ftb: u8| (v as i64 * 125 + i64::from(ftb as i8)).max(0) as u32;
    let tck = mtb(u32::from(b[18]), b[125]);
    let taa = mtb(u32::from(b[24]), b[123]);
    let trcd = mtb(u32::from(b[25]), b[122]);
    let trp = mtb(u32::from(b[26]), b[121]);
    let tras = mtb(u32::from(b[27] & 0x0F) << 8 | u32::from(b[28]), 0);
    let trc = mtb(u32::from(b[27] >> 4) << 8 | u32::from(b[29]), b[120]);
    let j = n.section("SPD: JEDEC Timings");
    if tck > 0 {
        let mts = speed_grade(tck);
        j.row("Maximum JEDEC Speed", format!("DDR4-{mts} ({:.1} MHz, tCK {} ps)", 1_000_000.0 / f64::from(tck), tck));
        j.row("Timings (CL-tRCD-tRP-tRAS)", format!("{}-{}-{}-{} @ DDR4-{mts}", clocks(taa, tck), clocks(trcd, tck), clocks(trp, tck), clocks(tras, tck)));
    }
    // CAS maskesi: bit 0 = CL7; bayt 23'ün 7. biti yüksek aralık (CL23 başlangıçlı).
    let base = if b[23] & 0x80 != 0 { 23 } else { 7 };
    let cls: Vec<String> = (0..30).filter(|i| b[20 + i / 8] & (1 << (i % 8)) != 0).map(|i| (base + i).to_string()).collect();
    if !cls.is_empty() {
        j.row("Supported CAS Latencies", cls.join(", "));
    }
    j.row("tAA (CAS Latency Time)", ns(taa))
        .row("tRCD (RAS to CAS Delay)", ns(trcd))
        .row("tRP (Row Precharge)", ns(trp))
        .row("tRAS (Active to Precharge)", ns(tras))
        .row("tRC (Active to Active/Refresh)", ns(trc))
        .row(
            "tRFC1 / tRFC2 / tRFC4",
            format!("{} / {} / {} ns", u32::from(le16(b, 30)) * 125 / 1000, u32::from(le16(b, 32)) * 125 / 1000, u32::from(le16(b, 34)) * 125 / 1000),
        );

    profiles(n, b[384..386] == [0x0C, 0x4A], false, "XMP 2.0");
    Ok(())
}

fn profiles(n: &mut InfoNode, xmp: bool, expo: bool, xmp_name: &str) {
    let p = n.section("SPD: Overclocking Profiles");
    let found = "Var (profil zamanlamaları bu sürümde çözümlenmiyor)";
    p.row(&format!("Intel {xmp_name}"), if xmp { found } else { "Yok" });
    if xmp_name == "XMP 3.0" {
        p.row("AMD EXPO", if expo { found } else { "Yok" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let hex = include_str!("../../tests/fixtures/spd-ddr5.hex");
        let hex: String = hex.lines().filter(|l| !l.starts_with('#')).flat_map(str::split_whitespace).collect();
        (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
    }

    fn rows(n: &InfoNode) -> std::collections::HashMap<String, String> {
        // Profil bölümleri (XMP:/EXPO:) aynı anahtarları kullanır; yalnızca SPD: bölümleri.
        n.sections.iter().filter(|s| s.title.starts_with("SPD:")).flat_map(|s| s.rows.iter().map(|r| (r.key.clone(), r.value.clone()))).collect()
    }

    #[test]
    fn ddr5_gercek_modul() {
        let b = sample();
        assert_eq!(b.len(), 1024);
        let mut n = InfoNode::new("m", "m", "memory-module");
        describe(&mut n, &b, Some("Patriot Memory (PDP Systems)"), Some("SK Hynix")).unwrap();
        let r = rows(&n);
        assert_eq!(r["Module Size"], "16 GB");
        assert_eq!(r["Module Type"], "UDIMM");
        assert_eq!(r["Part Number"], "6000 Series");
        assert_eq!(r["SDRAM Density per Die"], "8 Gb");
        assert_eq!(r["Ranks"], "2");
        assert_eq!(r["Maximum JEDEC Speed"], "DDR5-4800 (2403.8 MHz, tCK 416 ps)");
        assert_eq!(r["Timings (CL-tRCD-tRP-tRAS)"], "40-40-40-77 @ DDR5-4800");
        assert_eq!(r["Supported CAS Latencies"], "22, 28, 30, 32, 36, 40, 42");
        assert_eq!(r["tRFC1 / tRFC2 / tRFCsb"], "295 / 160 / 130 ns");
        assert_eq!(r["DRAM Manufacturer"], "SK Hynix (bank 1, 0xAD)");
        // Referans araç değerleriyle aynı (kullanıcının ekran görüntüleri, 2026-12-06).
        assert_eq!(r["Memory Speed"], "3000.0 MHz (DDR5-6000 / PC5-48000)");
        assert_eq!(r["Module Revision"], "0.0");
        assert_eq!(r["DRAM Stepping"], "4.8");
        assert_eq!((r["Row Address Bits"].as_str(), r["Column Address Bits"].as_str()), ("16", "10"));
        assert_eq!(
            (r["Sub-Channels per DIMM"].as_str(), r["Primary Bus Width per Sub-Channel"].as_str(), r["Bus Width Extension"].as_str()),
            ("2", "32 bit", "None")
        );
        assert_eq!((r["Bank Groups"].as_str(), r["Banks per Group"].as_str(), r["Rank Mix"].as_str()), ("8", "2", "Symmetric"));
        assert_eq!(r["Module Voltage (VPP)"], "Nominal: 1.8 V, Operable: 1.8 V, Endurant: 1.8 V");
        assert_eq!(r["Minimum SDRAM Cycle Time (tCKAVGmin)"], "0.41600 ns (2400 MHz)");
        assert_eq!(r["Maximum SDRAM Cycle Time (tCKAVGmax)"], "1.00000 ns");
        assert_eq!(r["Supported Module Timing at 1600.0 MHz"], "28-27-27-52");
        assert_eq!(
            (r["SPD Hub Manufacturer"].as_str(), r["SPD Hub Type"].as_str(), r["SPD Hub Stepping"].as_str()),
            ("IDT (Renesas) (bank 1, 0xB3)", "SPD5118", "2.0")
        );
        assert_eq!(
            (r["PMIC0"].as_str(), r["PMIC0 Type"].as_str(), r["PMIC0 Stepping"].as_str(), r["PMIC1"].as_str()),
            ("Present", "PMIC5100", "1.0", "Not Present")
        );
        assert_eq!((r["Thermal Sensor 0"].as_str(), r["Module Nominal Height"].as_str()), ("Not Present", "31 - 32 mm"));
        assert_eq!((r["Module Maximum Thickness (Front)"].as_str(), r["Module Maximum Thickness (Back)"].as_str()), ("1 - 2 mm", "<= 1 mm"));
        assert_eq!((r["XMP Version"].as_str(), r["XMP Revision"].as_str(), r["EXPO Version"].as_str()), ("3.0", "1.2", "0.9"));
    }

    fn section<'a>(n: &'a InfoNode, title: &str) -> std::collections::HashMap<&'a str, &'a str> {
        n.sections.iter().find(|s| s.title == title).unwrap().rows.iter().map(|r| (r.key.as_str(), r.value.as_str())).collect()
    }

    #[test]
    fn xmp_ve_expo_profilleri() {
        let mut n = InfoNode::new("m", "m", "memory-module");
        describe(&mut n, &sample(), None, None).unwrap();
        let x1 = section(&n, "XMP: Enthusiast/Certified Profile");
        assert_eq!((x1["Module VDD Voltage"], x1["Module VPP Voltage"], x1["Memory Controller Voltage"]), ("1.35 V", "1.80 V", "1.25 V"));
        assert_eq!((x1["Minimum SDRAM Cycle Time (tCKAVGmin)"], x1["Supported CAS Latencies"]), ("0.33300 ns (3000 MHz)", "36"));
        assert_eq!(
            (x1["tAA (CAS Latency Time)"], x1["tRAS (Active to Precharge)"], x1["tRC (Active to Active/Refresh)"]),
            ("9.990 ns", "25.308 ns", "38.961 ns")
        );
        assert_eq!(x1["tWR (Write Recovery)"], "30.000 ns");
        let x2 = section(&n, "XMP: Extreme Profile");
        assert_eq!((x2["Supported CAS Latencies"], x2["Supported Module Timing at 2800.0 MHz"]), ("36, 38, 40, 42", "36-36-36-68"));
        assert_eq!((x2["Supported Module Timing at 2400.0 MHz"], x2["Supported Module Timing at 1600.0 MHz"]), ("32-31-31-59", "22-21-21-39"));
        let e0 = section(&n, "EXPO: Profile 0");
        assert_eq!((e0["Module VDD Voltage"], e0["Supported Module Timing at 3000.0 MHz"]), ("1.35 V", "30-40-40-76"));
        let e1 = section(&n, "EXPO: Profile 1");
        assert_eq!((e1["Minimum SDRAM Cycle Time (tCKAVGmin)"], e1["tRCD (RAS to CAS Delay)"]), ("0.35700 ns (2800 MHz)", "12.852 ns"));
        assert!(!n.sections.iter().any(|s| s.title == "XMP: Profile 3"), "EXPO bloğu XMP profil 3 sayılmaz");
    }

    #[test]
    fn bozuk_xmp_profili_gosterilmez() {
        let mut b = sample();
        b[0x2C0 + 13] ^= 1; // XMP profil 1 tAA
        let mut n = InfoNode::new("m", "m", "memory-module");
        describe(&mut n, &b, None, None).unwrap();
        assert!(!n.sections.iter().any(|s| s.title == "XMP: Enthusiast/Certified Profile"));
        assert!(n.sections.iter().any(|s| s.title == "XMP: Extreme Profile"));
    }

    #[test]
    fn crc_hatasi_deger_gostermez() {
        let mut b = sample();
        b[30] ^= 1;
        let mut n = InfoNode::new("m", "m", "memory-module");
        assert!(describe(&mut n, &b, None, None).unwrap_err().contains("CRC"));
        assert!(n.sections.is_empty());
    }

    #[test]
    fn yardimcilar() {
        assert_eq!(crc16(b"123456789"), 0x31C3); // CRC-16/XMODEM kontrol değeri
        assert_eq!(speed_grade(333), 6000);
        assert_eq!(clocks(9990, 333), 30);
        assert_eq!(date(0x25, 0x51).as_deref(), Some("Hafta 51 / 2025"));
        assert_eq!(date(0xFF, 0x00), None);
    }
}
