//! MONIQ sensör motoru.
//!
//! Donanım algılama (`detect`), kararlı kimlikler (`identity`), sensör sağlayıcıları
//! (`providers`), motor (`engine`: sahiplik, tik, istatistik) ve geçmiş (`history`).

pub mod detect;
pub mod engine;
pub mod history;
pub mod identity;
pub mod providers;
pub mod sysinfo;

pub use detect::detect_inventory;
