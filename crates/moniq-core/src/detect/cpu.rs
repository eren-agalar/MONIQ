//! İşlemci algılama: CPUID (marka, aile, özellikler) + Windows çekirdek/iş parçacığı topolojisi.

/// CPUID'den okunan, platformdan bağımsız işlemci kimliği.
#[derive(Debug, Clone, Default)]
pub struct CpuId {
    pub vendor: String,
    pub brand: String,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub features: Vec<&'static str>,
    pub hybrid: bool,
}

/// Windows'un bildirdiği topoloji.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topology {
    pub packages: u32,
    pub cores: u32,
    pub threads: u32,
    /// Verimlilik sınıfına göre çekirdek sayısı (yüksek sınıf = performans çekirdeği).
    pub cores_by_efficiency_class: Vec<(u8, u32)>,
}

#[cfg(target_arch = "x86_64")]
pub fn read_cpuid() -> CpuId {
    use core::arch::x86_64::{__cpuid, __cpuid_count};
    // CPUID her x86-64 işlemcide bulunur; desteklenmeyen yapraklar max seviye ile korunur.
    {
        let l0 = __cpuid(0);
        let max = l0.eax;
        let mut v = Vec::with_capacity(12);
        for r in [l0.ebx, l0.edx, l0.ecx] {
            v.extend_from_slice(&r.to_le_bytes());
        }
        let vendor = String::from_utf8_lossy(&v).trim().to_owned();

        let mut id = CpuId { vendor, ..Default::default() };

        if max >= 1 {
            let l1 = __cpuid(1);
            let base_family = (l1.eax >> 8) & 0xF;
            let base_model = (l1.eax >> 4) & 0xF;
            let ext_family = (l1.eax >> 20) & 0xFF;
            let ext_model = (l1.eax >> 16) & 0xF;
            id.stepping = l1.eax & 0xF;
            id.family = if base_family == 0xF { base_family + ext_family } else { base_family };
            id.model = if base_family == 0x6 || base_family == 0xF { (ext_model << 4) | base_model } else { base_model };
            let f = &mut id.features;
            if l1.edx & (1 << 26) != 0 {
                f.push("SSE2");
            }
            if l1.ecx & (1 << 0) != 0 {
                f.push("SSE3");
            }
            if l1.ecx & (1 << 19) != 0 {
                f.push("SSE4.1");
            }
            if l1.ecx & (1 << 20) != 0 {
                f.push("SSE4.2");
            }
            if l1.ecx & (1 << 25) != 0 {
                f.push("AES");
            }
            if l1.ecx & (1 << 28) != 0 {
                f.push("AVX");
            }
            if l1.ecx & (1 << 12) != 0 {
                f.push("FMA3");
            }
        }
        if max >= 7 {
            let l7 = __cpuid_count(7, 0);
            let f = &mut id.features;
            if l7.ebx & (1 << 5) != 0 {
                f.push("AVX2");
            }
            if l7.ebx & (1 << 16) != 0 {
                f.push("AVX-512F");
            }
            if l7.ebx & (1 << 29) != 0 {
                f.push("SHA");
            }
            id.hybrid = l7.edx & (1 << 15) != 0;
        }

        let ext_max = __cpuid(0x8000_0000).eax;
        if ext_max >= 0x8000_0004 {
            let mut b = Vec::with_capacity(48);
            for leaf in 0x8000_0002u32..=0x8000_0004 {
                let r = __cpuid(leaf);
                for x in [r.eax, r.ebx, r.ecx, r.edx] {
                    b.extend_from_slice(&x.to_le_bytes());
                }
            }
            let brand = String::from_utf8_lossy(&b).trim_matches(char::from(0)).to_owned();
            id.brand = brand.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        id
    }
}

#[cfg(not(target_arch = "x86_64"))]
pub fn read_cpuid() -> CpuId {
    CpuId::default()
}

/// systemInfo için gereken CPUID yazmaçları (okunamayan yaprak 0 kalır).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuidRegs {
    /// Yaprak 1 EAX (işlemci imzası), ECX, EDX.
    pub l1a: u32,
    pub l1c: u32,
    pub l1d: u32,
    /// Yaprak 7 alt yaprak 0: EBX, ECX, EDX; alt yaprak 1: EAX, EBX, EDX.
    pub l7b: u32,
    pub l7c: u32,
    pub l7d: u32,
    pub l71a: u32,
    pub l71b: u32,
    pub l71d: u32,
    /// Yaprak 0Dh alt yaprak 1 EAX (XSAVE türleri).
    pub d1a: u32,
    /// 8000_0001h EAX (genişletilmiş imza), ECX, EDX.
    pub e1a: u32,
    pub e1c: u32,
    pub e1d: u32,
    /// 8000_0005h / 8000_0006h EAX, EBX (AMD TLB tanımları).
    pub e5a: u32,
    pub e5b: u32,
    pub e6a: u32,
    pub e6b: u32,
    /// 8000_0007h EDX (gelişmiş güç yönetimi), 8000_001Fh EAX (bellek şifreleme).
    pub e7d: u32,
    pub e1fa: u32,
}

