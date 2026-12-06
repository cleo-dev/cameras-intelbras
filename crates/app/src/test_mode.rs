//! Modo de teste sem gravador, só para desenvolvimento:
//!
//!   CAMERAS_TEST_URL=<arquivo ou URL>   usa essa fonte no lugar do RTSP de todos os canais
//!   CAMERAS_TEST_SHOT=<arquivo.png>     tira um print depois de alguns segundos e fecha o app
//!   CAMERAS_TEST_GRID=1|4|9             grade inicial
//!
//! Nesse modo a configuração não é gravada em disco.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;

use crate::state::GridSize;

pub struct TestMode {
    pub grid: GridSize,
    shot: Option<PathBuf>,
    started: Instant,
    requested: bool,
}

impl TestMode {
    pub fn from_env() -> Option<Self> {
        std::env::var("CAMERAS_TEST_URL").ok()?;
        let grid = match std::env::var("CAMERAS_TEST_GRID").as_deref() {
            Ok("1") => GridSize::One,
            Ok("4") => GridSize::Four,
            _ => GridSize::Nine,
        };
        Some(Self {
            grid,
            shot: std::env::var("CAMERAS_TEST_SHOT").ok().map(PathBuf::from),
            started: Instant::now(),
            requested: false,
        })
    }

    pub fn url() -> Option<String> {
        std::env::var("CAMERAS_TEST_URL").ok()
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        let Some(path) = self.shot.clone() else {
            return;
        };
        if self.requested || self.started.elapsed() < Duration::from_secs(6) {
            return;
        }
        self.requested = true;
        let ctx2 = ctx.clone();
        ctx.request_screenshot(move |img| {
            let [w, h] = img.size;
            match image::RgbaImage::from_raw(w as u32, h as u32, img.as_raw().to_vec()) {
                Some(buf) => match buf.save(&path) {
                    Ok(()) => tracing::info!("print salvo em {}", path.display()),
                    Err(e) => tracing::error!("falha ao salvar print: {e}"),
                },
                None => tracing::error!("print com tamanho inválido"),
            }
            ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
        });
        ctx.request_repaint();
    }
}
