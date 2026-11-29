use crate::core::detector::mask_secret;
use crate::core::settings::{normalize_exe_name, AppPolicy, TriState};
use crate::core::wallets::{classify_target, WalletKind};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub const BASELINE_TTL: Duration = Duration::from_secs(60);
pub const FAST_SUBSTITUTION_WINDOW: Duration = Duration::from_millis(1200);
pub const RESTORE_PROTECTION_WINDOW: Duration = Duration::from_millis(1500);

const BUILTIN_OWNER_EXEMPTIONS: &[&str] = &["rdpclip.exe", "vmtoolsd.exe", "vboxtray.exe"];

/// Сведения об активном окне (Foreground).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ForegroundInfo {
    pub hwnd: usize,
    pub exe: String,
    pub pid: u32,
    pub path: String,
}

/// Сведения о процессе-владельце буфера обмена (`GetClipboardOwner`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClipboardOwner {
    pub hwnd: usize,
    pub exe: String,
    pub pid: u32,
    pub path: String,
}

/// Снимок события `WM_CLIPBOARDUPDATE` для чистого конвейера.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardSnapshot {
    pub text: String,
    pub sequence_number: u32,
    pub has_rich_format: bool,
    pub foreground: ForegroundInfo,
    pub owner: Option<ClipboardOwner>,
    pub captured_at: Instant,
}

/// Описание обнаруженной подмены реквизита (передаётся в UI и журнал аудита, без сырых адресов).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubstitutionAlert {
    pub kind: WalletKind,
    pub kind_label: String,
    pub original_masked: String,
    pub spoofed_masked: String,
    pub owner_summary: String,
    pub owner_exe: Option<String>,
    pub owner_pid: Option<u32>,
    pub owner_path: Option<String>,
    pub reasons: Vec<String>,
    pub can_restore: bool,
    pub persistent_detected: bool,
    pub timestamp: String,
}

/// Результат оценки события модулем Anti-Clipper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipperDecision {
    None,
    Blocked(SubstitutionAlert),
    PersistentBlocked(SubstitutionAlert),
}

struct BaselineTarget {
    value: Zeroizing<String>,
    captured_at: Instant,
    foreground_hwnd: usize,
}

/// Машина состояний Anti-Clipper без прямых вызовов Win32 API.
pub struct AntiClipperState {
    baseline: Option<BaselineTarget>,
    pending_restore: Option<(Zeroizing<String>, Instant)>,
    protected_until: Option<Instant>,
    active_alert: Option<SubstitutionAlert>,
}

impl Default for AntiClipperState {
    fn default() -> Self {
        Self::new()
    }
}

impl AntiClipperState {
    pub fn new() -> Self {
        Self {
            baseline: None,
            pending_restore: None,
            protected_until: None,
            active_alert: None,
        }
    }

    pub fn active_alert(&self) -> Option<&SubstitutionAlert> {
        self.active_alert.as_ref()
    }

    /// Немедленно затирает оригинал из памяти и сбрасывает активный баннер.
    pub fn clear_all(&mut self) {
        self.baseline = None;
        self.pending_restore = None;
        self.protected_until = None;
        self.active_alert = None;
    }

    /// Закрывает только баннер тревоги и удаляет отложенный оригинал восстановления.
    pub fn dismiss_alert(&mut self) {
        self.pending_restore = None;
        self.protected_until = None;
        self.active_alert = None;
    }

    /// Удаляет просроченные записи (TTL 60с для базы `A` и защитного окна).
    pub fn purge_expired(&mut self, now: Instant) {
        if let Some(base) = &self.baseline {
            if now.duration_since(base.captured_at) > BASELINE_TTL {
                self.baseline = None;
            }
        }
        if let Some((_, created_at)) = &self.pending_restore {
            if now.duration_since(*created_at) > BASELINE_TTL {
                self.pending_restore = None;
                if let Some(alert) = &mut self.active_alert {
                    alert.can_restore = false;
                }
            }
        }
        if let Some(until) = self.protected_until {
            if now >= until {
                self.protected_until = None;
            }
        }
    }

