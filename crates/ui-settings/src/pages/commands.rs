//! Trang Lệnh & Macro: tìm kiếm/lọc, trình soạn action dạng form (không cần viết TOML),
//! kiểm tra từ vựng OOV qua IPC, "Học cách tôi nói" (3 lần nói free-form), import/export và khôi phục mặc định.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use core_common::{ActionSpec, CommandDef, CommandsFile, IpcCommand, Lang, ModeSummary, Phrases};
use eframe::egui;

use crate::app::{ActionFormKind, CommandEditorForm, SettingsApp};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.heading("Lệnh & Macro giọng nói");
    ui.add_space(6.0);

    // 1. Thanh tìm kiếm, lọc ngôn ngữ và công cụ nhanh
    ui.horizontal_wrapped(|ui| {
        ui.label("Tìm kiếm:");
        ui.add_sized(
            [220.0, 44.0],
            egui::TextEdit::singleline(&mut app.cmd_search).hint_text("ID hoặc cụm từ..."),
        );

        ui.label("Lọc:");
        egui::ComboBox::from_id_salt("cmd_lang_filter")
            .selected_text(match app.cmd_lang_filter {
                None => "Tất cả",
                Some(Lang::Vi) => "Tiếng Việt",
                Some(Lang::En) => "English",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.cmd_lang_filter, None, "Tất cả");
                ui.selectable_value(&mut app.cmd_lang_filter, Some(Lang::Vi), "Tiếng Việt");
                ui.selectable_value(&mut app.cmd_lang_filter, Some(Lang::En), "English");
            });

        if ui.button("+ Thêm macro mới").clicked() {
            app.cmd_editor = Some(CommandEditorForm::new_empty());
        }

        if ui.button("Khôi phục mặc định").clicked() {
            app.user_commands = CommandsFile::default();
            app.rebuild_merged_commands();
            app.dirty = true;
            app.set_toast(
                "Đã xóa các ghi đè tùy chỉnh và khôi phục bộ lệnh mặc định (bấm Lưu để áp dụng).",
            );
        }
    });

    ui.add_space(6.0);

    // 2. Kiểm tra phrase & OOV với Vosk
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Thử cụm từ & kiểm tra từ vựng Vosk:");
            ui.add_sized(
                [240.0, 44.0],
                egui::TextEdit::singleline(&mut app.test_phrase_buf).hint_text("vd: mở máy tính"),
            );
            egui::ComboBox::from_id_salt("test_phrase_lang")
                .selected_text(app.test_phrase_lang.as_code())
                .width(70.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.test_phrase_lang, Lang::Vi, "vi");
                    ui.selectable_value(&mut app.test_phrase_lang, Lang::En, "en");
                });
            if ui.button("Kiểm tra").clicked() && !app.test_phrase_buf.trim().is_empty() {
                if app.ipc.is_connected() {
                    let id = app.ipc.send(IpcCommand::TestCommand {
                        phrase: app.test_phrase_buf.trim().to_string(),
                        lang: app.test_phrase_lang,
                    });
                    app.pending.track(id, "test_command");
                } else {
                    // Fallback offline NLU check (không kiểm OOV Vosk)
                    let matcher = core_nlu::CommandMatcher::new(
                        app.merged_commands.clone(),
                        app.settings.recognition.fuzzy_threshold,
                    );
                    let m = matcher.match_text(
                        app.test_phrase_lang,
                        ModeSummary::Command,
                        app.test_phrase_buf.trim(),
                    );
                    app.last_test_result = Some(match m {
                        Some(hit) => format!(
                            "Khớp lệnh: {} (slots: {:?}) — chạy vocalis.exe để kiểm tra OOV Vosk.",
                            hit.command.id, hit.slots
                        ),
                        None => "Không khớp lệnh nào trong chế độ Command.".to_string(),
                    });
                }
            }
        });
        if let Some(res) = &app.last_test_result {
            ui.label(res);
        }
    });

    // 3. Khung "Học cách tôi nói" (Personal Alias Learning — mục 5.7)
    if let Some(learn) = &app.learn_state.clone() {
        ui.add_space(6.0);
        ui.group(|ui| {
            ui.strong(format!(
                "Học cách tôi nói — Lệnh: {} ({}/{})",
                learn.command_id, learn.collected, learn.total
            ));
            if let Some(suggested) = &learn.suggested {
                ui.label(format!("Các mẫu đã nghe: {:?}", learn.samples));
                ui.strong(format!("Đề xuất alias mới: \"{suggested}\""));
                if !learn.oov.is_empty() {
                    ui.label(format!("Cảnh báo từ ngoài từ vựng: {:?}", learn.oov));
                }
                ui.horizontal(|ui| {
                    if !suggested.is_empty() && ui.button("Xác nhận thêm làm alias").clicked() {
                        app.add_alias_to_command(&learn.command_id, suggested);
                        app.learn_state = None;
                    }
                    if ui.button("Đóng").clicked() {
                        app.learn_state = None;
                    }
                });
            } else {
                ui.label("Hãy nói cụm từ bạn muốn dùng cho lệnh này (3 lần, mỗi lần cách nhau 1 nhịp nghỉ)...");
                if !learn.last_sample.is_empty() {
                    ui.label(format!("Lần gần nhất nghe được: \"{}\"", learn.last_sample));
                }
                if ui.button("Hủy học").clicked() {
                    let _ = app.ipc.send(IpcCommand::CancelLearnPhrase);
                    app.learn_state = None;
                }
            }
        });
    }

    // 4. Form soạn/sửa macro (không cần viết TOML)
    if let Some(mut form) = app.cmd_editor.take() {
        ui.add_space(8.0);
        let mut keep_open = true;
        ui.group(|ui| {
            ui.strong(if form.is_new {
                "Thêm Macro mới"
            } else {
                "Sửa Lệnh / Macro"
            });

            ui.horizontal(|ui| {
                ui.label("ID lệnh:");
                ui.add_enabled(
                    form.is_new,
                    egui::TextEdit::singleline(&mut form.id).desired_width(240.0),
                );
                ui.checkbox(&mut form.dangerous, "Nguy hiểm (hỏi xác nhận)");
                ui.checkbox(&mut form.disabled, "Tắt lệnh này");
            });

            ui.horizontal(|ui| {
                ui.label("Cụm từ Tiếng Việt (phân tách bằng dấu phẩy):");
                ui.add_sized(
                    [340.0, 44.0],
                    egui::TextEdit::singleline(&mut form.phrases_vi),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Cụm từ English (phân tách bằng dấu phẩy):");
                ui.add_sized(
                    [340.0, 44.0],
                    egui::TextEdit::singleline(&mut form.phrases_en),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Alias cá nhân (phân tách bằng dấu phẩy):");
                ui.add_sized([340.0, 44.0], egui::TextEdit::singleline(&mut form.aliases));
            });

            ui.horizontal(|ui| {
                ui.label("Loại hành động:");
                egui::ComboBox::from_id_salt("action_form_kind")
                    .selected_text(form.action_kind.label())
                    .show_ui(ui, |ui| {
                        for k in ActionFormKind::ALL {
                            ui.selectable_value(&mut form.action_kind, *k, k.label());
                        }
                    });
            });

            match form.action_kind {
                ActionFormKind::Launch => {
                    ui.horizontal(|ui| {
                        ui.label("Đường dẫn ứng dụng / .exe / .lnk:");
                        ui.add_sized(
                            [380.0, 44.0],
                            egui::TextEdit::singleline(&mut form.param_a)
                                .hint_text("vd: calc.exe hoặc notepad.exe"),
                        );
                    });
                }
                ActionFormKind::KeyCombo => {
                    ui.horizontal(|ui| {
                        ui.label("Tổ hợp phím (vd Ctrl+C, Alt+F4):");
                        ui.add_sized([260.0, 44.0], egui::TextEdit::singleline(&mut form.param_a));
                    });
                }
                ActionFormKind::TypeText => {
                    ui.horizontal(|ui| {
                        ui.label("Đoạn văn bản cần gõ:");
                        ui.add_sized([380.0, 44.0], egui::TextEdit::singleline(&mut form.param_a));
                    });
                }
                ActionFormKind::Click => {
                    ui.horizontal(|ui| {
                        ui.label("Nút chuột (left/right/middle):");
                        ui.add_sized([160.0, 44.0], egui::TextEdit::singleline(&mut form.param_a));
                        ui.label("Số lần:");
                        ui.add(egui::DragValue::new(&mut form.click_count).range(1..=3));
                    });
                }
                ActionFormKind::KeepExisting => {
                    ui.label("(Giữ nguyên hành động có sẵn của lệnh built-in)");
                }
            }

            ui.horizontal(|ui| {
                if ui.button("Áp dụng vào danh sách").clicked() {
                    if let Some(def) = form.to_command_def() {
                        app.upsert_user_command(def);
                        keep_open = false;
                    } else {
                        app.set_toast("Vui lòng nhập ID lệnh và ít nhất một cụm từ.");
                    }
                }
                if ui.button("Hủy sửa").clicked() {
                    keep_open = false;
                }
            });
        });
        if keep_open {
            app.cmd_editor = Some(form);
        }
    }

    ui.add_space(8.0);

    // 5. Bảng danh sách lệnh
    let query = app.cmd_search.trim().to_lowercase();
    let filter = app.cmd_lang_filter;
    let commands_snapshot = app.merged_commands.clone();
    let mut edit_req: Option<CommandDef> = None;
    let mut delete_id: Option<String> = None;
    let mut learn_req: Option<(String, Lang)> = None;

    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            for cmd in &commands_snapshot {
                if let Some(lang) = filter {
                    let has = match lang {
                        Lang::Vi => !cmd.phrases.vi.is_empty(),
                        Lang::En => !cmd.phrases.en.is_empty(),
                    };
                    if !has {
                        continue;
                    }
                }
                if !query.is_empty() {
                    let hit = cmd.id.to_lowercase().contains(&query)
                        || cmd
                            .phrases
                            .vi
                            .iter()
                            .any(|p| p.to_lowercase().contains(&query))
                        || cmd
                            .phrases
                            .en
                            .iter()
                            .any(|p| p.to_lowercase().contains(&query))
                        || cmd
                            .aliases
                            .iter()
                            .any(|p| p.to_lowercase().contains(&query));
                    if !hit {
                        continue;
                    }
                }

                ui.group(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        let danger_tag = if cmd.dangerous { " [NGUY HIỂM]" } else { "" };
                        let off_tag = if cmd.disabled { " [TẮT]" } else { "" };
                        ui.strong(format!("{}{danger_tag}{off_tag}", cmd.id));
                        if ui.button("Sửa").clicked() {
                            edit_req = Some(cmd.clone());
                        }
                        if ui.button("Học cách tôi nói").clicked() {
                            let learn_lang = if !cmd.phrases.vi.is_empty() {
                                Lang::Vi
                            } else {
                                Lang::En
                            };
                            learn_req = Some((cmd.id.clone(), learn_lang));
                        }
                        if cmd.id.starts_with("user.") && ui.button("Xóa").clicked() {
                            delete_id = Some(cmd.id.clone());
                        }
                    });
                    ui.label(format!(
                        "VI: {}  |  EN: {}  |  Alias: {}",
                        cmd.phrases.vi.join(", "),
                        cmd.phrases.en.join(", "),
                        if cmd.aliases.is_empty() {
                            "—".to_string()
                        } else {
                            cmd.aliases.join(", ")
                        }
                    ));
                });
            }
        });

    if let Some(def) = edit_req {
        app.cmd_editor = Some(CommandEditorForm::from_def(&def));
    }
    if let Some(id) = delete_id {
        app.delete_user_command(&id);
    }
    if let Some((cmd_id, lang)) = learn_req {
        if app.ipc.is_connected() {
            let req_id = app.ipc.send(IpcCommand::StartLearnPhrase {
                command_id: cmd_id.clone(),
                lang,
                reps: 3,
            });
            app.pending.track(req_id, "start_learn");
            app.learn_state = Some(crate::app::LearnUiState {
                command_id: cmd_id,
                collected: 0,
                total: 3,
                last_sample: String::new(),
                samples: Vec::new(),
                suggested: None,
                oov: Vec::new(),
            });
        } else {
            app.set_toast("Cần chạy vocalis.exe để dùng tính năng Học cách tôi nói.");
        }
    }

    ui.add_space(8.0);
    ui.separator();

    // 6. Import / Export commands.toml
    ui.horizontal_wrapped(|ui| {
        ui.label("Đường dẫn file Import / Export:");
        ui.add_sized(
            [300.0, 44.0],
            egui::TextEdit::singleline(&mut app.cmd_io_path)
                .hint_text(r"C:\Users\Public\my-commands.toml"),
        );
        if ui.button("Export lệnh").clicked() {
            let p = PathBuf::from(app.cmd_io_path.trim().trim_matches('"'));
            match toml::to_string_pretty(&app.user_commands)
                .map_err(|e| e.to_string())
                .and_then(|s| fs::write(&p, s).map_err(|e| e.to_string()))
            {
                Ok(()) => app.set_toast(format!("Đã xuất file lệnh ra {}", p.display())),
                Err(e) => app.set_toast(format!("Lỗi xuất file: {e}")),
            }
        }
        if ui.button("Import lệnh").clicked() {
            let p = PathBuf::from(app.cmd_io_path.trim().trim_matches('"'));
            match fs::read_to_string(&p)
                .map_err(|e| e.to_string())
                .and_then(|s| toml::from_str::<CommandsFile>(&s).map_err(|e| e.to_string()))
            {
                Ok(cf) => {
                    app.user_commands = cf;
                    app.rebuild_merged_commands();
                    app.dirty = true;
                    app.set_toast("Đã nhập file lệnh (bấm Lưu để áp dụng vào engine).");
                }
                Err(e) => app.set_toast(format!("Lỗi nhập file TOML: {e}")),
            }
        }
    });
}

#[allow(dead_code)]
fn _unused_helpers(_: BTreeMap<String, String>, _: Phrases, _: ActionSpec) {}
