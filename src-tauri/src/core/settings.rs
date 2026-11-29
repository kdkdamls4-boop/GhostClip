use crate::core::atomic_file::write_atomic;
use crate::core::detector::validate_custom_regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const MIN_TIMER_SECONDS: u32 = 5;
pub const MAX_TIMER_SECONDS: u32 = 3600;
pub const DEFAULT_TIMER_SECONDS: u32 = 45;
pub const DEFAULT_PANIC_HOTKEY: &str = "Ctrl+Shift+X";
pub const MAX_CUSTOM_RULES: usize = 50;
pub const MAX_CUSTOM_PATTERN_LEN: usize = 512;

/// Проверяет базовый синтаксис глобального ускорителя вида `Ctrl+Shift+X`.
pub fn is_valid_hotkey_syntax(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed.chars().any(char::is_control)
        || trimmed.contains(' ')
    {
        return false;
    }
    let parts: Vec<&str> = trimmed.split('+').collect();
    if parts.len() < 2 || parts.iter().any(|p| p.is_empty() || !p.is_ascii()) {
        return false;
    }
    let is_modifier = |part: &str| {
        matches!(
            part.to_ascii_lowercase().as_str(),
            "ctrl"
                | "control"
                | "alt"
                | "shift"
                | "super"
                | "meta"
                | "cmd"
                | "command"
                | "cmdorctrl"
                | "commandorcontrol"
        )
    };
    let (mods, key) = (&parts[..parts.len() - 1], parts[parts.len() - 1]);
    mods.iter().all(|m| is_modifier(m))
        && !is_modifier(key)
        && key.chars().all(|c| c.is_ascii_alphanumeric())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TriState {
    #[default]
    Inherit,
    Enabled,
    Disabled,
}

/// Политика таймера самоуничтожения для конкретного приложения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", content = "seconds", rename_all = "camelCase")]
pub enum TimerPolicy {
    #[default]
    Inherit,
    Disabled,
    Custom(u32),
}

/// Индивидуальная политика защиты для процесса `.exe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPolicy {
    pub exe: String,
    #[serde(default)]
    pub ignore: bool,
    #[serde(default)]
    pub clean_urls: TriState,
    #[serde(default)]
    pub anti_clipper: TriState,
    #[serde(default)]
    pub secret_timer: TimerPolicy,
}

/// Пользовательское правило regex-детектора секретов.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomRule {
    pub id: String,
    pub name: String,
    pub pattern: String,
    pub enabled: bool,
}

/// Идентификаторы девяти булевых модулей настроек.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKey {
    CleanUrls,
    CleanZeroWidth,
    DetectSecrets,
    AutoShredTimer,
    ShredWinV,
    AntiClipper,
    WipeOnLockSleep,
    AuditLogging,
    OpenWindowOnClipperAlert,
}

/// Полная конфигурация GhostClip Shield (`ghostclip_settings.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShieldSettings {
    pub schema_version: u32,
    pub clean_urls: bool,
    pub clean_zero_width: bool,
    pub detect_secrets: bool,
    pub auto_shred_timer: bool,
    pub shred_win_v: bool,
    pub anti_clipper: bool,
    pub wipe_on_lock_sleep: bool,
    pub audit_logging: bool,
    pub open_window_on_clipper_alert: bool,
    pub timer_seconds: u32,
    pub panic_hotkey: String,
    pub app_policies: Vec<AppPolicy>,
    pub custom_rules: Vec<CustomRule>,
}

impl Default for ShieldSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            clean_urls: true,
            clean_zero_width: true,
            detect_secrets: true,
            auto_shred_timer: true,
            shred_win_v: true,
            anti_clipper: true,
            wipe_on_lock_sleep: true,
            audit_logging: true,
            open_window_on_clipper_alert: true,
            timer_seconds: DEFAULT_TIMER_SECONDS,
            panic_hotkey: DEFAULT_PANIC_HOTKEY.to_string(),
            app_policies: default_seed_policies(),
            custom_rules: Vec::new(),
        }
    }
}

