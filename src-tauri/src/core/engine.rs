use crate::core::anti_clipper::{
    AntiClipperState, ClipboardSnapshot, ClipperDecision, SubstitutionAlert,
};
use crate::core::audit::{
    format_safe_snippet, AuditLog, AuditUiEvent, EventCategory, AUDIT_UI_INITIAL_CAP,
};
use crate::core::cleaner::{sanitize_text, strip_zero_width};
use crate::core::detector::{detect_secret, mask_secret};
use crate::core::events::{
    FullStateSnapshot, HotkeyStatusDto, ProtectionDto, StateChangedEvent, StorageInfoDto,
    TimerTickEvent,
};
use crate::core::paths::StoragePaths;
use crate::core::policies::resolve_effective_policy;
use crate::core::protection::{ProtectionState, TrayVisualState};
use crate::core::settings::{AppPolicy, CustomRule, OptionKey, ShieldSettings};
use chrono::Local;
use std::collections::VecDeque;
use std::time::Instant;

const OWN_SEQUENCE_RING_CAP: usize = 16;
const MAX_TIMER_WIPE_RETRIES: u8 = 3;
const MAX_CLIPPER_WIPE_RETRIES: u8 = 5;
const MAX_WIN_V_CLEAR_RETRIES: u8 = 5;
const MAX_LOCK_WIPE_RETRIES: u8 = 5;

/// Абстракция операций над буфером обмена для независимого тестирования `CoreEngine`.
pub trait ClipboardBackend: Send + Sync {
    fn current_sequence(&self) -> u32;
    fn write_private(&self, text: &str, expected_seq: Option<u32>) -> Result<Option<u32>, String>;
    fn shred_private(&self, expected_seq: Option<u32>) -> Result<Option<Vec<u32>>, String>;
    fn clear_win_v_history(&self) -> Result<(), String>;
}

/// Побочные эффекты, которые оболочка Tauri должна доставить в UI и ОС после вызова ядра.
#[derive(Debug, Clone)]
pub struct PipelineSideEffects {
    pub events_emitted: Vec<AuditUiEvent>,
    pub clipper_alert: Option<SubstitutionAlert>,
    pub send_system_alert_notification: bool,
    pub open_window_on_alert: bool,
    pub protection: ProtectionDto,
    pub tray_state: TrayVisualState,
    pub state_changed: bool,
    pub wipe_error: Option<String>,
}

/// Результат ежесекундного тика планировщика.
#[derive(Debug, Clone)]
pub struct TickOutcome {
    pub emit_tick: Option<TimerTickEvent>,
    pub expired_events: Vec<AuditUiEvent>,
    pub tray_changed: bool,
    pub tray_state: TrayVisualState,
    pub state_changed: bool,
}

/// Ключ дедупликации: не глушит новый `sequence_number` или смену контекста/паузы.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LastSeenEvent {
    sequence_number: u32,
    text_len: usize,
    text_hash: u64,
    foreground_exe: String,
    snoozed: bool,
}

fn fingerprint_text(text: &str) -> (usize, u64) {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in text.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    (text.len(), hash)
}

/// Чистое состояние ядра GhostClip Shield.
pub struct CoreEngine {
    pub paths: StoragePaths,
    pub settings: ShieldSettings,
    pub protection: ProtectionState,
    pub anti_clipper: AntiClipperState,
    pub audit: AuditLog,
    settings_load_error: Option<String>,
    last_own_sequences: VecDeque<u32>,
    last_seen_event: Option<LastSeenEvent>,
    armed_timer_seq: Option<u32>,
    timer_wipe_failures: u8,
    pending_clipper_wipe: Option<(u32, u8)>,
    pending_lock_wipe: Option<(u32, bool, u8)>,
    pending_win_v_clear_retries: Option<u8>,
    last_tray_state: TrayVisualState,
}

impl CoreEngine {
    /// Загружает или инициализирует настройки и собирает ядро.
    pub fn new(paths: StoragePaths) -> Self {
        let (settings, settings_load_error) =
            ShieldSettings::load_or_create_checked(&paths.settings_path);
        Self {
            paths,
            settings,
            protection: ProtectionState::new(),
            anti_clipper: AntiClipperState::new(),
            audit: AuditLog::new(),
            settings_load_error,
            last_own_sequences: VecDeque::with_capacity(OWN_SEQUENCE_RING_CAP),
            last_seen_event: None,
            armed_timer_seq: None,
            timer_wipe_failures: 0,
            pending_clipper_wipe: None,
            pending_lock_wipe: None,
            pending_win_v_clear_retries: None,
            last_tray_state: TrayVisualState::Active,
        }
    }

    pub fn settings_load_error(&self) -> Option<&str> {
        self.settings_load_error.as_deref()
    }

    /// Сохраняет настройки, запрещая перезапись файла, который не удалось прочитать на старте.
    pub fn save_settings(&self) -> Result<(), String> {
        if let Some(err) = &self.settings_load_error {
            return Err(err.clone());
        }
        self.settings
            .save(&self.paths.settings_path)
            .map_err(|err| format!("Не удалось сохранить настройки: {err}"))
    }

    pub fn protection_dto(&self, now: Instant) -> ProtectionDto {
        ProtectionDto {
            snoozed: self.protection.is_snoozed(now),
            snooze_until_ms: self.protection.snooze_until_unix_ms(now),
            snooze_remaining_sec: self.protection.remaining_snooze_sec(now),
            timer_armed: self.protection.is_timer_armed(),
            timer_remaining_sec: self.protection.remaining_timer_sec(now),
            timer_total_sec: self.protection.total_timer_sec(),
        }
    }

    pub fn tray_visual_state(&self, now: Instant) -> TrayVisualState {
        if self.anti_clipper.active_alert().is_some() {
            TrayVisualState::ClipperAlert
        } else if self.protection.is_snoozed(now) {
            TrayVisualState::Snoozed
        } else if self.protection.is_timer_armed() {
            TrayVisualState::TimerArmed
        } else {
            TrayVisualState::Active
        }
    }

    pub fn full_state_snapshot(
        &self,
        now: Instant,
        hotkey: HotkeyStatusDto,
        autostart: bool,
    ) -> FullStateSnapshot {
        FullStateSnapshot {
            version: env!("CARGO_PKG_VERSION").to_string(),
            config: self.settings.clone(),
            storage: StorageInfoDto {
                mode: self.paths.mode,
                data_dir: self.paths.data_dir.display().to_string(),
                settings_path: self.paths.settings_path.display().to_string(),
                log_path: self.paths.log_path.display().to_string(),
            },
            protection: self.protection_dto(now),
            active_alert: self.anti_clipper.active_alert().cloned(),
            recent_events: self.audit.recent(AUDIT_UI_INITIAL_CAP),
            hotkey,
            autostart,
        }
    }

    pub fn state_changed_payload(
        &self,
        now: Instant,
        hotkey: HotkeyStatusDto,
        autostart: bool,
    ) -> StateChangedEvent {
        StateChangedEvent {
            config: self.settings.clone(),
            protection: self.protection_dto(now),
            active_alert: self.anti_clipper.active_alert().cloned(),
            hotkey,
            autostart,
        }
    }

    fn register_own_sequence(&mut self, seq: u32) {
        if seq == 0 {
            return;
        }
        if self.last_own_sequences.len() >= OWN_SEQUENCE_RING_CAP {
            self.last_own_sequences.pop_front();
        }
        self.last_own_sequences.push_back(seq);
    }

    fn register_own_sequences(&mut self, seqs: Vec<u32>) {
        for seq in seqs {
            self.register_own_sequence(seq);
        }
    }

    fn record_event(
        &mut self,
        write_to_disk_override: Option<bool>,
        event_type: &str,
        category: EventCategory,
        app_name: &str,
        safe_data: String,
        details: impl Into<String>,
    ) -> AuditUiEvent {
        let write_to_disk = write_to_disk_override.unwrap_or(self.settings.audit_logging);
        self.audit.record(
            &self.paths.log_path,
            write_to_disk,
            event_type,
            category,
            app_name,
            safe_data,
            details,
        )
    }

