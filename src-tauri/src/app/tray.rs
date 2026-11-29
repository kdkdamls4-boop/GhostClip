use crate::app::state::AppState;
use crate::core::engine::CoreEngine;
use crate::core::protection::TrayVisualState;
use crate::core::settings::OptionKey;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{
    image::Image,
    menu::{
        CheckMenuItem, CheckMenuItemBuilder, Menu, MenuBuilder, MenuItem, PredefinedMenuItem,
        SubmenuBuilder,
    },
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
};

pub const TRAY_ID: &str = "ghostclip-tray";

/// Лёгкий снимок состояния трея (снимается под `engine.lock()`, применяется строго вне блокировки).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayStatusSnapshot {
    pub visual: TrayVisualState,
    pub tooltip: String,
    pub is_snoozed: bool,
}

/// Полный снимок меню трея (8 флагов модулей + строка хоткея + статус).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuSnapshot {
    pub status: TrayStatusSnapshot,
    pub panic_hotkey: String,
    pub clean_urls: bool,
    pub clean_zero_width: bool,
    pub detect_secrets: bool,
    pub auto_shred_timer: bool,
    pub shred_win_v: bool,
    pub anti_clipper: bool,
    pub wipe_on_lock_sleep: bool,
    pub audit_logging: bool,
}

/// Дескрипторы иконки трея и динамических пунктов меню.
pub struct TrayHandles {
    pub tray: TrayIcon<Wry>,
    pub panic_item: MenuItem<Wry>,
    pub resume_item: MenuItem<Wry>,
    pub mod_clean_urls: CheckMenuItem<Wry>,
    pub mod_clean_zw: CheckMenuItem<Wry>,
    pub mod_detect_secrets: CheckMenuItem<Wry>,
    pub mod_auto_timer: CheckMenuItem<Wry>,
    pub mod_shred_winv: CheckMenuItem<Wry>,
    pub mod_anti_clipper: CheckMenuItem<Wry>,
    pub mod_lock_sleep: CheckMenuItem<Wry>,
    pub mod_audit_log: CheckMenuItem<Wry>,
    last_visual: Mutex<Option<TrayVisualState>>,
    last_tooltip: Mutex<String>,
    last_snoozed: Mutex<bool>,
}

/// Программно рисует RGBA 32×32 иконку щита для выбранного состояния защиты.
pub fn render_shield_icon(state: TrayVisualState) -> Image<'static> {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];

    let (fill, border, inner) = match state {
        TrayVisualState::Active => (
            [70, 163, 136, 255],
            [122, 209, 183, 255],
            [232, 236, 242, 255],
        ),
        TrayVisualState::TimerArmed => (
            [212, 154, 69, 255],
            [232, 188, 118, 255],
            [250, 244, 232, 255],
        ),
        TrayVisualState::Snoozed => (
            [110, 118, 132, 255],
            [156, 164, 178, 255],
            [226, 230, 236, 255],
        ),
        TrayVisualState::ClipperAlert => (
            [212, 80, 93, 255],
            [240, 146, 156, 255],
            [252, 236, 238, 255],
        ),
    };

    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 - 15.5) / 12.5;
            let ny = (y as f32 - 4.0) / 24.0;
            if !(0.0..=1.0).contains(&ny) {
                continue;
            }
            let half_width = if ny < 0.45 {
                0.88 - 0.08 * (ny / 0.45)
            } else {
                0.80 * (1.0 - ((ny - 0.45) / 0.55).powf(1.35))
            };
            let ax = nx.abs();
            if ax <= half_width {
                let is_border = ax > (half_width - 0.14) || ny < 0.08;
                let is_emblem = (ax < 0.16 && (0.28..=0.72).contains(&ny))
                    || (ny > 0.44 && ny < 0.56 && ax < 0.36);

                let color = if is_border {
                    border
                } else if is_emblem {
                    inner
                } else {
                    fill
                };

                let idx = (y * size + x) * 4;
                rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }

    Image::new_owned(rgba, size as u32, size as u32)
}

