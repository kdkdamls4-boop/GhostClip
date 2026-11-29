pub mod app;
pub mod core;
pub mod platform;

use crate::app::state::{AppState, MonitorEvent};
use crate::core::anti_clipper::ClipboardSnapshot;
use crate::platform::clipboard::{
    read_clipboard_revision_bounded, ClipboardReadError, ClipboardRevision,
};
use crate::platform::monitor::{pump_destroy_clipboard_once, MonitorCallbacks, MonitorHandle};
use crate::platform::process::{clipboard_owner_from_hwnd, get_foreground_info};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::TryLockError;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, RunEvent};

struct TauriMonitorCallbacks {
    app: AppHandle,
    tx: Sender<MonitorEvent>,
}

impl MonitorCallbacks for TauriMonitorCallbacks {
    fn on_clipboard_update(&self) {
        let _ = self.tx.send(MonitorEvent::ClipboardUpdate);
    }

    fn on_session_lock(&self) {
        let state = self.app.state::<AppState>();
        if !state.is_exit_requested() {
            state.lock_wipe_pending.store(true, Ordering::SeqCst);
        }
        let _ = self.tx.send(MonitorEvent::SessionLock);
    }

    fn on_power_suspend(&self) {
        let state = self.app.state::<AppState>();
        if state.is_exit_requested() {
            return;
        }

        // Выполняем зачистку синхронно в пределах 800мс до подтверждения PBT_APMSUSPEND,
        // минуя очередь ClipboardUpdate. Поток монитора владеет APP_CLIPBOARD_HWND.
        let deadline = Instant::now() + Duration::from_millis(800);
        loop {
            match state.engine.try_lock() {
                Ok(mut engine) => {
                    let effects = engine.handle_lock_or_sleep(true, &state.backend, Instant::now());
                    drop(engine);
                    if let Some(eff) = effects {
                        let app_for_ui = self.app.clone();
                        let _ = std::thread::Builder::new()
                            .name("ghostclip-suspend-ui".to_string())
                            .spawn(move || {
                                app_for_ui
                                    .state::<AppState>()
                                    .dispatch_effects(&app_for_ui, eff);
                            });
                    }
                    return;
                }
                Err(TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        eprintln!(
                            "GhostClip: зачистка перед сном не уложилась в 800мс, ставим приоритетный флаг"
                        );
                        state.suspend_wipe_pending.store(true, Ordering::SeqCst);
                        let _ = self.tx.send(MonitorEvent::PowerSuspend);
                        return;
                    }
                    pump_destroy_clipboard_once();
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(TryLockError::Poisoned(_)) => return,
            }
        }
    }
}

fn run_wipe_for_event(app: &AppHandle, state: &AppState, is_sleep: bool) {
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .handle_lock_or_sleep(is_sleep, &state.backend, Instant::now());
    if let Some(eff) = effects {
        state.dispatch_effects(app, eff);
    }
}

fn run_priority_wipes(app: &AppHandle, state: &AppState) -> bool {
    let mut ran = false;
    if state.suspend_wipe_pending.swap(false, Ordering::SeqCst) {
        run_wipe_for_event(app, state, true);
        ran = true;
    }
    if state.lock_wipe_pending.swap(false, Ordering::SeqCst) {
        run_wipe_for_event(app, state, false);
        ran = true;
    }
    ran
}

fn has_priority_wipe(state: &AppState) -> bool {
    state.suspend_wipe_pending.load(Ordering::SeqCst)
        || state.lock_wipe_pending.load(Ordering::SeqCst)
}

fn process_clipboard_revision(app: &AppHandle, state: &AppState, rev: ClipboardRevision) {
    let snapshot = ClipboardSnapshot {
        text: rev.text,
        sequence_number: rev.sequence_number,
        has_rich_format: rev.has_rich_format,
        foreground: get_foreground_info(),
        owner: clipboard_owner_from_hwnd(rev.owner_hwnd),
        captured_at: Instant::now(),
    };
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .handle_clipboard_event(snapshot, &state.backend, Instant::now());
    state.dispatch_effects(app, effects);
}

