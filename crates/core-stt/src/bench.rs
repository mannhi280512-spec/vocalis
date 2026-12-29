use std::path::Path;

use core_common::LangChoice;

use crate::error::SttError;
use crate::hallucination::HallucinationConfig;
use crate::traits::DictationEngine;
use crate::whisper_dict::{WhisperConfig, WhisperDictationEngine};

/// Ngưỡng RTF theo ADR-01: nếu `small` có RTF > 0.6 thì đề xuất chuyển sang `base`.
pub const SMALL_RTF_RECOMMEND_THRESHOLD: f32 = 0.6;

/// Báo cáo micro-benchmark Whisper (5 s âm thanh mẫu).
#[derive(Debug, Clone)]
pub struct BenchmarkReport {
    pub model_name: String,
    pub audio_secs: f32,
    pub decode_secs: f32,
    pub rtf: f32,
    pub recommended_tier: &'static str,
}

/// Chạy micro-benchmark giải mã `pcm_16k` (nên dài ~5 s) bằng model tại `model_path`.
pub fn benchmark_whisper(
    model_path: &Path,
    pcm_16k: &[i16],
    lang: LangChoice,
    threads: usize,
) -> Result<BenchmarkReport, SttError> {
    let mut engine = WhisperDictationEngine::new(WhisperConfig {
        model_path: model_path.to_path_buf(),
        threads,
        initial_prompt: String::new(),
        idle_unload_minutes: 0,
        hallucination: HallucinationConfig {
            min_audio_ms: 100,
            max_no_speech_prob: 1.0,
            min_avg_logprob: -100.0,
            max_ngram_repeats: 100,
            blacklist: Vec::new(),
        },
    });
    engine.load()?;
    let res = engine.transcribe(pcm_16k, lang)?;
    let rtf = if res.audio_secs > 0.0 {
        res.decode_secs / res.audio_secs
    } else {
        0.0
    };
    let model_name = model_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| model_path.display().to_string());
    let is_pho = crate::models::ModelsManifest::is_phowhisper(&model_name);
    let recommended_tier = if is_pho {
        if rtf > SMALL_RTF_RECOMMEND_THRESHOLD {
            "phowhisper-tiny-q5_1"
        } else {
            "phowhisper-base-q5_1"
        }
    } else if rtf > SMALL_RTF_RECOMMEND_THRESHOLD {
        "base-q5_1"
    } else {
        "small-q5_1"
    };

    Ok(BenchmarkReport {
        model_name,
        audio_secs: res.audio_secs,
        decode_secs: res.decode_secs,
        rtf,
        recommended_tier,
    })
}
