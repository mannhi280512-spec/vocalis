//! Giao thức IPC JSON Lines giữa tiến trình chính `vocalis.exe` và tiến trình cài đặt
//! `vocalis-settings.exe` qua Windows Named Pipe `\\.\pipe\vocalis-<user-sid>`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Lang, LangChoice, MicStatus, ModeSummary};

/// Tạo đường dẫn Windows Named Pipe theo User SID (tránh xung đột nhiều phiên user).
#[must_use]
pub fn pipe_path_for_sid(user_sid: &str) -> String {
    let clean: String = user_sid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let suffix = if clean.is_empty() {
        "default".to_string()
    } else {
        clean
    };
    format!(r"\\.\pipe\vocalis-{suffix}")
}

/// Request JSON từ Settings (hoặc instance thứ 2) gửi tới Engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcRequest {
    pub id: u64,
    #[serde(flatten)]
    pub cmd: IpcCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd")]
pub enum IpcCommand {
    GetStatus,
    ListDevices,
    SetDevice {
        device_id: String,
    },
    SubscribeMicLevel {
        enabled: bool,
    },
    StartLearnPhrase {
        command_id: String,
        lang: Lang,
        #[serde(default = "default_learn_reps")]
        reps: u8,
    },
    CancelLearnPhrase,
    TestCommand {
        phrase: String,
        lang: Lang,
    },
    ReloadConfig,
    RunBenchmark {
        model: String,
    },
    OpenSettings,
    /// Điều chỉnh độ nhạy VAD trực tiếp (ví dụ sau khi hiệu chỉnh tự động 3s).
    SetVadSensitivity {
        sensitivity: u8,
    },
    /// Chạy bản xem thử trực quan đường đi & hiệu ứng Agent (không gửi chuột/phím thật).
    PreviewAgentDemo,
}

fn default_learn_reps() -> u8 {
    3
}

/// Lệnh điều hướng bằng giọng nói đẩy từ Engine sang cửa sổ Settings khi đang foreground.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsNavAction {
    NextPage,
    PrevPage,
    GoToGeneral,
    GoToAudio,
    GoToLanguage,
    GoToCommands,
    GoToModels,
    GoToAccessibility,
    GoToAbout,
    Save,
    Close,
    FocusWindow,
}

/// Thông điệp từ Engine trả về Client (response theo `id` hoặc push event bất đồng bộ).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IpcServerMessage {
    Response(IpcResponse),
    Event(IpcEvent),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl IpcResponse {
    #[must_use]
    pub fn ok_empty(id: u64) -> Self {
        Self {
            id,
            ok: true,
            data: None,
            error: None,
        }
    }

    #[must_use]
    pub fn ok_value<T: Serialize>(id: u64, value: &T) -> Self {
        Self {
            id,
            ok: true,
            data: serde_json::to_value(value).ok(),
            error: None,
        }
    }

    #[must_use]
    pub fn err(id: u64, msg: impl Into<String>) -> Self {
        Self {
            id,
            ok: false,
            data: None,
            error: Some(msg.into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event")]
pub enum IpcEvent {
    MicLevel {
        rms: f32,
        vad: bool,
    },
    LearnProgress {
        command_id: String,
        collected: u8,
        total: u8,
        last_sample: String,
    },
    LearnResult {
        command_id: String,
        samples: Vec<String>,
        suggested: String,
        oov: Vec<String>,
    },
    SettingsNav {
        action: SettingsNavAction,
    },
    StatusChanged(EngineStatusDto),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatusDto {
    pub mode: ModeSummary,
    pub ui_language: Lang,
    pub dictation_language: LangChoice,
    pub mic: MicStatus,
    pub whisper_loaded: bool,
    pub whisper_model: String,
    pub active_device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceDto {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestCommandDto {
    pub matched_id: Option<String>,
    pub slots: BTreeMap<String, i32>,
    pub oov: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReloadConfigDto {
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkDto {
    pub model: String,
    pub rtf: f64,
    pub recommend: String,
    pub elapsed_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_request_and_event_json_roundtrip() {
        let req = IpcRequest {
            id: 7,
            cmd: IpcCommand::StartLearnPhrase {
                command_id: "mouse.click".to_string(),
                lang: Lang::Vi,
                reps: 3,
            },
        };
        let line = serde_json::to_string(&req).unwrap();
        let parsed: IpcRequest = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed.id, 7);

        let ev = IpcServerMessage::Event(IpcEvent::MicLevel {
            rms: 0.25,
            vad: true,
        });
        let ev_line = serde_json::to_string(&ev).unwrap();
        assert!(ev_line.contains("\"MicLevel\""));
        let parsed_ev: IpcServerMessage = serde_json::from_str(&ev_line).unwrap();
        assert!(matches!(
            parsed_ev,
            IpcServerMessage::Event(IpcEvent::MicLevel { vad: true, .. })
        ));
    }

    #[test]
    fn formats_safe_pipe_path_for_sid() {
        assert_eq!(
            pipe_path_for_sid("S-1-5-21-1234-5678-1001"),
            r"\\.\pipe\vocalis-S-1-5-21-1234-5678-1001"
        );
    }
}
