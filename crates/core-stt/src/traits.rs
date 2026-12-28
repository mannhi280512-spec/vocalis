use std::time::Duration;

use core_common::{Lang, LangChoice, WordConf};

use crate::error::SttError;

/// Kết quả cuối cùng từ `CommandRecognizer`.
#[derive(Debug, Clone)]
pub struct CommandFinal {
    pub lang: Lang,
    pub text: String,
    pub words: Vec<WordConf>,
    pub mean_conf: f32,
}

/// Kết quả đọc chính tả từ `DictationEngine` (đã chuẩn hóa NFC và qua bộ lọc hallucination).
#[derive(Debug, Clone)]
pub struct DictationResult {
    /// Chuỗi văn bản cuối (rỗng nếu bị bộ lọc hallucination loại bỏ).
    pub text: String,
    pub no_speech_prob: f32,
    pub avg_logprob: f32,
    pub audio_secs: f32,
    pub decode_secs: f32,
    /// Đánh dấu kết quả bị lọc bỏ do hallucination/im lặng.
    pub filtered_out: bool,
}

/// Trait trừu tượng cho bộ nhận dạng lệnh streaming có grammar động (ADR-01, ADR-04).
pub trait CommandRecognizer: Send {
    fn lang(&self) -> Lang;
    fn accept_frames(&mut self, pcm_i16: &[i16]) -> Result<Option<String>, SttError>;
    fn partial(&mut self) -> Option<String>;
    fn final_result(&mut self) -> Result<CommandFinal, SttError>;
    /// Cập nhật grammar động mà không load lại model; trả về danh sách từ OOV (nếu có).
    fn set_grammar(&mut self, phrases: &[String]) -> Result<Vec<String>, SttError>;
    /// Kiểm tra một từ đơn có trong từ vựng của model hay không.
    fn has_word(&mut self, word: &str) -> bool;
    fn reset(&mut self);
}

/// Trait trừu tượng cho bộ nhận dạng đọc chính tả theo từng utterance (ADR-01, ADR-04).
pub trait DictationEngine: Send {
    fn load(&mut self) -> Result<(), SttError>;
    fn unload(&mut self);
    fn is_loaded(&self) -> bool;
    fn idle_elapsed(&self) -> Option<Duration>;
    fn transcribe(
        &mut self,
        pcm_i16: &[i16],
        lang: LangChoice,
    ) -> Result<DictationResult, SttError>;
}

/// Factory trừu tượng tạo các recognizer (cho phép thay thế bằng sherpa-onnx về sau).
pub trait SttEngine: Send + Sync {
    fn create_command_recognizer(&self, lang: Lang)
    -> Result<Box<dyn CommandRecognizer>, SttError>;
    fn create_dictation_engine(&self) -> Result<Box<dyn DictationEngine>, SttError>;
}
