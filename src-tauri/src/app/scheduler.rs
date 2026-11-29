use crate::app::state::AppState;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

/// Запускает фоновый тикер, обновляющий обратный отсчёт таймера, паузу Snooze и трей.
pub fn spawn_scheduler(app: AppHandle) {
    thread::Builder::new()
        .name("ghostclip-scheduler".to_string())
        .spawn(move || loop {
            thread::sleep(Duration::from_secs(1));

            let state = app.state::<AppState>();
            if state.is_exit_requested() {
                break;
            }

            let now = Instant::now();
            let (tick_outcome, should_notify_wipe, tray_snapshot) = {
                let mut engine = state.engine.lock().expect("engine mutex");
                let outcome = engine.tick(&state.backend, now);
                let tray_snap = if outcome.tray_changed
                    || engine.protection.is_snoozed(now)
                    || engine.protection.is_timer_armed()
                {
                    Some(crate::app::tray::snapshot_tray_status(&engine, now))
                } else {
                    None
                };
                let wiped = outcome
                    .expired_events
                    .iter()
                    .any(|e| e.event_type == "GHOST_WIPED");
                (outcome, wiped, tray_snap)
            };

            if let Some(snap) = tray_snapshot {
                crate::app::tray::sync_tray_status_snapshot(&app, snap);
            }

            for evt in tick_outcome.expired_events {
                let _ = app.emit("event-added", evt);
            }
            if let Some(tick) = tick_outcome.emit_tick {
                let _ = app.emit("timer-tick", tick);
            }
            if tick_outcome.state_changed {
                state.emit_state_changed(&app);
            }
            if should_notify_wipe && app.get_webview_window("main").is_none() {
                let _ = app
                    .notification()
                    .builder()
                    .title("GhostClip Shield")
                    .body("Секрет уничтожен по истечении таймера.")
                    .show();
            }
        })
        .expect("не удалось запустить поток планировщика");
}
