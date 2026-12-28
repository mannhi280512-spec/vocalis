use std::path::PathBuf;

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

    #[must_use]
    pub fn whisper_filename(tier: &str) -> String {
        if tier.ends_with(".bin") {
            tier.to_string()
        } else if tier.starts_with("ggml-") {
            format!("{tier}.bin")
        } else {
            format!("ggml-{tier}.bin")
        }
    }

    #[must_use]
    pub fn resolve_vosk_path(paths: &VocalisPaths, lang: Lang) -> Option<PathBuf> {
        paths.resolve_model_path("vosk", Self::vosk_model_name(lang))
    }

    #[must_use]
    pub fn resolve_whisper_path(paths: &VocalisPaths, tier: &str) -> Option<PathBuf> {
        paths.resolve_model_path("whisper", &Self::whisper_filename(tier))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_embedded_models_manifest() {
        let m = ModelsManifest::load_builtin().expect("embedded manifest should parse");
        assert_eq!(m.schema_version, 1);
        assert!(m.model.iter().any(|e| e.name == "vosk-model-small-vn-0.4"));
        assert!(m.model.iter().any(|e| e.name == "ggml-small-q5_1"));
    }
}
