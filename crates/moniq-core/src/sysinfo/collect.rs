//! Bilgi ağacının Windows'ta kurulması. Her kategori bağımsızdır: biri okunamazsa diğerleri sürer.

use super::win::{self, DevNode};
use super::{chassis_name, ecc_name, edid, form_factor_name, gpu_codename, issue, microcode_revision, pci_ids, pcie_speed, slot_width, spd, yes_no};
use crate::detect::{bytes_to_text, cpu, gpu, smbios, storage};
use moniq_model::{DetectionIssue, InfoNode};
use std::collections::HashMap;

const NT_CURRENT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

pub fn run() -> (InfoNode, Vec<DetectionIssue>) {
    let mut issues = Vec::new();
    let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Computer".into());
    let mut root = InfoNode::new("computer", host.clone(), "computer");

    let table = match smbios::read_raw_table() {
        Ok(raw) => smbios::Table::from_rsmb(&raw).or_else(|| {
            issue(&mut issues, "smbios", "SMBIOS tablosu ayrıştırılamadı");
            None
        }),
        Err(e) => {
            issue(&mut issues, "smbios", e);
            None
        }
    };
    let structs = table.as_ref().map(|t| t.structures()).unwrap_or_default();

    let nodes = match win::devnodes() {
        Ok(n) => n,
        Err(e) => {
            issue(&mut issues, "cfgmgr32", e);
            Vec::new()
        }
    };

    computer_sections(&mut root, &host, &structs);
    root.children.push(processors(&structs, &mut issues));
    root.children.push(motherboard(&structs, table.as_ref()));
    root.children.push(memory(&structs, &mut issues));
    root.children.push(bus(&nodes));
    root.children.push(video(&nodes, &mut issues));
    root.children.push(monitors(&nodes));
    root.children.push(drives(&mut issues));
    root.children.push(audio(&nodes));
    root.children.push(network(&nodes, &mut issues));
    root.children.push(ports(&nodes));
    if let Some(b) = battery() {
        root.children.push(b);
    }
    for cat in &mut root.children {
        let id = cat.id.clone();
        cat.scope_ids(&id);
    }
    (root, issues)
}

fn computer_sections(root: &mut InfoNode, host: &str, structs: &[smbios::Structure]) {
    let system = structs.iter().find(|s| s.kind == 1);
    let c = root.section("Computer");
    c.row("Computer Name", host);
    if let Some(s) = system {
        let brand = [s.string(4), s.string(5)].into_iter().flatten().collect::<Vec<_>>().join(" ");
        c.row("Computer Brand Name", brand);
    }

    let os = root.section("Operating System");
    let build: Option<u32> = win::hklm_string(NT_CURRENT, "CurrentBuild").and_then(|b| b.parse().ok());
    if let Some(mut name) = win::hklm_string(NT_CURRENT, "ProductName") {
        // Windows 11 kayıt defterinde hâlâ "Windows 10" adını taşır; yapı 22000 ve üstü Windows 11'dir.
        if build.is_some_and(|b| b >= 22000) {
            name = name.replace("Windows 10", "Windows 11");
        }
        os.row("Name", name);
    }
    os.row("Version", win::hklm_string(NT_CURRENT, "DisplayVersion").or_else(|| win::hklm_string(NT_CURRENT, "ReleaseId")).unwrap_or_default());
    if let Some(b) = build {
        let ubr = win::hklm_dword(NT_CURRENT, "UBR").map(|u| format!(".{u}")).unwrap_or_default();
        os.row("Build", format!("{b}{ubr}"));
    }
    os.row("Architecture", std::env::consts::ARCH.replace("x86_64", "x64"));
    os.row("Boot Mode", win::firmware_type().unwrap_or_default());
    if let Some(v) = win::hklm_dword(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State", "UEFISecureBootEnabled") {
        os.row("Secure Boot", if v == 1 { "Enabled" } else { "Disabled" });
    }
}

