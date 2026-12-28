#![deny(unsafe_op_in_unsafe_fn)]

//! Engine STT hybrid: Vosk (small models, grammar động) cho lệnh/wake/partial
//! và Whisper (`whisper-rs`, lazy-load) cho chế độ đọc chính tả.

pub mod arbitration;
pub mod bench;
pub mod error;
pub mod hallucination;
pub mod models;
pub mod traits;
pub mod vosk_cmd;
pub mod whisper_dict;

pub use arbitration::{ArbitrationDecision, arbitrate};
pub use bench::{BenchmarkReport, SMALL_RTF_RECOMMEND_THRESHOLD, benchmark_whisper};
pub use error::SttError;
pub use hallucination::{HallucinationConfig, HallucinationFilter};
pub use models::{ModelEntry, ModelsManifest};
pub use traits::{CommandFinal, CommandRecognizer, DictationEngine, DictationResult, SttEngine};
pub use unicode_normalization::UnicodeNormalization;
pub use vosk;
pub use vosk_cmd::VoskCommandRecognizer;
pub use whisper_dict::{WhisperConfig, WhisperDictationEngine};
pub use whisper_rs;

/// Chuẩn hóa chuỗi sang Unicode NFC (bắt buộc cho đầu ra tiếng Việt từ Whisper).
#[must_use]
pub fn normalize_nfc(input: &str) -> String {
    input.nfc().collect()
}
