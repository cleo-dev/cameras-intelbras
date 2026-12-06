//! Foto da câmera (RF09): JPEG do gravador, ou o último quadro decodificado.

use std::path::PathBuf;
use std::sync::Arc;

use nvr_api::NvrClient;
use video::Nv12Frame;

pub fn pictures_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.picture_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Cameras")
}

fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    s.trim_matches('_').to_string()
}

/// Ex.: `CAM01_Portao_2026-11-26_15-30-12.jpg`
pub fn file_name(channel: u32, name: &str, when: chrono::DateTime<chrono::Local>) -> String {
    let n = sanitize(name);
    let n = if n.is_empty() {
        String::new()
    } else {
        format!("_{n}")
    };
    format!(
        "CAM{channel:02}{n}_{}.jpg",
        when.format("%Y-%m-%d_%H-%M-%S")
    )
}

/// Salva a foto; devolve o caminho e de onde veio a imagem.
pub fn take(
    client: Option<&NvrClient>,
    channel: u32,
    name: &str,
    local: Option<Arc<Nv12Frame>>,
) -> anyhow::Result<(PathBuf, &'static str)> {
    let dir = pictures_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(file_name(channel, name, chrono::Local::now()));

    if let Some(c) = client {
        match c.snapshot(channel) {
            Ok(jpeg) => {
                std::fs::write(&path, jpeg)?;
                return Ok((path, "gravador"));
            }
            Err(e) => tracing::info!("snapshot.cgi falhou ({e}); usando quadro local"),
        }
    }
    let f = local.ok_or_else(|| anyhow::anyhow!("sem imagem da câmera"))?;
    let img = image::RgbImage::from_raw(f.width, f.height, f.to_rgb())
        .ok_or_else(|| anyhow::anyhow!("quadro inválido"))?;
    img.save_with_format(&path, image::ImageFormat::Jpeg)?;
    Ok((path, "quadro local"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn name_has_channel_and_time() {
        let t = chrono::Local
            .with_ymd_and_hms(2026, 11, 26, 15, 30, 12)
            .unwrap();
        assert_eq!(
            file_name(1, "Portão / Rua", t),
            "CAM01_Portão___Rua_2026-11-26_15-30-12.jpg"
        );
        assert_eq!(file_name(12, "", t), "CAM12_2026-11-26_15-30-12.jpg");
    }
}
