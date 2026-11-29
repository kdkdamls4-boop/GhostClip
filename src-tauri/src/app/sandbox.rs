use crate::core::events::{SandboxRunResult, SandboxScenario};
use crate::platform::clipboard::{write_text_open_null_private, write_text_private};
use std::thread;
use std::time::Duration;

fn build_synthetic_url() -> String {
    [
        "https://example.org/watch?v=demo123",
        "&utm_source=sandbox",
        "&fbclid=test99",
        "&si=track",
    ]
    .concat()
}

fn build_synthetic_zero_width() -> String {
    format!("Safe{}Text{}Check", '\u{200b}', '\u{feff}')
}

fn build_synthetic_secret() -> String {
    let key_part = ["DEMO", "998877", "LOCAL", "ONLY"].join("_");
    ["GHOSTCLIP_TEST_API_KEY=", &key_part].concat()
}

fn build_synthetic_luhn_card() -> String {
    let mut digits = vec![4u32, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let mut sum = 0u32;
    for (idx, d) in digits.iter().rev().enumerate() {
        if idx % 2 == 0 {
            let dbl = d * 2;
            sum += if dbl > 9 { dbl - 9 } else { dbl };
        } else {
            sum += d;
        }
    }
    let check = (10 - (sum % 10)) % 10;
    digits.push(check);
    digits.into_iter().map(|d| d.to_string()).collect()
}

fn build_synthetic_eth(seed_char: char) -> String {
    format!(
        "0x{}",
        std::iter::repeat_n(seed_char, 40).collect::<String>()
    )
}

fn build_synthetic_bip39() -> String {
    let words = bip39::Language::English.word_list();
    words[..12].join(" ")
}

/// Запускает безопасный тест защитного конвейера (данные синтезируются в рантайме, флаги приватные).
pub fn run_sandbox_scenario(scenario: SandboxScenario) -> Result<SandboxRunResult, String> {
    match scenario {
        SandboxScenario::DirtyUrl => {
            let payload = build_synthetic_url();
            write_text_private(&payload)?;
            Ok(SandboxRunResult {
                title: "Тест чистки URL".to_string(),
                details: "Ссылка с utm_source, fbclid и si записана в буфер с приватными флагами."
                    .to_string(),
                cleaned_or_detected: "Ожидайте очистку до https://example.org/watch?v=demo123"
                    .to_string(),
            })
        }
        SandboxScenario::ZeroWidth => {
            let payload = build_synthetic_zero_width();
            write_text_private(&payload)?;
            Ok(SandboxRunResult {
                title: "Тест Zero-Width".to_string(),
                details: "Строка со скрытыми символами U+200B и U+FEFF отправлена в буфер."
                    .to_string(),
                cleaned_or_detected: "Невидимые символы должны быть удалены конвейером".to_string(),
            })
        }
        SandboxScenario::SyntheticSecret => {
            let payload = build_synthetic_secret();
            write_text_private(&payload)?;
            Ok(SandboxRunResult {
                title: "Тест детектора .env".to_string(),
                details: "Синтетическая строка переменной окружения записана в буфер.".to_string(),
                cleaned_or_detected: "Детектор должен взвести таймер самоуничтожения".to_string(),
            })
        }
        SandboxScenario::CardAndSeed => {
            let card = build_synthetic_luhn_card();
            write_text_private(&card)?;
            Ok(SandboxRunResult {
                title: "Тест карты (IIN + Луна)".to_string(),
                details: "Синтетический тестовый номер Visa записан в буфер обмена.".to_string(),
                cleaned_or_detected: "Карта распознана, маска записана в журнал".to_string(),
            })
        }
        SandboxScenario::Bip39Seed => {
            let phrase = build_synthetic_bip39();
            write_text_private(&phrase)?;
            Ok(SandboxRunResult {
                title: "Тест сид-фразы BIP-39".to_string(),
                details:
                    "Синтетическая 12-словная фраза из словаря BIP-39 записана в буфер с приватными флагами."
                        .to_string(),
                cleaned_or_detected: "Детектор распознает BIP39_SEED и запустит таймер"
                    .to_string(),
            })
        }
    }
}

/// Симуляция атаки Anti-Clipper: пишет `A` и через ~300мс подменяет на `B` через `OpenClipboard(NULL)`
/// в обход регистрации собственных sequence numbers, чтобы сработал реальный конвейер перехвата.
pub fn simulate_clipper_attack() -> Result<(), String> {
    let original_a = build_synthetic_eth('a');
    let spoofed_b = build_synthetic_eth('b');

    write_text_private(&original_a)?;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(320));
        if let Err(err) = write_text_open_null_private(&spoofed_b) {
            eprintln!("GhostClip sandbox clipper simulation write error: {err}");
        }
    });
    Ok(())
}
