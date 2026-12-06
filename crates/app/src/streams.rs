//! Abre só os streams visíveis e faz a troca extra ↔ principal sem tela preta (RF04).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use nvr_api::{NvrConfig, Subtype, rtsp_url};
use video::{Nv12Frame, StreamHandle, StreamOptions, StreamStats, StreamStatus};

pub type StreamKey = (u32, Subtype);

pub fn subtype_code(s: Subtype) -> u8 {
    s.code()
}

struct Entry {
    handle: StreamHandle,
    started: Instant,
}

/// O que a UI precisa para desenhar uma célula.
pub struct TileView {
    pub frame: Option<Arc<Nv12Frame>>,
    /// Stream que forneceu o quadro (pode ser o extra enquanto o principal abre).
    pub shown: Option<StreamKey>,
    pub status: StreamStatus,
    pub stats: StreamStats,
    pub age: Duration,
}

pub struct StreamManager {
    nvr: Option<NvrConfig>,
    streams: HashMap<StreamKey, Entry>,
    ctx: egui::Context,
    hwaccel: bool,
    auth_failed: bool,
}

impl StreamManager {
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            nvr: None,
            streams: HashMap::new(),
            ctx,
            hwaccel: true,
            auth_failed: false,
        }
    }

    /// Troca o gravador/credenciais: fecha tudo e libera novas tentativas.
    pub fn set_recorder(&mut self, nvr: Option<NvrConfig>) {
        self.streams.clear();
        self.nvr = nvr;
        self.auth_failed = false;
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    pub fn auth_failed(&self) -> bool {
        self.auth_failed
    }

    fn spawn(&self, key: StreamKey) -> Option<Entry> {
        let nvr = self.nvr.as_ref()?;
        let url = crate::test_mode::TestMode::url().unwrap_or_else(|| {
            rtsp_url(
                &nvr.host,
                nvr.rtsp_port,
                &nvr.user,
                &nvr.password,
                key.0,
                key.1,
            )
        });
        let ctx = self.ctx.clone();
        let label = format!(
            "CAM {} {}",
            key.0,
            if key.1 == Subtype::Main {
                "principal"
            } else {
                "extra"
            }
        );
        let handle = StreamHandle::spawn(
            label,
            url,
            StreamOptions {
                hwaccel: self.hwaccel,
                on_frame: Some(Arc::new(move || ctx.request_repaint())),
                ..Default::default()
            },
        );
        Some(Entry {
            handle,
            started: Instant::now(),
        })
    }

    /// Mantém abertos exatamente os streams pedidos, mais o stream alternativo de um
    /// canal enquanto o pedido ainda não tem imagem. Chamar a cada quadro da UI.
    pub fn sync(&mut self, wanted: &[StreamKey]) {
        if self
            .streams
            .values()
            .any(|e| e.handle.status() == StreamStatus::AuthFailed)
        {
            if !self.auth_failed {
                tracing::warn!("senha recusada pelo gravador; parando todos os streams");
            }
            self.auth_failed = true;
            self.streams.clear();
        }
        if self.auth_failed || self.nvr.is_none() {
            return;
        }

        let mut keep: Vec<StreamKey> = wanted.to_vec();
        for &(ch, sub) in wanted {
            let other = (
                ch,
                if sub == Subtype::Main {
                    Subtype::Extra
                } else {
                    Subtype::Main
                },
            );
            let wanted_has_frame = self
                .streams
                .get(&(ch, sub))
                .is_some_and(|e| e.handle.slot().latest().is_some());
            let other_has_frame = self
                .streams
                .get(&other)
                .is_some_and(|e| e.handle.slot().latest().is_some());
            if !wanted_has_frame && other_has_frame {
                keep.push(other);
            }
        }
        self.streams.retain(|k, _| keep.contains(k));
        for key in wanted {
            if !self.streams.contains_key(key)
                && let Some(e) = self.spawn(*key)
            {
                self.streams.insert(*key, e);
            }
        }
    }

    pub fn view(&self, key: StreamKey) -> TileView {
        let other = (
            key.0,
            if key.1 == Subtype::Main {
                Subtype::Extra
            } else {
                Subtype::Main
            },
        );
        let primary = self.streams.get(&key);
        let (frame, shown) = match primary.and_then(|e| e.handle.slot().latest()) {
            Some(f) => (Some(f), Some(key)),
            None => match self
                .streams
                .get(&other)
                .and_then(|e| e.handle.slot().latest())
            {
                Some(f) => (Some(f), Some(other)),
                None => (None, None),
            },
        };
        let status = if self.auth_failed {
            StreamStatus::AuthFailed
        } else {
            primary.map_or(StreamStatus::Stopped, |e| e.handle.status())
        };
        TileView {
            frame,
            shown,
            status,
            stats: primary.map(|e| e.handle.stats()).unwrap_or_default(),
            age: primary.map_or(Duration::ZERO, |e| e.started.elapsed()),
        }
    }

    pub fn latest_frame(&self, ch: u32) -> Option<Arc<Nv12Frame>> {
        [Subtype::Main, Subtype::Extra]
            .iter()
            .find_map(|s| self.streams.get(&(ch, *s))?.handle.slot().latest())
    }
}
