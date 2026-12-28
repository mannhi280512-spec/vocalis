/// Tầng 1 VAD: Cổng năng lượng (RMS + noise floor thích nghi EMA), chi phí CPU gần như bằng 0.
#[derive(Debug, Clone)]
pub struct EnergyGate {
    noise_floor: f32,
    min_abs_rms: f32,
    ratio_threshold: f32,
    last_rms: f32,
}

impl EnergyGate {
    #[must_use]
    pub fn new(sensitivity: u8) -> Self {
        let mut gate = Self {
            noise_floor: 0.004,
            min_abs_rms: 0.008,
            ratio_threshold: 2.2,
            last_rms: 0.0,
        };
        gate.set_sensitivity(sensitivity);
        gate
    }

    /// Tính RMS chuẩn hóa `0.0..=1.0` của khung `i16`.
    #[must_use]
    pub fn compute_rms(frame_i16: &[i16]) -> f32 {
        if frame_i16.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = frame_i16
            .iter()
            .map(|&s| {
                let x = f64::from(s) / 32768.0;
                x * x
            })
            .sum();
        (sum_sq / frame_i16.len() as f64).sqrt() as f32
    }

    /// Cập nhật độ nhạy `0..=100` (cao hơn = dễ mở cổng hơn, phù hợp người nói yếu).
    pub fn set_sensitivity(&mut self, sensitivity: u8) {
        let s = f32::from(sensitivity.min(100)) / 100.0;
        // s = 0 -> ngưỡng tuyệt đối 0.025, tỷ lệ 3.8x noise floor
        // s = 0.6 -> ngưỡng tuyệt đối 0.008, tỷ lệ 2.2x noise floor
        // s = 1.0 -> ngưỡng tuyệt đối 0.0025, tỷ lệ 1.4x noise floor
        self.min_abs_rms = 0.025 * (1.0 - s) + 0.0025 * s;
        self.ratio_threshold = 3.8 * (1.0 - s) + 1.4 * s;
    }

    /// Xử lý 1 khung âm thanh: trả `true` nếu vượt cổng năng lượng.
    pub fn process(&mut self, frame_i16: &[i16]) -> bool {
        let rms = Self::compute_rms(frame_i16);
        self.last_rms = rms;

        let threshold = self
            .min_abs_rms
            .max(self.noise_floor * self.ratio_threshold);
        let active = rms >= threshold;

        if !active && rms > 0.0 {
            // Cập nhật noise floor chậm theo EMA khi không có tiếng nói.
            self.noise_floor = (self.noise_floor * 0.98 + rms * 0.02).clamp(0.0005, 0.15);
        }
        active
    }

    /// Đặt noise floor trực tiếp từ một đoạn im lặng (vd 3 giây hiệu chỉnh tự động).
    pub fn calibrate(&mut self, silence_pcm: &[i16]) {
        let rms = Self::compute_rms(silence_pcm);
        if rms > 0.0 {
            self.noise_floor = rms.clamp(0.0005, 0.15);
        }
    }

    #[must_use]
    pub fn last_rms(&self) -> f32 {
        self.last_rms
    }

    #[must_use]
    pub fn noise_floor(&self) -> f32 {
        self.noise_floor
    }

    pub fn reset(&mut self) {
        self.last_rms = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_stays_closed_and_speech_opens_gate() {
        let mut gate = EnergyGate::new(60);
        let silence = [0_i16; 256];
        assert!(!gate.process(&silence));

        let loud: Vec<i16> = (0..256)
            .map(|i| if i % 2 == 0 { 6000 } else { -6000 })
            .collect();
        assert!(gate.process(&loud));
    }
}
