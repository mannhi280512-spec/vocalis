use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::CommonError;
use crate::mode::{Lang, LangChoice};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Toàn bộ cấu hình `settings.toml` của Vocalis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub general: GeneralSettings,
    pub audio: AudioSettings,
    pub recognition: RecognitionSettings,
    pub dictation: DictationSettings,
    pub feedback: FeedbackSettings,
    pub overlay: OverlaySettings,
    pub grid: GridSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            general: GeneralSettings::default(),
            audio: AudioSettings::default(),
            recognition: RecognitionSettings::default(),
            dictation: DictationSettings::default(),
            feedback: FeedbackSettings::default(),
            overlay: OverlaySettings::default(),
            grid: GridSettings::default(),
        }
    }
}

impl Settings {
    /// Đọc `settings.toml` từ đường dẫn chỉ định.
    pub fn load_from_path(path: &Path) -> Result<Self, CommonError> {
        let content = std::fs::read_to_string(path).map_err(|source| CommonError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let parsed: Self = toml::from_str(&content)?;
        Ok(parsed)
    }

    /// Ghi nguyên tử (temp + rename) ra file đích.
    pub fn save_atomic(&self, path: &Path) -> Result<(), CommonError> {
        let serialized = toml::to_string_pretty(self)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| CommonError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let tmp_path = path.with_extension("toml.tmp");
        std::fs::write(&tmp_path, serialized).map_err(|source| CommonError::Io {
            path: tmp_path.clone(),
            source,
        })?;
        std::fs::rename(&tmp_path, path).map_err(|source| CommonError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub ui_language: Lang,
    pub wake_words: Vec<String>,
    pub sleep_words: Vec<String>,
    pub command_idle_timeout_sec: u64,
    pub start_with_windows: bool,
    pub caretaker_pause_hotkey: String,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            ui_language: Lang::Vi,
            wake_words: vec!["máy tính ơi".to_string(), "hey computer".to_string()],
            sleep_words: vec!["đi ngủ".to_string(), "go to sleep".to_string()],
            command_idle_timeout_sec: 30,
            start_with_windows: false,
            caretaker_pause_hotkey: "Ctrl+Alt+Shift+P".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub device_id: String,
    pub fallback_to_default: bool,
    pub vad_sensitivity: u8,
    pub vad_backend: String,
    pub hangover_ms_command: u32,
    pub hangover_ms_dictation: u32,
    pub preroll_ms: u32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            device_id: String::new(),
            fallback_to_default: true,
            vad_sensitivity: 60,
            vad_backend: "earshot".to_string(),
            hangover_ms_command: 500,
            hangover_ms_dictation: 800,
            preroll_ms: 300,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecognitionSettings {
    pub command_languages: Vec<Lang>,
    pub wake_threshold: f32,
    pub command_threshold: f32,
    pub fuzzy_threshold: f32,
    pub confirm_all_commands: bool,
}

impl Default for RecognitionSettings {
    fn default() -> Self {
        Self {
            command_languages: vec![Lang::Vi, Lang::En],
            wake_threshold: 0.75,
            command_threshold: 0.60,
            fuzzy_threshold: 0.85,
            confirm_all_commands: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DictationSettings {
    pub language: LangChoice,
    pub whisper_model: String,
    pub whisper_threads: usize,
    pub whisper_idle_unload_minutes: u64,
    pub inject_strategy: String,
    pub clipboard_restore_delay_ms: u32,
    pub auto_capitalize: bool,
    pub initial_prompt: String,
    /// Tùy chọn thử nghiệm: dùng Whisper/PhoWhisper làm fallback nhận diện lệnh khi Vosk không khớp.
    pub experimental_whisper_commands: bool,
    pub per_app: BTreeMap<String, String>,
}

impl Default for DictationSettings {
    fn default() -> Self {
        let mut per_app = BTreeMap::new();
        per_app.insert("WindowsTerminal.exe".to_string(), "clipboard".to_string());
        Self {
            language: LangChoice::Vi,
            whisper_model: "small-q5_1".to_string(),
            whisper_threads: 0,
            whisper_idle_unload_minutes: 10,
            inject_strategy: "auto".to_string(),
            clipboard_restore_delay_ms: 200,
            auto_capitalize: true,
            initial_prompt: String::new(),
            experimental_whisper_commands: false,
            per_app,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedbackSettings {
    pub beep: bool,
    pub tts: bool,
    pub tts_voice: String,
    pub volume: f32,
}

impl Default for FeedbackSettings {
    fn default() -> Self {
        Self {
            beep: true,
            tts: true,
            tts_voice: String::new(),
            volume: 0.6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    pub position: String,
    pub scale: f32,
    pub theme: String,
    pub high_contrast: bool,
    pub follow_system_high_contrast: bool,
    /// Bật lớp gợi ý trước đường đi & hiệu ứng nổi bật của Agent trên màn hình.
    pub agent_effects_enabled: bool,
    /// Thời gian gợi ý trước đường đi (ms) trước khi Agent tự động thực thi (0 = chạy ngay).
    pub agent_preview_ms: u32,
    /// Bật hào quang phát sáng viền màn hình (Agent Active Aura) khi Agent hoạt động.
    pub agent_screen_aura: bool,
    /// Bật đường dẫn động, vòng ngắm mục tiêu & sóng lan tỏa khi click/kéo/cuộn.
    pub agent_path_preview: bool,
    /// Bật nhãn hành động nổi (Action Badge) cạnh điểm đích.
    pub agent_action_badge: bool,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            position: "top-center".to_string(),
            scale: 1.25,
            theme: "liquid-glass-dark".to_string(),
            high_contrast: true,
            follow_system_high_contrast: true,
            agent_effects_enabled: true,
            agent_preview_ms: 350,
            agent_screen_aura: true,
            agent_path_preview: true,
            agent_action_badge: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridSettings {
    pub mode: String,
    pub dense_cols: u32,
    pub dense_rows: u32,
    pub min_cell_px: u32,
    pub nudge_step_px: i32,
    pub label_scale: f32,
    pub line_color: String,
    pub label_fg: String,
    pub label_bg: String,
    pub opacity: f32,
}

impl Default for GridSettings {
    fn default() -> Self {
        Self {
            mode: "recursive3x3".to_string(),
            dense_cols: 10,
            dense_rows: 6,
            min_cell_px: 12,
            nudge_step_px: 8,
            label_scale: 1.5,
            line_color: "#FFFFFF".to_string(),
            label_fg: "#FFFF00".to_string(),
            label_bg: "#000000".to_string(),
            opacity: 0.85,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_toml() {
        let original = Settings::default();
        let text = toml::to_string_pretty(&original).expect("serialize default settings");
        let parsed: Settings = toml::from_str(&text).expect("deserialize default settings");
        assert_eq!(original, parsed);
    }

    #[test]
    fn partial_toml_uses_defaults() {
        let parsed: Settings = toml::from_str(
            r#"
schema_version = 1
[audio]
vad_sensitivity = 80
"#,
        )
        .expect("parse partial settings");
        assert_eq!(parsed.audio.vad_sensitivity, 80);
        assert_eq!(parsed.audio.preroll_ms, 300);
        assert_eq!(parsed.grid.nudge_step_px, 8);
        assert!(parsed.overlay.agent_effects_enabled);
        assert_eq!(parsed.overlay.agent_preview_ms, 350);
        assert!(parsed.overlay.agent_screen_aura);
        assert!(parsed.overlay.agent_path_preview);
        assert!(parsed.overlay.agent_action_badge);
    }
}