#[cfg(target_arch = "x86_64")]
pub fn read_regs() -> CpuidRegs {
    use core::arch::x86_64::{__cpuid, __cpuid_count};
    let mut r = CpuidRegs::default();
    let max = __cpuid(0).eax;
    if max >= 1 {
        let l = __cpuid(1);
        (r.l1a, r.l1c, r.l1d) = (l.eax, l.ecx, l.edx);
    }
    if max >= 7 {
        let l = __cpuid_count(7, 0);
        (r.l7b, r.l7c, r.l7d) = (l.ebx, l.ecx, l.edx);
        if l.eax >= 1 {
            let l = __cpuid_count(7, 1);
            (r.l71a, r.l71b, r.l71d) = (l.eax, l.ebx, l.edx);
        }
    }
    if max >= 0xD {
        r.d1a = __cpuid_count(0xD, 1).eax;
    }
    let ext = __cpuid(0x8000_0000).eax;
    if ext >= 0x8000_0001 {
        let l = __cpuid(0x8000_0001);
        (r.e1a, r.e1c, r.e1d) = (l.eax, l.ecx, l.edx);
    }
    if ext >= 0x8000_0006 {
        let (a, b) = (__cpuid(0x8000_0005), __cpuid(0x8000_0006));
        (r.e5a, r.e5b, r.e6a, r.e6b) = (a.eax, a.ebx, b.eax, b.ebx);
    }
    if ext >= 0x8000_0007 {
        r.e7d = __cpuid(0x8000_0007).edx;
    }
    if ext >= 0x8000_001F {
        r.e1fa = __cpuid(0x8000_001F).eax;
    }
    r
}

#[cfg(not(target_arch = "x86_64"))]
pub fn read_regs() -> CpuidRegs {
    CpuidRegs::default()
}

