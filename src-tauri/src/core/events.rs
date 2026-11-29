use crate::core::anti_clipper::SubstitutionAlert;
use crate::core::audit::AuditUiEvent;
use crate::core::paths::StorageMode;
use crate::core::settings::ShieldSettings;
use serde::{Deserialize, Serialize};

/// Информация о хранилище и режиме работы приложения.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfoDto {
    pub mode: StorageMode,
    pub data_dir: String,
    pub settings_path: String,
    pub log_path: String,
}

/// Текущее состояние таймера и паузы для UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectionDto {
    pub snoozed: bool,
    pub snooze_until_ms: Option<u64>,
    pub snooze_remaining_sec: u32,
    pub timer_armed: bool,
    pub timer_remaining_sec: u32,
    pub timer_total_sec: u32,
}

/// Состояние регистрации глобального хоткея паники.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatusDto {
    pub accelerator: String,
    pub registered: bool,
    pub error: Option<String>,
}

/// Полный снимок состояния, запрашиваемый фронтендом через `get_full_state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FullStateSnapshot {
    pub version: String,
    pub config: ShieldSettings,
    pub storage: StorageInfoDto,
    pub protection: ProtectionDto,
    pub active_alert: Option<SubstitutionAlert>,
    pub recent_events: Vec<AuditUiEvent>,
    pub hotkey: HotkeyStatusDto,
    pub autostart: bool,
}

/// Полезная нагрузка события `timer-tick`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerTickEvent {
    pub snoozed: bool,
    pub snooze_remaining_sec: u32,
    pub timer_armed: bool,
    pub timer_remaining_sec: u32,
    pub timer_total_sec: u32,
}

/// Полезная нагрузка события `state-changed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateChangedEvent {
    pub config: ShieldSettings,
    pub protection: ProtectionDto,
    pub active_alert: Option<SubstitutionAlert>,
    pub hotkey: HotkeyStatusDto,
    pub autostart: bool,
}

/// Информация о запущенном процессе Windows для выбора политики.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningProcessInfo {
    pub exe: String,
    pub pid: u32,
}

/// Результат проверки регулярного выражения.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegexValidationResult {
    pub valid: bool,
    pub error: Option<String>,
}

/// Сценарий тест-песочницы во вкладке 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxScenario {
    DirtyUrl,
    ZeroWidth,
    SyntheticSecret,
    CardAndSeed,
    Bip39Seed,
}

/// Результат запуска теста из песочницы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxRunResult {
    pub title: String,
    pub details: String,
    pub cleaned_or_detected: String,
}
