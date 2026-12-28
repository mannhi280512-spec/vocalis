use core_common::Lang;

use crate::traits::CommandFinal;

/// Kết quả phân xử giữa các nhánh nhận dạng song ngữ (`vi` / `en`).
#[derive(Debug, Clone, PartialEq)]
pub enum ArbitrationDecision<M> {
    /// Khớp trọn cụm lệnh và đạt ngưỡng confidence.
    Matched {
        lang: Lang,
        text: String,
        mean_conf: f32,
        matched: M,
    },
    /// Khớp cụm lệnh nhưng dưới ngưỡng confidence (không thực thi).
    BelowThreshold {
        lang: Lang,
        text: String,
        mean_conf: f32,
    },
    /// Không nhánh nào khớp lệnh hợp lệ (hoặc `[unk]` / rỗng).
    Unknown,
}

/// Phân xử kết quả song ngữ `vi`/`en` theo `ARCHITECTURE.md` mục 9.2:
/// 1. Bỏ qua nhánh rỗng hoặc chỉ chứa `[unk]`.
/// 2. Ưu tiên nhánh khớp **trọn cụm lệnh** (do `match_fn` xác định).
/// 3. Nếu nhiều nhánh cùng khớp: chọn `mean_conf` cao hơn; nếu hòa (`|a - b| < 1e-4`), ưu tiên `ui_language`.
/// 4. Kiểm tra `mean_conf >= threshold` (hoặc ngưỡng riêng do `match_fn` trả kèm).
pub fn arbitrate<M, F>(
    candidates: &[CommandFinal],
    ui_language: Lang,
    default_threshold: f32,
    mut match_fn: F,
) -> ArbitrationDecision<M>
where
    F: FnMut(Lang, &str) -> Option<(M, Option<f32>)>,
{
    let mut best: Option<(Lang, String, f32, M, f32)> = None;

    for cand in candidates {
        let trimmed = cand.text.trim();
        if trimmed.is_empty() || trimmed == "[unk]" {
            continue;
        }
        // Loại bỏ trường hợp chuỗi toàn token "[unk]" nối tiếp nhau.
        if trimmed.split_whitespace().all(|w| w == "[unk]") {
            continue;
        }

        if let Some((matched, custom_thresh)) = match_fn(cand.lang, trimmed) {
            let threshold = custom_thresh.unwrap_or(default_threshold);
            let replace = match &best {
                None => true,
                Some((best_lang, _, best_conf, _, _)) => {
                    let diff = cand.mean_conf - *best_conf;
                    if diff.abs() < 1e-4 {
                        cand.lang == ui_language && *best_lang != ui_language
                    } else {
                        diff > 0.0
                    }
                }
            };
            if replace {
                best = Some((
                    cand.lang,
                    trimmed.to_string(),
                    cand.mean_conf,
                    matched,
                    threshold,
                ));
            }
        }
    }

    match best {
        Some((lang, text, mean_conf, matched, threshold)) => {
            if mean_conf >= threshold {
                ArbitrationDecision::Matched {
                    lang,
                    text,
                    mean_conf,
                    matched,
                }
            } else {
                ArbitrationDecision::BelowThreshold {
                    lang,
                    text,
                    mean_conf,
                }
            }
        }
        None => ArbitrationDecision::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(lang: Lang, text: &str, mean_conf: f32) -> CommandFinal {
        CommandFinal {
            lang,
            text: text.to_string(),
            words: Vec::new(),
            mean_conf,
        }
    }

    #[test]
    fn prefers_matched_branch_over_higher_conf_unmatched() {
        let cands = [
            cand(Lang::Vi, "sổ đóng đặt xuống", 0.95),
            cand(Lang::En, "mouse grid", 0.85),
        ];
        let decision = arbitrate(&cands, Lang::Vi, 0.60, |lang, text| match (lang, text) {
            (Lang::En, "mouse grid") => Some(("grid.open", None)),
            _ => None,
        });
        assert_eq!(
            decision,
            ArbitrationDecision::Matched {
                lang: Lang::En,
                text: "mouse grid".to_string(),
                mean_conf: 0.85,
                matched: "grid.open",
            }
        );
    }

    #[test]
    fn picks_higher_confidence_when_both_match() {
        let cands = [
            cand(Lang::Vi, "lưới chuột", 0.91),
            cand(Lang::En, "mouse grid", 0.99),
        ];
        let decision = arbitrate(&cands, Lang::Vi, 0.60, |_, text| match text {
            "lưới chuột" | "mouse grid" => Some(("grid.open", None)),
            _ => None,
        });
        assert!(matches!(
            decision,
            ArbitrationDecision::Matched { lang: Lang::En, .. }
        ));
    }

    #[test]
    fn breaks_tie_using_ui_language() {
        let cands = [
            cand(Lang::En, "click", 0.90),
            cand(Lang::Vi, "nhấp chuột", 0.90),
        ];
        let decision = arbitrate(&cands, Lang::Vi, 0.60, |_, _| Some(("mouse.click", None)));
        assert!(matches!(
            decision,
            ArbitrationDecision::Matched { lang: Lang::Vi, .. }
        ));
    }

    #[test]
    fn rejects_unk_and_below_threshold() {
        let unk = [cand(Lang::En, "[unk]", 1.0)];
        assert_eq!(
            arbitrate(&unk, Lang::Vi, 0.60, |_, _| Some(("x", None))),
            ArbitrationDecision::Unknown
        );

        let low = [cand(Lang::Vi, "máy tính ơi", 0.55)];
        assert_eq!(
            arbitrate(&low, Lang::Vi, 0.75, |_, _| Some(("wake", None))),
            ArbitrationDecision::BelowThreshold {
                lang: Lang::Vi,
                text: "máy tính ơi".to_string(),
                mean_conf: 0.55,
            }
        );
    }
}
