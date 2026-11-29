use crate::platform::clipboard::set_app_clipboard_hwnd;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, KillTimer, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
    SetTimer, SetWindowLongPtrW, TranslateMessage, CREATESTRUCTW, CW_USEDEFAULT, GWLP_USERDATA,
    HMENU, MSG, PBT_APMSUSPEND, PM_REMOVE, WINDOW_EX_STYLE, WM_CLIPBOARDUPDATE, WM_CLOSE,
    WM_CREATE, WM_DESTROY, WM_DESTROYCLIPBOARD, WM_POWERBROADCAST, WM_TIMER, WM_WTSSESSION_CHANGE,
    WNDCLASSW, WS_OVERLAPPEDWINDOW, WTS_SESSION_LOCK,
};

const MONITOR_CLASS_NAME: PCWSTR = w!("GhostClipHiddenMonitorWindow");
const WTS_RETRY_TIMER_ID: usize = 1;
const WTS_FAST_RETRY_INTERVAL_MS: u32 = 500;
const WTS_FAST_RETRIES: u32 = 20;
const WTS_SLOW_RETRY_INTERVAL_MS: u32 = 5_000;

/// Обработчики событий скрытого окна Win32.
pub trait MonitorCallbacks: Send + Sync + 'static {
    fn on_clipboard_update(&self);
    fn on_session_lock(&self);
    fn on_power_suspend(&self);
}

struct WindowUserData {
    callbacks: Box<dyn MonitorCallbacks>,
    clipboard_listener_ok: bool,
    clipboard_listener_err: Option<String>,
    wts_registered: bool,
    wts_retries: u32,
    wts_slow_mode: bool,
}

/// Обрабатывает ожидающее `WM_DESTROYCLIPBOARD` в очереди потока монитора при синхронном ожидании.
pub fn pump_destroy_clipboard_once() {
    let mut msg = MSG::default();
    unsafe {
        if PeekMessageW(
            &mut msg,
            None,
            WM_DESTROYCLIPBOARD,
            WM_DESTROYCLIPBOARD,
            PM_REMOVE,
        )
        .as_bool()
        {
            DispatchMessageW(&msg);
        }
    }
}

/// Управление жизненным циклом фонового Win32-монитора.
pub struct MonitorHandle {
    hwnd_raw: usize,
    join: Option<JoinHandle<()>>,
}

impl MonitorHandle {
    /// Запускает выделенный поток со скрытым top-level `HWND` и блокирующим `GetMessageW`.
    pub fn start(callbacks: impl MonitorCallbacks) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<usize, String>>();
        let boxed_callbacks: Box<dyn MonitorCallbacks> = Box::new(callbacks);

        let join = thread::Builder::new()
            .name("ghostclip-win32-monitor".to_string())
            .spawn(move || {
                run_message_loop(boxed_callbacks, ready_tx);
            })
            .map_err(|e| format!("Не удалось запустить поток Win32-монитора: {e}"))?;

        let hwnd_raw = ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Таймаут инициализации Win32-монитора".to_string())??;

