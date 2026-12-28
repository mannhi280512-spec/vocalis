use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::mode::Lang;

/// Thông tin thiết bị thu âm thân thiện với người dùng.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    /// ID ổn định của thiết bị (từ `cpal::DeviceId`).
    pub id: String,
    /// Tên hiển thị thân thiện.
    pub name: String,
    /// Có phải thiết bị mặc định hệ thống hay không.
    pub is_default: bool,
}

/// Các lỗi tầng audio cần AudioSupervisor xử lý và báo người dùng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioFault {
    /// Micro bị rút hoặc không còn khả dụng.
    DeviceUnavailable(String),
    /// Windows Privacy đang chặn quyền micro (`ms-settings:privacy-microphone`).
    PrivacyBlocked(String),
    /// Driver trả toàn 0 liên tục trong 10 giây (stream "câm").
    SilentStream,
    /// Lỗi mở/chạy stream khác.
    StreamError(String),
}

/// Trạng thái micro hiển thị trên Status Bar / Tray / IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MicStatus {
    Ok { device_name: String },
    Reconnecting { reason: String },
    PrivacyBlocked,
    Paused,
}

/// Sự kiện từ tầng audio/DSP gửi tới STT và Router.
#[derive(Debug, Clone)]
pub enum AudioEvent {
    SpeechStart {
        t: Instant,
    },
    /// Khung PCM 16 kHz mono `i16` trong lúc đang có tiếng nói.
    Frames(Arc<[i16]>),
    /// Kết thúc một đoạn tiếng nói kèm toàn bộ utterance (đã gồm pre-roll).
    SpeechEnd {
        t: Instant,
        utterance: Arc<[i16]>,
    },
    /// Đoạn quá ngắn (< min_speech_ms) bị hủy, cần reset recognizer.
    SpeechDiscarded,
    /// Mức âm lượng RMS chuẩn hóa 0.0..=1.0 (gửi ~10 Hz khi cần).
    Level {
        rms: f32,
        vad: bool,
    },
    /// Lỗi tầng audio.
    Fault(AudioFault),
    /// Đã khôi phục thu âm thành công.
    Recovered {
        device_name: String,
    },
}

/// Loại âm beep phản hồi đa giác quan (ADR-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeepKind {
    Wake,
    Sleep,
    Ok,
    Unknown,
    Error,
}

/// Độ tin cậy từng từ trả về từ Vosk.
#[derive(Debug, Clone, PartialEq)]
pub struct WordConf {
    pub word: String,
    pub conf: f32,
}

/// Sự kiện từ engine STT gửi về Router.
#[derive(Debug, Clone)]
pub enum SttEvent {
    Partial {
        lang: Lang,
        text: String,
    },
    Final {
        lang: Lang,
        text: String,
        words: Vec<WordConf>,
        mean_conf: f32,
        t_end: Instant,
    },
    DictationText {
        text: String,
        no_speech_prob: f32,
        avg_logprob: f32,
    },
    DictationQueueFull,
    Error {
        engine: &'static str,
        message: String,
    },
}