/// systemInfo için CPUID özellik bayrakları: (ad, var mı). Sıra gösterim sırasıdır.
/// Bit konumları Intel SDM ve AMD APM cilt 3 (CPUID) tablolarındandır. Hiperviziör (ör. Hyper-V, HVCI)
/// altında bazı bayraklar (sanallaştırma, güvenlik) konuk işletim sistemine gizlenebilir.
pub fn flags(r: &CpuidRegs) -> Vec<(&'static str, bool)> {
    let bit = |reg: u32, b: u32| reg & (1 << b) != 0;
    let (c, d, b7, c7, d7, a71, b71, d71) = (r.l1c, r.l1d, r.l7b, r.l7c, r.l7d, r.l71a, r.l71b, r.l71d);
    let (ec, ed) = (r.e1c, r.e1d);
    vec![
        // Yaprak 1 EDX
        ("FPU on Chip", bit(d, 0)),
        ("Enhanced Virtual-86 Mode", bit(d, 1)),
        ("I/O Breakpoints", bit(d, 2)),
        ("Page Size Extensions", bit(d, 3)),
        ("Time Stamp Counter", bit(d, 4)),
        ("Model Specific Registers", bit(d, 5)),
        ("Physical Address Extension", bit(d, 6)),
        ("Machine Check Exception", bit(d, 7)),
        ("CMPXCHG8B Instruction", bit(d, 8)),
        ("APIC On Chip", bit(d, 9)),
        ("SYSENTER and SYSEXIT", bit(d, 11)),
        ("Memory Type Range Registers", bit(d, 12)),
        ("Page Global Feature", bit(d, 13)),
        ("Machine Check Architecture", bit(d, 14)),
        ("CMOV Instruction", bit(d, 15)),
        ("Page Attribute Table", bit(d, 16)),
        ("36-bit Page Size Extensions", bit(d, 17)),
        ("Processor Serial Number", bit(d, 18)),
        ("CLFLUSH Instruction", bit(d, 19)),
        ("Debug Trace Store", bit(d, 21)),
        ("ACPI Thermal Monitor and Clock Control", bit(d, 22)),
        ("MMX Technology", bit(d, 23)),
        ("Fast FP Save/Restore (FXSR)", bit(d, 24)),
        ("SSE", bit(d, 25)),
        ("SSE2", bit(d, 26)),
        ("Self-Snoop", bit(d, 27)),
        ("Multi-Threading (HTT)", bit(d, 28)),
        ("Thermal Monitor", bit(d, 29)),
        ("Pending Break Enable", bit(d, 31)),
        // Yaprak 1 ECX
        ("SSE3", bit(c, 0)),
        ("Carry-Less Multiplication (PCLMULQDQ)", bit(c, 1)),
        ("64-bit Debug Store", bit(c, 2)),
        ("MONITOR/MWAIT", bit(c, 3)),
        ("CPL Qualified Debug Store", bit(c, 4)),
        ("Virtual Machine Extensions (VT-x)", bit(c, 5)),
        ("Safer Mode Extensions", bit(c, 6)),
        ("Enhanced SpeedStep", bit(c, 7)),
        ("Thermal Monitor 2", bit(c, 8)),
        ("Supplemental SSE3 (SSSE3)", bit(c, 9)),
        ("L1 Context ID", bit(c, 10)),
        ("Silicon Debug Interface", bit(c, 11)),
        ("Fused Multiply Add (FMA3)", bit(c, 12)),
        ("CMPXCHG16B Instruction", bit(c, 13)),
        ("xTPR Update Control", bit(c, 14)),
        ("Perfmon and Debug Capability", bit(c, 15)),
        ("Process Context Identifiers (PCID)", bit(c, 17)),
        ("Direct Cache Access", bit(c, 18)),
        ("SSE4.1", bit(c, 19)),
        ("SSE4.2", bit(c, 20)),
        ("x2APIC", bit(c, 21)),
        ("MOVBE Instruction", bit(c, 22)),
        ("POPCNT Instruction", bit(c, 23)),
        ("TSC Deadline", bit(c, 24)),
        ("AES Cryptography Support", bit(c, 25)),
        ("XSAVE/XRSTOR/XSETBV/XGETBV Instructions", bit(c, 26)),
        ("XGETBV/XSETBV OS Enabled", bit(c, 27)),
        ("AVX Support", bit(c, 28)),
        ("Half-Precision Convert (F16C)", bit(c, 29)),
        ("RDRAND Instruction", bit(c, 30)),
        ("Hypervisor Present", bit(c, 31)),
        // Yaprak 0Dh alt yaprak 1
        ("XSAVEOPT Instruction", bit(r.d1a, 0)),
        ("XSAVEC Instruction", bit(r.d1a, 1)),
        ("XSAVES/XRSTORS Instructions", bit(r.d1a, 3)),
        // 8000_0001h EDX
        ("SYSCALL and SYSRET Instructions", bit(ed, 11)),
        ("Multi-Processing Capable", bit(ed, 19)),
        ("No Execute", bit(ed, 20)),
        ("MMX+ Extensions", bit(ed, 22)),
        ("Fast FP Save/Restore Optimizations", bit(ed, 25)),
        ("1 GB Large Page Support", bit(ed, 26)),
        ("RDTSCP Instruction", bit(ed, 27)),
        ("x86-64 Long Mode", bit(ed, 29)),
        ("3DNow! Technology Extensions", bit(ed, 30)),
        ("3DNow! Technology", bit(ed, 31)),
        // Yaprak 7 alt yaprak 0 EBX
        ("Read/Write FS/GS Base Instructions", bit(b7, 0)),
        ("Time-Stamp Counter Adjustment", bit(b7, 1)),
        ("Software Guard Extensions (SGX)", bit(b7, 2)),
        ("Bit Manipulation Instructions Set 1", bit(b7, 3)),
        ("Hardware Lock Elision (HLE)", bit(b7, 4)),
        ("Advanced Vector Extensions 2 (AVX2)", bit(b7, 5)),
        ("FPU Data Pointer updated only on x87 Exceptions", bit(b7, 6)),
        ("Supervisor Mode Execution Protection (SMEP)", bit(b7, 7)),
        ("Bit Manipulation Instructions Set 2", bit(b7, 8)),
        ("Enhanced REP MOVSB/STOSB", bit(b7, 9)),
        ("INVPCID Instruction", bit(b7, 10)),
        ("Restricted Transactional Memory (RTM)", bit(b7, 11)),
        ("Platform Quality of Service Monitoring (PQM)", bit(b7, 12)),
        ("Deprecated FPU CS and FPU DS", bit(b7, 13)),
        ("Memory Protection Extensions (MPX)", bit(b7, 14)),
        ("Platform Quality of Service Enforcement (PQE)", bit(b7, 15)),
        ("AVX-512 Foundation", bit(b7, 16)),
        ("AVX-512 Doubleword and Quadword Instructions", bit(b7, 17)),
        ("RDSEED Instruction", bit(b7, 18)),
        ("Multi-Precision Add Carry Instructions (ADX)", bit(b7, 19)),
        ("Supervisor Mode Access Prevention (SMAP)", bit(b7, 20)),
        ("AVX-512 Integer Fused Multiply-Add", bit(b7, 21)),
        ("PCOMMIT Instruction", bit(b7, 22)),
        ("CLFLUSHOPT Instruction", bit(b7, 23)),
        ("CLWB Instruction", bit(b7, 24)),
        ("Intel Processor Trace", bit(b7, 25)),
        ("AVX-512 Prefetch Instructions", bit(b7, 26)),
        ("AVX-512 Exponential and Reciprocal Instructions", bit(b7, 27)),
        ("AVX-512 Conflict Detection Instructions", bit(b7, 28)),
        ("Secure Hash Algorithm (SHA) Extensions", bit(b7, 29)),
        ("AVX-512 Byte and Word Instructions", bit(b7, 30)),
        ("AVX-512 Vector Length Extensions", bit(b7, 31)),
        // Yaprak 7 alt yaprak 0 ECX
        ("PREFETCHWT1 Instruction", bit(c7, 0)),
        ("AVX-512 Vector Bit Manipulation Instructions", bit(c7, 1)),
        ("User-Mode Instruction Prevention", bit(c7, 2)),
        ("Protection Keys for User-mode Pages", bit(c7, 3)),
        ("OS Enabled Protection Keys", bit(c7, 4)),
        ("Wait and Pause Enhancements (WAITPKG)", bit(c7, 5)),
        ("AVX-512 Vector Bit Manipulation Instructions 2", bit(c7, 6)),
        ("CET Shadow Stack", bit(c7, 7)),
        ("Galois Field New Instructions (GFNI)", bit(c7, 8)),
        ("Vector AES (VAES)", bit(c7, 9)),
        ("Vector Carry-Less Multiplication (VPCLMULQDQ)", bit(c7, 10)),
        ("AVX-512 Vector Neural Network Instructions", bit(c7, 11)),
        ("AVX-512 Bit Algorithms", bit(c7, 12)),
        ("Total Memory Encryption", bit(c7, 13)),
        ("AVX-512 Vector POPCNT (VPOPCNTD/VPOPCNTQ)", bit(c7, 14)),
        ("57-bit Linear Addresses, 5-level Paging", bit(c7, 16)),
        ("Read Processor ID (RDPID)", bit(c7, 22)),
        ("Key Locker", bit(c7, 23)),
        ("OS Bus-Lock Detection", bit(c7, 24)),
        ("Cache Line Demote", bit(c7, 25)),
        ("MOVDIRI: Direct Stores", bit(c7, 27)),
        ("MOVDIR64B: Direct Stores", bit(c7, 28)),
        ("ENQCMD: Enqueue Stores", bit(c7, 29)),
        ("SGX Launch Configuration", bit(c7, 30)),
        ("Protection Keys for Supervisor-Mode Pages", bit(c7, 31)),
        // Yaprak 7 alt yaprak 0 EDX
        ("AVX-512 4 x Vector Neural Network Instructions Word Variable Precision", bit(d7, 2)),
        ("AVX-512 4 x Fused Multiply Accumulation Packed Single Precision", bit(d7, 3)),
        ("Fast Short REP MOV", bit(d7, 4)),
        ("User Interrupts", bit(d7, 5)),
        ("AVX-512 VP2INTERSECT", bit(d7, 8)),
        ("MD_CLEAR Support", bit(d7, 10)),
        ("Restricted Transactional Memory (RTM) Always Abort", bit(d7, 11)),
        ("Restricted Transactional Memory (RTM) Force Abort", bit(d7, 13)),
        ("SERIALIZE Instruction", bit(d7, 14)),
        ("Hybrid Processor", bit(d7, 15)),
        ("TSX Suspend Load Address Tracking", bit(d7, 16)),
        ("Platform Configuration (PCONFIG)", bit(d7, 18)),
        ("Architectural LBRs", bit(d7, 19)),
        ("CET Indirect Branch Tracking", bit(d7, 20)),
        ("Advanced Matrix Extensions (AMX) bfloat16", bit(d7, 22)),
        ("AVX-512 FP16", bit(d7, 23)),
        ("Advanced Matrix Extensions (AMX) Tile Architecture", bit(d7, 24)),
        ("Advanced Matrix Extensions (AMX) 8-bit Integer", bit(d7, 25)),
        ("Indirect Branch Restricted Speculation (IBRS) / Predictor Barrier (IBPB)", bit(d7, 26)),
        ("Single Thread Indirect Branch Predictors (STIBP)", bit(d7, 27)),
        ("L1D_FLUSH Support", bit(d7, 28)),
        ("IA32_ARCH_CAPABILITIES MSR", bit(d7, 29)),
        ("IA32_CORE_CAPABILITIES MSR", bit(d7, 30)),
        ("Speculative Store Bypass Disable (SSBD)", bit(d7, 31)),
        // Yaprak 7 alt yaprak 1 EAX, EBX, EDX
        ("SHA512 Instructions", bit(a71, 0)),
        ("SM3 Instructions", bit(a71, 1)),
        ("SM4 Instructions", bit(a71, 2)),
        ("RAO-INT Instructions", bit(a71, 3)),
        ("AVX (VEX-encoded) Vector Neural Network Instructions", bit(a71, 4)),
        ("AVX-512 BFLOAT16 Instructions", bit(a71, 5)),
        ("Linear Address Space Separation", bit(a71, 6)),
        ("CMPccXADD Instructions", bit(a71, 7)),
        ("Fast Zero-Length MOVSB", bit(a71, 10)),
        ("Fast Short STOSB", bit(a71, 11)),
        ("Fast Short CMPSB, SCASB", bit(a71, 12)),
        ("Flexible Return and Event Delivery (FRED)", bit(a71, 17)),
        ("LKGS Instruction", bit(a71, 18)),
        ("WRMSRNS Instruction", bit(a71, 19)),
        ("Advanced Matrix Extensions (AMX) FP16", bit(a71, 21)),
        ("History Reset", bit(a71, 22)),
        ("AVX-IFMA Instructions", bit(a71, 23)),
        ("Linear Address Masking", bit(a71, 26)),
        ("RD/WR MSRLIST Instructions", bit(a71, 27)),
        ("Protected Processor Inventory Number (PPIN)", bit(b71, 0)),
        ("AVX-VNNI-INT8 Instructions", bit(d71, 4)),
        ("AVX-NE-CONVERT Instructions", bit(d71, 5)),
        ("AMX-COMPLEX Instructions", bit(d71, 8)),
        ("AVX-VNNI-INT16 Instructions", bit(d71, 10)),
        ("PREFETCHIT0/1 Instructions", bit(d71, 14)),
        ("CET Supervisor Shadow Stack", bit(d71, 18)),
        ("Advanced Vector Extensions 10 (AVX10)", bit(d71, 19)),
        ("Advanced Performance Extensions (APX) Foundation", bit(d71, 21)),
        // 8000_0001h ECX (çoğu AMD'ye özgü)
        ("LAHF/SAHF Long Mode Support", bit(ec, 0)),
        ("Core Multi-Processing Legacy Mode", bit(ec, 1)),
        ("Secure Virtual Machine (AMD-V)", bit(ec, 2)),
        ("Extended APIC Register Space", bit(ec, 3)),
        ("LOCK MOV CR0 Support", bit(ec, 4)),
        ("Advanced Bit Manipulation (LZCNT)", bit(ec, 5)),
        ("SSE4A Support", bit(ec, 6)),
        ("Misaligned SSE Mode", bit(ec, 7)),
        ("PREFETCH(W) Support", bit(ec, 8)),
        ("OS Visible Work-around Support", bit(ec, 9)),
        ("Instruction Based Sampling", bit(ec, 10)),
        ("XOP Instruction Support", bit(ec, 11)),
        ("SKINIT, STGI and DEV Support", bit(ec, 12)),
        ("Watchdog Timer Support", bit(ec, 13)),
        ("Lightweight Profiling Support", bit(ec, 15)),
        ("FMA4 Instruction Support", bit(ec, 16)),
        ("Translation Cache Extension", bit(ec, 17)),
        ("NodeId Support", bit(ec, 19)),
        ("Trailing Bit Manipulation", bit(ec, 21)),
        ("Topology Extensions", bit(ec, 22)),
        ("Core Performance Counter Extensions", bit(ec, 23)),
        ("NB Performance Counter Extensions", bit(ec, 24)),
        ("Data Breakpoint Extension", bit(ec, 26)),
        ("Performance Time-Stamp Counter", bit(ec, 27)),
        ("L2I / LLC Performance Counter Extensions", bit(ec, 28)),
        ("MWAITX/MONITORX Support", bit(ec, 29)),
        // 8000_0007h EDX, 8000_001Fh EAX
        ("Invariant TSC", bit(r.e7d, 8)),
        ("Secure Memory Encryption (SME)", bit(r.e1fa, 0)),
        ("Secure Encrypted Virtualization (SEV)", bit(r.e1fa, 1)),
        ("SEV Encrypted State (SEV-ES)", bit(r.e1fa, 3)),
        ("SEV Secure Nested Paging (SEV-SNP)", bit(r.e1fa, 4)),
    ]
}