    /// Возвращает копию оригинала `A` для записи без сброса состояния до подтверждения успеха записи.
    pub fn peek_restore_original(&mut self, now: Instant) -> Option<Zeroizing<String>> {
        self.purge_expired(now);
        let (original, _) = self.pending_restore.as_ref()?;
        Some(Zeroizing::new((**original).clone()))
    }

    /// Фиксирует успешное восстановление `A`: удаляет pending, обновляет базу и открывает окно защиты `1500 мс`.
    pub fn commit_restore_original(&mut self, now: Instant) {
        let Some((original, _)) = self.pending_restore.take() else {
            return;
        };
        self.protected_until = Some(now + RESTORE_PROTECTION_WINDOW);
        let fg_hwnd = self.baseline.as_ref().map_or(0, |b| b.foreground_hwnd);
        self.baseline = Some(BaselineTarget {
            value: original,
            captured_at: now,
            foreground_hwnd: fg_hwnd,
        });
        self.active_alert = None;
    }

    /// Извлекает сохранённый оригинал `A` (однократно) и открывает защитное окно `1500 мс`.
    pub fn take_restore_original(&mut self, now: Instant) -> Option<Zeroizing<String>> {
        let copy = self.peek_restore_original(now)?;
        self.commit_restore_original(now);
        Some(copy)
    }

