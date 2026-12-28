//! Phản hồi giọng nói TTS offline qua Windows SAPI `ISpVoice` (fallback beep nếu thiếu giọng `vi-VN` — ADR-05).

use core_common::Lang;
use tracing::{debug, info, warn};

/// Engine đọc phản hồi giọng nói offline trên Windows UI thread.
pub struct TtsEngine {
    enabled: bool,
    volume: f32,
    #[cfg(windows)]
    voice: Option<windows::Win32::Media::Speech::ISpVoice>,
    has_vi_voice: bool,
    warned_missing_vi: bool,
}

impl TtsEngine {
    /// Khởi tạo `ISpVoice` (yêu cầu COM đã được khởi tạo trên UI thread bằng `ComStaGuard`).
    #[must_use]
    pub fn new(enabled: bool, volume: f32) -> Self {
        #[cfg(windows)]
        let (voice, has_vi_voice) = init_sapi_voice(volume);
        #[cfg(not(windows))]
        let has_vi_voice = false;

        Self {
            enabled,
            volume: volume.clamp(0.0, 1.0),
            #[cfg(windows)]
            voice,
            has_vi_voice,
            warned_missing_vi: false,
        }
    }

    pub fn update(&mut self, enabled: bool, volume: f32) {
        self.enabled = enabled;
        self.volume = volume.clamp(0.0, 1.0);
        #[cfg(windows)]
        if let Some(ref v) = self.voice {
            let vol = (self.volume * 100.0).round().clamp(0.0, 100.0) as u16;
            // SAFETY: `v` là `ISpVoice` COM hợp lệ trên UI thread.
            let _ = unsafe { v.SetVolume(vol) };
        }
    }

    /// Đọc văn bản không chặn (async). Trả `Some(estimated_ms)` nếu phát TTS,
    /// hoặc `None` nếu TTS bị tắt / thiếu giọng tiếng Việt `vi-VN` (caller fallback beep).
    pub fn speak(&mut self, text: &str, lang: Lang) -> Option<u64> {
        if !self.enabled || text.trim().is_empty() {
            return None;
        }

        if lang == Lang::Vi && !self.has_vi_voice {
            if !self.warned_missing_vi {
                self.warned_missing_vi = true;
                warn!(
                    "Chưa cài giọng TTS tiếng Việt ('Microsoft An') trên Windows; tự fallback sang beep. \
                     Để bật giọng đọc tiếng Việt: Settings -> Time & Language -> Language -> Add Vietnamese (Text-to-speech)."
                );
            }
            return None;
        }

        #[cfg(windows)]
        if let Some(ref voice) = self.voice {
            use windows::Win32::Media::Speech::{SPF_ASYNC, SPF_PURGEBEFORESPEAK};
            use windows::core::PCWSTR;

            let mut wide: Vec<u16> = text.encode_utf16().collect();
            wide.push(0);
            let flags = (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0) as u32;
            // SAFETY: `wide` kết thúc bằng NUL UTF-16; `ISpVoice::Speak` sao chép chuỗi trước khi trả về.
            match unsafe { voice.Speak(PCWSTR(wide.as_ptr()), flags, None) } {
                Ok(()) => {
                    // Ước lượng thời lượng nói (~80 ms/ký tự, tối thiểu 600 ms, tối đa 5000 ms) để đặt mute half-duplex.
                    let est_ms = ((text.chars().count() as u64) * 75).clamp(600, 5_000);
                    debug!(lang = lang.as_code(), est_ms, "Spoke TTS feedback");
                    return Some(est_ms);
                }
                Err(err) => {
                    warn!(error = %err, "ISpVoice::Speak failed; falling back to beep");
                }
            }
        }

        None
    }

    #[must_use]
    pub const fn has_vietnamese_voice(&self) -> bool {
        self.has_vi_voice
    }
}

#[cfg(windows)]
fn init_sapi_voice(volume: f32) -> (Option<windows::Win32::Media::Speech::ISpVoice>, bool) {
    use windows::Win32::Media::Speech::{ISpVoice, SpVoice};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

    // SAFETY: COM STA đã được khởi tạo trên UI thread qua `ComStaGuard`.
    let voice: Option<ISpVoice> = unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL) }.ok();
    if let Some(ref v) = voice {
        let vol = (volume.clamp(0.0, 1.0) * 100.0).round() as u16;
        let _ = unsafe { v.SetVolume(vol) };
    }

    // Kiểm tra xem giọng `vi-VN` có tồn tại trong hệ thống không (tránh giọng tiếng Anh đọc chữ Việt sai).
    let has_vi = detect_vi_voice_installed();
    info!(
        sapi_ready = voice.is_some(),
        has_vi_voice = has_vi,
        "Initialized offline Windows TTS engine"
    );
    (voice, has_vi)
}

#[cfg(windows)]
fn detect_vi_voice_installed() -> bool {
    // Kiểm tra nhanh thư mục giọng nói hệ thống của Windows (không cần thêm feature registry).
    let paths = [
        r"C:\Windows\Speech_OneCore\Engines\TTS\vi-VN",
        r"C:\Windows\Speech\Engines\TTS\vi-VN",
    ];
    paths.iter().any(|p| std::path::Path::new(p).exists())
}
