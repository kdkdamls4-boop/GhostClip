use crate::app::state::{AppState, MonitorEvent};
use crate::core::detector::validate_custom_regex;
use crate::core::events::{
    FullStateSnapshot, HotkeyStatusDto, RegexValidationResult, RunningProcessInfo,
    SandboxRunResult, SandboxScenario,
};
use crate::core::settings::{AppPolicy, CustomRule, OptionKey};
use std::time::Instant;
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_opener::OpenerExt;

/// Выполняет корректное завершение приложения: закрытие окна, останов воркера, монитора и выход.
pub fn perform_graceful_quit(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.mark_exit_requested();
    let _ = crate::app::window::destroy_main_window(app);

    if let Some(tx) = state
        .event_worker_tx
        .lock()
        .expect("worker tx mutex")
        .take()
    {
        let _ = tx.send(MonitorEvent::Shutdown);
    }

    if let Some(mut monitor) = state.monitor.lock().expect("monitor mutex").take() {
        monitor.shutdown();
    }

    app.exit(0);
}

#[tauri::command]
pub fn get_full_state(app: AppHandle, state: tauri::State<'_, AppState>) -> FullStateSnapshot {
    state.full_state_snapshot(&app)
}

#[tauri::command]
pub fn toggle_option(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    key: OptionKey,
) -> Result<bool, String> {
    let (new_value, menu_snapshot) = {
        let mut engine = state.engine.lock().expect("engine mutex");
        let val = engine.toggle_option(key)?;
        let snap = crate::app::tray::snapshot_tray_menu(&engine, Instant::now());
        (val, snap)
    };
    crate::app::tray::sync_tray_menu_snapshot(&app, menu_snapshot);
    state.emit_state_changed(&app);
    Ok(new_value)
}

#[tauri::command]
pub fn set_timer_seconds(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    seconds: u32,
) -> Result<u32, String> {
    let val = {
        let mut engine = state.engine.lock().expect("engine mutex");
        engine.set_timer_seconds(seconds)?
    };
    state.emit_state_changed(&app);
    Ok(val)
}

#[tauri::command]
pub fn clear_clipboard(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .manual_clear(&state.backend, Instant::now());
    let err = effects.wipe_error.clone();
    state.dispatch_effects(&app, effects);
    match err {
        Some(msg) => Err(msg),
        None => Ok(()),
    }
}

#[tauri::command]
pub fn panic(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let effects = state.engine.lock().expect("engine mutex").manual_panic(
        &state.backend,
        Instant::now(),
        "Полная зачистка из окна",
    );
    let err = effects.wipe_error.clone();
    state.dispatch_effects(&app, effects);
    match err {
        Some(msg) => Err(msg),
        None => Ok(()),
    }
}

#[tauri::command]
pub fn snooze(app: AppHandle, state: tauri::State<'_, AppState>, minutes: u32) {
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .start_snooze(minutes, Instant::now());
    state.dispatch_effects(&app, effects);
}

#[tauri::command]
pub fn resume_protection(app: AppHandle, state: tauri::State<'_, AppState>) {
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .resume_snooze(Instant::now());
    state.dispatch_effects(&app, effects);
}

#[tauri::command]
pub fn restore_clipper_original(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .restore_clipper_original(&state.backend, Instant::now())?;
    state.dispatch_effects(&app, effects);
    state.emit_state_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn dismiss_clipper_alert(app: AppHandle, state: tauri::State<'_, AppState>) {
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .dismiss_clipper_alert(Instant::now());
    state.dispatch_effects(&app, effects);
    state.emit_state_changed(&app);
}

#[tauri::command]
pub fn list_running_processes() -> Vec<RunningProcessInfo> {
    crate::platform::process::list_running_processes()
}

#[tauri::command]
pub fn upsert_app_policy(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    policy: AppPolicy,
) -> Result<(), String> {
    {
        let mut engine = state.engine.lock().expect("engine mutex");
        engine.upsert_app_policy(policy)?;
    }
    state.emit_state_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn remove_app_policy(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    exe: String,
) -> Result<bool, String> {
    let removed = {
        let mut engine = state.engine.lock().expect("engine mutex");
        engine.remove_app_policy(&exe)?
    };
    state.emit_state_changed(&app);
    Ok(removed)
}

#[tauri::command]
pub fn validate_regex(pattern: String) -> RegexValidationResult {
    match validate_custom_regex(&pattern) {
        Ok(_) => RegexValidationResult {
            valid: true,
            error: None,
        },
        Err(err) => RegexValidationResult {
            valid: false,
            error: Some(err),
        },
    }
}

#[tauri::command]
pub fn upsert_custom_rule(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    rule: CustomRule,
) -> Result<(), String> {
    {
        let mut engine = state.engine.lock().expect("engine mutex");
        engine.upsert_custom_rule(rule)?;
    }
    state.emit_state_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn remove_custom_rule(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let removed = {
        let mut engine = state.engine.lock().expect("engine mutex");
        engine.remove_custom_rule(&id)?
    };
    state.emit_state_changed(&app);
    Ok(removed)
}

#[tauri::command]
pub fn set_panic_hotkey(app: AppHandle, accelerator: String) -> Result<HotkeyStatusDto, String> {
    crate::app::hotkey::update_panic_hotkey(&app, &accelerator)
}

#[tauri::command]
pub fn set_autostart(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("Не удалось включить автозапуск: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("Не удалось отключить автозапуск: {e}"))?;
    }
    let current = manager.is_enabled().unwrap_or(enabled);
    state.emit_state_changed(&app);
    Ok(current)
}

#[tauri::command]
pub fn open_data_folder(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let data_dir = {
        let engine = state.engine.lock().expect("engine mutex");
        engine.paths.data_dir.clone()
    };
    let _ = std::fs::create_dir_all(&data_dir);
    app.opener()
        .open_path(data_dir.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| format!("Не удалось открыть папку данных: {e}"))
}

#[tauri::command]
pub fn open_log_file(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let log_path = {
        let engine = state.engine.lock().expect("engine mutex");
        engine.paths.log_path.clone()
    };
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !log_path.exists() {
        let _ = std::fs::write(&log_path, "");
    }
    app.opener()
        .open_path(log_path.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|e| format!("Не удалось открыть журнал: {e}"))
}

#[tauri::command]
pub fn minimize_to_tray(app: AppHandle) -> Result<(), String> {
    crate::app::window::destroy_main_window(&app)
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    perform_graceful_quit(&app);
}

#[tauri::command]
pub fn sandbox_run(
    state: tauri::State<'_, AppState>,
    scenario: SandboxScenario,
) -> Result<SandboxRunResult, String> {
    state
        .engine
        .lock()
        .expect("engine mutex")
        .prepare_for_sandbox(false);
    crate::app::sandbox::run_sandbox_scenario(scenario)
}

#[tauri::command]
pub fn sandbox_simulate_clipper(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let tray_snapshot = {
        let mut engine = state.engine.lock().expect("engine mutex");
        engine.prepare_for_sandbox(true);
        crate::app::tray::snapshot_tray_status(&engine, Instant::now())
    };
    crate::app::tray::sync_tray_status_snapshot(&app, tray_snapshot);
    state.emit_state_changed(&app);
    crate::app::sandbox::simulate_clipper_attack()
}
