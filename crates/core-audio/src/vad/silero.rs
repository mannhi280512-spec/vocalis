//! Backend Silero VAD tùy chọn (tắt mặc định theo ADR-02).
//! Kích hoạt bằng `--features silero` khi cần tích hợp ONNX Runtime cho môi trường ồn.

use crate::error::AudioError;
use crate::vad::Vad;

pub struct SileroVadStub;

impl Vad for SileroVadStub {
    fn is_speech(&mut self, _frame_i16: &[i16]) -> Result<bool, AudioError> {
        Err(AudioError::UnsupportedConfig(
            "Silero VAD cần model ONNX (chưa đóng gói ở bản mặc định)".to_string(),
        ))
    }

    fn set_sensitivity(&mut self, _sensitivity: u8) {}

    fn reset(&mut self) {}
}
