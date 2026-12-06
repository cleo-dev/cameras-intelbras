//! Ajustes locais de imagem por câmera (RF10): só no app, o gravador não muda.

use eframe::egui;

use crate::app::CamerasApp;
use crate::config::ImageAdjust;

impl CamerasApp {
    pub(crate) fn adjust_window(&mut self, ctx: &egui::Context) {
        let Some(ch) = self.adjust_for else { return };
        let mut open = true;
        let mut a = self.cfg.channel(ch).map(|c| c.adjust).unwrap_or_default();
        let before = a;
        let title = format!("Ajustes — {}", self.cfg.channel_name(ch));

        egui::Window::new(title)
            .id(egui::Id::unique("adjust_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().right_top() + egui::vec2(-320.0, 60.0))
            .show(ctx, |ui| {
                egui::Grid::new("adjust_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Brilho");
                        ui.add(egui::Slider::new(&mut a.brightness, -0.5..=0.5).fixed_decimals(2));
                        ui.end_row();
                        ui.label("Contraste");
                        ui.add(egui::Slider::new(&mut a.contrast, 0.5..=2.0).fixed_decimals(2));
                        ui.end_row();
                        ui.label("Saturação");
                        ui.add(egui::Slider::new(&mut a.saturation, 0.0..=2.0).fixed_decimals(2));
                        ui.end_row();
                        ui.label("Nitidez");
                        ui.add(egui::Slider::new(&mut a.sharpness, 0.0..=2.0).fixed_decimals(2));
                        ui.end_row();
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!a.is_default(), egui::Button::new("Restaurar"))
                        .clicked()
                    {
                        a = ImageAdjust::default();
                    }
                    ui.label(egui::RichText::new("Não altera o gravador.").small().weak());
                });
            });

        if a != before {
            self.cfg.channel_mut(ch).adjust = a;
            self.mark_dirty();
        }
        if !open {
            self.adjust_for = None;
        }
    }
}
