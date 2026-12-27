use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const VOSK_RUNTIME_DLLS: &[&str] = &[
    "libvosk.dll",
    "libgcc_s_seh-1.dll",
    "libstdc++-6.dll",
    "libwinpthread-1.dll",
];

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("crates/core-stt should be 2 levels under workspace root");
    let vosk_dir = workspace_root.join("third_party").join("vosk");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", vosk_dir.display());

    if !vosk_dir.exists() {
        println!(
            "cargo:warning=third_party/vosk not found at {}. Run scripts/fetch-deps.ps1 first.",
            vosk_dir.display()
        );
        return;
    }

    println!("cargo:rustc-link-search=native={}", vosk_dir.display());

    if let Ok(out_dir) = env::var("OUT_DIR") {
        let out_path = PathBuf::from(out_dir);
        if let Some(profile_dir) = find_profile_dir(&out_path) {
            for sub in [None, Some("deps"), Some("examples")] {
                let target_dir = match sub {
                    Some(name) => profile_dir.join(name),
                    None => profile_dir.to_path_buf(),
                };
                if fs::create_dir_all(&target_dir).is_ok() {
                    copy_dlls(&vosk_dir, &target_dir);
                }
            }
        }
    }
}

fn find_profile_dir(out_dir: &Path) -> Option<&Path> {
    out_dir
        .ancestors()
        .find(|p| p.file_name().and_then(|n| n.to_str()) == Some("build"))
        .and_then(Path::parent)
}

fn copy_dlls(src_dir: &Path, dst_dir: &Path) {
    for dll in VOSK_RUNTIME_DLLS {
        let src = src_dir.join(dll);
        let dst = dst_dir.join(dll);
        if !src.exists() {
            println!("cargo:warning=Missing Vosk runtime DLL: {}", src.display());
            continue;
        }
        let needs_copy = match (fs::metadata(&src), fs::metadata(&dst)) {
            (Ok(s), Ok(d)) => s.len() != d.len(),
            (Ok(_), Err(_)) => true,
            _ => false,
        };
        if needs_copy {
            let _ = fs::copy(&src, &dst);
        }
    }
}