    /// Выполняет 7-шаговый конвейер обработки события `WM_CLIPBOARDUPDATE`.
    pub fn handle_clipboard_event(
        &mut self,
        snapshot: ClipboardSnapshot,
        backend: &dyn ClipboardBackend,
        now: Instant,
    ) -> PipelineSideEffects {
        let mut emitted = Vec::new();
        let is_snoozed_now = self.protection.is_snoozed(now);
        let (snap_len, snap_hash) = fingerprint_text(&snapshot.text);
        let current_key = LastSeenEvent {
            sequence_number: snapshot.sequence_number,
            text_len: snap_len,
            text_hash: snap_hash,
            foreground_exe: snapshot.foreground.exe.clone(),
            snoozed: is_snoozed_now,
        };

        // Шаг 1: своя запись или точный дубль уже обработанного sequence_number в том же контексте.
        if self.last_own_sequences.contains(&snapshot.sequence_number)
            || self.last_seen_event.as_ref() == Some(&current_key)
        {
            return self.finish_effects(emitted, None, false, false, now);
        }

        if snapshot.text.trim().is_empty() {
            self.last_seen_event = None;
            return self.finish_effects(emitted, None, false, false, now);
        }

        if self
            .pending_clipper_wipe
            .is_some_and(|(seq, _)| seq != snapshot.sequence_number)
        {
            self.pending_clipper_wipe = None;
        }
        if self
            .pending_lock_wipe
            .is_some_and(|(seq, _, _)| seq != snapshot.sequence_number)
        {
            self.pending_lock_wipe = None;
        }

        let app_label = if snapshot.foreground.exe.is_empty() {
            "Unknown".to_string()
        } else {
            snapshot.foreground.exe.clone()
        };

        // Шаг 2: режим паузы (Snooze) — обработка пропускается.
        if is_snoozed_now {
            self.last_seen_event = Some(current_key);
            let evt = self.record_event(
                Some(false),
                "SKIPPED_SNOOZE",
                EventCategory::System,
                &app_label,
                "[ПРОПУЩЕНО]".to_string(),
                "Пропущено (режим паузы)",
            );
            emitted.push(evt);
            return self.finish_effects(emitted, None, false, false, now);
        }

        // Шаг 3: политика приложения «Игнорировать полностью».
        let effective = resolve_effective_policy(&self.settings, &app_label);
        if effective.ignore {
            self.protection.disarm_timer();
            self.armed_timer_seq = None;
            self.timer_wipe_failures = 0;
            self.last_seen_event = Some(current_key);
            let evt = self.record_event(
                None,
                "TRUSTED_APP",
                EventCategory::System,
                &app_label,
                "[ПРОПУЩЕНО]".to_string(),
                "Политика приложения: игнорировать",
            );
            emitted.push(evt);
            return self.finish_effects(emitted, None, false, false, now);
        }

        // Шаг 4: Anti-Clipper.
        if effective.anti_clipper {
            let ts = Local::now().format("%H:%M:%S").to_string();
            match self
                .anti_clipper
                .evaluate(&snapshot, &self.settings.app_policies, ts)
            {
                ClipperDecision::None => {}
                ClipperDecision::Blocked(alert) => {
                    return self.handle_clipper_decision(
                        alert,
                        false,
                        snapshot.sequence_number,
                        backend,
                        now,
                    );
                }
                ClipperDecision::PersistentBlocked(alert) => {
                    return self.handle_clipper_decision(
                        alert,
                        true,
                        snapshot.sequence_number,
                        backend,
                        now,
                    );
                }
            }
        }

        // Шаг 5: чистка URL и Zero-Width.
        let outcome = sanitize_text(
            &snapshot.text,
            effective.clean_urls,
            self.settings.clean_zero_width,
            snapshot.has_rich_format,
        );

        let mut working_text = snapshot.text;
        let mut working_seq = snapshot.sequence_number;
        if outcome.is_modified {
            match backend.write_private(&outcome.cleaned_text, Some(snapshot.sequence_number)) {
                Ok(Some(seq)) => {
                    self.register_own_sequence(seq);
                    working_seq = seq;
                    working_text = outcome.cleaned_text;
                    let safe_data = format_safe_snippet(&working_text, &self.settings.custom_rules);
                    let evt = self.record_event(
                        None,
                        "URL_CLEANED",
                        EventCategory::Clean,
                        &app_label,
                        safe_data,
                        outcome.notes.join("; "),
                    );
                    emitted.push(evt);
                }
                Ok(None) => {
                    // Снимок устарел: пользователь уже скопировал другой элемент.
                    return self.finish_effects(emitted, None, false, false, now);
                }
                Err(_) => {}
            }
        }

        let (work_len, work_hash) = if working_seq != snapshot.sequence_number {
            fingerprint_text(&working_text)
        } else {
            (snap_len, snap_hash)
        };
        let updated_key = LastSeenEvent {
            sequence_number: working_seq,
            text_len: work_len,
            text_hash: work_hash,
            foreground_exe: snapshot.foreground.exe,
            snoozed: is_snoozed_now,
        };

        // Шаг 6: детекция секретов (всегда проверяем текст без Zero-Width, даже если write_private не удался).
        if self.settings.detect_secrets {
            let (stripped_for_detection, _) = strip_zero_width(&working_text);
            if let Some(det) = detect_secret(&stripped_for_detection, &self.settings.custom_rules) {
                let timer_note = match effective.secret_timer_seconds {
                    Some(sec) => {
                        self.protection.arm_timer(sec, now);
                        self.armed_timer_seq = Some(working_seq);
                        self.timer_wipe_failures = 0;
                        format!("Тип: {}, автоудаление через {sec}с", det.secret_type)
                    }
                    None => {
                        self.protection.disarm_timer();
                        self.armed_timer_seq = None;
                        self.timer_wipe_failures = 0;
                        format!("Тип: {}, таймер отключён политикой", det.secret_type)
                    }
                };
                let evt = self.record_event(
                    None,
                    "SECRET_FOUND",
                    EventCategory::Secret,
                    &app_label,
                    format!("{} [{}]", mask_secret(&det.value), det.secret_type),
                    timer_note,
                );
                emitted.push(evt);
                self.last_seen_event = Some(updated_key);
                return self.finish_effects(emitted, None, false, false, now);
            }
        }

        // Шаг 7: обычный текст (если таймер был взведён — сбрасываем).
        let was_armed = self.protection.disarm_timer();
        self.armed_timer_seq = None;
        self.timer_wipe_failures = 0;
        if working_seq == snapshot.sequence_number {
            let details = if was_armed {
                "Скопирован обычный текст — таймер сброшен".to_string()
            } else if outcome.skipped_due_to_rich_format {
                "Форматированный текст (HTML/RTF) сохранён".to_string()
            } else {
                String::new()
            };
            let evt = self.record_event(
                None,
                "CLIPBOARD_SET",
                EventCategory::System,
                &app_label,
                format!("[текст, {} симв.]", working_text.chars().count()),
                details,
            );
            emitted.push(evt);
        }

        self.last_seen_event = Some(updated_key);
        self.finish_effects(emitted, None, false, false, now)
    }

