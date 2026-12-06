//! Geçmiş: sensör başına sabit boyutlu halka tampon (grafik ve sparkline kaynağı).
//!
//! Her tikte her sensör için bir örnek yazılır; değer yoksa ya da eskimişse `NaN`.
//! Bellek sabittir: sensör sayısı × kapasite × 4 bayt (ör. 200 × 3600 × 4 ≈ 2,9 MB).

use crate::engine::Engine;

pub struct Ring {
    buf: Box<[f32]>,
    head: usize,
    len: usize,
}

impl Ring {
    pub fn new(capacity: usize) -> Self {
        Self { buf: vec![f32::NAN; capacity.max(1)].into_boxed_slice(), head: 0, len: 0 }
    }

    pub fn push(&mut self, v: f32) {
        self.buf[self.head] = v;
        self.head = (self.head + 1) % self.buf.len();
        self.len = (self.len + 1).min(self.buf.len());
    }

    /// En eskiden en yeniye, en fazla son `n` örnek.
    pub fn last(&self, n: usize) -> Vec<f32> {
        let n = n.min(self.len);
        let cap = self.buf.len();
        (0..n).map(|i| self.buf[(self.head + cap - n + i) % cap]).collect()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Motorun sensör sırasıyla (indeks) hizalı geçmiş.
pub struct History {
    rings: Vec<Ring>,
    pub capacity: usize,
}

impl History {
    pub fn new(sensor_count: usize, capacity: usize) -> Self {
        Self { rings: (0..sensor_count).map(|_| Ring::new(capacity)).collect(), capacity }
    }

    /// Motorun son tikteki durumunu ekler. Sensör sırası `Engine::sensors()` sırasıdır.
    pub fn record(&mut self, engine: &Engine) {
        for (ring, s) in self.rings.iter_mut().zip(engine.sensors()) {
            ring.push(match s.value {
                Some(v) if !s.stale => v as f32,
                _ => f32::NAN,
            });
        }
    }

    pub fn get(&self, index: usize) -> Option<&Ring> {
        self.rings.get(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_wraps_and_orders() {
        let mut r = Ring::new(3);
        assert!(r.is_empty());
        for v in 1..=5 {
            r.push(v as f32);
        }
        assert_eq!(r.len(), 3);
        assert_eq!(r.last(10), [3.0, 4.0, 5.0]);
        assert_eq!(r.last(2), [4.0, 5.0]);
    }
}
