use bip39::Language;

/// Определяет англоязычную сид-фразу BIP-39 (12, 15, 18, 21 или 24 слова без контрольной суммы).
pub fn detect_bip39_seed(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }

    // Разрешены только латинские буквы, пробелы и переносы строк (любая пунктуация отклоняется).
    let normalized = text.to_ascii_lowercase();
    if !normalized
        .chars()
        .all(|c| c.is_ascii_lowercase() || c == ' ' || c == '\n' || c == '\r')
    {
        return None;
    }

    let words: Vec<&str> = normalized.split_whitespace().collect();
    if !matches!(words.len(), 12 | 15 | 18 | 21 | 24) {
        return None;
    }

    let english = Language::English;
    if words.iter().all(|w| english.find_word(w).is_some()) {
        Some(words.join(" "))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bip39::Language;

    fn build_phrase_from_indices(indices: &[usize]) -> String {
        let words = Language::English.word_list();
        indices
            .iter()
            .map(|&idx| words[idx])
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn detects_12_and_24_word_bip39_phrases_case_insensitive() {
        let phrase12 =
            build_phrase_from_indices(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]).to_ascii_uppercase();
        assert!(detect_bip39_seed(&phrase12).is_some());

        let idx24: Vec<usize> = (100..124).collect();
        let phrase24 = build_phrase_from_indices(&idx24);
        assert!(detect_bip39_seed(&phrase24).is_some());
    }

    #[test]
    fn rejects_punctuation_wrong_length_and_normal_sentences() {
        let with_comma = format!(
            "{}, {}",
            build_phrase_from_indices(&[0, 1, 2, 3, 4, 5]),
            build_phrase_from_indices(&[6, 7, 8, 9, 10, 11])
        );
        assert!(detect_bip39_seed(&with_comma).is_none());

        let too_short = build_phrase_from_indices(&[0, 1, 2, 3, 4, 5]);
        assert!(detect_bip39_seed(&too_short).is_none());

        assert!(detect_bip39_seed(
            "hello world this is a regular sentence without seed words here today"
        )
        .is_none());
    }
}
