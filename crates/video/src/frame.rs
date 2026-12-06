use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;

/// Quadro NV12 com planos compactados (sem padding de linha).
/// `y`: `width * height`; `uv`: `chroma_width * 2 * chroma_height`, U e V intercalados.
#[derive(Debug, Clone)]
pub struct Nv12Frame {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub uv: Vec<u8>,
    /// true = faixa completa (0–255), false = faixa limitada (16–235).
    pub full_range: bool,
    /// true = BT.709 (HD), false = BT.601 (SD).
    pub bt709: bool,
    /// Número sequencial do quadro dentro do stream.
    pub seq: u64,
    pub decoded_at: Instant,
}

impl Nv12Frame {
    pub fn chroma_width(&self) -> u32 {
        self.width.div_ceil(2)
    }

    pub fn chroma_height(&self) -> u32 {
        self.height.div_ceil(2)
    }

    /// Converte para RGB 8 bits (usado na foto local). Lento, não usar por quadro.
    pub fn to_rgb(&self) -> Vec<u8> {
        let (w, h) = (self.width as usize, self.height as usize);
        let cw = self.chroma_width() as usize;
        let (kr, kb) = if self.bt709 {
            (0.2126, 0.0722)
        } else {
            (0.299, 0.114)
        };
        let kg = 1.0 - kr - kb;
        let mut out = Vec::with_capacity(w * h * 3);
        for row in 0..h {
            for col in 0..w {
                let yv = self.y[row * w + col] as f32;
                let ci = (row / 2) * cw * 2 + (col / 2) * 2;
                let (u, v) = (self.uv[ci] as f32 - 128.0, self.uv[ci + 1] as f32 - 128.0);
                let (yn, un, vn) = if self.full_range {
                    (yv / 255.0, u / 255.0, v / 255.0)
                } else {
                    ((yv - 16.0) / 219.0, u / 224.0, v / 224.0)
                };
                let r = yn + 2.0 * (1.0 - kr) * vn;
                let b = yn + 2.0 * (1.0 - kb) * un;
                let g = (yn - kr * r - kb * b) / kg;
                for c in [r, g, b] {
                    out.push((c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                }
            }
        }
        out
    }
}

/// Mailbox de 1 slot: o produtor sobrescreve, o consumidor pega o mais recente.
/// Quadros não consumidos são descartados, o que mantém a latência baixa.
#[derive(Default)]
pub struct FrameSlot {
    latest: Mutex<Option<Arc<Nv12Frame>>>,
}

impl FrameSlot {
    pub fn publish(&self, frame: Nv12Frame) {
        *self.latest.lock() = Some(Arc::new(frame));
    }

    /// O quadro mais recente, se for mais novo que `seen_seq`.
    pub fn newer_than(&self, seen_seq: Option<u64>) -> Option<Arc<Nv12Frame>> {
        let g = self.latest.lock();
        match (&*g, seen_seq) {
            (Some(f), Some(s)) if f.seq <= s => None,
            (Some(f), _) => Some(f.clone()),
            (None, _) => None,
        }
    }

    pub fn latest(&self) -> Option<Arc<Nv12Frame>> {
        self.latest.lock().clone()
    }

    pub fn clear(&self) {
        *self.latest.lock() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(seq: u64, yv: u8, u: u8, v: u8, full: bool) -> Nv12Frame {
        Nv12Frame {
            width: 2,
            height: 2,
            y: vec![yv; 4],
            uv: vec![u, v],
            full_range: full,
            bt709: true,
            seq,
            decoded_at: Instant::now(),
        }
    }

    #[test]
    fn slot_returns_only_newer() {
        let s = FrameSlot::default();
        assert!(s.newer_than(None).is_none());
        s.publish(frame(1, 0, 128, 128, false));
        assert_eq!(s.newer_than(None).unwrap().seq, 1);
        assert!(s.newer_than(Some(1)).is_none());
        s.publish(frame(2, 0, 128, 128, false));
        s.publish(frame(3, 0, 128, 128, false));
        assert_eq!(s.newer_than(Some(1)).unwrap().seq, 3);
    }

    #[test]
    fn rgb_black_white_limited_range() {
        assert_eq!(&frame(0, 16, 128, 128, false).to_rgb()[..3], &[0, 0, 0]);
        assert_eq!(
            &frame(0, 235, 128, 128, false).to_rgb()[..3],
            &[255, 255, 255]
        );
        assert_eq!(
            &frame(0, 255, 128, 128, true).to_rgb()[..3],
            &[255, 255, 255]
        );
    }
}
