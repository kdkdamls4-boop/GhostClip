use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;
use url::Url;

/// Набор невидимых символов Zero-Width и BiDi-управляющих знаков (перенос из Python-версии).
pub const ZERO_WIDTH_CHARS: &[char] = &[
    '\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202b}',
    '\u{202c}', '\u{202d}', '\u{202e}', '\u{2060}',
];

const TRACKING_PARAMS: &[&str] = &[
    "_openstat",
    "dclid",
    "fbclid",
    "gad_campaignid",
    "gad_source",
    "gbraid",
    "gclid",
    "igsh",
    "igshid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "msclkid",
    "oly_anon_id",
    "oly_enc_id",
    "rb_clickid",
    "ref",
    "ref_src",
    "scm",
    "si",
    "spm",
    "ttclid",
    "twclid",
    "vero_id",
    "wbraid",
    "wickedid",
    "yclid",
    "ysclid",
];

const TRACKING_PREFIXES: &[&str] = &["utm_", "hsa_"];

fn url_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)https?://[^\s<>\"']+"#).expect("валидный URL regex"))
}

/// Результат санитаризации текста буфера обмена.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizeOutcome {
    pub cleaned_text: String,
    pub is_modified: bool,
    pub notes: Vec<String>,
    pub skipped_due_to_rich_format: bool,
}

/// Удаляет невидимые символы Zero-Width и возвращает очищенную строку с их количеством.
pub fn strip_zero_width(text: &str) -> (String, usize) {
    let mut removed = 0usize;
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ZERO_WIDTH_CHARS.contains(&ch) {
            removed += 1;
        } else {
            out.push(ch);
        }
    }
    (out, removed)
}

fn is_tracking_param(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    TRACKING_PARAMS.contains(&lower.as_str())
        || TRACKING_PREFIXES
            .iter()
            .any(|prefix| lower.starts_with(prefix))
}

/// Удаляет трекинг-параметры из одной ссылки, сохраняя полезные query-параметры и фрагмент.
pub fn clean_url(raw_url: &str) -> (String, Vec<String>) {
    let Ok(mut parsed) = Url::parse(raw_url) else {
        return (raw_url.to_string(), Vec::new());
    };
    if parsed.host_str().is_none() || parsed.query().is_none() {
        return (raw_url.to_string(), Vec::new());
    }

    let mut kept_params: Vec<(String, String)> = Vec::new();
    let mut removed_params: Vec<String> = Vec::new();
    for (name, value) in parsed.query_pairs() {
        let name_owned = name.into_owned();
        if is_tracking_param(&name_owned) {
            removed_params.push(name_owned);
        } else {
            kept_params.push((name_owned, value.into_owned()));
        }
    }

    if removed_params.is_empty() {
        return (raw_url.to_string(), Vec::new());
    }

    if kept_params.is_empty() {
        parsed.set_query(None);
    } else {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (name, value) in &kept_params {
            ser.append_pair(name, value);
        }
        let encoded = ser.finish();
        parsed.set_query(Some(&encoded));
    }

    (parsed.to_string(), removed_params)
}

fn split_trailing_punctuation(raw_token: &str) -> (&str, &str) {
    let trimmed = raw_token.trim_end_matches(['.', ',', ';', ':', '!', '?']);
    let mut split_idx = trimmed.len();
    let mut open_count = 0usize;
    let mut close_count = 0usize;
    for &b in trimmed.as_bytes() {
        match b {
            b'(' => open_count += 1,
            b')' => close_count += 1,
            _ => {}
        }
    }

    while close_count > open_count && raw_token[..split_idx].ends_with(')') {
        split_idx -= 1;
        close_count -= 1;
    }

    (&raw_token[..split_idx], &raw_token[split_idx..])
}

/// Выполняет чистку URL и Zero-Width, уважая правило сохранения форматированного текста.
pub fn sanitize_text(
    text: &str,
    clean_urls_enabled: bool,
    clean_zw_enabled: bool,
    has_rich_format: bool,
) -> SanitizeOutcome {
    if has_rich_format && text.split_whitespace().count() > 1 {
        return SanitizeOutcome {
            cleaned_text: text.to_string(),
            is_modified: false,
            notes: Vec::new(),
            skipped_due_to_rich_format: true,
        };
    }

    let (mut working, removed_zw) = if clean_zw_enabled {
        strip_zero_width(text)
    } else {
        (text.to_string(), 0)
    };

    let mut notes = Vec::new();
    let mut is_modified = false;
    if removed_zw > 0 {
        notes.push(format!("Удалено {removed_zw} скрытых знаков"));
        is_modified = true;
    }

    if clean_urls_enabled && working.to_ascii_lowercase().contains("http") {
        let mut removed_all = Vec::new();
        let mut seen = HashSet::new();
        let replaced = url_regex().replace_all(&working, |caps: &regex::Captures| {
            let full = caps.get(0).map_or("", |m| m.as_str());
            let (url_part, trailing) = split_trailing_punctuation(full);
            let (cleaned, removed) = clean_url(url_part);
            for param in removed {
                if seen.insert(param.clone()) {
                    removed_all.push(param);
                }
            }
            format!("{cleaned}{trailing}")
        });

        if !removed_all.is_empty() {
            working = replaced.into_owned();
            notes.push(format!("Очищен URL ({})", removed_all.join(", ")));
            is_modified = true;
        }
    }

    SanitizeOutcome {
        cleaned_text: working,
        is_modified,
        notes,
        skipped_due_to_rich_format: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_zero_width_removes_hidden_chars() {
        let input = format!("tok{}en{}123", '\u{200b}', '\u{feff}');
        let (cleaned, count) = strip_zero_width(&input);
        assert_eq!(cleaned, "token123");
        assert_eq!(count, 2);
    }

    #[test]
    fn clean_url_keeps_useful_params_and_drops_tracking() {
        let dirty =
            "https://example.com/watch?v=dQw4w9WgXcQ&utm_source=tg&fbclid=abc123&si=xyz#t=10";
        let (cleaned, removed) = clean_url(dirty);
        assert_eq!(cleaned, "https://example.com/watch?v=dQw4w9WgXcQ#t=10");
        assert_eq!(removed, vec!["utm_source", "fbclid", "si"]);
    }

    #[test]
    fn clean_url_removes_question_mark_when_no_params_left() {
        let dirty = "https://shop.example/item?yclid=999&utm_medium=cpc";
        let (cleaned, _) = clean_url(dirty);
        assert_eq!(cleaned, "https://shop.example/item");
    }

    #[test]
    fn rich_format_multi_word_text_is_preserved() {
        let input = "Смотри ссылку (https://example.com/?utm_source=a).";
        let outcome = sanitize_text(input, true, true, true);
        assert!(!outcome.is_modified);
        assert!(outcome.skipped_due_to_rich_format);
        assert_eq!(outcome.cleaned_text, input);
    }

    #[test]
    fn plain_text_with_parens_url_cleans_properly() {
        let input = "Ссылка: (https://example.com/page?id=42&fbclid=test).";
        let outcome = sanitize_text(input, true, true, false);
        assert!(outcome.is_modified);
        assert_eq!(
            outcome.cleaned_text,
            "Ссылка: (https://example.com/page?id=42)."
        );
    }

    #[test]
    fn trailing_parens_run_is_linear_and_exact() {
        let parens = ")".repeat(100_000);
        let input = format!("https://example.com/?utm_source=x{parens}");
        let outcome = sanitize_text(&input, true, true, false);
        assert!(outcome.is_modified);
        assert_eq!(
            outcome.cleaned_text,
            format!("https://example.com/{parens}")
        );
    }
}
