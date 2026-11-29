import { Check, Eraser, ShieldAlert, ShieldCheck } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import {
  GC_EASE_OUT_EXPO,
  GC_SPRING_GENTLE,
  prefersReducedMotion,
} from "../lib/motion";
import type { AuditUiEvent, EventCategory } from "../lib/types";

export interface WipePulse {
  id: number;
  tone: "clean" | "panic";
}

interface TimerRingProps {
  timerArmed: boolean;
  timerRemainingSec: number;
  timerTotalSec: number;
  snoozed: boolean;
  snoozeRemainingSec: number;
  snoozeTotalSec?: number;
  hasAlert: boolean;
  lastEvent?: AuditUiEvent | null;
  wipePulse?: WipePulse | null;
  hovered?: boolean;
  feedback?: "clean" | "panic" | null;
  accentHint?: "neutral" | "pause" | "panic";
}

function pingColorForCategory(category: EventCategory): string {
  switch (category) {
    case "clean":
      return "#38BDF8";
    case "secret":
      return "#F59E0B";
    case "clipper":
      return "#FF2E2E";
    case "system":
      return "#94A3B8";
  }
}

export function TimerRing({
  timerArmed,
  timerRemainingSec,
  timerTotalSec,
  snoozed,
  snoozeRemainingSec,
  snoozeTotalSec = 900,
  hasAlert,
  lastEvent = null,
  wipePulse = null,
  hovered = false,
  feedback = null,
  accentHint = "neutral",
}: TimerRingProps) {
  const radius = 48.5;
  const circumference = 2 * Math.PI * radius;

  const [dialAngle, setDialAngle] = useState(0);
  const [wipeSpinAngle, setWipeSpinAngle] = useState(0);
  const [ping, setPing] = useState<{
    id: number;
    color: string;
  } | null>(null);
  const hydratedRef = useRef(false);
  const prevEventIdRef = useRef<number | null>(null);
  const prevWipeIdRef = useRef<number | null>(null);

  useEffect(() => {
    const currentId = lastEvent?.id ?? null;
    if (!hydratedRef.current) {
      hydratedRef.current = true;
      prevEventIdRef.current = currentId;
      return;
    }

    if (currentId === null || currentId === prevEventIdRef.current) {
      return;
    }
    prevEventIdRef.current = currentId;

    if (!lastEvent || prefersReducedMotion()) {
      return;
    }

    let clearTimer: number | undefined;
    const raf = window.requestAnimationFrame(() => {
      setDialAngle((prev) => prev + 45);
      setPing({
        id: lastEvent.id,
        color: pingColorForCategory(lastEvent.category),
      });
      clearTimer = window.setTimeout(() => {
        setPing((curr) => (curr?.id === lastEvent.id ? null : curr));
      }, 950);
    });

    return () => {
      window.cancelAnimationFrame(raf);
      if (clearTimer !== undefined) {
        window.clearTimeout(clearTimer);
      }
    };
  }, [lastEvent]);

  useEffect(() => {
    if (!wipePulse || wipePulse.id === prevWipeIdRef.current) {
      return;
    }
    prevWipeIdRef.current = wipePulse.id;

    if (prefersReducedMotion()) {
      return;
    }

    const pulseId = wipePulse.id;
    const pulseColor = wipePulse.tone === "panic" ? "#FF2E2E" : "#38BDF8";
    let clearTimer: number | undefined;
    const raf = window.requestAnimationFrame(() => {
      setWipeSpinAngle((prev) => prev + 360);
      setPing({ id: pulseId * 1000 + 7, color: pulseColor });
      clearTimer = window.setTimeout(() => {
        setPing((curr) => (curr?.id === pulseId * 1000 + 7 ? null : curr));
      }, 950);
    });

    return () => {
      window.cancelAnimationFrame(raf);
      if (clearTimer !== undefined) {
        window.clearTimeout(clearTimer);
      }
    };
  }, [wipePulse]);

  let progress = 1;
  let strokeColor = "#38BDF8";
  let lensMode: "alert" | "snooze" | "timer" | "active" = "active";

  if (hasAlert) {
    progress = 1;
    strokeColor = "#FF2E2E";
    lensMode = "alert";
  } else if (snoozed) {
    progress = Math.min(1, snoozeRemainingSec / Math.max(60, snoozeTotalSec));
    strokeColor = "#71717A";
    lensMode = "snooze";
  } else if (timerArmed) {
    const total = Math.max(1, timerTotalSec);
    progress = Math.max(0, Math.min(1, timerRemainingSec / total));
    strokeColor = "#F59E0B";
    lensMode = "timer";
  } else if (accentHint === "panic") {
    strokeColor = "#FF2E2E";
  } else if (accentHint === "pause") {
    strokeColor = "#94A3B8";
  }

  const dashOffset = circumference * (1 - progress);
  const mins = Math.floor(snoozeRemainingSec / 60);
  const secs = snoozeRemainingSec % 60;
  const pingColor = ping ? ping.color : "#38BDF8";

  const dialSpinClass = hasAlert
    ? "gc-dial-spin-fast"
    : timerArmed
      ? "gc-dial-spin-slow"
      : hovered
        ? "gc-dial-spin-hover"
        : "";

  const combinedSpin = dialAngle + wipeSpinAngle;

  let lensStyleClass =
    "bg-black/65 border-white/[0.14] shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]";
  if (feedback === "panic" || accentHint === "panic") {
    lensStyleClass =
      "bg-[#17090C]/85 border-[#FF2E2E]/50 shadow-[0_0_24px_rgba(255,46,46,0.22),inset_0_1px_0_rgba(255,255,255,0.12)]";
  } else if (hovered || feedback === "clean") {
    lensStyleClass =
      "bg-[#071522]/85 border-[#38BDF8]/55 shadow-[0_0_24px_rgba(56,189,248,0.22),inset_0_1px_0_rgba(255,255,255,0.16)]";
  } else if (accentHint === "pause") {
    lensStyleClass =
      "bg-[#0C1018]/80 border-white/[0.24] shadow-[0_0_20px_rgba(148,163,184,0.18),inset_0_1px_0_rgba(255,255,255,0.12)]";
  }

  let lensViewKey: string = lensMode;
  if (feedback === "clean") {
    lensViewKey = "feedback-clean";
  } else if (feedback === "panic") {
    lensViewKey = "feedback-panic";
  } else if (hovered) {
    lensViewKey = "hover-clear";
  } else if (lensMode === "timer" && timerRemainingSec <= 5) {
    lensViewKey = `timer-urgent-${timerRemainingSec}`;
  }

  return (
    <div className="relative w-[128px] h-[128px] shrink-0 flex items-center justify-center select-none">
      {/* Выделенный слой внешней точечной шкалы: крутится только на hover/таймере/тревоге */}
      <div
        aria-hidden="true"
        className={`pointer-events-none absolute inset-0 ${dialSpinClass}`}
      >
        <svg
          className="w-[128px] h-[128px] -rotate-90 overflow-visible"
          viewBox="0 0 128 128"
        >
          <motion.g
            animate={{ rotate: combinedSpin }}
            transition={{
              type: "spring",
              stiffness: 110,
              damping: 16,
            }}
            style={{ transformOrigin: "64px 64px" }}
          >
            <circle
              cx="64"
              cy="64"
              r="58"
              fill="none"
              strokeWidth="1.4"
              strokeDasharray="2 7"
              className="stroke-white/[0.28]"
            />
          </motion.g>
        </svg>
      </div>

      <svg
        className="w-[128px] h-[128px] -rotate-90 overflow-visible"
        viewBox="0 0 128 128"
      >
        {ping && (
          <>
            <motion.circle
              key={`sonar-1-${ping.id}`}
              cx="64"
              cy="64"
              r="44"
              fill="none"
              stroke={pingColor}
              strokeWidth="1.6"
              style={{ transformOrigin: "64px 64px" }}
              initial={{ scale: 0.9, opacity: 0.85 }}
              animate={{ scale: 1.68, opacity: 0 }}
              transition={{ duration: 0.65, ease: GC_EASE_OUT_EXPO }}
            />
            <motion.circle
              key={`sonar-2-${ping.id}`}
              cx="64"
              cy="64"
              r="44"
              fill="none"
              stroke={pingColor}
              strokeWidth="1.1"
              style={{ transformOrigin: "64px 64px" }}
              initial={{ scale: 0.9, opacity: 0.55 }}
              animate={{ scale: 1.92, opacity: 0 }}
              transition={{
                duration: 0.85,
                delay: 0.1,
                ease: GC_EASE_OUT_EXPO,
              }}
            />
          </>
        )}

        <circle
          cx="64"
          cy="64"
          r={radius}
          fill="none"
          strokeWidth="3.2"
          className="stroke-white/[0.08]"
        />

        {/* Основное кольцо прогресса + вращение на 360° со световым сегментом при зачистке */}
        <motion.g
          animate={{ rotate: wipeSpinAngle }}
          transition={GC_SPRING_GENTLE}
          style={{ transformOrigin: "64px 64px" }}
        >
          <circle
            cx="64"
            cy="64"
            r={radius}
            fill="none"
            strokeWidth="3.2"
            strokeLinecap="round"
            stroke={strokeColor}
            strokeDasharray={circumference}
            strokeDashoffset={dashOffset}
            className="transition-[stroke-dashoffset,stroke] duration-500"
          />
          <circle
            cx="64"
            cy="64"
            r={radius}
            fill="none"
            strokeWidth="3.6"
            strokeLinecap="round"
            stroke={
              wipePulse?.tone === "panic" || accentHint === "panic"
                ? "#FF6B6B"
                : "#E0F2FE"
            }
            strokeOpacity={wipeSpinAngle > 0 || hovered ? 0.8 : 0.35}
            strokeDasharray={`18 ${circumference}`}
          />
        </motion.g>
      </svg>

      <motion.div
        animate={
          wipePulse
            ? { scale: [1, 1.09, 1] }
            : hovered
              ? { scale: 1.04 }
              : { scale: 1 }
        }
        transition={{ duration: 0.3, ease: GC_EASE_OUT_EXPO }}
        key={wipePulse ? `lens-pulse-${wipePulse.id}` : "lens-steady"}
        className={`absolute w-[84px] h-[84px] rounded-full border flex items-center justify-center overflow-hidden transition-[background-color,border-color,box-shadow] duration-200 ${lensStyleClass}`}
      >
        <AnimatePresence mode="wait">
          {lensViewKey === "feedback-clean" && (
            <motion.div
              key="feedback-clean"
              initial={{ scale: 0.78, opacity: 0, y: 4 }}
              animate={{ scale: 1, opacity: 1, y: 0 }}
              exit={{ scale: 0.82, opacity: 0, y: -4 }}
              transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
              className="flex flex-col items-center justify-center gap-1"
            >
              <Check className="w-4 h-4 text-[#38BDF8]" strokeWidth={2.3} />
              <span className="text-[11px] font-medium leading-none text-[#7DD3FC]">
                Очищено
              </span>
            </motion.div>
          )}

          {lensViewKey === "feedback-panic" && (
            <motion.div
              key="feedback-panic"
              initial={{ scale: 0.78, opacity: 0, y: 4 }}
              animate={{ scale: 1, opacity: 1, y: 0 }}
              exit={{ scale: 0.82, opacity: 0, y: -4 }}
              transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
              className="flex flex-col items-center justify-center gap-1"
            >
              <Check className="w-4 h-4 text-[#FF2E2E]" strokeWidth={2.3} />
              <span className="text-[11px] font-medium leading-none text-[#FF8A8A]">
                Зачищено
              </span>
            </motion.div>
          )}

          {lensViewKey === "hover-clear" && (
            <motion.div
              key="hover-clear"
              initial={{ scale: 0.78, opacity: 0, y: 4 }}
              animate={{ scale: 1, opacity: 1, y: 0 }}
              exit={{ scale: 0.82, opacity: 0, y: -4 }}
              transition={{ duration: 0.18, ease: GC_EASE_OUT_EXPO }}
              className="flex flex-col items-center justify-center gap-1 px-1"
            >
              <Eraser className="w-4 h-4 text-[#7DD3FC]" strokeWidth={2} />
              <span className="text-[11px] font-semibold leading-tight text-white text-center">
                Очистить
                <br />
                буфер
              </span>
            </motion.div>
          )}

          {lensViewKey === "alert" && (
            <motion.div
              key="alert"
              initial={{ scale: 0.82, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.82, opacity: 0 }}
              transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
              className="flex items-center justify-center"
            >
              <ShieldAlert
                className="w-8 h-8 text-[#FF2E2E]"
                strokeWidth={1.85}
              />
            </motion.div>
          )}

          {lensViewKey === "snooze" && (
            <motion.span
              key="snooze"
              initial={{ scale: 0.82, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.82, opacity: 0 }}
              transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
              className="text-[15px] font-mono font-semibold tabular-nums text-[#E2E8F0]"
            >
              {String(mins).padStart(2, "0")}:{String(secs).padStart(2, "0")}
            </motion.span>
          )}

          {lensViewKey.startsWith("timer") && (
            <motion.span
              key={lensViewKey}
              initial={{ scale: 0.82, opacity: 0 }}
              animate={
                timerRemainingSec <= 5 && timerRemainingSec > 0
                  ? { scale: [1, 1.08, 1], opacity: 1 }
                  : { scale: 1, opacity: 1 }
              }
              exit={{ scale: 0.82, opacity: 0 }}
              transition={{ duration: 0.18, ease: GC_EASE_OUT_EXPO }}
              className="text-[17px] font-mono font-semibold tabular-nums text-[#FCD34D]"
            >
              {timerRemainingSec}с
            </motion.span>
          )}

          {lensViewKey === "active" && (
            <motion.div
              key="active"
              initial={{ scale: 0.82, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.82, opacity: 0 }}
              transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
              className="flex items-center justify-center"
            >
              <ShieldCheck
                className="w-8 h-8 text-[#38BDF8]"
                strokeWidth={1.85}
              />
            </motion.div>
          )}
        </AnimatePresence>
      </motion.div>
    </div>
  );
}
