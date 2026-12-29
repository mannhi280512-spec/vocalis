//! Trang Ngôn ngữ & Đọc chính tả: bật/tắt vi/en cho lệnh, ngôn ngữ dictation,
//! chiến lược chèn chữ tiếng Việt (auto/unicode/clipboard), initial_prompt và per-app override.

use core_common::{Lang, LangChoice};
use eframe::egui;

use crate::app::SettingsApp;

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.heading("Ngôn ngữ & Đọc chính tả");
    ui.add_space(8.0);

    // 1. Ngôn ngữ lệnh (Vosk)
    ui.group(|ui| {
        ui.label("Ngôn ngữ nhận diện LỆNH (Vosk — tắt bớt 1 ngôn ngữ để giảm CPU/RAM):");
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
        if ui.checkbox(&mut has_vi, "Tiếng Việt (vi)").changed() {
            changed = true;
        }
        if ui.checkbox(&mut has_en, "English (en)").changed() {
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
    });

    ui.add_space(8.0);
    // 2. Ngôn ngữ & Model Dictation (Whisper)
    ui.horizontal(|ui| {
        ui.label("Ngôn ngữ Đọc chính tả (Whisper):");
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

    ui.horizontal_wrapped(|ui| {
        ui.label("Model Đọc chính tả (Whisper / PhoWhisper):");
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
        ui.label(
            "★ Đang chọn PhoWhisper (khuyên dùng cho tiếng Việt): engine tự động ép ngôn ngữ giải mã sang Tiếng Việt (vi) và tối ưu số luồng CPU tránh chiếm 100% CPU.",
        );
    }

    ui.horizontal(|ui| {
        ui.label("Số luồng CPU cho Whisper/PhoWhisper (0 = tự động tối ưu ~50% CPU, tối đa 4):");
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

    if ui
        .checkbox(
            &mut app.settings.dictation.experimental_whisper_commands,
            "Thử nghiệm: dùng PhoWhisper/Whisper dự phòng nhận diện lệnh khi Vosk không khớp (tăng nhẹ độ trễ)",
        )
        .changed()
    {
        app.dirty = true;
    }

    ui.horizontal(|ui| {
        ui.label("Tự giải phóng RAM Whisper khi rảnh (phút):");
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

    ui.add_space(8.0);
    // 3. Chiến lược gõ chữ tiếng Việt
    ui.horizontal(|ui| {
        ui.label("Chiến lược chèn văn bản tiếng Việt:");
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

    ui.horizontal(|ui| {
        ui.label("Độ trễ khôi phục clipboard (ms):");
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

    if ui
        .checkbox(
            &mut app.settings.dictation.auto_capitalize,
            "Tự động viết hoa chữ cái đầu câu khi đọc chính tả",
        )
        .changed()
    {
        app.dirty = true;
    }

    ui.add_space(6.0);
    ui.label("Từ vựng gợi ý cho Whisper (initial_prompt — tên riêng, thuật ngữ chuyên ngành):");
    if ui
        .add_sized(
            [ui.available_width().min(560.0), 44.0],
            egui::TextEdit::singleline(&mut app.settings.dictation.initial_prompt),
        )
        .changed()
    {
        app.dirty = true;
    }

    ui.add_space(10.0);
    ui.separator();
    ui.label("Cấu hình riêng theo ứng dụng (per_app — ví dụ WindowsTerminal.exe = clipboard):");
    let mut remove_key: Option<String> = None;
    for (exe, strat) in &app.settings.dictation.per_app {
        ui.horizontal(|ui| {
            ui.label(format!("{exe}  →  {strat}"));
            if ui.button("Xóa").clicked() {
                remove_key = Some(exe.clone());
            }
        });
    }
    if let Some(k) = remove_key {
        app.settings.dictation.per_app.remove(&k);
        app.dirty = true;
    }

    ui.horizontal(|ui| {
        ui.add_sized(
            [220.0, 44.0],
            egui::TextEdit::singleline(&mut app.new_per_app_exe).hint_text("TenApp.exe"),
        );
        egui::ComboBox::from_id_salt("new_per_app_strat")
            .selected_text(&app.new_per_app_strategy)
            .show_ui(ui, |ui| {
                for s in ["clipboard", "unicode", "auto"] {
                    ui.selectable_value(&mut app.new_per_app_strategy, s.to_string(), s);
                }
            });
        if ui.button("Thêm").clicked() && !app.new_per_app_exe.trim().is_empty() {
            app.settings.dictation.per_app.insert(
                app.new_per_app_exe.trim().to_string(),
                app.new_per_app_strategy.clone(),
            );
            app.new_per_app_exe.clear();
            app.dirty = true;
        }
    });
}
