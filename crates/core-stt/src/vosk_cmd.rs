use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Once;

use core_common::{Lang, WordConf};
use tracing::{debug, warn};
use unicode_normalization::UnicodeNormalization;
use vosk::{CompleteResult, LogLevel, Model, Recognizer, set_log_level};

use crate::error::SttError;
use crate::traits::{CommandFinal, CommandRecognizer};

static VOSK_LOG_INIT: Once = Once::new();

fn init_vosk_log_once() {
    VOSK_LOG_INIT.call_once(|| {
        set_log_level(LogLevel::Error);
    });
}

/// Backend Vosk cho nhận dạng lệnh/wake word/partial với grammar động (ADR-01).
pub struct VoskCommandRecognizer {
    lang: Lang,
    sample_rate: f32,
    model: Model,
    recognizer: Recognizer,
}

impl VoskCommandRecognizer {
    /// Nạp small model Vosk từ `model_dir` và khởi tạo recognizer với grammar ban đầu.
    /// Nếu `initial_grammar` rỗng, khởi tạo chế độ free-form (dùng cho "Học cách tôi nói").
    pub fn load(
        lang: Lang,
        model_dir: &Path,
        initial_grammar: &[String],
    ) -> Result<(Self, Vec<String>), SttError> {
        init_vosk_log_once();
        let path_str = model_dir.to_string_lossy().into_owned();
        let mut model = Model::new(path_str).ok_or_else(|| SttError::ModelLoad {
            path: model_dir.to_path_buf(),
        })?;

        let sample_rate = 16_000.0_f32;
        let (recognizer, oov) = build_recognizer(&mut model, sample_rate, initial_grammar)?;

        Ok((
            Self {
                lang,
                sample_rate,
                model,
                recognizer,
            },
            oov,
        ))
    }

    /// Chuyển sang chế độ nhận dạng tự do (không grammar) phục vụ tính năng "Học cách tôi nói".
    pub fn set_free_form(&mut self) -> Result<(), SttError> {
        let mut rec = Recognizer::new(&self.model, self.sample_rate).ok_or(SttError::VoskInit)?;
        rec.set_words(true);
        self.recognizer = rec;
        Ok(())
    }
}

fn build_recognizer(
    model: &mut Model,
    sample_rate: f32,
    phrases: &[String],
) -> Result<(Recognizer, Vec<String>), SttError> {
    if phrases.is_empty() {
        let mut rec = Recognizer::new(model, sample_rate).ok_or(SttError::VoskInit)?;
        rec.set_words(true);
        return Ok((rec, Vec::new()));
    }

    let mut oov_set = BTreeSet::new();
    let mut grm: Vec<String> = Vec::with_capacity(phrases.len() + 1);
    let mut has_unk = false;

    for raw in phrases {
        let phrase: String = raw.nfc().collect::<String>().trim().to_lowercase();
        if phrase.is_empty() {
            continue;
        }
        if phrase == "[unk]" {
            has_unk = true;
            grm.push(phrase);
            continue;
        }
        for word in phrase.split_whitespace() {
            if model.find_word(word).is_none() {
                oov_set.insert(word.to_string());
            }
        }
        grm.push(phrase);
    }

    if !has_unk {
        grm.push("[unk]".to_string());
    }

    let oov: Vec<String> = oov_set.into_iter().collect();
    if !oov.is_empty() {
        warn!(?oov, "Grammar contains OOV words not found in Vosk model");
    }

    let mut rec =
        Recognizer::new_with_grammar(model, sample_rate, &grm).ok_or(SttError::VoskInit)?;
    rec.set_words(true);
    debug!(phrases = grm.len(), "Rebuilt Vosk recognizer with grammar");
    Ok((rec, oov))
}

impl CommandRecognizer for VoskCommandRecognizer {
    fn lang(&self) -> Lang {
        self.lang
    }

    fn accept_frames(&mut self, pcm_i16: &[i16]) -> Result<Option<String>, SttError> {
        self.recognizer
            .accept_waveform(pcm_i16)
            .map_err(|e| SttError::VoskDecode(e.to_string()))?;
        Ok(self.partial())
    }

    fn partial(&mut self) -> Option<String> {
        let p = self.recognizer.partial_result().partial.trim();
        if p.is_empty() {
            None
        } else {
            Some(p.nfc().collect())
        }
    }

    fn final_result(&mut self) -> Result<CommandFinal, SttError> {
        let out = match self.recognizer.final_result() {
            CompleteResult::Single(single) => {
                let words: Vec<WordConf> = single
                    .result
                    .iter()
                    .map(|w| WordConf {
                        word: w.word.nfc().collect(),
                        conf: w.conf,
                    })
                    .collect();
                let mean_conf = if words.is_empty() {
                    0.0
                } else {
                    words.iter().map(|w| w.conf).sum::<f32>() / words.len() as f32
                };
                CommandFinal {
                    lang: self.lang,
                    text: single.text.trim().nfc().collect(),
                    words,
                    mean_conf,
                }
            }
            CompleteResult::Multiple(mult) => {
                if let Some(best) = mult.alternatives.first() {
                    CommandFinal {
                        lang: self.lang,
                        text: best.text.trim().nfc().collect(),
                        words: Vec::new(),
                        mean_conf: best.confidence,
                    }
                } else {
                    CommandFinal {
                        lang: self.lang,
                        text: String::new(),
                        words: Vec::new(),
                        mean_conf: 0.0,
                    }
                }
            }
        };
        self.recognizer.reset();
        Ok(out)
    }

    fn set_grammar(&mut self, phrases: &[String]) -> Result<Vec<String>, SttError> {
        let (rec, oov) = build_recognizer(&mut self.model, self.sample_rate, phrases)?;
        self.recognizer = rec;
        Ok(oov)
    }

    fn has_word(&mut self, word: &str) -> bool {
        let norm: String = word.nfc().collect::<String>().trim().to_lowercase();
        if norm.is_empty() {
            return false;
        }
        self.model.find_word(&norm).is_some()
    }

    fn reset(&mut self) {
        self.recognizer.reset();
    }
}
