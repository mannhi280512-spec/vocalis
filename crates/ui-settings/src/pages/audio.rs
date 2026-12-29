//! Trang Âm thanh & VAD (Material 3 Expressive): chọn micro, thanh mức âm lượng 10 Hz,
//! độ nhạy VAD, hiệu chỉnh tự động 3 giây, hangover & lối tắt quyền micro Windows.

use std::time::Instant;

use core_common::IpcCommand;
use eframe::egui;

use crate::app::SettingsApp;
use crate::theme::{
    ChipTone, m3_card, m3_chip, m3_outlined_button, m3_page_header, m3_primary_button,
    m3_progress_bar, m3_switch, m3_tonal_button,
};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let p = app.palette();
    m3_page_header(
        ui,
        p,
        "Âm thanh & Nhận diện giọng nói (VAD)",
        "Chọn thiết bị micro, theo dõi mức âm lượng trực tiếp 10 Hz và hiệu chỉnh bộ lọc tiếng ồn nền.",
    );

    // Card 1: Thiết bị Micro
    m3_card(
        ui,
        p,
        "Thiết bị thu âm (WASAPI)",
        Some("Tự động chuyển đổi thiết bị ngay lập tức qua IPC khi bạn chọn micro mới."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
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

                if m3_tonal_button(ui, p, "Làm mới danh sách").clicked() {
                    let id = app.ipc.send(IpcCommand::ListDevices);
                    app.pending.track(id, "list_devices");
                }
            });

            ui.add_space(6.0);
            if m3_switch(
                ui,
                p,
                &mut app.settings.audio.fallback_to_default,
                "Tự động chuyển sang micro mặc định khi mất kết nối",
                Some("Giúp Vocalis không bị câm nếu micro USB bị rút giữa chừng."),
            )
            .changed()
            {
                app.dirty = true;
            }
        },
    );

    // Card 2: Thanh mức âm lượng trực tiếp & Hiệu chỉnh tự động
    m3_card(
        ui,
        p,
        "Mức âm lượng trực tiếp & Độ nhạy VAD",
        Some("Điều chỉnh độ nhạy phân biệt tiếng nói với tiếng quạt/môi trường xung quanh."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                if !app.ipc.is_connected() {
                    m3_chip(
                        ui,
                        p,
                        "Ngoại tuyến — chưa có tín hiệu micro",
                        ChipTone::Neutral,
                    );
                } else if app.mic_vad {
                    m3_chip(ui, p, "● ĐANG PHÁT HIỆN TIẾNG NÓI", ChipTone::Success);
                } else {
                    m3_chip(ui, p, "○ Im lặng / Tiếng ồn nền", ChipTone::Primary);
                }
            });
            ui.add_space(6.0);

            let level = (app.mic_rms * 4.0).clamp(0.0, 1.0);
            let status_txt = format!("RMS hiện tại: {:.3}", app.mic_rms);
            m3_progress_bar(ui, p, level, &status_txt);

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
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

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(cal) = &app.calibration {
                    let elapsed = cal.started_at.elapsed().as_secs_f32();
                    let remain = (3.0 - elapsed).max(0.0);
                    m3_chip(
                        ui,
                        p,
                        &format!(
                            "Đang đo ồn nền... Giữ yên lặng {remain:.1} s ({} mẫu)",
                            cal.samples.len()
                        ),
                        ChipTone::Primary,
                    );
                } else if m3_primary_button(ui, p, "Hiệu chỉnh tự động (3 giây)").clicked()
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

                if m3_outlined_button(ui, p, "Mở quyền Micro Windows").clicked() {
                    open_windows_mic_privacy();
                }
            });
        },
    );

    // Card 3: Hangover & Pre-roll
    m3_card(
        ui,
        p,
        "Thời gian cắt đoạn câu (Hangover & Pre-roll)",
        Some("Tăng Hangover nếu bạn nói chậm hoặc ngắt quãng giữa các từ."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Hangover chế độ Lệnh:");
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
            ui.horizontal_wrapped(|ui| {
                ui.label("Hangover chế độ Đọc chính tả:");
                if ui
                    .add(
                        egui::Slider::new(
                            &mut app.settings.audio.hangover_ms_dictation,
                            300..=3000,
                        )
                        .suffix(" ms"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Pre-roll giữ âm đầu từ:");
                if ui
                    .add(
                        egui::Slider::new(&mut app.settings.audio.preroll_ms, 100..=600)
                            .suffix(" ms"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
        },
    );
}

fn open_windows_mic_privacy() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:privacy-microphone"])
            .spawn();
    }
}