/// AMD 8000_0006h TLB ilişkisellik kodu (APM cilt 3); bilinmeyen kod None.
fn amd_l2_assoc(code: u32) -> Option<String> {
    Some(match code {
        1 => "direct mapped".into(),
        2 => "2-way".into(),
        4 => "4-way".into(),
        5 => "6-way".into(),
        6 => "8-way".into(),
        8 => "16-way".into(),
        0xA => "32-way".into(),
        0xB => "48-way".into(),
        0xC => "64-way".into(),
        0xD => "96-way".into(),
        0xE => "128-way".into(),
        0xF => "fully associative".into(),
        _ => return None,
    })
}

/// AMD TLB tanımları (8000_0005h/8000_0006h). Intel bu yaprakların TLB alanlarını ayırmıştır (sıfır):
/// boş giriş sayısı gösterilmez.
pub fn amd_tlbs(r: &CpuidRegs) -> Vec<(String, String)> {
    // 8000_0005h ilişkisellik alanı doğrudan yol sayısıdır; FFh tam ilişkisel.
    let l1_assoc = |a: u32| {
        Some(match a {
            0xFF => "fully associative".to_owned(),
            1 => "direct mapped".to_owned(),
            a => format!("{a}-way"),
        })
    };
    let mut out = Vec::new();
    let mut push = |title: String, n: u32, assoc: Option<String>| {
        if n > 0 {
            out.push((title, assoc.map_or_else(|| format!("{n} entries"), |a| format!("{n} entries, {a}"))));
        }
    };
    // 8000_0005h: [31:24] DTLB ilişk., [23:16] DTLB giriş, [15:8] ITLB ilişk., [7:0] ITLB giriş. EBX 4K, EAX 2M/4M sayfa.
    for (reg, page) in [(r.e5b, "4K"), (r.e5a, "2M/4M")] {
        push(format!("L1 Instruction TLB ({page})"), reg & 0xFF, l1_assoc((reg >> 8) & 0xFF));
        push(format!("L1 Data TLB ({page})"), (reg >> 16) & 0xFF, l1_assoc(reg >> 24));
    }
    // 8000_0006h: [31:28] DTLB ilişk. kodu, [27:16] DTLB giriş, [15:12] ITLB ilişk. kodu, [11:0] ITLB giriş.
    for (reg, page) in [(r.e6b, "4K"), (r.e6a, "2M/4M")] {
        push(format!("L2 Instruction TLB ({page})"), reg & 0xFFF, amd_l2_assoc((reg >> 12) & 0xF));
        push(format!("L2 Data TLB ({page})"), (reg >> 16) & 0xFFF, amd_l2_assoc(reg >> 28));
    }
    out
}

