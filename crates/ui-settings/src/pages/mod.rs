pub mod about;
pub mod accessibility;
pub mod audio;
pub mod commands;
pub mod general;
pub mod language;
pub mod models;

use crate::theme::NavIcon;

/// Các trang của cửa sổ Cài đặt Vocalis (đều chuyển được bằng chuột, bàn phím hoặc giọng nói).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Audio,
    Language,
    Commands,
    Models,
    Accessibility,
    About,
}

impl SettingsPage {
    pub const ALL: &'static [Self] = &[
        Self::General,
        Self::Audio,
        Self::Language,
        Self::Commands,
        Self::Models,
        Self::Accessibility,
        Self::About,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "Chung",
            Self::Audio => "Âm thanh & VAD",
            Self::Language => "Ngôn ngữ & Gõ",
            Self::Commands => "Lệnh & Macro",
            Self::Models => "Quản lý Model",
            Self::Accessibility => "Trợ năng & Lưới",
            Self::About => "Giới thiệu",
        }
    }

    #[must_use]
    pub fn icon(self) -> NavIcon {
        match self {
            Self::General => NavIcon::General,
            Self::Audio => NavIcon::Audio,
            Self::Language => NavIcon::Language,
            Self::Commands => NavIcon::Commands,
            Self::Models => NavIcon::Models,
            Self::Accessibility => NavIcon::Accessibility,
            Self::About => NavIcon::About,
        }
    }

    #[must_use]
    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    #[must_use]
    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug.trim().to_ascii_lowercase().as_str() {
            "general" | "chung" => Some(Self::General),
            "audio" | "mic" | "amthanh" => Some(Self::Audio),
            "language" | "dictation" | "ngonngu" => Some(Self::Language),
            "commands" | "macros" | "lenh" => Some(Self::Commands),
            "models" | "model" => Some(Self::Models),
            "accessibility" | "tronang" => Some(Self::Accessibility),
            "about" | "gioithieu" => Some(Self::About),
            _ => None,
        }
    }
}
