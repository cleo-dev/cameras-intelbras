//! Zoom digital (RF08): recorte da imagem em coordenadas UV [0,1].

pub const MAX_SCALE: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    /// 1 = imagem inteira; 2 = metade da largura visível, etc.
    pub scale: f32,
    /// Canto superior esquerdo da área visível, em UV.
    pub offset: [f32; 2],
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            scale: 1.0,
            offset: [0.0, 0.0],
        }
    }
}

impl Zoom {
    pub fn is_zoomed(&self) -> bool {
        self.scale > 1.0001
    }

    /// Tamanho da área visível em UV.
    pub fn extent(&self) -> f32 {
        1.0 / self.scale
    }

    /// Converte um ponto da célula (0..1) para UV da imagem.
    pub fn view_to_uv(&self, p: [f32; 2]) -> [f32; 2] {
        let e = self.extent();
        [self.offset[0] + p[0] * e, self.offset[1] + p[1] * e]
    }

    /// Multiplica o zoom por `factor` mantendo fixo o ponto da imagem sob `cursor` (0..1 na célula).
    pub fn zoom_at(&mut self, cursor: [f32; 2], factor: f32) {
        let target = self.view_to_uv(cursor);
        self.scale = (self.scale * factor).clamp(1.0, MAX_SCALE);
        let e = self.extent();
        self.offset = [target[0] - cursor[0] * e, target[1] - cursor[1] * e];
        self.clamp();
    }

    /// Arrasta a imagem; `delta` é a fração da célula percorrida pelo mouse.
    pub fn pan(&mut self, delta: [f32; 2]) {
        let e = self.extent();
        self.offset[0] -= delta[0] * e;
        self.offset[1] -= delta[1] * e;
        self.clamp();
    }

    fn clamp(&mut self) {
        let max = 1.0 - self.extent();
        for o in &mut self.offset {
            *o = o.clamp(0.0, max.max(0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5
    }

    #[test]
    fn point_under_cursor_stays_fixed() {
        let mut z = Zoom::default();
        let cursor = [0.3, 0.7];
        let before = z.view_to_uv(cursor);
        z.zoom_at(cursor, 2.0);
        assert!(close(z.view_to_uv(cursor), before));
        z.zoom_at([0.9, 0.1], 1.5);
        let p = z.view_to_uv([0.9, 0.1]);
        z.zoom_at([0.9, 0.1], 1.2);
        assert!(close(z.view_to_uv([0.9, 0.1]), p));
    }

    #[test]
    fn clamps_scale_and_offset() {
        let mut z = Zoom::default();
        z.zoom_at([1.0, 1.0], 100.0);
        assert_eq!(z.scale, MAX_SCALE);
        assert!(z.offset[0] <= 1.0 - z.extent() + 1e-6);
        z.zoom_at([0.5, 0.5], 0.001);
        assert_eq!(z, Zoom::default());
    }

    #[test]
    fn pan_stays_inside_image() {
        let mut z = Zoom::default();
        z.zoom_at([0.5, 0.5], 2.0);
        z.pan([10.0, -10.0]);
        assert!(close(z.offset, [0.0, 0.5]));
    }
}
