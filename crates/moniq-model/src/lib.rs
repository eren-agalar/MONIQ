//! MONIQ ortak veri modeli.
//!
//! Motor, servis ve arayüz bu tipleri paylaşır. Burada platforma özgü kod yoktur.

use serde::{Deserialize, Serialize};

mod info;
mod sensor;
pub use info::*;
pub use sensor::*;

/// Bir cihazın kalıcı kimliği. Yeniden başlatmalar arasında aynı kalır
/// (ör. `cpu/0`, `disk/S6XXNG0R123`). Ayarlar ve sensör kimlikleri buna bağlanır.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DeviceId(pub String);

impl DeviceId {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for DeviceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    Computer,
    Motherboard,
    Cpu,
    Memory,
    MemoryModule,
    Gpu,
    Storage,
    Network,
}

/// Statik bir bilgi satırı (ör. "BIOS Version" = "3201").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Property {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub kind: DeviceKind,
    pub name: String,
    pub parent: Option<DeviceId>,
    pub properties: Vec<Property>,
}

impl Device {
    pub fn new(id: DeviceId, kind: DeviceKind, name: impl Into<String>, parent: Option<DeviceId>) -> Self {
        Self { id, kind, name: name.into(), parent, properties: Vec::new() }
    }

    /// Boş değerleri eklemez: bilinmeyen bilgi uydurulmaz, gösterilmez.
    pub fn prop(&mut self, key: &str, value: impl Into<String>) -> &mut Self {
        let value = value.into();
        let value = value.trim();
        if !value.is_empty() {
            self.properties.push(Property { key: key.to_owned(), value: value.to_owned() });
        }
        self
    }
}

/// Algılama sırasında bir kaynağın neden bilgi vermediği.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectionIssue {
    pub source: String,
    pub message: String,
}

/// Algılama motorunun tek seferlik çıktısı.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub devices: Vec<Device>,
    pub issues: Vec<DetectionIssue>,
}

impl Inventory {
    pub fn children<'a>(&'a self, parent: &'a DeviceId) -> impl Iterator<Item = &'a Device> + 'a {
        self.devices.iter().filter(move |d| d.parent.as_ref() == Some(parent))
    }

    pub fn roots(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|d| d.parent.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_skips_blank_values() {
        let mut d = Device::new(DeviceId::new("x"), DeviceKind::Cpu, "x", None);
        d.prop("a", "  ").prop("b", " v ");
        assert_eq!(d.properties, vec![Property { key: "b".into(), value: "v".into() }]);
    }

    #[test]
    fn children_follow_parent() {
        let root = DeviceId::new("computer");
        let inv = Inventory {
            devices: vec![
                Device::new(root.clone(), DeviceKind::Computer, "PC", None),
                Device::new(DeviceId::new("cpu/0"), DeviceKind::Cpu, "CPU", Some(root.clone())),
            ],
            issues: vec![],
        };
        assert_eq!(inv.roots().count(), 1);
        assert_eq!(inv.children(&root).map(|d| d.id.as_str()).collect::<Vec<_>>(), ["cpu/0"]);
    }
}