fn processors(structs: &[smbios::Structure], issues: &mut Vec<DetectionIssue>) -> InfoNode {
    let mut cat = InfoNode::new("cpu", "Central Processor(s)", "category:cpu");
    let id = cpu::read_cpuid();
    let topo = cpu::read_topology().map_err(|e| issue(issues, "cpu-topology", e)).ok();
    let caches = cpu::read_caches().map_err(|e| issue(issues, "cpu-cache", e)).ok().unwrap_or_default();
    let regs = cpu::read_regs();
    let flags = cpu::flags(&regs);
    let tlbs = if id.vendor == "AuthenticAMD" { cpu::amd_tlbs(&regs) } else { Vec::new() };
    let sockets: Vec<_> = structs.iter().filter(|s| s.kind == 4 && s.byte(0x18).is_some_and(|st| st & 0x40 != 0)).collect();
    let packages = topo.as_ref().map_or(1, |t| t.packages.max(1));
    let reg = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";

    for p in 0..packages {
        let name = if id.brand.is_empty() { format!("Processor #{p}") } else { id.brand.clone() };
        let mut n = InfoNode::new(format!("cpu/{p}"), name.clone(), "cpu");
        let g = n.section("General Information");
        g.row("Processor Name", name)
            .row("Vendor", id.vendor.clone())
            .row("CPUID Family / Model / Stepping", format!("{:X}h / {:X}h / {:X}h", id.family, id.model, id.stepping))
            .row("CPU ID", format!("{:08X}", regs.l1a));
        if regs.e1a != 0 {
            g.row("Extended CPUID", format!("{:08X}", regs.e1a));
        }
        if let Some((code, process)) = (id.vendor == "AuthenticAMD").then(|| cpu::amd_codename(id.family, id.model)).flatten() {
            g.row("Code Name", code).row("Technology", process);
        }
        if let Some(socket) = sockets.get(p as usize).and_then(|s| s.string(0x04)).filter(|s| !s.is_empty()) {
            g.row("Platform", socket);
        }
        if let Some(rev) = win::hklm_binary(reg, "Update Revision").as_deref().and_then(microcode_revision) {
            g.row("Microcode Update Revision", format!("{rev:X}h"));
        }
        if let Some(t) = &topo {
            g.row("Number of Cores", (t.cores / packages).to_string()).row("Number of Logical Processors", (t.threads / packages).to_string());
            if id.hybrid && t.cores_by_efficiency_class.len() > 1 {
                let parts: Vec<String> =
                    t.cores_by_efficiency_class.iter().enumerate().map(|(i, (_, c))| format!("{c} {}", if i == 0 { "P" } else { "E" })).collect();
                g.row("Core Types", parts.join(" + "));
            }
        }
        if let Some(mhz) = win::hklm_dword(reg, "~MHz") {
            g.row("Reported Speed (Windows)", format!("{mhz} MHz"));
        }
        if let Some(s) = sockets.get(p as usize) {
            let sm = n.section("SMBIOS Processor Information");
            sm.row("Socket Designation", s.string(0x04).unwrap_or_default()).row("Manufacturer", s.string(0x07).unwrap_or_default());
            if let Some(v) = s.word(0x12).filter(|&v| v > 0) {
                sm.row("External Clock", format!("{v} MHz"));
            }
            if let Some(v) = s.word(0x14).filter(|&v| v > 0) {
                sm.row("Max Speed", format!("{v} MHz"));
            }
            if let Some(v) = s.word(0x16).filter(|&v| v > 0) {
                sm.row("Current Speed", format!("{v} MHz"));
            }
            if let Some(v) = s.byte(0x23).filter(|&v| v > 0 && v != 0xFF) {
                sm.row("Core Count", v.to_string());
            }
            if let Some(v) = s.byte(0x25).filter(|&v| v > 0 && v != 0xFF) {
                sm.row("Thread Count", v.to_string());
            }
        }
        // Çalışma noktaları: SMBIOS tip 4'ün taban (Current Speed) ve azami (Max Speed) hızı ile dış saat (veri yolu).
        if let Some(s) = sockets.get(p as usize) {
            let bus = s.word(0x12).filter(|&v| v > 0).map(f64::from);
            let point = |mhz: u16| match bus {
                Some(b) => format!("{mhz} MHz = {:.2} x {b:.1} MHz", f64::from(mhz) / b),
                None => format!("{mhz} MHz"),
            };
            let op = n.section("Operating Points");
            if let Some(v) = s.word(0x16).filter(|&v| v > 0) {
                op.row("CPU Base (SMBIOS)", point(v));
            }
            if let Some(v) = s.word(0x14).filter(|&v| v > 0) {
                op.row("CPU Boost Max (SMBIOS)", point(v));
            }
        }
        let c = n.section("Cache and TLB");
        for g in &caches {
            // Önbellekler tüm paketler için birlikte gelir; tek paketli sistemde doğrudan bu işlemcinindir.
            let count = if packages > 1 { g.count / packages } else { g.count };
            c.row(&g.title(), cpu::CacheGroup { count, ..g.clone() }.describe());
        }
        for (k, v) in &tlbs {
            c.row(k, v.clone());
        }
        let f = n.section("Feature Flags");
        for (name, on) in &flags {
            f.row(name, if *on { "Present" } else { "Not Present" });
        }
        if id.vendor == "AuthenticAMD" {
            // Bu değerler SMU güç tablosunda ya da MSR'lerdedir; çekirdek sürücüsü olmadan okunamaz. Uydurulmaz.
            let na = n.section("Not Available");
            for k in [
                "Thermal Design Power (TDP) / PPT / TDC / EDC Limits",
                "Max. Junction Temperature (Tj,max) / HTC Limit",
                "PBO Scalar / Precision Boost Limit",
                "SMU Firmware Revision",
                "Core Performance Ranking (CPPC)",
                "cLDO VDDP / VDDG",
                "Minimum CPU Clock",
            ] {
                na.row(k, "okunamıyor: SMU/MSR erişimi gerekir (çekirdek sürücüsü)");
            }
        }
        cat.children.push(n);
    }
    cat
}

fn motherboard(structs: &[smbios::Structure], table: Option<&smbios::Table>) -> InfoNode {
    let first = |k: u8| structs.iter().find(|s| s.kind == k);
    let board = first(2);
    let label = board.map(|b| [b.string(4), b.string(5)].into_iter().flatten().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty());
    let mut cat = InfoNode::new("motherboard", "Motherboard", "category:motherboard");
    let mut n = InfoNode::new("motherboard/0", label.unwrap_or_else(|| "Motherboard".into()), "motherboard");

    if let Some(b) = board {
        n.section("Mainboard")
            .row("Manufacturer", b.string(4).unwrap_or_default())
            .row("Model", b.string(5).unwrap_or_default())
            .row("Version", b.string(6).unwrap_or_default())
            .row("Serial Number", b.string(7).unwrap_or_default());
    }
    if let Some(s) = first(1) {
        n.section("System")
            .row("Manufacturer", s.string(4).unwrap_or_default())
            .row("Product", s.string(5).unwrap_or_default())
            .row("Version", s.string(6).unwrap_or_default())
            .row("SKU", s.string(0x19).unwrap_or_default())
            .row("Family", s.string(0x1A).unwrap_or_default());
    }
    if let Some(b) = first(0) {
        let bios = n.section("BIOS");
        bios.row("Vendor", b.string(4).unwrap_or_default())
            .row("Version", b.string(5).unwrap_or_default())
            .row("Release Date", b.string(8).unwrap_or_default());
        match b.byte(0x09) {
            Some(0xFF) => {
                if let Some(ext) = b.word(0x18) {
                    let unit = if ext & 0xC000 == 0x4000 { "GB" } else { "MB" };
                    bios.row("ROM Size", format!("{} {unit}", ext & 0x3FFF));
                }
            }
            Some(v) => {
                bios.row("ROM Size", format!("{} KB", (u32::from(v) + 1) * 64));
            }
            None => {}
        }
        if let Some(x) = b.byte(0x13) {
            bios.row("UEFI Support", yes_no(x & 0x08 != 0));
        }
        if let (Some(ma), Some(mi)) = (b.byte(0x14), b.byte(0x15))
            && ma != 0xFF
        {
            bios.row("BIOS Revision", format!("{ma}.{mi}"));
        }
        bios.row("Boot Mode", win::firmware_type().unwrap_or_default());
    }
    if let Some(t) = table {
        n.section("SMBIOS").row("SMBIOS Version", format!("{}.{}", t.major, t.minor)).row("Structure Count", structs.len().to_string());
    }
    if let Some(c) = first(3) {
        let ch = n.section("Chassis");
        ch.row("Manufacturer", c.string(4).unwrap_or_default());
        if let Some(t) = c.byte(5) {
            ch.row("Type", chassis_name(t));
        }
    }
    let slots: Vec<_> = structs.iter().filter(|s| s.kind == 9).collect();
    if !slots.is_empty() {
        let sec = n.section("System Slots");
        for s in slots {
            let name = s.string(4).unwrap_or_else(|| format!("Slot {:04X}", s.handle));
            let usage = match s.byte(7) {
                Some(3) => "Available",
                Some(4) => "In Use",
                Some(5) => "Unavailable",
                _ => "Unknown",
            };
            let width = s.byte(6).and_then(slot_width).map(|w| format!(", {w}")).unwrap_or_default();
            sec.row(&name, format!("{usage}{width}"));
        }
    }
    tpm_section(&mut n);
    cat.children.push(n);
    cat
}

