use crate::core::engine::{ClipboardBackend, CoreEngine, PipelineSideEffects};
use crate::core::events::{FullStateSnapshot, HotkeyStatusDto, StateChangedEvent};
use crate::core::paths::resolve_runtime_paths;
use crate::core::settings::DEFAULT_PANIC_HOTKEY;
use crate::platform::clipboard::{
    get_clipboard_sequence_number, shred_clipboard_private_if_seq, write_text_private_if_seq,
};
use crate::platform::monitor::MonitorHandle;
use crate::platform::winrt_worker::WinrtWorker;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_notification::NotificationExt;

/// События, передаваемые из Win32 WndProc или потока чтения в рабочий поток без блокировки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorEvent {
    ClipboardUpdate,
    LateClipboardRevision(crate::platform::clipboard::ClipboardRevision),
    SessionLock,
    PowerSuspend,
    Shutdown,
}

/// Реализация `ClipboardBackend` поверх Win32/WinRT.
pub struct Win32ClipboardBackend {
    pub winrt: Arc<WinrtWorker>,
}

impl ClipboardBackend for Win32ClipboardBackend {
    fn current_sequence(&self) -> u32 {
        get_clipboard_sequence_number()
    }

    fn write_private(&self, text: &str, expected_seq: Option<u32>) -> Result<Option<u32>, String> {
        write_text_private_if_seq(text, expected_seq)
    }

    fn shred_private(&self, expected_seq: Option<u32>) -> Result<Option<Vec<u32>>, String> {
        shred_clipboard_private_if_seq(expected_seq)
    }

    fn clear_win_v_history(&self) -> Result<(), String> {
        self.winrt
            .clear_history_sync_timeout(Duration::from_millis(600))
    }
}

/// Общее состояние Tauri-оболочки GhostClip Shield.
pub struct AppState {
    pub engine: Mutex<CoreEngine>,
    pub backend: Win32ClipboardBackend,
    pub winrt: Arc<WinrtWorker>,
    pub monitor: Mutex<Option<MonitorHandle>>,
    pub event_worker_tx: Mutex<Option<Sender<MonitorEvent>>>,
    pub suspend_wipe_pending: AtomicBool,
    pub lock_wipe_pending: AtomicBool,
    pub exit_requested_by_user: AtomicBool,
    pub hotkey: Mutex<HotkeyStatusDto>,
}

impl AppState {
    pub fn initialize() -> Self {
        let paths = resolve_runtime_paths();
        let engine = CoreEngine::new(paths);
        let initial_hotkey = engine.settings.panic_hotkey.clone();
        let winrt = Arc::new(WinrtWorker::start());
        let backend = Win32ClipboardBackend {
            winrt: Arc::clone(&winrt),
        };

        Self {
            engine: Mutex::new(engine),
            backend,
            winrt,
            monitor: Mutex::new(None),
            event_worker_tx: Mutex::new(None),
            suspend_wipe_pending: AtomicBool::new(false),
            lock_wipe_pending: AtomicBool::new(false),
            exit_requested_by_user: AtomicBool::new(false),
            hotkey: Mutex::new(HotkeyStatusDto {
                accelerator: if initial_hotkey.is_empty() {
                    DEFAULT_PANIC_HOTKEY.to_string()
                } else {
                    initial_hotkey
                },
                registered: false,
                error: None,
            }),
        }
    }

    pub fn is_exit_requested(&self) -> bool {
        self.exit_requested_by_user.load(Ordering::SeqCst)
    }

    pub fn mark_exit_requested(&self) {
        self.exit_requested_by_user.store(true, Ordering::SeqCst);
    }

    pub fn hotkey_status(&self) -> HotkeyStatusDto {
        self.hotkey.lock().expect("hotkey mutex poisoned").clone()
    }

    pub fn is_autostart_enabled(app: &AppHandle) -> bool {
        app.autolaunch().is_enabled().unwrap_or(false)
    }

    pub fn full_state_snapshot(&self, app: &AppHandle) -> FullStateSnapshot {
        let now = Instant::now();
        let hotkey = self.hotkey_status();
        let autostart = Self::is_autostart_enabled(app);
        self.engine
            .lock()
            .expect("engine mutex poisoned")
            .full_state_snapshot(now, hotkey, autostart)
    }

    pub fn emit_state_changed(&self, app: &AppHandle) {
        if app
            .get_webview_window(crate::app::window::MAIN_WINDOW_LABEL)
            .is_none()
        {
            return;
        }
        let payload: StateChangedEvent = {
            let now = Instant::now();
            let hotkey = self.hotkey_status();
            let autostart = Self::is_autostart_enabled(app);
            self.engine
                .lock()
                .expect("engine mutex poisoned")
                .state_changed_payload(now, hotkey, autostart)
        };
        let _ = app.emit("state-changed", payload);
    }

    /// Применяет побочные эффекты конвейера: события в UI, трей, уведомления и автоподъём окна.
    pub fn dispatch_effects(&self, app: &AppHandle, effects: PipelineSideEffects) {
        for event in &effects.events_emitted {
            let _ = app.emit("event-added", event.clone());
        }

        if let Some(alert) = &effects.clipper_alert {
            let _ = app.emit("clipper-alert", alert.clone());

            if effects.send_system_alert_notification && app.get_webview_window("main").is_none() {
                let body = format!(
                    "{}: {} → {} ({})",
                    alert.kind_label,
                    alert.original_masked,
                    alert.spoofed_masked,
                    alert.owner_summary
                );
                let _ = app
                    .notification()
                    .builder()
                    .title("GhostClip Anti-Clipper: подмена заблокирована!")
                    .body(body)
                    .show();
            }

            if effects.open_window_on_alert {
                crate::app::window::spawn_ensure_main_window(app);
            }
        }

        if effects.state_changed {
            self.emit_state_changed(app);
        }

        let tray_snapshot = {
            let engine_guard = self.engine.lock().expect("engine mutex poisoned");
            crate::app::tray::snapshot_tray_status(&engine_guard, Instant::now())
        };
        crate::app::tray::sync_tray_status_snapshot(app, tray_snapshot);
    }
}
