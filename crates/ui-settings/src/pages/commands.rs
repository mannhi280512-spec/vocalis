//! Trang Lệnh & Macro (Material 3 Expressive): tìm kiếm/lọc, trình soạn action dạng form,
//! kiểm tra từ vựng OOV qua IPC, "Học cách tôi nói" (3 lần nói free-form), import/export và khôi phục mặc định.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use core_common::{ActionSpec, CommandDef, CommandsFile, IpcCommand, Lang, ModeSummary, Phrases};
use eframe::egui;

use crate::app::{ActionFormKind, CommandEditorForm, SettingsApp};
use crate::theme::{
    ChipTone, m3_card, m3_chip, m3_danger_button, m3_outlined_button, m3_page_header,
    m3_primary_button, m3_subcard, m3_switch, m3_tonal_button,
};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let p = app.palette();
    m3_page_header(
        ui,
        p,
        "Lệnh & Macro giọng nói",
        "Tìm kiếm, thêm macro bằng biểu mẫu trực quan, kiểm tra từ vựng Vosk OOV và dạy Vocalis cách phát âm của bạn.",
    );

    // Card 1: Công cụ tìm kiếm & kiểm tra nhanh từ vựng OOV
    m3_card(
        ui,
        p,
        "Tìm kiếm & Kiểm tra cụm từ (OOV Vosk)",
        None,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Tìm lệnh:");
                ui.add_sized(
                    [230.0, 44.0],
                    egui::TextEdit::singleline(&mut app.cmd_search)
                        .hint_text("ID hoặc cụm từ..."),
                );

                egui::ComboBox::from_id_salt("cmd_lang_filter")
                    .selected_text(match app.cmd_lang_filter {
                        None => "Ngôn ngữ: Tất cả",
                        Some(Lang::Vi) => "Chỉ Tiếng Việt",
                        Some(Lang::En) => "Chỉ English",
                    })
                    .width(160.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.cmd_lang_filter, None, "Tất cả");
                        ui.selectable_value(&mut app.cmd_lang_filter, Some(Lang::Vi), "Tiếng Việt");
                        ui.selectable_value(&mut app.cmd_lang_filter, Some(Lang::En), "English");
                    });

                if m3_primary_button(ui, p, "+ Thêm macro mới").clicked() {
                    app.cmd_editor = Some(CommandEditorForm::new_empty());
                }

                if m3_outlined_button(ui, p, "Khôi phục mặc định").clicked() {
                    app.user_commands = CommandsFile::default();
                    app.rebuild_merged_commands();
                    app.dirty = true;
                    app.set_toast(
                        "Đã xóa các ghi đè tùy chỉnh và khôi phục bộ lệnh mặc định (bấm Lưu để áp dụng).",
                    );
                }
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Kiểm tra từ vựng:");
                ui.add_sized(
                    [240.0, 44.0],
                    egui::TextEdit::singleline(&mut app.test_phrase_buf)
                        .hint_text("vd: mở máy tính"),
                );
                egui::ComboBox::from_id_salt("test_phrase_lang")
                    .selected_text(app.test_phrase_lang.as_code())
                    .width(76.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.test_phrase_lang, Lang::Vi, "vi");
                        ui.selectable_value(&mut app.test_phrase_lang, Lang::En, "en");
                    });
                if m3_tonal_button(ui, p, "Kiểm tra OOV").clicked()
                    && !app.test_phrase_buf.trim().is_empty()
                {
                    if app.ipc.is_connected() {
                        let id = app.ipc.send(IpcCommand::TestCommand {
                            phrase: app.test_phrase_buf.trim().to_string(),
                            lang: app.test_phrase_lang,
                        });
                        app.pending.track(id, "test_command");
                    } else {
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
                                "Khớp lệnh: {} (slots: {:?}) — mở vocalis.exe để kiểm tra OOV Vosk.",
                                hit.command.id, hit.slots
                            ),
                            None => "Không khớp lệnh nào trong chế độ Command.".to_string(),
                        });
                    }
                }
            });

            if let Some(res) = &app.last_test_result {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(res).color(p.primary));
            }
        },
    );

    // Card 2 (tùy biến): "Học cách tôi nói" (Personal Alias Learning — mục 5.7)
    if let Some(learn) = &app.learn_state.clone() {
        m3_card(
            ui,
            p,
            &format!(
                "Học cách tôi nói — {} ({}/{})",
                learn.command_id, learn.collected, learn.total
            ),
            Some(
                "Nói cụm từ 3 lần tự nhiên để đề xuất alias cá nhân thích nghi với giọng của bạn.",
            ),
            |ui| {
                if let Some(suggested) = &learn.suggested {
                    ui.label(format!("Các mẫu đã nghe: {:?}", learn.samples));
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Đề xuất alias mới:");
                        m3_chip(ui, p, suggested, ChipTone::Success);
                    });
                    if !learn.oov.is_empty() {
                        m3_chip(
                            ui,
                            p,
                            &format!("Cảnh báo từ ngoài từ vựng: {:?}", learn.oov),
                            ChipTone::Danger,
                        );
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if !suggested.is_empty()
                            && m3_primary_button(ui, p, "Xác nhận thêm alias").clicked()
                        {
                            app.add_alias_to_command(&learn.command_id, suggested);
                            app.learn_state = None;
                        }
                        if m3_outlined_button(ui, p, "Đóng").clicked() {
                            app.learn_state = None;
                        }
                    });
                } else {
                    ui.label(
                        "Hãy nói cụm từ bạn muốn dùng cho lệnh này (3 lần, mỗi lần cách nhau 1 nhịp nghỉ)...",
                    );
                    if !learn.last_sample.is_empty() {
                        m3_chip(
                            ui,
                            p,
                            &format!("Lần gần nhất: \"{}\"", learn.last_sample),
                            ChipTone::Primary,
                        );
                    }
                    ui.add_space(6.0);
                    if m3_danger_button(ui, p, "Hủy học").clicked() {
                        let _ = app.ipc.send(IpcCommand::CancelLearnPhrase);
                        app.learn_state = None;
                    }
                }
            },
        );
    }

    // Card 3 (tùy biến): Form soạn/sửa macro (không cần viết TOML)
    if let Some(mut form) = app.cmd_editor.take() {
        let mut keep_open = true;
        let heading = if form.is_new {
            "Thêm Macro mới"
        } else {
            "Chỉnh sửa Lệnh / Macro"
        };
        m3_card(
            ui,
            p,
            heading,
            Some("Điền thông tin trực tiếp trên biểu mẫu — Vocalis tự xuất ra TOML hợp lệ."),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("ID lệnh:");
                    ui.add_enabled(
                        form.is_new,
                        egui::TextEdit::singleline(&mut form.id).desired_width(240.0),
                    );
                });

                m3_switch(
                    ui,
                    p,
                    &mut form.dangerous,
                    "Đánh dấu lệnh nguy hiểm (hỏi xác nhận \"đồng ý\" trong 5 giây)",
                    None,
                );
                m3_switch(ui, p, &mut form.disabled, "Tạm tắt lệnh này", None);

                ui.add_space(4.0);
                ui.label("Cụm từ Tiếng Việt (phân tách bằng dấu phẩy):");
                ui.add_sized(
                    [ui.available_width().min(520.0), 44.0],
                    egui::TextEdit::singleline(&mut form.phrases_vi),
                );
                ui.label("Cụm từ English (phân tách bằng dấu phẩy):");
                ui.add_sized(
                    [ui.available_width().min(520.0), 44.0],
                    egui::TextEdit::singleline(&mut form.phrases_en),
                );
                ui.label("Alias cá nhân (phân tách bằng dấu phẩy):");
                ui.add_sized(
                    [ui.available_width().min(520.0), 44.0],
                    egui::TextEdit::singleline(&mut form.aliases),
                );

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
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
                        ui.label("Đường dẫn ứng dụng / .exe / .lnk:");
                        ui.add_sized(
                            [ui.available_width().min(520.0), 44.0],
                            egui::TextEdit::singleline(&mut form.param_a)
                                .hint_text("vd: calc.exe hoặc notepad.exe"),
                        );
                    }
                    ActionFormKind::KeyCombo => {
                        ui.label("Tổ hợp phím (vd Ctrl+C, Alt+F4):");
                        ui.add_sized([280.0, 44.0], egui::TextEdit::singleline(&mut form.param_a));
                    }
                    ActionFormKind::TypeText => {
                        ui.label("Đoạn văn bản cần gõ:");
                        ui.add_sized(
                            [ui.available_width().min(520.0), 44.0],
                            egui::TextEdit::singleline(&mut form.param_a),
                        );
                    }
                    ActionFormKind::Click => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Nút chuột (left/right/middle):");
                            ui.add_sized(
                                [160.0, 44.0],
                                egui::TextEdit::singleline(&mut form.param_a),
                            );
                            ui.label("Số lần:");
                            ui.add(egui::DragValue::new(&mut form.click_count).range(1..=3));
                        });
                    }
                    ActionFormKind::KeepExisting => {
                        ui.label(
                            egui::RichText::new("(Giữ nguyên hành động có sẵn của lệnh built-in)")
                                .color(p.text_secondary),
                        );
                    }
                }

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if m3_primary_button(ui, p, "Áp dụng vào danh sách").clicked() {
                        if let Some(def) = form.to_command_def() {
                            app.upsert_user_command(def);
                            keep_open = false;
                        } else {
                            app.set_toast("Vui lòng nhập ID lệnh và ít nhất một cụm từ.");
                        }
                    }
                    if m3_outlined_button(ui, p, "Hủy sửa").clicked() {
                        keep_open = false;
                    }
                });
            },
        );
        if keep_open {
            app.cmd_editor = Some(form);
        }
    }

    // Card 4: Danh sách lệnh hiện có
    let query = app.cmd_search.trim().to_lowercase();
    let filter = app.cmd_lang_filter;
    let commands_snapshot = app.merged_commands.clone();
    let mut edit_req: Option<CommandDef> = None;
    let mut delete_id: Option<String> = None;
    let mut learn_req: Option<(String, Lang)> = None;

    m3_card(
        ui,
        p,
        &format!("Danh sách lệnh ({} lệnh)", commands_snapshot.len()),
        Some(
            "Bấm \"Sửa\" để thay cụm từ/hành động hoặc \"Học cách tôi nói\" để thêm alias cá nhân.",
        ),
        |ui| {
            egui::ScrollArea::vertical()
                .max_height(340.0)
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

                        m3_subcard(ui, p, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(&cmd.id);
                                if cmd.dangerous {
                                    m3_chip(ui, p, "NGUY HIỂM", ChipTone::Danger);
                                }
                                if cmd.disabled {
                                    m3_chip(ui, p, "ĐÃ TẮT", ChipTone::Neutral);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if cmd.id.starts_with("user.")
                                            && m3_danger_button(ui, p, "Xóa").clicked()
                                        {
                                            delete_id = Some(cmd.id.clone());
                                        }
                                        if m3_tonal_button(ui, p, "Học cách tôi nói").clicked()
                                        {
                                            let learn_lang = if !cmd.phrases.vi.is_empty() {
                                                Lang::Vi
                                            } else {
                                                Lang::En
                                            };
                                            learn_req = Some((cmd.id.clone(), learn_lang));
                                        }
                                        if m3_outlined_button(ui, p, "Sửa").clicked() {
                                            edit_req = Some(cmd.clone());
                                        }
                                    },
                                );
                            });
                            ui.label(
                                egui::RichText::new(format!(
                                    "VI: {}  ·  EN: {}  ·  Alias: {}",
                                    cmd.phrases.vi.join(", "),
                                    cmd.phrases.en.join(", "),
                                    if cmd.aliases.is_empty() {
                                        "—".to_string()
                                    } else {
                                        cmd.aliases.join(", ")
                                    }
                                ))
                                .size(13.0)
                                .color(p.text_secondary),
                            );
                        });
                    }
                });
        },
    );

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

    // Card 5: Import / Export commands.toml
    m3_card(
        ui,
        p,
        "Sao lưu & Chia sẻ bộ lệnh (Import / Export TOML)",
        None,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_sized(
                    [340.0, 44.0],
                    egui::TextEdit::singleline(&mut app.cmd_io_path)
                        .hint_text(r"C:\Users\Public\my-commands.toml"),
                );
                if m3_tonal_button(ui, p, "Export lệnh").clicked() {
                    let pth = PathBuf::from(app.cmd_io_path.trim().trim_matches('"'));
                    match toml::to_string_pretty(&app.user_commands)
                        .map_err(|e| e.to_string())
                        .and_then(|s| fs::write(&pth, s).map_err(|e| e.to_string()))
                    {
                        Ok(()) => app.set_toast(format!("Đã xuất file lệnh ra {}", pth.display())),
                        Err(e) => app.set_toast(format!("Lỗi xuất file: {e}")),
                    }
                }
                if m3_outlined_button(ui, p, "Import lệnh").clicked() {
                    let pth = PathBuf::from(app.cmd_io_path.trim().trim_matches('"'));
                    match fs::read_to_string(&pth)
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
        },
    );
}

#[allow(dead_code)]
fn _unused_helpers(_: BTreeMap<String, String>, _: Phrases, _: ActionSpec) {}
