use crate::normalize::normalize_text;

/// Chuyển chuỗi số đọc tiếng Việt (hoặc chữ số Ả Rập) thành số nguyên `i64`.
///
/// Hỗ trợ các dạng đọc phổ biến:
/// - Chữ số đơn: `"không"`..`"chín"`, `"tư"`, `"bẩy"`, `"lăm"` (đứng lẻ chỉ khi không đi sau hàng chục? thực tế `"lăm"` chỉ hợp lệ sau `"mười"`/`"mươi"`, còn `"năm"` dùng được mọi vị trí).
/// - Hàng chục: `"mười"` (10), `"mười một"` (11), `"mười lăm"` (15), `"hai mươi"` (20), `"hai mươi mốt"` (21), `"hai mươi tư"` (24), `"hai mươi lăm"` (25), dạng tắt `"hai mốt"` (21), `"ba hai"` (32), `"hai lăm"` (25).
/// - Hàng trăm: `"một trăm"` (100), `"một trăm lẻ năm"` / `"một trăm linh năm"` (105), `"hai trăm ba mươi hai"` (232), `"hai trăm rưỡi"` (250).
/// - Hàng nghìn: `"một nghìn"` / `"một ngàn"` (1000), `"một nghìn không trăm lẻ năm"` (1005), `"hai ngàn ba trăm bốn mươi lăm"` (2345).
#[must_use]
pub fn parse_number_vi(input: &str) -> Option<i64> {
    let norm = normalize_text(input);
    if norm.is_empty() {
        return None;
    }

    if let Ok(n) = norm.parse::<i64>() {
        return Some(n);
    }

    let tokens: Vec<&str> = norm.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    // Xử lý riêng từ đơn
    if tokens.len() == 1 {
        return match tokens[0] {
            "không" => Some(0),
            "một" => Some(1),
            "hai" => Some(2),
            "ba" => Some(3),
            "bốn" | "tư" => Some(4),
            "năm" => Some(5),
            "sáu" => Some(6),
            "bảy" | "bẩy" => Some(7),
            "tám" => Some(8),
            "chín" => Some(9),
            "mười" => Some(10),
            "chục" => Some(10),
            "trăm" => Some(100),
            "nghìn" | "ngàn" => Some(1_000),
            _ => None,
        };
    }

    // Kiểm tra xem có phải tách theo hàng nghìn ("nghìn" | "ngàn") hay không.
    if let Some(pos) = tokens.iter().position(|&t| t == "nghìn" || t == "ngàn") {
        let thousands = if pos == 0 {
            1
        } else {
            parse_under_1000(&tokens[..pos])?
        };
        if pos + 1 >= tokens.len() {
            return Some(thousands * 1_000);
        }
        let rest = &tokens[pos + 1..];
        // "một nghìn rưỡi" -> 1500
        if rest == ["rưỡi"] {
            return Some(thousands * 1_000 + 500);
        }
        let rem = parse_under_1000(rest)?;
        return Some(thousands * 1_000 + rem);
    }

    parse_under_1000(&tokens)
}

fn parse_under_1000(tokens: &[&str]) -> Option<i64> {
    if tokens.is_empty() {
        return None;
    }

    // Tách theo "trăm"
    if let Some(pos) = tokens.iter().position(|&t| t == "trăm") {
        let hundreds = if pos == 0 {
            1
        } else if pos == 1 {
            parse_basic_digit(tokens[0])?
        } else {
            return None;
        };

        if pos + 1 >= tokens.len() {
            return Some(hundreds * 100);
        }

        let rest = &tokens[pos + 1..];
        if rest == ["rưỡi"] {
            return Some(hundreds * 100 + 50);
        }

        // "lẻ năm" / "linh năm"
        if rest.len() == 2 && (rest[0] == "lẻ" || rest[0] == "linh") {
            let unit = parse_unit_after_le(rest[1])?;
            return Some(hundreds * 100 + unit);
        }

        let rem = parse_under_100(rest)?;
        return Some(hundreds * 100 + rem);
    }

    // Dạng "lẻ năm" / "linh năm" khi đi sau "nghìn" (vd: "một nghìn lẻ năm")
    if tokens.len() == 2 && (tokens[0] == "lẻ" || tokens[0] == "linh") {
        return parse_unit_after_le(tokens[1]);
    }

    parse_under_100(tokens)
}

fn parse_under_100(tokens: &[&str]) -> Option<i64> {
    match tokens {
        [single] => match *single {
            "mười" | "chục" => Some(10),
            other => parse_basic_digit(other),
        },
        // "mười một", "mười lăm", "mười năm", "mười bốn", "mười tư"
        ["mười", unit] => {
            let u = parse_unit_after_ten(unit)?;
            Some(10 + u)
        }
        // "hai chục", "ba chục"
        [tens, "chục"] => {
            let t = parse_nonzero_digit(tens)?;
            Some(t * 10)
        }
        // "hai mươi", "ba mươi"
        [tens, "mươi"] => {
            let t = parse_tens_digit(tens)?;
            Some(t * 10)
        }
        // "hai mươi mốt", "ba mươi hai", "hai mươi lăm", "bốn mươi tư"
        [tens, "mươi", unit] => {
            let t = parse_tens_digit(tens)?;
            let u = parse_unit_after_muoi(unit)?;
            Some(t * 10 + u)
        }
        // Dạng rút gọn nói nhanh: "hai mốt" (21), "ba hai" (32), "hai lăm" (25), "hai tư" (24)
        [tens, unit] => {
            let t = parse_tens_digit(tens)?;
            let u = parse_unit_after_muoi(unit)?;
            Some(t * 10 + u)
        }
        _ => None,
    }
}