fn spawn_monitor_event_worker(
    app: AppHandle,
    rx: Receiver<MonitorEvent>,
    worker_tx: Sender<MonitorEvent>,
) {
    std::thread::Builder::new()
        .name("ghostclip-event-worker".to_string())
        .spawn(move || {
            while let Ok(evt) = rx.recv() {
                let state = app.state::<AppState>();
                if state.is_exit_requested() {
                    break;
                }
                let _ = run_priority_wipes(&app, &state);
                match evt {
                    MonitorEvent::ClipboardUpdate => {
                        let mut rev_opt = None;
                        for attempt in 0..3 {
                            if has_priority_wipe(&state) {
                                break;
                            }
                            let late_tx = worker_tx.clone();
                            match read_clipboard_revision_bounded(
                                Duration::from_millis(1200),
                                move |late_res| {
                                    if let Ok(rev) = late_res {
                                        let _ = late_tx
                                            .send(MonitorEvent::LateClipboardRevision(rev));
                                    }
                                },
                            ) {
                                Ok(rev) => {
                                    rev_opt = Some(rev);
                                    break;
                                }
                                Err(ClipboardReadError::RenderTimeout) => {
                                    eprintln!(
                                        "GhostClip: чтение буфера превысило 1200мс (delayed rendering); результат будет обработан по готовности"
                                    );
                                    break;
                                }
                                Err(ClipboardReadError::Busy(_) | ClipboardReadError::Other(_)) => {
                                    if state.is_exit_requested() || attempt == 2 {
                                        break;
                                    }
                                    std::thread::sleep(std::time::Duration::from_millis(80));
                                }
                            }
                        }
                        if run_priority_wipes(&app, &state) {
                            continue;
                        }
                        let Some(rev) = rev_opt else {
                            continue;
                        };
                        process_clipboard_revision(&app, &state, rev);
                    }
                    MonitorEvent::LateClipboardRevision(rev) => {
                        process_clipboard_revision(&app, &state, rev);
                    }
                    MonitorEvent::SessionLock => {
                        if state.lock_wipe_pending.swap(false, Ordering::SeqCst) {
                            run_wipe_for_event(&app, &state, false);
                        }
                    }
                    MonitorEvent::PowerSuspend => {
                        if state.suspend_wipe_pending.swap(false, Ordering::SeqCst) {
                            run_wipe_for_event(&app, &state, true);
                        }
                    }
                    MonitorEvent::Shutdown => break,
                }
            }
        })
        .expect("не удалось запустить обработчик событий буфера");
}

pub fn run() {
    let start_minimized = std::env::args().any(|arg| arg == "--minimized");
    let app_state = AppState::initialize();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let launched_minimized = argv.iter().any(|arg| arg == "--minimized");
            if !launched_minimized {
                crate::app::window::spawn_ensure_main_window(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(["--minimized"])
                .app_name("GhostClipShield")
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            crate::app::commands::get_full_state,
            crate::app::commands::toggle_option,
            crate::app::commands::set_timer_seconds,
            crate::app::commands::clear_clipboard,
            crate::app::commands::panic,
            crate::app::commands::snooze,
            crate::app::commands::resume_protection,
            crate::app::commands::restore_clipper_original,
            crate::app::commands::dismiss_clipper_alert,
            crate::app::commands::list_running_processes,
            crate::app::commands::upsert_app_policy,
            crate::app::commands::remove_app_policy,
            crate::app::commands::validate_regex,
            crate::app::commands::upsert_custom_rule,
            crate::app::commands::remove_custom_rule,
            crate::app::commands::set_panic_hotkey,
            crate::app::commands::set_autostart,
            crate::app::commands::open_data_folder,
            crate::app::commands::open_log_file,
            crate::app::commands::minimize_to_tray,
            crate::app::commands::quit_app,
            crate::app::commands::sandbox_run,
            crate::app::commands::sandbox_simulate_clipper,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let (tx, rx) = mpsc::channel::<MonitorEvent>();
            spawn_monitor_event_worker(handle.clone(), rx, tx.clone());
            *handle
                .state::<AppState>()
                .event_worker_tx
                .lock()
                .expect("worker tx mutex") = Some(tx.clone());

            let (initial_hotkey, monitor_handle) = {
                let state = handle.state::<AppState>();
                let engine = state.engine.lock().expect("engine mutex");
                crate::app::tray::setup_tray(&handle, &engine).map_err(std::io::Error::other)?;
                let hotkey = engine.settings.panic_hotkey.clone();
                let monitor = MonitorHandle::start(TauriMonitorCallbacks {
                    app: handle.clone(),
                    tx,
                })
                .map_err(std::io::Error::other)?;
                (hotkey, monitor)
            };

            *handle
                .state::<AppState>()
                .monitor
                .lock()
                .expect("monitor mutex") = Some(monitor_handle);

            crate::app::hotkey::register_initial_hotkey(&handle, &initial_hotkey);
            crate::app::scheduler::spawn_scheduler(handle.clone());

            if !start_minimized {
                crate::app::window::ensure_main_window(&handle).map_err(std::io::Error::other)?;
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("ошибка сборки приложения GhostClip");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let state = app_handle.state::<AppState>();
            if !state.is_exit_requested() {
                api.prevent_exit();
            }
        }
    });
}
