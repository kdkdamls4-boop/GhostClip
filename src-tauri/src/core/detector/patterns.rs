use regex::Regex;
use std::sync::OnceLock;

static BUILTIN_PATTERN_SPECS: &[(&str, &str)] = &[
    ("ANTHROPIC_KEY", r"\bsk-ant-[A-Za-z0-9_-]{20,}\b"),
    ("OPENAI_KEY", r"\bsk-[a-zA-Z0-9_-]{20,}"),
    ("AWS_KEY", r"\b(?:AKIA|ABIA|ACCA|ASIA)[0-9A-Z]{16}\b"),
    ("GITHUB_TOKEN", r"\bgh[pousr]_[A-Za-z0-9_]{36,}\b"),
    ("GITHUB_PAT", r"\bgithub_pat_[A-Za-z0-9_]{50,}\b"),
    ("GOOGLE_API_KEY", r"\bAIza[0-9A-Za-z_-]{32,}\b"),
    ("SLACK_TOKEN", r"\bxox[abposr]-[A-Za-z0-9-]{10,}\b"),
    (
        "STRIPE_KEY",
        r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{20,}\b",
    ),
    ("GITLAB_PAT", r"\bglpat-[A-Za-z0-9_-]{20,}\b"),
    ("NPM_TOKEN", r"\bnpm_[A-Za-z0-9]{36}\b"),
    ("HUGGINGFACE_TOKEN", r"\bhf_[A-Za-z0-9]{30,}\b"),
    (
        "SENDGRID_KEY",
        r"\bSG\.[A-Za-z0-9_-]{22}\.[A-Za-z0-9_-]{43}\b",
    ),
    ("AZURE_STORAGE_KEY", r"AccountKey=[A-Za-z0-9+/=]{40,}"),
    ("TELEGRAM_BOT_TOKEN", r"\b\d{8,12}:AA[A-Za-z0-9_-]{30,}\b"),
    (
        "JWT_TOKEN",
        r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b",
    ),
    (
        "DB_CONNECTION_STRING",
        r#"(?i)\b(?:postgres(?:ql)?|mysql|mariadb|mongodb(?:\+srv)?|redis|rediss|amqp)://[^:\s/]*:[^@\s]+@[^\s"'<>]+"#,
    ),
    (
        "PRIVATE_KEY",
        r"-----BEGIN (?:(?:RSA |EC |DSA |OPENSSH |ENCRYPTED )?PRIVATE KEY|PGP PRIVATE KEY BLOCK)-----",
    ),
    (
        "DISCORD_BOT_TOKEN",
        r"\b[MNO][A-Za-z0-9_-]{23,35}\.[A-Za-z0-9_-]{6}\.[A-Za-z0-9_-]{27,45}\b",
    ),
    (
        "DISCORD_WEBHOOK",
        r"https://(?:ptb\.|canary\.)?discord(?:app)?\.com/api/webhooks/\d{17,20}/[A-Za-z0-9_-]{60,}",
    ),
];

fn compiled_builtin_patterns() -> &'static Vec<(&'static str, Regex)> {
    static COMPILED: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    COMPILED.get_or_init(|| {
        BUILTIN_PATTERN_SPECS
            .iter()
            .map(|(name, expr)| (*name, Regex::new(expr).expect("валидный встроенный regex")))
            .collect()
    })
}

fn env_line_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r##"(?m)^[ \t]*(?:export[ \t]+)?[A-Z0-9_]*(?:API_KEY|SECRET|TOKEN|PASSWORD|PASSWD)[A-Z0-9_]*[ \t]*=[ \t]*(?:"([^"\r\n]+)"|'([^'\r\n]+)'|([^\s"'#]+))"##,
        )
        .expect("валидный .env regex")
    })
}

fn is_env_placeholder(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    if lower.len() < 6 {
        return true;
    }
    if lower == "changeme" || lower == "placeholder" || lower == "example" {
        return true;
    }
    if lower.starts_with('<') && lower.ends_with('>') {
        return true;
    }
    if lower.starts_with("${") && lower.ends_with('}') {
        return true;
    }
    if lower.starts_with("your_")
        || lower.starts_with("your-")
        || lower.starts_with("your") && lower.contains("key")
    {
        return true;
    }
    if lower.chars().all(|c| c == 'x' || c == '*' || c == '.') {
        return true;
    }
    false
}

/// Проверяет встроенные регулярные выражения токенов, ключей и вебхуков.
pub fn find_builtin_pattern(text: &str) -> Option<(&'static str, String)> {
    for (name, re) in compiled_builtin_patterns() {
        if let Some(m) = re.find(text) {
            return Some((*name, m.as_str().to_string()));
        }
    }
    None
}