fn build_tooltip(engine: &CoreEngine, state: TrayVisualState, now: Instant) -> String {
    match state {
        TrayVisualState::ClipperAlert => "GhostClip — Перехвачена попытка подмены".to_string(),
        TrayVisualState::Snoozed => {
            let rem = engine.protection.remaining_snooze_sec(now);
            format!(
                "GhostClip — Защита на паузе ({:02}:{:02})",
                rem / 60,
                rem % 60
            )
        }
        TrayVisualState::TimerArmed => {
            let rem = engine.protection.remaining_timer_sec(now);
            format!("GhostClip — Очистка секрета через {rem} с")
        }
        TrayVisualState::Active => "GhostClip — Защита активна".to_string(),
    }
}

/// Инициализирует иконку и контекстное меню системного трея.
pub fn setup_tray(app: &AppHandle, engine: &CoreEngine) -> Result<(), String> {
    let settings = &engine.settings;

    let open_item = MenuItem::with_id(app, "open", "Открыть окно", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let clear_item = MenuItem::with_id(app, "clear", "Очистить буфер", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let panic_item = MenuItem::with_id(
        app,
        "panic",
        format!("Полная зачистка ({})", settings.panic_hotkey),
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;

    let snooze_5 = MenuItem::with_id(app, "snooze_5", "Пауза 5 мин", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let snooze_15 = MenuItem::with_id(app, "snooze_15", "Пауза 15 мин", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let resume_item = MenuItem::with_id(app, "resume", "Возобновить защиту", false, None::<&str>)
        .map_err(|e| e.to_string())?;

    let mod_clean_urls = CheckMenuItemBuilder::with_id("toggle_clean_urls", "Очистка ссылок")
        .checked(settings.clean_urls)
        .build(app)
        .map_err(|e| e.to_string())?;
    let mod_clean_zw = CheckMenuItemBuilder::with_id("toggle_clean_zero_width", "Скрытые символы")
        .checked(settings.clean_zero_width)
        .build(app)
        .map_err(|e| e.to_string())?;
    let mod_detect_secrets =
        CheckMenuItemBuilder::with_id("toggle_detect_secrets", "Поиск секретов")
            .checked(settings.detect_secrets)
            .build(app)
            .map_err(|e| e.to_string())?;
    let mod_auto_timer =
        CheckMenuItemBuilder::with_id("toggle_auto_shred_timer", "Автоочистка секретов")
            .checked(settings.auto_shred_timer)
            .build(app)
            .map_err(|e| e.to_string())?;
    let mod_anti_clipper =
        CheckMenuItemBuilder::with_id("toggle_anti_clipper", "Защита от подмены")
            .checked(settings.anti_clipper)
            .build(app)
            .map_err(|e| e.to_string())?;
    let mod_shred_winv =
        CheckMenuItemBuilder::with_id("toggle_shred_win_v", "Очистка истории Win+V")
            .checked(settings.shred_win_v)
            .build(app)
            .map_err(|e| e.to_string())?;
    let mod_lock_sleep =
        CheckMenuItemBuilder::with_id("toggle_wipe_on_lock_sleep", "Очистка при блокировке")
            .checked(settings.wipe_on_lock_sleep)
            .build(app)
            .map_err(|e| e.to_string())?;
    let mod_audit_log = CheckMenuItemBuilder::with_id("toggle_audit_logging", "Журнал событий")
        .checked(settings.audit_logging)
        .build(app)
        .map_err(|e| e.to_string())?;

    let modules_submenu = SubmenuBuilder::new(app, "Модули защиты")
        .items(&[
            &mod_clean_urls,
            &mod_clean_zw,
            &mod_detect_secrets,
            &mod_auto_timer,
            &mod_anti_clipper,
            &mod_shred_winv,
            &mod_lock_sleep,
            &mod_audit_log,
        ])
        .build()
        .map_err(|e| e.to_string())?;

    let quit_item = MenuItem::with_id(app, "quit", "Завершить работу", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let sep1 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let sep2 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let sep3 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;

    let menu: Menu<Wry> = MenuBuilder::new(app)
        .items(&[
            &open_item,
            &clear_item,
            &panic_item,
            &sep1,
            &snooze_5,
            &snooze_15,
            &resume_item,
            &sep2,
            &modules_submenu,
            &sep3,
            &quit_item,
        ])
        .build()
        .map_err(|e| e.to_string())?;

    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(render_shield_icon(TrayVisualState::Active))
        .tooltip("GhostClip — Защита активна")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::app::window::spawn_ensure_main_window(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| {
            handle_tray_menu_event(app, event.id().as_ref());
        })
        .build(app)
        .map_err(|e| format!("Ошибка создания иконки трея: {e}"))?;

    app.manage(TrayHandles {
        tray,
        panic_item,
        resume_item,
        mod_clean_urls,
        mod_clean_zw,
        mod_detect_secrets,
        mod_auto_timer,
        mod_shred_winv,
        mod_anti_clipper,
        mod_lock_sleep,
        mod_audit_log,
        last_visual: Mutex::new(Some(TrayVisualState::Active)),
        last_tooltip: Mutex::new("GhostClip — Защита активна".to_string()),
        last_snoozed: Mutex::new(false),
    });

    Ok(())
}

fn handle_tray_menu_event(app: &AppHandle, id: &str) {
    match id {
        "open" => {
            crate::app::window::spawn_ensure_main_window(app);
        }
        "clear" => {
            let state = app.state::<AppState>();
            let effects = state
                .engine
                .lock()
                .expect("engine mutex")
                .manual_clear(&state.backend, Instant::now());
            state.dispatch_effects(app, effects);
        }
        "panic" => {
            let state = app.state::<AppState>();
            let effects = state.engine.lock().expect("engine mutex").manual_panic(
                &state.backend,
                Instant::now(),
                "Полная зачистка из меню трея",
            );
            state.dispatch_effects(app, effects);
        }
        "snooze_5" => trigger_snooze(app, 5),
        "snooze_15" => trigger_snooze(app, 15),
        "resume" => {
            let state = app.state::<AppState>();
            let effects = state
                .engine
                .lock()
                .expect("engine mutex")
                .resume_snooze(Instant::now());
            state.dispatch_effects(app, effects);
        }
        "toggle_clean_urls" => toggle_from_tray(app, OptionKey::CleanUrls),
        "toggle_clean_zero_width" => toggle_from_tray(app, OptionKey::CleanZeroWidth),
        "toggle_detect_secrets" => toggle_from_tray(app, OptionKey::DetectSecrets),
        "toggle_auto_shred_timer" => toggle_from_tray(app, OptionKey::AutoShredTimer),
        "toggle_shred_win_v" => toggle_from_tray(app, OptionKey::ShredWinV),
        "toggle_anti_clipper" => toggle_from_tray(app, OptionKey::AntiClipper),
        "toggle_wipe_on_lock_sleep" => toggle_from_tray(app, OptionKey::WipeOnLockSleep),
        "toggle_audit_logging" => toggle_from_tray(app, OptionKey::AuditLogging),
        "quit" => crate::app::commands::perform_graceful_quit(app),
        _ => {}
    }
}

fn trigger_snooze(app: &AppHandle, minutes: u32) {
    let state = app.state::<AppState>();
    let effects = state
        .engine
        .lock()
        .expect("engine mutex")
        .start_snooze(minutes, Instant::now());
    state.dispatch_effects(app, effects);
}

fn toggle_from_tray(app: &AppHandle, key: OptionKey) {
    let state = app.state::<AppState>();
    let menu_snapshot = {
        let mut engine = state.engine.lock().expect("engine mutex");
        if engine.toggle_option(key).is_err() {
            None
        } else {
            Some(snapshot_tray_menu(&engine, Instant::now()))
        }
    };
    if let Some(snap) = menu_snapshot {
        sync_tray_menu_snapshot(app, snap);
        state.emit_state_changed(app);
    }
}

/// Снимает снимок динамического статуса трея (вызывать под `engine.lock()`, применять после drop'а).
pub fn snapshot_tray_status(engine: &CoreEngine, now: Instant) -> TrayStatusSnapshot {
    let visual = engine.tray_visual_state(now);
    TrayStatusSnapshot {
        visual,
        tooltip: build_tooltip(engine, visual, now),
        is_snoozed: engine.protection.is_snoozed(now),
    }
}

/// Снимает снимок меню трея (вызывать под `engine.lock()`, применять после drop'а).
pub fn snapshot_tray_menu(engine: &CoreEngine, now: Instant) -> TrayMenuSnapshot {
    let s = &engine.settings;
    TrayMenuSnapshot {
        status: snapshot_tray_status(engine, now),
        panic_hotkey: s.panic_hotkey.clone(),
        clean_urls: s.clean_urls,
        clean_zero_width: s.clean_zero_width,
        detect_secrets: s.detect_secrets,
        auto_shred_timer: s.auto_shred_timer,
        shred_win_v: s.shred_win_v,
        anti_clipper: s.anti_clipper,
        wipe_on_lock_sleep: s.wipe_on_lock_sleep,
        audit_logging: s.audit_logging,
    }
}

fn apply_tray_status_on_main(app: &AppHandle, snap: TrayStatusSnapshot) {
    let Some(handles) = app.try_state::<TrayHandles>() else {
        return;
    };

    let current_vis = *handles.last_visual.lock().expect("tray visual mutex");
    if current_vis != Some(snap.visual)
        && handles
            .tray
            .set_icon(Some(render_shield_icon(snap.visual)))
            .is_ok()
    {
        *handles.last_visual.lock().expect("tray visual mutex") = Some(snap.visual);
    }

    let tip_changed = {
        let last_tip = handles.last_tooltip.lock().expect("tray tooltip mutex");
        *last_tip != snap.tooltip
    };
    if tip_changed && handles.tray.set_tooltip(Some(&snap.tooltip)).is_ok() {
        *handles.last_tooltip.lock().expect("tray tooltip mutex") = snap.tooltip;
    }

    let current_snooze = *handles.last_snoozed.lock().expect("tray snooze mutex");
    if current_snooze != snap.is_snoozed && handles.resume_item.set_enabled(snap.is_snoozed).is_ok()
    {
        *handles.last_snoozed.lock().expect("tray snooze mutex") = snap.is_snoozed;
    }
}

fn apply_tray_menu_on_main(app: &AppHandle, snap: TrayMenuSnapshot) {
    let Some(handles) = app.try_state::<TrayHandles>() else {
        return;
    };

    apply_tray_status_on_main(app, snap.status);

    let _ = handles
        .panic_item
        .set_text(format!("Полная зачистка ({})", snap.panic_hotkey));

    let _ = handles.mod_clean_urls.set_checked(snap.clean_urls);
    let _ = handles.mod_clean_zw.set_checked(snap.clean_zero_width);
    let _ = handles.mod_detect_secrets.set_checked(snap.detect_secrets);
    let _ = handles.mod_auto_timer.set_checked(snap.auto_shred_timer);
    let _ = handles.mod_shred_winv.set_checked(snap.shred_win_v);
    let _ = handles.mod_anti_clipper.set_checked(snap.anti_clipper);
    let _ = handles.mod_lock_sleep.set_checked(snap.wipe_on_lock_sleep);
    let _ = handles.mod_audit_log.set_checked(snap.audit_logging);
}

/// Применяет снимок статуса трея в основном потоке без удержания `engine` или кэш-мьютексов.
pub fn sync_tray_status_snapshot(app: &AppHandle, snap: TrayStatusSnapshot) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        apply_tray_status_on_main(&app_handle, snap);
    });
}

/// Применяет полный снимок меню трея в основном потоке без удержания `engine` или кэш-мьютексов.
pub fn sync_tray_menu_snapshot(app: &AppHandle, snap: TrayMenuSnapshot) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        apply_tray_menu_on_main(&app_handle, snap);
    });
}
