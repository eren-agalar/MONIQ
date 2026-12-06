//! Servis ↔ arayüz IPC protokolü.
//!
//! Taşıma: yerel named pipe, çerçeve = 4 bayt küçük-endian uzunluk + JSON gövde.
//! JSON adları snake_case: `{"type":"next","after_tick":41,"timeout_ms":2000}`.
//! Akış istek/yanıt şeklindedir; istemci aynı anda tek istek gönderir. Canlı güncelleme
//! "uzun yoklama" ile alınır: `Next { after_tick }` yeni bir tik olana kadar bekler ve yalnızca
//! o tikten sonra değişen sensörleri döndürür (delta). Böylece tek bağlantıda eşzamanlı okuma/yazma
//! gerekmez.
//!
//! Sensörler `Snapshot` içindeki sıralarına göre indekslenir. Servis yeniden başlarsa `epoch`
//! değişir; istemci farklı `epoch` gördüğünde yeni `Snapshot` ister.

pub mod brand;

use moniq_model::{Inventory, ProviderStatus, SensorDescriptor, SystemInfo};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

/// Uyumsuz değişiklikte artırılır.
pub const PROTOCOL: u32 = 4;
/// Tek çerçeve için üst sınır (bozuk ya da kötü niyetli uzunluk alanına karşı).
pub const MAX_FRAME: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Hello {
        protocol: u32,
    },
    Snapshot,
    /// `after_tick`ten sonraki ilk tiki bekler (en fazla `timeout_ms`).
    Next {
        after_tick: u64,
        timeout_ms: u32,
    },
    ResetStats,
    /// Bir sensörün geçmişi, en eskiden en yeniye, en fazla son `samples` örnek.
    History {
        index: u32,
        samples: u32,
    },
    /// Servis ayarları ve bilinen sağlayıcı adları.
    GetConfig,
    /// Ayarları uygular ve kalıcı olarak saklar. Sağlayıcı değişikliği motoru yeniden kurar
    /// (yeni `epoch`, istatistikler sıfırlanır); yalnızca aralık değişirse motor korunur, geçmiş temizlenir.
    SetConfig {
        config: ServiceConfig,
    },
    /// systemInfo görünümü için donanım bilgi ağacı (istek üzerine toplanır).
    SystemInfo,
}

/// Servis tarafında saklanan, tüm istemcilere ortak ayarlar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServiceConfig {
    /// Okuma aralığı (ms), `MIN_INTERVAL_MS..=MAX_INTERVAL_MS`.
    pub interval_ms: u32,
    /// Kapalı sağlayıcıların adları.
    pub disabled_providers: Vec<String>,
    /// GPU kod adı veri tabanını (pci.ids alt kümesi) ayda bir pci-ids.ucw.cz'den güncelle. Varsayılan kapalı:
    /// açılmadıkça servis dış sunucuya bağlanmaz.
    pub pci_ids_update: bool,
}

pub const MIN_INTERVAL_MS: u32 = 250;
pub const MAX_INTERVAL_MS: u32 = 10_000;
pub const DEFAULT_INTERVAL_MS: u32 = 1000;

impl Default for ServiceConfig {
    fn default() -> Self {
        Self { interval_ms: DEFAULT_INTERVAL_MS, disabled_providers: Vec::new(), pci_ids_update: false }
    }
}

impl ServiceConfig {
    /// Aralığı sınırlar içine alır; bilinmeyen ve yinelenen sağlayıcı adlarını atar.
    pub fn sanitized(mut self, known: &[&str]) -> Self {
        self.interval_ms = self.interval_ms.clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS);
        self.disabled_providers.retain(|n| known.contains(&n.as_str()));
        self.disabled_providers.sort();
        self.disabled_providers.dedup();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Welcome { protocol: u32, service_version: String, product: String, epoch: u64 },
    Snapshot(Box<Snapshot>),
    Update(Update),
    History { index: u32, interval_ms: u32, values: Vec<Option<f32>> },
    Config { config: ServiceConfig, providers: Vec<String> },
    SystemInfo(Box<SystemInfo>),
    Ok,
    Error { message: String },
}