/// Стартовые политики приложений при первом создании конфигурации.
pub fn default_seed_policies() -> Vec<AppPolicy> {
    let password_managers = [
        "keepass.exe",
        "keepassxc.exe",
        "bitwarden.exe",
        "1password.exe",
    ];
    let mut policies: Vec<AppPolicy> = password_managers
        .into_iter()
        .map(|exe| AppPolicy {
            exe: exe.to_string(),
            ignore: false,
            clean_urls: TriState::Disabled,
            anti_clipper: TriState::Inherit,
            secret_timer: TimerPolicy::Inherit,
        })
        .collect();

    policies.push(AppPolicy {
        exe: "telegram.exe".to_string(),
        ignore: false,
        clean_urls: TriState::Inherit,
        anti_clipper: TriState::Inherit,
        secret_timer: TimerPolicy::Inherit,
    });
    policies
}

/// Нормализует имя процесса к нижнему регистру базового файла без кавычек и путей.
pub fn normalize_exe_name(raw: &str) -> String {
    let stripped = raw.trim().trim_matches('"').trim_matches('\'').trim();
    if stripped.is_empty() {
        return String::new();
    }
    let file_part = stripped.rsplit(['\\', '/']).next().unwrap_or(stripped);
    file_part.trim().to_ascii_lowercase()
}

fn sanitize_timer_policy(policy: TimerPolicy) -> TimerPolicy {
    match policy {
        TimerPolicy::Custom(sec) => {
            TimerPolicy::Custom(sec.clamp(MIN_TIMER_SECONDS, MAX_TIMER_SECONDS))
        }
        other => other,
    }
}

impl ShieldSettings {
    /// Переключает один из девяти булевых тумблеров и возвращает новое значение.
    pub fn toggle_option(&mut self, key: OptionKey) -> bool {
        let target = match key {
            OptionKey::CleanUrls => &mut self.clean_urls,
            OptionKey::CleanZeroWidth => &mut self.clean_zero_width,
            OptionKey::DetectSecrets => &mut self.detect_secrets,
            OptionKey::AutoShredTimer => &mut self.auto_shred_timer,
            OptionKey::ShredWinV => &mut self.shred_win_v,
            OptionKey::AntiClipper => &mut self.anti_clipper,
            OptionKey::WipeOnLockSleep => &mut self.wipe_on_lock_sleep,
            OptionKey::AuditLogging => &mut self.audit_logging,
            OptionKey::OpenWindowOnClipperAlert => &mut self.open_window_on_clipper_alert,
        };
        *target = !*target;
        *target
    }

    /// Проверяет и сохраняет новое время таймера в секундах (`5..=3600`).
    pub fn set_timer_seconds(&mut self, seconds: u32) -> Result<u32, String> {
        if !(MIN_TIMER_SECONDS..=MAX_TIMER_SECONDS).contains(&seconds) {
            return Err(format!(
                "Допустимый диапазон таймера: {MIN_TIMER_SECONDS}..{MAX_TIMER_SECONDS} сек."
            ));
        }
        self.timer_seconds = seconds;
        Ok(self.timer_seconds)
    }

    /// Добавляет или обновляет политику приложения с нормализацией имени `.exe`.
    pub fn upsert_app_policy(&mut self, mut policy: AppPolicy) -> Result<(), String> {
        policy.exe = normalize_exe_name(&policy.exe);
        if policy.exe.is_empty() || policy.exe == "unknown" {
            return Err("Укажите корректное имя процесса .exe".to_string());
        }
        policy.secret_timer = sanitize_timer_policy(policy.secret_timer);

        if let Some(existing) = self
            .app_policies
            .iter_mut()
            .find(|item| item.exe == policy.exe)
        {
            *existing = policy;
        } else {
            self.app_policies.push(policy);
        }
        Ok(())
    }

    /// Удаляет политику процесса `.exe`, возвращая `true`, если запись существовала.
    pub fn remove_app_policy(&mut self, exe: &str) -> bool {
        let normalized = normalize_exe_name(exe);
        let before = self.app_policies.len();
        self.app_policies.retain(|item| item.exe != normalized);
        self.app_policies.len() != before
    }

