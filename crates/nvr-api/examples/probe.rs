//! Fase 0: testa cada endpoint da API HTTP no gravador real.
//!
//! cargo run -p nvr-api --example probe -- --host 192.168.3.96 --user app [--http-port 80] [--save DIR]
//!
//! A senha é pedida no terminal. Com --save, grava as respostas brutas em DIR
//! (sem credenciais) para servir de fixture dos testes.

use std::path::PathBuf;

use nvr_api::{NvrClient, NvrConfig, NvrError, Subtype, kv, redact, rtsp_url};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn report<T>(label: &str, r: &Result<T, NvrError>, ok: impl FnOnce(&T) -> String) {
    match r {
        Ok(v) => println!("[ OK  ] {label}: {}", ok(v)),
        Err(e) => println!("[FALHA] {label}: {e}"),
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let host = arg(&args, "--host").unwrap_or_else(|| "192.168.3.96".into());
    let user = arg(&args, "--user").unwrap_or_else(|| "admin".into());
    let http_port: u16 = arg(&args, "--http-port").map_or(Ok(80), |p| p.parse())?;
    let save = arg(&args, "--save").map(PathBuf::from);
    let password = rpassword::prompt_password(format!("Senha de {user}@{host}: "))?;

    let client = NvrClient::new(NvrConfig {
        host: host.clone(),
        http_port,
        rtsp_port: 554,
        user: user.clone(),
        password: password.clone(),
    })?;

    if let Some(dir) = &save {
        std::fs::create_dir_all(dir)?;
    }
    let dump = |file: &str, body: &str| {
        if let Some(dir) = &save {
            let _ = std::fs::write(dir.join(file), body);
        }
    };

    let version = client.software_version();
    report("Versão (Digest + magicBox)", &version, |v| v.clone());
    if matches!(version, Err(NvrError::AuthFailed)) {
        println!("Parando aqui para não bloquear o usuário no gravador.");
        return Ok(());
    }

    for name in ["ChannelTitle", "Encode", "VideoColor"] {
        let raw = client.get_config_raw(name);
        report(&format!("configManager {name}"), &raw, |b| {
            format!("{} linhas", kv::parse(b).len())
        });
        if let Ok(b) = &raw {
            dump(&format!("{name}.txt"), b);
        }
    }

    report("Canais", &client.channels(), |c| {
        c.iter()
            .map(|c| format!("{}={}", c.number, c.name))
            .collect::<Vec<_>>()
            .join(", ")
    });
    report("Encode", &client.encode(), |e| {
        e.iter()
            .filter_map(|e| {
                let m = e.main.as_ref()?;
                let x = e.extra.as_ref();
                Some(format!(
                    "\n          CAM {}: principal {} {}x{} {}kbps | extra {}",
                    e.number,
                    m.codec,
                    m.width,
                    m.height,
                    m.bitrate_kbps,
                    x.map(|x| format!("{} {}x{}", x.codec, x.width, x.height))
                        .unwrap_or("-".into())
                ))
            })
            .collect::<String>()
    });

    let vl = client.get_text("/cgi-bin/eventManager.cgi?action=getEventIndexes&code=VideoLoss");
    report("VideoLoss (bruto)", &vl, |b| {
        b.trim().replace("\r\n", " | ")
    });
    if let Ok(b) = &vl {
        dump("VideoLoss.txt", b);
    }
    report("VideoLoss (canais sem sinal)", &client.video_loss(), |v| {
        format!("{v:?}")
    });

    let snap = client.snapshot(1);
    report("Snapshot CAM 1", &snap, |b| format!("{} bytes", b.len()));
    if let Ok(b) = &snap {
        std::fs::write("snapshot_cam1.jpg", b)?;
        println!("          salvo em snapshot_cam1.jpg");
    }

    let url = rtsp_url(&host, 554, &user, &password, 1, Subtype::Extra);
    println!("\nRTSP para o VLC/bench: {}", redact(&url));
    Ok(())
}
