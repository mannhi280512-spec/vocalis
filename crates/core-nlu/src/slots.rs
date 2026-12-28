use core_common::Lang;

/// Chuyển số nguyên `0..=99` sang dạng chữ tiếng Việt phục vụ mở rộng slot `{n}` vào grammar Vosk.
#[must_use]
pub fn number_to_words_vi(n: i64) -> Vec<String> {
    let base = match n {
        0 => return vec!["không".to_string()],
        1 => return vec!["một".to_string()],
        2 => return vec!["hai".to_string()],
        3 => return vec!["ba".to_string()],
        4 => return vec!["bốn".to_string()],
        5 => return vec!["năm".to_string()],
        6 => return vec!["sáu".to_string()],
        7 => return vec!["bảy".to_string()],
        8 => return vec!["tám".to_string()],
        9 => return vec!["chín".to_string()],
        10 => return vec!["mười".to_string()],
        11..=19 => {
            let unit = match n - 10 {
                1 => "một",
                2 => "hai",
                3 => "ba",
                4 => "bốn",
                5 => "lăm",
                6 => "sáu",
                7 => "bảy",
                8 => "tám",
                9 => "chín",
                _ => unreachable!(),
            };
            return vec![format!("mười {unit}")];
        }
        20..=99 => {
            let tens = match n / 10 {
                2 => "hai",
                3 => "ba",
                4 => "bốn",
                5 => "năm",
                6 => "sáu",
                7 => "bảy",
                8 => "tám",
                9 => "chín",
                _ => unreachable!(),
            };
            let rem = n % 10;
            if rem == 0 {
                return vec![format!("{tens} mươi")];
            }
            let unit = match rem {
                1 => "mốt",
                2 => "hai",
                3 => "ba",
                4 => "tư",
                5 => "lăm",
                6 => "sáu",
                7 => "bảy",
                8 => "tám",
                9 => "chín",
                _ => unreachable!(),
            };
            return vec![format!("{tens} mươi {unit}")];
        }
        _ => n.to_string(),
    };
    vec![base]
}

/// Chuyển số nguyên `0..=99` sang dạng chữ tiếng Anh phục vụ mở rộng slot `{n}` vào grammar Vosk.
#[must_use]
pub fn number_to_words_en(n: i64) -> Vec<String> {
    let s = match n {
        0 => "zero".to_string(),
        1 => "one".to_string(),
        2 => "two".to_string(),
        3 => "three".to_string(),
        4 => "four".to_string(),
        5 => "five".to_string(),
        6 => "six".to_string(),
        7 => "seven".to_string(),
        8 => "eight".to_string(),
        9 => "nine".to_string(),
        10 => "ten".to_string(),
        11 => "eleven".to_string(),
        12 => "twelve".to_string(),
        13 => "thirteen".to_string(),
        14 => "fourteen".to_string(),
        15 => "fifteen".to_string(),
        16 => "sixteen".to_string(),
        17 => "seventeen".to_string(),
        18 => "eighteen".to_string(),
        19 => "nineteen".to_string(),
        20..=99 => {
            let tens = match n / 10 {
                2 => "twenty",
                3 => "thirty",
                4 => "forty",
                5 => "fifty",
                6 => "sixty",
                7 => "seventy",
                8 => "eighty",
                9 => "ninety",
                _ => unreachable!(),
            };
            let rem = n % 10;
            if rem == 0 {
                tens.to_string()
            } else {
                let u = &number_to_words_en(rem)[0];
                format!("{tens} {u}")
            }
        }
        _ => n.to_string(),
    };
    vec![s]
}

/// Trả các dạng đọc chữ của số `n` theo ngôn ngữ.
#[must_use]
pub fn number_to_words(lang: Lang, n: i64) -> Vec<String> {
    match lang {
        Lang::Vi => number_to_words_vi(n),
        Lang::En => number_to_words_en(n),
    }
}

/// Tìm tất cả tên slot `{name}` xuất hiện trong một mẫu câu.
#[must_use]
pub fn extract_slot_names(template: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find('}') {
            let name = after[..close].trim();
            if !name.is_empty() {
                names.push(name.to_string());
            }
            rest = &after[close + 1..];
        } else {
            break;
        }
    }
    names
}
