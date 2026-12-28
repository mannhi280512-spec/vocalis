use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler, WindowFunction};

use crate::error::AudioError;

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Bộ resample mono `f32` về chuẩn **16 kHz mono `i16`** dùng `rubato::Fft` có lọc chống aliasing.
/// Tái sử dụng toàn bộ buffer nội bộ sau khi khởi tạo để tránh cấp phát lặp trên vòng lặp nóng.
pub struct MonoResampler {
    inner: Option<Fft<f32>>,
    in_buf: Vec<f32>,
    out_buf: Vec<f32>,
    pending: Vec<f32>,
    chunk_in: usize,
}

impl MonoResampler {
    /// Khởi tạo bộ resample từ `src_rate` về `16_000 Hz`.
    /// Nếu `src_rate == 16_000`, hoạt động ở chế độ passthrough (không tốn CPU FFT).
    pub fn new(src_rate: u32) -> Result<Self, AudioError> {
        if src_rate == 0 {
            return Err(AudioError::Resample(
                "Sample rate đầu vào không thể bằng 0".to_string(),
            ));
        }
        if src_rate == TARGET_SAMPLE_RATE {
            return Ok(Self {
                inner: None,
                in_buf: Vec::new(),
                out_buf: Vec::new(),
                pending: Vec::new(),
                chunk_in: 0,
            });
        }

        // Khối ~32 ms ở tần số đầu vào (48kHz -> 1536 mẫu, 44.1kHz -> ~1411 mẫu) để giữ độ trễ thấp.
        let desired_chunk = ((src_rate as usize) * 32 / 1000).max(256);
        let fft = Fft::<f32>::new_custom(
            src_rate as usize,
            TARGET_SAMPLE_RATE as usize,
            desired_chunk,
            1,
            1,
            WindowFunction::BlackmanHarris2,
            FixedSync::Input,
        )
        .map_err(|e| AudioError::Resample(e.to_string()))?;

        let chunk_in = fft.input_frames_next();
        let max_out = fft.output_frames_max();

        Ok(Self {
            inner: Some(fft),
            in_buf: vec![0.0_f32; chunk_in],
            out_buf: vec![0.0_f32; max_out],
            pending: Vec::with_capacity(chunk_in * 2),
            chunk_in,
        })
    }

    /// Đẩy thêm các mẫu mono `f32` ở `src_rate` và ghi các mẫu `i16` 16 kHz đã xử lý vào `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<i16>) -> Result<(), AudioError> {
        let Some(fft) = self.inner.as_mut() else {
            out.reserve(input.len());
            for &s in input {
                out.push(f32_to_i16(s));
            }
            return Ok(());
        };

        self.pending.extend_from_slice(input);

        let mut consumed = 0usize;
        while self.pending.len() - consumed >= self.chunk_in {
            self.in_buf
                .copy_from_slice(&self.pending[consumed..consumed + self.chunk_in]);
            consumed += self.chunk_in;

            let in_adapter = InterleavedSlice::new(&self.in_buf, 1, self.chunk_in)
                .map_err(|e| AudioError::Resample(e.to_string()))?;
            let out_cap = self.out_buf.len();
            let mut out_adapter = InterleavedSlice::new_mut(&mut self.out_buf, 1, out_cap)
                .map_err(|e| AudioError::Resample(e.to_string()))?;

            let (_, written) = fft
                .process_into_buffer(&in_adapter, &mut out_adapter, None)
                .map_err(|e| AudioError::Resample(e.to_string()))?;

            out.reserve(written);
            for &s in &self.out_buf[..written] {
                out.push(f32_to_i16(s));
            }
        }

        if consumed > 0 {
            self.pending.drain(..consumed);
        }
        Ok(())
    }

    /// Xóa trạng thái đệm khi khởi động lại stream.
    pub fn reset(&mut self) {
        self.pending.clear();
        if let Some(fft) = self.inner.as_mut() {
            fft.reset();
        }
    }
}

#[inline]
fn f32_to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * 32767.0) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passthrough_16k_preserves_samples() {
        let mut rs = MonoResampler::new(16_000).unwrap();
        let input = [0.0_f32, 0.5, -0.5, 1.0, -1.0];
        let mut out = Vec::new();
        rs.process(&input, &mut out).unwrap();
        assert_eq!(out.len(), 5);
        assert_eq!(out[0], 0);
        assert_eq!(out[3], 32767);
        assert_eq!(out[4], -32767);
    }

    #[test]
    fn resamples_48k_to_16k_with_expected_length() {
        let mut rs = MonoResampler::new(48_000).unwrap();
        // 1 giây sóng sine 440 Hz ở 48 kHz
        let input: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * (i as f32) / 48_000.0).sin() * 0.5)
            .collect();
        let mut out = Vec::new();
        rs.process(&input, &mut out).unwrap();
        // Độ dài đầu ra xấp xỉ 16_000 mẫu (sai lệch nhỏ do phần dư chunk cuối)
        assert!(
            (14_500..=16_500).contains(&out.len()),
            "unexpected output len: {}",
            out.len()
        );
        // Biên độ đỉnh không suy giảm bất thường
        let peak = out.iter().map(|&s| s.unsigned_abs()).max().unwrap_or(0);
        assert!(peak > 12_000, "unexpected low peak: {peak}");
    }

    #[test]
    fn resamples_44100_to_16k() {
        let mut rs = MonoResampler::new(44_100).unwrap();
        let input: Vec<f32> = (0..44_100)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * (i as f32) / 44_100.0).sin() * 0.4)
            .collect();
        let mut out = Vec::new();
        rs.process(&input, &mut out).unwrap();
        assert!(
            (14_000..=16_500).contains(&out.len()),
            "unexpected 44.1k->16k len: {}",
            out.len()
        );
    }
}
