//! Trang Trợ năng & Lưới chuột (Liquid Glass / Material 3 / High Contrast):
//! dropdown chọn chủ đề (Liquid Glass Dark / Liquid Glass Light / High Contrast), phóng đại 100–250%,
//! phản hồi Beep & TTS, thanh trạng thái kính mờ, Lưới chuột và ngưỡng confidence cho giọng yếu/ngọng.

use core_common::IpcCommand;
use eframe::egui;

use crate::app::SettingsApp;
use crate::theme::{
    ThemeKind, m3_card, m3_outlined_button, m3_page_header, m3_primary_button, m3_switch,
    m3_tonal_button,
};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let p = app.palette();
    m3_page_header(
        ui,
        p,
        "Trợ năng, Overlay & Lưới chuột",
        "Tùy chỉnh giao diện tương phản cao, cỡ chữ phóng đại 100–250%, phản hồi đa giác quan và Lưới chuột.",
    );

    // Card 1: Chủ đề màu (Liquid Glass / High Contrast) & Phóng đại cỡ chữ Settings
    m3_card(
        ui,
        p,
        "Giao diện Liquid Glass & Trợ năng (AccessKit / Narrator)",
        Some(
            "Chọn Liquid Glass Dark, Liquid Glass Light hoặc High Contrast. Chủ đề được đồng bộ sang thanh Status Bar khi bấm Lưu.",
        ),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Chủ đề giao diện (Theme):");
                let mut picked_theme = app.theme;
                egui::ComboBox::from_id_salt("vocalis_theme_selector")
                    .selected_text(app.theme.label())
                    .width(340.0)
                    .show_ui(ui, |ui| {
                        for kind in ThemeKind::ALL {
                            ui.selectable_value(&mut picked_theme, *kind, kind.label());
                        }
                    });
                if picked_theme != app.theme {
                    app.theme = picked_theme;
                    app.settings.overlay.theme = picked_theme.slug().to_string();
                    app.dirty = true;
                }
            });

            ui.add_space(6.0);
            // Nút chọn nhanh dạng Floating Pill cho 3 chế độ chính (thuận tiện dùng Mouse Grid)
            ui.horizontal_wrapped(|ui| {
                for (kind, short_label) in [
                    (ThemeKind::LiquidGlassDark, "Liquid Glass Dark"),
                    (ThemeKind::LiquidGlassLight, "Liquid Glass Light"),
                    (ThemeKind::HighContrast, "High Contrast"),
                ] {
                    let clicked = if app.theme == kind {
                        m3_primary_button(ui, p, short_label).clicked()
                    } else {
                        m3_outlined_button(ui, p, short_label).clicked()
                    };
                    if clicked {
                        app.theme = kind;
                        app.settings.overlay.theme = kind.slug().to_string();
                        app.dirty = true;
                    }
                }
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Phóng đại cỡ chữ (100% – 250%):");
                let mut pct = (app.ui_scale * 100.0).round() as u32;
                if ui
                    .add(egui::Slider::new(&mut pct, 100..=250).suffix("%"))
                    .changed()
                {
                    app.ui_scale = (pct as f32 / 100.0).clamp(1.0, 2.5);
                }
            });
        },
    );

    // Card 2: Phản hồi đa giác quan (Beep + TTS)
    m3_card(
        ui,
        p,
        "Phản hồi âm thanh (Beep & Giọng nói TTS)",
        Some(
            "Kết hợp màu sắc, biểu tượng, chữ và âm thanh để không truyền đạt thông tin chỉ bằng màu.",
        ),
        |ui| {
            if m3_switch(
                ui,
                p,
                &mut app.settings.feedback.beep,
                "Phát âm Beep phân biệt trạng thái",
                Some("Âm khác nhau cho: đã thức, đi ngủ, lệnh OK, không hiểu và báo lỗi."),
            )
            .changed()
            {
                app.dirty = true;
            }
            if m3_switch(
                ui,
                p,
                &mut app.settings.feedback.tts,
                "Đọc phản hồi bằng giọng nói Windows TTS offline",
                Some("Tự động chuyển sang Beep nếu Windows chưa cài giọng tiếng Việt (Microsoft An)."),
            )
            .changed()
            {
                app.dirty = true;
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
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
        },
    );

    // Card 3: Thanh trạng thái (Status Bar) & Mouse Grid
    m3_card(
        ui,
        p,
        "Thanh trạng thái (Status Bar) & Lưới chuột (Mouse Grid)",
        Some(
            "Tùy chỉnh vị trí thanh trạng thái, chế độ lưới đệ quy 3×3 / dày và màu tương phản cao.",
        ),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Vị trí thanh trạng thái:");
                egui::ComboBox::from_id_salt("overlay_pos")
                    .selected_text(&app.settings.overlay.position)
                    .show_ui(ui, |ui| {
                        for (val, label) in [
                            ("top-center", "Giữa cạnh trên — Dynamic Island (mặc định)"),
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

            ui.horizontal_wrapped(|ui| {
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

            if m3_switch(
                ui,
                p,
                &mut app.settings.overlay.high_contrast,
                "Tăng độ đậm nền & tương phản cho thanh trạng thái kính mờ",
                Some("Giữ hiệu ứng kính mờ nhưng tăng độ đục và tương phản chữ để dễ đọc hơn."),
            )
            .changed()
            {
                app.dirty = true;
            }
            if m3_switch(
                ui,
                p,
                &mut app.settings.overlay.follow_system_high_contrast,
                "Tự động về màu đặc tương phản cao khi Windows bật High Contrast",
                Some("Tự tắt trong suốt và dùng bảng màu hệ thống khi Windows High Contrast hoạt động."),
            )
            .changed()
            {
                app.dirty = true;
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                ui.label("Chế độ Lưới chuột:");
                egui::ComboBox::from_id_salt("grid_mode")
                    .selected_text(&app.settings.grid.mode)
                    .show_ui(ui, |ui| {
                        for (val, label) in [
                            ("recursive3x3", "Đệ quy 3×3 (phím điện thoại 1–9, mặc định)"),
                            ("dense", "Lưới dày N×M (chọn 1 lần)"),
                        ] {
                            if ui
                                .selectable_value(
                                    &mut app.settings.grid.mode,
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

            ui.horizontal_wrapped(|ui| {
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
                        [110.0, 44.0],
                        egui::TextEdit::singleline(&mut app.settings.grid.line_color),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
                ui.label("Màu chữ nhãn:");
                if ui
                    .add_sized(
                        [110.0, 44.0],
                        egui::TextEdit::singleline(&mut app.settings.grid.label_fg),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
                ui.label("Màu nền nhãn:");
                if ui
                    .add_sized(
                        [110.0, 44.0],
                        egui::TextEdit::singleline(&mut app.settings.grid.label_bg),
                    )
                    .changed()
                {
                    app.dirty = true;
                }
            });
        },
    );

    // Card 3.5: Gợi ý trước đường đi & Hiệu ứng nổi bật của Agent
    m3_card(
        ui,
        p,
        "Hiệu ứng Agent & Gợi ý trước đường đi",
        Some(
            "Vẽ đường dẫn động, vòng ngắm mục tiêu, sóng lan tỏa, nhãn hành động nổi và hào quang viền màn hình trước khi Agent thực thi (100% offline, click-through).",
        ),
        |ui| {
            if m3_switch(
                ui,
                p,
                &mut app.settings.overlay.agent_effects_enabled,
                "Bật gợi ý trước đường đi & hiệu ứng Agent",
                Some("Hiển thị lộ trình gợi ý ngắn trước khi Agent tự động di chuyển, bấm chuột hoặc chạy Macro."),
            )
            .changed()
            {
                app.dirty = true;
            }

            ui.add_enabled_ui(app.settings.overlay.agent_effects_enabled, |ui| {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Thời gian xem trước đường đi (ms):");
                    if ui
                        .add(
                            egui::Slider::new(&mut app.settings.overlay.agent_preview_ms, 0..=800)
                                .step_by(50.0)
                                .suffix(" ms"),
                        )
                        .changed()
                    {
                        app.dirty = true;
                    }
                });
                ui.label(
                    egui::RichText::new(
                        "Mặc định 350 ms: vẽ đường đi dự kiến rồi tự chạy ngay; đặt 0 ms để chạy tức thì chỉ kèm hiệu ứng nổi bật.",
                    )
                    .small()
                    .color(p.text_secondary),
                );

                ui.add_space(4.0);
                if m3_switch(
                    ui,
                    p,
                    &mut app.settings.overlay.agent_path_preview,
                    "Đường dẫn động, vòng ngắm mục tiêu & sóng lan tỏa",
                    Some("Vẽ đường cong phát sáng có mũi tên, đánh số bước kéo thả/Macro và vòng sóng khi click."),
                )
                .changed()
                {
                    app.dirty = true;
                }
                if m3_switch(
                    ui,
                    p,
                    &mut app.settings.overlay.agent_screen_aura,
                    "Hào quang phát sáng viền màn hình (Agent Active Aura)",
                    Some("Tỏa viền sáng Siri quanh 4 cạnh màn hình & Dynamic Island mỗi khi Agent đang thực thi."),
                )
                .changed()
                {
                    app.dirty = true;
                }
                if m3_switch(
                    ui,
                    p,
                    &mut app.settings.overlay.agent_action_badge,
                    "Nhãn hành động nổi (Action Badge) cạnh điểm đích",
                    Some("Hiển thị hộp nhỏ ghi tên thao tác (Nhấp đúp, Kéo thả, Cuộn...) kèm thanh tiến trình."),
                )
                .changed()
                {
                    app.dirty = true;
                }

                ui.add_space(8.0);
                if m3_tonal_button(ui, p, "⚡ Xem thử hiệu ứng đường đi Agent").clicked() {
                    if app.ipc.is_connected() {
                        let id = app.ipc.send(IpcCommand::PreviewAgentDemo);
                        app.pending.track(id, "preview_agent_demo");
                        app.set_toast("Đang phát bản xem thử đường đi & hiệu ứng Agent (chỉ hiển thị, không bấm chuột thật)...");
                    } else {
                        app.set_toast("Hãy mở vocalis.exe trước để xem thử hiệu ứng Agent trực tiếp trên màn hình.");
                    }
                }
            });
        },
    );

    // Card 4: Hỗ trợ người nói yếu / ngọng
    m3_card(
        ui,
        p,
        "Ngưỡng nhận dạng (Hỗ trợ giọng yếu / nói ngọng)",
        Some(
            "Hạ nhẹ ngưỡng nếu Vocalis thường bỏ sót lệnh; bật xác nhận mọi lệnh khi mới làm quen.",
        ),
        |ui| {
            ui.horizontal_wrapped(|ui| {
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
            ui.horizontal_wrapped(|ui| {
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
            if m3_switch(
                ui,
                p,
                &mut app.settings.recognition.confirm_all_commands,
                "Hỏi xác nhận cho MỌI lệnh",
                Some("An toàn tối đa cho giai đoạn mới tập dùng điều khiển bằng giọng nói."),
            )
            .changed()
            {
                app.dirty = true;
            }
        },
    );
}