/// AMD aile/model → (kod adı, üretim süreci). Yalnızca kesin bilinen masaüstü/mobil modeller;
/// tabloda olmayan model için None (tahmin yapılmaz). Kaynak: AMD revizyon kılavuzları ve ürün sayfaları.
pub fn amd_codename(family: u32, model: u32) -> Option<(&'static str, &'static str)> {
    Some(match (family, model) {
        (0x17, 0x08) => ("Pinnacle Ridge", "12 nm"),
        (0x17, 0x60) => ("Renoir", "7 nm"),
        (0x17, 0x71) => ("Matisse", "7 nm"),
        (0x19, 0x21) => ("Vermeer", "7 nm"),
        (0x19, 0x44) => ("Rembrandt", "6 nm"),
        (0x19, 0x50) => ("Cezanne", "7 nm"),
        (0x19, 0x61) => ("Raphael", "5 nm"),
        (0x19, 0x74) => ("Phoenix", "4 nm"),
        (0x1A, 0x44) => ("Granite Ridge", "4 nm"),
        _ => return None,
    })
}

/// Bir önbellek düzeyi: aynı özellikteki önbellekler `count` ile toplanır.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CacheGroup {
    pub level: u8,
    /// 0 birleşik, 1 komut, 2 veri, 3 iz.
    pub kind: u32,
    pub size: u32,
    /// 0xFF = tam ilişkisel.
    pub associativity: u8,
    pub line: u16,
    pub count: u32,
}

