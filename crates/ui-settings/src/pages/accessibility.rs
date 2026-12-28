//! Trang Trợ năng & Lưới chuột: theme tương phản cao, cỡ chữ 100–250%,
//! màu sắc & tỷ lệ Overlay/Grid, phản hồi âm thanh Beep/TTS và ngưỡng confidence.

use eframe::egui;

use crate::app::SettingsApp;
use crate::theme::ThemeKind;

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.heading("Trợ năng, Overlay & Lưới chuột");
    ui.add_space(8.0);

    // 1. Giao diện cửa sổ Settings (High Contrast mặc định + 100–250% zoom)
    ui.group(|ui| {
        ui.strong("Giao diện cửa sổ Cài đặt (hỗ trợ Narrator / AccessKit)");
        ui.horizontal(|ui| {
            ui.label("Chủ đề màu:");
            for kind in [ThemeKind::HighContrast, ThemeKind::Dark, ThemeKind::Light] {
                if ui
                    .selectable_label(app.theme == kind, kind.label())
                    .clicked()
                {
                    app.theme = kind;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Phóng đại cỡ chữ (100% – 250%):");
            let mut pct = (app.ui_scale * 100.0).round() as u32;
            if ui
                .add(egui::Slider::new(&mut pct, 100..=250).suffix("%"))
                .changed()
            {
                app.ui_scale = (pct as f32 / 100.0).clamp(1.0, 2.5);
            }
        });
    });

    ui.add_space(8.0);

    // 2. Phản hồi đa giác quan (Beep + TTS)
    ui.group(|ui| {
        ui.strong("Phản hồi âm thanh (Beep & Giọng nói TTS)");
        if ui
            .checkbox(
                &mut app.settings.feedback.beep,
                "Phát âm Beep phân biệt trạng thái (thức, ngủ, OK, không hiểu, lỗi)",
            )
            .changed()
        {
            app.dirty = true;
        }
        if ui
            .checkbox(
                &mut app.settings.feedback.tts,
                "Đọc phản hồi bằng giọng nói Windows TTS offline (tự chuyển beep nếu thiếu giọng vi-VN)",
            )
            .changed()
        {
            app.dirty = true;
        }
        ui.horizontal(|ui| {
            ui.label("Âm lượng phản hồi:");
            if ui
                .add(egui::Slider::new(
                    &mut app.settings.feedback.volume,
                    0.0..=1.0,
                ))
                .changed()
            {
                app.dirty = true;
            }
        });
    });

    ui.add_space(8.0);

    // 3. Thanh trạng thái & Mouse Grid
    ui.group(|ui| {
        ui.strong("Thanh trạng thái (Status Bar) & Lưới chuột (Mouse Grid)");

        ui.horizontal(|ui| {
            ui.label("Vị trí thanh trạng thái:");
            egui::ComboBox::from_id_salt("overlay_pos")
                .selected_text(&app.settings.overlay.position)
                .show_ui(ui, |ui| {
                    for (val, label) in [
                        ("top-right", "Trên phải (top-right)"),
                        ("top-left", "Trên trái (top-left)"),
                        ("bottom-right", "Dưới phải (bottom-right)"),
                        ("bottom-left", "Dưới trái (bottom-left)"),
                    ] {
                        if ui
                            .selectable_value(
                                &mut app.settings.overlay.position,
                                val.to_string(),
                                label,
                            )
                            .changed()
                        {
                            app.dirty = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("Tỷ lệ phóng thanh trạng thái:");
            if ui
                .add(egui::Slider::new(
                    &mut app.settings.overlay.scale,
                    0.75..=2.5,
                ))
                .changed()
            {
                app.dirty = true;
            }
        });

        if ui
            .checkbox(
                &mut app.settings.overlay.high_contrast,
                "Bật độ tương phản cao cho thanh trạng thái",
            )
            .changed()
        {
            app.dirty = true;
        }
        if ui
            .checkbox(
                &mut app.settings.overlay.follow_system_high_contrast,
                "Tự động theo chế độ High Contrast của Windows",
            )
            .changed()
        {
            app.dirty = true;
        }

        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Chế độ Lưới chuột:");
            egui::ComboBox::from_id_salt("grid_mode")
                .selected_text(&app.settings.grid.mode)
                .show_ui(ui, |ui| {
                    for (val, label) in [
                        ("recursive3x3", "Đệ quy 3×3 (phím điện thoại 1–9, mặc định)"),
                        ("dense", "Lưới dày N×M (chọn 1 lần)"),
                    ] {
                        if ui
                            .selectable_value(&mut app.settings.grid.mode, val.to_string(), label)
                            .changed()
                        {
                            app.dirty = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("Cỡ nhãn số trên lưới:");
            if ui
                .add(egui::Slider::new(
                    &mut app.settings.grid.label_scale,
                    0.8..=3.0,
                ))
                .changed()
            {
                app.dirty = true;
            }
            ui.label("Bước nhích (px):");
            if ui
                .add(egui::Slider::new(
                    &mut app.settings.grid.nudge_step_px,
                    2..=32,
                ))
                .changed()
            {
                app.dirty = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("Độ mờ lưới:");
            if ui
                .add(egui::Slider::new(&mut app.settings.grid.opacity, 0.3..=1.0))
                .changed()
            {
                app.dirty = true;
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Màu đường lưới:");
            if ui
                .add_sized(
                    [100.0, 44.0],
                    egui::TextEdit::singleline(&mut app.settings.grid.line_color),
                )
                .changed()
            {
                app.dirty = true;
            }
            ui.label("Màu chữ nhãn:");
            if ui
                .add_sized(
                    [100.0, 44.0],
                    egui::TextEdit::singleline(&mut app.settings.grid.label_fg),
                )
                .changed()
            {
                app.dirty = true;
            }
            ui.label("Màu nền nhãn:");
            if ui
                .add_sized(
                    [100.0, 44.0],
                    egui::TextEdit::singleline(&mut app.settings.grid.label_bg),
                )
                .changed()
            {
                app.dirty = true;
            }
        });
    });

    ui.add_space(8.0);

    // 4. Hỗ trợ người nói yếu / ngọng (ngưỡng confidence & xác nhận)
    ui.group(|ui| {
        ui.strong("Ngưỡng nhận dạng (tùy chỉnh cho giọng yếu / nói ngọng)");
        ui.horizontal(|ui| {
            ui.label("Ngưỡng đánh thức (wake_threshold):");
            if ui
                .add(egui::Slider::new(
                    &mut app.settings.recognition.wake_threshold,
                    0.3..=0.95,
                ))
                .changed()
            {
                app.dirty = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Ngưỡng lệnh (command_threshold):");
            if ui
                .add(egui::Slider::new(
                    &mut app.settings.recognition.command_threshold,
                    0.25..=0.95,
                ))
                .changed()
            {
                app.dirty = true;
            }
        });
        if ui
            .checkbox(
                &mut app.settings.recognition.confirm_all_commands,
                "Hỏi xác nhận cho MỌI lệnh (khuyên dùng giai đoạn làm quen)",
            )
            .changed()
        {
            app.dirty = true;
        }
    });
}