    fn handle_clipper_decision(
        &mut self,
        mut alert: SubstitutionAlert,
        persistent: bool,
        seq: u32,
        backend: &dyn ClipboardBackend,
        now: Instant,
    ) -> PipelineSideEffects {
        let mut wipe_error = None;
        let shred_note = match backend.shred_private(Some(seq)) {
            Ok(Some(seqs)) => {
                self.register_own_sequences(seqs);
                self.pending_clipper_wipe = None;
                self.protection.disarm_timer();
                self.armed_timer_seq = None;
                self.timer_wipe_failures = 0;
                self.last_seen_event = None;
                if persistent {
                    "Повторная подмена в защитном окне — буфер затёрт".to_string()
                } else {
                    String::new()
                }
            }
            Ok(None) => {
                self.pending_clipper_wipe = None;
                if persistent {
                    "Повторная подмена в защитном окне — буфер уже обновлён".to_string()
                } else {
                    "; буфер уже обновлён".to_string()
                }
            }
            Err(err) => {
                self.pending_clipper_wipe = Some((seq, 0));
                alert.reasons.push(
                    "Внимание: не удалось сразу очистить буфер — выполняется повторная попытка"
                        .to_string(),
                );
                wipe_error = Some(format!(
                    "Не удалось сразу очистить буфер после подмены: {err}"
                ));
                if persistent {
                    format!("Повторная подмена в защитном окне — ошибка затирания (повтор): {err}")
                } else {
                    format!("; ошибка затирания (будет повтор): {err}")
                }
            }
        };

        let safe_data = format!(
            "{} -> {} [{}]",
            alert.original_masked, alert.spoofed_masked, alert.kind_label
        );
        let (event_type, details) = if persistent {
            ("CLIPPER_PERSISTENT", shred_note)
        } else {
            (
                "CLIPPER_BLOCKED",
                format!(
                    "{}; {}{}",
                    alert.owner_summary,
                    alert.reasons.join("; "),
                    shred_note
                ),
            )
        };
        let evt = self.record_event(
            None,
            event_type,
            EventCategory::Clipper,
            alert.owner_exe.as_deref().unwrap_or(&alert.owner_summary),
            safe_data,
            details,
        );
        let open_win = self.settings.open_window_on_clipper_alert;
        let mut effects = self.finish_effects(vec![evt], Some(alert), true, open_win, now);
        effects.wipe_error = wipe_error;
        effects
    }

    /// Сбрасывает фильтр повторов (и опционально состояние Anti-Clipper) перед тестом в песочнице.
    pub fn prepare_for_sandbox(&mut self, clear_anti_clipper: bool) {
        self.last_seen_event = None;
        if clear_anti_clipper {
            self.anti_clipper.clear_all();
            self.pending_clipper_wipe = None;
        }
    }

    /// Ручная очистка текущего буфера без полной зачистки истории.
    pub fn manual_clear(
        &mut self,
        backend: &dyn ClipboardBackend,
        now: Instant,
    ) -> PipelineSideEffects {
        let mut wipe_error = None;
        let evt = match backend.shred_private(None) {
            Ok(Some(seqs)) => {
                self.protection.disarm_timer();
                self.armed_timer_seq = None;
                self.timer_wipe_failures = 0;
                self.pending_clipper_wipe = None;
                self.pending_lock_wipe = None;
                self.last_seen_event = None;
                self.register_own_sequences(seqs);
                self.record_event(
                    None,
                    "CLIP_CLEARED",
                    EventCategory::System,
                    "User",
                    "[БУФЕР_ОЧИЩЕН]".to_string(),
                    "Ручная очистка буфера",
                )
            }
            Ok(None) => {
                let msg = "Не удалось подтвердить очистку буфера обмена".to_string();
                wipe_error = Some(msg.clone());
                self.record_event(
                    None,
                    "WIPE_FAILED",
                    EventCategory::System,
                    "User",
                    "[БУФЕР_ОЧИЩЕН]".to_string(),
                    msg,
                )
            }
            Err(err) => {
                let msg = format!("Ошибка очистки буфера: {err}");
                wipe_error = Some(msg.clone());
                self.record_event(
                    None,
                    "WIPE_FAILED",
                    EventCategory::System,
                    "User",
                    "[БУФЕР_ОЧИЩЕН]".to_string(),
                    msg,
                )
            }
        };
        let mut effects = self.finish_effects(vec![evt], None, false, false, now);
        effects.wipe_error = wipe_error;
        effects
    }

    /// Полная зачистка: затирает буфер, Win+V, таймер и память Anti-Clipper.
    pub fn manual_panic(
        &mut self,
        backend: &dyn ClipboardBackend,
        now: Instant,
        source_detail: &str,
    ) -> PipelineSideEffects {
        self.anti_clipper.clear_all();
        let shred_res = backend.shred_private(None);
        let winv_res = backend.clear_win_v_history();
        self.finish_purge_operation(
            shred_res,
            winv_res,
            "PANIC_FLUSH",
            "User",
            "[ПАНИКА]",
            source_detail,
            now,
        )
    }