/// Bir sensörün anlık değeri ve oturum istatistiği.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Sample {
    /// Son geçerli değer.
    pub value: Option<f64>,
    /// Son okumada değer alınamadı; `value` eskidir.
    pub stale: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub avg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensorInfo {
    pub desc: SensorDescriptor,
    /// Bu sensörü okuyan tek sağlayıcı.
    pub owner: String,
    pub sample: Sample,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderInfo {
    pub name: String,
    pub status: ProviderStatus,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub epoch: u64,
    pub tick: u64,
    pub interval_ms: u32,
    pub uptime_s: u64,
    pub inventory: Inventory,
    pub sensors: Vec<SensorInfo>,
    pub providers: Vec<ProviderInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub epoch: u64,
    pub tick: u64,
    pub uptime_s: u64,
    /// (sensör indeksi, yeni örnek) — yalnızca `after_tick`ten sonra değişenler.
    pub changed: Vec<(u32, Sample)>,
    /// Sağlayıcı durumları değiştiyse dolu.
    pub providers: Option<Vec<ProviderInfo>>,
}

pub fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<()> {
    let body = serde_json::to_vec(msg).map_err(io::Error::other)?;
    if body.len() > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "çerçeve çok büyük"));
    }
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&body);
    w.write_all(&frame)?;
    w.flush()
}

pub fn read_frame<R: Read, T: for<'de> Deserialize<'de>>(r: &mut R) -> io::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("çerçeve sınırı aşıldı ({len} bayt)")));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Servise bağlanan basit eşzamanlı istemci.
pub struct Client<S: Read + Write> {
    stream: S,
}

impl Client<std::fs::File> {
    /// Yerel servisin pipe'ına bağlanır ve protokol el sıkışmasını yapar.
    pub fn connect() -> io::Result<(Self, Response)> {
        let file = std::fs::OpenOptions::new().read(true).write(true).open(brand::pipe_path())?;
        let mut c = Client { stream: file };
        let welcome = c.call(&Request::Hello { protocol: PROTOCOL })?;
        Ok((c, welcome))
    }
}

impl<S: Read + Write> Client<S> {
    pub fn new(stream: S) -> Self {
        Self { stream }
    }

    pub fn call(&mut self, req: &Request) -> io::Result<Response> {
        write_frame(&mut self.stream, req)?;
        match read_frame(&mut self.stream)? {
            Response::Error { message } => Err(io::Error::other(message)),
            r => Ok(r),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let mut buf = Vec::new();
        let req = Request::Next { after_tick: 41, timeout_ms: 2000 };
        write_frame(&mut buf, &req).unwrap();
        assert_eq!(u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize, buf.len() - 4);
        let back: Request = read_frame(&mut buf.as_slice()).unwrap();
        assert_eq!(back, req);
    }

    #[test]
    fn rejects_oversized_frame() {
        let mut buf = (u32::MAX).to_le_bytes().to_vec();
        buf.extend_from_slice(b"{}");
        let r: io::Result<Request> = read_frame(&mut buf.as_slice());
        assert_eq!(r.unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn config_sanitized() {
        let c = ServiceConfig { interval_ms: 5, disabled_providers: vec!["b".into(), "x".into(), "a".into(), "b".into()], pci_ids_update: false }.sanitized(&["a", "b"]);
        assert_eq!(c, ServiceConfig { interval_ms: MIN_INTERVAL_MS, disabled_providers: vec!["a".into(), "b".into()], pci_ids_update: false });
        let c: ServiceConfig = serde_json::from_str(r#"{"interval_ms":99999}"#).unwrap();
        assert_eq!(c.sanitized(&[]).interval_ms, MAX_INTERVAL_MS);
    }

    #[test]
    fn update_wire_format_is_stable() {
        let u = Response::Update(Update {
            epoch: 1,
            tick: 2,
            uptime_s: 3,
            changed: vec![(7, Sample { value: Some(1.5), stale: false, min: Some(1.0), max: Some(2.0), avg: Some(1.5) })],
            providers: None,
        });
        let json = serde_json::to_string(&u).unwrap();
        assert!(json.starts_with(r#"{"type":"update","epoch":1,"tick":2"#), "{json}");
        let back: Response = serde_json::from_str(&json).unwrap();
        assert_eq!(back, u);
    }
}