    /// Анализирует новое событие буфера обмена на предмет фоновой подмены реквизита.
    pub fn evaluate(
        &mut self,
        snapshot: &ClipboardSnapshot,
        policies: &[AppPolicy],
        timestamp: String,
    ) -> ClipperDecision {
        let now = snapshot.captured_at;
        self.purge_expired(now);

        // Повторная подмена в первые 1500 мс после нажатия «Вернуть мой оригинал».
        if let Some(until) = self.protected_until {
            if now < until {
                if let Some((kind, spoofed)) = classify_target(&snapshot.text) {
                    if let Some(base) = &self.baseline {
                        if *base.value != spoofed {
                            let alert = self.build_alert(
                                kind,
                                &base.value,
                                &spoofed,
                                snapshot,
                                vec!["Повторная подмена в защитном окне (< 1500 мс)".to_string()],
                                false,
                                true,
                                timestamp,
                            );
                            self.protected_until = None;
                            self.pending_restore = None;
                            self.active_alert = Some(alert.clone());
                            return ClipperDecision::PersistentBlocked(alert);
                        }
                    }
                }
            }
        }

        let Some((new_kind, new_val)) = classify_target(&snapshot.text) else {
            return ClipperDecision::None;
        };

        let Some(base) = self.baseline.as_ref() else {
            self.baseline = Some(BaselineTarget {
                value: Zeroizing::new(new_val),
                captured_at: now,
                foreground_hwnd: snapshot.foreground.hwnd,
            });
            return ClipperDecision::None;
        };

        let within_ttl = now.duration_since(base.captured_at) <= BASELINE_TTL;
        if !within_ttl || *base.value == new_val {
            self.baseline = Some(BaselineTarget {
                value: Zeroizing::new(new_val),
                captured_at: now,
                foreground_hwnd: snapshot.foreground.hwnd,
            });
            return ClipperDecision::None;
        }

        let mut reasons = Vec::new();
        let fg_exe_norm = normalize_exe_name(&snapshot.foreground.exe);

        match &snapshot.owner {
            None => {
                reasons.push("OpenClipboard(NULL): скрытый владелец буфера".to_string());
            }
            Some(owner) => {
                let owner_exe_norm = normalize_exe_name(&owner.exe);
                let owner_path_norm = normalize_image_path(&owner.path);
                let fg_path_norm = normalize_image_path(&snapshot.foreground.path);
                let exe_mismatch = !owner_exe_norm.is_empty() && owner_exe_norm != fg_exe_norm;
                let pid_mismatch = owner.pid != 0
                    && snapshot.foreground.pid != 0
                    && owner.pid != snapshot.foreground.pid;
                let path_mismatch = !owner_path_norm.is_empty()
                    && !fg_path_norm.is_empty()
                    && owner_path_norm != fg_path_norm;

                if (exe_mismatch || pid_mismatch || path_mismatch)
                    && !is_owner_exempt(owner, &owner_exe_norm, policies)
                {
                    reasons.push(format!(
                        "Фоновый владелец {} (PID {}) != активное окно {} (PID {})",
                        if owner_exe_norm.is_empty() {
                            "Unknown"
                        } else {
                            &owner_exe_norm
                        },
                        owner.pid,
                        if fg_exe_norm.is_empty() {
                            "Unknown"
                        } else {
                            &fg_exe_norm
                        },
                        snapshot.foreground.pid
                    ));
                }
            }
        }

        let elapsed = now.duration_since(base.captured_at);
        if elapsed < FAST_SUBSTITUTION_WINDOW
            && snapshot.foreground.hwnd != 0
            && snapshot.foreground.hwnd == base.foreground_hwnd
        {
            reasons.push(format!(
                "Сверхбыстрая подмена за {} мс в том же окне",
                elapsed.as_millis()
            ));
        }

        if reasons.is_empty() {
            // Легитимная смена реквизита пользователем (другое окно или достаточная пауза).
            self.baseline = Some(BaselineTarget {
                value: Zeroizing::new(new_val),
                captured_at: now,
                foreground_hwnd: snapshot.foreground.hwnd,
            });
            return ClipperDecision::None;
        }

        let alert = self.build_alert(
            new_kind,
            &base.value,
            &new_val,
            snapshot,
            reasons,
            true,
            false,
            timestamp,
        );
        self.pending_restore = Some((Zeroizing::new((*base.value).clone()), now));
        self.active_alert = Some(alert.clone());
        ClipperDecision::Blocked(alert)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_alert(
        &self,
        kind: WalletKind,
        original: &str,
        spoofed: &str,
        snapshot: &ClipboardSnapshot,
        reasons: Vec<String>,
        can_restore: bool,
        persistent_detected: bool,
        timestamp: String,
    ) -> SubstitutionAlert {
        let (owner_summary, owner_exe, owner_pid, owner_path) = match &snapshot.owner {
            None => (
                "Неизвестный процесс (OpenClipboard(NULL))".to_string(),
                None,
                None,
                None,
            ),
            Some(owner) => (
                format!("{} (PID {})", owner.exe, owner.pid),
                Some(owner.exe.clone()),
                Some(owner.pid),
                if owner.path.is_empty() {
                    None
                } else {
                    Some(owner.path.clone())
                },
            ),
        };

        SubstitutionAlert {
            kind,
            kind_label: kind.display_name().to_string(),
            original_masked: mask_secret(original),
            spoofed_masked: mask_secret(spoofed),
            owner_summary,
            owner_exe,
            owner_pid,
            owner_path,
            reasons,
            can_restore,
            persistent_detected,
            timestamp,
        }
    }
}

fn normalize_image_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let without_verbatim = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    let normalized = without_verbatim
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    if normalized.is_empty() || normalized.split('\\').any(|seg| seg == "..") {
        return String::new();
    }
    normalized
}

