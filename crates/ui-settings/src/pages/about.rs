//! Trang Giới thiệu: phiên bản, cam kết 100% offline & quyền riêng tư, đường dẫn thư mục và giấy phép.

use eframe::egui;

use crate::app::SettingsApp;

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.heading("Giới thiệu Vocalis");
    ui.add_space(8.0);

    ui.label(format!("Phiên bản: Vocalis v{}", env!("CARGO_PKG_VERSION")));
    ui.label("Phần mềm điều khiển máy tính bằng giọng nói 100% offline, song ngữ Việt–Anh dành cho trợ năng (Assistive Technology).");

    ui.add_space(10.0);
    ui.group(|ui| {
        ui.label("Cam kết quyền riêng tư:");
        ui.label("• Tiến trình engine vocalis.exe không bao giờ kết nối Internet, không gửi telemetry.");
        ui.label("• Không lưu trữ âm thanh người dùng trừ khi bật rõ cờ debug --record-debug / --record-fixture.");
        ui.label("• Kết nối mạng chỉ được dùng trong cửa sổ Cài đặt này khi bạn chủ động bấm Tải Model.");
    });

    ui.add_space(10.0);
    ui.group(|ui| {
        ui.label("Thư mục dữ liệu trên máy:");
        ui.label(format!(
            "• Cấu hình (TOML): {}",
            app.paths.config_dir.display()
        ));
        ui.label(format!(
            "• Model Vosk: {}",
            app.paths.vosk_models_dir().display()
        ));
        ui.label(format!(
            "• Model Whisper: {}",
            app.paths.whisper_models_dir().display()
        ));
        ui.label(format!(
            "• Nhật ký (logs): {}",
            app.paths.logs_dir().display()
        ));
    });

    ui.add_space(10.0);
    ui.group(|ui| {
        ui.label("Thành phần mã nguồn mở chính:");
        ui.label("• Vosk / Kaldi (Apache-2.0) — nhận dạng lệnh streaming với grammar động.");
        ui.label("• whisper.cpp / whisper-rs (MIT) — nhận dạng đọc chính tả tiếng Việt có dấu.");
        ui.label("• earshot (MIT/Apache-2.0) — VAD thuần Rust 2 tầng.");
        ui.label("• egui / eframe + AccessKit (MIT/Apache-2.0) — giao diện Cài đặt hỗ trợ Narrator/NVDA.");
    });
}