fn tpm_section(n: &mut InfoNode) {
    let s = n.section("TPM");
    match win::tpm() {
        Ok(t) => {
            s.row(
                "TPM Version",
                match t.version {
                    1 => "1.2".to_owned(),
                    2 => "2.0".to_owned(),
                    v => format!("Bilinmeyen ({v})"),
                },
            );
            // tbs.h TPM_IFTYPE_* değerleri.
            s.row(
                "Interface",
                match t.interface {
                    1 => "TIS (TPM 1.2)".to_owned(),
                    2 => "TrustZone".to_owned(),
                    3 => "Hardware (TIS/CRB)".to_owned(),
                    4 => "Emulator".to_owned(),
                    5 => "SPB".to_owned(),
                    v => format!("Bilinmeyen ({v})"),
                },
            );
            match (t.props, t.props_error) {
                (Some(p), _) => {
                    s.row("Manufacturer", p.manufacturer).row("Vendor String", p.vendor).row("Firmware Version", p.firmware);
                }
                (None, Some(e)) => {
                    s.row("Manufacturer", format!("Okunamadı: {e}"));
                }
                (None, None) => {}
            }
        }
        Err(e) => {
            s.row("TPM", e);
        }
    }
}

fn memory(structs: &[smbios::Structure], issues: &mut Vec<DetectionIssue>) -> InfoNode {
    let mut cat = InfoNode::new("memory", "Memory", "category:memory");
    // SPD, LHM köprüsü üzerinden SMBus'tan okunur (yönetici + PawnIO; ilk okumadan sonra önbellekten); okunamazsa neden yazılır.
    let (mut spd, spd_error) = match crate::providers::lhm_bridge::read_spd_cached() {
        Ok(m) => (m, None),
        Err(e) => {
            issue(issues, "spd", e.clone());
            (Vec::new(), Some(e))
        }
    };
    let arrays: Vec<_> = structs.iter().filter(|s| s.kind == 16 && s.byte(5) == Some(3)).collect(); // 3 = System Memory
    let modules: Vec<_> = structs.iter().filter(|s| s.kind == 17 && smbios::memory_size_mb(s).is_some()).collect();
    let total_mb: u64 = modules.iter().filter_map(|m| smbios::memory_size_mb(m)).sum();
    let g = cat.section("General Information");
    if total_mb > 0 {
        g.row("Total Memory Size (SMBIOS)", mb_text(total_mb));
    }
    let slots: u32 = arrays.iter().filter_map(|a| a.word(0x0D)).map(u32::from).sum();
    if slots > 0 {
        g.row("Slots Used / Total", format!("{} / {slots}", modules.len()));
    }
    for a in &arrays {
        let kb = match a.dword(0x07) {
            Some(0x8000_0000) => a.qword(0x0F).map(|b| b / 1024),
            Some(v) => Some(u64::from(v)),
            None => None,
        };
        if let Some(kb) = kb.filter(|&k| k > 0) {
            g.row("Maximum Capacity", mb_text(kb / 1024));
        }
        if let Some(e) = a.byte(6).and_then(ecc_name) {
            g.row("Error Correction", e);
        }
    }
    if let Some(t) = modules.first().and_then(|m| m.byte(0x12)).and_then(smbios::memory_type_name) {
        g.row("Memory Type", t);
    }

    let modules_count = modules.len();
    for m in modules {
        let locator = m.string(0x10).or_else(|| m.string(0x11)).unwrap_or_else(|| format!("Handle {:04X}", m.handle));
        let size = smbios::memory_size_mb(m).unwrap_or(0);
        let mtype = m.byte(0x12).and_then(smbios::memory_type_name);
        let part = m.string(0x1A);
        let label =
            [Some(format!("{locator}:")), Some(mb_text(size)), mtype.map(str::to_owned), part.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let mut n = InfoNode::new(format!("memory/{}", crate::identity::slug(&locator)), label, "memory-module");
        let s = n.section("Module");
        s.row("Device Locator", m.string(0x10).unwrap_or_default())
            .row("Bank Locator", m.string(0x11).unwrap_or_default())
            .row("Size", mb_text(size))
            .row("Memory Type", mtype.unwrap_or_default())
            .row("Form Factor", m.byte(0x0E).and_then(form_factor_name).unwrap_or_default())
            .row("Manufacturer", m.string(0x17).unwrap_or_default())
            .row("Part Number", part.clone().unwrap_or_default())
            .row("Serial Number", m.string(0x18).unwrap_or_default());
        if let Some(r) = m.byte(0x1B).map(|a| a & 0x0F).filter(|&r| r > 0) {
            s.row("Ranks", r.to_string());
        }
        if let (Some(d), Some(t)) = (m.word(0x0A).filter(|&v| v != 0xFFFF && v > 0), m.word(0x08).filter(|&v| v != 0xFFFF && v > 0)) {
            s.row("Data / Total Width", format!("{d} / {t} bit"));
        }
        let sp = n.section("Speed and Voltage");
        if let Some(v) = m.word(0x15).filter(|&v| v > 0 && v != 0xFFFF) {
            sp.row("Maximum Speed", format!("{v} MT/s"));
        }
        if let Some(v) = m.word(0x20).filter(|&v| v > 0 && v != 0xFFFF) {
            sp.row("Configured Speed", format!("{v} MT/s"));
        }
        for (key, off) in [("Minimum Voltage", 0x22), ("Maximum Voltage", 0x24), ("Configured Voltage", 0x26)] {
            if let Some(mv) = m.word(off).filter(|&v| v > 0) {
                sp.row(key, format!("{:.3} V", f64::from(mv) / 1000.0));
            }
        }
        // SPD eşleştirme: parça numarası aynı olan modül; tek DIMM ve tek SPD varsa doğrudan.
        let pos = spd
            .iter()
            .position(|d| d.bytes().is_some_and(|b| part.as_deref().is_some_and(|p| spd_part(&b).as_deref() == Some(p.trim()))))
            .or_else(|| (modules_count == 1 && spd.len() == 1).then_some(0));
        match pos.map(|i| spd.remove(i)) {
            Some(d) => add_spd(&mut n, &d, issues),
            None => {
                let why = spd_error.clone().unwrap_or_else(|| "bu yuvaya karşılık gelen SPD EEPROM'u SMBus'ta bulunamadı".into());
                n.section("SPD").row("SPD", format!("Okunamadı: {why}"));
            }
        }
        cat.children.push(n);
    }
    // SMBIOS'ta karşılığı bulunmayan SPD aygıtları ayrı düğüm olarak gösterilir.
    for d in spd {
        let mut n = InfoNode::new(format!("spd/{}-{:02x}", d.bus, d.address), format!("SPD @ SMBus {} / 0x{:02X}", d.bus, d.address), "memory-module");
        add_spd(&mut n, &d, issues);
        cat.children.push(n);
    }
    cat
}

fn spd_part(b: &[u8]) -> Option<String> {
    let range = match b.get(2)? {
        0x12 => 521..551,
        0x0C => 329..349,
        _ => return None,
    };
    let s: String = b.get(range)?.iter().map(|&c| if (0x20..0x7F).contains(&c) { c as char } else { ' ' }).collect();
    Some(s.trim().to_owned())
}

fn add_spd(n: &mut InfoNode, d: &crate::providers::lhm_bridge::SpdDump, issues: &mut Vec<DetectionIssue>) {
    let result = d
        .bytes()
        .ok_or_else(|| "köprüden gelen SPD verisi çözülemedi".to_owned())
        .and_then(|b| spd::describe(n, &b, d.module_manufacturer.as_deref(), d.dram_manufacturer.as_deref()));
    if let Err(e) = result {
        issue(issues, "spd", format!("SMBus {} / 0x{:02X}: {e}", d.bus, d.address));
        n.section("SPD").row("SPD", format!("Okunamadı: {e}"));
    }
}

fn mb_text(mb: u64) -> String {
    if mb >= 1024 && mb.is_multiple_of(1024) { format!("{} GB", mb / 1024) } else { format!("{mb} MB") }
}

/// Genel bilgi + PCIe + sürücü bölümleri: PCI, görüntü, ses, ağ ve USB aygıtlarında ortak.
fn device_node(d: &DevNode, kind: &str) -> InfoNode {
    let label = if d.id.starts_with("USB\\") { d.bus_name.clone().unwrap_or_else(|| d.name.clone()) } else { d.name.clone() };
    let mut n = InfoNode::new(format!("dev/{}", d.id), label, kind);
    let g = n.section("General Information");
    g.row("Device Name", d.name.clone());
    if let Some(b) = d.bus_name.as_ref().filter(|b| **b != d.name) {
        g.row("Bus Reported Name", b.clone());
    }
    g.row("Device Class", d.class.clone().unwrap_or_default()).row("Manufacturer", d.manufacturer.clone().unwrap_or_default());
    if let Some((a, b, c)) = d.pci.class {
        g.row("PCI Class Code", format!("{a:02X}-{b:02X}-{c:02X}"));
    }
    if let (Some(bus), Some(addr)) = (d.bus, d.address) {
        g.row("Bus / Device / Function", format!("{bus} / {} / {}", addr >> 16, addr & 0xFFFF));
    }
    g.row("Hardware ID", d.hardware_id.clone().unwrap_or_default()).row("Instance ID", d.id.clone());

    let p = &d.pci;
    if p.max_width.is_some() || p.max_speed.is_some() {
        let e = n.section("PCI Express");
        let fmt = |w: Option<u32>, s: Option<u32>| match (w, s.and_then(pcie_speed)) {
            (Some(w), Some(s)) => format!("x{w} {s}"),
            (Some(w), None) => format!("x{w}"),
            (None, Some(s)) => s.to_owned(),
            _ => String::new(),
        };
        e.row("Maximum Link", fmt(p.max_width, p.max_speed)).row("Current Link", fmt(p.cur_width, p.cur_speed));
    }
    n.section("Driver Information")
        .row("Driver Provider", d.driver_provider.clone().unwrap_or_default())
        .row("Driver Version", d.driver_version.clone().unwrap_or_default())
        .row("Driver Date", d.driver_date.clone().unwrap_or_default())
        .row("INF File", d.driver_inf.clone().unwrap_or_default())
        .row("Service", d.service.clone().unwrap_or_default());
    n
}

/// `parent_of` ilişkisiyle `keep` süzgecinden geçen düğümlerden ağaç kurar.
fn tree(nodes: &[DevNode], keep: impl Fn(&DevNode) -> bool, kind: &str, roots: impl Fn(&DevNode) -> bool) -> Vec<InfoNode> {
    let kept: Vec<&DevNode> = nodes.iter().filter(|d| keep(d)).collect();
    let mut by_parent: HashMap<&str, Vec<&DevNode>> = HashMap::new();
    for d in &kept {
        if let Some(p) = &d.parent {
            by_parent.entry(p.as_str()).or_default().push(d);
        }
    }
    fn build(d: &DevNode, by_parent: &HashMap<&str, Vec<&DevNode>>, kind: &str, depth: u32) -> InfoNode {
        let mut n = device_node(d, kind);
        if depth < 16
            && let Some(kids) = by_parent.get(d.id.as_str())
        {
            let mut kids = kids.clone();
            kids.sort_by_key(|k| (k.bus, k.address, k.name.clone()));
            n.children = kids.into_iter().map(|k| build(k, by_parent, kind, depth + 1)).collect();
        }
        n
    }
    let mut top: Vec<&DevNode> = kept.iter().copied().filter(|d| roots(d)).collect();
    top.sort_by_key(|k| (k.bus, k.address, k.name.clone()));
    top.into_iter().map(|d| build(d, &by_parent, kind, 0)).collect()
}

fn bus(nodes: &[DevNode]) -> InfoNode {
    let mut cat = InfoNode::new("bus", "Bus", "category:bus");
    let is_pci = |d: &DevNode| d.id.starts_with("PCI\\");
    let pci_ids_set: std::collections::HashSet<&str> = nodes.iter().filter(|d| is_pci(d)).map(|d| d.id.as_str()).collect();
    let mut pci = InfoNode::new("bus/pci", "PCI Bus", "bus");
    pci.children = tree(nodes, is_pci, "pci", |d| d.parent.as_deref().is_none_or(|p| !pci_ids_set.contains(p)));
    pci.section("General Information").row("Device Count", pci_ids_set.len().to_string());
    cat.children.push(pci);
    cat
}

fn video(nodes: &[DevNode], issues: &mut Vec<DetectionIssue>) -> InfoNode {
    let mut cat = InfoNode::new("video", "Video Adapter", "category:video");
    let dxgi = gpu::enumerate().map_err(|e| issue(issues, "gpu-dxgi", e)).unwrap_or_default();
    let displays: Vec<&DevNode> = nodes.iter().filter(|d| d.is("Display")).collect();
    let has_nvidia = displays.iter().any(|d| d.hardware_id.as_deref().and_then(pci_ids).is_some_and(|(v, _)| v == 0x10DE));
    let nvml = if has_nvidia { Some(crate::providers::gpu_nvml::static_info()) } else { None };
    let has_amd = displays.iter().any(|d| d.hardware_id.as_deref().and_then(pci_ids).is_some_and(|(v, _)| v == 0x1002));
    let adl = if has_amd { Some(super::adl::read()) } else { None };
    for d in displays {
        let mut n = device_node(d, "gpu");
        let ids = d.hardware_id.as_deref().and_then(pci_ids);
        {
            let g = n.section("General Information");
            if let Some((code, model)) = ids.and_then(|(v, dv)| gpu_codename(v, dv)) {
                g.row("GPU Code Name", code).row("GPU Model (pci.ids)", model);
            }
            if let Some(rev) = d.hardware_id.as_deref().and_then(|h| h.to_ascii_uppercase().split("REV_").nth(1).and_then(|r| r.get(..2)).map(str::to_owned)) {
                g.row("Revision", format!("{rev}h"));
            }
            if let Some(line) = pcie_line(&d.pci) {
                g.row("Bus Type", line);
            }
            if let Some(p) = win::location_path(d.inst) {
                g.row("Location Path", p);
            }
        }
        // Görüntü sürücüsünün kendi anahtarına yazdığı donanım bilgileri (biçim üreticiye özgü).
        {
            let h = n.section("Driver Hardware Information");
            for (key, name) in [
                ("Chip Type", "HardwareInformation.ChipType"),
                ("Adapter String", "HardwareInformation.AdapterString"),
                ("RAMDAC", "HardwareInformation.DacType"),
                ("Radeon Software Version", "RadeonSoftwareVersion"),
                ("Driver Release Version", "ReleaseVersion"),
            ] {
                if let Some(v) = win::driver_text(d.inst, name) {
                    h.row(key, v);
                }
            }
            if let Some(b) =
                win::driver_number(d.inst, "HardwareInformation.qwMemorySize").or_else(|| win::driver_number(d.inst, "HardwareInformation.MemorySize"))
            {
                h.row("Memory Size (Driver)", format!("{} MBytes", b >> 20));
            }
        }
        if ids.is_some_and(|(v, _)| v == 0x1002) {
            let s = n.section("AMD (ADL)");
            match &adl {
                Some(Ok(list)) => match list.iter().find(|x| Some(x.bus) == d.bus) {
                    Some(x) if !x.rows.is_empty() => {
                        for (k, v) in &x.rows {
                            s.row(k, v.clone());
                        }
                    }
                    Some(_) => {
                        s.row("ADL", "Sürücü bu kart için bellek / BIOS bilgisi döndürmedi");
                    }
                    None => {
                        s.row("ADL", "Bu kart ADL bağdaştırıcı listesinde bulunamadı");
                    }
                },
                Some(Err(e)) => {
                    s.row("ADL", format!("Okunamadı: {e}"));
                }
                None => {}
            }
        }
        if ids.is_some_and(|(v, _)| v == 0x10DE) {
            let s = n.section("NVIDIA (NVML)");
            match &nvml {
                Some(Ok(list)) => match list.iter().find(|x| Some(x.bus) == d.bus && Some((x.vendor_id, x.device_id)) == ids) {
                    Some(x) => {
                        for (k, v) in &x.rows {
                            s.row(k, v.clone());
                        }
                        let code = ids.and_then(|(v, dv)| gpu_codename(v, dv)).map(|c| c.0);
                        if let (Some(cores), Some(code)) = (x.cores, code)
                            && let Some(u) = derived_units(&code, cores)
                        {
                            s.row("Streaming Multiprocessors (SM)", format!("{} (hesaplanan)", u.sm))
                                .row("Tensor Cores", format!("{} (hesaplanan)", u.tensor))
                                .row("RT Cores", format!("{} (hesaplanan)", u.rt))
                                .row("Texture Units (TMU)", format!("{} (hesaplanan)", u.tmu));
                        }
                    }
                    None => {
                        s.row("NVML", "Bu kart NVML aygıt listesinde bulunamadı");
                    }
                },
                Some(Err(e)) => {
                    s.row("NVML", format!("Okunamadı: {e}"));
                }
                None => {}
            }
        }
        if let Some((ven, dev)) = ids
            && let Some(g) = dxgi.iter().find(|g| g.vendor_id == ven && g.device_id == dev)
        {
            let gib = |b: u64| format!("{:.1} GB", b as f64 / (1u64 << 30) as f64);
            let m = n.section("Video Memory (DXGI)");
            if g.dedicated_vram > 0 {
                m.row("Dedicated Video Memory", gib(g.dedicated_vram));
            }
            m.row("Shared System Memory", gib(g.shared_memory));
            m.row("Vendor", gpu::vendor_name(g.vendor_id).unwrap_or_default());
        }
        n.section("Video BIOS")
            .row("Video BIOS Version", win::video_bios(d.inst).unwrap_or_else(|| "Okunamadı: sürücü video BIOS bilgisini kayıt defterine yazmamış".into()));
        // Görüntü bağdaştırıcısında bölüm sırası: genel, bellek, video BIOS, PCIe, sürücü.
        let mut at = 1;
        for title in ["NVIDIA (NVML)", "AMD (ADL)", "Driver Hardware Information", "Video Memory (DXGI)", "Video BIOS"] {
            if let Some(i) = n.sections.iter().position(|s| s.title == title) {
                let s = n.sections.remove(i);
                n.sections.insert(at, s);
                at += 1;
            }
        }
        cat.children.push(n);
    }
    cat
}

/// SM başına birim sayısıyla hesaplanan NVIDIA GPU yapısı.
#[derive(Debug, PartialEq)]
struct Units {
    sm: u32,
    tensor: u32,
    rt: u32,
    tmu: u32,
}

/// NVIDIA'nın yayımladığı mimari belgelerindeki SM yapısından hesaplama (Turing / Ampere / Ada mimari teknik belgeleri):
/// TU10x: SM başına 64 CUDA çekirdeği, 8 Tensor, 1 RT, 4 TMU; GA10x ve AD10x: 128 CUDA, 4 Tensor, 1 RT, 4 TMU.
/// Veri merkezi (GA100, TU11x gibi RT çekirdeksiz) çipler ve tanınmayan kod adları için hesaplanmaz.
/// ROP sayısı SM'den değil GPC yapısından gelir, hesaplanamaz.
fn derived_units(code: &str, cores: u32) -> Option<Units> {
    let (per_sm, tensor) = if code.starts_with("TU10") {
        (64, 8)
    } else if (code.starts_with("GA10") && code != "GA100") || code.starts_with("AD10") {
        (128, 4)
    } else {
        return None;
    };
    if cores == 0 || !cores.is_multiple_of(per_sm) {
        return None;
    }
    let sm = cores / per_sm;
    Some(Units { sm, tensor: sm * tensor, rt: sm, tmu: sm * 4 })
}

/// "PCIe v4.0 x16 (16.0 GT/s) @ x16 (16.0 GT/s)": azami bağlantı @ geçerli bağlantı; sürüm azami hızdan.
fn pcie_line(p: &win::PciLink) -> Option<String> {
    let version = |s: u32| match s {
        1 => "1.1",
        2 => "2.0",
        3 => "3.0",
        4 => "4.0",
        5 => "5.0",
        6 => "6.0",
        _ => "?",
    };
    let (mw, ms) = (p.max_width?, p.max_speed?);
    let mut s = format!("PCIe v{} x{mw} ({})", version(ms), pcie_speed(ms)?);
    if let (Some(cw), Some(cs)) = (p.cur_width, p.cur_speed.and_then(pcie_speed)) {
        s.push_str(&format!(" @ x{cw} ({cs})"));
    }
    Some(s)
}

fn monitors(nodes: &[DevNode]) -> InfoNode {
    let mut cat = InfoNode::new("monitor", "Monitor", "category:monitor");
    for d in nodes.iter().filter(|d| d.is("Monitor")) {
        let parsed = win::monitor_edid(d.inst).as_deref().and_then(edid::parse);
        let mut n = device_node(d, "monitor");
        match &parsed {
            Some(e) => {
                if let Some(name) = &e.name {
                    n.label = name.clone();
                }
                let s = n.section("Monitor (EDID)");
                s.row("Monitor Name", e.name.clone().unwrap_or_default())
                    .row("Manufacturer ID", e.manufacturer.clone())
                    .row("Product Code", format!("{:04X}h", e.product_code))
                    .row("Serial Number", e.serial_text.clone().or_else(|| e.serial.map(|v| v.to_string())).unwrap_or_else(|| "Bildirilmedi".into()));
                match e.week {
                    0xFF => s.row("Model Year", e.year.to_string()),
                    0 => s.row("Manufacture Date", e.year.to_string()),
                    w => s.row("Manufacture Date", format!("Week {w}, {}", e.year)),
                };
                s.row("EDID Version", format!("{}.{}", e.version.0, e.version.1));
                if let Some((h, v)) = e.size_cm {
                    s.row("Max. Vertical Size", format!("{v} cm"))
                        .row("Max. Horizontal Size", format!("{h} cm"))
                        .row("Screen Diagonal", format!("{:.1}\"", e.diagonal_inches().unwrap_or(0.0)));
                }
                let a = n.section("Display Parameters");
                a.row("Input Signal", if e.digital { "Digital" } else { "Analog" })
                    .row("Interface", e.interface.unwrap_or_default())
                    .row("Color Bit Depth", e.bit_depth.map(|b| format!("{b} bits per color")).unwrap_or_default());
                if let Some(g) = e.gamma {
                    a.row("Gamma", format!("{g:.2}"));
                }
                if let Some((w, h, hz)) = e.preferred {
                    a.row("Preferred Mode", format!("{w} x {h} @ {hz:.0} Hz"));
                }
                if let Some(((vmin, vmax), (hmin, hmax), clk)) = e.range {
                    a.row("Vertical Frequency Range", format!("{vmin} - {vmax} Hz")).row("Horizontal Frequency Range", format!("{hmin} - {hmax} kHz"));
                    if let Some(c) = clk {
                        a.row("Max. Pixel Clock", format!("{c} MHz"));
                    }
                }
                // Bayt 24: bit 7-5 DPMS bekleme / askıya alma / etkin kapalı, bit 2 sRGB varsayılan,
                // bit 1 tercih edilen zamanlama yerel çözünürlük, bit 0 sürekli frekans (1.4) ya da GTF (1.3).
                let sup = |on: bool| if on { "Supported" } else { "Not Supported" };
                let f = e.features;
                a.row("DPMS Standby", sup(f & 0x80 != 0))
                    .row("DPMS Suspend", sup(f & 0x40 != 0))
                    .row("DPMS Active-Off", sup(f & 0x20 != 0))
                    .row("sRGB Default Color Space", if f & 0x04 != 0 { "Yes" } else { "No" })
                    .row("Preferred Timing Mode", if f & 0x02 != 0 { "Native resolution and refresh" } else { "Not specified" });
                if e.version >= (1, 4) {
                    a.row("Continuous Frequency", sup(f & 0x01 != 0));
                } else {
                    a.row("GTF Standard Timings", sup(f & 0x01 != 0));
                }
                if e.digital && e.version < (1, 4) {
                    a.row("DFP 1.x Compatible", if e.dfp1x { "Yes" } else { "No" });
                }
                a.row("Extension Blocks", e.extensions.to_string());
                if !e.checksum_ok {
                    a.row("EDID Checksum", "Invalid");
                }
                if let Some(c) = e.chroma {
                    let k = n.section("Color Characteristics");
                    for (name, (x, y)) in ["Red", "Green", "Blue", "White Point"].iter().zip(c) {
                        k.row(&format!("{name} Chromaticity"), format!("x = {x:.4}, y = {y:.4}"));
                    }
                    for (name, g) in &edid::GAMUTS {
                        if let Some(r) = e.gamut_ratio(g) {
                            k.row(&format!("{name} Gamut Area"), format!("{r:.3} %"));
                        }
                    }
                }
                if !e.detailed.is_empty() {
                    let k = n.section("Detailed Timings");
                    for d in &e.detailed {
                        let size = d.size_mm.map(|(w, h)| format!(", image {w} x {h} mm")).unwrap_or_default();
                        k.row(&format!("{} x {} @ {:.2} Hz", d.width, d.height, d.hz), format!("pixel clock {:.2} MHz{size}", d.clock_mhz));
                    }
                }
                if !e.modes.is_empty() {
                    let m = n.section("Supported Video Modes");
                    for (mode, kind) in &e.modes {
                        m.row(mode, *kind);
                    }
                }
            }
            None => {
                n.section("Monitor (EDID)").row("EDID", "Okunamadı: monitör EDID bildirmedi ya da veri geçersiz");
            }
        }
        // EDID bölümleri genel bilgiden önce gelir.
        n.sections.sort_by_key(|s| match s.title.as_str() {
            "Monitor (EDID)" => 0,
            "Display Parameters" => 1,
            "Color Characteristics" => 2,
            "Detailed Timings" => 3,
            "Supported Video Modes" => 4,
            _ => 5,
        });
        cat.children.push(n);
    }
    cat
}

fn drives(issues: &mut Vec<DetectionIssue>) -> InfoNode {
    let mut cat = InfoNode::new("drives", "Drives", "category:drives");
    let (disks, errs) = storage::enumerate();
    for e in errs {
        issue(issues, "storage", e);
    }
    for k in disks {
        let mut n = InfoNode::new(format!("disk/{}", k.index), k.display_name(), "drive");
        n.section("General Information")
            .row("Model", k.model.clone().unwrap_or_default())
            .row("Vendor", k.vendor.clone().unwrap_or_default())
            .row("Firmware Revision", k.firmware.clone().unwrap_or_default())
            .row("Serial Number", k.serial.clone().unwrap_or_default())
            .row("Physical Drive", k.index.to_string())
            .row("Interface", k.bus.unwrap_or_default())
            .row("Media", k.media().unwrap_or_default())
            .row("Capacity", k.size_bytes.map(bytes_to_text).unwrap_or_default())
            .row("Removable", yes_no(k.removable));
        match k.bus {
            Some("NVMe") => nvme_health(&mut n, k.index),
            Some("SATA" | "ATA") => ata_smart(&mut n, k.index),
            _ => {
                n.section("Health").row("S.M.A.R.T.", "Bu arayüzde (ör. USB köprüsü) sağlık verisi okunmuyor");
            }
        }
        cat.children.push(n);
    }
    cat
}

/// NVMe "SMART / Health Information" log sayfası (02h); sensör sağlayıcısıyla aynı okuyucu.
fn nvme_health(n: &mut InfoNode, index: u32) {
    use crate::providers::storage_smart::{parse_nvme_health, sys};
    let s = n.section("NVMe Health");
    let h = match sys::nvme_health_log(index).and_then(|b| parse_nvme_health(&b).ok_or_else(|| "kısa NVMe log sayfası".into())) {
        Ok(h) => h,
        Err(e) => {
            s.row("Health Information", format!("Okunamadı: {e}"));
            return;
        }
    };
    let w = h.critical_warning;
    let warnings: Vec<&str> = [
        (0x01, "Yedek alan eşiğin altında"),
        (0x02, "Sıcaklık eşiği aşıldı"),
        (0x04, "Güvenilirlik düştü"),
        (0x08, "Salt okunur kipte"),
        (0x10, "Geçici bellek yedeği başarısız"),
        (0x20, "Kalıcı bellek bölgesi salt okunur"),
    ]
    .iter()
    .filter(|(bit, _)| w & bit != 0)
    .map(|(_, t)| *t)
    .collect();
    s.row("Critical Warning", if warnings.is_empty() { "Yok".to_owned() } else { warnings.join(", ") });
    if let Some(t) = h.composite_temp {
        s.row("Composite Temperature", format!("{t:.0} °C"));
    }
    for (i, t) in h.temp_sensors.iter().enumerate() {
        if let Some(t) = t {
            s.row(&format!("Temperature Sensor {}", i + 1), format!("{t:.0} °C"));
        }
    }
    // Veri birimi = 1000 × 512 bayt (NVMe 1.4, log 02h).
    let units = |u: u128| bytes_to_text((u.saturating_mul(512_000)).min(u128::from(u64::MAX)) as u64);
    s.row("Available Spare", format!("{} %", h.available_spare))
        .row("Percentage Used (Endurance)", format!("{} %", h.percentage_used))
        .row("Data Read", units(h.data_units_read))
        .row("Data Written", units(h.data_units_written))
        .row("Power Cycles", h.power_cycles.to_string())
        .row("Power-On Hours", h.power_on_hours.to_string())
        .row("Unsafe Shutdowns", h.unsafe_shutdowns.to_string())
        .row("Media and Data Integrity Errors", h.media_errors.to_string());
}

/// ATA SMART öznitelik tablosu. Öznitelik anlamları üreticiye göre değişebildiğinden yalnızca yaygın
/// kimlikler adlandırılır; eşik değerleri bu sürümde okunmaz.
fn ata_smart(n: &mut InfoNode, index: u32) {
    use crate::providers::storage_smart::{parse_ata_attributes, sys};
    let s = n.section("S.M.A.R.T.");
    let attrs = match sys::ata_smart_data(index) {
        Ok(b) => parse_ata_attributes(&b),
        Err(e) => {
            s.row("S.M.A.R.T.", format!("Okunamadı: {e}"));
            return;
        }
    };
    if attrs.is_empty() {
        s.row("S.M.A.R.T.", "Sürücü öznitelik bildirmedi");
    }
    for a in attrs {
        let name = match a.id {
            1 => "Read Error Rate",
            3 => "Spin-Up Time",
            4 => "Start/Stop Count",
            5 => "Reallocated Sector Count",
            7 => "Seek Error Rate",
            9 => "Power-On Hours",
            10 => "Spin Retry Count",
            12 => "Power Cycle Count",
            187 => "Reported Uncorrectable Errors",
            188 => "Command Timeout",
            190 | 194 => "Temperature",
            192 => "Power-off Retract Count",
            193 => "Load/Unload Cycle Count",
            196 => "Reallocation Event Count",
            197 => "Current Pending Sector Count",
            198 => "Offline Uncorrectable Sector Count",
            199 => "UltraDMA CRC Error Count",
            _ => "Vendor Specific",
        };
        s.row(&format!("[{:02X}] {name}", a.id), format!("{} (Worst: {}), Raw: {}", a.current, a.worst, a.raw));
    }
}

fn audio(nodes: &[DevNode]) -> InfoNode {
    let mut cat = InfoNode::new("audio", "Audio", "category:audio");
    // Yazılım (ROOT/SWD) aygıtları donanım değildir.
    for d in nodes.iter().filter(|d| d.is("MEDIA") && !matches!(d.enumerator(), "ROOT" | "SWD")) {
        let mut n = device_node(d, "audio");
        if let Some(c) = hda_codec(&d.id) {
            let s = n.section("HD Audio Codec");
            s.row(
                "Function Group",
                if c.function == 1 {
                    "Audio".to_owned()
                } else if c.function == 2 {
                    "Modem".to_owned()
                } else {
                    format!("{:02X}h", c.function)
                },
            )
            .row("Codec Vendor ID", format!("{:04X}h{}", c.vendor, hda_vendor(c.vendor).map(|v| format!(" ({v})")).unwrap_or_default()))
            .row("Codec Device ID", format!("{:04X}h", c.device))
            .row("Subsystem ID", c.subsys.map(|v| format!("{v:08X}h")).unwrap_or_default())
            .row("Revision ID", c.rev.map(|v| format!("{v:04X}h")).unwrap_or_default());
            // Codec bölümü genel bilgiden hemen sonra gelir.
            let s = n.sections.pop().unwrap();
            n.sections.insert(1.min(n.sections.len()), s);
        }
        cat.children.push(n);
    }
    cat
}

#[derive(Debug, PartialEq)]
struct HdaCodec {
    function: u8,
    vendor: u16,
    device: u16,
    subsys: Option<u32>,
    rev: Option<u16>,
}

/// `HDAUDIO\FUNC_01&VEN_10EC&DEV_0897&SUBSYS_1458A194&REV_1004\…` örnek kimliğindeki codec alanları.
fn hda_codec(id: &str) -> Option<HdaCodec> {
    let body = id.strip_prefix("HDAUDIO\\")?.split('\\').next()?;
    let field = |k: &str| body.split('&').find_map(|p| p.strip_prefix(k));
    Some(HdaCodec {
        function: u8::from_str_radix(field("FUNC_")?, 16).ok()?,
        vendor: u16::from_str_radix(field("VEN_")?, 16).ok()?,
        device: u16::from_str_radix(field("DEV_")?, 16).ok()?,
        subsys: field("SUBSYS_").and_then(|v| u32::from_str_radix(v, 16).ok()),
        rev: field("REV_").and_then(|v| u16::from_str_radix(v, 16).ok()),
    })
}

/// HD Audio codec üretici kimlikleri PCI-SIG üretici kimlikleridir; yalnızca yaygın olanlar adlandırılır.
fn hda_vendor(v: u16) -> Option<&'static str> {
    Some(match v {
        0x10EC => "Realtek",
        0x10DE => "NVIDIA",
        0x1002 => "AMD",
        0x8086 => "Intel",
        0x14F1 => "Conexant",
        0x1106 => "VIA",
        0x11D4 => "Analog Devices",
        0x1013 => "Cirrus Logic",
        0x111D => "IDT",
        _ => return None,
    })
}

