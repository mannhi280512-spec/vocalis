use core_common::LangChoice;
use unicode_normalization::UnicodeNormalization;

/// Kết quả hậu xử lý một đoạn văn bản đọc chính tả (Dictation Mode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictationOutput {
    /// Văn bản chuẩn NFC sẵn sàng chèn vào ứng dụng đích.
    Text(String),
    /// Người dùng đọc lệnh `"xóa câu vừa rồi"` / `"scratch that"`.
    ScratchLast,
    /// Rỗng (không có gì để gõ).
    Empty,
}

/// Bộ hậu xử lý đọc chính tả:
/// - Chuyển lệnh dấu câu tiếng Việt & tiếng Anh (`"chấm"`, `"phẩy"`, `"chấm hỏi"`, `"chấm than"`,
///   `"hai chấm"`, `"xuống dòng"`, `"đoạn mới"`, `"period"`, `"comma"`, `"new line"`, `"new paragraph"`).
/// - Khoảng trắng thông minh quanh dấu câu (không để khoảng trắng thừa trước `. , ? ! :`).
/// - Tự động viết hoa đầu câu khi `auto_capitalize = true`.
#[derive(Debug, Clone)]
pub struct DictationPostProcessor {
    auto_capitalize: bool,
    at_sentence_start: bool,
    has_prior_output: bool,
}

impl DictationPostProcessor {
    #[must_use]
    pub fn new(auto_capitalize: bool) -> Self {
        Self {
            auto_capitalize,
            at_sentence_start: true,
            has_prior_output: false,
        }
    }

    pub fn reset(&mut self) {
        self.at_sentence_start = true;
        self.has_prior_output = false;
    }

    /// Xử lý một đoạn văn bản thô từ Whisper thành `DictationOutput`.
    pub fn process(&mut self, raw: &str, _lang: LangChoice) -> DictationOutput {
        let nfc: String = raw.trim().nfc().collect();
        if nfc.is_empty() {
            return DictationOutput::Empty;
        }

        let lower = nfc.to_lowercase();
        let trimmed_lower =
            lower.trim_matches(|c: char| !c.is_alphanumeric() && !c.is_whitespace());
        if matches!(trimmed_lower, "xóa câu vừa rồi" | "scratch that") {
            return DictationOutput::ScratchLast;
        }

        // Tách theo token khoảng trắng nhưng giữ nguyên dấu câu sẵn có của Whisper.
        let tokens: Vec<&str> = nfc.split_whitespace().collect();
        let mut out = String::with_capacity(nfc.len() + 8);
        let mut i = 0;

        while i < tokens.len() {
            let cur_low = strip_trailing_punct(tokens[i]).to_lowercase();
            let next_low = tokens
                .get(i + 1)
                .map(|t| strip_trailing_punct(t).to_lowercase());

            // 1. Cụm 2 từ dấu câu / xuống dòng.
            let two_word = match (cur_low.as_str(), next_low.as_deref()) {
                ("chấm", Some("hỏi")) | ("question", Some("mark")) => Some("?"),
                ("chấm", Some("than")) | ("exclamation", Some("mark")) => Some("!"),
                ("hai", Some("chấm")) => Some(":"),
                ("xuống", Some("dòng")) | ("new", Some("line")) => Some("\n"),
                ("đoạn", Some("mới")) | ("new", Some("paragraph")) => Some("\n\n"),
                _ => None,
            };

            if let Some(sym) = two_word {
                append_symbol(&mut out, sym);
                if matches!(sym, "?" | "!" | "\n" | "\n\n") {
                    self.at_sentence_start = true;
                }
                i += 2;
                continue;
            }

            // 2. Từ đơn dấu câu (chỉ thay khi đúng từ lệnh đứng tách biệt, không ảnh hưởng câu bình thường khác nếu Whisper đã kèm dấu).
            let one_word = match cur_low.as_str() {
                "chấm" | "period" => Some("."),
                "phẩy" | "comma" => Some(","),
                "colon" => Some(":"),
                _ => None,
            };

            if let Some(sym) = one_word {
                append_symbol(&mut out, sym);
                if sym == "." {
                    self.at_sentence_start = true;
                }
                i += 1;
                continue;
            }

            // 3. Từ văn bản bình thường.
            let word = if self.auto_capitalize && self.at_sentence_start {
                capitalize_first(tokens[i])
            } else {
                tokens[i].to_string()
            };

            if (!out.is_empty() && !out.ends_with('\n'))
                || (out.is_empty() && self.has_prior_output && !starts_with_punct(&word))
            {
                out.push(' ');
            }
            out.push_str(&word);

            self.at_sentence_start = ends_sentence(&word);
            i += 1;
        }

        if out.is_empty() {
            return DictationOutput::Empty;
        }
        self.has_prior_output = !out.ends_with('\n');
        DictationOutput::Text(out.nfc().collect())
    }
}

fn strip_trailing_punct(token: &str) -> &str {
    token.trim_end_matches(['.', ',', '?', '!', ':', ';'])
}

fn starts_with_punct(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|c| matches!(c, '.' | ',' | '?' | '!' | ':' | ';'))
}

fn ends_sentence(word: &str) -> bool {
    word.chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '?' | '!' | '\n'))
}

fn append_symbol(out: &mut String, sym: &str) {
    while out.ends_with(' ') {
        out.pop();
    }
    // Tránh lặp dấu chấm kép nếu Whisper đã tự thêm dấu câu ngay trước từ "chấm".
    if matches!(sym, "." | "," | "?" | "!" | ":") && out.ends_with(sym) {
        return;
    }
    out.push_str(sym);
}

fn capitalize_first(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut res = String::with_capacity(word.len());
            for up in first.to_uppercase() {
                res.push(up);
            }
            res.push_str(chars.as_str());
            res
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_vietnamese_punctuation_and_capitalizes() {
        let mut pp = DictationPostProcessor::new(true);
        let out = pp.process(
            "xin chào các bạn phẩy hôm nay trời đẹp chấm",
            LangChoice::Vi,
        );
        assert_eq!(
            out,
            DictationOutput::Text("Xin chào các bạn, hôm nay trời đẹp.".to_string())
        );

        let next = pp.process("bạn khỏe không chấm hỏi", LangChoice::Vi);
        assert_eq!(next, DictationOutput::Text(" Bạn khỏe không?".to_string()));
    }

    #[test]
    fn handles_newlines_and_scratch_that() {
        let mut pp = DictationPostProcessor::new(true);
        let out = pp.process("dòng một xuống dòng dòng hai", LangChoice::Vi);
        assert_eq!(out, DictationOutput::Text("Dòng một\nDòng hai".to_string()));

        assert_eq!(
            pp.process("xóa câu vừa rồi.", LangChoice::Vi),
            DictationOutput::ScratchLast
        );
        assert_eq!(
            pp.process("Scratch that!", LangChoice::En),
            DictationOutput::ScratchLast
        );
    }
}
