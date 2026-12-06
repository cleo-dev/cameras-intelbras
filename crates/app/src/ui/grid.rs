//! Barra de ferramentas e grade de câmeras (RF02–RF05, RF07, RF08).

use eframe::egui::{self, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Vec2, vec2};
use eframe::egui_wgpu;
use nvr_api::Subtype;

use crate::app::CamerasApp;
use crate::render::VideoCallback;
use crate::state::{GridSize, View};
use crate::streams::{StreamKey, subtype_code};
use crate::ui::settings::SettingsForm;
use crate::ui::status_text;

const GAP: f32 = 2.0;

/// Maior retângulo com a proporção da imagem dentro de `outer` (tarjas pretas).
fn fit(outer: Rect, w: u32, h: u32) -> Rect {
    let aspect = w as f32 / h.max(1) as f32;
    let mut size = outer.size();
    if size.x / size.y > aspect {
        size.x = size.y * aspect;
    } else {
        size.y = size.x / aspect;
    }
    Rect::from_center_size(outer.center(), size)
}

impl CamerasApp {
    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let n = self.visible_channels().len();
                let current = (!self.view.is_single()).then(|| self.view.layout().grid);
                for (g, label) in [
                    (GridSize::One, "1"),
                    (GridSize::Four, "4"),
                    (GridSize::Nine, "9"),
                ] {
                    if ui
                        .selectable_label(current == Some(g), format!("  {label}  "))
                        .on_hover_text(format!("Grade de {label}"))
                        .clicked()
                    {
                        self.set_grid(g);
                    }
                }
                ui.separator();
                let pages = self.view.page_count(n);
                if !self.view.is_single() && pages > 1 {
                    if ui
                        .button("‹")
                        .on_hover_text("Página anterior (PgUp)")
                        .clicked()
                    {
                        self.view.change_page(-1, n);
                    }
                    ui.label(format!(
                        "{}/{}",
                        self.view.layout().page.min(pages - 1) + 1,
                        pages
                    ));
                    if ui
                        .button("›")
                        .on_hover_text("Próxima página (PgDn)")
                        .clicked()
                    {
                        self.view.change_page(1, n);
                    }
                    ui.separator();
                }
                if let View::Single { channel, .. } = self.view {
                    if ui.button("Voltar à grade").on_hover_text("Esc").clicked() {
                        self.view.back();
                    }
                    ui.label(self.cfg.channel_name(channel));
                    ui.separator();
                }
                if ui
                    .checkbox(&mut self.cfg.show_no_signal, "Mostrar canais sem sinal")
                    .changed()
                {
                    self.mark_dirty();
                }
                let hidden: Vec<u32> = self
                    .cfg
                    .layout
                    .order
                    .iter()
                    .copied()
                    .filter(|c| self.cfg.channel(*c).is_some_and(|c| c.hidden))
                    .collect();
                if !hidden.is_empty() {
                    ui.menu_button(format!("Ocultos ({})", hidden.len()), |ui| {
                        for ch in hidden {
                            if ui
                                .button(format!("Mostrar {}", self.cfg.channel_name(ch)))
                                .clicked()
                            {
                                self.cfg.channel_mut(ch).hidden = false;
                                self.mark_dirty();
                            }
                        }
                    });
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Gravador").clicked() {
                        self.settings = Some(SettingsForm::from_config(&self.cfg));
                    }
                    if ui.button("Tela cheia").on_hover_text("F11").clicked() {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                    }
                    if let Some(err) = &self.api_error {
                        ui.colored_label(Color32::from_rgb(230, 120, 80), err);
                    } else if self.streams.auth_failed() {
                        ui.colored_label(
                            Color32::from_rgb(230, 120, 80),
                            "Senha recusada pelo gravador — revise o cadastro",
                        );
                    }
                });
            });
        });
    }

    /// Desenha a grade e devolve os streams que precisam estar abertos.
    pub(crate) fn grid(&mut self, ui: &mut egui::Ui) -> Vec<StreamKey> {
        let visible = self.visible_channels();
        let cells = self.view.cells(&visible);
        let subtype = self.view.subtype();
        let cols = match self.view {
            View::Single { .. } => 1,
            View::Grid(l) => l.grid.cols(),
        };
        let rows = cells.len().div_ceil(cols);
        let mut wanted = Vec::new();
        self.hovered = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_gray(16)))
            .show(ui, |ui| {
                let area = ui.available_rect_before_wrap();
                if self.cfg.recorder.is_none() {
                    ui.centered_and_justified(|ui| {
                        ui.label("Cadastre o gravador em \"Gravador\" para começar.");
                    });
                    return;
                }
                let cell = vec2(
                    (area.width() - GAP * (cols as f32 - 1.0)) / cols as f32,
                    (area.height() - GAP * (rows as f32 - 1.0)) / rows as f32,
                );
                for (i, ch) in cells.iter().enumerate() {
                    let (r, c) = (i / cols, i % cols);
                    let min = area.min + vec2(c as f32 * (cell.x + GAP), r as f32 * (cell.y + GAP));
                    let rect = Rect::from_min_size(min, cell);
                    match ch {
                        Some(ch) => {
                            wanted.push((*ch, subtype));
                            self.tile(ui, rect, *ch, subtype);
                        }
                        None => {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::ZERO,
                                Color32::from_gray(8),
                            );
                        }
                    }
                }
            });
        wanted
    }

    fn tile(&mut self, ui: &mut egui::Ui, rect: Rect, ch: u32, subtype: Subtype) {
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("tile", ch)),
            Sense::click_and_drag(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);

        let tv = self.streams.view((ch, subtype));
        let mut zoom = self.zooms.get(&ch).copied().unwrap_or_default();
        let img_rect = tv
            .frame
            .as_ref()
            .map(|f| fit(rect, f.width, f.height))
            .unwrap_or(rect);

        if let (Some(frame), Some(shown)) = (&tv.frame, tv.shown) {
            let adjust = self.cfg.channel(ch).map(|c| c.adjust).unwrap_or_default();
            painter.add(egui_wgpu::Callback::new_paint_callback(
                img_rect,
                VideoCallback {
                    key: (shown.0, subtype_code(shown.1)),
                    frame: frame.clone(),
                    zoom,
                    adjust,
                },
            ));
        }

        // Nome do canal.
        let name = self.cfg.channel_name(ch);
        let galley = painter.layout_no_wrap(name, FontId::proportional(14.0), Color32::WHITE);
        let label_rect =
            Rect::from_min_size(rect.min + vec2(6.0, 6.0), galley.size() + vec2(10.0, 4.0));
        painter.rect_filled(
            label_rect,
            CornerRadius::same(3),
            Color32::from_black_alpha(140),
        );
        painter.galley(label_rect.min + vec2(5.0, 2.0), galley, Color32::WHITE);
        if zoom.is_zoomed() {
            painter.text(
                rect.right_top() + vec2(-8.0, 8.0),
                egui::Align2::RIGHT_TOP,
                format!("{:.1}×", zoom.scale),
                FontId::proportional(13.0),
                Color32::from_rgb(255, 210, 90),
            );
        }

        // Estado (conectando, sem sinal, senha…).
        let no_signal = self.no_signal.contains(&ch);
        let show_status = tv.frame.is_none() || !matches!(tv.status, video::StreamStatus::Live);
        if show_status && let Some(text) = status_text(&tv.status, no_signal && tv.frame.is_none())
        {
            let pos = if tv.frame.is_some() {
                rect.center_bottom() - vec2(0.0, 20.0)
            } else {
                rect.center()
            };
            painter.text(
                pos,
                egui::Align2::CENTER_CENTER,
                text,
                FontId::proportional(15.0),
                Color32::from_gray(200),
            );
        }

        if self.show_stats {
            let s = &tv.stats;
            let shown = tv.shown.map_or("-", |k| {
                if k.1 == Subtype::Main {
                    "principal"
                } else {
                    "extra"
                }
            });
            let text = format!(
                "{} {}x{} {:.0}fps {} {:.1}ms {} r{} {}s",
                s.codec,
                s.width,
                s.height,
                s.fps,
                if s.hw { "HW" } else { "SW" },
                s.decode_ms,
                shown,
                s.reconnects,
                tv.age.as_secs()
            );
            painter.text(
                rect.left_bottom() + vec2(6.0, -6.0),
                egui::Align2::LEFT_BOTTOM,
                text,
                FontId::monospace(11.0),
                Color32::from_rgb(140, 255, 140),
            );
        }

        // Destino de arrastar-e-soltar: realça e troca a posição.
        if let Some(src) = resp.dnd_hover_payload::<u32>()
            && *src != ch
        {
            painter.rect_stroke(
                rect.shrink(1.0),
                CornerRadius::ZERO,
                Stroke::new(2.0, Color32::from_rgb(90, 160, 255)),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(src) = resp.dnd_release_payload::<u32>() {
            self.swap_channels(*src, ch);
        }

        // Interações.
        if resp.contains_pointer() {
            self.hovered = Some(ch);
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0
                && let Some(p) = resp.hover_pos()
            {
                let rel = (p - img_rect.min) / img_rect.size();
                zoom.zoom_at(
                    [rel.x.clamp(0.0, 1.0), rel.y.clamp(0.0, 1.0)],
                    (scroll * 0.004).exp(),
                );
            }
        }
        if zoom.is_zoomed() && resp.dragged_by(egui::PointerButton::Primary) {
            let d: Vec2 = resp.drag_delta() / img_rect.size();
            zoom.pan([d.x, d.y]);
        } else if !self.view.is_single() {
            resp.dnd_set_drag_payload(ch);
        }
        if resp.double_clicked() {
            if self.view.is_single() {
                self.view.back();
            } else {
                self.view.enlarge(ch);
            }
        }
        resp.context_menu(|ui| {
            if self.view.is_single() {
                if ui.button("Voltar à grade").clicked() {
                    self.view.back();
                }
            } else if ui.button("Ampliar").clicked() {
                self.view.enlarge(ch);
            }
            if ui.button("Tirar foto").clicked() {
                self.take_snapshot(ch);
            }
            if ui.button("Ajustes de imagem…").clicked() {
                self.adjust_for = Some(ch);
            }
            if zoom.is_zoomed() && ui.button("Restaurar zoom (0)").clicked() {
                zoom = Default::default();
            }
            ui.separator();
            if ui.button("Ocultar canal").clicked() {
                self.cfg.channel_mut(ch).hidden = true;
                self.mark_dirty();
                if self.view.is_single() {
                    self.view.back();
                }
            }
        });

        if zoom.is_zoomed() {
            self.zooms.insert(ch, zoom);
        } else {
            self.zooms.remove(&ch);
        }
    }

    fn swap_channels(&mut self, a: u32, b: u32) {
        let order = &mut self.cfg.layout.order;
        if let (Some(i), Some(j)) = (
            order.iter().position(|c| *c == a),
            order.iter().position(|c| *c == b),
        ) {
            order.swap(i, j);
            self.mark_dirty();
        }
    }
}
