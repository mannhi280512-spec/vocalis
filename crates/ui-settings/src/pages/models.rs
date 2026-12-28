//! Trang Quản lý Model: xem trạng thái model Vosk/Whisper, tải model từ `models.manifest.toml`
//! (có resume HTTP Range, hủy tải, kiểm tra SHA-256), nhập model từ file USB/offline và chạy Benchmark RTF.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use core_common::IpcCommand;
use eframe::egui;

use crate::app::SettingsApp;
use crate::downloader::{import_whisper_model_from_file, start_manifest_download};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    ui.heading("Quản lý Model (Offline & Tải tùy chọn)");
    ui.add_space(6.0);
    ui.label(
        "Model Vosk (chế độ Lệnh + Lưới chuột) hoạt động hoàn toàn offline. Model Whisper dùng cho Đọc chính tả — chỉ tải khi bạn chủ động bấm nút Tải hoặc Nhập từ USB.",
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

    // 2. Danh sách model trong manifest
    let manifest = app.manifest.clone();
    let mut download_target = None;
    for m in &manifest {
        let installed = m.is_installed(&app.paths);
        ui.group(|ui| {
            ui.horizontal(|ui| {
                let badge = if installed {
                    "[ĐÃ CÀI]"
                } else {
                    "[CHƯA CÓ]"
                };
                ui.strong(format!("{badge} {} ({} / {})", m.name, m.kind, m.lang));
                ui.label(format!(
                    "~{:.1} MB · License: {}",
                    m.size_bytes as f64 / 1_048_576.0,
                    m.license
                ));
            });

            ui.horizontal(|ui| {
                ui.label(format!("Đường dẫn: {}", m.local_path(&app.paths).display()));
                if m.kind == "whisper" && app.active_download.is_none() {
                    let btn_label = if installed {
                        "Tải lại & kiểm tra SHA-256"
                    } else {
                        "Tải model (có Resume)"
                    };
                    if ui.button(btn_label).clicked() {
                        download_target = Some(m.clone());
                    }
                }
            });
        });
        ui.add_space(4.0);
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

    // 3. Nhập model từ file offline (USB)
    ui.heading("Nhập model Whisper từ file (Offline / USB)");
    ui.label("Nhập đường dẫn đầy đủ tới file `.bin` (ví dụ `E:\\models\\ggml-small-q5_1.bin` hoặc PhoWhisper-small ggml):");
    ui.horizontal(|ui| {
        ui.add_sized(
            [420.0, 44.0],
            egui::TextEdit::singleline(&mut app.import_model_path)
                .hint_text(r"D:\ggml-small-q5_1.bin"),
        );
        if ui.button("Nhập model từ file").clicked() {
            let p = PathBuf::from(app.import_model_path.trim().trim_matches('"'));
            match import_whisper_model_from_file(&p, &app.paths) {
                Ok((dst, sha)) => {
                    app.set_toast(format!(
                        "Đã nhập thành công vào {} (SHA-256: {}...)",
                        dst.display(),
                        &sha[..12.min(sha.len())]
                    ));
                    app.import_model_path.clear();
                }
                Err(err) => {
                    app.set_toast(format!("Lỗi nhập file: {err}"));
                }
            }
        }
    });

    ui.add_space(10.0);
    ui.separator();

    // 4. Micro-benchmark RTF
    ui.heading("Đo hiệu năng CPU (Micro-Benchmark 5 giây)");
    ui.horizontal(|ui| {
        if ui.button("Chạy Benchmark RTF với model hiện tại").clicked() {
            if app.ipc.is_connected() {
                let model = app.settings.dictation.whisper_model.clone();
                let id = app.ipc.send(IpcCommand::RunBenchmark { model });
                app.pending.track(id, "benchmark");
                app.benchmark_running = true;
                app.set_toast("Đang chạy micro-benchmark Whisper (có thể mất vài giây)...");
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