fn network(nodes: &[DevNode], issues: &mut Vec<DetectionIssue>) -> InfoNode {
    let mut cat = InfoNode::new("network", "Network", "category:network");
    let adapters = win::adapters().map_err(|e| issue(issues, "network", e)).unwrap_or_default();
    for d in nodes.iter().filter(|d| d.is("Net") && matches!(d.enumerator(), "PCI" | "USB")) {
        let mut n = device_node(d, "network");
        let guid = win::net_cfg_instance_id(d.inst);
        if let Some(a) = guid.and_then(|g| adapters.iter().find(|a| a.name.eq_ignore_ascii_case(&g))) {
            let s = n.section("Network Adapter");
            s.row("Connection Name", a.friendly.clone()).row("MAC Address", a.mac.clone()).row("Status", if a.up { "Connected" } else { "Not Connected" });
            if a.up
                && let Some(bps) = a.speed_bps
            {
                s.row("Link Speed", if bps >= 1_000_000_000 { format!("{} Gbps", bps as f64 / 1e9) } else { format!("{} Mbps", bps / 1_000_000) });
            }
            s.row("MTU", a.mtu.to_string());
            let i = n.sections.len() - 1;
            let sec = n.sections.remove(i);
            n.sections.insert(1, sec);
        }
        cat.children.push(n);
    }
    cat
}

