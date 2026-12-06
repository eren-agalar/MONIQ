//! systemInfo görünümünün verisi: donanım bilgi ağacı.
//!
//! Her düğüm (ör. bir işlemci, bir PCI aygıtı) başlıklı bölümlerden oluşur; her bölüm
//! "Özellik / Açıklama" satırları taşır. Sensör değeri içermez, istek üzerine bir kez toplanır.

use crate::{DetectionIssue, Property};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InfoSection {
    pub title: String,
    pub rows: Vec<Property>,
}

impl InfoSection {
    /// Boş değerli satır eklenmez: bilinmeyen bilgi uydurulmaz.
    pub fn row(&mut self, key: &str, value: impl Into<String>) -> &mut Self {
        let value = value.into();
        let value = value.trim();
        if !value.is_empty() {
            self.rows.push(Property { key: key.to_owned(), value: value.to_owned() });
        }
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InfoNode {
    /// Ağaç içinde benzersiz kimlik (açık/kapalı durumu için).
    pub id: String,
    pub label: String,
    /// Simge ve sınıflama için kısa tür adı (ör. `cpu`, `pci`, `monitor`).
    pub kind: String,
    pub sections: Vec<InfoSection>,
    pub children: Vec<InfoNode>,
}

impl InfoNode {
    pub fn new(id: impl Into<String>, label: impl Into<String>, kind: &str) -> Self {
        Self { id: id.into(), label: label.into(), kind: kind.to_owned(), ..Default::default() }
    }

    /// Başlıklı bölümü döndürür; yoksa ekler.
    pub fn section(&mut self, title: &str) -> &mut InfoSection {
        if let Some(i) = self.sections.iter().position(|s| s.title == title) {
            return &mut self.sections[i];
        }
        self.sections.push(InfoSection { title: title.to_owned(), rows: Vec::new() });
        self.sections.last_mut().unwrap()
    }

    /// Alt düğüm kimliklerini `önek:` ile kapsar: aynı aygıt birden çok kategoride (ör. Bus ve
    /// Video Adapter) görünebilir; ağaçta kimlikler benzersiz kalmalıdır.
    pub fn scope_ids(&mut self, prefix: &str) {
        for c in &mut self.children {
            c.id = format!("{prefix}:{}", c.id);
            c.scope_ids(prefix);
        }
    }

    /// Satırı olmayan bölümleri atar.
    pub fn prune(&mut self) {
        self.sections.retain(|s| !s.rows.is_empty());
        self.children.iter_mut().for_each(Self::prune);
    }
}

/// Toplanan bilgi ağacı ve okunamayan kaynaklar.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SystemInfo {
    pub root: InfoNode,
    pub issues: Vec<DetectionIssue>,
    /// Toplama süresi (ms).
    pub elapsed_ms: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_reuses_title_and_prunes_empty() {
        let mut n = InfoNode::new("a", "A", "x");
        n.section("Genel").row("k", "v");
        n.section("Genel").row("k2", " ");
        n.section("Boş");
        n.prune();
        assert_eq!(n.sections.len(), 1);
        assert_eq!(n.sections[0].rows, vec![Property { key: "k".into(), value: "v".into() }]);
    }

    #[test]
    fn scope_ids_prefixes_descendants() {
        let mut cat = InfoNode::new("video", "Video", "c");
        let mut gpu = InfoNode::new("dev/X", "GPU", "gpu");
        gpu.children.push(InfoNode::new("dev/Y", "Audio", "audio"));
        cat.children.push(gpu);
        cat.scope_ids("video");
        assert_eq!(cat.id, "video");
        assert_eq!(cat.children[0].id, "video:dev/X");
        assert_eq!(cat.children[0].children[0].id, "video:dev/Y");
    }
}
