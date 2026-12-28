use unicode_normalization::UnicodeNormalization;

/// Chuẩn hóa văn bản lệnh:
/// 1. Ép Unicode NFC (dựng sẵn dấu tiếng Việt).
/// 2. Chuyển chữ thường (`to_lowercase`).
/// 3. Bỏ dấu câu (giữ chữ cái, chữ số, dấu thanh tiếng Việt và khoảng trắng;
///    riêng dấu `-` giữa từ đổi thành khoảng trắng để `"twenty-one"` → `"twenty one"`).
/// 4. Gộp các khoảng trắng liên tiếp và cắt hai đầu.
#[must_use]
pub fn normalize_text(input: &str) -> String {
    let nfc: String = input.nfc().collect();
    let lower = nfc.to_lowercase();

    let mut cleaned = String::with_capacity(lower.len());
    let mut prev_space = true;

    for ch in lower.chars() {
        if ch.is_alphanumeric() {
            cleaned.push(ch);
            prev_space = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !prev_space {
            cleaned.push(' ');
            prev_space = true;
        }
    }

    if cleaned.ends_with(' ') {
        cleaned.pop();
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_nfd_vietnamese_to_nfc_and_lowercase() {
        // "Tiếng Việt" ở dạng NFD tách dấu
        let nfd = "Tie\u{0302}\u{0301}ng Vie\u{0323}\u{0302}t!!!";
        let out = normalize_text(nfd);
        assert_eq!(out, "tiếng việt");
        assert_eq!(out, out.nfc().collect::<String>());
    }

    #[test]
    fn collapses_whitespace_and_punctuation() {
        assert_eq!(normalize_text("  Máy   tính,  ơi?!  "), "máy tính ơi");
        assert_eq!(normalize_text("twenty-one."), "twenty one");
        assert_eq!(normalize_text("   ...   "), "");
    }
}