        Ok(Self {
            hwnd_raw,
            join: Some(join),
        })
    }

    /// Корректно завершает цикл `GetMessageW` через `WM_CLOSE` и ожидает поток (таймаут 2с).
    pub fn shutdown(&mut self) {
        if self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut std::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            self.hwnd_raw = 0;
        }
        if let Some(handle) = self.join.take() {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !handle.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for MonitorHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_message_loop(
    callbacks: Box<dyn MonitorCallbacks>,
    ready_tx: mpsc::Sender<Result<usize, String>>,
) {
    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("GetModuleHandleW failed: {e}")));
            return;
        }
    };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(monitor_wnd_proc),
        hInstance: hinstance.into(),
        lpszClassName: MONITOR_CLASS_NAME,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let user_data = Box::new(WindowUserData {
        callbacks,
        clipboard_listener_ok: false,
        clipboard_listener_err: None,
        wts_registered: false,
        wts_retries: 0,
        wts_slow_mode: false,
    });
    let user_data_ptr = Box::into_raw(user_data);

    // Скрытое top-level окно (parent = None) получает WM_POWERBROADCAST и WM_WTSSESSION_CHANGE.
    let hwnd = match unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            MONITOR_CLASS_NAME,
            w!("GhostClip Monitor"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            None,
            Some(HMENU::default()),
            Some(hinstance.into()),
            Some(user_data_ptr.cast()),
        )
    } {
        Ok(hwnd) => hwnd,
        Err(e) => {
            unsafe {
                drop(Box::from_raw(user_data_ptr));
            }
            let _ = ready_tx.send(Err(format!("CreateWindowExW failed: {e}")));
            return;
        }
    };

    let listener_check = unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowUserData;
        if ptr.is_null() {
            Err("Не инициализированы данные окна монитора".to_string())
        } else if !(*ptr).clipboard_listener_ok {
            Err((*ptr)
                .clipboard_listener_err
                .clone()
                .unwrap_or_else(|| "Неизвестная ошибка AddClipboardFormatListener".to_string()))
        } else {
            Ok(())
        }
    };
    if let Err(err) = listener_check {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        let _ = ready_tx.send(Err(format!("AddClipboardFormatListener failed: {err}")));
        return;
    }

    set_app_clipboard_hwnd(Some(hwnd));
    let _ = ready_tx.send(Ok(hwnd.0 as usize));

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    set_app_clipboard_hwnd(None);
}

unsafe extern "system" fn monitor_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = lparam.0 as *const CREATESTRUCTW;
            if !cs.is_null() {
                let ptr = (*cs).lpCreateParams as *mut WindowUserData;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
                match AddClipboardFormatListener(hwnd) {
                    Ok(()) => {
                        if !ptr.is_null() {
                            (*ptr).clipboard_listener_ok = true;
                        }
                        if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).is_ok() {
                            if !ptr.is_null() {
                                (*ptr).wts_registered = true;
                            }
                        } else {
                            let _ = SetTimer(
                                Some(hwnd),
                                WTS_RETRY_TIMER_ID,
                                WTS_FAST_RETRY_INTERVAL_MS,
                                None,
                            );
                        }
                    }
                    Err(err) => {
                        if !ptr.is_null() {
                            (*ptr).clipboard_listener_ok = false;
                            (*ptr).clipboard_listener_err = Some(err.to_string());
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == WTS_RETRY_TIMER_ID {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowUserData;
                if !ptr.is_null() {
                    if WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).is_ok() {
                        (*ptr).wts_registered = true;
                        let _ = KillTimer(Some(hwnd), WTS_RETRY_TIMER_ID);
                    } else {
                        (*ptr).wts_retries = (*ptr).wts_retries.saturating_add(1);
                        if !(*ptr).wts_slow_mode && (*ptr).wts_retries >= WTS_FAST_RETRIES {
                            (*ptr).wts_slow_mode = true;
                            let _ = SetTimer(
                                Some(hwnd),
                                WTS_RETRY_TIMER_ID,
                                WTS_SLOW_RETRY_INTERVAL_MS,
                                None,
                            );
                            eprintln!(
                                "GhostClip: WTSRegisterSessionNotification недоступен после 10с, переходим на опрос раз в 5с"
                            );
                        }
                    }
                } else {
                    let _ = KillTimer(Some(hwnd), WTS_RETRY_TIMER_ID);
                }
            }
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowUserData;
            if !ptr.is_null() {
                (*ptr).callbacks.on_clipboard_update();
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            if wparam.0 as u32 == WTS_SESSION_LOCK {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowUserData;
                if !ptr.is_null() {
                    (*ptr).callbacks.on_session_lock();
                }
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if wparam.0 as u32 == PBT_APMSUSPEND {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowUserData;
                if !ptr.is_null() {
                    (*ptr).callbacks.on_power_suspend();
                }
            }
            LRESULT(1)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), WTS_RETRY_TIMER_ID);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowUserData;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if !ptr.is_null() {
                if (*ptr).clipboard_listener_ok {
                    let _ = RemoveClipboardFormatListener(hwnd);
                }
                if (*ptr).wts_registered {
                    let _ = WTSUnRegisterSessionNotification(hwnd);
                }
                drop(Box::from_raw(ptr));
            }
            set_app_clipboard_hwnd(None);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
