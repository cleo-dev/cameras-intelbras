//! Fase 0: abre N streams sem interface e mede fps, decodificação, CPU e RAM.
//!
//! cargo run --release -p video --example bench -- --host 192.168.3.96 --user app --channels 1-8 --subtype 1 --secs 120 [--sw]
//!
//! A CPU é mostrada como no Gerenciador de Tarefas (100% = todos os núcleos).

use std::time::{Duration, Instant};

use nvr_api::{Subtype, rtsp_url};
use sysinfo::{Pid, ProcessesToUpdate, System};
use video::{StreamHandle, StreamOptions, StreamStatus};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn parse_channels(s: &str) -> anyhow::Result<Vec<u32>> {
    let mut out = Vec::new();
    for part in s.split(',') {
        match part.split_once('-') {
            Some((a, b)) => out.extend(a.trim().parse::<u32>()?..=b.trim().parse::<u32>()?),
            None => out.push(part.trim().parse()?),
        }
    }
    Ok(out)
}

fn status_text(s: &StreamStatus) -> String {
    match s {
        StreamStatus::Connecting => "conectando".into(),
        StreamStatus::Live => "ao vivo".into(),
        StreamStatus::Reconnecting {
            attempt, reason, ..
        } => format!("reconectando #{attempt} ({reason})"),
        StreamStatus::AuthFailed => "SENHA RECUSADA".into(),
        StreamStatus::Forbidden => "SEM PERMISSÃO".into(),
        StreamStatus::Stopped => "parado".into(),
    }
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber_init();
    let args: Vec<String> = std::env::args().collect();
    let host = arg(&args, "--host").unwrap_or_else(|| "192.168.3.96".into());
    let user = arg(&args, "--user").unwrap_or_else(|| "admin".into());
    let port: u16 = arg(&args, "--rtsp-port").map_or(Ok(554), |p| p.parse())?;
    let channels = parse_channels(&arg(&args, "--channels").unwrap_or_else(|| "1-8".into()))?;
    let subtype = match arg(&args, "--subtype").as_deref() {
        Some("0") => Subtype::Main,
        _ => Subtype::Extra,
    };
    let secs: u64 = arg(&args, "--secs").map_or(Ok(60), |s| s.parse())?;
    let hwaccel = !args.iter().any(|a| a == "--sw");
    // --url: testa com um arquivo ou outra URL, sem gravador (ex.: validar o D3D11VA).
    let direct_url = arg(&args, "--url");
    let password = match direct_url {
        Some(_) => String::new(),
        None => rpassword::prompt_password(format!("Senha de {user}@{host}: "))?,
    };

    let opts = StreamOptions {
        hwaccel,
        ..Default::default()
    };
    let start = Instant::now();
    let streams: Vec<StreamHandle> = channels
        .iter()
        .map(|&ch| {
            StreamHandle::spawn(
                format!(
                    "CAM {ch} {}",
                    if subtype == Subtype::Main {
                        "principal"
                    } else {
                        "extra"
                    }
                ),
                direct_url
                    .clone()
                    .unwrap_or_else(|| rtsp_url(&host, port, &user, &password, ch, subtype)),
                opts.clone(),
            )
        })
        .collect();
    drop(password);

    let mut first_frame: Vec<Option<Duration>> = vec![None; streams.len()];
    let pid = Pid::from_u32(std::process::id());
    let mut sys = System::new().map_err(|e| anyhow::anyhow!("sysinfo: {e:?}"))?;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let mut mem_start = None;

    while start.elapsed() < Duration::from_secs(secs) {
        std::thread::sleep(Duration::from_secs(2));
        sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        let (cpu, mem_mb) = sys
            .process(pid)
            .map(|p| (p.cpu_usage() / cores, p.memory() as f64 / 1_048_576.0))
            .unwrap_or_default();
        let mem_start = *mem_start.get_or_insert(mem_mb);

        println!(
            "\n--- {:>4}s | CPU {:5.1}% | RAM {:6.1} MB (início {:.1}) ---",
            start.elapsed().as_secs(),
            cpu,
            mem_mb,
            mem_start
        );
        for (i, s) in streams.iter().enumerate() {
            let st = s.stats();
            if st.frames > 0 && first_frame[i].is_none() {
                first_frame[i] = Some(start.elapsed());
            }
            println!(
                "{:<16} {:<10} {:>4}x{:<4} {:>5.1} fps  {:>5.1} ms  {:<3}  1º quadro {:<7} reconexões {}  {}",
                s.label(),
                st.codec,
                st.width,
                st.height,
                st.fps,
                st.decode_ms,
                if st.hw { "HW" } else { "SW" },
                first_frame[i].map_or("-".into(), |d| format!("{:.1}s", d.as_secs_f32())),
                st.reconnects,
                status_text(&s.status()),
            );
        }
    }
    Ok(())
}

fn tracing_subscriber_init() {
    use tracing_subscriber::EnvFilter;
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .try_init();
}
