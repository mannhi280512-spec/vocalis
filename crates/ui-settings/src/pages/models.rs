//! Trang Quản lý Model (Material 3 Expressive): PhoWhisper (khuyên dùng cho tiếng Việt) + Whisper chuẩn,
//! quét & chọn bất kỳ file `.bin` nào trên máy, nhập offline từ file (có SHA-256 tùy chọn),
//! tải model chính thức từ `models.manifest.toml` (HTTP Range resume) và chạy Benchmark RTF.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use core_common::IpcCommand;
use eframe::egui;

use crate::app::SettingsApp;
use crate::downloader::{import_whisper_model_from_file, start_manifest_download};
use crate::theme::{
    ChipTone, m3_card, m3_chip, m3_danger_button, m3_outlined_button, m3_page_header,
    m3_primary_button, m3_progress_bar, m3_subcard, m3_switch, m3_tonal_button,
};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let p = app.palette();
    m3_page_header(
        ui,
        p,
        "Quản lý Model (PhoWhisper & Whisper)",
        "Model Vosk chạy lệnh 100% offline. Với Đọc chính tả tiếng Việt trên CPU tầm trung, PhoWhisper (khuyên dùng cho tiếng Việt) cho độ chính xác dấu vượt trội.",
    );

    // 1. Tiến trình tải đang chạy (nếu có)
    if let Some(dl) = &app.active_download {
        m3_card(
            ui,
            p,
            &format!("Đang tải model {}", dl.model_name),
            None,
            |ui| {
                let pct = if dl.total > 0 {
                    (dl.downloaded as f32 / dl.total as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let label = if dl.verifying {
                    format!("Đang kiểm tra SHA-256 cho {}...", dl.model_name)
                } else {
                    format!(
                        "{:.1} / {:.1} MB ({:.0}%)",
                        dl.downloaded as f64 / 1_048_576.0,
                        dl.total as f64 / 1_048_576.0,
                        pct * 100.0
                    )
                };
                m3_progress_bar(ui, p, pct, &label);
                ui.add_space(8.0);
                if m3_danger_button(ui, p, "Hủy tải (giữ phần đã tải để tiếp tục sau)").clicked()
                {
                    dl.cancel.store(true, Ordering::Release);
                }
            },
        );
    }

    // 2. Các file model `.bin` hiện có trên máy
    let installed_list = app.installed_whisper_models.clone();
    let mut pick_model: Option<String> = None;
    let mut rescan_clicked = false;
    let mut open_dir_clicked = false;

    m3_card(
        ui,
        p,
        "Model Đọc chính tả (.bin) đã có trên máy",
        Some(&format!(
            "Model đang chọn: {}  ·  Thư mục: {}",
            app.settings.dictation.whisper_model,
            app.paths.whisper_models_dir().display()
        )),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                if m3_tonal_button(ui, p, "Quét lại thư mục").clicked() {
                    rescan_clicked = true;
                }
                if m3_outlined_button(ui, p, "Mở thư mục models\\whisper").clicked() {
                    open_dir_clicked = true;
                }
            });
            ui.add_space(8.0);

            if installed_list.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "Chưa tìm thấy file .bin nào. Hãy chép file ggml-phowhisper-*.bin vào thư mục trên hoặc dùng thẻ Nhập model từ file ở bên dưới.",
                    )
                    .color(p.text_secondary),
                );
            } else {
                for item in &installed_list {
                    let is_active = model_matches_active(
                        &app.settings.dictation.whisper_model,
                        &item.file_name,
                    );
                    m3_subcard(ui, p, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&item.file_name);
                            m3_chip(
                                ui,
                                p,
                                &format!("{:.1} MB", item.size_bytes as f64 / 1_048_576.0),
                                ChipTone::Neutral,
                            );
                            if is_active {
                                m3_chip(ui, p, "ĐANG DÙNG", ChipTone::Primary);
                            }
                            if item.is_phowhisper {
                                m3_chip(
                                    ui,
                                    p,
                                    "★ PhoWhisper (khuyên dùng cho tiếng Việt)",
                                    ChipTone::Success,
                                );
                            }
                            if !is_active {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if m3_primary_button(ui, p, "Chọn làm model chính")
                                            .clicked()
                                        {
                                            pick_model = Some(item.file_name.clone());
                                        }
                                    },
                                );
                            }
                        });
                    });
                }
            }
        },
    );

    if rescan_clicked {
        app.refresh_installed_whisper_models();
        app.set_toast(format!(
            "Tìm thấy {} file model .bin trong thư mục whisper.",
            app.installed_whisper_models.len()
        ));
    }
    if open_dir_clicked {
        let dir = app.paths.whisper_models_dir();
        let _ = std::fs::create_dir_all(&dir);
        open_folder_in_explorer(&dir);
    }
    if let Some(chosen) = pick_model {
        app.select_whisper_model(&chosen);
    }

    // 3. Nhập file model PhoWhisper / Whisper (Offline từ máy / USB)
    m3_card(
        ui,
        p,
        "Nhập file model PhoWhisper / Whisper từ máy (Offline / USB)",
        Some(
            "Hỗ trợ mọi file GGML .bin (vd ggml-phowhisper-base-q5_1.bin hoặc ggml-phowhisper-tiny-q5_1.bin) kèm kiểm tra SHA-256 tùy chọn.",
        ),
        |ui| {
            ui.label("Đường dẫn file .bin trên máy / USB:");
            ui.add_sized(
                [ui.available_width().min(560.0), 44.0],
                egui::TextEdit::singleline(&mut app.import_model_path)
                    .hint_text(r"D:\ggml-phowhisper-base-q5_1.bin"),
            );
            ui.add_space(4.0);
            ui.label("SHA-256 kiểm chứng (tùy chọn — để trống nếu bỏ qua):");
            ui.add_sized(
                [ui.available_width().min(560.0), 44.0],
                egui::TextEdit::singleline(&mut app.import_model_sha256)
                    .hint_text("Dán mã SHA-256 để xác minh toàn vẹn file trước khi lưu"),
            );
            ui.add_space(4.0);
            m3_switch(
                ui,
                p,
                &mut app.auto_select_imported,
                "Tự động chọn làm model chính sau khi nhập",
                None,
            );
            ui.add_space(6.0);
            if m3_primary_button(ui, p, "Nhập model từ file (Offline)").clicked() {
                let pth = PathBuf::from(app.import_model_path.trim().trim_matches('"'));
                let exp_sha = app.import_model_sha256.trim();
                let sha_opt = (!exp_sha.is_empty()).then_some(exp_sha);
                match import_whisper_model_from_file(&pth, &app.paths, sha_opt) {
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
        },
    );

    // 4. Danh mục model trong manifest
    let manifest = app.manifest.clone();
    let mut download_target = None;
    let mut select_from_manifest: Option<String> = None;

    m3_card(
        ui,
        p,
        "Danh mục model chuẩn (Manifest)",
        Some("Chỉ cho phép tải trực tiếp từ URL đã kiểm định trong models.manifest.toml."),
        |ui| {
            for m in &manifest {
                let installed = m.is_installed(&app.paths);
                m3_subcard(ui, p, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(&m.name);
                        m3_chip(
                            ui,
                            p,
                            if installed { "ĐÃ CÀI" } else { "CHƯA CÓ" },
                            if installed {
                                ChipTone::Success
                            } else {
                                ChipTone::Neutral
                            },
                        );
                        m3_chip(
                            ui,
                            p,
                            &format!(
                                "{} · ~{:.1} MB · {}",
                                m.lang,
                                m.size_bytes as f64 / 1_048_576.0,
                                m.license
                            ),
                            ChipTone::Neutral,
                        );
                        if m.is_phowhisper() {
                            m3_chip(
                                ui,
                                p,
                                if m.recommended {
                                    "★ PhoWhisper (khuyên dùng cho tiếng Việt)"
                                } else {
                                    "PhoWhisper (tiếng Việt)"
                                },
                                ChipTone::Primary,
                            );
                        }
                    });

                    if let Some(desc) = &m.description {
                        ui.label(egui::RichText::new(desc).size(13.0).color(p.text_secondary));
                    }

                    ui.horizontal_wrapped(|ui| {
                        if m.kind == "whisper" {
                            if installed && m3_primary_button(ui, p, "Chọn làm model chính").clicked()
                            {
                                select_from_manifest = Some(m.display_filename());
                            }
                            if m.is_downloadable() && app.active_download.is_none() {
                                let btn_label = if installed {
                                    "Tải lại & kiểm tra SHA-256"
                                } else {
                                    "Tải model (có Resume)"
                                };
                                if m3_tonal_button(ui, p, btn_label).clicked() {
                                    download_target = Some(m.clone());
                                }
                            } else if !m.is_downloadable() {
                                ui.label(
                                    egui::RichText::new(
                                        "Nguồn GGML cộng đồng — vui lòng nhập file .bin offline ở thẻ trên",
                                    )
                                    .size(12.5)
                                    .color(p.text_secondary),
                                );
                            }
                        }
                    });
                });
            }
        },
    );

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

    // 5. Micro-benchmark RTF
    m3_card(
        ui,
        p,
        "Đo hiệu năng CPU (Micro-Benchmark 5 giây)",
        Some("Đo tốc độ giải mã thực tế (RTF) của model đang chọn trên CPU máy bạn."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                if m3_tonal_button(ui, p, "Chạy Benchmark RTF ngay").clicked() {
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
                    m3_chip(ui, p, "Đang giải mã mẫu 5 giây...", ChipTone::Primary);
                }
            });

            if let Some(res) = &app.last_benchmark {
                ui.add_space(6.0);
                m3_subcard(ui, p, |ui| {
                    ui.label(format!(
                        "Model: {}  ·  RTF = {:.3}  ·  Thời gian giải mã: {} ms",
                        res.model, res.rtf, res.elapsed_ms
                    ));
                    m3_chip(
                        ui,
                        p,
                        &format!("Gợi ý tự động: {}", res.recommend),
                        ChipTone::Success,
                    );
                });
            }
        },
    );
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
