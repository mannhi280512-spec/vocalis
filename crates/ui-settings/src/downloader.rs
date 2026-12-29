//! Trình tải & nhập model cho Settings (`vocalis-settings.exe`).
//! - Chỉ chấp nhận tải các URL được ghim trong `assets/models.manifest.toml` (ADR-07).
//! - Hỗ trợ resume bằng HTTP Range (`.part`), hủy tải tức thời và kiểm tra SHA-256 bắt buộc.
//! - Hỗ trợ "Nhập model từ file" (USB/offline) có tính SHA-256.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use core_common::VocalisPaths;
use crossbeam_channel::{Receiver, Sender, bounded};
use eframe::egui;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const MODELS_MANIFEST_TOML: &str = include_str!("../../../assets/models.manifest.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct ManifestFile {
    #[serde(default)]
    pub model: Vec<ManifestModel>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ManifestModel {
    pub name: String,
    pub kind: String, // "vosk" | "whisper"
    pub lang: String,
    pub url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub license: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub recommended: bool,
}

/// Thông tin một file model `.bin` Whisper/PhoWhisper được phát hiện trên máy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledWhisperModel {
    pub file_name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub is_phowhisper: bool,
}

impl ManifestModel {
    #[must_use]
    pub fn is_downloadable(&self) -> bool {
        self.kind == "whisper" && !self.url.trim().is_empty()
    }

    #[must_use]
    pub fn is_phowhisper(&self) -> bool {
        self.name.to_ascii_lowercase().contains("phowhisper")
    }

    #[must_use]
    pub fn display_filename(&self) -> String {
        self.filename
            .clone()
            .unwrap_or_else(|| format!("{}.bin", self.name))
    }

    #[must_use]
    pub fn local_path(&self, paths: &VocalisPaths) -> PathBuf {
        if self.kind == "whisper" {
            let fname = self.display_filename();
            paths
                .resolve_model_path("whisper", &fname)
                .unwrap_or_else(|| paths.whisper_models_dir().join(fname))
        } else {
            paths
                .resolve_model_path("vosk", &self.name)
                .unwrap_or_else(|| paths.vosk_models_dir().join(&self.name))
        }
    }

    #[must_use]
    pub fn target_install_path(&self, paths: &VocalisPaths) -> PathBuf {
        if self.kind == "whisper" {
            let fname = self
                .filename
                .clone()
                .unwrap_or_else(|| format!("{}.bin", self.name));
            paths.whisper_models_dir().join(fname)
        } else {
            paths.vosk_models_dir().join(&self.name)
        }
    }

    #[must_use]
    pub fn is_installed(&self, paths: &VocalisPaths) -> bool {
        let p = self.local_path(paths);
        if self.kind == "whisper" {
            p.is_file()
        } else {
            p.is_dir()
        }
    }
}

#[must_use]
pub fn load_manifest() -> Vec<ManifestModel> {
    toml::from_str::<ManifestFile>(MODELS_MANIFEST_TOML)
        .map(|m| m.model)
        .unwrap_or_default()
}

/// Cập nhật tiến độ gửi từ thread tải model lên UI.
#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Progress {
        downloaded: u64,
        total: u64,
    },
    Verifying,
    Finished {
        model_name: String,
        path: PathBuf,
        sha256: String,
    },
    Cancelled {
        model_name: String,
    },
    Error {
        model_name: String,
        message: String,
    },
}

pub struct ActiveDownload {
    pub model_name: String,
    pub cancel: Arc<AtomicBool>,
    pub rx: Receiver<DownloadEvent>,
    pub downloaded: u64,
    pub total: u64,
    pub verifying: bool,
}

