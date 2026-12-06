use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ffmpeg_next::codec::{self, threading};
use ffmpeg_next::format::{self, Pixel};
use ffmpeg_next::software::scaling;
use ffmpeg_next::{Dictionary, Error as FfError, Packet, frame, media};
use parking_lot::Mutex;

use crate::frame::{FrameSlot, Nv12Frame};
use crate::{backoff, hwdec};

#[derive(Debug, Clone, PartialEq)]
pub enum StreamStatus {
    Connecting,
    Live,
    Reconnecting {
        attempt: u32,
        retry_at: Instant,
        reason: String,
    },
    /// Usuário ou senha recusados: não tenta de novo sozinho (RNF10).
    AuthFailed,
    /// Usuário sem permissão para este canal.
    Forbidden,
    Stopped,
}

#[derive(Debug, Clone, Default)]
pub struct StreamStats {
    pub frames: u64,
    pub fps: f32,
    pub width: u32,
    pub height: u32,
    pub codec: String,
    pub hw: bool,
    /// Tempo médio de decodificação + cópia por quadro, em ms.
    pub decode_ms: f32,
    pub reconnects: u32,
}

#[derive(Clone)]
pub struct StreamOptions {
    pub hwaccel: bool,
    /// Sem pacotes por esse tempo, a conexão é derrubada e refeita.
    pub stall_timeout: Duration,
    /// Chamado a cada quadro novo (ex.: pedir repaint da UI).
    pub on_frame: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for StreamOptions {
    fn default() -> Self {
        Self {
            hwaccel: true,
            stall_timeout: Duration::from_secs(5),
            on_frame: None,
        }
    }
}

struct Shared {
    label: String,
    stop: AtomicBool,
    slot: FrameSlot,
    status: Mutex<StreamStatus>,
    stats: Mutex<StreamStats>,
    epoch: Instant,
    last_activity_ms: AtomicU64,
    stall_ms: u64,
}

impl Shared {
    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }

    fn touch(&self) {
        self.last_activity_ms
            .store(self.now_ms(), Ordering::Relaxed);
    }

    fn should_interrupt(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
            || self
                .now_ms()
                .saturating_sub(self.last_activity_ms.load(Ordering::Relaxed))
                > self.stall_ms
    }

    fn set_status(&self, s: StreamStatus) {
        *self.status.lock() = s;
    }
}

/// Um stream RTSP decodificado numa thread própria. Parar = soltar o handle.
pub struct StreamHandle {
    shared: Arc<Shared>,
}

impl StreamHandle {
    /// `label` aparece nos logs; `url` contém credenciais e nunca é registrada.
    pub fn spawn(label: impl Into<String>, url: String, opts: StreamOptions) -> Self {
        crate::init();
        let shared = Arc::new(Shared {
            label: label.into(),
            stop: AtomicBool::new(false),
            slot: FrameSlot::default(),
            status: Mutex::new(StreamStatus::Connecting),
            stats: Mutex::new(StreamStats::default()),
            epoch: Instant::now(),
            last_activity_ms: AtomicU64::new(0),
            stall_ms: opts.stall_timeout.as_millis() as u64,
        });
        let sh = shared.clone();
        thread::Builder::new()
            .name(format!("stream {}", shared.label))
            .spawn(move || worker(sh, url, opts))
            .expect("falha ao criar thread de stream");
        Self { shared }
    }

    pub fn label(&self) -> &str {
        &self.shared.label
    }

    pub fn slot(&self) -> &FrameSlot {
        &self.shared.slot
    }

    pub fn status(&self) -> StreamStatus {
        self.shared.status.lock().clone()
    }