impl CacheGroup {
    pub fn title(&self) -> String {
        let k = match self.kind {
            1 => " Instruction",
            2 => " Data",
            3 => " Trace",
            _ => "",
        };
        format!("L{}{k} Cache", self.level)
    }

    pub fn describe(&self) -> String {
        let size =
            if self.size >= 1 << 20 && self.size.is_multiple_of(1 << 20) { format!("{} MB", self.size >> 20) } else { format!("{} KB", self.size >> 10) };
        let assoc = if self.associativity == 0xFF { "fully associative".to_owned() } else { format!("{}-way", self.associativity) };
        format!("{} x {size}, {assoc}, {}-byte line", self.count, self.line)
    }
}

/// `GetLogicalProcessorInformationEx(RelationCache)` çıktısı. CACHE_RELATIONSHIP (başlık sonrası):
/// Level(+8) Associativity(+9) LineSize(+10, u16) CacheSize(+12, u32) Type(+16, u32).
pub fn parse_caches(buf: &[u8]) -> Vec<CacheGroup> {
    const CACHE: u32 = 2;
    let mut groups: Vec<CacheGroup> = Vec::new();
    let mut i = 0usize;
    while i + 8 <= buf.len() {
        let rel = u32::from_le_bytes(buf[i..i + 4].try_into().unwrap());
        let size = u32::from_le_bytes(buf[i + 4..i + 8].try_into().unwrap()) as usize;
        if size < 8 || i + size > buf.len() {
            break;
        }
        let r = &buf[i..i + size];
        if rel == CACHE && r.len() >= 20 {
            let g = CacheGroup {
                level: r[8],
                associativity: r[9],
                line: u16::from_le_bytes([r[10], r[11]]),
                size: u32::from_le_bytes(r[12..16].try_into().unwrap()),
                kind: u32::from_le_bytes(r[16..20].try_into().unwrap()),
                count: 1,
            };
            match groups.iter_mut().find(|x| (x.level, x.kind, x.size, x.associativity, x.line) == (g.level, g.kind, g.size, g.associativity, g.line)) {
                Some(x) => x.count += 1,
                None => groups.push(g),
            }
        }
        i += size;
    }
    // L1 veri önce, sonra komut; ardından L2, L3.
    groups.sort_by_key(|g| {
        (
            g.level,
            match g.kind {
                2 => 0,
                1 => 1,
                k => 2 + k,
            },
        )
    });
    groups
}

