pub mod earshot;
pub mod energy;
#[cfg(feature = "silero")]
pub mod silero;

use crate::error::AudioError;

pub use self::earshot::EarshotVad;
pub use self::energy::EnergyGate;

/// Độ dài chuẩn một khung VAD cho `earshot v2.0.0` (256 mẫu = 16 ms @ 16 kHz).
pub const VAD_FRAME_SAMPLES: usize = ::earshot::FRAME_SIZE;
pub const VAD_FRAME_MS: u32 = 16;

/// Trait trừu tượng cho bộ phát hiện tiếng nói (VAD).
pub trait Vad: Send {
    fn is_speech(&mut self, frame_i16: &[i16]) -> Result<bool, AudioError>;
    fn set_sensitivity(&mut self, sensitivity: u8);
    fn reset(&mut self);
}

/// VAD 2 tầng theo ADR-02:
/// - Tầng 1: `EnergyGate` (RMS + noise floor thích nghi EMA, gần như 0 CPU khi im lặng).
/// - Tầng 2: `EarshotVad` (mạng ML nhẹ 16 ms), chỉ chạy khi tầng 1 mở cổng hoặc đang trong đuôi giữ trạng thái.
pub struct TwoStageVad {
    energy: EnergyGate,
    ml: EarshotVad,
    gate_hold_frames: u32,
}

impl TwoStageVad {
    #[must_use]
    pub fn new(sensitivity: u8) -> Self {
        Self {
            energy: EnergyGate::new(sensitivity),
            ml: EarshotVad::new(sensitivity),
            gate_hold_frames: 0,
        }
    }

    /// Trả về RMS chuẩn hóa `0.0..=1.0` của khung gần nhất.
    #[must_use]
    pub fn last_rms(&self) -> f32 {
        self.energy.last_rms()
    }

    /// Hiệu chỉnh noise floor từ đoạn im lặng 3 giây (dùng cho nút Hiệu chỉnh tự động trong Settings).
    pub fn calibrate_noise_floor(&mut self, silence_pcm: &[i16]) {
        self.energy.calibrate(silence_pcm);
    }
}

impl Vad for TwoStageVad {
    fn is_speech(&mut self, frame_i16: &[i16]) -> Result<bool, AudioError> {
        let energy_active = self.energy.process(frame_i16);
        if energy_active {
            // Giữ tầng 2 hoạt động thêm ~320 ms (20 khung) để không cắt đứt phụ âm yếu giữa từ.
            self.gate_hold_frames = 20;
        } else if self.gate_hold_frames > 0 {
            self.gate_hold_frames -= 1;
        } else {
            // Im lặng kéo dài: bỏ qua hoàn toàn tầng ML để giữ CPU < 1%.
            return Ok(false);
        }

        self.ml.is_speech(frame_i16)
    }

    fn set_sensitivity(&mut self, sensitivity: u8) {
        self.energy.set_sensitivity(sensitivity);
        self.ml.set_sensitivity(sensitivity);
    }

    fn reset(&mut self) {
        self.energy.reset();
        self.ml.reset();
        self.gate_hold_frames = 0;
    }
}
