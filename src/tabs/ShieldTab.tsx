import {
  Check,
  EyeOff,
  FileText,
  History,
  KeyRound,
  Link2,
  Lock,
  PauseCircle,
  PlayCircle,
  Radar,
  Shredder,
  Timer,
  type LucideIcon,
} from "lucide-react";
import { motion } from "motion/react";
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FocusEvent,
} from "react";
import { TimerRing, type WipePulse } from "../components/TimerRing";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { GC_EASE_OUT_EXPO } from "../lib/motion";
import {
  logRowStyleVars,
  resolveLogAnimationClass,
  useUiPrefsStore,
} from "../store/useUiPrefsStore";
import type {
  AuditUiEvent,
  EventCategory,
  HotkeyStatusDto,
  OptionKey,
  ProtectionDto,
  ShieldSettings,
  SubstitutionAlert,
} from "../lib/types";

interface ShieldTabProps {
  config: ShieldSettings;
  protection: ProtectionDto;
  activeAlert: SubstitutionAlert | null;
  hotkey: HotkeyStatusDto;
  events: AuditUiEvent[];
  onToggleOption: (key: OptionKey) => void;
  onClearClipboard: () => Promise<void>;
  onPanic: () => Promise<void>;
  onSnooze: (minutes: number) => void;
  onResume: () => void;
  onOpenJournal: () => void;
}

interface ModuleSpec {
  key: OptionKey;
  label: string;
  description: string;
  icon: LucideIcon;
}

interface WaveItem extends WipePulse {
  originX: string;
  originY: string;
}

const SNOOZE_PRESETS = [5, 15, 30, 60] as const;

const HYGIENE_MODULES: ModuleSpec[] = [
  {
    key: "clean_urls",
    label: "Очистка ссылок",
    description: "Удаляет рекламные и трекинг-метки (UTM, fbclid, gclid, si)",
    icon: Link2,
  },
  {
    key: "clean_zero_width",
    label: "Скрытые символы",
    description: "Убирает невидимые Unicode-символы и скрытые метки текста",
    icon: EyeOff,
  },
  {
    key: "detect_secrets",
    label: "Поиск секретов",
    description: "Распознаёт API-ключи, токены, .env, карты и сид-фразы",
    icon: KeyRound,
  },
  {
    key: "auto_shred_timer",
    label: "Автоочистка секретов",
    description: "Удаляет найденный секрет из буфера по истечении таймера",
    icon: Timer,
  },
];

const SYSTEM_MODULES: ModuleSpec[] = [
  {
    key: "anti_clipper",
    label: "Защита от подмены",
    description: "Блокирует фоновую подмену криптокошельков и банковских карт",
    icon: Radar,
  },
  {
    key: "shred_win_v",
    label: "Очистка истории Win+V",
    description: "Стирает системную историю буфера Windows при очистке",
    icon: History,
  },
  {
    key: "wipe_on_lock_sleep",
    label: "Очистка при блокировке",
    description: "Очищает буфер обмена при блокировке экрана (Win+L) и сне",
    icon: Lock,
  },
  {
    key: "audit_logging",
    label: "Журнал событий",
    description: "Ведёт локальную историю действий с маскировкой секретов",
    icon: FileText,
  },
];

function optionValue(config: ShieldSettings, key: OptionKey): boolean {
  switch (key) {
    case "clean_urls":
      return config.cleanUrls;
    case "clean_zero_width":
      return config.cleanZeroWidth;
    case "detect_secrets":
      return config.detectSecrets;
    case "auto_shred_timer":
      return config.autoShredTimer;
    case "shred_win_v":
      return config.shredWinV;
    case "anti_clipper":
      return config.antiClipper;
    case "wipe_on_lock_sleep":
      return config.wipeOnLockSleep;
    case "audit_logging":
      return config.auditLogging;
    case "open_window_on_clipper_alert":
      return config.openWindowOnClipperAlert;
  }
}

function eventPillClass(category: EventCategory): string {
  switch (category) {
    case "clipper":
      return "bg-[#FF2E2E]/14 text-[#FF8A8A] border border-[#FF2E2E]/35";
    case "secret":
      return "bg-[#F59E0B]/14 text-[#FCD34D] border border-[#F59E0B]/30";
    case "clean":
      return "bg-[#38BDF8]/14 text-[#7DD3FC] border border-[#38BDF8]/30";
    case "system":
      return "bg-black/45 text-[#94A3B8] border border-white/[0.10]";
  }
}

