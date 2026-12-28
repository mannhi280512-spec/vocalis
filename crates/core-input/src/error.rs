use thiserror::Error;

/// Lỗi tầng giả lập đầu vào (`core-input`).
#[derive(Debug, Error)]
pub enum InputError {
    #[error(
        "Cửa sổ này đang chạy quyền quản trị (integrity cao hơn), Vocalis không điều khiển được"
    )]
    UipiBlocked { target_exe: Option<String> },

    #[error("Windows đang ở Secure Desktop (UAC / màn hình khóa), tạm dừng gửi phím/chuột")]
    SecureDesktop,

    #[error("Cửa sổ đang chọn đã thay đổi giữa lúc gõ, đã dừng phần còn lại")]
    ForegroundChanged,

    #[error("Không gửi được đủ sự kiện SendInput (gửi {sent}/{expected}, lỗi OS: {os_err})")]
    SendInputFailed {
        sent: u32,
        expected: u32,
        os_err: u32,
    },

    #[error("Tổ hợp phím không hợp lệ: {0}")]
    InvalidKeyCombo(String),

    #[error("Lỗi clipboard: {0}")]
    Clipboard(String),

    #[error("Không mở được ứng dụng '{target}': {reason}")]
    LaunchFailed { target: String, reason: String },

    #[error("Nền tảng hiện tại chưa hỗ trợ hành động này")]
    UnsupportedPlatform,
}
