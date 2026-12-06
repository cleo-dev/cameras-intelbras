//! Configuração persistida em %APPDATA%\Cameras\config\config.toml.
//! A senha NÃO fica aqui: vai para o Gerenciador de Credenciais (ver `secrets`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::state::GridSize;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecorderConfig {
    pub host: String,
    pub http_port: u16,
    pub rtsp_port: u16,
    pub user: String,
}

impl Default for RecorderConfig {
    fn default() -> Self {
        Self {
            host: "192.168.3.96".into(),
            http_port: 80,
            rtsp_port: 554,
            user: String::new(),
        }
    }
}

/// Ajustes locais de imagem (RF10). Não alteram o gravador.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageAdjust {
    /// -0.5 a 0.5 (0 = neutro)
    pub brightness: f32,
    /// 0.5 a 2.0 (1 = neutro)
    pub contrast: f32,
    /// 0.0 a 2.0 (1 = neutro)
    pub saturation: f32,
    /// 0.0 a 2.0 (0 = desligado)
    pub sharpness: f32,
}

impl Default for ImageAdjust {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            sharpness: 0.0,
        }
    }
}

impl ImageAdjust {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelConfig {
    /// Nome lido do gravador, guardado para abrir rápido sem esperar a API.
    pub name: String,
    pub hidden: bool,
    pub adjust: ImageAdjust,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub grid: GridSize,
    pub page: usize,
    /// Ordem dos canais na grade (números base 1).
    pub order: Vec<u32>,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            grid: GridSize::Nine,
            page: 0,
            order: (1..=8).collect(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub recorder: Option<RecorderConfig>,
    pub layout: LayoutConfig,
    pub show_no_signal: bool,
    /// Chave = número do canal (texto, exigência do TOML).
    pub channels: BTreeMap<String, ChannelConfig>,
}

impl Config {
    pub fn channel(&self, ch: u32) -> Option<&ChannelConfig> {
        self.channels.get(&ch.to_string())
    }

    pub fn channel_mut(&mut self, ch: u32) -> &mut ChannelConfig {
        self.channels.entry(ch.to_string()).or_default()
    }

    pub fn channel_name(&self, ch: u32) -> String {
        self.channel(ch)
            .map(|c| c.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("CAM {ch}"))
    }

    /// Junta a ordem salva com a lista do gravador: mantém a ordem conhecida,
    /// descarta canais que sumiram e acrescenta os novos no fim.
    pub fn merge_channels(&mut self, channels: &[nvr_api::Channel]) {
        let known: Vec<u32> = channels.iter().map(|c| c.number).collect();
        self.layout.order.retain(|c| known.contains(c));
        for c in &known {
            if !self.layout.order.contains(c) {
                self.layout.order.push(*c);
            }
        }
        for c in channels {
            self.channel_mut(c.number).name = c.name.clone();
        }
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    pub fn from_toml(s: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(s)
    }
}

pub fn config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Cameras").map(|d| d.config_dir().join("config.toml"))
}

pub fn data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Cameras").map(|d| d.data_local_dir().to_path_buf())
}

pub fn load() -> Config {
    let Some(path) = config_path() else {
        return Config::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(s) => Config::from_toml(&s).unwrap_or_else(|e| {
            tracing::warn!("config inválida em {}: {e}; usando padrão", path.display());
            Config::default()
        }),
        Err(_) => Config::default(),
    }
}

/// Grava de forma atômica (arquivo temporário + rename).
pub fn save(cfg: &Config) -> anyhow::Result<()> {
    let path =
        config_path().ok_or_else(|| anyhow::anyhow!("pasta de configuração indisponível"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, cfg.to_toml()?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_round_trip() {
        let mut c = Config {
            recorder: Some(RecorderConfig {
                user: "app".into(),
                ..Default::default()
            }),
            show_no_signal: true,
            ..Default::default()
        };
        c.layout.grid = GridSize::Four;
        c.layout.order = vec![3, 1, 2];
        c.channel_mut(1).name = "Portão".into();
        c.channel_mut(1).adjust.sharpness = 0.7;
        c.channel_mut(2).hidden = true;
        let s = c.to_toml().unwrap();
        assert!(!s.to_lowercase().contains("password"));
        assert_eq!(Config::from_toml(&s).unwrap(), c);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let c = Config::from_toml("show_no_signal = true\n").unwrap();
        assert!(c.show_no_signal);
        assert_eq!(c.layout, LayoutConfig::default());
        assert!(c.recorder.is_none());
    }

    #[test]
    fn merge_keeps_order_and_appends() {
        let mut c = Config::default();
        c.layout.order = vec![5, 2, 99, 1];
        let chans: Vec<nvr_api::Channel> = (1..=6)
            .map(|n| nvr_api::Channel {
                number: n,
                name: format!("C{n}"),
            })
            .collect();
        c.merge_channels(&chans);
        assert_eq!(c.layout.order, vec![5, 2, 1, 3, 4, 6]);
        assert_eq!(c.channel_name(5), "C5");
        assert_eq!(c.channel_name(42), "CAM 42");
    }
}
