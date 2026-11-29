use std::collections::HashMap;

/// Вычисляет энтропию Шеннона (биты на символ) для строки.
pub fn calculate_entropy(text: &str) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let mut counts: HashMap<char, usize> = HashMap::new();
    let mut total = 0usize;
    for ch in text.chars() {
        *counts.entry(ch).or_insert(0) += 1;
        total += 1;
    }
    let len_f = total as f64;
    counts
        .into_values()
        .map(|count| {
            let p = (count as f64) / len_f;
            -p * p.log2()
        })
        .sum()
}

/// Отличает случайный пароль высокой энтропии от обычных слов и URL.
pub fn looks_like_strong_password(word: &str) -> bool {
    if word.chars().count() < 12 || word.contains("://") {
        return false;
    }

    let has_digit = word.chars().any(|c| c.is_ascii_digit());
    let has_upper = word.chars().any(|c| c.is_uppercase());
    let has_lower = word.chars().any(|c| c.is_lowercase());
    let has_symbol = word.chars().any(|c| !c.is_alphanumeric());

    let classes = [has_digit, has_upper, has_lower, has_symbol]
        .into_iter()
        .filter(|&flag| flag)
        .count();

    classes >= 3 && calculate_entropy(word) >= 3.6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strong_password_detected_and_normal_word_ignored() {
        let pwd = ["V9", "$k", "M2", "#p", "Q7", "!x", "R4", "z"].concat();
        assert!(looks_like_strong_password(&pwd));
        assert!(!looks_like_strong_password("https://example.com/aB3$x9Qp"));
        assert!(!looks_like_strong_password("simplepassword"));
    }
}
