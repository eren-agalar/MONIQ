//! Servis sürecinin kendi kaynak kullanımı (24 saatlik koşu kanıtı için loglanır).

use std::time::Instant;

pub struct Sampler {
    last_wall: Instant,
    last_cpu_100ns: u64,
}

#[cfg(windows)]
fn cpu_100ns() -> u64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut c, mut e, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: sözde tanıtıcı, çıktı yapıları çağrı boyunca yaşar.
    if unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.is_err() {
        return 0;
    }
    let ft = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    ft(k) + ft(u)
}

/// (çalışma kümesi, özel bayt) MB.
#[cfg(windows)]
fn memory_mb() -> Option<(f64, f64)> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut m = PROCESS_MEMORY_COUNTERS_EX { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
    // SAFETY: EX yapısı PROCESS_MEMORY_COUNTERS ile başlar; cb doğru boyutu bildirir.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), m.cb) }.as_bool();
    ok.then(|| (m.WorkingSetSize as f64 / 1048576.0, m.PrivateUsage as f64 / 1048576.0))
}

#[cfg(not(windows))]
fn cpu_100ns() -> u64 {
    0
}
#[cfg(not(windows))]
fn memory_mb() -> Option<(f64, f64)> {
    None
}

impl Sampler {
    pub fn new() -> Self {
        Self { last_wall: Instant::now(), last_cpu_100ns: cpu_100ns() }
    }

    /// Son rapordan bu yana ortalama CPU (tüm çekirdeklere göre) ve bellek.
    pub fn report(&mut self) -> String {
        let cpu = cpu_100ns();
        let wall = self.last_wall.elapsed().as_secs_f64();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let pct = if wall > 0.0 { (cpu.saturating_sub(self.last_cpu_100ns)) as f64 / 1e7 / wall / cores * 100.0 } else { 0.0 };
        self.last_wall = Instant::now();
        self.last_cpu_100ns = cpu;
        match memory_mb() {
            Some((ws, private)) => format!("CPU %{pct:.3} (son {wall:.0} s), çalışma kümesi {ws:.1} MB, özel {private:.1} MB"),
            None => format!("CPU %{pct:.3} (son {wall:.0} s), bellek okunamadı"),
        }
    }
}