/// Bắt đầu tải một model Whisper có trong manifest (resume qua `.part` + HTTP Range + SHA-256).
pub fn start_manifest_download(
    model: ManifestModel,
    paths: VocalisPaths,
    ctx: egui::Context,
) -> Result<ActiveDownload, String> {
    // Ràng buộc bảo mật ADR-07: chỉ cho phép tải URL có chính xác trong `models.manifest.toml`.
    let allowed = load_manifest();
    let verified = allowed
        .into_iter()
        .find(|m| m.name == model.name && m.url == model.url)
        .ok_or_else(|| "URL không nằm trong danh sách models.manifest.toml".to_string())?;

    if verified.kind != "whisper" {
        return Err(
            "Model Vosk đã được đóng gói sẵn trong bộ cài (hoặc dùng scripts/fetch-deps.ps1)."
                .to_string(),
        );
    }

    if verified.url.trim().is_empty() {
        return Err(
            "Model này dùng chế độ nhập offline: hãy tải/chuyển đổi file .bin rồi bấm \"Nhập model từ file\" ở bên dưới."
                .to_string(),
        );
    }

    let (tx, rx) = bounded::<DownloadEvent>(64);
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_bg = Arc::clone(&cancel);
    let name_clone = verified.name.clone();
    let total_hint = verified.size_bytes;

    thread::Builder::new()
        .name(format!("vocalis-dl-{}", verified.name))
        .spawn(move || {
            run_download_task(verified, paths, cancel_bg, tx, ctx);
        })
        .map_err(|e| e.to_string())?;

    Ok(ActiveDownload {
        model_name: name_clone,
        cancel,
        rx,
        downloaded: 0,
        total: total_hint,
        verifying: false,
    })
}

fn run_download_task(
    model: ManifestModel,
    paths: VocalisPaths,
    cancel: Arc<AtomicBool>,
    tx: Sender<DownloadEvent>,
    ctx: egui::Context,
) {
    let send = |ev: DownloadEvent| {
        let _ = tx.try_send(ev);
        ctx.request_repaint();
    };

    if let Err(e) = fs::create_dir_all(paths.whisper_models_dir()) {
        send(DownloadEvent::Error {
            model_name: model.name,
            message: format!("Không tạo được thư mục model: {e}"),
        });
        return;
    }

    let final_path = model.target_install_path(&paths);
    let part_path = final_path.with_extension("bin.part");
    let existing_len = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);

    let agent_cfg = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .build();
    let agent: ureq::Agent = agent_cfg.into();

    let mut req = agent.get(&model.url);
    if existing_len > 0 {
        req = req.header("Range", format!("bytes={existing_len}-"));
    }

    let mut resp = match req.call() {
        Ok(r) => r,
        Err(e) => {
            send(DownloadEvent::Error {
                model_name: model.name,
                message: format!("Lỗi kết nối tải model: {e}"),
            });
            return;
        }
    };

    let status = resp.status().as_u16();
    let (mut file, mut downloaded) = if status == 206 && existing_len > 0 {
        match OpenOptions::new().append(true).open(&part_path) {
            Ok(f) => (f, existing_len),
            Err(e) => {
                send(DownloadEvent::Error {
                    model_name: model.name,
                    message: format!("Không mở được file .part để tiếp tục: {e}"),
                });
                return;
            }
        }
    } else {
        match File::create(&part_path) {
            Ok(f) => (f, 0_u64),
            Err(e) => {
                send(DownloadEvent::Error {
                    model_name: model.name,
                    message: format!("Không tạo được file .part: {e}"),
                });
                return;
            }
        }
    };

    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());
    let total = content_len
        .map(|cl| downloaded + cl)
        .unwrap_or(model.size_bytes);

    let mut reader = resp.body_mut().as_reader();
    let mut buf = vec![0_u8; 64 * 1024];
    let mut last_emit = downloaded;

    loop {
        if cancel.load(Ordering::Acquire) {
            send(DownloadEvent::Cancelled {
                model_name: model.name,
            });
            return;
        }
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = file.write_all(&buf[..n]) {
                    send(DownloadEvent::Error {
                        model_name: model.name,
                        message: format!("Lỗi ghi đĩa: {e}"),
                    });
                    return;
                }
                downloaded += n as u64;
                if downloaded.saturating_sub(last_emit) >= 256 * 1024 || downloaded == total {
                    last_emit = downloaded;
                    send(DownloadEvent::Progress { downloaded, total });
                }
            }
            Err(e) => {
                send(DownloadEvent::Error {
                    model_name: model.name,
                    message: format!("Đứt kết nối khi tải (có thể bấm Tải lại để tiếp tục): {e}"),
                });
                return;
            }
        }
    }

    if let Err(e) = file.flush() {
        send(DownloadEvent::Error {
            model_name: model.name,
            message: format!("Lỗi flush file: {e}"),
        });
        return;
    }
    drop(file);

    send(DownloadEvent::Verifying);

    let actual_sha = match sha256_file(&part_path) {
        Ok(h) => h,
        Err(e) => {
            send(DownloadEvent::Error {
                model_name: model.name,
                message: format!("Không tính được SHA-256: {e}"),
            });
            return;
        }
    };

    let expected = model.sha256.trim().to_ascii_lowercase();
    if !expected.is_empty() && expected != "tbd" && actual_sha != expected {
        let _ = fs::remove_file(&part_path);
        send(DownloadEvent::Error {
            model_name: model.name,
            message: format!(
                "Sai checksum SHA-256! Mong đợi {expected}, thực tế {actual_sha}. Đã xóa file hỏng."
            ),
        });
        return;
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    if let Err(e) = fs::rename(&part_path, &final_path) {
        send(DownloadEvent::Error {
            model_name: model.name,
            message: format!("Không đổi tên file hoàn tất: {e}"),
        });
        return;
    }

    send(DownloadEvent::Finished {
        model_name: model.name,
        path: final_path,
        sha256: actual_sha,
    });
}

