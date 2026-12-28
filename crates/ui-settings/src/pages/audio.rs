//! Trang Âm thanh: chọn micro, thanh mức âm lượng 10 Hz realtime, độ nhạy VAD,
//! nút "Hiệu chỉnh tự động" 3 giây, hangover & lối tắt mở quyền Micro Windows.

use std::time::Instant;

use core_common::IpcCommand;
use eframe::egui;

use crate::app::SettingsApp;

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.heading("Âm thanh & Nhận diện giọng nói (VAD)");
    ui.add_space(8.0);

    // 1. Chọn micro
    ui.horizontal(|ui| {
        ui.label("Thiết bị Micro:");
        let current_label = if app.settings.audio.device_id.is_empty() {
            "Mặc định hệ thống (Windows Default)".to_string()
        } else {
            app.devices
                .iter()
                .find(|d| d.id == app.settings.audio.device_id)
                .map(|d| d.name.clone())
                .unwrap_or_else(|| app.settings.audio.device_id.clone())
        };

        let mut picked: Option<String> = None;
        egui::ComboBox::from_id_salt("mic_device")
            .selected_text(current_label)
            .width(340.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(
                        app.settings.audio.device_id.is_empty(),
                        "Mặc định hệ thống (Windows Default)",
                    )
                    .clicked()
                {
                    picked = Some(String::new());
                }
                for dev in &app.devices {
                    let text = if dev.is_default {
                        format!("{} (Mặc định)", dev.name)
                    } else {
                        dev.name.clone()
                    };
                    if ui
                        .selectable_label(app.settings.audio.device_id == dev.id, text)
                        .clicked()
                    {
                        picked = Some(dev.id.clone());
                    }
                }
            });

        if let Some(dev_id) = picked {
            app.settings.audio.device_id = dev_id.clone();
            app.dirty = true;
            let id = app.ipc.send(IpcCommand::SetDevice { device_id: dev_id });
            app.pending.track(id, "set_device");
        }

        if ui.button("Làm mới danh sách").clicked() {
            let id = app.ipc.send(IpcCommand::ListDevices);
            app.pending.track(id, "list_devices");
        }
    });

    if ui
        .checkbox(
            &mut app.settings.audio.fallback_to_default,
            "Tự động chuyển sang micro mặc định nếu mất kết nối thiết bị đã chọn",
        )
        .changed()
    {
        app.dirty = true;
    }

    ui.add_space(10.0);
    // 2. Thanh mức âm lượng trực tiếp 10 Hz
    ui.group(|ui| {
        ui.label("Mức âm lượng micro trực tiếp:");
        let level = (app.mic_rms * 4.0).clamp(0.0, 1.0);
        let status_txt = if !app.ipc.is_connected() {
            "Chưa kết nối tiến trình chính vocalis.exe".to_string()
        } else if app.mic_vad {
            format!("ĐANG PHÁT HIỆN TIẾNG NÓI (RMS: {:.3})", app.mic_rms)
        } else {
            format!("Im lặng / Nền (RMS: {:.3})", app.mic_rms)
        };
        ui.add(
            egui::ProgressBar::new(level)
                .text(status_txt)
                .desired_height(32.0),
        );
    });

    ui.add_space(10.0);
    // 3. Độ nhạy VAD + Hiệu chỉnh tự động 3s
    ui.horizontal(|ui| {
        ui.label("Độ nhạy VAD (0 = chặt/chống ồn, 100 = rất nhạy):");
        if ui
            .add(egui::Slider::new(
                &mut app.settings.audio.vad_sensitivity,
                0..=100,
            ))
            .changed()
        {
            app.dirty = true;
            let _ = app.ipc.send(IpcCommand::SetVadSensitivity {
                sensitivity: app.settings.audio.vad_sensitivity,
            });
        }
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if let Some(cal) = &app.calibration {
            let elapsed = cal.started_at.elapsed().as_secs_f32();
            let remain = (3.0 - elapsed).max(0.0);
            ui.label(format!(
                "Đang đo tiếng ồn nền... Giữ yên lặng trong {remain:.1} giây ({} mẫu)",
                cal.samples.len()
            ));
        } else if ui
            .button("Hiệu chỉnh tự động (đo 3 giây im lặng)")
            .clicked()
        {
            if app.ipc.is_connected() {
                app.calibration = Some(crate::app::NoiseCalibration {
                    started_at: Instant::now(),
                    samples: Vec::with_capacity(40),
                });
                app.set_toast("Giữ yên lặng trong 3 giây để đo độ ồn nền...");
            } else {
                app.set_toast("Cần chạy vocalis.exe để đo mức âm lượng micro.");
            }
        }

        if ui.button("Mở quyền Micro Windows").clicked() {
            open_windows_mic_privacy();
        }
    });

    ui.add_space(10.0);
    ui.separator();
    ui.label("Thời gian chờ hết câu (Hangover & Pre-roll):");
    ui.horizontal(|ui| {
        ui.label("Hangover chế độ Lệnh (ms):");
        if ui
            .add(
                egui::Slider::new(&mut app.settings.audio.hangover_ms_command, 200..=2000)
                    .suffix(" ms"),
            )
            .changed()
        {
            app.dirty = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Hangover chế độ Đọc chính tả (ms):");
        if ui
            .add(
                egui::Slider::new(&mut app.settings.audio.hangover_ms_dictation, 300..=3000)
                    .suffix(" ms"),
            )
            .changed()
        {
            app.dirty = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Pre-roll giữ âm đầu từ (ms):");
        if ui
            .add(egui::Slider::new(&mut app.settings.audio.preroll_ms, 100..=600).suffix(" ms"))
            .changed()
        {
            app.dirty = true;
        }
    });
}

fn open_windows_mic_privacy() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:privacy-microphone"])
            .spawn();
    }
}
