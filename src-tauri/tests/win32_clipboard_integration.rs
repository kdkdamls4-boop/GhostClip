use ghostclip_lib::core::atomic_file::write_atomic;
use ghostclip_lib::platform::clipboard::{
    read_clipboard_text, write_clipboard_text_ex, write_text_open_null_private, write_text_private,
};
use ghostclip_lib::platform::process::get_clipboard_owner_info;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use tempfile::tempdir;
use windows::core::w;
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};

static CLIPBOARD_TEST_LOCK: Mutex<()> = Mutex::new(());

struct ClipboardRestoreGuard(Option<String>);

impl ClipboardRestoreGuard {
    fn capture() -> Self {
        let prev = read_clipboard_text().ok().filter(|s| !s.is_empty());
        Self(prev)
    }
}

impl Drop for ClipboardRestoreGuard {
    fn drop(&mut self) {
        if let Some(prev) = &self.0 {
            let _ = write_text_private(prev);
        }
    }
}

fn read_registered_dword(format_name: windows::core::PCWSTR) -> Option<u32> {
    let fmt = unsafe { RegisterClipboardFormatW(format_name) };
    if fmt == 0 {
        return None;
    }
    if unsafe { OpenClipboard(None) }.is_err() {
        return None;
    }
    let result = if unsafe { IsClipboardFormatAvailable(fmt) }.is_ok() {
        unsafe { GetClipboardData(fmt) }.ok().and_then(|handle| {
            let hglobal = HGLOBAL(handle.0);
            let ptr = unsafe { GlobalLock(hglobal) };
            if ptr.is_null() {
                None
            } else {
                let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), 4) };
                let val = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                unsafe {
                    let _ = GlobalUnlock(hglobal);
                }
                Some(val)
            }
        })
    } else {
        None
    };
    unsafe {
        let _ = CloseClipboard();
    }
    result
}

#[test]
fn win32_private_write_sets_win_v_and_cloud_exclusion_flags() {
    let _guard = CLIPBOARD_TEST_LOCK.lock().unwrap();
    let _restore = ClipboardRestoreGuard::capture();

    let marker = "ghostclip_win32_private_check_ok";
    write_text_private(marker).expect("write_text_private должен успешно писать");
    assert_eq!(read_clipboard_text().unwrap(), marker);

    assert_eq!(
        read_registered_dword(w!("CanIncludeInClipboardHistory")),
        Some(0)
    );
    assert_eq!(
        read_registered_dword(w!("CanUploadToCloudClipboard")),
        Some(0)
    );
}

#[test]
fn win32_open_clipboard_null_leaves_no_owner() {
    let _guard = CLIPBOARD_TEST_LOCK.lock().unwrap();
    let _restore = ClipboardRestoreGuard::capture();

    let payload = "ghostclip_open_null_check";
    write_text_open_null_private(payload).expect("write_text_open_null_private должен сработать");
    assert_eq!(read_clipboard_text().unwrap(), payload);
    assert_eq!(
        read_registered_dword(w!("CanIncludeInClipboardHistory")),
        Some(0)
    );
    assert_eq!(
        read_registered_dword(w!("CanUploadToCloudClipboard")),
        Some(0)
    );
    assert!(
        get_clipboard_owner_info().is_none(),
        "при OpenClipboard(NULL) владелец должен определяться как None"
    );
}

#[test]
fn win32_clipboard_retry_succeeds_after_brief_lock() {
    let _guard = CLIPBOARD_TEST_LOCK.lock().unwrap();
    let _restore = ClipboardRestoreGuard::capture();

    let handle = thread::spawn(|| {
        if unsafe { OpenClipboard(None) }.is_ok() {
            thread::sleep(Duration::from_millis(55));
            unsafe {
                let _ = CloseClipboard();
            }
        }
    });

    thread::sleep(Duration::from_millis(15));
    let res = write_clipboard_text_ex("ghostclip_retry_ok", true, None);
    let _ = handle.join();
    assert!(
        res.is_ok(),
        "retry должен дождаться освобождения буфера: {res:?}"
    );
}

#[test]
fn win32_atomic_write_replaces_existing_file_safely() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("ghostclip_settings.json");
    write_atomic(&path, br#"{"step":1}"#).unwrap();
    write_atomic(&path, br#"{"step":2}"#).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{"step":2}"#);
}