    pub fn stats(&self) -> StreamStats {
        self.shared.stats.lock().clone()
    }

    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for StreamHandle {
    fn drop(&mut self) {
        // A thread percebe pelo interrupt callback e encerra sozinha.
        self.stop();
    }
}

enum SessionError {
    Auth,
    Forbidden,
    Other(String),
}

fn classify(e: FfError) -> SessionError {
    match e {
        FfError::HttpUnauthorized => SessionError::Auth,
        FfError::HttpForbidden => SessionError::Forbidden,
        e => SessionError::Other(e.to_string()),
    }
}

fn worker(sh: Arc<Shared>, url: String, opts: StreamOptions) {
    let mut attempt = 0u32;
    while !sh.stop.load(Ordering::Relaxed) {
        let frames_before = sh.stats.lock().frames;
        let result = run_session(&sh, &url, &opts);
        if sh.stop.load(Ordering::Relaxed) {
            break;
        }
        match result {
            Ok(()) => break,
            Err(SessionError::Auth) => {
                tracing::warn!("{}: usuário ou senha recusados; parando", sh.label);
                sh.set_status(StreamStatus::AuthFailed);
                return;
            }
            Err(SessionError::Forbidden) => {
                tracing::warn!("{}: sem permissão; parando", sh.label);
                sh.set_status(StreamStatus::Forbidden);
                return;
            }
            Err(SessionError::Other(reason)) => {
                if sh.stats.lock().frames > frames_before {
                    attempt = 0;
                }
                attempt += 1;
                let wait = backoff::delay(attempt);
                tracing::info!(
                    "{}: {}; nova tentativa em {}s",
                    sh.label,
                    nvr_api::redact(&reason),
                    wait.as_secs()
                );
                sh.stats.lock().reconnects += 1;
                sh.set_status(StreamStatus::Reconnecting {
                    attempt,
                    retry_at: Instant::now() + wait,
                    reason,
                });
                let until = Instant::now() + wait;
                while Instant::now() < until && !sh.stop.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    sh.set_status(StreamStatus::Stopped);
}

fn open_options() -> Dictionary<'static> {
    let mut d = Dictionary::new();
    d.set("rtsp_transport", "tcp");
    d.set("timeout", "5000000");
    d.set("fflags", "nobuffer");
    d.set("flags", "low_delay");
    d.set("max_delay", "500000");
    d.set("probesize", "500000");
    d.set("analyzeduration", "1000000");
    d
}

fn run_session(sh: &Arc<Shared>, url: &str, opts: &StreamOptions) -> Result<(), SessionError> {
    if !matches!(*sh.status.lock(), StreamStatus::Reconnecting { .. }) {
        sh.set_status(StreamStatus::Connecting);
    }
    sh.touch();
    let interrupt_sh = sh.clone();
    let mut ictx = format::input_with_interrupt_and_dictionary(
        url,
        move || interrupt_sh.should_interrupt(),
        open_options(),
    )
    .map_err(classify)?;

    let stream = ictx
        .streams()
        .best(media::Type::Video)
        .ok_or_else(|| SessionError::Other("stream sem vídeo".into()))?;
    let index = stream.index();
    let mut cctx = codec::context::Context::from_parameters(stream.parameters())
        .map_err(|e| SessionError::Other(e.to_string()))?;
    let codec_name = format!("{:?}", cctx.id());
    cctx.set_flags(codec::Flags::LOW_DELAY);
    let hw_enabled = opts.hwaccel && unsafe { hwdec::enable(cctx.as_mut_ptr()) };
    if !hw_enabled {
        cctx.set_threading(threading::Config {
            kind: threading::Type::Frame,
            count: 4,
        });
    }
    let mut decoder = cctx
        .decoder()
        .video()
        .map_err(|e| SessionError::Other(format!("decodificador: {e}")))?;

    let mut decoded = frame::Video::empty();
    let mut downloaded = frame::Video::empty();
    let mut converted = frame::Video::empty();
    let mut scaler: Option<(scaling::Context, Pixel, u32, u32)> = None;
    let mut window = (Instant::now(), 0u32);
    let mut decode_avg = 0f32;

    loop {
        let mut packet = Packet::empty();
        match packet.read(&mut ictx) {
            Ok(()) => {}
            Err(FfError::Eof) => return Err(SessionError::Other("fim do stream".into())),
            Err(FfError::InvalidData) => continue,
            Err(_) if sh.stop.load(Ordering::Relaxed) => return Ok(()),
            Err(FfError::Exit) => {
                return Err(SessionError::Other(format!(
                    "sem dados há {} s",
                    sh.stall_ms / 1000
                )));
            }
            Err(e) => return Err(classify(e)),
        }
        sh.touch();
        if packet.stream() != index {
            continue;
        }
        let t0 = Instant::now();
        if let Err(e) = decoder.send_packet(&packet) {
            tracing::debug!("{}: pacote rejeitado: {e}", sh.label);
            continue;
        }
        while decoder.receive_frame(&mut decoded).is_ok() {
            let is_hw = hwdec::is_hw_frame(&decoded);
            let src = if is_hw {
                if let Err(e) = hwdec::download(&decoded, &mut downloaded) {
                    tracing::debug!("{}: falha ao copiar da GPU: {e}", sh.label);
                    continue;
                }
                &downloaded
            } else {
                &decoded
            };
            let (full_range, bt709) = hwdec::color_info(src);
            let planes = match hwdec::to_nv12_planes(src) {
                Some(p) => p,
                None => {
                    let (fmt, w, h) = (src.format(), src.width(), src.height());
                    let stale = scaler
                        .as_ref()
                        .is_none_or(|(_, f, sw, shh)| (*f, *sw, *shh) != (fmt, w, h));
                    if stale {
                        let ctx = scaling::Context::get(
                            fmt,
                            w,
                            h,
                            Pixel::NV12,
                            w,
                            h,
                            scaling::Flags::BILINEAR,
                        )
                        .map_err(|e| SessionError::Other(format!("conversão de cor: {e}")))?;
                        scaler = Some((ctx, fmt, w, h));
                    }
                    let (ctx, ..) = scaler.as_mut().expect("scaler criado acima");
                    ctx.run(src, &mut converted)
                        .map_err(|e| SessionError::Other(format!("conversão de cor: {e}")))?;
                    hwdec::to_nv12_planes(&converted).ok_or_else(|| {
                        SessionError::Other("formato de pixel não suportado".into())
                    })?
                }
            };

            let elapsed = t0.elapsed().as_secs_f32() * 1000.0;
            decode_avg = if decode_avg == 0.0 {
                elapsed
            } else {
                decode_avg * 0.9 + elapsed * 0.1
            };

            let (w, h) = (src.width(), src.height());
            let seq = {
                let mut st = sh.stats.lock();
                st.frames += 1;
                st.width = w;
                st.height = h;
                st.hw = is_hw;
                st.decode_ms = decode_avg;
                if st.codec.is_empty() {
                    st.codec = codec_name.clone();
                }
                window.1 += 1;
                let dt = window.0.elapsed().as_secs_f32();
                if dt >= 1.0 {
                    st.fps = window.1 as f32 / dt;
                    window = (Instant::now(), 0);
                }
                st.frames
            };
            sh.slot.publish(Nv12Frame {
                width: w,
                height: h,
                y: planes.0,
                uv: planes.1,
                full_range,
                bt709,
                seq,
                decoded_at: Instant::now(),
            });
            if seq == 1 || !matches!(*sh.status.lock(), StreamStatus::Live) {
                sh.set_status(StreamStatus::Live);
            }
            if let Some(cb) = &opts.on_frame {
                cb();
            }
        }
    }
}
