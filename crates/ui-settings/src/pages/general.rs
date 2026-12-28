//! Trang Chung: ngôn ngữ UI, từ đánh thức, từ đi ngủ, timeout, khởi động cùng Windows, phím tắt tạm dừng.

use core_common::Lang;
use eframe::egui;

use crate::app::SettingsApp;

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.heading("Cài đặt chung");
    ui.add_space(8.0);

    ui.horizontal(|ui| {
        ui.label("Ngôn ngữ giao diện & phản hồi:");
        egui::ComboBox::from_id_salt("ui_lang")
            .selected_text(match app.settings.general.ui_language {
                Lang::Vi => "Tiếng Việt (vi)",
                Lang::En => "English (en)",
            })
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(
                        &mut app.settings.general.ui_language,
                        Lang::Vi,
                        "Tiếng Việt (vi)",
                    )
                    .changed()
                {
                    app.dirty = true;
                }
                if ui
                    .selectable_value(
                        &mut app.settings.general.ui_language,
                        Lang::En,
                        "English (en)",
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
    });

    ui.add_space(6.0);
    ui.label("Từ đánh thức (wake words — mỗi cụm phân tách bởi dấu phẩy):");
    if ui
        .add_sized(
            [ui.available_width().min(560.0), 44.0],
            egui::TextEdit::singleline(&mut app.wake_words_buf),
        )
        .changed()
    {
        app.settings.general.wake_words = split_csv(&app.wake_words_buf);
        app.dirty = true;
    }

    ui.add_space(6.0);
    ui.label("Từ đi ngủ (sleep words — phân tách bởi dấu phẩy):");
    if ui
        .add_sized(
            [ui.available_width().min(560.0), 44.0],
            egui::TextEdit::singleline(&mut app.sleep_words_buf),
        )
        .changed()
    {
        app.settings.general.sleep_words = split_csv(&app.sleep_words_buf);
        app.dirty = true;
    }

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label("Tự về chế độ Ngủ sau (giây, 0 = tắt):");
        if ui
            .add(
                egui::Slider::new(&mut app.settings.general.command_idle_timeout_sec, 0..=300)
                    .suffix(" giây"),
            )
            .changed()
        {
            app.dirty = true;
        }
    });

    ui.add_space(8.0);
    if ui
        .checkbox(
            &mut app.settings.general.start_with_windows,
            "Khởi động Vocalis cùng Windows (HKCU\\...\\Run)",
        )
        .changed()
    {
        app.dirty = true;
    }

    ui.add_space(8.0);
    ui.label("Phím tắt toàn cục tạm dừng micro (dành cho người chăm sóc, ví dụ Ctrl+Alt+Shift+P):");
    if ui
        .add_sized(
            [320.0, 44.0],
            egui::TextEdit::singleline(&mut app.settings.general.caretaker_pause_hotkey),
        )
        .changed()
    {
        app.dirty = true;
    }

    ui.add_space(12.0);
    ui.separator();
    ui.label(
        "Mẹo giọng nói khi mở Cài đặt: nói \"trang tiếp\", \"trang âm thanh\", \"trang lệnh\", \"lưu\" hoặc \"đóng\".",
    );
}

fn split_csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}
