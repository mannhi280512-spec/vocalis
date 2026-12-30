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
        .expect("app/ should be inside workspace root");
    let vosk_dir = workspace_root.join("third_party").join("vosk");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", vosk_dir.display());
    println!("cargo:rerun-if-env-changed=VOCALIS_UIACCESS");
    println!("cargo:rerun-if-env-changed=VOCALIS_ADMIN");

    // Nhúng Windows manifest (PerMonitorV2):
    // - VOCALIS_UIACCESS=1 -> app.uiaccess.manifest (asInvoker + uiAccess="true", cần ký số & cài trong %ProgramFiles%)
    // - VOCALIS_ADMIN=1    -> app.admin.manifest (requireAdministrator, điều khiển cửa sổ Admin không cần chứng chỉ ký số)
    // - Mặc định           -> app.manifest (asInvoker, quyền người dùng thường)
    let use_uiaccess = env::var("VOCALIS_UIACCESS").as_deref() == Ok("1");
    let use_admin = env::var("VOCALIS_ADMIN").as_deref() == Ok("1");
    let manifest_name = if use_uiaccess {
        "app.uiaccess.manifest"
    } else if use_admin {
        "app.admin.manifest"
    } else {
        "app.manifest"
    };
    let manifest_path = workspace_root.join("assets").join(manifest_name);
    println!("cargo:rerun-if-changed={}", manifest_path.display());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && manifest_path.exists()
    {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest_path.display()
        );
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
    }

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
            copy_dlls(&vosk_dir, profile_dir);
            let deps_dir = profile_dir.join("deps");
            if deps_dir.exists() {
                copy_dlls(&vosk_dir, &deps_dir);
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
        if needs_copy && let Err(err) = fs::copy(&src, &dst) {
            println!(
                "cargo:warning=Failed to copy {} to {}: {}",
                src.display(),
                dst.display(),
                err
            );
        }
    }
}
