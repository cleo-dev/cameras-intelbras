//! Cadastro do gravador (RF01): IP, portas, usuário e senha, com teste de conexão.

use eframe::egui::{self, Color32};
use nvr_api::{NvrClient, NvrConfig, NvrError};

use crate::app::{CamerasApp, Msg};
use crate::config::{Config, RecorderConfig};
use crate::secrets;

pub struct SettingsForm {
    host: String,
    http_port: String,
    rtsp_port: String,
    user: String,
    password: String,
    /// Senha já guardada no cofre (o campo fica vazio = manter).
    has_saved_password: bool,
    testing: bool,
    result: Option<Result<String, String>>,
    error: Option<String>,
}

impl SettingsForm {
    pub fn from_config(cfg: &Config) -> Self {
        let r = cfg.recorder.clone().unwrap_or_default();
        let has_saved_password =
            !r.user.is_empty() && secrets::get_password(&r.user, &r.host).is_some();
        Self {
            host: r.host,
            http_port: r.http_port.to_string(),
            rtsp_port: r.rtsp_port.to_string(),
            user: r.user,
            password: String::new(),
            has_saved_password,
            testing: false,
            result: None,
            error: None,
        }
    }

    pub fn on_test_result(&mut self, r: Result<String, String>) {
        self.testing = false;
        self.result = Some(r);
    }

    fn parse(&self) -> Result<(RecorderConfig, String), String> {
        let host = self.host.trim().to_string();
        if host.is_empty() {
            return Err("Informe o IP do gravador".into());
        }
        let port = |s: &str, what: &str| {
            s.trim()
                .parse::<u16>()
                .map_err(|_| format!("Porta {what} inválida"))
        };
        let user = self.user.trim().to_string();
        if user.is_empty() {
            return Err("Informe o usuário".into());
        }
        let password = if self.password.is_empty() {
            secrets::get_password(&user, &host).ok_or("Informe a senha")?
        } else {
            self.password.clone()
        };
        Ok((
            RecorderConfig {
                host,
                http_port: port(&self.http_port, "HTTP")?,
                rtsp_port: port(&self.rtsp_port, "RTSP")?,
                user,
            },
            password,
        ))
    }
}

fn nvr_config(r: &RecorderConfig, password: String) -> NvrConfig {
    NvrConfig {
        host: r.host.clone(),
        http_port: r.http_port,
        rtsp_port: r.rtsp_port,
        user: r.user.clone(),
        password,
    }
}

/// Mensagem clara para cada falha (critério de aceite do RF01).
fn explain(e: &NvrError) -> String {
    match e {
        NvrError::Unreachable(_) => {
            "Gravador não respondeu. Confira o IP, a porta HTTP e se o PC está na mesma rede.".into()
        }
        NvrError::AuthFailed => "Usuário ou senha incorretos. Após várias tentativas o gravador pode bloquear o usuário por alguns minutos.".into(),
        NvrError::Forbidden => "O usuário não tem permissão para ler a configuração. Ajuste as permissões no gravador.".into(),
        e => e.to_string(),
    }
}

impl CamerasApp {
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        let Some(form) = &mut self.settings else {
            return;
        };
        let mut open = true;
        let mut action: Option<&'static str> = None;

        egui::Window::new("Gravador")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Grid::new("recorder_form")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Endereço IP");
                        ui.text_edit_singleline(&mut form.host);
                        ui.end_row();
                        ui.label("Porta HTTP");
                        ui.add(egui::TextEdit::singleline(&mut form.http_port).desired_width(80.0));
                        ui.end_row();
                        ui.label("Porta RTSP");
                        ui.add(egui::TextEdit::singleline(&mut form.rtsp_port).desired_width(80.0));
                        ui.end_row();
                        ui.label("Usuário");
                        ui.text_edit_singleline(&mut form.user);
                        ui.end_row();
                        ui.label("Senha");
                        let hint = if form.has_saved_password {
                            "(guardada — deixe vazio para manter)"
                        } else {
                            ""
                        };
                        ui.add(
                            egui::TextEdit::singleline(&mut form.password)
                                .password(true)
                                .hint_text(hint),
                        );
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Dica: crie no gravador um usuário só de visualização para o app.",
                    )
                    .small()
                    .weak(),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!form.testing, egui::Button::new("Testar conexão"))
                        .clicked()
                    {
                        action = Some("test");
                    }
                    if ui.button("Salvar").clicked() {
                        action = Some("save");
                    }
                    if form.testing {
                        ui.spinner();
                    }
                });
                if let Some(e) = &form.error {
                    ui.colored_label(Color32::from_rgb(230, 110, 90), e);
                }
                match &form.result {
                    Some(Ok(msg)) => {
                        ui.colored_label(Color32::from_rgb(120, 210, 120), msg);
                    }
                    Some(Err(msg)) => {
                        ui.colored_label(Color32::from_rgb(230, 110, 90), msg);
                    }
                    None => {}
                }
            });

        match action {
            Some("test") => {
                form.error = None;
                form.result = None;
                match form.parse() {
                    Ok((r, password)) => {
                        form.testing = true;
                        let cfg = nvr_config(&r, password);
                        self.spawn_job(move || Msg::TestResult(test_connection(cfg)));
                    }
                    Err(e) => form.error = Some(e),
                }
            }
            Some("save") => match form.parse() {
                Ok((r, password)) => {
                    if let Some(old) = &self.cfg.recorder
                        && (old.user != r.user || old.host != r.host)
                    {
                        secrets::delete_password(&old.user, &old.host);
                    }
                    if let Err(e) = secrets::set_password(&r.user, &r.host, &password) {
                        form.error = Some(format!("Não foi possível guardar a senha: {e}"));
                        return;
                    }
                    let nvr = nvr_config(&r, password);
                    self.cfg.recorder = Some(r);
                    self.mark_dirty();
                    self.settings = None;
                    self.connect(nvr);
                    self.notify("Gravador salvo");
                    return;
                }
                Err(e) => form.error = Some(e),
            },
            _ => {}
        }
        if !open {
            self.settings = None;
        }
    }
}

/// Uma única tentativa de login (RNF10) e leitura dos canais.
fn test_connection(cfg: NvrConfig) -> Result<String, String> {
    let c = NvrClient::new(cfg).map_err(|e| explain(&e))?;
    let version = c.software_version().map_err(|e| explain(&e))?;
    let channels = c.channels().map_err(|e| explain(&e))?;
    Ok(format!(
        "Conectado. Firmware {version}. {} canais encontrados.",
        channels.len()
    ))
}
