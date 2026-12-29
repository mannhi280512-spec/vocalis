use std::path::PathBuf;
use std::sync::Once;
use std::time::{Duration, Instant};

use core_common::LangChoice;
use tracing::{debug, info};
use unicode_normalization::UnicodeNormalization;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters,
    convert_integer_to_float_audio,
};

use crate::error::SttError;
use crate::hallucination::{HallucinationConfig, HallucinationFilter};
use crate::models::ModelsManifest;
use crate::traits::{DictationEngine, DictationResult};

static WHISPER_LOG_INIT: Once = Once::new();

/// Cấu hình cho `WhisperDictationEngine`.
#[derive(Debug, Clone)]
pub struct WhisperConfig {
    pub model_path: PathBuf,
    /// `0` = tự động `min(số lõi vật lý, 4)`.
    pub threads: usize,
    pub initial_prompt: String,
    pub idle_unload_minutes: u64,
    pub hallucination: HallucinationConfig,
}

/// Engine đọc chính tả bằng `whisper-rs` (lazy-load, tự unload khi idle, kiểm tra AVX2 runtime).
pub struct WhisperDictationEngine {
    cfg: WhisperConfig,
    filter: HallucinationFilter,
    ctx: Option<WhisperContext>,
    last_used: Option<Instant>,
    pcm_f32_buf: Vec<f32>,
}

impl WhisperDictationEngine {
    #[must_use]
    pub fn new(cfg: WhisperConfig) -> Self {
        let filter = HallucinationFilter::new(cfg.hallucination.clone());
        Self {
            cfg,
            filter,
            ctx: None,
            last_used: None,
            pcm_f32_buf: Vec::new(),
        }
    }

    /// Kiểm tra CPU có tập lệnh AVX2/FMA/F16C hay không trước khi gọi `whisper.cpp`.
    pub fn check_cpu_support() -> Result<(), SttError> {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if !(std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("fma")
            && std::is_x86_feature_detected!("f16c"))
        {
            return Err(SttError::CpuMissingAvx2);
        }
        Ok(())
    }

    /// Kiểm tra model hiện tại có phải VinAI PhoWhisper (chuyên tiếng Việt) hay không.
    #[must_use]
    pub fn is_phowhisper(&self) -> bool {
        ModelsManifest::is_phowhisper(&self.cfg.model_path.to_string_lossy())
    }

    /// Ngôn ngữ hiệu lực cho giải mã: nếu dùng PhoWhisper luôn ép về tiếng Việt (`vi`)
    /// vì PhoWhisper được fine-tune chuyên biệt cho tiếng Việt.
    #[must_use]
    pub fn effective_language(&self, requested: LangChoice) -> LangChoice {
        if self.is_phowhisper() {
            LangChoice::Vi
        } else {
            requested
        }
    }

    /// Cập nhật cấu hình Whisper (hot-reload từ Settings). Nếu đổi file model sẽ tự unload model cũ.
    pub fn update_config(&mut self, new_cfg: WhisperConfig) {
        let model_changed = self.cfg.model_path != new_cfg.model_path;
        self.filter = HallucinationFilter::new(new_cfg.hallucination.clone());
        self.cfg = new_cfg;
        if model_changed {
            self.unload();
        }
    }

    /// Tự động giải phóng model khỏi RAM nếu quá `idle_unload_minutes`.
    pub fn maybe_unload_idle(&mut self) -> bool {
        if self.ctx.is_none() || self.cfg.idle_unload_minutes == 0 {
            return false;
        }
        let limit = Duration::from_secs(self.cfg.idle_unload_minutes * 60);
        if self.last_used.is_some_and(|t| t.elapsed() >= limit) {
            self.unload();
            return true;
        }
        false
    }

    fn effective_threads(&self) -> i32 {
        let logical = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        compute_whisper_threads(self.cfg.threads, logical)
    }
}

/// Tính số luồng CPU tối ưu cho Whisper/PhoWhisper để tránh chiếm 100% CPU (giữ dư cho WASAPI & UI):
/// - Khi `configured == 0` (tự động): dùng một nửa số luồng logic, kẹp trong `[2, 4]` nếu máy >= 4 luồng
///   (vd Intel i3-10105 4 lõi / 8 luồng -> 4 luồng = ~50% CPU).
/// - Khi người dùng tự đặt > 0: giới hạn tối đa `max(1, logical - 1)` để không làm nghẽn luồng thu âm.
#[must_use]
pub fn compute_whisper_threads(configured: usize, logical_cpus: usize) -> i32 {
    let safe_max = logical_cpus.saturating_sub(1).clamp(1, 16);
    if configured > 0 {
        return configured.min(safe_max) as i32;
    }
    if logical_cpus >= 4 {
        (logical_cpus / 2).clamp(2, 4) as i32
    } else {
        safe_max as i32
    }
}

impl DictationEngine for WhisperDictationEngine {
    fn load(&mut self) -> Result<(), SttError> {
        if self.ctx.is_some() {
            return Ok(());
        }
        Self::check_cpu_support()?;

        if !self.cfg.model_path.exists() {
            return Err(SttError::ModelLoad {
                path: self.cfg.model_path.clone(),
            });
        }

        WHISPER_LOG_INIT.call_once(|| {
            whisper_rs::install_logging_hooks();
        });

        let t0 = Instant::now();
        let ctx = WhisperContext::new_with_params(
            &self.cfg.model_path,
            WhisperContextParameters::default(),
        )
        .map_err(|e| SttError::Whisper(e.to_string()))?;

        info!(
            path = %self.cfg.model_path.display(),
            is_phowhisper = self.is_phowhisper(),
            threads = self.effective_threads(),
            elapsed_ms = t0.elapsed().as_millis(),
            "Loaded Whisper model"
        );
        self.ctx = Some(ctx);
        self.last_used = Some(Instant::now());
        Ok(())
    }

