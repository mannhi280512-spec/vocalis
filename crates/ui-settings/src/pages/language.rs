//! Trang Ngôn ngữ & Đọc chính tả (Material 3 Expressive): bật/tắt vi/en cho lệnh,
//! chọn model Whisper/PhoWhisper, tối ưu luồng CPU, chiến lược chèn chữ tiếng Việt và per_app override.

use core_common::{Lang, LangChoice};
use eframe::egui;

use crate::app::SettingsApp;
use crate::theme::{
    ChipTone, m3_card, m3_chip, m3_danger_button, m3_page_header, m3_subcard, m3_switch,
    m3_tonal_button,
};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let p = app.palette();
    m3_page_header(
        ui,
        p,
        "Ngôn ngữ & Đọc chính tả",
        "Cấu hình nhận diện lệnh song ngữ Việt–Anh, model Whisper / PhoWhisper và cách gõ tiếng Việt có dấu an toàn.",
    );

    // Card 1: Ngôn ngữ lệnh (Vosk)
    m3_card(
        ui,
        p,
        "Ngôn ngữ nhận diện LỆNH (Vosk Offline)",
        Some("Tắt bớt 1 ngôn ngữ nếu bạn chỉ dùng Tiếng Việt để giảm RAM xuống dưới 100 MB."),
        |ui| {
            let mut has_vi = app
                .settings
                .recognition
                .command_languages
                .contains(&Lang::Vi);
            let mut has_en = app
                .settings
                .recognition
                .command_languages
                .contains(&Lang::En);

            let mut changed = false;
            if m3_switch(
                ui,
                p,
                &mut has_vi,
                "Tiếng Việt (vi)",
                Some("Nhận lệnh tiếng Việt qua vosk-model-small-vn-0.4."),
            )
            .changed()
            {
                changed = true;
            }
            if m3_switch(
                ui,
                p,
                &mut has_en,
                "English (en)",
                Some("Nhận lệnh tiếng Anh qua vosk-model-small-en-us-0.15."),
            )
            .changed()
            {
                changed = true;
            }
            if changed {
                let mut list = Vec::new();
                if has_vi {
                    list.push(Lang::Vi);
                }
                if has_en {
                    list.push(Lang::En);
                }
                if list.is_empty() {
                    list.push(Lang::Vi);
                }
                app.settings.recognition.command_languages = list;
                app.dirty = true;
            }
        },
    );

    // Card 2: Model & Ngôn ngữ Đọc chính tả (Whisper / PhoWhisper)
    m3_card(
        ui,
        p,
        "Đọc chính tả (Whisper & PhoWhisper)",
        Some(
            "Chọn model .bin chính và số luồng CPU. Khi dùng PhoWhisper, ngôn ngữ tự cố định về Tiếng Việt.",
        ),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Ngôn ngữ Đọc chính tả:");
                egui::ComboBox::from_id_salt("dict_lang")
                    .selected_text(match app.settings.dictation.language {
                        LangChoice::Vi => "Tiếng Việt (vi)",
                        LangChoice::En => "English (en)",
                        LangChoice::Auto => "Tự động (auto — kém ổn định với câu ngắn)",
                    })
                    .show_ui(ui, |ui| {
                        for (val, label) in [
                            (LangChoice::Vi, "Tiếng Việt (vi)"),
                            (LangChoice::En, "English (en)"),
                            (LangChoice::Auto, "Tự động (auto)"),
                        ] {
                            if ui
                                .selectable_value(&mut app.settings.dictation.language, val, label)
                                .changed()
                            {
                                app.dirty = true;
                            }
                        }
                    });
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Model Đọc chính tả (.bin):");
                let mut options: Vec<(String, String)> = Vec::new();
                for item in &app.installed_whisper_models {
                    let label = if item.is_phowhisper {
                        format!(
                            "{} (PhoWhisper — khuyên dùng cho tiếng Việt)",
                            item.file_name
                        )
                    } else {
                        format!("{} (đã cài trên máy)", item.file_name)
                    };
                    options.push((item.file_name.clone(), label));
                }
                for (tier, desc) in [
                    (
                        "ggml-phowhisper-tiny-q5_1.bin",
                        "PhoWhisper Tiny q5_1 (khuyên dùng cho tiếng Việt, siêu nhẹ CPU)",
                    ),
                    (
                        "ggml-phowhisper-base-q5_1.bin",
                        "PhoWhisper Base q5_1 (khuyên dùng cho tiếng Việt, cân bằng)",
                    ),
                    (
                        "ggml-phowhisper-small-q5_1.bin",
                        "PhoWhisper Small q5_1 (khuyên dùng cho tiếng Việt, chính xác cao)",
                    ),
                    ("base-q5_1", "Whisper Base q5_1 (đa ngữ Việt + Anh)"),
                    ("small-q5_1", "Whisper Small q5_1 (đa ngữ Việt + Anh)"),
                ] {
                    if !options.iter().any(|(v, _)| v.eq_ignore_ascii_case(tier)) {
                        options.push((tier.to_string(), desc.to_string()));
                    }
                }

                let mut picked_model: Option<String> = None;
                egui::ComboBox::from_id_salt("whisper_tier")
                    .selected_text(&app.settings.dictation.whisper_model)
                    .width(380.0)
                    .show_ui(ui, |ui| {
                        for (val, label) in &options {
                            if ui
                                .selectable_label(
                                    app.settings
                                        .dictation
                                        .whisper_model
                                        .eq_ignore_ascii_case(val),
                                    label,
                                )
                                .clicked()
                            {
                                picked_model = Some(val.clone());
                            }
                        }
                    });
                if let Some(m) = picked_model {
                    app.select_whisper_model(&m);
                }
            });

            if app
                .settings
                .dictation
                .whisper_model
                .to_ascii_lowercase()
                .contains("phowhisper")
            {
                ui.add_space(4.0);
                m3_chip(
                    ui,
                    p,
                    "★ PhoWhisper đang kích hoạt: tự ép Tiếng Việt (vi) & giữ CPU dưới 100%",
                    ChipTone::Success,
                );
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Số luồng CPU (0 = tự động ~50% CPU, tối đa 4):");
                if ui
                    .add(egui::Slider::new(
                        &mut app.settings.dictation.whisper_threads,
                        0..=8,
                    ))
                    .changed()
                {
                    app.dirty = true;
                }
            });

            ui.horizontal_wrapped(|ui| {
                ui.label("Tự giải phóng RAM Whisper khi rảnh:");
                if ui
                    .add(
                        egui::Slider::new(
                            &mut app.settings.dictation.whisper_idle_unload_minutes,
                            1..=60,
                        )
                        .suffix(" phút"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });

            ui.add_space(4.0);
            if m3_switch(
                ui,
                p,
                &mut app.settings.dictation.experimental_whisper_commands,
                "Thử nghiệm: dùng PhoWhisper/Whisper dự phòng nhận diện lệnh",
                Some("Chỉ chạy khi Vosk không khớp lệnh trong chế độ Command (có thể tăng độ trễ ~1–2 s)."),
            )
            .changed()
            {
                app.dirty = true;
            }
        },
    );

    // Card 3: Gõ tiếng Việt an toàn & Từ vựng gợi ý
    m3_card(
        ui,
        p,
        "Chiến lược gõ tiếng Việt & Dấu câu",
        Some("Tự chuẩn hóa Unicode NFC và tránh xung đột bộ gõ Unikey / EVKey / OpenKey."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Chiến lược chèn văn bản:");
                egui::ComboBox::from_id_salt("inject_strategy")
                    .selected_text(&app.settings.dictation.inject_strategy)
                    .show_ui(ui, |ui| {
                        for (val, label) in [
                            (
                                "auto",
                                "Tự động (Unicode, tự chuyển Clipboard nếu có Unikey/EVKey)",
                            ),
                            ("unicode", "Luôn gửi KEYEVENTF_UNICODE"),
                            (
                                "clipboard",
                                "Luôn dán qua Clipboard (khôi phục clipboard cũ)",
                            ),
                        ] {
                            if ui
                                .selectable_value(
                                    &mut app.settings.dictation.inject_strategy,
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

            ui.horizontal_wrapped(|ui| {
                ui.label("Độ trễ khôi phục clipboard:");
                if ui
                    .add(
                        egui::Slider::new(
                            &mut app.settings.dictation.clipboard_restore_delay_ms,
                            50..=600,
                        )
                        .suffix(" ms"),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });

            ui.add_space(4.0);
            if m3_switch(
                ui,
                p,
                &mut app.settings.dictation.auto_capitalize,
                "Tự động viết hoa chữ cái đầu câu",
                Some("Tự viết hoa sau dấu chấm, chấm hỏi, chấm than và đầu đoạn mới."),
            )
            .changed()
            {
                app.dirty = true;
            }

            ui.add_space(6.0);
            ui.label("Từ vựng gợi ý (initial_prompt — tên riêng, thuật ngữ chuyên ngành):");
            if ui
                .add_sized(
                    [ui.available_width().min(560.0), 44.0],
                    egui::TextEdit::singleline(&mut app.settings.dictation.initial_prompt),
                )
                .changed()
            {
                app.dirty = true;
            }
        },
    );

    // Card 4: Cấu hình theo từng ứng dụng (per_app)
    m3_card(
        ui,
        p,
        "Ghi đè chiến lược theo ứng dụng (per_app)",
        Some("Ví dụ: WindowsTerminal.exe = clipboard để tránh lỗi gõ dấu trong terminal."),
        |ui| {
            let mut remove_key: Option<String> = None;
            for (exe, strat) in &app.settings.dictation.per_app {
                m3_subcard(ui, p, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(exe);
                        m3_chip(ui, p, strat, ChipTone::Neutral);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if m3_danger_button(ui, p, "Xóa").clicked() {
                                remove_key = Some(exe.clone());
                            }
                        });
                    });
                });
            }
            if let Some(k) = remove_key {
                app.settings.dictation.per_app.remove(&k);
                app.dirty = true;
            }

            ui.horizontal_wrapped(|ui| {
                ui.add_sized(
                    [230.0, 44.0],
                    egui::TextEdit::singleline(&mut app.new_per_app_exe).hint_text("TenApp.exe"),
                );
                egui::ComboBox::from_id_salt("new_per_app_strat")
                    .selected_text(&app.new_per_app_strategy)
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for s in ["clipboard", "unicode", "auto"] {
                            ui.selectable_value(&mut app.new_per_app_strategy, s.to_string(), s);
                        }
                    });
                if m3_tonal_button(ui, p, "+ Thêm quy tắc").clicked()
                    && !app.new_per_app_exe.trim().is_empty()
                {
                    app.settings.dictation.per_app.insert(
                        app.new_per_app_exe.trim().to_string(),
                        app.new_per_app_strategy.clone(),
                    );
                    app.new_per_app_exe.clear();
                    app.dirty = true;
                }
            });
        },
    );
}
