use crate::app::state::AppState;
use crate::core::paths::StorageMode;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MAIN_WINDOW_LABEL: &str = "main";
const WEBVIEW_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msEdgeSidebarV2,msUndersideButton --disable-background-networking --disable-component-update --disable-sync --disk-cache-size=1 --media-cache-size=1 --renderer-process-limit=1 --js-flags=--max-old-space-size=128";

/// Создаёт главное окно `main` (если оно было уничтожено в трей) либо фокусирует существующее.
pub fn ensure_main_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(existing) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(existing);
    }

    let state = app.state::<AppState>();
    let (storage_mode, webview_data_dir) = {
        let engine = state.engine.lock().expect("engine mutex poisoned");
        (engine.paths.mode, engine.paths.webview_data_dir.clone())
    };

    let mut builder =
        WebviewWindowBuilder::new(app, MAIN_WINDOW_LABEL, WebviewUrl::App("index.html".into()))
            .title("GhostClip Shield")
            .inner_size(1100.0, 720.0)
            .min_inner_size(900.0, 600.0)
            .decorations(false)
            .resizable(true)
            .center()
            .background_color(tauri::window::Color(5, 6, 8, 255))
            .disable_drag_drop_handler()
            .additional_browser_args(WEBVIEW_BROWSER_ARGS);

    if storage_mode == StorageMode::Portable {
        if let Some(dir) = webview_data_dir {
            let _ = std::fs::create_dir_all(&dir);
            builder = builder.data_directory(dir);
        }
    }

    builder
        .build()
        .map_err(|err| format!("Не удалось создать окно GhostClip: {err}"))
}

/// Запускает создание/подъём окна `main` в отдельном потоке (безопасно для синхронных tray/menu-хэндлеров на Windows).
pub fn spawn_ensure_main_window(app: &AppHandle) {
    let handle = app.clone();
    std::thread::Builder::new()
        .name("ghostclip-window-open".to_string())
        .spawn(move || {
            let _ = ensure_main_window(&handle);
        })
        .ok();
}

/// Полностью уничтожает окно `main`, чтобы выгрузить процессы WebView2 из памяти.
pub fn destroy_main_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        window
            .destroy()
            .map_err(|err| format!("Не удалось закрыть окно в трей: {err}"))?;
    }
    Ok(())
}
