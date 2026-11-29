use crate::core::detector::cards::{has_known_card_prefix, luhn_check};
use serde::{Deserialize, Serialize};

/// Тип отслеживаемого реквизита для модуля Anti-Clipper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WalletKind {
    BtcLegacy,
    BtcSegwit,
    Eth,
    Tron,
    Solana,
    CreditCard,
}

impl WalletKind {
    pub fn display_name(self) -> &'static str {
        match self {
            WalletKind::BtcLegacy => "Bitcoin (Legacy/P2SH)",
            WalletKind::BtcSegwit => "Bitcoin (SegWit/Taproot)",
            WalletKind::Eth => "Ethereum / EVM",
            WalletKind::Tron => "TRON (TRC20)",
            WalletKind::Solana => "Solana (SOL)",
            WalletKind::CreditCard => "Банковская карта",
        }
    }
}

fn is_valid_btc_legacy(token: &str) -> bool {
    if !(25..=35).contains(&token.len()) || !(token.starts_with('1') || token.starts_with('3')) {
        return false;
    }
    let Ok(decoded) = bs58::decode(token).with_check(None).into_vec() else {
        return false;
    };
    decoded.len() == 21 && matches!(decoded[0], 0x00 | 0x05)
}

fn is_valid_btc_segwit(token: &str) -> bool {
    if !(14..=90).contains(&token.len()) {
        return false;
    }
    let lower = token.to_ascii_lowercase();
    if !lower.starts_with("bc1") {
        return false;
    }
    let Ok((hrp, _version, _program)) = bech32::segwit::decode(&lower) else {
        return false;
    };
    hrp.as_str().eq_ignore_ascii_case("bc")
}

fn is_valid_eth(token: &str) -> bool {
    if token.len() != 42 {
        return false;
    }
    let Some(hex_part) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    else {
        return false;
    };
    hex_part.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_tron(token: &str) -> bool {
    if !(33..=35).contains(&token.len()) || !token.starts_with('T') {
        return false;
    }
    let Ok(decoded) = bs58::decode(token).with_check(Some(0x41)).into_vec() else {
        return false;
    };
    decoded.len() == 21
}

fn is_valid_solana(token: &str) -> bool {
    if !(32..=44).contains(&token.len()) {
        return false;
    }
    // Исключаем пересечения с BTC Legacy и TRON, если вдруг совпала длина Base58.
    if is_valid_btc_legacy(token) || is_valid_tron(token) {
        return false;
    }
    let Ok(decoded) = bs58::decode(token).into_vec() else {
        return false;
    };
    decoded.len() == 32
}

fn is_valid_single_card(trimmed: &str) -> bool {
    if trimmed.is_empty()
        || trimmed.len() > 32
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
    {
        return false;
    }
    let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
    has_known_card_prefix(&digits) && luhn_check(&digits)
}

/// Классифицирует одиночный токен (после `trim`) как криптоадрес или номер карты.
pub fn classify_target(text: &str) -> Option<(WalletKind, String)> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.len() <= 90 && !trimmed.contains(char::is_whitespace) {
        if is_valid_btc_legacy(trimmed) {
            return Some((WalletKind::BtcLegacy, trimmed.to_string()));
        }
        if is_valid_btc_segwit(trimmed) {
            return Some((WalletKind::BtcSegwit, trimmed.to_string()));
        }
        if is_valid_eth(trimmed) {
            return Some((WalletKind::Eth, trimmed.to_string()));
        }
        if is_valid_tron(trimmed) {
            return Some((WalletKind::Tron, trimmed.to_string()));
        }
        if is_valid_solana(trimmed) {
            return Some((WalletKind::Solana, trimmed.to_string()));
        }
    }

    if is_valid_single_card(trimmed) {
        return Some((WalletKind::CreditCard, trimmed.to_string()));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::detector::cards::tests::make_luhn_card;

    fn make_base58check(version: u8, payload20: [u8; 20]) -> String {
        let mut raw = Vec::with_capacity(21);
        raw.push(version);
        raw.extend_from_slice(&payload20);
        bs58::encode(raw).with_check().into_string()
    }

    #[test]
    fn validates_btc_eth_tron_sol_and_cards_constructed_dynamically() {
        let btc_p2pkh = make_base58check(0x00, [0x11; 20]);
        assert_eq!(
            classify_target(&btc_p2pkh).map(|(k, _)| k),
            Some(WalletKind::BtcLegacy)
        );

        let btc_p2sh = make_base58check(0x05, [0x22; 20]);
        assert_eq!(
            classify_target(&btc_p2sh).map(|(k, _)| k),
            Some(WalletKind::BtcLegacy)
        );

        let segwit_v0 = bech32::segwit::encode_v0(bech32::hrp::BC, &[0x75; 20]).unwrap();
        assert_eq!(
            classify_target(&segwit_v0).map(|(k, _)| k),
            Some(WalletKind::BtcSegwit)
        );

        let taproot_v1 = bech32::segwit::encode_v1(bech32::hrp::BC, &[0x42; 32]).unwrap();
        assert_eq!(
            classify_target(&taproot_v1).map(|(k, _)| k),
            Some(WalletKind::BtcSegwit)
        );

        let eth = format!("0x{}", "a1b2c3d4".repeat(5));
        assert_eq!(classify_target(&eth).map(|(k, _)| k), Some(WalletKind::Eth));

        let tron = make_base58check(0x41, [0x33; 20]);
        assert_eq!(
            classify_target(&tron).map(|(k, _)| k),
            Some(WalletKind::Tron)
        );

        let sol = bs58::encode([0x55; 32]).into_string();
        assert_eq!(
            classify_target(&sol).map(|(k, _)| k),
            Some(WalletKind::Solana)
        );

        let card = make_luhn_card("411111", 16);
        assert_eq!(
            classify_target(&card).map(|(k, _)| k),
            Some(WalletKind::CreditCard)
        );
    }

    #[test]
    fn rejects_multiword_or_invalid_addresses() {
        let eth = format!("0x{}", "a1b2c3d4".repeat(5));
        assert!(classify_target(&format!("Send to {eth}")).is_none());
        assert!(classify_target("bc1invalidchecksum123456").is_none());
        assert!(classify_target("not_a_wallet").is_none());

        let huge_btc = format!("1{}", "A".repeat(10_000));
        let huge_tron = format!("T{}", "A".repeat(10_000));
        assert!(classify_target(&huge_btc).is_none());
        assert!(classify_target(&huge_tron).is_none());
    }
}
