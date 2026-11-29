use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use windows::ApplicationModel::DataTransfer::Clipboard;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED};

enum WinrtCmd {
    ClearHistory(Option<Sender<Result<bool, String>>>),
    Shutdown,
}

/// Выделенный STA-воркер для нативного вызова WinRT `Clipboard::ClearHistory()` без `powershell.exe`.
pub struct WinrtWorker {
    tx: Sender<WinrtCmd>,
    join: Option<JoinHandle<()>>,
}

impl WinrtWorker {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<WinrtCmd>();
        let join = thread::Builder::new()
            .name("ghostclip-winrt-sta".to_string())
            .spawn(move || {
                let initialized = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.is_ok();
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        WinrtCmd::ClearHistory(reply) => {
                            let result = match Clipboard::IsHistoryEnabled() {
                                Ok(false) => Ok(true),
                                Ok(true) => Clipboard::ClearHistory()
                                    .map_err(|err| format!("WinRT ClearHistory error: {err}")),
                                Err(err) => Err(format!("WinRT IsHistoryEnabled error: {err}")),
                            };
                            if let Some(reply_tx) = reply {
                                let _ = reply_tx.send(result);
                            }
                        }
                        WinrtCmd::Shutdown => break,
                    }
                }
                if initialized {
                    unsafe {
                        RoUninitialize();
                    }
                }
            })
            .expect("не удалось запустить STA-поток WinRT");

        Self {
            tx,
            join: Some(join),
        }
    }

    /// Асинхронно отправляет команду очистки истории `Win+V` (без блокировки вызывающего потока).
    pub fn clear_history_async(&self) {
        let _ = self.tx.send(WinrtCmd::ClearHistory(None));
    }

    /// Синхронно очищает историю `Win+V` с заданным таймаутом и возвратом ошибки.
    pub fn clear_history_sync_timeout(&self, timeout: std::time::Duration) -> Result<(), String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(WinrtCmd::ClearHistory(Some(reply_tx)))
            .map_err(|_| "WinRT worker остановлен".to_string())?;
        let cleared = reply_rx
            .recv_timeout(timeout)
            .map_err(|_| "Таймаут WinRT ClearHistory".to_string())??;
        if cleared {
            Ok(())
        } else {
            Err("WinRT ClearHistory вернул false (не удалось очистить историю Win+V)".to_string())
        }
    }

    /// Синхронно очищает историю `Win+V` с возвратом статуса.
    pub fn clear_history_sync(&self) -> Result<bool, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(WinrtCmd::ClearHistory(Some(reply_tx)))
            .map_err(|_| "WinRT worker остановлен".to_string())?;
        reply_rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .map_err(|_| "Таймаут WinRT ClearHistory".to_string())?
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(WinrtCmd::Shutdown);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for WinrtWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}
