use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use nvr_api::{Channel, EncodeInfo, NvrClient, NvrConfig, NvrError};

use crate::config::{self, Config};
use crate::state::{GridSize, View};
use crate::streams::StreamManager;
use crate::test_mode::TestMode;
use crate::ui::settings::SettingsForm;
use crate::zoom::Zoom;
use crate::{secrets, snapshot};

const VIDEO_LOSS_POLL: Duration = Duration::from_secs(30);

/// Resultados das tarefas em segundo plano (HTTP bloqueante fora da thread da UI).
pub(crate) enum Msg {
    Channels(Result<(Vec<Channel>, Option<Vec<EncodeInfo>>), NvrError>),
    VideoLoss(Result<Vec<u32>, NvrError>),
    TestResult(Result<String, String>),
    Snapshot(Result<(PathBuf, &'static str), String>),
}

pub struct CamerasApp {
    pub(crate) cfg: Config,
    pub(crate) cfg_dirty: Option<Instant>,
    pub(crate) client: Option<Arc<NvrClient>>,
    pub(crate) streams: StreamManager,
    pub(crate) view: View,
    pub(crate) zooms: HashMap<u32, Zoom>,
    /// Canais sem sinal segundo o gravador (VideoLoss ou sem configuração de vídeo).
    pub(crate) no_signal: HashSet<u32>,
    pub(crate) tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub(crate) settings: Option<SettingsForm>,
    pub(crate) adjust_for: Option<u32>,
    pub(crate) toast: Option<(String, Instant)>,
    pub(crate) show_stats: bool,
    /// Erro da API HTTP (mostrado na barra).
    pub(crate) api_error: Option<String>,
    video_loss_at: Instant,
    video_loss_busy: bool,
    pub(crate) hovered: Option<u32>,
    test: Option<TestMode>,
}

impl CamerasApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        if let Some(rs) = cc.wgpu_render_state.as_ref() {
            crate::render::install(rs);
        } else {
            tracing::error!("renderer wgpu indisponível");
        }
        let test = TestMode::from_env();
        let cfg = match &test {
            Some(t) => {
                let mut c = Config {
                    recorder: Some(config::RecorderConfig {
                        user: "teste".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                c.layout.grid = t.grid;
                c
            }
            None => config::load(),
        };
        let (tx, rx) = channel();
        let view = View::new(cfg.layout.grid, cfg.layout.page);
        let mut app = Self {
            streams: StreamManager::new(cc.egui_ctx.clone()),
            cfg,
            cfg_dirty: None,
            client: None,
            view,
            zooms: HashMap::new(),
            no_signal: HashSet::new(),
            tx,
            rx,
            settings: None,
            adjust_for: None,
            toast: None,
            show_stats: false,
            api_error: None,
            video_loss_at: Instant::now(),
            video_loss_busy: false,
            hovered: None,
            test,
        };
        if app.test.is_some() {
            app.show_stats = true;
            if std::env::var("CAMERAS_TEST_DEMO").is_ok() {
                // Exercita zoom e ajustes no canal 1.
                let mut z = Zoom::default();
                z.zoom_at([0.25, 0.25], 2.5);
                app.zooms.insert(1, z);
                app.cfg.channel_mut(1).adjust = config::ImageAdjust {
                    brightness: 0.1,
                    contrast: 1.2,
                    saturation: 0.3,
                    sharpness: 1.5,
                };
            }
            app.streams.set_recorder(Some(NvrConfig {
                host: "127.0.0.1".into(),
                http_port: 9,
                rtsp_port: 554,
                user: "teste".into(),
                password: String::new(),
            }));
            return app;
        }
        let password = app
            .cfg
            .recorder
            .as_ref()
            .and_then(|r| secrets::get_password(&r.user, &r.host));
        match (app.cfg.recorder.clone(), password) {
            (Some(r), Some(p)) => app.connect(NvrConfig {
                host: r.host,
                http_port: r.http_port,
                rtsp_port: r.rtsp_port,
                user: r.user,
                password: p,
            }),
            _ => app.settings = Some(SettingsForm::from_config(&app.cfg)),
        }
        app
    }

    /// Liga ao gravador: abre os streams na hora (com a ordem salva) e busca
    /// nomes e canais sem sinal em segundo plano.
    pub(crate) fn connect(&mut self, nvr: NvrConfig) {
        self.api_error = None;
        self.no_signal.clear();
        self.streams.set_recorder(Some(nvr.clone()));
        match NvrClient::new(nvr) {
            Ok(c) => {
                let c = Arc::new(c);
                self.client = Some(c.clone());
                self.spawn_job(move || Msg::Channels(c.channels().map(|ch| (ch, c.encode().ok()))));
                self.video_loss_at = Instant::now();
            }
            Err(e) => self.api_error = Some(e.to_string()),
        }
    }

    pub(crate) fn spawn_job(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = self.streams_ctx();
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    fn streams_ctx(&self) -> egui::Context {
        self.streams.ctx().clone()
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.cfg_dirty.get_or_insert_with(Instant::now);
    }

    pub(crate) fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    /// Canais exibidos na grade, na ordem salva.
    pub(crate) fn visible_channels(&self) -> Vec<u32> {
        self.cfg
            .layout
            .order
            .iter()
            .copied()
            .filter(|c| !self.cfg.channel(*c).is_some_and(|c| c.hidden))
            .filter(|c| self.cfg.show_no_signal || !self.no_signal.contains(c))
            .collect()
    }

    fn on_auth_error(&mut self) {
        // RNF10: para tudo e espera o usuário revisar o cadastro.
        self.streams.set_recorder(None);
        self.client = None;
        self.api_error = Some("Senha incorreta — revise o cadastro do gravador".into());
    }

    fn handle_messages(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Channels(Ok((channels, encode))) => {
                    self.cfg.merge_channels(&channels);
                    if let Some(enc) = encode {
                        for e in enc.iter().filter(|e| e.main.is_none()) {
                            self.no_signal.insert(e.number);
                        }
                        let configured: HashSet<u32> = enc.iter().map(|e| e.number).collect();
                        for c in &channels {
                            if !configured.contains(&c.number) {
                                self.no_signal.insert(c.number);
                            }
                        }
                    }
                    self.mark_dirty();
                    self.poll_video_loss(true);
                }
                Msg::Channels(Err(e)) if e.is_auth() => self.on_auth_error(),
                Msg::Channels(Err(e)) => {
                    tracing::warn!("lista de canais: {e}");
                    self.api_error = Some(format!("API do gravador: {e}"));
                }
                Msg::VideoLoss(r) => {
                    self.video_loss_busy = false;
                    match r {
                        Ok(lost) => {
                            // Mantém os sem-configuração e atualiza os com perda de vídeo.
                            self.no_signal.extend(lost);
                        }
                        Err(e) if e.is_auth() => self.on_auth_error(),
                        Err(e) => tracing::debug!("VideoLoss: {e}"),
                    }
                }
                Msg::TestResult(r) => {
                    if let Some(f) = &mut self.settings {
                        f.on_test_result(r);
                    }
                }
                Msg::Snapshot(Ok((path, source))) => {
                    self.notify(format!("Foto salva ({source}): {}", path.display()));
                }
                Msg::Snapshot(Err(e)) => {
                    self.notify(format!("Não foi possível salvar a foto: {e}"))
                }
            }
        }
    }

    fn poll_video_loss(&mut self, now: bool) {
        if self.video_loss_busy || (!now && self.video_loss_at.elapsed() < VIDEO_LOSS_POLL) {
            return;
        }
        let Some(c) = self.client.clone() else { return };
        self.video_loss_at = Instant::now();
        self.video_loss_busy = true;
        self.spawn_job(move || Msg::VideoLoss(c.video_loss()));
    }

    pub(crate) fn take_snapshot(&mut self, ch: u32) {
        let client = self.client.clone();
        let name = self.cfg.channel_name(ch);
        let local = self.streams.latest_frame(ch);
        self.notify("Salvando foto…");
        self.spawn_job(move || {
            Msg::Snapshot(
                snapshot::take(client.as_deref(), ch, &name, local).map_err(|e| e.to_string()),
            )
        });
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let n = self.visible_channels().len();
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                && !self.view.back()
                && fullscreen
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::F11) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::F3) {
                self.show_stats = !self.show_stats;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown) {
                self.view.change_page(1, n);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp) {
                self.view.change_page(-1, n);
            }
        });
        // Tecla 0: restaura o zoom da câmera sob o mouse (ou da ampliada).
        if !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Num0)) {
            let target = match self.view {
                View::Single { channel, .. } => Some(channel),
                View::Grid(_) => self.hovered,
            };
            if let Some(ch) = target {
                self.zooms.remove(&ch);
            }
        }
    }

    pub(crate) fn set_grid(&mut self, g: GridSize) {
        self.view.set_grid(g);
    }

    fn persist_layout(&mut self) {
        if self.test.is_some() {
            return;
        }
        let l = self.view.layout();
        if self.cfg.layout.grid != l.grid || self.cfg.layout.page != l.page {
            self.cfg.layout.grid = l.grid;
            self.cfg.layout.page = l.page;
            self.mark_dirty();
        }
        if self
            .cfg_dirty
            .is_some_and(|t| t.elapsed() > Duration::from_millis(800))
        {
            if let Err(e) = config::save(&self.cfg) {
                tracing::warn!("falha ao salvar config: {e}");
            }
            self.cfg_dirty = None;
        }
    }
}

impl eframe::App for CamerasApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_messages();
        self.handle_keys(&ctx);
        self.poll_video_loss(false);

        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if !fullscreen {
            self.toolbar(ui);
        }
        let wanted = self.grid(ui);
        self.streams.sync(&wanted);

        self.settings_window(&ctx);
        self.adjust_window(&ctx);
        self.toast_overlay(&ctx);
        self.persist_layout();
        if let Some(t) = &mut self.test {
            t.tick(&ctx);
        }

        // Atualiza contadores ("reconectando em 5 s") mesmo sem quadros novos.
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn on_exit(&mut self) {
        if self.test.is_some() {
            return;
        }
        let l = self.view.layout();
        self.cfg.layout.grid = l.grid;
        self.cfg.layout.page = l.page;
        if let Err(e) = config::save(&self.cfg) {
            tracing::warn!("falha ao salvar config: {e}");
        }
    }
}

impl CamerasApp {
    fn toast_overlay(&mut self, ctx: &egui::Context) {
        let Some((msg, at)) = &self.toast else { return };
        if at.elapsed() > Duration::from_secs(5) {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -24.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(msg.as_str());
                });
            });
    }
}
