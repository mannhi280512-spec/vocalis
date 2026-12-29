//! Trang Chung (Material 3 Expressive): ngôn ngữ UI, từ đánh thức/đi ngủ, timeout, autostart và phím tắt người chăm sóc.

use core_common::Lang;
use eframe::egui;

use crate::app::SettingsApp;
use crate::theme::{m3_card, m3_page_header, m3_switch};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let p = app.palette();
    m3_page_header(
        ui,
        p,
        "Cài đặt chung",
        "Từ đánh thức, thời gian tự động ngủ, khởi động cùng Windows và phím tắt cho người chăm sóc.",
    );

    m3_card(
        ui,
        p,
        "Ngôn ngữ & Từ khóa kích hoạt",
        Some("Chọn ngôn ngữ phản hồi và các cụm từ để đánh thức / cho Vocalis đi ngủ."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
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
            ui.label("Từ đánh thức (wake words — phân tách bởi dấu phẩy):");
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
        },
    );

    m3_card(
        ui,
        p,
        "Hệ thống & Phím tắt người chăm sóc",
        Some(
            "Tự động ngủ khi không nói để tiết kiệm CPU, khởi động cùng Windows và phím tắt tạm dừng khẩn cấp.",
        ),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Tự về chế độ Ngủ sau (0 = tắt):");
                if ui
                    .add(
                        egui::Slider::new(
                            &mut app.settings.general.command_idle_timeout_sec,
                            0..=300,
                        )
                        .suffix(" giây"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });

            ui.add_space(6.0);
            if m3_switch(
                ui,
                p,
                &mut app.settings.general.start_with_windows,
                "Khởi động Vocalis cùng Windows",
                Some("Ghi khóa tự khởi động riêng cho tài khoản hiện tại (HKCU\\...\\Run)."),
            )
            .changed()
            {
                app.dirty = true;
            }

            ui.add_space(6.0);
            ui.label("Phím tắt toàn cục tạm dừng micro (ví dụ Ctrl+Alt+Shift+P):");
            if ui
                .add_sized(
                    [340.0, 44.0],
                    egui::TextEdit::singleline(&mut app.settings.general.caretaker_pause_hotkey),
                )
                .changed()
            {
                app.dirty = true;
            }
        },
    );

    m3_card(
        ui,
        p,
        "Điều khiển cửa sổ Cài đặt bằng giọng nói",
        None,
        |ui| {
            ui.label(
                egui::RichText::new(
                    "Khi cửa sổ này đang mở, bạn có thể nói: \"trang tiếp\", \"trang trước\", \"trang âm thanh\", \"trang ngôn ngữ\", \"trang lệnh\", \"trang mô hình\", \"trang trợ năng\", \"lưu cài đặt\" hoặc \"đóng cài đặt\".",
                )
                .color(p.text_secondary),
            );
        },
    );
}

fn split_csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}
