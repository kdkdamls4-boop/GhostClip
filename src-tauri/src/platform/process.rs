use crate::core::anti_clipper::{ClipboardOwner, ForegroundInfo};
use crate::core::events::RunningProcessInfo;
use crate::core::settings::normalize_exe_name;
use crate::platform::clipboard::{get_clipboard_owner_hwnd, hwnd_from_usize};
use std::collections::BTreeMap;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

fn query_process_image(pid: u32) -> (String, String) {
    if pid == 0 {
        return ("Unknown".to_string(), String::new());
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return (format!("PID:{pid}"), String::new());
    };

    let mut buffer = vec![0u16; 1024];
    let mut size = buffer.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }

    if ok.is_ok() && size > 0 {
        let full_path = String::from_utf16_lossy(&buffer[..size as usize]);
        let exe = full_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&full_path)
            .to_string();
        return (exe, full_path);
    }

    (format!("PID:{pid}"), String::new())
}

fn hwnd_pid(hwnd: HWND) -> u32 {
    if hwnd.0.is_null() {
        return 0;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

/// Возвращает сведения об активном (Foreground) окне пользователя.
pub fn get_foreground_info() -> ForegroundInfo {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return ForegroundInfo {
            hwnd: 0,
            exe: "Unknown".to_string(),
            pid: 0,
            path: String::new(),
        };
    }
    let pid = hwnd_pid(hwnd);
    let (exe, path) = query_process_image(pid);
    ForegroundInfo {
        hwnd: hwnd.0 as usize,
        exe,
        pid,
        path,
    }
}

/// Строит сведения о процессе-владельце буфера обмена по ранее захваченному `HWND`.
pub fn clipboard_owner_from_hwnd(raw_hwnd: Option<usize>) -> Option<ClipboardOwner> {
    let raw_hwnd = raw_hwnd?;
    let hwnd = hwnd_from_usize(raw_hwnd);
    let pid = hwnd_pid(hwnd);
    let (exe, path) = query_process_image(pid);
    Some(ClipboardOwner {
        hwnd: raw_hwnd,
        exe,
        pid,
        path,
    })
}

/// Возвращает процесс-владелец буфера обмена или `None`, если `GetClipboardOwner() == NULL`.
pub fn get_clipboard_owner_info() -> Option<ClipboardOwner> {
    clipboard_owner_from_hwnd(get_clipboard_owner_hwnd())
}

/// Перечисляет уникальные запущенные `.exe` процессы в системе для вкладки политик.
pub fn list_running_processes() -> Vec<RunningProcessInfo> {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };

    let mut unique: BTreeMap<String, u32> = BTreeMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let raw_name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            let normalized = normalize_exe_name(&raw_name);
            if !normalized.is_empty()
                && normalized != "[system process]"
                && normalized != "system"
                && normalized.ends_with(".exe")
            {
                unique.entry(normalized).or_insert(entry.th32ProcessID);
            }

            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }

    unsafe {
        let _ = CloseHandle(snapshot);
    }

    unique
        .into_iter()
        .map(|(exe, pid)| RunningProcessInfo { exe, pid })
        .collect()
}
