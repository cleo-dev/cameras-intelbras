pub mod adjust;
pub mod grid;
pub mod settings;

use video::StreamStatus;

/// Texto de estado de uma célula; `None` quando está ao vivo.
pub fn status_text(status: &StreamStatus, no_signal: bool) -> Option<String> {
    match status {
        StreamStatus::Live => None,
        _ if no_signal => Some("Sem sinal".into()),
        StreamStatus::Connecting => Some("Conectando…".into()),
        StreamStatus::Reconnecting {
            attempt, retry_at, ..
        } => {
            let secs = retry_at
                .saturating_duration_since(std::time::Instant::now())
                .as_secs();
            if *attempt >= 3 {
                Some(format!("Sem sinal — nova tentativa em {secs} s"))
            } else if secs > 0 {
                Some(format!("Reconectando em {secs} s…"))
            } else {
                Some("Reconectando…".into())
            }
        }
        StreamStatus::AuthFailed => Some("Senha incorreta — revise o cadastro".into()),
        StreamStatus::Forbidden => Some("Usuário sem permissão para este canal".into()),
        StreamStatus::Stopped => Some("Parado".into()),
    }
}
