use std::ffi::c_void;
use std::ptr::{copy_nonoverlapping, NonNull};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

static APP_CLIPBOARD_HWND: AtomicUsize = AtomicUsize::new(0);
static READER_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// Регистрирует валидный `HWND` окна приложения для операций с буфером обмена.
pub fn set_app_clipboard_hwnd(hwnd: Option<HWND>) {
    let raw = hwnd.map_or(0, |h| h.0 as usize);
    APP_CLIPBOARD_HWND.store(raw, Ordering::SeqCst);
}

fn current_app_clipboard_hwnd() -> Option<HWND> {
    let raw = APP_CLIPBOARD_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        None
    } else {
        Some(HWND(raw as *mut c_void))
    }
}

pub const CF_UNICODETEXT_ID: u32 = 13;
const OPEN_CLIPBOARD_ATTEMPTS: usize = 8;
const OPEN_CLIPBOARD_DELAY_MS: u64 = 20;
const SHRED_DUMMY_TEXT: &str = "[GHOSTCLIP: СЕКРЕТ ЗАТЕРТ]";

pub const PRIVATE_FORMAT_NAMES: &[PCWSTR] = &[
    w!("CanIncludeInClipboardHistory"),
    w!("CanUploadToCloudClipboard"),
];
pub const RICH_FORMAT_NAMES: &[PCWSTR] = &[w!("HTML Format"), w!("Rich Text Format")];

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Открывает буфер обмена Windows с retry-циклом (до 8 попыток по 20 мс).
fn open_clipboard_with_retry(owner: Option<HWND>) -> Result<ClipboardGuard, String> {
    for attempt in 0..OPEN_CLIPBOARD_ATTEMPTS {
        if unsafe { OpenClipboard(owner) }.is_ok() {
            return Ok(ClipboardGuard);
        }
        if attempt + 1 < OPEN_CLIPBOARD_ATTEMPTS {
            thread::sleep(Duration::from_millis(OPEN_CLIPBOARD_DELAY_MS));
        }
    }
    Err("Не удалось открыть буфер обмена после 8 попыток".to_string())
}

fn alloc_moveable_bytes(bytes: &[u8]) -> Result<HGLOBAL, String> {
    let hglobal = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }
        .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
    let ptr = unsafe { GlobalLock(hglobal) };
    if ptr.is_null() {
        unsafe {
            let _ = GlobalFree(Some(hglobal));
        }
        return Err("GlobalLock returned null".to_string());
    }
    unsafe {
        copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(hglobal);
    }
    Ok(hglobal)
}

fn set_dword_format(name: PCWSTR, value: u32) -> Result<(), String> {
    let fmt = unsafe { RegisterClipboardFormatW(name) };
    if fmt == 0 {
        return Err("RegisterClipboardFormatW returned 0".to_string());
    }
    let bytes = value.to_le_bytes();
    let hglobal = alloc_moveable_bytes(&bytes)?;
    let set_res = unsafe { SetClipboardData(fmt, Some(HANDLE(hglobal.0))) };
    if set_res.is_err() {
        unsafe {
            let _ = GlobalFree(Some(hglobal));
        }
        return Err("SetClipboardData for DWORD format failed".to_string());
    }
    Ok(())
}

/// Атомарный снимок ревизии буфера обмена, собранный под одним `OpenClipboard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardRevision {
    pub text: String,
    pub sequence_number: u32,
    pub has_rich_format: bool,
    pub owner_hwnd: Option<usize>,
}

fn read_clipboard_text_locked() -> Result<String, String> {
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT_ID) }.is_err() {
        return Ok(String::new());
    }

    let handle = unsafe { GetClipboardData(CF_UNICODETEXT_ID) }
        .map_err(|e| format!("GetClipboardData(CF_UNICODETEXT) failed: {e}"))?;
    if handle.is_invalid() || handle.0.is_null() {
        return Err("GetClipboardData returned null handle for CF_UNICODETEXT".to_string());
    }

    let hglobal = HGLOBAL(handle.0);
    let alloc_bytes = unsafe { GlobalSize(hglobal) };
    let max_u16 = alloc_bytes / std::mem::size_of::<u16>();
    if max_u16 == 0 {
        return Err("GlobalSize returned 0 for CF_UNICODETEXT".to_string());
    }

    let ptr = unsafe { GlobalLock(hglobal) };
    let Some(non_null) = NonNull::new(ptr.cast::<u16>()) else {
        return Err("GlobalLock returned null for CF_UNICODETEXT".to_string());
    };

    let result = unsafe {
        let mut len = 0usize;
        let p = non_null.as_ptr();
        while len < max_u16 && *p.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(p, len);
        String::from_utf16_lossy(slice)
    };

    unsafe {
        let _ = GlobalUnlock(hglobal);
    }
    Ok(result)
}