    /// Авто-затирание при блокировке экрана (`Win+L`) или уходе ПК в сон.
    pub fn handle_lock_or_sleep(
        &mut self,
        is_sleep: bool,
        backend: &dyn ClipboardBackend,
        now: Instant,
    ) -> Option<PipelineSideEffects> {
        if !self.settings.wipe_on_lock_sleep {
            return None;
        }
        self.anti_clipper.clear_all();
        let target_seq = backend.current_sequence();
        let shred_res = backend.shred_private(None);
        if shred_res.as_ref().is_ok_and(|opt| opt.is_some()) {
            self.pending_lock_wipe = None;
        } else {
            self.pending_lock_wipe = Some((target_seq, is_sleep, 0));
        }
        let winv_res = if self.settings.shred_win_v {
            backend.clear_win_v_history()
        } else {
            Ok(())
        };
        let (ok_type, safe_label, details) = if is_sleep {
            ("SLEEP_WIPE", "[СОН]", "Переход в спящий режим")
        } else {
            (
                "LOCK_WIPE",
                "[ЭКРАН_ЗАБЛОКИРОВАН]",
                "Блокировка сессии Win+L",
            )
        };
        Some(self.finish_purge_operation(
            shred_res, winv_res, ok_type, "Windows", safe_label, details, now,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_purge_operation(
        &mut self,
        shred_res: Result<Option<Vec<u32>>, String>,
        winv_res: Result<(), String>,
        ok_type: &str,
        app_name: &str,
        safe_label: &str,
        details: &str,
        now: Instant,
    ) -> PipelineSideEffects {
        let mut errors = Vec::new();
        let mut clipboard_cleared = false;
        match shred_res {
            Ok(Some(seqs)) => {
                clipboard_cleared = true;
                self.protection.disarm_timer();
                self.armed_timer_seq = None;
                self.timer_wipe_failures = 0;
                self.pending_clipper_wipe = None;
                self.pending_lock_wipe = None;
                self.last_seen_event = None;
                self.register_own_sequences(seqs);
            }
            Ok(None) => {
                errors.push("ошибка очистки буфера: непредсказуемый сдвиг ревизии".to_string())
            }
            Err(err) => errors.push(format!("ошибка очистки буфера: {err}")),
        }
        match winv_res {
            Ok(()) => self.pending_win_v_clear_retries = None,
            Err(err) => {
                if clipboard_cleared && self.settings.shred_win_v {
                    self.pending_win_v_clear_retries = Some(1);
                }
                errors.push(format!("ошибка очистки истории Win+V: {err}"));
            }
        }

        let (evt, wipe_error) = if errors.is_empty() {
            (
                self.record_event(
                    None,
                    ok_type,
                    EventCategory::System,
                    app_name,
                    safe_label.to_string(),
                    details,
                ),
                None,
            )
        } else {
            let err_msg = errors.join("; ");
            (
                self.record_event(
                    None,
                    "WIPE_FAILED",
                    EventCategory::System,
                    app_name,
                    safe_label.to_string(),
                    format!("{details} ({err_msg})"),
                ),
                Some(err_msg),
            )
        };
        let mut effects = self.finish_effects(vec![evt], None, false, false, now);
        effects.state_changed = true;
        effects.wipe_error = wipe_error;
        effects
    }

    /// Восстанавливает оригинал `A` после тревоги Anti-Clipper и запускает защитное окно 1500мс.
    pub fn restore_clipper_original(
        &mut self,
        backend: &dyn ClipboardBackend,
        now: Instant,
    ) -> Result<PipelineSideEffects, String> {
        let original = self
            .anti_clipper
            .peek_restore_original(now)
            .ok_or_else(|| "Оригинал недоступен или истёк TTL (60 с)".to_string())?;

        let seq = backend
            .write_private(&original, None)?
            .ok_or_else(|| "Не удалось подтвердить запись оригинала".to_string())?;
        self.anti_clipper.commit_restore_original(now);
        self.pending_clipper_wipe = None;
        self.pending_lock_wipe = None;
        self.register_own_sequence(seq);
        self.last_seen_event = None;

        let evt = self.record_event(
            None,
            "CLIPPER_RESTORED",
            EventCategory::Clipper,
            "User",
            mask_secret(&original),
            "Оригинальный адрес возвращён в буфер (окно защиты 1500мс)",
        );
        Ok(self.finish_effects(vec![evt], None, false, false, now))
    }

    /// Закрывает баннер тревоги Anti-Clipper без восстановления оригинала.
    pub fn dismiss_clipper_alert(&mut self, now: Instant) -> PipelineSideEffects {
        self.anti_clipper.dismiss_alert();
        self.finish_effects(Vec::new(), None, false, false, now)
    }

    /// Включает режим паузы (Snooze).
    pub fn start_snooze(&mut self, minutes: u32, now: Instant) -> PipelineSideEffects {
        let secs = u64::from(minutes.clamp(1, 60)) * 60;
        self.protection.start_snooze(secs, now);
        let evt = self.record_event(
            None,
            "SNOOZE_ON",
            EventCategory::System,
            "User",
            "[ПРОПУЩЕНО]".to_string(),
            format!("Защита на паузе ({minutes} мин)"),
        );
        let mut effects = self.finish_effects(vec![evt], None, false, false, now);
        effects.state_changed = true;
        effects
    }

    /// Досрочно возобновляет защиту после Snooze.
    pub fn resume_snooze(&mut self, now: Instant) -> PipelineSideEffects {
        self.protection.resume_snooze();
        let evt = self.record_event(
            None,
            "SNOOZE_OFF",
            EventCategory::System,
            "User",
            "[ПРОПУЩЕНО]".to_string(),
            "Защита возобновлена вручную",
        );
        let mut effects = self.finish_effects(vec![evt], None, false, false, now);
        effects.state_changed = true;
        effects
    }

    fn save_with_rollback<T>(&mut self, prev: ShieldSettings, value: T) -> Result<T, String> {
        match self.save_settings() {
            Ok(()) => Ok(value),
            Err(err) => {
                self.settings = prev;
                Err(err)
            }
        }
    }

    /// Переключает настройку и сохраняет `ghostclip_settings.json` (с откатом при ошибке записи).
    pub fn toggle_option(&mut self, key: OptionKey) -> Result<bool, String> {
        let prev = self.settings.clone();
        let new_val = self.settings.toggle_option(key);
        self.save_with_rollback(prev, new_val)
    }

    pub fn set_timer_seconds(&mut self, seconds: u32) -> Result<u32, String> {
        let prev = self.settings.clone();
        let val = self.settings.set_timer_seconds(seconds)?;
        self.save_with_rollback(prev, val)
    }

    pub fn upsert_app_policy(&mut self, policy: AppPolicy) -> Result<(), String> {
        let prev = self.settings.clone();
        if let Err(err) = self.settings.upsert_app_policy(policy) {
            self.settings = prev;
            return Err(err);
        }
        self.save_with_rollback(prev, ())
    }

    pub fn remove_app_policy(&mut self, exe: &str) -> Result<bool, String> {
        let prev = self.settings.clone();
        let removed = self.settings.remove_app_policy(exe);
        if removed {
            return self.save_with_rollback(prev, removed);
        }
        Ok(false)
    }

    pub fn upsert_custom_rule(&mut self, rule: CustomRule) -> Result<(), String> {
        let prev = self.settings.clone();
        if let Err(err) = self.settings.upsert_custom_rule(rule) {
            self.settings = prev;
            return Err(err);
        }
        self.save_with_rollback(prev, ())
    }

    pub fn remove_custom_rule(&mut self, id: &str) -> Result<bool, String> {
        let prev = self.settings.clone();
        let removed = self.settings.remove_custom_rule(id);
        if removed {
            return self.save_with_rollback(prev, removed);
        }
        Ok(false)
    }

    /// Ежесекундная проверка истечения таймера самоуничтожения и паузы Snooze.
    pub fn tick(&mut self, backend: &dyn ClipboardBackend, now: Instant) -> TickOutcome {
        self.anti_clipper.purge_expired(now);
        let mut expired_events = Vec::new();
        let mut state_changed = false;

        if self.protection.check_snooze_expired(now) {
            state_changed = true;
            expired_events.push(self.record_event(
                None,
                "SNOOZE_OFF",
                EventCategory::System,
                "GhostClip",
                "[ПРОПУЩЕНО]".to_string(),
                "Пауза защиты завершилась",
            ));
        }

        if let Some((target_seq, is_sleep, attempts)) = self.pending_lock_wipe {
            if !self.settings.wipe_on_lock_sleep {
                self.pending_lock_wipe = None;
            } else {
                match backend.shred_private(Some(target_seq)) {
                    Ok(Some(seqs)) => {
                        self.pending_lock_wipe = None;
                        self.protection.disarm_timer();
                        self.armed_timer_seq = None;
                        self.timer_wipe_failures = 0;
                        self.last_seen_event = None;
                        self.register_own_sequences(seqs);
                        state_changed = true;
                        let winv_res = if self.settings.shred_win_v {
                            backend.clear_win_v_history()
                        } else {
                            Ok(())
                        };
                        let (ok_type, safe_label) = if is_sleep {
                            ("SLEEP_WIPE", "[СОН]")
                        } else {
                            ("LOCK_WIPE", "[ЭКРАН_ЗАБЛОКИРОВАН]")
                        };
                        match winv_res {
                            Ok(()) => {
                                self.pending_win_v_clear_retries = None;
                                expired_events.push(self.record_event(
                                    None,
                                    ok_type,
                                    EventCategory::System,
                                    "Windows",
                                    safe_label.to_string(),
                                    "Отложенная зачистка после блокировки/сна выполнена",
                                ));
                            }
                            Err(err) => {
                                self.pending_win_v_clear_retries = Some(1);
                                expired_events.push(self.record_event(
                                    None,
                                    "WIPE_FAILED",
                                    EventCategory::System,
                                    "Windows",
                                    safe_label.to_string(),
                                    format!(
                                        "Буфер затёрт при повторе, ошибка очистки истории Win+V: {err}"
                                    ),
                                ));
                            }
                        }
                    }
                    Ok(None) => {
                        self.pending_lock_wipe = None;
                    }
                    Err(err) => {
                        let next = attempts.saturating_add(1);
                        if next >= MAX_LOCK_WIPE_RETRIES {
                            self.pending_lock_wipe = None;
                            state_changed = true;
                            expired_events.push(self.record_event(
                                None,
                                "WIPE_FAILED",
                                EventCategory::System,
                                "Windows",
                                if is_sleep {
                                    "[СОН]"
                                } else {
                                    "[ЭКРАН_ЗАБЛОКИРОВАН]"
                                }
                                .to_string(),
                                format!(
                                    "Не удалось очистить буфер при блокировке/сне после {MAX_LOCK_WIPE_RETRIES} попыток: {err}"
                                ),
                            ));
                        } else {
                            self.pending_lock_wipe = Some((target_seq, is_sleep, next));
                        }
                    }
                }
            }
        }

        if let Some((clipper_seq, attempts)) = self.pending_clipper_wipe {
            match backend.shred_private(Some(clipper_seq)) {
                Ok(Some(seqs)) => {
                    self.pending_clipper_wipe = None;
                    self.protection.disarm_timer();
                    self.armed_timer_seq = None;
                    self.timer_wipe_failures = 0;
                    self.last_seen_event = None;
                    self.register_own_sequences(seqs);
                    state_changed = true;
                    expired_events.push(self.record_event(
                        None,
                        "CLIP_CLEARED",
                        EventCategory::Clipper,
                        "GhostClip",
                        "[БУФЕР_ОЧИЩЕН]".to_string(),
                        "Повторная очистка подменённого реквизита выполнена",
                    ));
                }
                Ok(None) => {
                    self.pending_clipper_wipe = None;
                }
                Err(err) => {
                    let next = attempts.saturating_add(1);
                    if next >= MAX_CLIPPER_WIPE_RETRIES {
                        self.pending_clipper_wipe = None;
                        state_changed = true;
                        expired_events.push(self.record_event(
                            None,
                            "WIPE_FAILED",
                            EventCategory::Clipper,
                            "GhostClip",
                            "[ОШИБКА_ОЧИСТКИ]".to_string(),
                            format!("Не удалось очистить подменённый реквизит: {err}"),
                        ));
                    } else {
                        self.pending_clipper_wipe = Some((clipper_seq, next));
                    }
                }
            }
        }

        if let Some(attempts) = self.pending_win_v_clear_retries {
            if !self.settings.shred_win_v {
                self.pending_win_v_clear_retries = None;
            } else {
                match backend.clear_win_v_history() {
                    Ok(()) => {
                        self.pending_win_v_clear_retries = None;
                        state_changed = true;
                        expired_events.push(self.record_event(
                            None,
                            "GHOST_WIPED",
                            EventCategory::Secret,
                            "GhostClip",
                            "[СЕКРЕТ_ЗАТЕРТ]".to_string(),
                            "Отложенная очистка истории Win+V выполнена",
                        ));
                    }
                    Err(err) => {
                        let next = attempts.saturating_add(1);
                        if next >= MAX_WIN_V_CLEAR_RETRIES {
                            self.pending_win_v_clear_retries = None;
                            state_changed = true;
                            expired_events.push(self.record_event(
                                None,
                                "WIPE_FAILED",
                                EventCategory::Secret,
                                "GhostClip",
                                "[СЕКРЕТ_ЗАТЕРТ]".to_string(),
                                format!(
                                    "Не удалось очистить историю Win+V после {MAX_WIN_V_CLEAR_RETRIES} попыток: {err}"
                                ),
                            ));
                        } else {
                            self.pending_win_v_clear_retries = Some(next);
                        }
                    }
                }
            }
        }

        if self.protection.is_timer_expired(now) {
            match backend.shred_private(self.armed_timer_seq) {
                Ok(Some(seqs)) => {
                    self.protection.disarm_timer();
                    self.armed_timer_seq = None;
                    self.timer_wipe_failures = 0;
                    state_changed = true;
                    self.last_seen_event = None;
                    self.register_own_sequences(seqs);
                    let winv_res = if self.settings.shred_win_v {
                        backend.clear_win_v_history()
                    } else {
                        Ok(())
                    };
                    match winv_res {
                        Ok(()) => {
                            self.pending_win_v_clear_retries = None;
                            expired_events.push(self.record_event(
                                None,
                                "GHOST_WIPED",
                                EventCategory::Secret,
                                "GhostClip",
                                "[СЕКРЕТ_ЗАТЕРТ]".to_string(),
                                format!("Таймер {}с истёк", self.settings.timer_seconds),
                            ));
                        }
                        Err(err) => {
                            self.pending_win_v_clear_retries = Some(1);
                            expired_events.push(self.record_event(
                                None,
                                "WIPE_FAILED",
                                EventCategory::Secret,
                                "GhostClip",
                                "[СЕКРЕТ_ЗАТЕРТ]".to_string(),
                                format!("Буфер затёрт, ошибка очистки истории Win+V (будет повтор): {err}"),
                            ));
                        }
                    }
                }
                Ok(None) => {
                    // Буфер уже содержит новый элемент — снимаем устаревший таймер без очистки.
                    self.protection.disarm_timer();
                    self.armed_timer_seq = None;
                    self.timer_wipe_failures = 0;
                    state_changed = true;
                }
                Err(err) => {
                    self.timer_wipe_failures = self.timer_wipe_failures.saturating_add(1);
                    if self.timer_wipe_failures >= MAX_TIMER_WIPE_RETRIES {
                        self.protection.disarm_timer();
                        self.armed_timer_seq = None;
                        self.timer_wipe_failures = 0;
                        state_changed = true;
                        expired_events.push(self.record_event(
                            None,
                            "WIPE_FAILED",
                            EventCategory::Secret,
                            "GhostClip",
                            "[СЕКРЕТ_ЗАТЕРТ]".to_string(),
                            format!("Не удалось очистить буфер после истечения таймера: {err}"),
                        ));
                    }
                }
            }
        }

        let tray_state = self.tray_visual_state(now);
        let tray_changed = tray_state != self.last_tray_state;
        self.last_tray_state = tray_state;

        let active_tick = self.protection.is_snoozed(now) || self.protection.is_timer_armed();
        let emit_tick = if active_tick || state_changed {
            Some(TimerTickEvent {
                snoozed: self.protection.is_snoozed(now),
                snooze_remaining_sec: self.protection.remaining_snooze_sec(now),
                timer_armed: self.protection.is_timer_armed(),
                timer_remaining_sec: self.protection.remaining_timer_sec(now),
                timer_total_sec: self.protection.total_timer_sec(),
            })
        } else {
            None
        };

        TickOutcome {
            emit_tick,
            expired_events,
            tray_changed,
            tray_state,
            state_changed,
        }
    }

    fn finish_effects(
        &mut self,
        events_emitted: Vec<AuditUiEvent>,
        clipper_alert: Option<SubstitutionAlert>,
        send_system_alert_notification: bool,
        open_window_on_alert: bool,
        now: Instant,
    ) -> PipelineSideEffects {
        let tray_state = self.tray_visual_state(now);
        self.last_tray_state = tray_state;
        PipelineSideEffects {
            events_emitted,
            clipper_alert,
            send_system_alert_notification,
            open_window_on_alert,
            protection: self.protection_dto(now),
            tray_state,
            state_changed: false,
            wipe_error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::anti_clipper::{ClipboardOwner, ForegroundInfo};
    use crate::core::paths::resolve_storage_paths;
    use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
    use tempfile::tempdir;

    struct MockBackend {
        seq: AtomicU32,
        shred_calls: AtomicUsize,
        win_v_calls: AtomicUsize,
        last_written: std::sync::Mutex<Option<String>>,
    }

    impl MockBackend {
        fn new() -> Self {
            Self {
                seq: AtomicU32::new(100),
                shred_calls: AtomicUsize::new(0),
                win_v_calls: AtomicUsize::new(0),
                last_written: std::sync::Mutex::new(None),
            }
        }
    }

    impl ClipboardBackend for MockBackend {
        fn current_sequence(&self) -> u32 {
            self.seq.load(Ordering::SeqCst)
        }

        fn write_private(
            &self,
            text: &str,
            expected_seq: Option<u32>,
        ) -> Result<Option<u32>, String> {
            let _ = expected_seq;
            *self.last_written.lock().unwrap() = Some(text.to_string());
            Ok(Some(self.seq.fetch_add(1, Ordering::SeqCst)))
        }

        fn shred_private(&self, expected_seq: Option<u32>) -> Result<Option<Vec<u32>>, String> {
            let _ = expected_seq;
            self.shred_calls.fetch_add(1, Ordering::SeqCst);
            Ok(Some(vec![self.seq.fetch_add(1, Ordering::SeqCst)]))
        }

        fn clear_win_v_history(&self) -> Result<(), String> {
            self.win_v_calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn pipeline_cleans_url_arms_secret_and_respects_snooze_and_policies() {
        let dir = tempdir().unwrap();
        let paths = resolve_storage_paths(dir.path(), Some(dir.path()));
        let mut engine = CoreEngine::new(paths);
        let backend = MockBackend::new();
        let t0 = Instant::now();

        // 1. KeePassXC по умолчанию не чистит URL, но обычный браузер чистит.
        let url_snap = ClipboardSnapshot {
            text: "https://example.com/?id=1&utm_source=test".to_string(),
            sequence_number: 1,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: 1,
                exe: "chrome.exe".to_string(),
                pid: 10,
                path: String::new(),
            },
            owner: None,
            captured_at: t0,
        };
        let eff1 = engine.handle_clipboard_event(url_snap, &backend, t0);
        assert_eq!(
            backend.last_written.lock().unwrap().as_deref(),
            Some("https://example.com/?id=1")
        );
        assert_eq!(eff1.events_emitted[0].event_type, "URL_CLEANED");

        // 2. Секрет взводит таймер.
        let tok = ["ghp_", &"A1b2C3".repeat(6)].concat();
        let sec_snap = ClipboardSnapshot {
            text: tok,
            sequence_number: 2,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: 1,
                exe: "chrome.exe".to_string(),
                pid: 10,
                path: String::new(),
            },
            owner: None,
            captured_at: t0 + std::time::Duration::from_secs(1),
        };
        let eff2 = engine.handle_clipboard_event(
            sec_snap,
            &backend,
            t0 + std::time::Duration::from_secs(1),
        );
        assert!(eff2.protection.timer_armed);
        assert_eq!(eff2.tray_state, TrayVisualState::TimerArmed);

        // 3. Snooze отключает авто-обработку, но Win+L всё равно затирает.
        engine.start_snooze(5, t0 + std::time::Duration::from_secs(2));
        let snooze_snap = ClipboardSnapshot {
            text: "https://shop.test/?fbclid=999".to_string(),
            sequence_number: 3,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: 2,
                exe: "edge.exe".to_string(),
                pid: 20,
                path: String::new(),
            },
            owner: Some(ClipboardOwner {
                hwnd: 2,
                exe: "edge.exe".to_string(),
                pid: 20,
                path: String::new(),
            }),
            captured_at: t0 + std::time::Duration::from_secs(3),
        };
        let eff3 = engine.handle_clipboard_event(
            snooze_snap,
            &backend,
            t0 + std::time::Duration::from_secs(3),
        );
        assert_eq!(eff3.events_emitted[0].event_type, "SKIPPED_SNOOZE");

        let lock_eff = engine
            .handle_lock_or_sleep(false, &backend, t0 + std::time::Duration::from_secs(4))
            .unwrap();
        assert!(!lock_eff.protection.timer_armed);
        assert_eq!(backend.shred_calls.load(Ordering::SeqCst), 1);
        assert_eq!(backend.win_v_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn sandbox_reset_allows_repeat_secret_and_clean_clipper_sim() {
        let dir = tempdir().unwrap();
        let paths = resolve_storage_paths(dir.path(), Some(dir.path()));
        let mut engine = CoreEngine::new(paths);
        let backend = MockBackend::new();
        let t0 = Instant::now();

        let tok = ["ghp_", &"A1b2C3".repeat(6)].concat();
        let make_snap = |text: String, seq: u32, offset_ms: u64, owner: Option<ClipboardOwner>| {
            ClipboardSnapshot {
                text,
                sequence_number: seq,
                has_rich_format: false,
                foreground: ForegroundInfo {
                    hwnd: 10,
                    exe: "ghostclip.exe".to_string(),
                    pid: 1,
                    path: String::new(),
                },
                owner,
                captured_at: t0 + std::time::Duration::from_millis(offset_ms),
            }
        };

        // 1. Повторный клик по той же кнопке песочницы срабатывает после prepare_for_sandbox(false).
        let eff1 = engine.handle_clipboard_event(make_snap(tok.clone(), 1, 0, None), &backend, t0);
        assert_eq!(eff1.events_emitted.len(), 1);
        engine.prepare_for_sandbox(false);
        let eff2 = engine.handle_clipboard_event(
            make_snap(tok, 2, 100, None),
            &backend,
            t0 + std::time::Duration::from_millis(100),
        );
        assert_eq!(eff2.events_emitted.len(), 1);
        assert_eq!(eff2.events_emitted[0].event_type, "SECRET_FOUND");

        // 2. Активный ETH-адрес пользователя не ломает симуляцию Anti-Clipper после prepare_for_sandbox(true).
        let user_eth = format!("0x{}", "11".repeat(20));
        let sim_a = format!("0x{}", "aa".repeat(20));
        let sim_b = format!("0x{}", "bb".repeat(20));

        let user_owner = Some(ClipboardOwner {
            hwnd: 50,
            exe: "chrome.exe".to_string(),
            pid: 500,
            path: String::new(),
        });
        let eff_user = engine.handle_clipboard_event(
            make_snap(user_eth, 3, 200, user_owner),
            &backend,
            t0 + std::time::Duration::from_millis(200),
        );
        assert!(eff_user.clipper_alert.is_none());

        engine.prepare_for_sandbox(true);

        // Шаг A симуляции с OpenClipboard(NULL) должен стать чистой базой без ложной тревоги.
        let eff_a = engine.handle_clipboard_event(
            make_snap(sim_a, 4, 300, None),
            &backend,
            t0 + std::time::Duration::from_millis(300),
        );
        assert!(eff_a.clipper_alert.is_none());

        // Шаг B симуляции через ~320 мс с OpenClipboard(NULL) перехватывается как CLIPPER_BLOCKED.
        let eff_b = engine.handle_clipboard_event(
            make_snap(sim_b, 5, 620, None),
            &backend,
            t0 + std::time::Duration::from_millis(620),
        );
        assert!(eff_b.clipper_alert.is_some());
        assert_eq!(eff_b.events_emitted[0].event_type, "CLIPPER_BLOCKED");
    }

    #[test]
    fn settings_rollback_and_failure_paths_preserve_invariants() {
        let dir = tempdir().unwrap();
        let paths = resolve_storage_paths(dir.path(), Some(dir.path()));
        let mut engine = CoreEngine::new(paths.clone());

        // Заменяем файл настроек на директорию, чтобы save() гарантированно падал.
        std::fs::remove_file(&paths.settings_path).ok();
        std::fs::create_dir(&paths.settings_path).unwrap();
        let initial_urls = engine.settings.clean_urls;
        assert!(engine.toggle_option(OptionKey::CleanUrls).is_err());
        assert_eq!(engine.settings.clean_urls, initial_urls);
        std::fs::remove_dir(&paths.settings_path).unwrap();

        struct FailingBackend;
        impl ClipboardBackend for FailingBackend {
            fn current_sequence(&self) -> u32 {
                12
            }
            fn write_private(
                &self,
                _text: &str,
                _expected_seq: Option<u32>,
            ) -> Result<Option<u32>, String> {
                Err("locked".to_string())
            }
            fn shred_private(
                &self,
                _expected_seq: Option<u32>,
            ) -> Result<Option<Vec<u32>>, String> {
                Err("locked".to_string())
            }
            fn clear_win_v_history(&self) -> Result<(), String> {
                Ok(())
            }
        }

        let failing = FailingBackend;
        let t0 = Instant::now();
        let sim_a = format!("0x{}", "aa".repeat(20));
        let sim_b = format!("0x{}", "bb".repeat(20));
        let make_snap = |text: String, seq: u32, offset_ms: u64| ClipboardSnapshot {
            text,
            sequence_number: seq,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: 10,
                exe: "chrome.exe".to_string(),
                pid: 1,
                path: String::new(),
            },
            owner: None,
            captured_at: t0 + std::time::Duration::from_millis(offset_ms),
        };

        engine.handle_clipboard_event(make_snap(sim_a, 10, 0), &failing, t0);
        let blocked = engine.handle_clipboard_event(
            make_snap(sim_b, 11, 200),
            &failing,
            t0 + std::time::Duration::from_millis(200),
        );
        assert!(blocked.clipper_alert.is_some());

        // При ошибке записи оригинал и баннер не теряются.
        assert!(engine
            .restore_clipper_original(&failing, t0 + std::time::Duration::from_millis(300))
            .is_err());
        assert!(engine.anti_clipper.active_alert().is_some());

        // При ошибке shred_private() таймер пробует ещё раз и после лимита фиксирует WIPE_FAILED вместо GHOST_WIPED.
        engine.handle_clipboard_event(
            make_snap(["ghp_", &"A1b2C3".repeat(6)].concat(), 12, 400),
            &failing,
            t0 + std::time::Duration::from_millis(400),
        );
        let exp = t0 + std::time::Duration::from_secs(60);
        assert!(engine.tick(&failing, exp).expired_events.is_empty());
        assert!(engine.tick(&failing, exp).expired_events.is_empty());
        let final_tick = engine.tick(&failing, exp);
        assert_eq!(final_tick.expired_events[0].event_type, "WIPE_FAILED");
    }

    #[test]
    fn failed_manual_panic_and_lock_shred_preserve_armed_timer() {
        struct FailingBackend;
        impl ClipboardBackend for FailingBackend {
            fn current_sequence(&self) -> u32 {
                12
            }
            fn write_private(
                &self,
                _text: &str,
                _expected_seq: Option<u32>,
            ) -> Result<Option<u32>, String> {
                Err("locked".to_string())
            }
            fn shred_private(
                &self,
                _expected_seq: Option<u32>,
            ) -> Result<Option<Vec<u32>>, String> {
                Err("locked".to_string())
            }
            fn clear_win_v_history(&self) -> Result<(), String> {
                Ok(())
            }
        }

        let dir = tempdir().unwrap();
        let paths = resolve_storage_paths(dir.path(), Some(dir.path()));
        let mut engine = CoreEngine::new(paths);
        let failing = FailingBackend;
        let t0 = Instant::now();

        let secret_snap = ClipboardSnapshot {
            text: ["ghp_", &"A1b2C3".repeat(6)].concat(),
            sequence_number: 42,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: 10,
                exe: "chrome.exe".to_string(),
                pid: 1,
                path: String::new(),
            },
            owner: None,
            captured_at: t0,
        };
        let armed = engine.handle_clipboard_event(secret_snap, &failing, t0);
        assert!(armed.protection.timer_armed);

        let clear_eff = engine.manual_clear(&failing, t0 + std::time::Duration::from_secs(1));
        assert_eq!(clear_eff.events_emitted[0].event_type, "WIPE_FAILED");
        assert!(engine.protection.is_timer_armed());

        let panic_eff = engine.manual_panic(
            &failing,
            t0 + std::time::Duration::from_secs(2),
            "test panic",
        );
        assert_eq!(panic_eff.events_emitted[0].event_type, "WIPE_FAILED");
        assert!(engine.protection.is_timer_armed());

        let lock_eff = engine
            .handle_lock_or_sleep(false, &failing, t0 + std::time::Duration::from_secs(3))
            .unwrap();
        assert_eq!(lock_eff.events_emitted[0].event_type, "WIPE_FAILED");
        assert!(engine.protection.is_timer_armed());
    }

    #[test]
    fn guarded_sequences_retry_clipper_winv_errors_and_settings_protection() {
        struct ScriptedBackend {
            live_seq: AtomicU32,
            shred_err: std::sync::Mutex<Option<String>>,
            winv_err: std::sync::Mutex<Option<String>>,
            shred_count: AtomicUsize,
            write_count: AtomicUsize,
        }
        impl ScriptedBackend {
            fn new(initial_seq: u32) -> Self {
                Self {
                    live_seq: AtomicU32::new(initial_seq),
                    shred_err: std::sync::Mutex::new(None),
                    winv_err: std::sync::Mutex::new(None),
                    shred_count: AtomicUsize::new(0),
                    write_count: AtomicUsize::new(0),
                }
            }
        }
        impl ClipboardBackend for ScriptedBackend {
            fn current_sequence(&self) -> u32 {
                self.live_seq.load(Ordering::SeqCst)
            }
            fn write_private(
                &self,
                _text: &str,
                expected_seq: Option<u32>,
            ) -> Result<Option<u32>, String> {
                if let Some(exp) = expected_seq {
                    if self.live_seq.load(Ordering::SeqCst) != exp {
                        return Ok(None);
                    }
                }
                self.write_count.fetch_add(1, Ordering::SeqCst);
                Ok(Some(self.live_seq.fetch_add(1, Ordering::SeqCst) + 1))
            }
            fn shred_private(&self, expected_seq: Option<u32>) -> Result<Option<Vec<u32>>, String> {
                if let Some(err) = self.shred_err.lock().unwrap().clone() {
                    return Err(err);
                }
                if let Some(exp) = expected_seq {
                    if self.live_seq.load(Ordering::SeqCst) != exp {
                        return Ok(None);
                    }
                }
                self.shred_count.fetch_add(1, Ordering::SeqCst);
                Ok(Some(vec![self.live_seq.fetch_add(1, Ordering::SeqCst) + 1]))
            }
            fn clear_win_v_history(&self) -> Result<(), String> {
                if let Some(err) = self.winv_err.lock().unwrap().clone() {
                    return Err(err);
                }
                Ok(())
            }
        }

        let dir = tempdir().unwrap();
        let paths = resolve_storage_paths(dir.path(), Some(dir.path()));
        let mut engine = CoreEngine::new(paths.clone());
        let backend = ScriptedBackend::new(10);
        let t0 = Instant::now();

        let make_snap = |text: String, seq: u32, offset_s: u64, owner: Option<ClipboardOwner>| {
            ClipboardSnapshot {
                text,
                sequence_number: seq,
                has_rich_format: false,
                foreground: ForegroundInfo {
                    hwnd: 1,
                    exe: "chrome.exe".to_string(),
                    pid: 100,
                    path: String::new(),
                },
                owner,
                captured_at: t0 + std::time::Duration::from_secs(offset_s),
            }
        };

        // 1. Таймер привязан к ревизии: после Snooze и нового копирования tick() не затирает новый элемент.
        backend.live_seq.store(10, Ordering::SeqCst);
        let secret = ["ghp_", &"A1b2C3".repeat(6)].concat();
        let eff_sec = engine.handle_clipboard_event(make_snap(secret, 10, 0, None), &backend, t0);
        assert!(eff_sec.protection.timer_armed);
        engine.start_snooze(5, t0 + std::time::Duration::from_secs(1));
        backend.live_seq.store(11, Ordering::SeqCst); // Пользователь скопировал другой текст при Snooze.
        let tick_outcome = engine.tick(&backend, t0 + std::time::Duration::from_secs(60));
        assert!(!engine.protection.is_timer_armed());
        assert_eq!(backend.shred_count.load(Ordering::SeqCst), 0);
        assert!(tick_outcome.expired_events.is_empty());
        engine.resume_snooze(t0 + std::time::Duration::from_secs(61));

        // 2. Устаревший снимок чистки URL не перезаписывает новый элемент и не пишет URL_CLEANED.
        backend.live_seq.store(21, Ordering::SeqCst);
        let stale_url = make_snap(
            "https://example.org/?utm_source=stale".to_string(),
            20,
            62,
            None,
        );
        let stale_eff = engine.handle_clipboard_event(
            stale_url,
            &backend,
            t0 + std::time::Duration::from_secs(62),
        );
        assert!(stale_eff.events_emitted.is_empty());
        assert_eq!(backend.write_count.load(Ordering::SeqCst), 0);

        // 3. Неудачный Anti-Clipper shred планирует повтор и затирает реквизит на следующем tick().
        let eth_a = format!("0x{}", "11".repeat(20));
        let eth_b = format!("0x{}", "22".repeat(20));
        let fg_owner = Some(ClipboardOwner {
            hwnd: 1,
            exe: "chrome.exe".to_string(),
            pid: 100,
            path: String::new(),
        });
        backend.live_seq.store(30, Ordering::SeqCst);
        engine.handle_clipboard_event(
            make_snap(eth_a, 30, 63, fg_owner),
            &backend,
            t0 + std::time::Duration::from_secs(63),
        );
        *backend.shred_err.lock().unwrap() = Some("busy".to_string());
        backend.live_seq.store(31, Ordering::SeqCst);
        let blocked = engine.handle_clipboard_event(
            make_snap(eth_b, 31, 64, None),
            &backend,
            t0 + std::time::Duration::from_secs(64),
        );
        assert!(blocked.wipe_error.is_some());
        *backend.shred_err.lock().unwrap() = None;
        let retry_tick = engine.tick(&backend, t0 + std::time::Duration::from_secs(65));
        assert_eq!(backend.shred_count.load(Ordering::SeqCst), 1);
        assert_eq!(retry_tick.expired_events[0].event_type, "CLIP_CLEARED");

        // 4. Ошибка очистки Win+V не даёт PANIC_FLUSH и возвращает wipe_error.
        *backend.winv_err.lock().unwrap() = Some("winrt unavailable".to_string());
        let panic_eff = engine.manual_panic(
            &backend,
            t0 + std::time::Duration::from_secs(66),
            "test panic",
        );
        assert_eq!(panic_eff.events_emitted[0].event_type, "WIPE_FAILED");
        assert!(panic_eff.wipe_error.is_some());

        // 5. Нечитаемый существующий файл настроек блокирует save_settings / toggle_option.
        let dir_locked = tempdir().unwrap();
        let locked_paths = resolve_storage_paths(dir_locked.path(), Some(dir_locked.path()));
        std::fs::create_dir_all(&locked_paths.settings_path).unwrap();
        let mut locked_engine = CoreEngine::new(locked_paths.clone());
        assert!(locked_engine.settings_load_error().is_some());
        assert!(locked_engine.toggle_option(OptionKey::CleanUrls).is_err());
        assert!(locked_paths.settings_path.is_dir());
    }

    #[test]
    fn zero_width_secret_detected_on_write_error_and_winv_retries_on_tick() {
        struct MixedBackend {
            live_seq: AtomicU32,
            winv_err: std::sync::Mutex<Option<String>>,
        }
        impl ClipboardBackend for MixedBackend {
            fn current_sequence(&self) -> u32 {
                self.live_seq.load(Ordering::SeqCst)
            }
            fn write_private(
                &self,
                _text: &str,
                _expected_seq: Option<u32>,
            ) -> Result<Option<u32>, String> {
                Err("write blocked".to_string())
            }
            fn shred_private(&self, expected_seq: Option<u32>) -> Result<Option<Vec<u32>>, String> {
                if let Some(exp) = expected_seq {
                    if self.live_seq.load(Ordering::SeqCst) != exp {
                        return Ok(None);
                    }
                }
                Ok(Some(vec![self.live_seq.fetch_add(1, Ordering::SeqCst) + 1]))
            }
            fn clear_win_v_history(&self) -> Result<(), String> {
                if let Some(err) = self.winv_err.lock().unwrap().clone() {
                    return Err(err);
                }
                Ok(())
            }
        }

        let dir = tempdir().unwrap();
        let paths = resolve_storage_paths(dir.path(), Some(dir.path()));
        let mut engine = CoreEngine::new(paths);
        let backend = MixedBackend {
            live_seq: AtomicU32::new(50),
            winv_err: std::sync::Mutex::new(Some("winrt busy".to_string())),
        };
        let t0 = Instant::now();

        // 1. write_private падает при чистке zero-width, но детектор всё равно находит секрет.
        let obfuscated = format!("ghp\u{200b}_{}", "A1b2C3".repeat(6));
        let eff = engine.handle_clipboard_event(
            ClipboardSnapshot {
                text: obfuscated,
                sequence_number: 50,
                has_rich_format: false,
                foreground: ForegroundInfo {
                    hwnd: 1,
                    exe: "chrome.exe".to_string(),
                    pid: 10,
                    path: String::new(),
                },
                owner: None,
                captured_at: t0,
            },
            &backend,
            t0,
        );
        assert!(eff.protection.timer_armed);
        assert_eq!(eff.events_emitted[0].event_type, "SECRET_FOUND");

        // 2. Таймер затирает буфер, Win+V сначала падает, затем успешно дочищается в tick().
        let first_tick = engine.tick(&backend, t0 + std::time::Duration::from_secs(60));
        assert_eq!(first_tick.expired_events[0].event_type, "WIPE_FAILED");
        *backend.winv_err.lock().unwrap() = None;
        let recovery_tick = engine.tick(&backend, t0 + std::time::Duration::from_secs(61));
        assert_eq!(recovery_tick.expired_events[0].event_type, "GHOST_WIPED");
    }

    #[test]
    fn lock_wipe_retries_with_sequence_guard_and_cancels_on_change() {
        struct LockRetryBackend {
            live_seq: AtomicU32,
            shred_err: std::sync::Mutex<Option<String>>,
            winv_err: std::sync::Mutex<Option<String>>,
            shred_calls: AtomicUsize,
            winv_calls: AtomicUsize,
        }
        impl ClipboardBackend for LockRetryBackend {
            fn current_sequence(&self) -> u32 {
                self.live_seq.load(Ordering::SeqCst)
            }
            fn write_private(
                &self,
                _text: &str,
                _expected_seq: Option<u32>,
            ) -> Result<Option<u32>, String> {
                Ok(Some(self.live_seq.fetch_add(1, Ordering::SeqCst) + 1))
            }
            fn shred_private(&self, expected_seq: Option<u32>) -> Result<Option<Vec<u32>>, String> {
                if let Some(err) = self.shred_err.lock().unwrap().clone() {
                    return Err(err);
                }
                if let Some(exp) = expected_seq {
                    if self.live_seq.load(Ordering::SeqCst) != exp {
                        return Ok(None);
                    }
                }
                self.shred_calls.fetch_add(1, Ordering::SeqCst);
                Ok(Some(vec![self.live_seq.fetch_add(1, Ordering::SeqCst) + 1]))
            }
            fn clear_win_v_history(&self) -> Result<(), String> {
                self.winv_calls.fetch_add(1, Ordering::SeqCst);
                if let Some(err) = self.winv_err.lock().unwrap().clone() {
                    return Err(err);
                }
                Ok(())
            }
        }

        let dir = tempdir().unwrap();
        let paths = resolve_storage_paths(dir.path(), Some(dir.path()));
        let mut engine = CoreEngine::new(paths);
        let backend = LockRetryBackend {
            live_seq: AtomicU32::new(70),
            shred_err: std::sync::Mutex::new(Some("busy".to_string())),
            winv_err: std::sync::Mutex::new(None),
            shred_calls: AtomicUsize::new(0),
            winv_calls: AtomicUsize::new(0),
        };
        let t0 = Instant::now();

        // Без взведённого таймера секрета lock/sleep сначала падает, но планирует повтор по ревизии 70.
        let lock_eff = engine.handle_lock_or_sleep(false, &backend, t0).unwrap();
        assert_eq!(lock_eff.events_emitted[0].event_type, "WIPE_FAILED");
        *backend.shred_err.lock().unwrap() = None;
        let retry_tick = engine.tick(&backend, t0 + std::time::Duration::from_secs(1));
        assert_eq!(backend.shred_calls.load(Ordering::SeqCst), 1);
        assert_eq!(retry_tick.expired_events[0].event_type, "LOCK_WIPE");

        // Если при сбое lock-зачистки буфер успел обновиться до новой ревизии, повтор отменяется без затирания.
        *backend.shred_err.lock().unwrap() = Some("busy".to_string());
        backend.live_seq.store(80, Ordering::SeqCst);
        let lock_eff2 = engine
            .handle_lock_or_sleep(true, &backend, t0 + std::time::Duration::from_secs(2))
            .unwrap();
        assert_eq!(lock_eff2.events_emitted[0].event_type, "WIPE_FAILED");
        *backend.shred_err.lock().unwrap() = None;
        backend.live_seq.store(81, Ordering::SeqCst);
        let cancel_tick = engine.tick(&backend, t0 + std::time::Duration::from_secs(3));
        assert_eq!(backend.shred_calls.load(Ordering::SeqCst), 1);
        assert!(cancel_tick.expired_events.is_empty());

        // Отключение wipe_on_lock_sleep до тика отменяет отложенный lock-повтор.
        *backend.shred_err.lock().unwrap() = Some("busy".to_string());
        backend.live_seq.store(90, Ordering::SeqCst);
        engine.handle_lock_or_sleep(false, &backend, t0 + std::time::Duration::from_secs(4));
        *backend.shred_err.lock().unwrap() = None;
        engine.settings.wipe_on_lock_sleep = false;
        let disabled_tick = engine.tick(&backend, t0 + std::time::Duration::from_secs(5));
        assert_eq!(backend.shred_calls.load(Ordering::SeqCst), 1);
        assert!(disabled_tick.expired_events.is_empty());

        // Если буфер очистился при блокировке сразу, а Win+V упал — повторяется ТОЛЬКО Win+V.
        engine.settings.wipe_on_lock_sleep = true;
        *backend.winv_err.lock().unwrap() = Some("winrt busy".to_string());
        let partial_eff = engine
            .handle_lock_or_sleep(false, &backend, t0 + std::time::Duration::from_secs(6))
            .unwrap();
        assert_eq!(partial_eff.events_emitted[0].event_type, "WIPE_FAILED");
        assert_eq!(backend.shred_calls.load(Ordering::SeqCst), 2);
        *backend.winv_err.lock().unwrap() = None;
        let winv_retry_tick = engine.tick(&backend, t0 + std::time::Duration::from_secs(7));
        assert_eq!(backend.shred_calls.load(Ordering::SeqCst), 2);
        assert_eq!(winv_retry_tick.expired_events[0].event_type, "GHOST_WIPED");
    }
}
