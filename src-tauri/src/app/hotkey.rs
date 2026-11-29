use crate::app::state::AppState;
use crate::core::events::HotkeyStatusDto;
use crate::core::settings::DEFAULT_PANIC_HOTKEY;
use std::time::Instant;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Регистрирует глобальный хоткей паники; при сбое пытается зарегистрировать `DEFAULT_PANIC_HOTKEY`.
pub fn register_initial_hotkey(app: &AppHandle, accelerator: &str) {
    let state = app.state::<AppState>();
    let next_status = match bind_shortcut(app, accelerator) {
        Ok(()) => HotkeyStatusDto {
            accelerator: accelerator.to_string(),
            registered: true,
            error: None,
        },
        Err(err) => {
            if !accelerator.eq_ignore_ascii_case(DEFAULT_PANIC_HOTKEY)
                && bind_shortcut(app, DEFAULT_PANIC_HOTKEY).is_ok()
            {
                let menu_snapshot = {
                    let mut engine = state.engine.lock().expect("engine mutex");
                    engine.settings.panic_hotkey = DEFAULT_PANIC_HOTKEY.to_string();
                    let _ = engine.save_settings();
                    crate::app::tray::snapshot_tray_menu(&engine, Instant::now())
                };
                crate::app::tray::sync_tray_menu_snapshot(app, menu_snapshot);
                HotkeyStatusDto {
                    accelerator: DEFAULT_PANIC_HOTKEY.to_string(),
                    registered: true,
                    error: Some(format!(
                        "Не удалось зарегистрировать «{accelerator}» ({err}); восстановлен хоткей по умолчанию {DEFAULT_PANIC_HOTKEY}"
                    )),
                }
            } else {
                HotkeyStatusDto {
                    accelerator: accelerator.to_string(),
                    registered: false,
                    error: Some(err),
                }
            }
        }
    };
    *state.hotkey.lock().expect("hotkey mutex") = next_status;
}

fn restore_previous_hotkey(app: &AppHandle, state: &AppState, prev_status: &HotkeyStatusDto) {
    if prev_status.registered && !prev_status.accelerator.is_empty() {
        if let Err(rollback_err) = bind_shortcut(app, &prev_status.accelerator) {
            *state.hotkey.lock().expect("hotkey mutex") = HotkeyStatusDto {
                accelerator: prev_status.accelerator.clone(),
                registered: false,
                error: Some(format!(
                    "Не удалось восстановить прежний хоткей: {rollback_err}"
                )),
            };
            state.emit_state_changed(app);
        }
    }
}

/// Меняет глобальный хоткей паники с автоматическим откатом на предыдущий при ошибке ОС.
pub fn update_panic_hotkey(
    app: &AppHandle,
    new_accelerator: &str,
) -> Result<HotkeyStatusDto, String> {
    let trimmed = new_accelerator.trim();
    if trimmed.is_empty() {
        return Err("Комбинация клавиш не может быть пустой".to_string());
    }

    let state = app.state::<AppState>();
    let prev_status = state.hotkey_status();

    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    match bind_shortcut(app, trimmed) {
        Ok(()) => {
            let save_result = {
                let mut engine = state.engine.lock().expect("engine mutex");
                let prev_hotkey = engine.settings.panic_hotkey.clone();
                engine.settings.panic_hotkey = trimmed.to_string();
                match engine.save_settings() {
                    Ok(()) => Ok(crate::app::tray::snapshot_tray_menu(
                        &engine,
                        Instant::now(),
                    )),
                    Err(err) => {
                        engine.settings.panic_hotkey = prev_hotkey;
                        Err(err)
                    }
                }
            };
            let menu_snapshot = match save_result {
                Ok(snap) => snap,
                Err(save_err) => {
                    let _ = manager.unregister_all();
                    restore_previous_hotkey(app, &state, &prev_status);
                    return Err(save_err);
                }
            };
            crate::app::tray::sync_tray_menu_snapshot(app, menu_snapshot);
            let next_status = HotkeyStatusDto {
                accelerator: trimmed.to_string(),
                registered: true,
                error: None,
            };
            *state.hotkey.lock().expect("hotkey mutex") = next_status.clone();
            state.emit_state_changed(app);
            Ok(next_status)
        }
        Err(err) => {
            // Откатываемся на прежнюю рабочую комбинацию.
            restore_previous_hotkey(app, &state, &prev_status);
            Err(format!(
                "Не удалось назначить «{trimmed}» (возможно, занято другим приложением): {err}"
            ))
        }
    }
}

fn bind_shortcut(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let accel_owned = accelerator.to_string();
    app.global_shortcut()
        .on_shortcut(accelerator, move |app_handle, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let state = app_handle.state::<AppState>();
                let detail = format!("Глобальный хоткей {accel_owned}");
                let effects = state.engine.lock().expect("engine mutex").manual_panic(
                    &state.backend,
                    Instant::now(),
                    &detail,
                );
                state.dispatch_effects(app_handle, effects);
            }
        })
        .map_err(|e| e.to_string())
}