/// Читает `CF_UNICODETEXT` из буфера обмена Windows.
pub fn read_clipboard_text() -> Result<String, String> {
    let _guard = open_clipboard_with_retry(None)?;
    read_clipboard_text_locked()
}

/// Читает текст, `sequence_number`, флаг rich-формата и `HWND` владельца под одним `OpenClipboard`.
pub fn read_clipboard_revision() -> Result<ClipboardRevision, String> {
    let _guard = open_clipboard_with_retry(None)?;
    Ok(ClipboardRevision {
        text: read_clipboard_text_locked()?,
        sequence_number: get_clipboard_sequence_number(),
        has_rich_format: clipboard_has_rich_format(),
        owner_hwnd: get_clipboard_owner_hwnd(),
    })
}

/// Классифицированная ошибка чтения ревизии буфера обмена.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardReadError {
    Busy(String),
    RenderTimeout,
    Other(String),
}

struct ReaderInFlightGuard;

impl Drop for ReaderInFlightGuard {
    fn drop(&mut self) {
        READER_IN_FLIGHT.store(false, Ordering::SeqCst);
    }
}

/// Читает ревизию буфера с ограничением синхронного ожидания отложенного рендеринга;
/// если чтение завершилось позже таймаута, передаёт результат в `on_late` для дообработки.
pub fn read_clipboard_revision_bounded<F>(
    timeout: Duration,
    on_late: F,
) -> Result<ClipboardRevision, ClipboardReadError>
where
    F: FnOnce(Result<ClipboardRevision, String>) + Send + 'static,
{
    if READER_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(ClipboardReadError::RenderTimeout);
    }

    let timed_out = Arc::new(AtomicBool::new(false));
    let timed_out_worker = Arc::clone(&timed_out);
    let (tx, rx) = mpsc::sync_channel::<Result<ClipboardRevision, String>>(1);
    if let Err(err) = thread::Builder::new()
        .name("ghostclip-clip-read".to_string())
        .spawn(move || {
            let _guard = ReaderInFlightGuard;
            let res = read_clipboard_revision();
            if timed_out_worker.load(Ordering::SeqCst) || tx.try_send(res.clone()).is_err() {
                on_late(res);
            }
        })
    {
        READER_IN_FLIGHT.store(false, Ordering::SeqCst);
        return Err(ClipboardReadError::Other(format!(
            "Не удалось запустить поток чтения буфера: {err}"
        )));
    }

    match rx.recv_timeout(timeout) {
        Ok(Ok(rev)) => Ok(rev),
        Ok(Err(msg)) => {
            if msg.starts_with("Не удалось открыть буфер обмена") {
                Err(ClipboardReadError::Busy(msg))
            } else {
                Err(ClipboardReadError::Other(msg))
            }
        }
        Err(_) => {
            timed_out.store(true, Ordering::SeqCst);
            Err(ClipboardReadError::RenderTimeout)
        }
    }
}

/// Проверяет наличие форматированного текста (`HTML Format` или `Rich Text Format`) в буфере.
pub fn clipboard_has_rich_format() -> bool {
    for &name in RICH_FORMAT_NAMES {
        let fmt = unsafe { RegisterClipboardFormatW(name) };
        if fmt != 0 && unsafe { IsClipboardFormatAvailable(fmt) }.is_ok() {
            return true;
        }
    }
    false
}

fn write_locked(text: &str, private: bool) -> Result<u32, String> {
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    utf16.push(0);
    let byte_len = utf16.len() * std::mem::size_of::<u16>();
    let raw_bytes = unsafe { std::slice::from_raw_parts(utf16.as_ptr().cast::<u8>(), byte_len) };

    unsafe { EmptyClipboard() }.map_err(|e| format!("EmptyClipboard failed: {e}"))?;

    if private {
        for &fmt_name in PRIVATE_FORMAT_NAMES {
            if let Err(err) = set_dword_format(fmt_name, 0) {
                unsafe {
                    let _ = EmptyClipboard();
                }
                return Err(format!(
                    "Не удалось установить приватный флаг буфера обмена: {err}"
                ));
            }
        }
    }

    let hglobal = alloc_moveable_bytes(raw_bytes)?;
    let set_res = unsafe { SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hglobal.0))) };
    if set_res.is_err() {
        unsafe {
            let _ = GlobalFree(Some(hglobal));
            let _ = EmptyClipboard();
        }
        return Err("SetClipboardData(CF_UNICODETEXT) failed".to_string());
    }

    Ok(get_clipboard_sequence_number())
}

