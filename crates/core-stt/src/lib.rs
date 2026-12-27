#![deny(unsafe_op_in_unsafe_fn)]

//! Engine STT hybrid: Vosk (small models, grammar động) cho lệnh/wake/partial
//! và Whisper (whisper-rs, lazy-load) cho chế độ đọc chính tả.

pub use unicode_normalization::UnicodeNormalization;
pub use vosk;
pub use whisper_rs;

/// Chuẩn hóa chuỗi sang Unicode NFC (bắt buộc cho đầu ra tiếng Việt từ Whisper).
#[must_use]
pub fn normalize_nfc(input: &str) -> String {
    input.nfc().collect()
}