fn is_trusted_builtin_owner(owner: &ClipboardOwner, owner_exe_norm: &str) -> bool {
    if !BUILTIN_OWNER_EXEMPTIONS.contains(&owner_exe_norm) {
        return false;
    }

    let norm_path = normalize_image_path(&owner.path);
    if norm_path.is_empty() {
        return false;
    }
    let Some(path_basename) = norm_path.rsplit('\\').next() else {
        return false;
    };
    if path_basename != owner_exe_norm {
        return false;
    }

    let system_root = normalize_image_path(
        &std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string()),
    );
    let system32 = format!("{system_root}\\system32");

    if owner_exe_norm == "rdpclip.exe" {
        return norm_path == format!("{system32}\\rdpclip.exe");
    }

    if norm_path == format!("{system32}\\{owner_exe_norm}") {
        return true;
    }

    let program_files = normalize_image_path(
        &std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string()),
    );
    let program_files_x86 = normalize_image_path(
        &std::env::var("ProgramFiles(x86)")
            .unwrap_or_else(|_| "C:\\Program Files (x86)".to_string()),
    );

    [program_files, program_files_x86]
        .into_iter()
        .filter(|dir| !dir.is_empty())
        .any(|dir| norm_path.starts_with(&format!("{dir}\\")))
}