fn parse_basic_digit(token: &str) -> Option<i64> {
    match token {
        "không" => Some(0),
        "một" => Some(1),
        "hai" => Some(2),
        "ba" => Some(3),
        "bốn" | "tư" => Some(4),
        "năm" => Some(5),
        "sáu" => Some(6),
        "bảy" | "bẩy" => Some(7),
        "tám" => Some(8),
        "chín" => Some(9),
        _ => None,
    }
}

fn parse_nonzero_digit(token: &str) -> Option<i64> {
    let v = parse_basic_digit(token)?;
    (v >= 1).then_some(v)
}

fn parse_tens_digit(token: &str) -> Option<i64> {
    let v = parse_basic_digit(token)?;
    (2..=9).contains(&v).then_some(v)
}

fn parse_unit_after_ten(token: &str) -> Option<i64> {
    match token {
        "một" => Some(1),
        "hai" => Some(2),
        "ba" => Some(3),
        "bốn" | "tư" => Some(4),
        "lăm" | "năm" => Some(5),
        "sáu" => Some(6),
        "bảy" | "bẩy" => Some(7),
        "tám" => Some(8),
        "chín" => Some(9),
        _ => None,
    }
}

fn parse_unit_after_muoi(token: &str) -> Option<i64> {
    match token {
        "mốt" | "một" => Some(1),
        "hai" => Some(2),
        "ba" => Some(3),
        "bốn" | "tư" => Some(4),
        "lăm" | "năm" => Some(5),
        "sáu" => Some(6),
        "bảy" | "bẩy" => Some(7),
        "tám" => Some(8),
        "chín" => Some(9),
        _ => None,
    }
}

fn parse_unit_after_le(token: &str) -> Option<i64> {
    match token {
        "một" => Some(1),
        "hai" => Some(2),
        "ba" => Some(3),
        "bốn" | "tư" => Some(4),
        "năm" => Some(5),
        "sáu" => Some(6),
        "bảy" | "bẩy" => Some(7),
        "tám" => Some(8),
        "chín" => Some(9),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vietnamese_numbers_comprehensive() {
        let cases: &[(&str, Option<i64>)] = &[
            // 1. Chữ số đơn & 0..10
            ("không", Some(0)),
            ("một", Some(1)),
            ("hai", Some(2)),
            ("ba", Some(3)),
            ("bốn", Some(4)),
            ("tư", Some(4)),
            ("năm", Some(5)),
            ("sáu", Some(6)),
            ("bảy", Some(7)),
            ("bẩy", Some(7)),
            ("tám", Some(8)),
            ("chín", Some(9)),
            ("mười", Some(10)),
            // "lăm" đứng một mình không hợp lệ
            ("lăm", None),
            ("mốt", None),
            // 2. 11..19
            ("mười một", Some(11)),
            ("mười hai", Some(12)),
            ("mười bốn", Some(14)),
            ("mười lăm", Some(15)),
            ("mười năm", Some(15)),
            ("mười chín", Some(19)),
            // 3. 20..99 đầy đủ & biến thể "mốt", "tư", "lăm"
            ("hai mươi", Some(20)),
            ("hai mươi mốt", Some(21)),
            ("hai mươi một", Some(21)),
            ("hai mươi tư", Some(24)),
            ("hai mươi lăm", Some(25)),
            ("ba mươi hai", Some(32)),
            ("bốn mươi lăm", Some(45)),
            ("chín mươi chín", Some(99)),
            // Dạng rút gọn
            ("hai mốt", Some(21)),
            ("hai lăm", Some(25)),
            ("ba hai", Some(32)),
            ("hai chục", Some(20)),
            // 4. Hàng trăm & lẻ/linh/rưỡi
            ("một trăm", Some(100)),
            ("một trăm lẻ năm", Some(105)),
            ("một trăm linh năm", Some(105)),
            ("một trăm lẻ một", Some(101)),
            ("hai trăm mười lăm", Some(215)),
            ("ba trăm bốn mươi lăm", Some(345)),
            ("hai trăm rưỡi", Some(250)),
            // 5. Hàng nghìn / ngàn
            ("một nghìn", Some(1000)),
            ("một ngàn", Some(1000)),
            ("một nghìn không trăm lẻ năm", Some(1005)),
            ("một nghìn lẻ năm", Some(1005)),
            ("hai ngàn ba trăm bốn mươi lăm", Some(2345)),
            ("một nghìn rưỡi", Some(1500)),
            // 6. Chữ số Ả Rập & chuẩn hóa dấu câu / chữ hoa
            ("15", Some(15)),
            ("  Ba   Mươi  Hai! ", Some(32)),
            // 7. Đầu vào sai
            ("", None),
            ("xin chào", None),
            ("một trăm lẻ lăm", None),
        ];

        for &(input, expected) in cases {
            assert_eq!(
                parse_number_vi(input),
                expected,
                "Failed Vietnamese number parse for input: {input:?}"
            );
        }
    }
}
