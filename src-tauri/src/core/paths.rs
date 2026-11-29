use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Режим хранения данных приложения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageMode {
    Installed,
    Portable,
}

/// Разрешённые пути к файлам настроек, журнала аудита и профилю WebView2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths {
    pub mode: StorageMode,
    pub data_dir: PathBuf,
    pub settings_path: PathBuf,
    pub log_path: PathBuf,
    pub webview_data_dir: Option<PathBuf>,
}

/// Вычисляет пути хранения по каталогу исполняемого файла и `%LOCALAPPDATA%`.
pub fn resolve_storage_paths(exe_dir: &Path, local_app_data: Option<&Path>) -> StoragePaths {
    let portable_flag = exe_dir.join("portable.flag");
    if portable_flag.exists() {
        let data_dir = exe_dir.to_path_buf();
        return StoragePaths {
            mode: StorageMode::Portable,
            settings_path: data_dir.join("ghostclip_settings.json"),
            log_path: data_dir.join("clipboard_access.log"),
            webview_data_dir: Some(data_dir.join("webview_data")),
            data_dir,
        };
    }

    let data_dir = local_app_data
        .map(|base| base.join("GhostClip"))
        .unwrap_or_else(|| exe_dir.to_path_buf());

    StoragePaths {
        mode: StorageMode::Installed,
        settings_path: data_dir.join("ghostclip_settings.json"),
        log_path: data_dir.join("clipboard_access.log"),
        webview_data_dir: None,
        data_dir,
    }
}

/// Определяет пути хранения для запущенного процесса.
pub fn resolve_runtime_paths() -> StoragePaths {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    resolve_storage_paths(&exe_dir, local_app_data.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn installed_mode_when_no_portable_flag() {
        let exe_dir = tempdir().unwrap();
        let local_app = tempdir().unwrap();

        let paths = resolve_storage_paths(exe_dir.path(), Some(local_app.path()));
        assert_eq!(paths.mode, StorageMode::Installed);
        assert_eq!(paths.data_dir, local_app.path().join("GhostClip"));
        assert_eq!(
            paths.settings_path,
            local_app
                .path()
                .join("GhostClip")
                .join("ghostclip_settings.json")
        );
        assert_eq!(
            paths.log_path,
            local_app
                .path()
                .join("GhostClip")
                .join("clipboard_access.log")
        );
        assert_eq!(paths.webview_data_dir, None);
    }

    #[test]
    fn portable_mode_when_flag_exists() {
        let exe_dir = tempdir().unwrap();
        let local_app = tempdir().unwrap();
        std::fs::write(exe_dir.path().join("portable.flag"), b"").unwrap();

        let paths = resolve_storage_paths(exe_dir.path(), Some(local_app.path()));
        assert_eq!(paths.mode, StorageMode::Portable);
        assert_eq!(paths.data_dir, exe_dir.path());
        assert_eq!(
            paths.settings_path,
            exe_dir.path().join("ghostclip_settings.json")
        );
        assert_eq!(paths.log_path, exe_dir.path().join("clipboard_access.log"));
        assert_eq!(
            paths.webview_data_dir,
            Some(exe_dir.path().join("webview_data"))
        );
    }
}
