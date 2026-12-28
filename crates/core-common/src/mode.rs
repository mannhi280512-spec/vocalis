use serde::{Deserialize, Serialize};

/// Ngôn ngữ cụ thể dùng cho nhận dạng và phản hồi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Vi,
    En,
}

impl Lang {
    /// Mã ngôn ngữ ISO-639-1 (`"vi"` / `"en"`).
    #[must_use]
    pub const fn as_code(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }
}

/// Lựa chọn ngôn ngữ cho chế độ Dictation (`vi`, `en`, hoặc `auto`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LangChoice {
    Vi,
    En,
    Auto,
}

impl LangChoice {
    /// Trả mã ngôn ngữ truyền vào Whisper (`None` tương ứng `auto`).
    #[must_use]
    pub const fn whisper_code(self) -> Option<&'static str> {
        match self {
            Self::Vi => Some("vi"),
            Self::En => Some("en"),
            Self::Auto => None,
        }
    }
}

/// Tóm tắt chế độ hoạt động (dùng cho UI, log, IPC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModeSummary {
    Sleeping,
    Command,
    Dictation,
    Grid,
    Confirm,
    Paused,
}

/// Chế độ đích cho lệnh chuyển chế độ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetMode {
    Sleeping,
    Command,
    Dictation,
    Grid,
}
