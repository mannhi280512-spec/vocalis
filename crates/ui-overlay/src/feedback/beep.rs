use core_common::BeepKind;

const BEEP_SAMPLE_RATE: u32 = 16_000;

/// Bộ phát âm beep tổng hợp sóng sine vào buffer WAV trong RAM (ADR-05).
/// Không cần file WAV ngoài, không kéo thêm thư viện audio output.
pub struct Beeper {
    enabled: bool,
    volume: f32,
    wake_wav: Vec<u8>,
    sleep_wav: Vec<u8>,
    ok_wav: Vec<u8>,
    unknown_wav: Vec<u8>,
    error_wav: Vec<u8>,
}

impl Beeper {
    #[must_use]
    pub fn new(enabled: bool, volume: f32) -> Self {
        let vol = volume.clamp(0.0, 1.0);
        Self {
            enabled,
            volume: vol,
            wake_wav: synthesize_two_tone_wav(587.0, 880.0, 55, vol), // D5 -> A5 (tươi sáng)
            sleep_wav: synthesize_two_tone_wav(659.0, 440.0, 60, vol), // E5 -> A4 (hạ xuống)
            ok_wav: synthesize_tone_wav(784.0, 55, vol),              // G5 (ngắn gọn)
            unknown_wav: synthesize_tone_wav(330.0, 75, vol * 0.7),   // E4 (nhẹ)
            error_wav: synthesize_two_tone_wav(293.0, 220.0, 65, vol), // D4 -> A3 (cảnh báo)
        }
    }

    pub fn update(&mut self, enabled: bool, volume: f32) {
        let vol = volume.clamp(0.0, 1.0);
        self.enabled = enabled;
        if (self.volume - vol).abs() > 0.02 {
            *self = Self::new(enabled, vol);
        }
    }

    /// Phát âm beep bất đồng bộ qua `PlaySoundW(SND_MEMORY | SND_ASYNC)` và trả về thời lượng (ms)
    /// để tầng gọi đặt khoảng mute half-duplex (+ 150 ms đuôi).
    pub fn play(&self, kind: BeepKind) -> u64 {
        if !self.enabled || self.volume <= 0.001 {
            return 0;
        }
        let (wav, duration_ms): (&[u8], u64) = match kind {
            BeepKind::Wake => (&self.wake_wav, 120),
            BeepKind::Sleep => (&self.sleep_wav, 130),
            BeepKind::Ok => (&self.ok_wav, 60),
            BeepKind::Unknown => (&self.unknown_wav, 80),
            BeepKind::Error => (&self.error_wav, 140),
        };

        #[cfg(windows)]
        play_wav_memory_async(wav);
        #[cfg(not(windows))]
        let _ = wav;

        duration_ms
    }
}

#[cfg(windows)]
impl Drop for Beeper {
    fn drop(&mut self) {
        use windows::Win32::Media::Audio::{PlaySoundW, SND_FLAGS};
        use windows::core::PCWSTR;
        // SAFETY: Dừng mọi âm thanh đang phát từ buffer RAM trước khi `Vec<u8>` bị giải phóng.
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
        }
    }
}

#[cfg(windows)]
fn play_wav_memory_async(wav: &[u8]) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    use windows::core::PCWSTR;

    // SAFETY: `wav` là buffer WAV PCM hợp lệ thuộc `Beeper` (được dừng phát trong `Beeper::drop`
    // trước khi giải phóng bộ nhớ). `PlaySoundW` với `SND_MEMORY` đọc thẳng buffer này.
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr().cast::<u16>()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// Sinh buffer WAV PCM 16-bit mono chứa sóng sine có envelope mượt (tránh tiếng tách).
#[must_use]
pub fn synthesize_tone_wav(freq_hz: f32, duration_ms: u32, volume: f32) -> Vec<u8> {
    let samples = generate_enveloped_sine(freq_hz, duration_ms, volume);
    encode_wav_pcm16(&samples, BEEP_SAMPLE_RATE)
}

#[must_use]
pub fn synthesize_two_tone_wav(freq1_hz: f32, freq2_hz: f32, each_ms: u32, volume: f32) -> Vec<u8> {
    let mut samples = generate_enveloped_sine(freq1_hz, each_ms, volume);
    samples.extend(generate_enveloped_sine(freq2_hz, each_ms, volume));
    encode_wav_pcm16(&samples, BEEP_SAMPLE_RATE)
}

fn generate_enveloped_sine(freq_hz: f32, duration_ms: u32, volume: f32) -> Vec<i16> {
    let total = ((u64::from(BEEP_SAMPLE_RATE) * u64::from(duration_ms)) / 1000) as usize;
    let fade = (total / 6).max(1);
    let amp = volume.clamp(0.0, 1.0) * 18_000.0;

    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let env = if i < fade {
            i as f32 / fade as f32
        } else if i + fade >= total {
            (total - 1 - i) as f32 / fade as f32
        } else {
            1.0
        };
        let phase = 2.0 * std::f32::consts::PI * freq_hz * (i as f32) / (BEEP_SAMPLE_RATE as f32);
        out.push((phase.sin() * amp * env) as i16);
    }
    out
}

fn encode_wav_pcm16(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_wav_header_in_memory() {
        let wav = synthesize_tone_wav(440.0, 80, 0.5);
        assert!(wav.len() > 44);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
    }
}