/// Проверяет `.env`-строки с секретными переменными, отсекая очевидные плейсхолдеры.
pub fn find_env_secret(text: &str) -> Option<(&'static str, String)> {
    for caps in env_line_regex().captures_iter(text) {
        let val = caps
            .get(1)
            .or_else(|| caps.get(2))
            .or_else(|| caps.get(3))
            .map(|m| m.as_str())
            .unwrap_or("");
        if !is_env_placeholder(val) {
            let full = caps.get(0).map(|m| m.as_str()).unwrap_or(val);
            return Some(("ENV_SECRET", full.trim().to_string()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join_parts(parts: &[&str]) -> String {
        parts.concat()
    }

    #[test]
    fn detects_builtin_patterns_constructed_dynamically() {
        let openai = join_parts(&["sk-", "projTestToken1234567890abcd"]);
        assert_eq!(
            find_builtin_pattern(&openai).map(|(t, _)| t),
            Some("OPENAI_KEY")
        );

        let anthropic = join_parts(&["sk-ant-", "api03_ABCDEFGHIJKLMNOPQRSTUV"]);
        assert_eq!(
            find_builtin_pattern(&anthropic).map(|(t, _)| t),
            Some("ANTHROPIC_KEY")
        );

        let aws = join_parts(&["AKIA", "IOSFODNN7EXAMPLE"]);
        assert_eq!(find_builtin_pattern(&aws).map(|(t, _)| t), Some("AWS_KEY"));

        let gh = join_parts(&["ghp_", &"A1b2C3".repeat(6)]);
        assert_eq!(
            find_builtin_pattern(&gh).map(|(t, _)| t),
            Some("GITHUB_TOKEN")
        );

        let google = join_parts(&["AIza", "SyA1234567890abcdefghij1234567890"]);
        assert_eq!(
            find_builtin_pattern(&google).map(|(t, _)| t),
            Some("GOOGLE_API_KEY")
        );

        let stripe = join_parts(&["sk_", "live_", "1234567890abcdefghij12"]);
        assert_eq!(
            find_builtin_pattern(&stripe).map(|(t, _)| t),
            Some("STRIPE_KEY")
        );

        let discord_bot = join_parts(&[
            "MTIzNDU2Nzg5MDEyMzQ1Njc4OTAxMjM0",
            ".",
            "GaBcDe",
            ".",
            "AbCdEfGhIjKlMnOpQrStUvWxYz1234567890",
        ]);
        assert_eq!(
            find_builtin_pattern(&discord_bot).map(|(t, _)| t),
            Some("DISCORD_BOT_TOKEN")
        );

        let webhook = join_parts(&[
            "https://discord.com/api/webhooks/",
            "123456789012345678/",
            &"aB1cD2eF3gH4".repeat(5),
        ]);
        assert_eq!(
            find_builtin_pattern(&webhook).map(|(t, _)| t),
            Some("DISCORD_WEBHOOK")
        );

        let db = join_parts(&["postgres://", "admin:SuperPass99", "@localhost:5432/prod"]);
        assert_eq!(
            find_builtin_pattern(&db).map(|(t, _)| t),
            Some("DB_CONNECTION_STRING")
        );
    }

    #[test]
    fn env_secret_skips_placeholders_and_catches_real_values() {
        let placeholder_line = "MY_API_KEY=changeme\nDB_TOKEN=${ENV_TOKEN}\nSECRET_KEY=xxxxxxxx";
        assert!(find_env_secret(placeholder_line).is_none());

        let real_line = join_parts(&["SERVICE_API_TOKEN=", "tok_runtime_99887766"]);
        assert_eq!(
            find_env_secret(&real_line).map(|(t, _)| t),
            Some("ENV_SECRET")
        );

        let quoted_with_spaces = join_parts(&["DB_PASSWORD=\"my secret ", "pass #1\""]);
        assert_eq!(
            find_env_secret(&quoted_with_spaces).map(|(t, _)| t),
            Some("ENV_SECRET")
        );

        let single_quoted_hash = join_parts(&["SERVICE_SECRET='token ", "with #hash'"]);
        assert_eq!(
            find_env_secret(&single_quoted_hash).map(|(t, _)| t),
            Some("ENV_SECRET")
        );

        assert!(find_env_secret("DB_PASSWORD=\"changeme\"").is_none());

        let pgp_header = join_parts(&["-----BEGIN ", "PGP PRIVATE KEY BLOCK", "-----"]);
        assert_eq!(
            find_builtin_pattern(&pgp_header).map(|(t, _)| t),
            Some("PRIVATE_KEY")
        );
    }
}
