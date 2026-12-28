use std::path::Path;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Cấu hình lọc hallucination Whisper (mục 5.6).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HallucinationConfig {
    pub min_audio_ms: u32,
    pub max_no_speech_prob: f32,
    pub min_avg_logprob: f32,
    pub max_ngram_repeats: usize,
    pub blacklist: Vec<String>,
}

impl Default for HallucinationConfig {
    fn default() -> Self {
        Self {
            min_audio_ms: 400,
            max_no_speech_prob: 0.6,
            min_avg_logprob: -1.0,
            max_ngram_repeats: 3,
            blacklist: vec![
                "hãy subscribe cho kênh".to_string(),
                "hãy đăng ký kênh".to_string(),
                "đăng ký kênh để không bỏ lỡ".to_string(),
                "cảm ơn các bạn đã theo dõi".to_string(),
                "cảm ơn các bạn đã xem".to_string(),
                "cảm ơn đã theo dõi".to_string(),
                "ghiền mì gõ".to_string(),
                "thanks for watching".to_string(),
                "thank you for watching".to_string(),
                "please subscribe".to_string(),
                "like and subscribe".to_string(),
                "subtitles by".to_string(),
                "amara org".to_string(),
            ],
        }
    }
}

impl HallucinationConfig {
    /// Nạp danh sách từ file `hallucinations.toml`, nếu lỗi hoặc chưa có trả về mặc định.
    #[must_use]
    pub fn load_or_default(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default()
    }
}

/// Bộ lọc loại bỏ văn bản bịa (hallucination) của Whisper trên đoạn im lặng/ồn/tiếng Việt.
#[derive(Debug, Clone)]
pub struct HallucinationFilter {
    cfg: HallucinationConfig,
    normalized_blacklist: Vec<String>,
}

impl HallucinationFilter {
    #[must_use]
    pub fn new(cfg: HallucinationConfig) -> Self {
        let normalized_blacklist = cfg
            .blacklist
            .iter()
            .map(|s| normalize_for_filter(s))
            .filter(|s| !s.is_empty())
            .collect();
        Self {
            cfg,
            normalized_blacklist,
        }
    }

    /// Trả về `Some(text_nfc)` nếu văn bản vượt qua tất cả tiêu chí chống hallucination,
    /// ngược lại trả về `None`.
    #[must_use]
    pub fn accept(
        &self,
        audio_ms: u32,
        text: &str,
        no_speech_prob: f32,
        avg_logprob: f32,
    ) -> Option<String> {
        if audio_ms < self.cfg.min_audio_ms {
            return None;
        }
        if no_speech_prob > self.cfg.max_no_speech_prob {
            return None;
        }
        if avg_logprob < self.cfg.min_avg_logprob {
            return None;
        }

        let nfc: String = text.trim().nfc().collect();
        let norm = normalize_for_filter(&nfc);
        if norm.is_empty() {
            return None;
        }

        // Kiểm tra blacklist (khớp trọn câu hoặc chứa cụm blacklist đặc trưng).
        for banned in &self.normalized_blacklist {
            if norm == *banned || norm.contains(banned.as_str()) {
                return None;
            }
        }

        // Kiểm tra chuỗi lặp vô hạn (cùng 1..=4-gram lặp liên tiếp > max_ngram_repeats lần).
        if has_excessive_ngram_repeat(&norm, self.cfg.max_ngram_repeats) {
            return None;
        }

        Some(nfc)
    }
}

fn normalize_for_filter(input: &str) -> String {
    let lower: String = input.nfc().collect::<String>().to_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut prev_space = true;
    for ch in lower.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_space = false;
        } else if (ch.is_whitespace() || ch == '.' || ch == '-' || ch == '_') && !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn has_excessive_ngram_repeat(norm: &str, max_repeats: usize) -> bool {
    let words: Vec<&str> = norm.split_whitespace().collect();
    if words.len() <= max_repeats {
        return false;
    }

    for n in 1..=4 {
        if words.len() < n * (max_repeats + 1) {
            continue;
        }
        let mut i = 0;
        while i + n <= words.len() {
            let pat = &words[i..i + n];
            let mut count = 1usize;
            let mut j = i + n;
            while j + n <= words.len() && &words[j..j + n] == pat {
                count += 1;
                if count > max_repeats {
                    return true;
                }
                j += n;
            }
            i += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_short_audio_and_bad_metrics() {
        let f = HallucinationFilter::new(HallucinationConfig::default());
        assert!(f.accept(300, "Xin chào", 0.05, -0.2).is_none());
        assert!(f.accept(1000, "Xin chào", 0.75, -0.2).is_none());
        assert!(f.accept(1000, "Xin chào", 0.1, -1.5).is_none());
        assert_eq!(
            f.accept(1000, "Xin chào các bạn.", 0.1, -0.3).as_deref(),
            Some("Xin chào các bạn.")
        );
    }

    #[test]
    fn filters_vietnamese_and_english_blacklist() {
        let f = HallucinationFilter::new(HallucinationConfig::default());
        assert!(
            f.accept(2000, "Hãy subscribe cho kênh Ghiền Mì Gõ nhé!", 0.1, -0.2)
                .is_none()
        );
        assert!(
            f.accept(2000, "Cảm ơn các bạn đã theo dõi.", 0.1, -0.2)
                .is_none()
        );
        assert!(f.accept(2000, "Thanks for watching!", 0.1, -0.2).is_none());
    }

    #[test]
    fn filters_repeating_ngrams_over_threshold() {
        let f = HallucinationFilter::new(HallucinationConfig::default());
        assert!(
            f.accept(2000, "xin chào xin chào xin chào xin chào", 0.1, -0.2)
                .is_none()
        );
        assert!(f.accept(2000, "la la la la", 0.1, -0.2).is_none());
        // 2 lần lặp tự nhiên vẫn được giữ
        assert!(f.accept(2000, "rất rất đẹp", 0.1, -0.2).is_some());
    }
}