/// Quét tất cả các file `.bin` hiện có trong thư mục model Whisper (ưu tiên PhoWhisper lên đầu).
#[must_use]
pub fn scan_installed_whisper_models(paths: &VocalisPaths) -> Vec<InstalledWhisperModel> {
    let mut dirs = vec![paths.whisper_models_dir(), PathBuf::from("models/whisper")];
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        dirs.push(exe_dir.join("models").join("whisper"));
    }

    let mut seen = std::collections::BTreeSet::<String>::new();
    let mut found = Vec::new();

    for dir in dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case("bin") {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()).map(String::from)
            else {
                continue;
            };
            let key = file_name.to_ascii_lowercase();
            if !seen.insert(key.clone()) {
                continue;
            }
            let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let is_phowhisper = key.contains("phowhisper");
            found.push(InstalledWhisperModel {
                file_name,
                path,
                size_bytes,
                is_phowhisper,
            });
        }
    }

    found.sort_by(|a, b| {
        b.is_phowhisper.cmp(&a.is_phowhisper).then_with(|| {
            a.file_name
                .to_ascii_lowercase()
                .cmp(&b.file_name.to_ascii_lowercase())
        })
    });
    found
}

/// Nhập model Whisper/PhoWhisper từ file `.bin` có sẵn (USB/offline) vào `%LOCALAPPDATA%\Vocalis\models\whisper\`.
/// Nếu `expected_sha256` không rỗng, sẽ kiểm tra khớp SHA-256 trước khi hoàn tất nhập.
pub fn import_whisper_model_from_file(
    src_path: &Path,
    paths: &VocalisPaths,
    expected_sha256: Option<&str>,
) -> Result<(PathBuf, String), String> {
    if !src_path.is_file() {
        return Err(format!("Không tìm thấy file: {}", src_path.display()));
    }
    let file_name = src_path
        .file_name()
        .ok_or_else(|| "Đường dẫn file không hợp lệ".to_string())?;
    let is_bin = src_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("bin"));
    if !is_bin {
        return Err("Chỉ hỗ trợ file model GGML có phần mở rộng .bin".to_string());
    }
    let whisper_dir = paths.whisper_models_dir();
    fs::create_dir_all(&whisper_dir).map_err(|e| format!("Không tạo được thư mục whisper: {e}"))?;

    let dst = whisper_dir.join(file_name);
    let tmp = dst.with_extension("bin.importing");
    fs::copy(src_path, &tmp).map_err(|e| format!("Lỗi sao chép file model: {e}"))?;
    let sha = sha256_file(&tmp).map_err(|e| format!("Lỗi tính SHA-256: {e}"))?;

    if let Some(exp) = expected_sha256.map(|s| s.trim().to_ascii_lowercase())
        && !exp.is_empty()
        && exp != "tbd"
        && sha != exp
    {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Sai checksum SHA-256! Mong đợi {exp}, thực tế {sha}. Đã hủy nhập file."
        ));
    }

    if dst.exists() {
        let _ = fs::remove_file(&dst);
    }
    fs::rename(&tmp, &dst).map_err(|e| format!("Lỗi lưu file model: {e}"))?;
    Ok((dst, sha))
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}
