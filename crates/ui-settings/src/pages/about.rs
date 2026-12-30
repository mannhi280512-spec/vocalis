//! Trang Giới thiệu (Material 3 Expressive): phiên bản, cam kết 100% offline & quyền riêng tư,
//! đường dẫn dữ liệu và giấy phép mã nguồn mở.

use eframe::egui;

use crate::app::SettingsApp;
use crate::theme::{
    ChipTone, m3_card, m3_chip, m3_outlined_button, m3_page_header, m3_primary_button,
};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let p = app.palette();
    m3_page_header(
        ui,
        p,
        "Giới thiệu Vocalis",
        "Phần mềm điều khiển máy tính bằng giọng nói 100% offline, song ngữ Việt–Anh dành cho trợ năng (Assistive Technology).",
    );

    m3_card(ui, p, "Thông tin phiên bản", None, |ui| {
        ui.horizontal_wrapped(|ui| {
            m3_chip(
                ui,
                p,
                &format!("Vocalis v{}", env!("CARGO_PKG_VERSION")),
                ChipTone::Primary,
            );
            m3_chip(ui, p, "100% Offline Engine", ChipTone::Success);
            m3_chip(ui, p, "MIT OR Apache-2.0", ChipTone::Neutral);
        });
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(&app.update_checker.last_status)
                .size(12.5)
                .color(p.text_secondary),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let check_label = if app.update_checker.checking {
                "Đang kiểm tra..."
            } else {
                "Kiểm tra cập nhật"
            };
            if m3_primary_button(ui, p, check_label).clicked() {
                app.update_checker.trigger_check(ui.ctx(), true);
            }
            if m3_outlined_button(ui, p, "Xem chi tiết phiên bản").clicked() {
                app.update_checker.show_details_modal = true;
            }
        });
    });

    m3_card(
        ui,
        p,
        "Cam kết quyền riêng tư tuyệt đối",
        None,
        |ui| {
            ui.label("• Tiến trình chính vocalis.exe không chứa thư viện HTTP/TLS, không kết nối Internet, không telemetry.");
            ui.label("• Không bao giờ lưu trữ âm thanh người dùng trừ khi bật rõ cờ debug --record-debug / --record-fixture.");
            ui.label("• Kết nối mạng chỉ được sử dụng trong cửa sổ Cài đặt này khi bạn chủ động bấm Tải Model từ manifest.");
        },
    );

    m3_card(ui, p, "Thư mục dữ liệu trên máy", None, |ui| {
        ui.label(format!(
            "• Cấu hình (TOML): {}",
            app.paths.config_dir.display()
        ));
        ui.label(format!(
            "• Model Vosk: {}",
            app.paths.vosk_models_dir().display()
        ));
        ui.label(format!(
            "• Model Whisper / PhoWhisper: {}",
            app.paths.whisper_models_dir().display()
        ));
        ui.label(format!(
            "• Nhật ký (logs): {}",
            app.paths.logs_dir().display()
        ));
    });

    m3_card(ui, p, "Thành phần mã nguồn mở chính", None, |ui| {
        ui.label("• Vosk / Kaldi (Apache-2.0) — nhận dạng lệnh streaming với grammar động.");
        ui.label("• whisper.cpp / whisper-rs (MIT) & VinAI PhoWhisper (BSD-3-Clause) — đọc chính tả tiếng Việt có dấu.");
        ui.label("• earshot (MIT/Apache-2.0) — VAD thuần Rust 2 tầng siêu nhẹ.");
        ui.label("• egui / eframe + AccessKit (MIT/Apache-2.0) — giao diện Cài đặt hỗ trợ Narrator/NVDA.");
    });
}
