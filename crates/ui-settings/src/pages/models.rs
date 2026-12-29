//! Trang Quản lý Model: hỗ trợ PhoWhisper (khuyên dùng cho tiếng Việt) + Whisper chuẩn,
//! quét & chọn bất kỳ file `.bin` nào trên máy, nhập offline từ file (có kiểm tra SHA-256 tùy chọn),
//! tải model chính thức từ `models.manifest.toml` (HTTP Range resume) và chạy Benchmark RTF.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use core_common::IpcCommand;
use eframe::egui;

use crate::app::SettingsApp;
use crate::downloader::{import_whisper_model_from_file, start_manifest_download};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    ui.heading("Quản lý Model (PhoWhisper tiếng Việt & Whisper chuẩn)");
    ui.add_space(6.0);
    ui.label(
        "• Model Vosk (chế độ Lệnh + Lưới chuột) hoạt động 100% offline.\n• Với Đọc chính tả tiếng Việt trên CPU tầm trung (i3/i5 không GPU rời): PhoWhisper (khuyên dùng cho tiếng Việt) — ưu tiên bản ggml-phowhisper-tiny-q5_1.bin hoặc ggml-phowhisper-base-q5_1.bin.",
    );
    ui.add_space(8.0);

    // 1. Tiến trình tải đang chạy (nếu có)
    if let Some(dl) = &app.active_download {
        ui.group(|ui| {
            let pct = if dl.total > 0 {
                (dl.downloaded as f32 / dl.total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let label = if dl.verifying {
                format!("Đang kiểm tra SHA-256 cho {}...", dl.model_name)
            } else {
                format!(
                    "Đang tải {}: {:.1} / {:.1} MB ({:.0}%)",
                    dl.model_name,
                    dl.downloaded as f64 / 1_048_576.0,
                    dl.total as f64 / 1_048_576.0,
                    pct * 100.0
                )
            };
            ui.add(egui::ProgressBar::new(pct).text(label).desired_height(32.0));
            if ui
                .button("Hủy tải (giữ phần đã tải để tiếp tục sau)")
                .clicked()
            {
                dl.cancel.store(true, Ordering::Release);
            }
        });
        ui.add_space(8.0);
    }

    // 2. Các file model `.bin` hiện có trong thư mục whisper (chọn bất kỳ file nào làm model chính)
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Model Đọc chính tả (.bin) hiện có trên máy");
            if ui.button("Quét lại thư mục").clicked() {
                app.refresh_installed_whisper_models();
                app.set_toast(format!(
                    "Tìm thấy {} file model .bin trong thư mục whisper.",
                    app.installed_whisper_models.len()
                ));
            }
            if ui.button("Mở thư mục models\\whisper").clicked() {
                let dir = app.paths.whisper_models_dir();
                let _ = std::fs::create_dir_all(&dir);
                open_folder_in_explorer(&dir);
            }
        });

        ui.label(format!(
            "Model đang chọn: {}  |  Thư mục cài đặt người dùng: {}",
            app.settings.dictation.whisper_model,
            app.paths.whisper_models_dir().display()
        ));
        ui.add_space(4.0);

        let installed_list = app.installed_whisper_models.clone();
        if installed_list.is_empty() {
            ui.label(
                "Chưa tìm thấy file .bin nào. Hãy chép file ggml-phowhisper-*.bin vào thư mục trên hoặc dùng nút Nhập model từ file ở bên dưới.",
            );
        } else {
            let mut pick_model: Option<String> = None;
            for item in &installed_list {
                let is_active = model_matches_active(
                    &app.settings.dictation.whisper_model,
                    &item.file_name,
                );
                ui.horizontal_wrapped(|ui| {
                    let active_tag = if is_active { "[ĐANG DÙNG] " } else { "" };
                    let pho_tag = if item.is_phowhisper {
                        " · PhoWhisper (khuyên dùng cho tiếng Việt)"
                    } else {
                        ""
                    };
                    ui.strong(format!(
                        "{active_tag}{} ({:.1} MB){pho_tag}",
                        item.file_name,
                        item.size_bytes as f64 / 1_048_576.0
                    ));
                    if !is_active && ui.button("Chọn làm model chính").clicked() {
                        pick_model = Some(item.file_name.clone());
                    }
                });
            }
            if let Some(chosen) = pick_model {
                app.select_whisper_model(&chosen);
            }
        }
    });

    ui.add_space(10.0);

    // 3. Nhập model PhoWhisper / Whisper từ file offline (USB / ổ đĩa máy)
    ui.group(|ui| {
        ui.strong("Nhập file model PhoWhisper / Whisper từ máy (Offline / USB)");
        ui.label(
            "Dán đường dẫn file `.bin` đã tải sẵn (ví dụ `D:\\ggml-phowhisper-base-q5_1.bin` hoặc `D:\\ggml-phowhisper-tiny-q5_1.bin`). File sẽ được chép an toàn vào `%LOCALAPPDATA%\\Vocalis\\models\\whisper\\`.",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Đường dẫn file .bin:");
            ui.add_sized(
                [420.0, 44.0],
                egui::TextEdit::singleline(&mut app.import_model_path)
                    .hint_text(r"D:\ggml-phowhisper-base-q5_1.bin"),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("SHA-256 kiểm chứng (tùy chọn):");
            ui.add_sized(
                [420.0, 44.0],
                egui::TextEdit::singleline(&mut app.import_model_sha256)
                    .hint_text("Để trống nếu bỏ qua, hoặc dán mã SHA-256 để xác minh toàn vẹn"),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut app.auto_select_imported,
                "Tự động chọn làm model chính sau khi nhập",
            );
            if ui.button("Nhập model từ file (Offline)").clicked() {
                let p = PathBuf::from(app.import_model_path.trim().trim_matches('"'));
                let exp_sha = app.import_model_sha256.trim();
                let sha_opt = (!exp_sha.is_empty()).then_some(exp_sha);
                match import_whisper_model_from_file(&p, &app.paths, sha_opt) {
                    Ok((dst, sha)) => {
                        let fname = dst
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        app.refresh_installed_whisper_models();
                        if app.auto_select_imported && !fname.is_empty() {
                            app.select_whisper_model(&fname);
                        }
                        app.set_toast(format!(
                            "Đã nhập thành công {fname} (SHA-256: {}...). Bấm Lưu & Áp dụng để dùng ngay!",
                            &sha[..16.min(sha.len())]
                        ));
                        app.import_model_path.clear();
                        app.import_model_sha256.clear();
                    }
                    Err(err) => {
                        app.set_toast(format!("Lỗi nhập file: {err}"));
                    }
                }
            }
        });
    });

    ui.add_space(10.0);
    ui.separator();

    // 4. Danh sách model chuẩn trong manifest (PhoWhisper + Whisper + Vosk)
    ui.heading("Danh mục model trong manifest");
    let manifest = app.manifest.clone();
    let mut download_target = None;
    let mut select_from_manifest: Option<String> = None;

    for m in &manifest {
        let installed = m.is_installed(&app.paths);
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                let badge = if installed {
                    "[ĐÃ CÀI]"
                } else {
                    "[CHƯA CÓ]"
                };
                let rec_badge = if m.is_phowhisper() {
                    if m.recommended {
                        " ★ PhoWhisper (khuyên dùng cho tiếng Việt)"
                    } else {
                        " · PhoWhisper (tiếng Việt)"
                    }
                } else {
                    ""
                };
                ui.strong(format!(
                    "{badge} {} ({} / {}){rec_badge}",
                    m.name, m.kind, m.lang
                ));
                ui.label(format!(
                    "~{:.1} MB · License: {}",
                    m.size_bytes as f64 / 1_048_576.0,
                    m.license
                ));
            });

            if let Some(desc) = &m.description {
                ui.label(desc);
            }

            ui.horizontal_wrapped(|ui| {
                ui.label(format!("Đường dẫn: {}", m.local_path(&app.paths).display()));
                if m.kind == "whisper" {
                    if installed && ui.button("Chọn làm model chính").clicked() {
                        select_from_manifest = Some(m.display_filename());
                    }
                    if m.is_downloadable() && app.active_download.is_none() {
                        let btn_label = if installed {
                            "Tải lại & kiểm tra SHA-256"
                        } else {
                            "Tải model (có Resume)"
                        };
                        if ui.button(btn_label).clicked() {
                            download_target = Some(m.clone());
                        }
                    } else if !m.is_downloadable() {
                        ui.label(
                            "(Nguồn GGML cộng đồng — vui lòng nhập file .bin offline ở mục trên)",
                        );
                    }
                }
            });
        });
        ui.add_space(4.0);
    }

    if let Some(fname) = select_from_manifest {
        app.select_whisper_model(&fname);
    }

    if let Some(model) = download_target {
        match start_manifest_download(model, app.paths.clone(), ctx.clone()) {
            Ok(active) => {
                app.set_toast(format!("Bắt đầu tải {}...", active.model_name));
                app.active_download = Some(active);
            }
            Err(err) => {
                app.set_toast(format!("Không thể tải: {err}"));
            }
        }
    }

    ui.add_space(10.0);
    ui.separator();

    // 5. Micro-benchmark RTF
    ui.heading("Đo hiệu năng CPU (Micro-Benchmark 5 giây)");
    ui.horizontal_wrapped(|ui| {
        if ui.button("Chạy Benchmark RTF với model hiện tại").clicked() {
            if app.ipc.is_connected() {
                let model = app.settings.dictation.whisper_model.clone();
                let id = app.ipc.send(IpcCommand::RunBenchmark { model });
                app.pending.track(id, "benchmark");
                app.benchmark_running = true;
                app.set_toast(
                    "Đang chạy micro-benchmark Whisper/PhoWhisper (có thể mất vài giây)...",
                );
            } else {
                app.set_toast("Cần mở vocalis.exe để chạy benchmark trên engine.");
            }
        }
        if app.benchmark_running {
            ui.label("Đang giải mã mẫu âm thanh 5 giây...");
        }
    });

    if let Some(res) = &app.last_benchmark {
        ui.add_space(4.0);
        ui.group(|ui| {
            ui.label(format!(
                "Model: {} · RTF = {:.3} (thời gian giải mã: {} ms)",
                res.model, res.rtf, res.elapsed_ms
            ));
            ui.strong(format!("Gợi ý tự động: {}", res.recommend));
        });
    }
}

fn model_matches_active(configured: &str, file_name: &str) -> bool {
    let cfg = configured.trim().to_ascii_lowercase();
    let fname = file_name.trim().to_ascii_lowercase();
    if cfg == fname {
        return true;
    }
    let normalized = if cfg.ends_with(".bin") {
        cfg
    } else if cfg.starts_with("ggml-") {
        format!("{cfg}.bin")
    } else {
        format!("ggml-{cfg}.bin")
    };
    normalized == fname
}

fn open_folder_in_explorer(dir: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
    }
}