/// Записывает UTF-16 текст под проверкой `expected_seq`; возвращает `Ok(None)`, если ревизия уже сменилась.
pub fn write_clipboard_text_guarded(
    text: &str,
    private: bool,
    owner: Option<HWND>,
    expected_seq: Option<u32>,
) -> Result<Option<u32>, String> {
    let _guard = open_clipboard_with_retry(owner)?;
    if let Some(expected) = expected_seq {
        if get_clipboard_sequence_number() != expected {
            return Ok(None);
        }
    }
    write_locked(text, private).map(Some)
}

/// Записывает UTF-16 текст в буфер; при `private = true` ставит флаги исключения из `Win+V` и облака.
pub fn write_clipboard_text_ex(
    text: &str,
    private: bool,
    owner: Option<HWND>,
) -> Result<u32, String> {
    write_clipboard_text_guarded(text, private, owner, None)?
        .ok_or_else(|| "Неожиданный сдвиг ревизии при безусловной записи".to_string())
}

/// Записывает текст с приватными флагами только если `expected_seq` ещё актуален (или `None`).
pub fn write_text_private_if_seq(
    text: &str,
    expected_seq: Option<u32>,
) -> Result<Option<u32>, String> {
    write_clipboard_text_guarded(text, true, current_app_clipboard_hwnd(), expected_seq)
}

/// Записывает текст с приватными флагами (`CanIncludeInClipboardHistory = 0`, `CanUploadToCloudClipboard = 0`).
pub fn write_text_private(text: &str) -> Result<u32, String> {
    write_clipboard_text_ex(text, true, current_app_clipboard_hwnd())
}

/// Записывает текст через `OpenClipboard(NULL)` с приватными флагами (для симуляции клиппера в песочнице).
/// Примечание: в Win32 `SetClipboardData` с реальным `HGLOBAL` (не delayed rendering `NULL`) успешно работает и при `OpenClipboard(NULL)`, что подтверждается тестом `win32_open_clipboard_null_leaves_no_owner`.
pub fn write_text_open_null_private(text: &str) -> Result<u32, String> {
    write_clipboard_text_ex(text, true, Some(HWND::default()))
}

/// Атомарно затирает буфер приватной заглушкой и очищает через `EmptyClipboard` в одной транзакции `OpenClipboard`.
/// При указании `expected_seq` отменяет очистку (`Ok(None)`), если пользователь уже скопировал другой элемент.
pub fn shred_clipboard_private_if_seq(
    expected_seq: Option<u32>,
) -> Result<Option<Vec<u32>>, String> {
    let _guard = open_clipboard_with_retry(current_app_clipboard_hwnd())?;
    if let Some(expected) = expected_seq {
        if get_clipboard_sequence_number() != expected {
            return Ok(None);
        }
    }

    let mut sequences = Vec::with_capacity(2);
    if let Ok(seq1) = write_locked(SHRED_DUMMY_TEXT, true) {
        sequences.push(seq1);
    }

    unsafe { EmptyClipboard() }.map_err(|e| format!("EmptyClipboard after shred failed: {e}"))?;
    let seq2 = get_clipboard_sequence_number();
    if sequences.last().copied() != Some(seq2) {
        sequences.push(seq2);
    }
    Ok(Some(sequences))
}

/// Безусловно затирает буфер обмена приватной заглушкой и затем очищает его в одной транзакции.
pub fn shred_clipboard_private() -> Result<Vec<u32>, String> {
    shred_clipboard_private_if_seq(None)?
        .ok_or_else(|| "Неожиданный сдвиг ревизии при безусловной очистке".to_string())
}

/// Возвращает системный счётчик изменений буфера обмена.
pub fn get_clipboard_sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Возвращает `HWND` владельца буфера обмена (или `None`, если `GetClipboardOwner() == NULL`).
pub fn get_clipboard_owner_hwnd() -> Option<usize> {
    let Ok(hwnd) = (unsafe { GetClipboardOwner() }) else {
        return None;
    };
    if hwnd.0.is_null() {
        None
    } else {
        Some(hwnd.0 as usize)
    }
}

/// Преобразует `usize` обратно в Win32 `HWND`.
pub fn hwnd_from_usize(raw: usize) -> HWND {
    HWND(raw as *mut c_void)
}
