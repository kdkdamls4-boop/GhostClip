use crate::core::atomic_file::write_atomic;
use crate::core::detector::{detect_secret, mask_secret};
use crate::core::settings::CustomRule;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

pub const MAX_LOG_BYTES: u64 = 1_048_576;
pub const AUDIT_UI_RING_CAP: usize = 500;
pub const AUDIT_UI_INITIAL_CAP: usize = 200;

const AUDIT_STATUS_LABELS: &[&str] = &[
    "[БУФЕР_ОЧИЩЕН]",
    "[ПАНИКА]",
    "[СЕКРЕТ_ЗАТЕРТ]",
    "[ПРОПУЩЕНО]",
    "[ЭКРАН_ЗАБЛОКИРОВАН]",
    "[СОН]",
];

/// Категория события для фильтрации в журнале UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EventCategory {
    Clipper,
    Secret,
    Clean,
    System,
}

/// Запись ленты событий для отправки в интерфейс (не содержит открытого текста или сырых секретов).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditUiEvent {
    pub id: u64,
    pub timestamp: String,
    pub event_type: String,
    pub category: EventCategory,
    pub app_name: String,
    pub safe_data: String,
    pub details: String,
}

/// Форматирует безопасное представление содержимого буфера: маскирует секреты, скрывает обычный текст.
pub fn format_safe_snippet(text: &str, custom_rules: &[CustomRule]) -> String {
    if let Some(det) = detect_secret(text, custom_rules) {
        return format!("{} [{}]", mask_secret(&det.value), det.secret_type);
    }

    let trimmed = text.trim();
    if AUDIT_STATUS_LABELS.contains(&trimmed) {
        return trimmed.to_string();
    }

    format!("[текст, {} симв.]", text.chars().count())
}

/// Кольцевой буфер UI-событий и ротируемая запись в `clipboard_access.log`.
pub struct AuditLog {
    next_id: u64,
    events: VecDeque<AuditUiEvent>,
}

impl Default for AuditLog {
    fn default() -> Self {
        Self::new()
    }
}

impl AuditLog {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            events: VecDeque::with_capacity(AUDIT_UI_RING_CAP),
        }
    }

    /// Фиксирует событие в UI-кольце и (если включён `write_to_disk`) в ротируемый файл журнала.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        log_path: &Path,
        write_to_disk: bool,
        event_type: &str,
        category: EventCategory,
        app_name: &str,
        safe_data: String,
        details: impl Into<String>,
    ) -> AuditUiEvent {
        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let details = details.into();
        let app_clean = if app_name.trim().is_empty() {
            "Unknown".to_string()
        } else {
            app_name.to_string()
        };

        let event = AuditUiEvent {
            id: self.next_id,
            timestamp: timestamp.clone(),
            event_type: event_type.to_string(),
            category,
            app_name: app_clean.clone(),
            safe_data: safe_data.clone(),
            details: details.clone(),
        };
        self.next_id += 1;

        if self.events.len() >= AUDIT_UI_RING_CAP {
            self.events.pop_back();
        }
        self.events.push_front(event.clone());

        if write_to_disk {
            let mut line =
                format!("[{timestamp}] [{event_type}] [APP: {app_clean}] [DATA: {safe_data}]");
            if !details.is_empty() {
                line.push_str(&format!(" ({details})"));
            }
            let _ = append_rotated_line(log_path, &line, MAX_LOG_BYTES);
        }

        event
    }

    /// Возвращает последние `limit` событий (новые первые).
    pub fn recent(&self, limit: usize) -> Vec<AuditUiEvent> {
        self.events.iter().take(limit).cloned().collect()
    }

    /// Очищает ленту событий в памяти (сам файл `clipboard_access.log` остаётся на диске).
    pub fn clear_ui_ring(&mut self) {
        self.events.clear();
    }
}

/// Дописывает строку в лог-файл с ротацией в `.1` при достижении `max_bytes`.
pub fn append_rotated_line(log_path: &Path, line: &str, max_bytes: u64) -> std::io::Result<()> {
    if let Some(parent) = log_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    if let Ok(meta) = fs::metadata(log_path) {
        if meta.len() >= max_bytes {
            let rotated_name = format!(
                "{}.1",
                log_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("clipboard_access.log")
            );
            let rotated_path = log_path.with_file_name(rotated_name);
            let existing_bytes = fs::read(log_path)?;
            write_atomic(&rotated_path, &existing_bytes)?;
            fs::remove_file(log_path)?;
        }
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    writeln!(file, "{line}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn plain_text_is_never_logged_verbatim() {
        let safe = format_safe_snippet("конфиденциальная заметка", &[]);
        assert_eq!(safe, "[текст, 24 симв.]");
        assert!(!safe.contains("заметка"));
    }

    #[test]
    fn status_labels_and_secrets_formatted_properly() {
        assert_eq!(format_safe_snippet("[ПАНИКА]", &[]), "[ПАНИКА]");

        let fake_tok = ["sk-", "projTestSecretToken99887766"].concat();
        let safe = format_safe_snippet(&fake_tok, &[]);
        assert!(safe.contains("•••"));
        assert!(safe.contains("[OPENAI_KEY]"));
        assert!(!safe.contains("TestSecretToken"));
    }

    #[test]
    fn audit_log_rotates_at_threshold() {
        let dir = tempdir().unwrap();
        let log_path = dir.path().join("clipboard_access.log");
        let rotated_path = dir.path().join("clipboard_access.log.1");

        fs::write(&log_path, vec![b'x'; 200]).unwrap();
        append_rotated_line(&log_path, "new line", 100).unwrap();

        assert!(rotated_path.exists());
        assert_eq!(fs::metadata(&rotated_path).unwrap().len(), 200);
        assert!(fs::read_to_string(&log_path).unwrap().contains("new line"));
    }

    #[test]
    fn audit_log_preserves_current_file_when_backup_fails() {
        let dir = tempdir().unwrap();
        let log_path = dir.path().join("clipboard_access.log");
        let rotated_dir = dir.path().join("clipboard_access.log.1");
        fs::create_dir(&rotated_dir).unwrap();
        fs::write(&log_path, vec![b'x'; 200]).unwrap();

        let res = append_rotated_line(&log_path, "new line", 100);
        assert!(res.is_err());
        assert_eq!(fs::metadata(&log_path).unwrap().len(), 200);
    }
}
