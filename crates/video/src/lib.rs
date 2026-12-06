//! Pipeline de vídeo ao vivo: RTSP (TCP) → FFmpeg (D3D11VA, com fallback para
//! software) → quadros NV12 em memória, entregues por uma mailbox de 1 slot.

pub mod backoff;
mod frame;
mod hwdec;
pub mod log;
mod stream;

pub use frame::{FrameSlot, Nv12Frame};
pub use stream::{StreamHandle, StreamOptions, StreamStats, StreamStatus};

static INIT: std::sync::Once = std::sync::Once::new();

/// Inicializa o FFmpeg e o redirecionamento de logs. Pode ser chamado várias vezes.
pub fn init() {
    INIT.call_once(|| {
        ffmpeg_next::init().expect("falha ao inicializar o FFmpeg");
        log::install();
    });
}
