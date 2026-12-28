use std::path::PathBuf;
use thiserror::Error;

/// Lỗi tầng nhận dạng giọng nói (`core-stt`).
#[derive(Debug, Error)]
pub enum SttError {
    #[error("Không tìm thấy hoặc không nạp được model tại {path}")]
    ModelLoad { path: PathBuf },

    #[error("Không tạo được Vosk recognizer (grammar có thể không hợp lệ)")]
    VoskInit,

    #[error("Lỗi xử lý khung âm thanh trong Vosk: {0}")]
    VoskDecode(String),

    #[error("CPU không hỗ trợ tập lệnh AVX2 nên không thể chạy Whisper dictation")]
    CpuMissingAvx2,

    #[error("Model Whisper chưa được nạp")]
    WhisperNotLoaded,

    #[error("Lỗi Whisper: {0}")]
    Whisper(String),

    #[error("Lỗi đọc manifest model: {0}")]
    Manifest(String),
}