fn is_owner_exempt(owner: &ClipboardOwner, owner_exe_norm: &str, policies: &[AppPolicy]) -> bool {
    if is_trusted_builtin_owner(owner, owner_exe_norm) {
        return true;
    }
    policies.iter().any(|policy| {
        policy.exe == owner_exe_norm && (policy.ignore || policy.anti_clipper == TriState::Disabled)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eth_addr(ch: char) -> String {
        format!("0x{}", std::iter::repeat_n(ch, 40).collect::<String>())
    }

    fn make_snap(
        text: String,
        at: Instant,
        fg_hwnd: usize,
        fg_exe: &str,
        owner: Option<ClipboardOwner>,
    ) -> ClipboardSnapshot {
        ClipboardSnapshot {
            text,
            sequence_number: 1,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: fg_hwnd,
                exe: fg_exe.to_string(),
                pid: 100,
                path: String::new(),
            },
            owner,
            captured_at: at,
        }
    }

    #[test]
    fn open_clipboard_null_triggers_block_and_restore_loop_guard() {
        let mut state = AntiClipperState::new();
        let t0 = Instant::now();
        let a = eth_addr('a');
        let b = eth_addr('b');

        let snap_a = make_snap(
            a.clone(),
            t0,
            10,
            "chrome.exe",
            Some(ClipboardOwner {
                hwnd: 10,
                exe: "chrome.exe".to_string(),
                pid: 100,
                path: String::new(),
            }),
        );
        assert_eq!(
            state.evaluate(&snap_a, &[], "12:00:00".to_string()),
            ClipperDecision::None
        );

        let snap_b = make_snap(
            b.clone(),
            t0 + Duration::from_millis(250),
            10,
            "chrome.exe",
            None,
        );
        let decision = state.evaluate(&snap_b, &[], "12:00:01".to_string());
        let ClipperDecision::Blocked(alert) = decision else {
            panic!("ожидалась блокировка подмены");
        };
        assert_eq!(
            alert.owner_summary,
            "Неизвестный процесс (OpenClipboard(NULL))"
        );
        assert!(alert.can_restore);

        let restored = state
            .take_restore_original(t0 + Duration::from_millis(400))
            .unwrap();
        assert_eq!(*restored, a);
        assert!(state
            .take_restore_original(t0 + Duration::from_millis(450))
            .is_none());

        // Клиппер тут же подменяет снова в окне 1500мс.
        let snap_b2 = make_snap(b, t0 + Duration::from_millis(600), 10, "chrome.exe", None);
        let persistent = state.evaluate(&snap_b2, &[], "12:00:02".to_string());
        let ClipperDecision::PersistentBlocked(alert2) = persistent else {
            panic!("ожидалась блокировка повторной подмены");
        };
        assert!(alert2.persistent_detected);
        assert!(!alert2.can_restore);
    }

    #[test]
    fn manual_copy_after_pause_or_focus_change_does_not_false_positive() {
        let mut state = AntiClipperState::new();
        let t0 = Instant::now();
        let a = eth_addr('1');
        let a2 = eth_addr('2');

        let owner_chrome = Some(ClipboardOwner {
            hwnd: 10,
            exe: "chrome.exe".to_string(),
            pid: 100,
            path: String::new(),
        });
        assert_eq!(
            state.evaluate(
                &make_snap(a, t0, 10, "chrome.exe", owner_chrome.clone()),
                &[],
                "12:00:00".to_string()
            ),
            ClipperDecision::None
        );

        // Прошло 3 секунды (> 1200 мс), владелец тот же — пользователь копирует адрес получателя.
        assert_eq!(
            state.evaluate(
                &make_snap(
                    a2,
                    t0 + Duration::from_secs(3),
                    10,
                    "chrome.exe",
                    owner_chrome
                ),
                &[],
                "12:00:03".to_string()
            ),
            ClipperDecision::None
        );
    }

    #[test]
    fn background_owner_process_mismatch_and_rdp_exemption() {
        let mut state = AntiClipperState::new();
        let t0 = Instant::now();
        let a = eth_addr('3');
        let b = eth_addr('4');

        let fg_owner = Some(ClipboardOwner {
            hwnd: 10,
            exe: "chrome.exe".to_string(),
            pid: 100,
            path: String::new(),
        });
        state.evaluate(
            &make_snap(a.clone(), t0, 10, "chrome.exe", fg_owner),
            &[],
            "12:00:00".to_string(),
        );

        // rdpclip.exe из доверенного System32 после 2 секунд не считается клиппером.
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let rdp_owner = Some(ClipboardOwner {
            hwnd: 99,
            exe: "rdpclip.exe".to_string(),
            pid: 999,
            path: format!("{system_root}\\System32\\rdpclip.exe"),
        });
        assert_eq!(
            state.evaluate(
                &make_snap(
                    b.clone(),
                    t0 + Duration::from_secs(2),
                    10,
                    "chrome.exe",
                    rdp_owner
                ),
                &[],
                "12:00:02".to_string()
            ),
            ClipperDecision::None
        );

        // Поддельный rdpclip.exe из C:\Temp\ не должен получать встроенное исключение.
        let spoofed_rdp_owner = Some(ClipboardOwner {
            hwnd: 98,
            exe: "rdpclip.exe".to_string(),
            pid: 998,
            path: "C:\\Temp\\rdpclip.exe".to_string(),
        });
        let spoofed_rdp_res = state.evaluate(
            &make_snap(
                a.clone(),
                t0 + Duration::from_secs(4),
                10,
                "chrome.exe",
                spoofed_rdp_owner,
            ),
            &[],
            "12:00:04".to_string(),
        );
        assert!(matches!(spoofed_rdp_res, ClipperDecision::Blocked(_)));
        state.dismiss_alert();

        // Переустановим базу с chrome.exe (PID 100, реальный путь).
        let chrome_snap_base = ClipboardSnapshot {
            text: b.clone(),
            sequence_number: 2,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: 10,
                exe: "chrome.exe".to_string(),
                pid: 100,
                path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe".to_string(),
            },
            owner: Some(ClipboardOwner {
                hwnd: 10,
                exe: "chrome.exe".to_string(),
                pid: 100,
                path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe".to_string(),
            }),
            captured_at: t0 + Duration::from_secs(5),
        };
        assert_eq!(
            state.evaluate(&chrome_snap_base, &[], "12:00:05".to_string()),
            ClipperDecision::None
        );

        // Другой процесс с тем же именем chrome.exe (PID 777, C:\Temp\chrome.exe) -> блокируется.
        let spoofed_chrome_snap = ClipboardSnapshot {
            text: a.clone(),
            sequence_number: 3,
            has_rich_format: false,
            foreground: ForegroundInfo {
                hwnd: 10,
                exe: "chrome.exe".to_string(),
                pid: 100,
                path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe".to_string(),
            },
            owner: Some(ClipboardOwner {
                hwnd: 77,
                exe: "chrome.exe".to_string(),
                pid: 777,
                path: "C:\\Temp\\chrome.exe".to_string(),
            }),
            captured_at: t0 + Duration::from_secs(8),
        };
        let spoofed_chrome_res = state.evaluate(&spoofed_chrome_snap, &[], "12:00:08".to_string());
        assert!(matches!(spoofed_chrome_res, ClipperDecision::Blocked(_)));
        state.dismiss_alert();

        // Возвращаем базу и проверяем неизвестный фоновый процесс evil.exe -> срабатывает.
        assert_eq!(
            state.evaluate(
                &make_snap(b, t0 + Duration::from_secs(9), 10, "chrome.exe", None),
                &[],
                "12:00:09".to_string(),
            ),
            ClipperDecision::None
        );
        let evil_owner = Some(ClipboardOwner {
            hwnd: 88,
            exe: "evil.exe".to_string(),
            pid: 666,
            path: "C:\\Temp\\evil.exe".to_string(),
        });
        let res = state.evaluate(
            &make_snap(
                a,
                t0 + Duration::from_secs(12),
                10,
                "chrome.exe",
                evil_owner,
            ),
            &[],
            "12:00:12".to_string(),
        );
        assert!(matches!(res, ClipperDecision::Blocked(_)));
    }

    #[test]
    fn cross_format_bitcoin_foreign_owner_replacement_is_blocked() {
        let mut state = AntiClipperState::new();
        let t0 = Instant::now();
        let mut legacy_raw = vec![0x00u8];
        legacy_raw.extend_from_slice(&[0x11u8; 20]);
        let btc_legacy = bs58::encode(legacy_raw).with_check().into_string();
        let btc_segwit = bech32::segwit::encode_v0(bech32::hrp::BC, &[0x75u8; 20]).unwrap();

        let chrome_owner = Some(ClipboardOwner {
            hwnd: 10,
            exe: "chrome.exe".to_string(),
            pid: 100,
            path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe".to_string(),
        });
        assert_eq!(
            state.evaluate(
                &ClipboardSnapshot {
                    text: btc_legacy.clone(),
                    sequence_number: 1,
                    has_rich_format: false,
                    foreground: ForegroundInfo {
                        hwnd: 10,
                        exe: "chrome.exe".to_string(),
                        pid: 100,
                        path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"
                            .to_string(),
                    },
                    owner: chrome_owner.clone(),
                    captured_at: t0,
                },
                &[],
                "12:00:00".to_string(),
            ),
            ClipperDecision::None
        );

        let evil_owner = Some(ClipboardOwner {
            hwnd: 88,
            exe: "evil.exe".to_string(),
            pid: 666,
            path: "C:\\Temp\\evil.exe".to_string(),
        });

        // Подмена BTC Legacy -> BTC SegWit чужим процессом в пределах TTL (через 3с > 1200мс).
        let res = state.evaluate(
            &make_snap(
                btc_segwit.clone(),
                t0 + Duration::from_secs(3),
                10,
                "chrome.exe",
                evil_owner.clone(),
            ),
            &[],
            "12:00:03".to_string(),
        );
        assert!(matches!(res, ClipperDecision::Blocked(_)));

        // Обратное направление: база BTC SegWit -> подмена на BTC Legacy.
        state.clear_all();
        assert_eq!(
            state.evaluate(
                &ClipboardSnapshot {
                    text: btc_segwit,
                    sequence_number: 2,
                    has_rich_format: false,
                    foreground: ForegroundInfo {
                        hwnd: 10,
                        exe: "chrome.exe".to_string(),
                        pid: 100,
                        path: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"
                            .to_string(),
                    },
                    owner: chrome_owner,
                    captured_at: t0 + Duration::from_secs(10),
                },
                &[],
                "12:00:10".to_string(),
            ),
            ClipperDecision::None
        );
        let res2 = state.evaluate(
            &make_snap(
                btc_legacy,
                t0 + Duration::from_secs(13),
                10,
                "chrome.exe",
                evil_owner,
            ),
            &[],
            "12:00:13".to_string(),
        );
        assert!(matches!(res2, ClipperDecision::Blocked(_)));
    }
}
