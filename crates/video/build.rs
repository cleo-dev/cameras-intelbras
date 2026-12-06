//! Copia as DLLs do FFmpeg para a pasta dos executáveis (target/<perfil> e examples).

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    let Ok(ffmpeg) = std::env::var("FFMPEG_DIR") else {
        return;
    };
    let bin = PathBuf::from(ffmpeg).join("bin");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let target = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| root.join("target"));
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".into());
    let dirs = [
        target.join(&profile),
        target.join(&profile).join("examples"),
        target.join(&profile).join("deps"),
    ];
    let Ok(entries) = std::fs::read_dir(&bin) else {
        println!(
            "cargo:warning=DLLs do FFmpeg não encontradas em {}",
            bin.display()
        );
        return;
    };
    let dlls: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dll")))
        .collect();
    for dir in &dirs {
        let _ = std::fs::create_dir_all(dir);
        for dll in &dlls {
            let dest = dir.join(dll.file_name().unwrap());
            let fresh =
                dest.metadata().ok().map(|m| m.len()) == dll.metadata().ok().map(|m| m.len());
            if !fresh {
                let _ = std::fs::copy(dll, &dest);
            }
        }
    }
}