    /// Добавляет или обновляет пользовательское regex-правило с проверкой лимитов.
    pub fn upsert_custom_rule(&mut self, mut rule: CustomRule) -> Result<(), String> {
        rule.id = rule.id.trim().to_string();
        rule.name = rule.name.trim().to_string();
        if rule.id.is_empty() {
            rule.id = uuid::Uuid::new_v4().to_string();
        }
        if rule.name.is_empty() {
            return Err("Название правила не может быть пустым".to_string());
        }
        validate_custom_regex(&rule.pattern)?;

        if let Some(existing) = self.custom_rules.iter_mut().find(|r| r.id == rule.id) {
            *existing = rule;
            return Ok(());
        }

        if self.custom_rules.len() >= MAX_CUSTOM_RULES {
            return Err(format!(
                "Достигнут лимит пользовательских правил ({MAX_CUSTOM_RULES})"
            ));
        }
        self.custom_rules.push(rule);
        Ok(())
    }

    /// Удаляет пользовательское правило по `id`.
    pub fn remove_custom_rule(&mut self, id: &str) -> bool {
        let before = self.custom_rules.len();
        self.custom_rules.retain(|rule| rule.id != id);
        self.custom_rules.len() != before
    }

    /// Безопасно парсит JSON, сбрасывая повреждённые поля в значения по умолчанию.
    pub fn from_json_str(raw: &str) -> Self {
        let mut settings = Self::default();
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
            return settings;
        };

        let read_bool = |key: &str, default_val: bool| -> bool {
            map.get(key).and_then(Value::as_bool).unwrap_or(default_val)
        };

        settings.clean_urls = read_bool("cleanUrls", settings.clean_urls);
        settings.clean_zero_width = read_bool("cleanZeroWidth", settings.clean_zero_width);
        settings.detect_secrets = read_bool("detectSecrets", settings.detect_secrets);
        settings.auto_shred_timer = read_bool("autoShredTimer", settings.auto_shred_timer);
        settings.shred_win_v = read_bool("shredWinV", settings.shred_win_v);
        settings.anti_clipper = read_bool("antiClipper", settings.anti_clipper);
        settings.wipe_on_lock_sleep = read_bool("wipeOnLockSleep", settings.wipe_on_lock_sleep);
        settings.audit_logging = read_bool("auditLogging", settings.audit_logging);
        settings.open_window_on_clipper_alert = read_bool(
            "openWindowOnClipperAlert",
            settings.open_window_on_clipper_alert,
        );

        if let Some(sec) = map.get("timerSeconds").and_then(Value::as_u64) {
            if let Ok(sec_u32) = u32::try_from(sec) {
                if (MIN_TIMER_SECONDS..=MAX_TIMER_SECONDS).contains(&sec_u32) {
                    settings.timer_seconds = sec_u32;
                }
            }
        }

        if let Some(hotkey) = map.get("panicHotkey").and_then(Value::as_str) {
            let trimmed = hotkey.trim();
            if is_valid_hotkey_syntax(trimmed) {
                settings.panic_hotkey = trimmed.to_string();
            }
        }

        if let Some(Value::Array(raw_policies)) = map.get("appPolicies") {
            let mut parsed = Vec::new();
            for item in raw_policies {
                if let Ok(mut policy) = serde_json::from_value::<AppPolicy>(item.clone()) {
                    policy.exe = normalize_exe_name(&policy.exe);
                    if policy.exe.is_empty() || policy.exe == "unknown" {
                        continue;
                    }
                    policy.secret_timer = sanitize_timer_policy(policy.secret_timer);
                    if !parsed.iter().any(|p: &AppPolicy| p.exe == policy.exe) {
                        parsed.push(policy);
                    }
                }
            }
            settings.app_policies = parsed;
        }

        if let Some(Value::Array(raw_rules)) = map.get("customRules") {
            let mut parsed = Vec::new();
            for item in raw_rules {
                if parsed.len() >= MAX_CUSTOM_RULES {
                    break;
                }
                if let Ok(mut rule) = serde_json::from_value::<CustomRule>(item.clone()) {
                    rule.id = rule.id.trim().to_string();
                    rule.name = rule.name.trim().to_string();
                    if !rule.id.is_empty()
                        && !rule.name.is_empty()
                        && validate_custom_regex(&rule.pattern).is_ok()
                        && !parsed.iter().any(|r: &CustomRule| r.id == rule.id)
                    {
                        parsed.push(rule);
                    }
                }
            }
            settings.custom_rules = parsed;
        }