#[cfg(windows)]
pub fn read_caches() -> Result<Vec<CacheGroup>, String> {
    use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationCache};
    // SAFETY: read_topology ile aynı iki aşamalı çağrı.
    unsafe {
        let mut len = 0u32;
        let _ = GetLogicalProcessorInformationEx(RelationCache, None, &mut len);
        if len == 0 {
            return Err("GetLogicalProcessorInformationEx(RelationCache) boyut döndürmedi".into());
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        GetLogicalProcessorInformationEx(RelationCache, Some(buf.as_mut_ptr().cast()), &mut len)
            .map_err(|e| format!("GetLogicalProcessorInformationEx: {e}"))?;
        Ok(parse_caches(std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), len as usize)))
    }
}

/// `GetLogicalProcessorInformationEx(RelationAll)` çıktısını ayrıştırır.
///
/// Kayıt düzeni: Relationship(u32) Size(u32) + birleşim. PROCESSOR_RELATIONSHIP:
/// Flags(+8) EfficiencyClass(+9) Reserved[20] GroupCount(+30, u16) GroupMask(+32, her biri 16 bayt).
pub fn parse_topology(buf: &[u8]) -> Topology {
    const CORE: u32 = 0;
    const PACKAGE: u32 = 3;
    let mut t = Topology::default();
    let mut classes: std::collections::BTreeMap<u8, u32> = Default::default();
    let mut i = 0usize;
    while i + 8 <= buf.len() {
        let rel = u32::from_le_bytes(buf[i..i + 4].try_into().unwrap());
        let size = u32::from_le_bytes(buf[i + 4..i + 8].try_into().unwrap()) as usize;
        if size < 8 || i + size > buf.len() {
            break;
        }
        let rec = &buf[i..i + size];
        match rel {
            CORE if rec.len() >= 32 => {
                t.cores += 1;
                *classes.entry(rec[9]).or_default() += 1;
                let groups = u16::from_le_bytes([rec[30], rec[31]]) as usize;
                for g in 0..groups {
                    let o = 32 + g * 16;
                    if let Some(m) = rec.get(o..o + 8) {
                        t.threads += u64::from_le_bytes(m.try_into().unwrap()).count_ones();
                    }
                }
            }
            PACKAGE => t.packages += 1,
            _ => {}
        }
        i += size;
    }
    t.cores_by_efficiency_class = classes.into_iter().rev().collect();
    t
}

