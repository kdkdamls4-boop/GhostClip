use crate::core::settings::{normalize_exe_name, AppPolicy, ShieldSettings, TimerPolicy, TriState};
use serde::{Deserialize, Serialize};

/// Эффективные правила защиты, вычисленные из глобальных настроек и политики `.exe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectivePolicy {
    pub ignore: bool,
    pub clean_urls: bool,
    pub anti_clipper: bool,
    pub secret_timer_seconds: Option<u32>,
    pub overrides_global: bool,
}

fn resolve_tristate(policy: TriState, global_value: bool) -> (bool, bool) {
    match policy {
        TriState::Inherit => (global_value, false),
        TriState::Enabled => (true, !global_value),
        TriState::Disabled => (false, global_value),
    }
}

/// Разрешает эффективные настройки защиты для активного приложения.
pub fn resolve_effective_policy(settings: &ShieldSettings, exe_name: &str) -> EffectivePolicy {
    let normalized = normalize_exe_name(exe_name);
    let policy: Option<&AppPolicy> = if normalized.is_empty() || normalized == "unknown" {
        None
    } else {
        settings.app_policies.iter().find(|p| p.exe == normalized)
    };

    let Some(policy) = policy else {
        return EffectivePolicy {
            ignore: false,
            clean_urls: settings.clean_urls,
            anti_clipper: settings.anti_clipper,
            secret_timer_seconds: if settings.auto_shred_timer {
                Some(settings.timer_seconds)
            } else {
                None
            },
            overrides_global: false,
        };
    };

    let (clean_urls, clean_overridden) = resolve_tristate(policy.clean_urls, settings.clean_urls);
    let (anti_clipper, clipper_overridden) =
        resolve_tristate(policy.anti_clipper, settings.anti_clipper);

    let (secret_timer_seconds, timer_overridden) = match policy.secret_timer {
        TimerPolicy::Inherit => (
            if settings.auto_shred_timer {
                Some(settings.timer_seconds)
            } else {
                None
            },
            false,
        ),
        TimerPolicy::Disabled => (None, settings.auto_shred_timer),
        TimerPolicy::Custom(sec) => (
            Some(sec),
            !settings.auto_shred_timer || sec != settings.timer_seconds,
        ),
    };

    EffectivePolicy {
        ignore: policy.ignore,
        clean_urls,
        anti_clipper,
        secret_timer_seconds,
        overrides_global: policy.ignore
            || clean_overridden
            || clipper_overridden
            || timer_overridden,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::AppPolicy;

    #[test]
    fn inherits_global_flags_by_default() {
        let settings = ShieldSettings::default();
        let eff = resolve_effective_policy(&settings, "Telegram.exe");
        assert!(!eff.ignore);
        assert!(eff.clean_urls);
        assert!(eff.anti_clipper);
        assert_eq!(eff.secret_timer_seconds, Some(45));
        assert!(!eff.overrides_global);
    }

    #[test]
    fn password_manager_policy_overrides_url_cleaning() {
        let settings = ShieldSettings::default();
        let eff = resolve_effective_policy(&settings, "C:\\Apps\\KeePassXC.exe");
        assert!(!eff.clean_urls);
        assert!(eff.anti_clipper);
        assert!(eff.overrides_global);
    }

    #[test]
    fn custom_timer_and_ignore_work() {
        let mut settings = ShieldSettings::default();
        settings
            .upsert_app_policy(AppPolicy {
                exe: "notepad.exe".to_string(),
                ignore: true,
                clean_urls: TriState::Inherit,
                anti_clipper: TriState::Inherit,
                secret_timer: TimerPolicy::Custom(15),
            })
            .unwrap();

        let eff = resolve_effective_policy(&settings, "notepad.exe");
        assert!(eff.ignore);
        assert_eq!(eff.secret_timer_seconds, Some(15));
        assert!(eff.overrides_global);
    }
}
