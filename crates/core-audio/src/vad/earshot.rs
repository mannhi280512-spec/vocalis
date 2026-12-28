use earshot::{Detector, FRAME_SIZE};

use crate::error::AudioError;
use crate::vad::Vad;

/// Tầng 2 VAD dùng `earshot v2.0.0` (16 ms = 256 mẫu @ 16 kHz, pure Rust).
pub struct EarshotVad {
    detector: Box<Detector>,
    prob_threshold: f32,
}

impl EarshotVad {
    #[must_use]
    pub fn new(sensitivity: u8) -> Self {
        let mut vad = Self {
            detector: Detector::default_boxed(),
            prob_threshold: 0.5,
        };
        vad.set_sensitivity(sensitivity);
        vad
    }

    /// Ánh xạ `sensitivity` (0..=100) sang ngưỡng xác suất `score.as_f32()`.
    /// - 0 (ít nhạy nhất) → ngưỡng 0.85
    /// - 60 (mặc định) → ngưỡng 0.43
    /// - 100 (rất nhạy, cho người nói yếu) → ngưỡng 0.15
    #[must_use]
    pub fn sensitivity_to_threshold(sensitivity: u8) -> f32 {
        let s = f32::from(sensitivity.min(100)) / 100.0;
        0.85 - 0.70 * s
    }

    /// Trả xác suất tiếng nói `0.0..=1.0` trực tiếp cho khung 256 mẫu.
    pub fn predict_prob(&mut self, frame_i16: &[i16]) -> Result<f32, AudioError> {
        if frame_i16.len() != FRAME_SIZE {
            return Err(AudioError::InvalidFrameLen {
                expected: FRAME_SIZE,
                actual: frame_i16.len(),
            });
        }
        Ok(self.detector.predict(frame_i16).as_f32())
    }
}

impl Vad for EarshotVad {
    fn is_speech(&mut self, frame_i16: &[i16]) -> Result<bool, AudioError> {
        let prob = self.predict_prob(frame_i16)?;
        Ok(prob >= self.prob_threshold)
    }

    fn set_sensitivity(&mut self, sensitivity: u8) {
        self.prob_threshold = Self::sensitivity_to_threshold(sensitivity);
    }

    fn reset(&mut self) {
        self.detector.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_frame_is_not_speech() {
        let mut vad = EarshotVad::new(60);
        let silence = [0_i16; FRAME_SIZE];
        assert!(!vad.is_speech(&silence).unwrap());
    }

    #[test]
    fn rejects_wrong_frame_size() {
        let mut vad = EarshotVad::new(60);
        assert!(vad.is_speech(&[0_i16; 160]).is_err());
    }
}