        settings.schema_version = CURRENT_SCHEMA_VERSION;
        settings
    }

    /// Загружает конфиг с диска с сохранением признака ошибки чтения существующего файла;
    /// если файла ещё нет — создаёт его со стартовыми значениями.
    pub fn load_or_create_checked(path: &Path) -> (Self, Option<String>) {
        if path.exists() {
            match std::fs::read_to_string(path) {
                Ok(content) => return (Self::from_json_str(&content), None),
                Err(err) => {
                    return (
                        Self::default(),
                        Some(format!(
                            "Не удалось прочитать существующий файл настроек ({err}); сохранение заблокировано для защиты конфигурации"
                        )),
                    );
                }
            }
        }
        let defaults = Self::default();
        let _ = defaults.save(path);
        (defaults, None)
    }

    /// Загружает конфиг с диска; если файла нет — создаёт его со стартовыми значениями.
    pub fn load_or_create(path: &Path) -> Self {
        Self::load_or_create_checked(path).0
    }

    /// Атомарно сохраняет настройки на диск.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        write_atomic(path, json.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn default_seeds_contain_password_managers_and_telegram() {
        let defaults = ShieldSettings::default();
        assert_eq!(defaults.timer_seconds, 45);
        assert_eq!(defaults.panic_hotkey, "Ctrl+Shift+X");
        assert!(defaults.open_window_on_clipper_alert);

        let keepass = defaults
            .app_policies
            .iter()
            .find(|p| p.exe == "keepassxc.exe")
            .unwrap();
        assert_eq!(keepass.clean_urls, TriState::Disabled);
        assert_eq!(keepass.anti_clipper, TriState::Inherit);

        let telegram = defaults
            .app_policies
            .iter()
            .find(|p| p.exe == "telegram.exe")
            .unwrap();
        assert_eq!(telegram.clean_urls, TriState::Inherit);
    }

    #[test]
    fn corrupt_fields_fall_back_to_safe_defaults() {
        let raw = r#"{
            "cleanUrls": "not_a_bool",
            "timerSeconds": 999999,
            "panicHotkey": "",
            "antiClipper": false,
            "appPolicies": [
                {"exe": "C:\\Program Files\\App\\Code.EXE", "ignore": false, "cleanUrls": "disabled"},
                {"exe": "   ", "ignore": true}
            ]
        }"#;

        let parsed = ShieldSettings::from_json_str(raw);
        assert!(parsed.clean_urls);
        assert_eq!(parsed.timer_seconds, 45);
        assert_eq!(parsed.panic_hotkey, "Ctrl+Shift+X");
        assert!(!parsed.anti_clipper);
        assert_eq!(parsed.app_policies.len(), 1);
        assert_eq!(parsed.app_policies[0].exe, "code.exe");
    }

    #[test]
    fn load_or_create_initializes_and_persists_settings() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("ghostclip_settings.json");
        assert!(!file_path.exists());

        let mut loaded = ShieldSettings::load_or_create(&file_path);
        assert!(file_path.exists());
        loaded.set_timer_seconds(120).unwrap();
        loaded.save(&file_path).unwrap();

        let reloaded = ShieldSettings::load_or_create(&file_path);
        assert_eq!(reloaded.timer_seconds, 120);
    }

    #[test]
    fn invalid_panic_hotkey_resets_to_default_while_valid_is_preserved() {
        for bad in ["NotAKey", "Ctrl+", "", "   ", "Ctrl+Shift+Bad Key"] {
            let raw = format!(r#"{{"panicHotkey": "{bad}"}}"#);
            let parsed = ShieldSettings::from_json_str(&raw);
            assert_eq!(parsed.panic_hotkey, DEFAULT_PANIC_HOTKEY);
        }

        let valid = ShieldSettings::from_json_str(r#"{"panicHotkey": "Ctrl+Alt+P"}"#);
        assert_eq!(valid.panic_hotkey, "Ctrl+Alt+P");
    }
}