#[cfg(windows)]
pub fn read_topology() -> Result<Topology, String> {
    use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationAll};
    // SAFETY: önce gereken boyut alınır, ardından o boyutta hizalı tampon verilir.
    unsafe {
        let mut len = 0u32;
        let _ = GetLogicalProcessorInformationEx(RelationAll, None, &mut len);
        if len == 0 {
            return Err("GetLogicalProcessorInformationEx boyut döndürmedi".into());
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        GetLogicalProcessorInformationEx(RelationAll, Some(buf.as_mut_ptr().cast()), &mut len).map_err(|e| format!("GetLogicalProcessorInformationEx: {e}"))?;
        let bytes = std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), len as usize);
        Ok(parse_topology(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ozellik_bayraklari_bit_konumlari() {
        let r = CpuidRegs { l1d: 1 << 23, l7b: (1 << 5) | (1 << 16), l71a: 1 << 5, e1c: 1 << 6, e1d: 1 << 31, ..Default::default() };
        let f: std::collections::HashMap<_, _> = flags(&r).into_iter().collect();
        assert!(f["MMX Technology"] && f["Advanced Vector Extensions 2 (AVX2)"] && f["AVX-512 Foundation"]);
        assert!(f["AVX-512 BFLOAT16 Instructions"] && f["SSE4A Support"] && f["3DNow! Technology"]);
        assert!(!f["SSE"] && !f["Software Guard Extensions (SGX)"]);
        let names: Vec<_> = flags(&r).into_iter().map(|(n, _)| n).collect();
        let unique: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "bayrak adları tekil olmalı");
    }

    #[test]
    fn amd_tlb_cozumu() {
        // Örnek yazmaç değerleri: L1 ITLB 64 / DTLB 72 tam ilişkisel (4K); L2 ITLB 512 kod 6 (8-way), DTLB 3072 kod 7 (tabloda yok).
        let r = CpuidRegs { e5b: 0xFF48_FF40, e6b: 0x7C00_6200, ..Default::default() };
        let t = amd_tlbs(&r);
        assert_eq!(t[0], ("L1 Instruction TLB (4K)".into(), "64 entries, fully associative".into()));
        assert_eq!(t[1], ("L1 Data TLB (4K)".into(), "72 entries, fully associative".into()));
        assert_eq!(t[2], ("L2 Instruction TLB (4K)".into(), "512 entries, 8-way".into()));
        assert_eq!(t[3], ("L2 Data TLB (4K)".into(), "3072 entries".into()), "bilinmeyen ilişkisellik kodu yazılmaz");
        assert!(amd_tlbs(&CpuidRegs::default()).is_empty(), "Intel'de (sıfır) satır yok");
    }

    fn core_rec(eff: u8, mask: u64) -> Vec<u8> {
        let mut r = vec![0u8; 48];
        r[4..8].copy_from_slice(&48u32.to_le_bytes());
        r[9] = eff;
        r[30..32].copy_from_slice(&1u16.to_le_bytes());
        r[32..40].copy_from_slice(&mask.to_le_bytes());
        r
    }

    #[test]
    fn hybrid_topology_counts() {
        let mut b = Vec::new();
        b.extend(core_rec(1, 0b11)); // P çekirdeği, 2 iş parçacığı
        b.extend(core_rec(1, 0b1100));
        b.extend(core_rec(0, 0b1_0000)); // E çekirdeği, 1 iş parçacığı
        let mut pkg = vec![0u8; 48];
        pkg[0..4].copy_from_slice(&3u32.to_le_bytes());
        pkg[4..8].copy_from_slice(&48u32.to_le_bytes());
        b.extend(pkg);
        let t = parse_topology(&b);
        assert_eq!(t, Topology { packages: 1, cores: 3, threads: 5, cores_by_efficiency_class: vec![(1, 2), (0, 1)] });
    }

    fn cache_rec(level: u8, kind: u32, size: u32) -> Vec<u8> {
        let mut r = vec![0u8; 48];
        r[0..4].copy_from_slice(&2u32.to_le_bytes());
        r[4..8].copy_from_slice(&48u32.to_le_bytes());
        r[8] = level;
        r[9] = 8;
        r[10..12].copy_from_slice(&64u16.to_le_bytes());
        r[12..16].copy_from_slice(&size.to_le_bytes());
        r[16..20].copy_from_slice(&kind.to_le_bytes());
        r
    }

    #[test]
    fn caches_group_and_sort() {
        let mut b = Vec::new();
        b.extend(cache_rec(3, 0, 96 << 20));
        for _ in 0..2 {
            b.extend(cache_rec(1, 1, 32 << 10));
            b.extend(cache_rec(1, 2, 32 << 10));
        }
        let g = parse_caches(&b);
        assert_eq!(g.iter().map(CacheGroup::title).collect::<Vec<_>>(), ["L1 Data Cache", "L1 Instruction Cache", "L3 Cache"]);
        assert_eq!(g[0].describe(), "2 x 32 KB, 8-way, 64-byte line");
        assert_eq!(g[2].describe(), "1 x 96 MB, 8-way, 64-byte line");
    }

    #[test]
    fn cpuid_reads_vendor() {
        let id = read_cpuid();
        if cfg!(target_arch = "x86_64") {
            assert!(!id.vendor.is_empty());
        }
    }
}
