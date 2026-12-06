//! Üretici DLL'lerini (nvml.dll vb.) çalışma anında yükleme.
//! DLL ele geçirme riskine karşı yalnızca System32 aranır.

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HSTRING, PCSTR};

pub struct Library(HMODULE);

// Modül tanıtıcısı süreç genelidir.
unsafe impl Send for Library {}

impl Library {
    pub fn open_system32(name: &str) -> Result<Self, String> {
        // SAFETY: yalnızca System32'den yükleme; tanıtıcı Drop'ta serbest bırakılır.
        unsafe { LoadLibraryExW(&HSTRING::from(name), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Self).map_err(|e| format!("{name} yüklenemedi: {e}")) }
    }

    /// Sembolü verilen fonksiyon işaretçisi tipine çevirir.
    ///
    /// # Safety
    /// `F`, sembolün gerçek C imzasıyla birebir uyumlu bir `extern "C"` fonksiyon işaretçisi olmalı.
    pub unsafe fn sym<F: Copy>(&self, name: &str) -> Option<F> {
        debug_assert_eq!(size_of::<F>(), size_of::<usize>());
        let cname = format!("{name}\0");
        // SAFETY: çağıranın imza garantisiyle işaretçi dönüştürülür.
        unsafe {
            let p = GetProcAddress(self.0, PCSTR(cname.as_ptr()))?;
            Some(std::mem::transmute_copy::<_, F>(&p))
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: tanıtıcı bir kez serbest bırakılır.
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}