export function ShieldTab({
  config,
  protection,
  activeAlert,
  hotkey,
  events,
  onToggleOption,
  onClearClipboard,
  onPanic,
  onSnooze,
  onResume,
  onOpenJournal,
}: ShieldTabProps) {
  const [waves, setWaves] = useState<WaveItem[]>([]);
  const [feedback, setFeedback] = useState<"clean" | "panic" | null>(null);
  const [wiping, setWiping] = useState<"clean" | "panic" | null>(null);
  const [panicKickSeq, setPanicKickSeq] = useState(0);
  const [initialMaxId] = useState(() => events[0]?.id ?? 0);

  const [shieldHovered, setShieldHovered] = useState(false);
  const [branchesOpen, setBranchesOpen] = useState(false);
  const [branchAccent, setBranchAccent] = useState<
    "neutral" | "pause" | "panic"
  >("neutral");
  const [snoozeMinutes, setSnoozeMinutes] = useState(15);
  const [lastSnoozeTotalSec, setLastSnoozeTotalSec] = useState(900);

  const logAnimation = useUiPrefsStore((s) => s.logAnimation);
  const shieldPreHoverEnabled = useUiPrefsStore((s) => s.shieldPreHoverEnabled);

  const heroRef = useRef<HTMLDivElement | null>(null);
  const shieldAnchorRef = useRef<HTMLDivElement | null>(null);
  const hubRef = useRef<HTMLDivElement | null>(null);
  const mountedRef = useRef(true);
  const sliderDraggingRef = useRef(false);
  const closeBranchesTimerRef = useRef<number | undefined>(undefined);
  const waveSeqRef = useRef(0);
  const waveTimersRef = useRef<number[]>([]);
  const feedbackTimerRef = useRef<number | undefined>(undefined);

  const cancelCloseTimer = useCallback(() => {
    if (closeBranchesTimerRef.current !== undefined) {
      window.clearTimeout(closeBranchesTimerRef.current);
      closeBranchesTimerRef.current = undefined;
    }
  }, []);

  const scheduleClose = useCallback(
    (delay = 280) => {
      cancelCloseTimer();
      closeBranchesTimerRef.current = window.setTimeout(() => {
        if (sliderDraggingRef.current) return;
        setBranchesOpen(false);
        setBranchAccent("neutral");
      }, delay);
    },
    [cancelCloseTimer],
  );

  useEffect(() => {
    mountedRef.current = true;
    const handleGlobalPointerRelease = (event: PointerEvent) => {
      if (!sliderDraggingRef.current) return;
      sliderDraggingRef.current = false;
      const target = document.elementFromPoint(event.clientX, event.clientY);
      if (!hubRef.current || !target || !hubRef.current.contains(target)) {
        scheduleClose(280);
      }
    };

    window.addEventListener("pointerup", handleGlobalPointerRelease);
    window.addEventListener("pointercancel", handleGlobalPointerRelease);

    return () => {
      mountedRef.current = false;
      window.removeEventListener("pointerup", handleGlobalPointerRelease);
      window.removeEventListener("pointercancel", handleGlobalPointerRelease);
      for (const timerId of waveTimersRef.current) {
        window.clearTimeout(timerId);
      }
      if (feedbackTimerRef.current !== undefined) {
        window.clearTimeout(feedbackTimerRef.current);
      }
      if (closeBranchesTimerRef.current !== undefined) {
        window.clearTimeout(closeBranchesTimerRef.current);
      }
    };
  }, [scheduleClose]);

  const triggerWipeEffect = (tone: "clean" | "panic") => {
    waveSeqRef.current += 1;
    const id = waveSeqRef.current;

    let originX = "50%";
    let originY = "58%";
    if (heroRef.current && shieldAnchorRef.current) {
      const heroRect = heroRef.current.getBoundingClientRect();
      const shieldRect = shieldAnchorRef.current.getBoundingClientRect();
      if (heroRect.width > 0 && heroRect.height > 0) {
        originX = `${shieldRect.left - heroRect.left + shieldRect.width / 2}px`;
        originY = `${shieldRect.top - heroRect.top + shieldRect.height / 2}px`;
      }
    }

    setWaves((prev) => [...prev.slice(-4), { id, tone, originX, originY }]);
    setFeedback(tone);
    if (tone === "panic") {
      setPanicKickSeq((prev) => prev + 1);
    }

    const waveTimer = window.setTimeout(() => {
      setWaves((prev) => prev.filter((item) => item.id !== id));
      waveTimersRef.current = waveTimersRef.current.filter(
        (timerId) => timerId !== waveTimer,
      );
    }, 760);
    waveTimersRef.current.push(waveTimer);

    if (feedbackTimerRef.current !== undefined) {
      window.clearTimeout(feedbackTimerRef.current);
    }
    feedbackTimerRef.current = window.setTimeout(() => {
      setFeedback(null);
    }, 1400);
  };

  const openFromShield = () => {
    cancelCloseTimer();
    setShieldHovered(true);
    setBranchesOpen(true);
  };

  const handleHubPointerLeave = () => {
    setShieldHovered(false);
    if (!sliderDraggingRef.current) {
      scheduleClose(280);
    }
  };

  const handleHubFocus = () => {
    cancelCloseTimer();
    setBranchesOpen(true);
  };

  const handleHubBlur = (event: FocusEvent<HTMLDivElement>) => {
    const nextTarget = event.relatedTarget as Node | null;
    if (hubRef.current && nextTarget && hubRef.current.contains(nextTarget)) {
      return;
    }
    if (!sliderDraggingRef.current) {
      scheduleClose(180);
    }
  };

  const runWipeAction = async (
    tone: "clean" | "panic",
    action: () => Promise<void>,
  ) => {
    if (wiping !== null) return;
    setWiping(tone);
    try {
      await action();
      if (mountedRef.current) {
        triggerWipeEffect(tone);
      }
    } catch {
      // Ошибка уже отражена в errorBanner через useShieldStore.
    } finally {
      if (mountedRef.current) {
        setWiping(null);
      }
    }
  };

  const handleClearClick = () => {
    void runWipeAction("clean", onClearClipboard);
  };

  const handlePanicClick = () => {
    void runWipeAction("panic", onPanic);
  };

  const handleSnoozeClick = () => {
    setLastSnoozeTotalSec(snoozeMinutes * 60);
    onSnooze(snoozeMinutes);
  };

  const hygieneActive = HYGIENE_MODULES.filter((mod) =>
    optionValue(config, mod.key),
  ).length;
  const systemActive = SYSTEM_MODULES.filter((mod) =>
    optionValue(config, mod.key),
  ).length;
  const activeCount = hygieneActive + systemActive;

  let glowColor = "rgba(56, 189, 248, 0.16)";
  let heroTitle = "Буфер обмена под защитой";
  let matrixCounter = `${activeCount}/8`;
  let matrixSub = "MODULES ARMED";
  let matrixClass = "text-[#FFFFFF]";
  let statusBadgeText = "SHIELD ONLINE";
  let statusDotClass = "bg-[#38BDF8] shadow-[0_0_8px_#38BDF8]";

  if (activeAlert !== null) {
    glowColor = "rgba(255, 46, 46, 0.22)";
    heroTitle = "Перехвачена попытка подмены";
    matrixCounter = "ALERT";
    matrixSub = "CLIPPER BLOCKED";
    matrixClass = "text-[#FF4D4D]";
    statusBadgeText = "CLIPPER ALERT";
    statusDotClass = "bg-[#FF2E2E] shadow-[0_0_8px_#FF2E2E] gc-status-pulse";
  } else if (protection.snoozed) {
    glowColor = "rgba(113, 113, 122, 0.14)";
    heroTitle = "Защита на паузе";
    matrixCounter = "PAUSE";
    matrixSub = "STANDBY MODE";
    matrixClass = "text-[#A1A1AA]";
    statusBadgeText = "STANDBY";
    statusDotClass = "bg-[#71717A]";
  } else if (protection.timerArmed) {
    glowColor = "rgba(245, 158, 11, 0.18)";
    heroTitle = `В буфере секрет — очистка через ${protection.timerRemainingSec} с`;
    matrixCounter = `${String(protection.timerRemainingSec).padStart(2, "0")}s`;
    matrixSub = "AUTO WIPE";
    matrixClass = "text-[#FCD34D]";
    statusBadgeText = "AUTO WIPE";
    statusDotClass = "bg-[#F59E0B] shadow-[0_0_8px_#F59E0B] gc-status-pulse";
  }

  const heroSubtitle = protection.snoozed
    ? "Автообработка приостановлена. Очистка при блокировке и «Полная зачистка» продолжают работать."
    : `Автоочистка секретов через ${config.timerSeconds} с · Активно ${activeCount} из 8 модулей`;

  const hotkeyParts = hotkey.accelerator
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);

  const latestPulse = waves[waves.length - 1] ?? null;
  const snoozeSliderPct = ((snoozeMinutes - 1) / 59) * 100;
  const snoozeMinsLeft = Math.floor(protection.snoozeRemainingSec / 60);
  const snoozeSecsLeft = protection.snoozeRemainingSec % 60;

  return (
    <div className="space-y-5">
      {/* Стеклянный орбитальный Hero Nothing × Frosted Glass с центральным кругом щита */}
      <motion.section
        initial={{ opacity: 0, y: 6 }}
        animate={
          panicKickSeq > 0
            ? { opacity: 1, y: 0, scale: [1, 0.992, 1] }
            : { opacity: 1, y: 0, scale: 1 }
        }
        transition={{ duration: 0.24, ease: GC_EASE_OUT_EXPO }}
      >
        <div
          ref={heroRef}
          data-liquid="hero"
          className="gc-glass gc-liquid relative rounded-[22px]"
        >
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 z-[3] rounded-[22px] overflow-hidden"
            style={{
              background: `radial-gradient(ellipse 68% 95% at 50% 58%, ${glowColor}, transparent 70%)`,
            }}
          >
            {/* Радиальные волны строго от центра центрального Круга защитника */}
            {waves.map((wave) => (
              <div key={wave.id} className="contents">
                <div
                  style={{ left: wave.originX, top: wave.originY }}
                  className={`gc-shield-shockwave ${wave.tone === "panic" ? "panic" : ""}`}
                />
                <div
                  style={{ left: wave.originX, top: wave.originY }}
                  className={`gc-shield-ring-expand ${wave.tone === "panic" ? "panic" : ""}`}
                />
              </div>
            ))}
          </div>

          {/* Верхняя техническая строка Nothing OS + центрированный заголовок */}
          <div className="relative z-10 px-6 pt-5 pb-2">
            <div className="flex items-center justify-between gap-4">
              <div
                data-liquid="btn"
                className="gc-liquid inline-flex items-center gap-2 px-3 py-1 rounded-full bg-white/[0.04] border border-white/[0.08] cursor-default"
              >
                <span
                  className={`relative z-10 w-1.5 h-1.5 rounded-full ${statusDotClass}`}
                />
                <span className="relative z-10 font-mono text-[10px] tracking-[0.14em] text-[#CBD5E1]">
                  {statusBadgeText}
                </span>
              </div>

              <div
                data-liquid="btn"
                className="gc-liquid px-3 py-1 rounded-full bg-white/[0.04] border border-white/[0.08] flex items-center gap-2.5 cursor-default"
              >
                <span className="relative z-10 font-mono text-[10px] tracking-[0.14em] text-[#71717A] hidden sm:inline">
                  {matrixSub}
                </span>
                <span
                  className={`relative z-10 font-mono text-base font-bold tracking-tight tabular-nums ${matrixClass}`}
                >
                  {matrixCounter}
                </span>
              </div>
            </div>

            <div className="text-center mt-2 space-y-1">
              <h1 className="font-[var(--font-display)] text-[19px] font-semibold tracking-[-0.02em] text-[#FFFFFF] leading-snug">
                {heroTitle}
              </h1>
              <p className="text-xs text-[#94A3B8] leading-relaxed max-w-[600px] mx-auto">
                {heroSubtitle}
              </p>
            </div>
          </div>

          {/* Увеличенная вниз центральная орбитальная сцена: круг в центре + 2 ветки при наведении */}
          <div className="relative z-20 px-6 pt-4 pb-20 min-h-[252px] flex flex-col items-center justify-start">
          <div
            ref={hubRef}
            onPointerLeave={handleHubPointerLeave}
            onFocusCapture={handleHubFocus}
            onBlurCapture={handleHubBlur}
            className="w-full flex flex-col items-center"
          >
            <div className="w-full grid grid-cols-[1fr_auto_1fr] items-center">
              {/* Левая колонка: Ветка 1 («Пауза» + выдвижной ползунок вниз) */}
              <div className="flex items-center justify-end pr-1 min-w-0">
                <motion.div
                  initial={false}
                  animate={
                    branchesOpen
                      ? { opacity: 1, x: 0, scale: 1 }
                      : { opacity: 0, x: 26, scale: 0.92 }
                  }
                  transition={{ duration: 0.22, ease: GC_EASE_OUT_EXPO }}
                  onPointerEnter={() => {
                    if (!branchesOpen) return;
                    cancelCloseTimer();
                    setBranchAccent("pause");
                  }}
                  onPointerLeave={() => {
                    setBranchAccent((curr) =>
                      curr === "pause" ? "neutral" : curr,
                    );
                  }}
                  className={`flex items-center ${
                    branchesOpen ? "pointer-events-auto" : "pointer-events-none"
                  }`}
                >
                  <div className="relative flex flex-col items-end">
                    {protection.snoozed ? (
                      <>
                        <button
                          type="button"
                          data-liquid="btn"
                          onClick={onResume}
                          className="gc-liquid px-4 py-2 rounded-full text-xs font-semibold bg-[#38BDF8] hover:bg-[#7DD3FC] text-[#050608] shadow-[0_6px_20px_rgba(56,189,248,0.28)] transition-colors flex items-center gap-2 whitespace-nowrap cursor-pointer"
                        >
                          <PlayCircle className="relative z-10 w-3.5 h-3.5 shrink-0" />
                          <span className="relative z-10">Возобновить</span>
                        </button>
                        <div className="mt-1.5 text-[10px] font-mono tabular-nums text-[#94A3B8] whitespace-nowrap">
                          Осталось {String(snoozeMinsLeft).padStart(2, "0")}:
                          {String(snoozeSecsLeft).padStart(2, "0")}
                        </div>
                      </>
                    ) : (
                      <>
                        <button
                          type="button"
                          data-liquid="btn"
                          aria-label={`Пауза на ${snoozeMinutes} мин`}
                          onClick={handleSnoozeClick}
                          className="gc-liquid px-4 py-2 rounded-full text-xs font-medium bg-white/[0.08] hover:bg-white/[0.15] text-[#F1F5F9] border border-white/[0.15] shadow-[0_8px_24px_rgba(0,0,0,0.35)] transition-colors flex items-center gap-2 whitespace-nowrap cursor-pointer"
                        >
                          <PauseCircle className="relative z-10 w-3.5 h-3.5 text-[#38BDF8] shrink-0" />
                          <span className="relative z-10">Пауза</span>
                          <span className="relative z-10 font-mono text-[11px] tabular-nums text-[#7DD3FC] px-1.5 py-0.5 rounded-full bg-[#38BDF8]/12 border border-[#38BDF8]/25">
                            {snoozeMinutes} мин
                          </span>
                        </button>

                        {/* Выдвижной ползунок времени вниз (монтируется только при открытых ветках) */}
                        {branchesOpen && (
                          <motion.div
                            initial={{ opacity: 0, y: -10 }}
                            animate={{ opacity: 1, y: 0 }}
                            transition={{
                              duration: 0.22,
                              delay: 0.06,
                              ease: GC_EASE_OUT_EXPO,
                            }}
                            className="absolute top-full right-0 pt-2.5 w-[228px] z-30"
                          >
                            <div
                              aria-hidden="true"
                              className="h-2.5 w-px bg-gradient-to-b from-[#38BDF8]/50 to-white/15 mx-auto -mt-2.5"
                            />
                            <div className="rounded-2xl border border-white/[0.12] bg-[#0B0F17]/95 px-3.5 py-2.5 shadow-xl space-y-2">
                              <div className="flex items-center justify-between">
                                <span className="font-mono text-[9.5px] uppercase tracking-[0.12em] text-[#71717A]">
                                  ВРЕМЯ ПАУЗЫ
                                </span>
                                <span className="font-mono text-[11px] font-semibold tabular-nums text-[#7DD3FC]">
                                  {snoozeMinutes} мин
                                </span>
                              </div>

                              <input
                                type="range"
                                min={1}
                                max={60}
                                step={1}
                                value={snoozeMinutes}
                                aria-label="Время паузы в минутах"
                                onPointerDown={() => {
                                  sliderDraggingRef.current = true;
                                  cancelCloseTimer();
                                }}
                                onChange={(event) => {
                                  const val = Number(event.target.value);
                                  if (!Number.isNaN(val)) {
                                    setSnoozeMinutes(
                                      Math.min(60, Math.max(1, val)),
                                    );
                                  }
                                }}
                                className="gc-range w-full block"
                                style={{
                                  background: `linear-gradient(to right, #38BDF8 0%, #38BDF8 ${snoozeSliderPct}%, rgba(255,255,255,0.14) ${snoozeSliderPct}%, rgba(255,255,255,0.14) 100%)`,
                                }}
                              />

                              <div className="grid grid-cols-4 gap-1">
                                {SNOOZE_PRESETS.map((preset) => {
                                  const active = snoozeMinutes === preset;
                                  return (
                                    <button
                                      key={preset}
                                      type="button"
                                      data-liquid="btn"
                                      onClick={() => setSnoozeMinutes(preset)}
                                      className={`gc-liquid py-1 rounded-lg font-mono text-[10px] tabular-nums border transition-colors cursor-pointer ${
                                        active
                                          ? "bg-[#38BDF8]/20 text-[#E0F2FE] border-[#38BDF8]/45"
                                          : "bg-white/[0.04] text-[#94A3B8] border-white/[0.08] hover:bg-white/[0.1] hover:text-white"
                                      }`}
                                    >
                                      <span className="relative z-10">
                                        {preset}м
                                      </span>
                                    </button>
                                  );
                                })}
                              </div>
                            </div>
                          </motion.div>
                        )}
                      </>
                    )}
                  </div>

                  {/* Соединительная линия от левой ветки к кругу щита */}
                  <motion.div
                    aria-hidden="true"
                    initial={false}
                    animate={{ scaleX: branchesOpen ? 1 : 0 }}
                    transition={{ duration: 0.22, ease: GC_EASE_OUT_EXPO }}
                    className="relative w-9 sm:w-12 h-px origin-right bg-gradient-to-l from-[#38BDF8]/65 to-white/15 shrink-0 ml-2 mr-2"
                  >
                    <span className="absolute left-0 top-1/2 -translate-y-1/2 w-1.5 h-1.5 rounded-full bg-[#38BDF8]" />
                  </motion.div>
                </motion.div>
              </div>

              {/* Центральная колонка: Круг щита */}
              <div
                ref={shieldAnchorRef}
                onPointerEnter={
                  shieldPreHoverEnabled
                    ? () => {
                        cancelCloseTimer();
                        setBranchesOpen(true);
                      }
                    : undefined
                }
                className={`relative flex items-center justify-center ${
                  shieldPreHoverEnabled ? "px-5 py-3 -mx-5 -my-3" : ""
                }`}
              >
                <button
                  type="button"
                  data-liquid="orb"
                  aria-label="Очистить буфер"
                  title="Очистить буфер обмена"
                  disabled={wiping !== null}
                  onClick={handleClearClick}
                  onPointerEnter={openFromShield}
                  onPointerLeave={() => setShieldHovered(false)}
                  className="gc-liquid-orb relative rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#38BDF8]/60 disabled:opacity-60 cursor-pointer"
                >
                  <TimerRing
                    timerArmed={protection.timerArmed}
                    timerRemainingSec={protection.timerRemainingSec}
                    timerTotalSec={protection.timerTotalSec}
                    snoozed={protection.snoozed}
                    snoozeRemainingSec={protection.snoozeRemainingSec}
                    snoozeTotalSec={lastSnoozeTotalSec}
                    hasAlert={activeAlert !== null}
                    lastEvent={events[0] ?? null}
                    wipePulse={latestPulse}
                    hovered={shieldHovered}
                    feedback={feedback}
                    accentHint={branchAccent}
                  />
                </button>
              </div>

              {/* Правая колонка: Ветка 2 («Полная зачистка») */}
              <div className="flex items-center justify-start pl-1 min-w-0">
                <motion.div
                  initial={false}
                  animate={
                    branchesOpen
                      ? { opacity: 1, x: 0, scale: 1 }
                      : { opacity: 0, x: -26, scale: 0.92 }
                  }
                  transition={{ duration: 0.22, ease: GC_EASE_OUT_EXPO }}
                  onPointerEnter={() => {
                    if (!branchesOpen) return;
                    cancelCloseTimer();
                    setBranchAccent("panic");
                  }}
                  onPointerLeave={() => {
                    setBranchAccent((curr) =>
                      curr === "panic" ? "neutral" : curr,
                    );
                  }}
                  className={`flex items-center ${
                    branchesOpen ? "pointer-events-auto" : "pointer-events-none"
                  }`}
                >
                  {/* Соединительная линия от круга щита к правой ветке */}
                  <motion.div
                    aria-hidden="true"
                    initial={false}
                    animate={{ scaleX: branchesOpen ? 1 : 0 }}
                    transition={{ duration: 0.22, ease: GC_EASE_OUT_EXPO }}
                    className={`relative w-9 sm:w-12 h-px origin-left shrink-0 ml-2 mr-2 transition-colors ${
                      branchAccent === "panic"
                        ? "bg-gradient-to-r from-[#FF2E2E]/85 to-[#FF2E2E]/30"
                        : "bg-gradient-to-r from-white/55 to-white/15"
                    }`}
                  >
                    <span
                      className={`absolute right-0 top-1/2 -translate-y-1/2 w-1.5 h-1.5 rounded-full transition-colors ${
                        branchAccent === "panic"
                          ? "bg-[#FF2E2E]"
                          : "bg-white/80"
                      }`}
                    />
                  </motion.div>

                  <div className="relative flex flex-col items-start">
                    <button
                      type="button"
                      data-liquid="btn"
                      disabled={wiping !== null}
                      onClick={handlePanicClick}
                      aria-label={`Полная зачистка (${hotkey.accelerator})`}
                      title="Очистить буфер обмена, историю Win+V и память защиты"
                      className="gc-liquid gc-liquid-panic group px-4 py-2 rounded-full text-xs font-semibold bg-[#FFFFFF] hover:bg-[#E2E8F0] disabled:opacity-65 text-[#050608] shadow-[0_6px_20px_rgba(255,255,255,0.16)] transition-colors flex items-center gap-2.5 whitespace-nowrap shrink-0 cursor-pointer"
                    >
                      {wiping === "panic" ? (
                        <>
                          <Shredder className="relative z-10 w-3.5 h-3.5 text-[#FF2E2E] shrink-0" />
                          <span className="relative z-10 min-w-[104px] text-left">
                            Зачистка...
                          </span>
                        </>
                      ) : feedback === "panic" ? (
                        <>
                          <Check className="relative z-10 w-3.5 h-3.5 text-[#FF2E2E] shrink-0" />
                          <span className="relative z-10 min-w-[104px] text-left">
                            Зачищено
                          </span>
                        </>
                      ) : (
                        <>
                          <Shredder className="relative z-10 w-3.5 h-3.5 text-[#050608] group-hover:text-[#FF2E2E] transition-colors shrink-0" />
                          <span className="relative z-10 min-w-[104px] text-left">
                            Полная зачистка
                          </span>
                        </>
                      )}
                      {hotkeyParts.length > 0 && (
                        <>
                          <span
                            aria-hidden="true"
                            className="relative z-10 h-3.5 w-px bg-black/20"
                          />
                          <span className="relative z-10 flex items-center gap-1">
                            {hotkeyParts.map((part) => (
                              <kbd key={part} className="gc-kbd-dark">
                                {part}
                              </kbd>
                            ))}
                          </span>
                        </>
                      )}
                    </button>

                    <span className="absolute top-full left-1 mt-2.5 text-[10px] font-mono text-[#71717A] whitespace-nowrap pointer-events-none">
                      Буфер · Win+V · память
                    </span>
                  </div>
                </motion.div>
              </div>
            </div>

            {/* Спокойная микро-подсказка / быстрое снятие паузы под кругом */}
            <div className="mt-4 h-7 flex items-center justify-center">
              {protection.snoozed && !branchesOpen ? (
                <button
                  type="button"
                  data-liquid="btn"
                  onClick={onResume}
                  className="gc-liquid px-3.5 py-1 rounded-full text-[11px] font-semibold bg-[#38BDF8]/18 hover:bg-[#38BDF8]/28 text-[#7DD3FC] border border-[#38BDF8]/35 transition-colors flex items-center gap-1.5 cursor-pointer"
                >
                  <PlayCircle className="relative z-10 w-3.5 h-3.5" />
                  <span className="relative z-10">Возобновить защиту</span>
                </button>
              ) : (
                !protection.snoozed && (
                  <span
                    className={`font-mono text-[10px] uppercase tracking-[0.12em] text-white/35 transition-opacity duration-200 select-none ${
                      branchesOpen ? "opacity-0" : "opacity-100"
                    }`}
                  >
                    Наведите на щит для очистки и управления
                  </span>
                )
              )}
            </div>
          </div>
        </div>
        </div>
      </motion.section>

      {/* 2 группы по 4 модуля защиты */}
      <motion.section
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.2, delay: 0.04, ease: GC_EASE_OUT_EXPO }}
        className="grid grid-cols-1 md:grid-cols-2 gap-4"
      >
        <div className="space-y-2.5">
          <div className="flex items-center justify-between px-1">
            <h2 className="font-mono text-[10.5px] font-semibold uppercase tracking-[0.12em] text-[#94A3B8]">
              Гигиена и конфиденциальность
            </h2>
            <span className="text-[11px] font-mono tabular-nums text-[#71717A]">
              {hygieneActive}/4
            </span>
          </div>
          <div className="space-y-2">
            {HYGIENE_MODULES.map((mod) => (
              <ToggleSwitch
                key={mod.key}
                checked={optionValue(config, mod.key)}
                onChange={() => onToggleOption(mod.key)}
                label={mod.label}
                description={mod.description}
                icon={mod.icon}
              />
            ))}
          </div>
        </div>

        <div className="space-y-2.5">
          <div className="flex items-center justify-between px-1">
            <h2 className="font-mono text-[10.5px] font-semibold uppercase tracking-[0.12em] text-[#94A3B8]">
              Активная защита системы
            </h2>
            <span className="text-[11px] font-mono tabular-nums text-[#71717A]">
              {systemActive}/4
            </span>
          </div>
          <div className="space-y-2">
            {SYSTEM_MODULES.map((mod) => (
              <ToggleSwitch
                key={mod.key}
                checked={optionValue(config, mod.key)}
                onChange={() => onToggleOption(mod.key)}
                label={mod.label}
                description={mod.description}
                icon={mod.icon}
              />
            ))}
          </div>
        </div>
      </motion.section>

      {/* Последние 5 событий без AnimatePresence exit-дырок при быстром спаме */}
      <motion.section
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.2, delay: 0.08, ease: GC_EASE_OUT_EXPO }}
      >
        <div
          data-liquid="section"
          className="gc-glass gc-liquid rounded-[20px] p-4 space-y-3"
        >
          <div className="relative z-10 flex items-center justify-between">
            <h2 className="font-mono text-[10.5px] font-semibold uppercase tracking-[0.12em] text-[#94A3B8]">
              Последние события буфера
            </h2>
            <button
              type="button"
              data-liquid="btn"
              onClick={onOpenJournal}
              className="gc-liquid px-2.5 py-1 rounded-full text-xs font-medium text-[#7DD3FC] hover:text-white transition-colors cursor-pointer"
            >
              <span className="relative z-10">Весь журнал →</span>
            </button>
          </div>

          {events.length === 0 ? (
            <p className="relative z-10 text-xs text-[#71717A] py-4 text-center font-mono">
              Событий пока нет — скопируйте ссылку, текст или запустите проверку во вкладке «Песочница».
            </p>
          ) : (
            <div className="relative z-10 divide-y divide-dashed divide-white/[0.10]">
              {events.slice(0, 5).map((evt, idx) => {
                const animClass = resolveLogAnimationClass(logAnimation, evt.id);
                const delayMs = evt.id > initialMaxId ? 0 : idx * 36;
                return (
                  <div
                    key={evt.id}
                    style={logRowStyleVars(evt.category, delayMs)}
                    className={`gc-log-row py-2.5 text-xs rounded-lg ${animClass}`}
                  >
                    <div className="gc-log-content flex items-center justify-between gap-3 w-full">
                      <div className="flex items-center gap-2.5 min-w-0">
                        <span className="font-mono text-[11px] text-[#71717A] shrink-0 tabular-nums">
                          {evt.timestamp.slice(11)}
                        </span>
                        <span
                          className={`px-2 py-0.5 rounded-full font-mono text-[10px] shrink-0 ${eventPillClass(evt.category)}`}
                        >
                          {evt.eventType}
                        </span>
                        <span className="text-[#94A3B8] font-mono text-[11px] shrink-0">
                          {evt.appName}
                        </span>
                        <span className="text-[#F1F5F9] truncate">
                          {evt.safeData}
                        </span>
                      </div>
                      {evt.details && (
                        <span className="text-[11px] text-[#94A3B8] truncate max-w-[220px]">
                          {evt.details}
                        </span>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </motion.section>
    </div>
  );
}
