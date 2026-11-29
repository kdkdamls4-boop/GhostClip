pub mod bip39;
pub mod cards;
pub mod entropy;
pub mod patterns;

use crate::core::settings::{CustomRule, MAX_CUSTOM_PATTERN_LEN};
use regex::{Regex, RegexBuilder};

const MAX_CUSTOM_RULE_SCAN_BYTES: usize = 64 * 1024;
const MAX_CUSTOM_EMPTY_MATCHES: usize = 64;

fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Результат проверки текста на наличие секретов или платёжных данных.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretDetection {
    pub secret_type: String,
    pub value: String,
}

/// Определяет, является ли строка одним из допустимых пользовательских regex-паттернов.
pub fn validate_custom_regex(pattern: &str) -> Result<Regex, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err("Регулярное выражение не может быть пустым".to_string());
    }
    if pattern.chars().count() > MAX_CUSTOM_PATTERN_LEN {
        return Err(format!(
            "Длина шаблона не должна превышать {MAX_CUSTOM_PATTERN_LEN} символов"
        ));
    }

    RegexBuilder::new(pattern)
        .size_limit(2 * 1024 * 1024)
        .build()
        .map_err(|err| format!("Ошибка синтаксиса regex: {err}"))
}

/// Ищет секрет в тексте с учётом встроенных детекторов и пользовательских правил.
pub fn detect_secret(text: &str, custom_rules: &[CustomRule]) -> Option<SecretDetection> {
    if let Some((secret_type, value)) = patterns::find_builtin_pattern(text) {
        return Some(SecretDetection {
            secret_type: secret_type.to_string(),
            value,
        });
    }

    if let Some((secret_type, value)) = patterns::find_env_secret(text) {
        return Some(SecretDetection {
            secret_type: secret_type.to_string(),
            value,
        });
    }

    if let Some(card_match) = cards::find_valid_card_in_text(text) {
        return Some(SecretDetection {
            secret_type: "CREDIT_CARD".to_string(),
            value: card_match,
        });
    }

    let custom_scan_text = truncate_utf8(text, MAX_CUSTOM_RULE_SCAN_BYTES);
    for rule in custom_rules {
        if !rule.enabled {
            continue;
        }
        if let Ok(re) = validate_custom_regex(&rule.pattern) {
            let mut empty_hits = 0usize;
            for m in re.find_iter(custom_scan_text) {
                if !m.as_str().is_empty() {
                    return Some(SecretDetection {
                        secret_type: format!("CUSTOM:{}", rule.name),
                        value: m.as_str().to_string(),
                    });
                }
                empty_hits += 1;
                if empty_hits >= MAX_CUSTOM_EMPTY_MATCHES {
                    break;
                }
            }
        }
    }

    if let Some(phrase) = bip39::detect_bip39_seed(text) {
        return Some(SecretDetection {
            secret_type: "BIP39_SEED".to_string(),
            value: phrase,
        });
    }

    let trimmed_words: Vec<&str> = text.split_whitespace().collect();
    if trimmed_words.len() == 1 && entropy::looks_like_strong_password(trimmed_words[0]) {
        return Some(SecretDetection {
            secret_type: "HIGH_ENTROPY_PASSWORD".to_string(),
            value: trimmed_words[0].to_string(),
        });
    }

    None
}

/// Безопасно маскирует секрет или реквизит для отображения в UI и логах.
pub fn mask_secret(secret: &str) -> String {
    let stripped = secret.trim();
    let chars: Vec<char> = stripped.chars().collect();
    let len = chars.len();
    if len <= 6 {
        return "••••••".to_string();
    }
    if len <= 8 {
        let head: String = chars[..2].iter().collect();
        let tail: String = chars[len - 2..].iter().collect();
        return format!("{head}•••{tail}");
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[len - 2..].iter().collect();
    format!("{head}•••{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_secret_matches_python_contract() {
        assert_eq!(mask_secret("123456"), "••••••");
        assert_eq!(mask_secret("ab1234yz"), "ab•••yz");
        assert_eq!(mask_secret("abcd123456yz"), "abcd•••yz");
    }

    #[test]
    fn custom_regex_validation_and_detection() {
        assert!(validate_custom_regex("[unclosed").is_err());
        assert!(validate_custom_regex("").is_err());

        let too_long = "a".repeat(MAX_CUSTOM_PATTERN_LEN + 1);
        assert!(validate_custom_regex(&too_long).is_err());

        let rule = CustomRule {
            id: "r1".to_string(),
            name: "CORP_ID".to_string(),
            pattern: r"\bCORP-[0-9]{6}\b".to_string(),
            enabled: true,
        };
        let detected = detect_secret("ticket CORP-987654 ready", &[rule]).unwrap();
        assert_eq!(detected.secret_type, "CUSTOM:CORP_ID");
        assert_eq!(detected.value, "CORP-987654");

        let zero_len_rule = CustomRule {
            id: "r2".to_string(),
            name: "ZERO_LEN".to_string(),
            pattern: "^".to_string(),
            enabled: true,
        };
        assert!(detect_secret("meeting notes", &[zero_len_rule]).is_none());

        let empty_loop_rule = CustomRule {
            id: "r3".to_string(),
            name: "EMPTY_LOOP".to_string(),
            pattern: "a*".to_string(),
            enabled: true,
        };
        let huge_non_matching = "b".repeat(100_000);
        assert!(detect_secret(&huge_non_matching, &[empty_loop_rule]).is_none());
    }
}
