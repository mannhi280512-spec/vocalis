use crate::normalize::normalize_text;

/// Chuyển chuỗi số đọc tiếng Anh (hoặc chữ số Ả Rập) thành số nguyên `i64`.
///
/// Hỗ trợ từ `0` đến hàng chục nghìn (`"zero"`, `"nineteen"`, `"twenty-one"`,
/// `"one hundred and five"`, `"two thousand three hundred forty five"`, ...).
#[must_use]
pub fn parse_number_en(input: &str) -> Option<i64> {
    let norm = normalize_text(input);
    if norm.is_empty() {
        return None;
    }

    if let Ok(n) = norm.parse::<i64>() {
        return Some(n);
    }

    let tokens: Vec<&str> = norm.split_whitespace().filter(|&t| t != "and").collect();
    if tokens.is_empty() {
        return None;
    }

    if tokens.len() == 1 && tokens[0] == "zero" {
        return Some(0);
    }

    let mut total: i64 = 0;
    let mut current: i64 = 0;
    let mut has_any = false;

    for &tok in &tokens {
        match tok {
            "a" => {
                // Chỉ hợp lệ trước "hundred" hoặc "thousand" (vd: "a hundred").
                if current != 0 {
                    return None;
                }
                current = 1;
                has_any = true;
            }
            "one" => {
                current += 1;
                has_any = true;
            }
            "two" => {
                current += 2;
                has_any = true;
            }
            "three" => {
                current += 3;
                has_any = true;
            }
            "four" => {
                current += 4;
                has_any = true;
            }
            "five" => {
                current += 5;
                has_any = true;
            }
            "six" => {
                current += 6;
                has_any = true;
            }
            "seven" => {
                current += 7;
                has_any = true;
            }
            "eight" => {
                current += 8;
                has_any = true;
            }
            "nine" => {
                current += 9;
                has_any = true;
            }
            "ten" => {
                current += 10;
                has_any = true;
            }
            "eleven" => {
                current += 11;
                has_any = true;
            }
            "twelve" => {
                current += 12;
                has_any = true;
            }
            "thirteen" => {
                current += 13;
                has_any = true;
            }
            "fourteen" => {
                current += 14;
                has_any = true;
            }
            "fifteen" => {
                current += 15;
                has_any = true;
            }
            "sixteen" => {
                current += 16;
                has_any = true;
            }
            "seventeen" => {
                current += 17;
                has_any = true;
            }
            "eighteen" => {
                current += 18;
                has_any = true;
            }
            "nineteen" => {
                current += 19;
                has_any = true;
            }
            "twenty" => {
                current += 20;
                has_any = true;
            }
            "thirty" => {
                current += 30;
                has_any = true;
            }
            "forty" | "fourty" => {
                current += 40;
                has_any = true;
            }
            "fifty" => {
                current += 50;
                has_any = true;
            }
            "sixty" => {
                current += 60;
                has_any = true;
            }
            "seventy" => {
                current += 70;
                has_any = true;
            }
            "eighty" => {
                current += 80;
                has_any = true;
            }
            "ninety" => {
                current += 90;
                has_any = true;
            }
            "hundred" => {
                if current == 0 {
                    current = 1;
                }
                current *= 100;
                has_any = true;
            }
            "thousand" => {
                if current == 0 {
                    current = 1;
                }
                total += current * 1_000;
                current = 0;
                has_any = true;
            }
            _ => return None,
        }
    }

    has_any.then_some(total + current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_numbers_comprehensive() {
        let cases: &[(&str, Option<i64>)] = &[
            ("zero", Some(0)),
            ("one", Some(1)),
            ("two", Some(2)),
            ("three", Some(3)),
            ("five", Some(5)),
            ("nine", Some(9)),
            ("ten", Some(10)),
            ("eleven", Some(11)),
            ("twelve", Some(12)),
            ("fifteen", Some(15)),
            ("nineteen", Some(19)),
            ("twenty", Some(20)),
            ("twenty one", Some(21)),
            ("twenty-one", Some(21)),
            ("thirty two", Some(32)),
            ("forty five", Some(45)),
            ("ninety nine", Some(99)),
            ("one hundred", Some(100)),
            ("a hundred", Some(100)),
            ("one hundred and five", Some(105)),
            ("two hundred thirty four", Some(234)),
            ("one thousand", Some(1000)),
            ("two thousand and five", Some(2005)),
            ("three thousand four hundred fifty six", Some(3456)),
            ("42", Some(42)),
            ("  Twenty-Five! ", Some(25)),
            ("", None),
            ("click", None),
            ("twenty banana", None),
        ];

        for &(input, expected) in cases {
            assert_eq!(
                parse_number_en(input),
                expected,
                "Failed English number parse for input: {input:?}"
            );
        }
    }
}
