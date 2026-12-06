# Câmeras

App Windows em Rust para ver ao vivo as câmeras do gravador Intelbras MHDX 3108 na rede local.
Requisitos e decisões: `Requisitos — App desktop de câmeras (Intelbras MHDX 3108).md`.

## Preparar o ambiente (uma vez)

1. Rust (`winget install Rustlang.Rustup`) e Build Tools do VS 2022 com o workload **C++**.
2. LLVM (`winget install LLVM.LLVM`), usado pelo bindgen do FFmpeg.
3. `pwsh scripts/setup-ffmpeg.ps1`: baixa o FFmpeg 9.0 LGPL shared para `third_party/ffmpeg`.

Rode o `cargo` pelo PowerShell. No Git Bash, o `link` do coreutils fica na frente do `link.exe` do MSVC.

## Estrutura

| Crate | Função |
| --- | --- |
| `crates/nvr-api` | API HTTP do gravador (Digest), parser `table.X=Y`, URL RTSP, remoção de credenciais em logs |
| `crates/video` | RTSP → FFmpeg (D3D11VA, com software como alternativa) → quadros NV12; reconexão com backoff |
| `crates/app` | Interface (eframe/egui + wgpu): grade, ampliação, zoom, foto, ajustes de imagem |

## Fase 0: testes no gravador real

```powershell
# API HTTP: versão, canais, codecs, VideoLoss, foto
cargo run -p nvr-api --example probe -- --host <ip-do-gravador> --user <usuario> --save crates/nvr-api/tests/fixtures

# 8 streams extras sem interface: fps, decodificação HW/SW, CPU e RAM
cargo run --release -p video --example bench -- --host <ip-do-gravador> --user <usuario> --channels 1-8 --subtype 1 --secs 120
cargo run --release -p video --example bench -- --host <ip-do-gravador> --user <usuario> --channels 1 --subtype 0 --secs 60
```

## App

```powershell
cargo run --release -p app
```

| Ação | Como |
| --- | --- |
| Ampliar e voltar | Duplo clique; Esc volta |
| Tela cheia | F11 |
| Páginas da grade | PgUp / PgDn |
| Zoom digital | Roda do mouse sobre a câmera; arrastar move; tecla 0 restaura |
| Reordenar | Arrastar uma câmera sobre outra |
| Foto, ajustes, ocultar | Botão direito na câmera |
| Diagnóstico | F3 (codec, resolução, fps, HW/SW, reconexões) |

Arquivos do app:

| O quê | Onde |
| --- | --- |
| Configuração | `%APPDATA%\Cameras\config\config.toml` |
| Senha | Gerenciador de Credenciais do Windows (serviço `Cameras`) |
| Logs | `%LOCALAPPDATA%\Cameras\data\logs` |
| Fotos | `Imagens\Cameras` |

### Modo de teste sem gravador

```powershell
$env:CAMERAS_TEST_URL = "C:\caminho\video.mp4"   # fonte de todos os canais
$env:CAMERAS_TEST_GRID = "9"                     # 1, 4 ou 9
$env:CAMERAS_TEST_SHOT = "C:\caminho\print.png"  # opcional: print após 6 s, depois fecha
cargo run --release -p app
```
