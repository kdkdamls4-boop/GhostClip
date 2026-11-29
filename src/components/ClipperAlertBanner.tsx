import { FileSearch, RotateCcw, ShieldAlert, Trash2 } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import {
  GC_EASE_OUT_EXPO,
  isTestEnvironment,
  prefersReducedMotion,
} from "../lib/motion";
import type { SubstitutionAlert } from "../lib/types";

interface ClipperAlertBannerProps {
  alert: SubstitutionAlert | null;
  onRestore: () => void;
  onDismiss: () => void;
  onInspectJournal: (exe: string) => void;
}

const SCRAMBLE_ALPHABET = "0123456789abcdefABCDEF#*";
const SCRAMBLE_DURATION_MS = 280;

export function ClipperAlertBanner({
  alert,
  onRestore,
  onDismiss,
  onInspectJournal,
}: ClipperAlertBannerProps) {
  const [scrambleOverride, setScrambleOverride] = useState<{
    target: string;
    text: string;
  } | null>(null);

  const spoofedTarget = alert?.spoofedMasked ?? null;
  const alertTimestamp = alert?.timestamp ?? null;

  useEffect(() => {
    if (!spoofedTarget || isTestEnvironment() || prefersReducedMotion()) {
      return;
    }

    let rafId = 0;
    const startTime = performance.now();

    const step = (now: number) => {
      const elapsed = now - startTime;
      if (elapsed >= SCRAMBLE_DURATION_MS) {
        setScrambleOverride(null);
        return;
      }

      const progress = elapsed / SCRAMBLE_DURATION_MS;
      const revealedCount = Math.floor(progress * spoofedTarget.length);
      let scrambled = "";
      for (let i = 0; i < spoofedTarget.length; i++) {
        const ch = spoofedTarget[i];
        if (i < revealedCount || ch === "•" || ch === " ") {
          scrambled += ch;
        } else {
          const randIdx = Math.floor(Math.random() * SCRAMBLE_ALPHABET.length);
          scrambled += SCRAMBLE_ALPHABET[randIdx];
        }
      }

      setScrambleOverride({ target: spoofedTarget, text: scrambled });
      rafId = window.requestAnimationFrame(step);
    };

    rafId = window.requestAnimationFrame(step);
    return () => {
      window.cancelAnimationFrame(rafId);
    };
  }, [spoofedTarget, alertTimestamp]);

  const displaySpoofed =
    alert &&
    scrambleOverride &&
    scrambleOverride.target === alert.spoofedMasked
      ? scrambleOverride.text
      : (alert?.spoofedMasked ?? "");

  return (
    <AnimatePresence>
      {alert && (
        <motion.div
          key="clipper-banner"
          initial={{ opacity: 0, y: -12, scale: 0.99 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -10, scale: 0.99 }}
          transition={{ type: "spring", stiffness: 360, damping: 30 }}
          role="alert"
          className="gc-alert-border-flash mb-4 rounded-[20px] border border-[#FF2E2E]/45 border-l-[3px] border-l-[#FF2E2E] bg-[#1A0C10]/85 backdrop-blur-xl p-4 shadow-[0_14px_36px_rgba(255,46,46,0.16)]"
        >
          <div className="flex items-start justify-between gap-4">
            <div className="flex items-start gap-3 min-w-0 w-full">
              <motion.div
                initial={{ rotate: 0 }}
                animate={{ rotate: [0, -8, 8, -4, 0] }}
                transition={{ duration: 0.42, ease: "easeOut" }}
                className="w-9 h-9 rounded-xl bg-[#FF2E2E]/18 border border-[#FF2E2E]/40 flex items-center justify-center text-[#FF8A8A] shrink-0"
              >
                <ShieldAlert className="w-4.5 h-4.5" />
              </motion.div>

              <div className="space-y-2 min-w-0 flex-1">
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="text-sm font-semibold text-[#FFE4E6]">
                    {alert.persistentDetected
                      ? "Повторная подмена в фоне — буфер оставлен пустым"
                      : "Перехвачена попытка подмены реквизита"}
                  </span>
                  <span className="px-2.5 py-0.5 text-[11px] font-mono font-medium rounded-full bg-[#FF2E2E]/15 text-[#FF99A4] border border-[#FF2E2E]/35">
                    {alert.kindLabel}
                  </span>
                </div>

                <div className="rounded-xl bg-black/55 border border-white/[0.10] px-3 py-2 font-mono text-xs flex flex-wrap items-center gap-x-2.5 gap-y-1">
                  <span className="text-[10px] uppercase tracking-wider text-[#94A3B8]">
                    ПОДМЕНА
                  </span>
                  <span className="relative inline-block text-[#FF8A8A]">
                    <span>{displaySpoofed}</span>
                    <motion.span
                      aria-hidden="true"
                      initial={{ scaleX: 0 }}
                      animate={{ scaleX: 1 }}
                      transition={{
                        duration: 0.3,
                        delay: 0.08,
                        ease: GC_EASE_OUT_EXPO,
                      }}
                      className="pointer-events-none absolute left-0 right-0 top-1/2 h-[1.5px] -translate-y-1/2 origin-left bg-[#FF2E2E]"
                    />
                  </span>
                  <span className="text-[#71717A]">→</span>
                  <span className="text-[10px] uppercase tracking-wider text-[#94A3B8]">
                    ОРИГИНАЛ
                  </span>
                  <motion.span
                    initial={{ opacity: 0, x: -6 }}
                    animate={{ opacity: 1, x: 0 }}
                    transition={{
                      duration: 0.22,
                      delay: 0.15,
                      ease: GC_EASE_OUT_EXPO,
                    }}
                    className="text-[#7DD3FC] font-semibold"
                  >
                    {alert.originalMasked}
                  </motion.span>
                </div>

                <div className="text-xs text-[#CBD5E1] space-y-0.5">
                  <div>
                    Источник:{" "}
                    <span className="text-[#FFFFFF] font-medium">
                      {alert.ownerSummary}
                    </span>
                    {alert.ownerPath && (
                      <span className="ml-2 text-[#94A3B8] font-mono text-[11px]">
                        {alert.ownerPath}
                      </span>
                    )}
                  </div>
                  {alert.reasons.length > 0 && (
                    <div className="text-[#FF99A4]">
                      Улика: {alert.reasons.join(" · ")}
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>

          <div className="mt-3 pt-3 border-t border-dashed border-white/[0.12] flex flex-wrap items-center gap-2">
            {alert.canRestore && !alert.persistentDetected && (
              <button
                type="button"
                data-liquid="btn"
                onClick={onRestore}
                className="gc-liquid px-4 py-1.5 rounded-full text-xs font-semibold bg-[#FFFFFF] hover:bg-[#E2E8F0] text-[#050608] transition-colors flex items-center gap-1.5 cursor-pointer"
              >
                <RotateCcw className="relative z-10 w-3.5 h-3.5" />
                <span className="relative z-10">Вернуть оригинал</span>
              </button>
            )}

            <button
              type="button"
              data-liquid="btn"
              onClick={onDismiss}
              className="gc-liquid px-3.5 py-1.5 rounded-full text-xs font-medium bg-white/[0.08] hover:bg-white/[0.15] text-[#F1F5F9] border border-white/[0.12] transition-colors flex items-center gap-1.5 cursor-pointer"
            >
              <Trash2 className="relative z-10 w-3.5 h-3.5" />
              <span className="relative z-10">Оставить пустым</span>
            </button>

            <button
              type="button"
              data-liquid="btn"
              onClick={() => onInspectJournal(alert.ownerExe ?? "CLIPPER")}
              className="gc-liquid px-3.5 py-1.5 rounded-full text-xs font-medium bg-transparent hover:bg-[#FF2E2E]/15 text-[#FFE4E6] border border-[#FF2E2E]/35 transition-colors flex items-center gap-1.5 cursor-pointer"
            >
              <FileSearch className="relative z-10 w-3.5 h-3.5" />
              <span className="relative z-10">Показать в журнале</span>
            </button>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
