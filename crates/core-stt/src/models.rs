use std::path::{Path, PathBuf};

use core_common::{Lang, VocalisPaths};
use serde::{Deserialize, Serialize};

use crate::error::SttError;

const EMBEDDED_MANIFEST: &str = include_str!("../../../assets/models.manifest.toml");

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModelEntry {
    pub name: String,
    pub kind: String,
    pub lang: String,
    pub url: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub license: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub recommended: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModelsManifest {
    pub schema_version: u32,
    #[serde(default)]
    pub model: Vec<ModelEntry>,
}

impl ModelsManifest {
    pub fn load_builtin() -> Result<Self, SttError> {
        toml::from_str(EMBEDDED_MANIFEST).map_err(|e| SttError::Manifest(e.to_string()))
    }

    #[must_use]
    pub fn vosk_model_name(lang: Lang) -> &'static str {
        match lang {
            Lang::Vi => "vosk-model-small-vn-0.4",
            Lang::En => "vosk-model-small-en-us-0.15",
        }
    }

    /// Kiểm tra tên tier/file/đường dẫn có phải model VinAI PhoWhisper (chuyên tiếng Việt) hay không.
    #[must_use]
    pub fn is_phowhisper(name_or_path: &str) -> bool {
        name_or_path.to_ascii_lowercase().contains("phowhisper")
    }

    #[must_use]
    pub fn whisper_filename(tier: &str) -> String {
        let trimmed = tier.trim();
        if trimmed.ends_with(".bin") || trimmed.ends_with(".BIN") {
            trimmed.to_string()
        } else if trimmed.to_ascii_lowercase().starts_with("ggml-") {
            format!("{trimmed}.bin")
        } else {
            format!("ggml-{trimmed}.bin")
        }
    }

    #[must_use]
    pub fn resolve_vosk_path(paths: &VocalisPaths, lang: Lang) -> Option<PathBuf> {
        paths.resolve_model_path("vosk", Self::vosk_model_name(lang))
    }

    /// Tìm file `.bin` Whisper/PhoWhisper:
    /// 1. Nếu `tier_or_path` là đường dẫn file `.bin` tồn tại trực tiếp -> dùng ngay.
    /// 2. Nếu khớp tên file chuẩn (`ggml-<tier>.bin` hoặc `<name>.bin`) trong thư mục model -> dùng.
    /// 3. Fallback khớp không phân biệt hoa/thường (vd `ggml-PhoWhisper-base-q5_1.bin`).
    #[must_use]
    pub fn resolve_whisper_path(paths: &VocalisPaths, tier_or_path: &str) -> Option<PathBuf> {
        let trimmed = tier_or_path.trim();
        if trimmed.is_empty() {
            return None;
        }

        let direct = Path::new(trimmed);
        if direct.is_file() {
            return Some(direct.to_path_buf());
        }

        let expected = Self::whisper_filename(trimmed);
        if let Some(found) = paths.resolve_model_path("whisper", &expected) {
            return Some(found);
        }

        // Thử tên gốc không thêm tiền tố `ggml-` (vd `PhoWhisper-base-q5_1.bin`).
        let alt_plain = if trimmed.to_ascii_lowercase().ends_with(".bin") {
            trimmed.to_string()
        } else {
            format!("{trimmed}.bin")
        };
        if alt_plain != expected
            && let Some(found) = paths.resolve_model_path("whisper", &alt_plain)
        {
            return Some(found);
        }

        // Khớp không phân biệt chữ hoa/thường trong các thư mục whisper.
        let want_a = expected.to_ascii_lowercase();
        let want_b = alt_plain.to_ascii_lowercase();
        let mut search_dirs = vec![paths.whisper_models_dir(), PathBuf::from("models/whisper")];
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            search_dirs.push(exe_dir.join("models").join("whisper"));
        }
        for dir in search_dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    let lower = fname.to_ascii_lowercase();
                    if lower == want_a || lower == want_b {
                        return Some(p);
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_embedded_models_manifest_including_phowhisper() {
        let m = ModelsManifest::load_builtin().expect("embedded manifest should parse");
        assert_eq!(m.schema_version, 1);
        assert!(m.model.iter().any(|e| e.name == "vosk-model-small-vn-0.4"));
        assert!(m.model.iter().any(|e| e.name == "ggml-small-q5_1"));
        assert!(
            m.model
                .iter()
                .any(|e| e.name == "ggml-phowhisper-tiny-q5_1" && e.recommended)
        );
        assert!(
            m.model
                .iter()
                .any(|e| e.name == "ggml-phowhisper-base-q5_1" && e.recommended)
        );
    }

    #[test]
    fn detects_phowhisper_names_and_filenames() {
        assert!(ModelsManifest::is_phowhisper("phowhisper-base-q5_1"));
        assert!(ModelsManifest::is_phowhisper(
            r"C:\models\ggml-PhoWhisper-tiny-q5_1.bin"
        ));
        assert!(!ModelsManifest::is_phowhisper("ggml-small-q5_1.bin"));

        assert_eq!(
            ModelsManifest::whisper_filename("phowhisper-base-q5_1"),
            "ggml-phowhisper-base-q5_1.bin"
        );
        assert_eq!(
            ModelsManifest::whisper_filename("ggml-PhoWhisper-tiny.bin"),
            "ggml-PhoWhisper-tiny.bin"
        );
    }
}
