use std::fmt;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use reqwest::header::{AUTHORIZATION, WWW_AUTHENTICATE};

use crate::digest::authorization;
use crate::kv;
use crate::model::{self, Channel, EncodeInfo};
use crate::rtsp::redact;

#[derive(Clone, PartialEq, Eq)]
pub struct NvrConfig {
    pub host: String,
    pub http_port: u16,
    pub rtsp_port: u16,
    pub user: String,
    pub password: String,
}

impl fmt::Debug for NvrConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NvrConfig")
            .field("host", &self.host)
            .field("http_port", &self.http_port)
            .field("rtsp_port", &self.rtsp_port)
            .field("user", &self.user)
            .field("password", &"***")
            .finish()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum NvrError {
    #[error("gravador inalcançável: {0}")]
    Unreachable(String),
    #[error("usuário ou senha incorretos")]
    AuthFailed,
    #[error("o usuário não tem permissão para esta função")]
    Forbidden,
    #[error("função não suportada por este firmware ({0})")]
    Unsupported(String),
    #[error("resposta HTTP inesperada: {0}")]
    Http(u16),
    #[error("resposta inválida: {0}")]
    InvalidResponse(String),
}

impl NvrError {
    /// Erros que não devem gerar novas tentativas automáticas (RNF10).
    pub fn is_auth(&self) -> bool {
        matches!(self, NvrError::AuthFailed)
    }
}

pub struct NvrClient {
    cfg: NvrConfig,
    http: Client,
}

impl NvrClient {
    pub fn new(cfg: NvrConfig) -> Result<Self, NvrError> {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| NvrError::Unreachable(redact(&e.to_string())))?;
        Ok(Self { cfg, http })
    }

    pub fn config(&self) -> &NvrConfig {
        &self.cfg
    }

    fn base(&self) -> String {
        if self.cfg.http_port == 80 {
            format!("http://{}", self.cfg.host)
        } else {
            format!("http://{}:{}", self.cfg.host, self.cfg.http_port)
        }
    }

    /// GET com Digest. Faz no máximo uma resposta ao desafio: se o gravador
    /// recusar de novo, devolve `AuthFailed` sem insistir (evita bloquear o usuário).
    pub fn get(&self, path_and_query: &str) -> Result<Response, NvrError> {
        let url = format!("{}{}", self.base(), path_and_query);
        let send = |auth: Option<&str>| {
            let mut req = self.http.get(&url);
            if let Some(a) = auth {
                req = req.header(AUTHORIZATION, a);
            }
            req.send()
                .map_err(|e| NvrError::Unreachable(redact(&e.without_url().to_string())))
        };

        let first = send(None)?;
        let resp = if first.status() == StatusCode::UNAUTHORIZED {
            let challenge = first
                .headers()
                .get_all(WWW_AUTHENTICATE)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .find(|v| v.trim_start().to_ascii_lowercase().starts_with("digest"))
                .ok_or(NvrError::AuthFailed)?
                .to_string();
            let auth = authorization(
                &challenge,
                &self.cfg.user,
                &self.cfg.password,
                path_and_query,
            )
            .map_err(|e| NvrError::InvalidResponse(format!("desafio Digest: {e}")))?;
            send(Some(&auth))?
        } else {
            first
        };

        match resp.status() {
            s if s.is_success() => Ok(resp),
            StatusCode::UNAUTHORIZED => Err(NvrError::AuthFailed),
            StatusCode::FORBIDDEN => Err(NvrError::Forbidden),
            StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND | StatusCode::NOT_IMPLEMENTED => Err(
                NvrError::Unsupported(path_and_query.split('?').next().unwrap_or("").to_string()),
            ),
            s => Err(NvrError::Http(s.as_u16())),
        }
    }

    pub fn get_text(&self, path_and_query: &str) -> Result<String, NvrError> {
        let body = self
            .get(path_and_query)?
            .text()
            .map_err(|e| NvrError::InvalidResponse(redact(&e.to_string())))?;
        // Alguns firmwares devolvem 200 com corpo "Error".
        let trimmed = body.trim_start();
        if trimmed.starts_with("Error") {
            if trimmed.contains("No Authority") {
                return Err(NvrError::Forbidden);
            }
            return Err(NvrError::Unsupported(
                trimmed.lines().collect::<Vec<_>>().join(" "),
            ));
        }
        Ok(body)
    }

    pub fn get_config_raw(&self, name: &str) -> Result<String, NvrError> {
        self.get_text(&format!(
            "/cgi-bin/configManager.cgi?action=getConfig&name={name}"
        ))
    }

    pub fn software_version(&self) -> Result<String, NvrError> {
        let body = self.get_text("/cgi-bin/magicBox.cgi?action=getSoftwareVersion")?;
        kv::parse(&body)
            .remove("version")
            .ok_or_else(|| NvrError::InvalidResponse("sem campo version".into()))
    }

    pub fn channels(&self) -> Result<Vec<Channel>, NvrError> {
        Ok(model::channels_from_titles(&kv::parse(
            &self.get_config_raw("ChannelTitle")?,
        )))
    }

    pub fn encode(&self) -> Result<Vec<EncodeInfo>, NvrError> {
        Ok(model::encode_infos(&kv::parse(
            &self.get_config_raw("Encode")?,
        )))
    }

    /// Canais com perda de vídeo (base 1). Lista vazia = nenhum sem sinal.
    pub fn video_loss(&self) -> Result<Vec<u32>, NvrError> {
        match self.get_text("/cgi-bin/eventManager.cgi?action=getEventIndexes&code=VideoLoss") {
            Ok(body) => Ok(model::video_loss_channels(&kv::parse(&body))),
            // O firmware responde "Error" quando não há nenhum evento ativo.
            Err(NvrError::Unsupported(msg)) if msg.starts_with("Error") => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Foto JPEG do canal (base 1).
    pub fn snapshot(&self, channel: u32) -> Result<Vec<u8>, NvrError> {
        let resp = self.get(&format!("/cgi-bin/snapshot.cgi?channel={channel}"))?;
        let bytes = resp
            .bytes()
            .map_err(|e| NvrError::InvalidResponse(redact(&e.to_string())))?;
        if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
            return Err(NvrError::InvalidResponse("snapshot não é JPEG".into()));
        }
        Ok(bytes.to_vec())
    }
}
