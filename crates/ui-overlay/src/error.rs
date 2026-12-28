use thiserror::Error;

/// Lỗi tầng giao diện Win32 (`ui-overlay`).
#[derive(Debug, Error)]
pub enum UiError {
    #[error("Không thể khởi chạy Win32 UI thread: {0}")]
    ThreadSpawn(String),

    #[error("Không thể tạo cửa sổ Win32: {0}")]
    WindowCreate(String),

    #[error("Kênh giao tiếp UI đã đóng")]
    ChannelClosed,
}
