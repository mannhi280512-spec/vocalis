use thiserror::Error;

/// Lỗi tầng thu âm và xử lý tín hiệu.
#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Không tìm thấy thiết bị thu âm phù hợp: {0}")]
    DeviceUnavailable(String),

    #[error(
        "Micro đang bị Windows Privacy chặn ({0}). Mở ms-settings:privacy-microphone để cấp quyền."
    )]
    PrivacyBlocked(String),

    #[error("Cấu hình thiết bị âm thanh không được hỗ trợ: {0}")]
    UnsupportedConfig(String),

    #[error("Lỗi tạo/chạy luồng thu âm: {0}")]
    Stream(String),

    #[error("Lỗi khởi tạo/xử lý resampler: {0}")]
    Resample(String),

    #[error("Độ dài khung âm thanh không hợp lệ: mong đợi {expected} mẫu, nhận {actual}")]
    InvalidFrameLen { expected: usize, actual: usize },
}
