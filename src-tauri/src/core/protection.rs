use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Визуальное состояние иконки системного трея.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrayVisualState {
    Active,
    TimerArmed,
    Snoozed,
    ClipperAlert,
}

/// Состояние защиты: активный режим паузы (Snooze) и таймер самоуничтожения секрета.
#[derive(Debug)]
pub struct ProtectionState {
    snooze_until: Option<Instant>,
    snooze_until_unix_ms: Option<u64>,
    timer_epoch: u64,
    timer_armed: bool,
    timer_deadline: Option<Instant>,
    timer_total_sec: u32,
}

impl Default for ProtectionState {
    fn default() -> Self {
        Self::new()
    }
}

impl ProtectionState {
    pub fn new() -> Self {
        Self {
            snooze_until: None,
            snooze_until_unix_ms: None,
            timer_epoch: 0,
            timer_armed: false,
            timer_deadline: None,
            timer_total_sec: 0,
        }
    }

    /// Активирует паузу защиты (Snooze) на указанное число секунд.
    pub fn start_snooze(&mut self, seconds: u64, now: Instant) {
        let dur = Duration::from_secs(seconds);
        self.snooze_until = Some(now + dur);
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.snooze_until_unix_ms = Some(now_ms + seconds * 1000);
    }

    /// Немедленно снимает паузу защиты.
    pub fn resume_snooze(&mut self) {
        self.snooze_until = None;
        self.snooze_until_unix_ms = None;
    }

    /// Проверяет, истекла ли пауза. Если истекла прямо сейчас, возвращает `true`.
    pub fn check_snooze_expired(&mut self, now: Instant) -> bool {
        if let Some(until) = self.snooze_until {
            if now >= until {
                self.snooze_until = None;
                self.snooze_until_unix_ms = None;
                return true;
            }
        }
        false
    }

    pub fn is_snoozed(&self, now: Instant) -> bool {
        self.snooze_until.is_some_and(|until| now < until)
    }

    pub fn remaining_snooze_sec(&self, now: Instant) -> u32 {
        match self.snooze_until {
            Some(until) if now < until => {
                until.duration_since(now).as_secs().min(u32::MAX as u64) as u32 + 1
            }
            _ => 0,
        }
    }

    pub fn snooze_until_unix_ms(&self, now: Instant) -> Option<u64> {
        if self.is_snoozed(now) {
            self.snooze_until_unix_ms
        } else {
            None
        }
    }

    /// Взводит таймер самоуничтожения секрета и возвращает новый `epoch`.
    pub fn arm_timer(&mut self, seconds: u32, now: Instant) -> u64 {
        self.timer_epoch = self.timer_epoch.wrapping_add(1);
        self.timer_armed = true;
        self.timer_total_sec = seconds;
        self.timer_deadline = Some(now + Duration::from_secs(seconds as u64));
        self.timer_epoch
    }

    /// Снимает таймер самоуничтожения.
    pub fn disarm_timer(&mut self) -> bool {
        let was_armed = self.timer_armed;
        self.timer_epoch = self.timer_epoch.wrapping_add(1);
        self.timer_armed = false;
        self.timer_deadline = None;
        self.timer_total_sec = 0;
        was_armed
    }

    /// Проверяет, истёк ли активный таймер на момент `now`, не сбрасывая его состояние.
    pub fn is_timer_expired(&self, now: Instant) -> bool {
        self.timer_armed && self.timer_deadline.is_some_and(|deadline| now >= deadline)
    }

    /// Проверяет срабатывание таймера; возвращает `true` ровно один раз при достижении дедлайна.
    pub fn take_if_timer_expired(&mut self, now: Instant) -> bool {
        if self.is_timer_expired(now) {
            self.timer_armed = false;
            self.timer_deadline = None;
            self.timer_total_sec = 0;
            return true;
        }
        false
    }

    pub fn is_timer_armed(&self) -> bool {
        self.timer_armed
    }

    pub fn remaining_timer_sec(&self, now: Instant) -> u32 {
        if !self.timer_armed {
            return 0;
        }
        match self.timer_deadline {
            Some(deadline) if now < deadline => {
                let rem = deadline.duration_since(now).as_secs_f64().ceil() as u32;
                rem.min(self.timer_total_sec.max(rem))
            }
            _ => 0,
        }
    }

    pub fn total_timer_sec(&self) -> u32 {
        if self.timer_armed {
            self.timer_total_sec
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snooze_lifecycle_tracks_remaining_and_expiration() {
        let mut p = ProtectionState::new();
        let t0 = Instant::now();
        assert!(!p.is_snoozed(t0));

        p.start_snooze(300, t0);
        assert!(p.is_snoozed(t0 + Duration::from_secs(10)));
        assert!(!p.check_snooze_expired(t0 + Duration::from_secs(299)));
        assert!(p.check_snooze_expired(t0 + Duration::from_secs(300)));
        assert!(!p.is_snoozed(t0 + Duration::from_secs(300)));
    }

    #[test]
    fn timer_arm_disarm_and_expire() {
        let mut p = ProtectionState::new();
        let t0 = Instant::now();
        p.arm_timer(45, t0);
        assert!(p.is_timer_armed());
        assert_eq!(p.remaining_timer_sec(t0 + Duration::from_secs(5)), 40);
        assert!(!p.take_if_timer_expired(t0 + Duration::from_secs(44)));
        assert!(p.take_if_timer_expired(t0 + Duration::from_secs(45)));
        assert!(!p.is_timer_armed());
        assert!(!p.take_if_timer_expired(t0 + Duration::from_secs(46)));
    }
}
