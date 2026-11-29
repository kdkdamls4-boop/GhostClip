use regex::Regex;
use std::sync::OnceLock;

fn card_candidate_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(?:\d[ -]*?){13,19}\b").expect("валидный card regex"))
}

/// Проверяет IIN-префикс платёжной системы (Visa, MC, Мир, Amex, UnionPay, JCB, Discover, Maestro).
pub fn has_known_card_prefix(digits: &str) -> bool {
    let len = digits.len();
    if len < 13 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }

    let two: u32 = digits[..2].parse().unwrap_or(0);
    let three: u32 = digits[..3].parse().unwrap_or(0);
    let four: u32 = digits[..4].parse().unwrap_or(0);

    (digits.starts_with('4') && matches!(len, 13 | 16 | 19))
        || ((51..=55).contains(&two) && len == 16)
        || ((2221..=2720).contains(&four) && len == 16)
        || ((2200..=2204).contains(&four) && (16..=19).contains(&len))
        || (matches!(two, 34 | 37) && len == 15)
        || (two == 62 && (16..=19).contains(&len))
        || ((3528..=3589).contains(&four) && (16..=19).contains(&len))
        || ((four == 6011 || two == 65 || (644..=649).contains(&three)) && (16..=19).contains(&len))
        || (matches!(two, 50 | 56 | 57 | 58 | 63 | 67) && (12..=19).contains(&len))
}

/// Проверяет контрольную сумму номера банковской карты по алгоритму Луна.
pub fn luhn_check(raw: &str) -> bool {
    let digits: Vec<u32> = raw
        .chars()
        .filter(|c| c.is_ascii_digit())
        .filter_map(|c| c.to_digit(10))
        .collect();
    if !(13..=19).contains(&digits.len()) {
        return false;
    }

    let mut checksum = 0u32;
    for (idx, digit) in digits.iter().rev().enumerate() {
        if idx % 2 == 1 {
            let doubled = digit * 2;
            checksum += if doubled > 9 { doubled - 9 } else { doubled };
        } else {
            checksum += digit;
        }
    }
    checksum.is_multiple_of(10)
}

/// Извлекает из произвольного текста первый валидный номер банковской карты (IIN + Луна).
pub fn find_valid_card_in_text(text: &str) -> Option<String> {
    for m in card_candidate_regex().find_iter(text) {
        let digits: String = m.as_str().chars().filter(|c| c.is_ascii_digit()).collect();
        if has_known_card_prefix(&digits) && luhn_check(&digits) {
            return Some(m.as_str().to_string());
        }

        // Если к номеру карты вплотную примкнули лишние цифры, проверяем вложенные окна от 19 до 13 цифр.
        if digits.len() > 13 {
            let max_sub_len = (digits.len() - 1).min(19);
            for sub_len in (13..=max_sub_len).rev() {
                for start in 0..=(digits.len() - sub_len) {
                    let sub = &digits[start..start + sub_len];
                    if has_known_card_prefix(sub) && luhn_check(sub) {
                        return Some(sub.to_string());
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Формирует валидный по Луну номер карты в рантайме по заданному префиксу.
    pub fn make_luhn_card(prefix: &str, total_len: usize) -> String {
        let mut digits: Vec<u32> = prefix.chars().filter_map(|c| c.to_digit(10)).collect();
        while digits.len() + 1 < total_len {
            digits.push(((digits.len() as u32) * 3 + 1) % 10);
        }
        let mut sum = 0u32;
        for (idx, d) in digits.iter().rev().enumerate() {
            if idx % 2 == 0 {
                let dbl = d * 2;
                sum += if dbl > 9 { dbl - 9 } else { dbl };
            } else {
                sum += d;
            }
        }
        let check_digit = (10 - (sum % 10)) % 10;
        digits.push(check_digit);
        digits.into_iter().map(|d| d.to_string()).collect()
    }

    #[test]
    fn valid_visa_and_mir_cards_detected() {
        let visa = make_luhn_card("411111", 16);
        assert!(find_valid_card_in_text(&format!("Оплата картой {visa} прошла")).is_some());

        let mir = make_luhn_card("220070", 16);
        assert!(find_valid_card_in_text(&mir).is_some());
    }

    #[test]
    fn non_iin_luhn_number_rejected() {
        let order_id = make_luhn_card("999999", 16);
        assert!(find_valid_card_in_text(&order_id).is_none());
    }

    #[test]
    fn detects_valid_card_even_with_trailing_digits_and_19_digit_card() {
        let card16 = make_luhn_card("411111", 16);
        let with_suffix = format!("{card16} 99");
        assert_eq!(find_valid_card_in_text(&with_suffix), Some(card16));

        let card19 = make_luhn_card("220070", 19);
        assert_eq!(find_valid_card_in_text(&card19), Some(card19));
    }
}
