//! Sensör veri modeli.

use crate::DeviceId;
use serde::{Deserialize, Serialize};

/// Kalıcı sensör kimliği: `<cihaz>/<tür>/<ad>` (ör. `cpu/0/temperature/tctl`).
/// Farklı sağlayıcılar aynı fiziksel ölçüm için **aynı** kimliği önerir;
/// kayıt bu sayede tek bir sahip seçer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SensorId(pub String);

impl SensorId {
    pub fn new(device: &DeviceId, kind: SensorKind, name: &str) -> Self {
        Self(format!("{}/{}/{}", device.0, kind.key(), name))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SensorId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Sensör sınıfı. HWMonitor modunda kategori, HWiNFO modunda filtre olarak kullanılır.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SensorKind {
    Temperature,
    Voltage,
    Current,
    Power,
    Clock,
    Load,
    Fan,
    FanControl,
    Data,
    Other,
}

impl SensorKind {
    pub fn key(self) -> &'static str {
        match self {
            Self::Temperature => "temperature",
            Self::Voltage => "voltage",
            Self::Current => "current",
            Self::Power => "power",
            Self::Clock => "clock",
            Self::Load => "load",
            Self::Fan => "fan",
            Self::FanControl => "fan-control",
            Self::Data => "data",
            Self::Other => "other",
        }
    }

    pub fn default_unit(self) -> Unit {
        match self {
            Self::Temperature => Unit::Celsius,
            Self::Voltage => Unit::Volt,
            Self::Current => Unit::Ampere,
            Self::Power => Unit::Watt,
            Self::Clock => Unit::MegaHertz,
            Self::Load | Self::FanControl => Unit::Percent,
            Self::Fan => Unit::Rpm,
            Self::Data => Unit::MegaByte,
            Self::Other => Unit::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Celsius,
    Volt,
    Ampere,
    Watt,
    MegaHertz,
    Percent,
    Rpm,
    MegaByte,
    GigaByte,
    /// Aktarım hızı (disk, PCIe).
    MegaBytePerSecond,
    /// Ağ hızı.
    MegaBitPerSecond,
    /// PCIe bağlantı hızı.
    GigaTransferPerSecond,
    /// Birimsiz tam sayı sayaç (çalışma saati, güç döngüsü, hata sayısı).
    Count,
    None,
}

impl Unit {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Volt => "V",
            Self::Ampere => "A",
            Self::Watt => "W",
            Self::MegaHertz => "MHz",
            Self::Percent => "%",
            Self::Rpm => "RPM",
            Self::MegaByte => "MB",
            Self::GigaByte => "GB",
            Self::MegaBytePerSecond => "MB/s",
            Self::MegaBitPerSecond => "Mbps",
            Self::GigaTransferPerSecond => "GT/s",
            Self::Count => "",
            Self::None => "",
        }
    }

    pub fn decimals(self) -> usize {
        match self {
            Self::Volt => 3,
            Self::Celsius | Self::Watt | Self::Percent | Self::Ampere => 1,
            Self::MegaHertz | Self::Rpm | Self::MegaByte | Self::Count => 0,
            Self::GigaByte => 1,
            Self::MegaBytePerSecond | Self::MegaBitPerSecond | Self::GigaTransferPerSecond | Self::None => 2,
        }
    }
}

/// Bir sağlayıcının önerdiği sensör.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorDescriptor {
    pub id: SensorId,
    pub device: DeviceId,
    pub kind: SensorKind,
    pub unit: Unit,
    pub label: String,
    /// HWiNFO modundaki alt grup (ör. "Core Clocks"). Yoksa doğrudan cihazın altında.
    pub group: Option<String>,
    /// Aynı kimliği birden çok sağlayıcı önerirse yüksek öncelik kazanır.
    pub priority: u8,
}

/// Bir sensörün bu tikteki durumu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Reading {
    Value(f64),
    /// Bu tikte okunamadı (geçici hata). Motor son geçerli değeri "eskimiş" olarak tutar.
    Failed(String),
}

/// Sağlayıcının genel durumu; erişilemeyen kaynak arayüzde açıkça gösterilir.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProviderStatus {
    Active,
    /// Kaynak hiç kullanılamıyor (sürücü yok, yetki yok, DLL yok…).
    Unavailable(String),
    /// Kullanıcı ayarlardan kapattı; kaynağa hiç dokunulmaz.
    Disabled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensor_id_format() {
        let d = DeviceId::new("cpu/0");
        assert_eq!(SensorId::new(&d, SensorKind::Clock, "core-3").0, "cpu/0/clock/core-3");
    }
}