    fn unload(&mut self) {
        if self.ctx.take().is_some() {
            self.pcm_f32_buf.clear();
            self.pcm_f32_buf.shrink_to_fit();
            info!("Unloaded idle Whisper model to free RAM");
        }
        self.last_used = None;
    }

    fn is_loaded(&self) -> bool {
        self.ctx.is_some()
    }

    fn idle_elapsed(&self) -> Option<Duration> {
        self.last_used.map(|t| t.elapsed())
    }

    fn transcribe(
        &mut self,
        pcm_i16: &[i16],
        lang: LangChoice,
    ) -> Result<DictationResult, SttError> {
        let audio_ms = ((pcm_i16.len() as u64) * 1000 / 16_000) as u32;
        let audio_secs = pcm_i16.len() as f32 / 16_000.0;

        // Lọc sớm đoạn quá ngắn (< 400 ms) trước cả khi lazy-load hoặc giải mã.
        if audio_ms < self.cfg.hallucination.min_audio_ms {
            return Ok(DictationResult {
                text: String::new(),
                no_speech_prob: 1.0,
                avg_logprob: -10.0,
                audio_secs,
                decode_secs: 0.0,
                filtered_out: true,
            });
        }

        // Lazy-load model ở lần đầu sử dụng.
        if self.ctx.is_none() {
            self.load()?;
        }

        self.pcm_f32_buf.resize(pcm_i16.len(), 0.0);
        convert_integer_to_float_audio(pcm_i16, &mut self.pcm_f32_buf)
            .map_err(|e| SttError::Whisper(e.to_string()))?;

        let ctx = self.ctx.as_ref().ok_or(SttError::WhisperNotLoaded)?;
        let mut state = ctx
            .create_state()
            .map_err(|e| SttError::Whisper(e.to_string()))?;

        let eff_lang = self.effective_language(lang);
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(self.effective_threads());
        params.set_language(eff_lang.whisper_code());
        params.set_no_context(true);
        params.set_single_segment(audio_ms <= 15_000);
        params.set_temperature(0.0);
        params.set_temperature_inc(0.0);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        if !self.cfg.initial_prompt.trim().is_empty() {
            params.set_initial_prompt(self.cfg.initial_prompt.trim());
        }

        let t0 = Instant::now();
        state
            .full(params, &self.pcm_f32_buf)
            .map_err(|e| SttError::Whisper(e.to_string()))?;
        let decode_secs = t0.elapsed().as_secs_f32();
        self.last_used = Some(Instant::now());

        let token_eot = ctx.token_eot();
        let mut raw_text = String::new();
        let mut max_no_speech = 0.0_f32;
        let mut sum_logprob = 0.0_f32;
        let mut token_count = 0usize;

        for seg in state.as_iter() {
            max_no_speech = max_no_speech.max(seg.no_speech_probability());
            if let Ok(s) = seg.to_str_lossy() {
                raw_text.push_str(&s);
            }
            for ti in 0..seg.n_tokens() {
                if let Some(tok) = seg.get_token(ti) {
                    let td = tok.token_data();
                    // Chỉ tính logprob cho các token văn bản thường (nhỏ hơn token EOT/special).
                    if td.id < token_eot {
                        sum_logprob += td.plog;
                        token_count += 1;
                    }
                }
            }
        }

        let avg_logprob = if token_count > 0 {
            sum_logprob / token_count as f32
        } else {
            -10.0
        };

        let raw_nfc: String = raw_text.trim().nfc().collect();
        match self
            .filter
            .accept(audio_ms, &raw_nfc, max_no_speech, avg_logprob)
        {
            Some(clean) => {
                debug!(
                    audio_secs,
                    decode_secs, max_no_speech, avg_logprob, "Whisper accepted dictation segment"
                );
                Ok(DictationResult {
                    text: clean,
                    no_speech_prob: max_no_speech,
                    avg_logprob,
                    audio_secs,
                    decode_secs,
                    filtered_out: false,
                })
            }
            None => {
                debug!(
                    audio_secs,
                    decode_secs,
                    max_no_speech,
                    avg_logprob,
                    "Whisper filtered out hallucination/silence segment"
                );
                Ok(DictationResult {
                    text: String::new(),
                    no_speech_prob: max_no_speech,
                    avg_logprob,
                    audio_secs,
                    decode_secs,
                    filtered_out: true,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_safe_cpu_threads_without_saturating_system() {
        // Intel i3-10105 (4 cores / 8 logical threads) -> 4 threads (50% CPU)
        assert_eq!(compute_whisper_threads(0, 8), 4);
        // 4 logical threads -> 2 threads
        assert_eq!(compute_whisper_threads(0, 4), 2);
        // 16 logical threads -> capped at 4 auto
        assert_eq!(compute_whisper_threads(0, 16), 4);
        // Explicit user override capped to logical - 1 to protect audio thread
        assert_eq!(compute_whisper_threads(8, 8), 7);
        assert_eq!(compute_whisper_threads(3, 8), 3);
    }

    #[test]
    fn phowhisper_forces_vietnamese_language() {
        let engine = WhisperDictationEngine::new(WhisperConfig {
            model_path: PathBuf::from("models/whisper/ggml-phowhisper-base-q5_1.bin"),
            threads: 0,
            initial_prompt: String::new(),
            idle_unload_minutes: 10,
            hallucination: HallucinationConfig::default(),
        });
        assert!(engine.is_phowhisper());
        assert_eq!(engine.effective_language(LangChoice::Auto), LangChoice::Vi);
        assert_eq!(engine.effective_language(LangChoice::En), LangChoice::Vi);
    }
}
