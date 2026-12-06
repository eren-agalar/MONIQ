//! Windows Performance Data Helper (PDH) için ince güvenli sarmalayıcı.
//! Sayaç yolları İngilizce adlarla eklenir (`PdhAddEnglishCounterW`), sistem dili fark etmez.

use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::{HSTRING, PCWSTR};

/// %100'ün üstüne çıkabilen sayaçlar için (ör. % Processor Performance).
const PDH_FMT_NOCAP100: u32 = 0x8000;

pub struct PdhQuery {
    query: PDH_HQUERY,
    counters: Vec<PDH_HCOUNTER>,
}

// PDH tanıtıcıları iş parçacığına bağlı değil; sorgu tek sahipten kullanılır.
unsafe impl Send for PdhQuery {}

impl PdhQuery {
    pub fn new() -> Result<Self, String> {
        let mut q = PDH_HQUERY::default();
        // SAFETY: çıktı işaretçisi geçerli bir yerel değişken.
        let st = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut q) };
        if st != 0 {
            return Err(format!("PdhOpenQueryW: 0x{st:08X}"));
        }
        Ok(Self { query: q, counters: Vec::new() })
    }

    /// Sayaç ekler, indeksini döndürür.
    pub fn add(&mut self, path: &str) -> Result<usize, String> {
        let mut c = PDH_HCOUNTER::default();
        // SAFETY: sorgu açık, yol HSTRING ile yaşıyor.
        let st = unsafe { PdhAddEnglishCounterW(self.query, &HSTRING::from(path), 0, &mut c) };
        if st != 0 {
            return Err(format!("PdhAddEnglishCounterW({path}): 0x{st:08X}"));
        }
        self.counters.push(c);
        Ok(self.counters.len() - 1)
    }

    pub fn collect(&mut self) -> Result<(), String> {
        // SAFETY: sorgu açık.
        let st = unsafe { PdhCollectQueryData(self.query) };
        if st != 0 { Err(format!("PdhCollectQueryData: 0x{st:08X}")) } else { Ok(()) }
    }

    /// Joker karakterli sayacın tüm örneklerini (ad, değer) olarak verir. Geçersiz örnekler atlanır.
    /// Oran sayaçları ilk `collect`ten sonra henüz değer vermez; boş liste döner.
    pub fn array(&self, idx: usize, nocap: bool) -> Vec<(String, f64)> {
        let Some(&c) = self.counters.get(idx) else {
            return Vec::new();
        };
        let fmt = PDH_FMT(PDH_FMT_DOUBLE.0 | if nocap { PDH_FMT_NOCAP100 } else { 0 });
        let mut size = 0u32;
        let mut count = 0u32;
        // SAFETY: önce boyut sorulur; sonra 8 bayt hizalı, o boyutta tampon verilir ve
        // dönen öğe sayısı kadar okunur. Adlar aynı tamponun içini gösterir.
        unsafe {
            let st = PdhGetFormattedCounterArrayW(c, fmt, &mut size, &mut count, None);
            if st != PDH_MORE_DATA || size == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(c, fmt, &mut size, &mut count, Some(items)) != 0 {
                return Vec::new();
            }
            let items = std::slice::from_raw_parts(items, count as usize);
            items
                .iter()
                .filter(|it| it.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA || it.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA)
                .filter_map(|it| Some((it.szName.to_string().ok()?, it.FmtValue.Anonymous.doubleValue)))
                .collect()
        }
    }
}

impl Drop for PdhQuery {
    fn drop(&mut self) {
        // SAFETY: sorgu bir kez kapatılır; sayaçlar onunla birlikte serbest kalır.
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