fn ports(nodes: &[DevNode]) -> InfoNode {
    let mut cat = InfoNode::new("ports", "Ports", "category:ports");
    // USB: denetleyici (PCI) → kök hub → port aygıtları. Yalnızca USB numaralandırıcısındaki alt aygıtlar.
    let mut usb = InfoNode::new("ports/usb", "USB", "usb");
    usb.children = tree(nodes, |d| (d.is("USB") && d.id.starts_with("PCI\\")) || d.id.starts_with("USB\\"), "usb", |d| d.id.starts_with("PCI\\"));
    cat.children.push(usb);
    let serial: Vec<_> = nodes.iter().filter(|d| d.is("Ports")).collect();
    if !serial.is_empty() {
        let mut s = InfoNode::new("ports/serial", "Serial / Parallel", "port");
        s.children = serial.into_iter().map(|d| device_node(d, "port")).collect();
        // Aynı aygıt USB ağacında da bulunabilir.
        s.scope_ids("serial");
        cat.children.push(s);
    }
    cat
}

fn battery() -> Option<InfoNode> {
    let p = win::battery()?;
    let mut cat = InfoNode::new("battery", "Smart Battery", "category:battery");
    let s = cat.section("Current Power Status");
    if let Some(ac) = p.ac_online {
        s.row("AC Line", if ac { "Online" } else { "Offline" });
    }
    if let Some(v) = p.percent {
        s.row("Charge Level", format!("{v} %"));
    }
    s.row("Charging", yes_no(p.charging));
    if let Some(t) = p.seconds_left {
        s.row("Remaining Time", format!("{}:{:02}", t / 3600, t / 60 % 60));
    }
    Some(cat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_birim_hesabi() {
        // RTX 3080 (GA102): 8704 CUDA → 68 SM, 272 Tensor, 68 RT, 272 TMU (NVIDIA Ampere GA102 teknik belgesi).
        assert_eq!(derived_units("GA102", 8704), Some(Units { sm: 68, tensor: 272, rt: 68, tmu: 272 }));
        assert_eq!(derived_units("TU102", 4352), Some(Units { sm: 68, tensor: 544, rt: 68, tmu: 272 }));
        assert_eq!(derived_units("GA100", 6912), None);
        assert_eq!(derived_units("TU116", 1536), None);
        assert_eq!(derived_units("GA102", 8705), None);
    }

    #[test]
    fn hda_kimligi_cozulur() {
        let c = hda_codec(r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0897&SUBSYS_1458A194&REV_1004\5&22057C6F&0&0001").unwrap();
        assert_eq!(c, HdaCodec { function: 1, vendor: 0x10EC, device: 0x0897, subsys: Some(0x1458_A194), rev: Some(0x1004) });
        assert_eq!(hda_vendor(c.vendor), Some("Realtek"));
        assert!(hda_codec(r"PCI\VEN_10DE&DEV_2206").is_none());
    }
}
