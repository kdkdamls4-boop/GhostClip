import { ExternalLink, RotateCcw, Search, Sparkles, Trash2 } from "lucide-react";
import { motion } from "motion/react";
import { useMemo, useState } from "react";
import { GC_SPRING_SNAPPY } from "../lib/motion";
import { api } from "../lib/tauri";
import type { AuditUiEvent, EventCategory } from "../lib/types";
import {
  LOG_ANIMATION_OPTIONS,
  logRowStyleVars,
  resolveLogAnimationClass,
  useUiPrefsStore,
} from "../store/useUiPrefsStore";

interface JournalTabProps {
  events: AuditUiEvent[];
  processFilter: string;
  onProcessFilterChange: (value: string) => void;
  onClearScreen: () => void;
}

const CATEGORY_FILTERS: Array<{ id: "all" | EventCategory; label: string }> = [
  { id: "all", label: "Все" },
  { id: "clipper", label: "Anti-Clipper" },
  { id: "secret", label: "Секреты" },
  { id: "clean", label: "Ссылки" },
  { id: "system", label: "Система" },
];

function categoryPillClass(category: EventCategory): string {
  switch (category) {
    case "clipper":
      return "bg-[#FF2E2E]/14 text-[#FF8A8A] border-[#FF2E2E]/35";
    case "secret":
      return "bg-[#F59E0B]/14 text-[#FCD34D] border-[#F59E0B]/30";
    case "clean":
      return "bg-[#38BDF8]/14 text-[#7DD3FC] border-[#38BDF8]/30";
    case "system":
      return "bg-black/45 text-[#94A3B8] border-white/[0.10]";
  }
}

export function JournalTab({
  events,
  processFilter,
  onProcessFilterChange,
  onClearScreen,
}: JournalTabProps) {
  const [category, setCategory] = useState<"all" | EventCategory>("all");
  const [initialMaxId] = useState(() => events[0]?.id ?? 0);
  const [replayTick, setReplayTick] = useState(0);

  const logAnimation = useUiPrefsStore((s) => s.logAnimation);
  const updatePrefs = useUiPrefsStore((s) => s.updatePrefs);

  const filtered = useMemo(() => {
    const q = processFilter.trim().toLowerCase();
    return events.filter((evt) => {
      if (category !== "all" && evt.category !== category) {
        return false;
      }
      if (!q) return true;
      return (
        evt.appName.toLowerCase().includes(q) ||
        evt.eventType.toLowerCase().includes(q) ||
        evt.details.toLowerCase().includes(q) ||
        evt.safeData.toLowerCase().includes(q)
      );
    });
  }, [events, category, processFilter]);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1.5">
          {CATEGORY_FILTERS.map((chip) => {
            const active = category === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                data-liquid="btn"
                onClick={() => setCategory(chip.id)}
                className={`gc-liquid relative px-3.5 py-1.5 rounded-full text-xs font-medium border transition-colors cursor-pointer ${
                  active
                    ? "text-[#FFFFFF] border-transparent"
                    : "bg-white/[0.04] text-[#94A3B8] border-white/[0.08] hover:text-[#FFFFFF]"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="journal-filter-pill"
                    transition={GC_SPRING_SNAPPY}
                    className="absolute inset-0 z-[3] rounded-full bg-white/[0.14] border border-white/[0.22] shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]"
                  />
                )}
                <span className="relative z-10">{chip.label}</span>
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2">
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-[#71717A] absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={processFilter}
              onChange={(e) => onProcessFilterChange(e.target.value)}
              placeholder="Поиск по .exe или типу..."
              className="pl-8 pr-3 py-1.5 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] placeholder:text-[#71717A] focus:outline-none focus:border-white/30 w-52"
            />
          </div>

          <button
            type="button"
            data-liquid="btn"
            onClick={onClearScreen}
            className="gc-liquid px-3 py-1.5 rounded-full text-xs text-[#F1F5F9] bg-white/[0.07] hover:bg-white/[0.13] border border-white/[0.12] transition-colors flex items-center gap-1.5 cursor-pointer"
          >
            <Trash2 className="relative z-10 w-3.5 h-3.5 text-[#94A3B8]" />
            <span className="relative z-10">Очистить ленту</span>
          </button>

          <button
            type="button"
            data-liquid="btn"
            onClick={() => void api.openLogFile()}
            className="gc-liquid px-3 py-1.5 rounded-full text-xs text-[#F1F5F9] bg-white/[0.07] hover:bg-white/[0.13] border border-white/[0.12] transition-colors flex items-center gap-1.5 cursor-pointer"
          >
            <ExternalLink className="relative z-10 w-3.5 h-3.5 text-[#94A3B8]" />
            <span className="relative z-10">Открыть log-файл</span>
          </button>
        </div>
      </div>

      {/* Выбор анимации появления строк логов */}
      <div
        data-liquid="section"
        className="gc-glass gc-liquid rounded-[16px] px-3.5 py-2.5 flex flex-wrap items-center justify-between gap-2.5"
      >
        <div className="relative z-10 flex items-center gap-2 text-[11px] font-mono text-[#94A3B8]">
          <Sparkles className="w-3.5 h-3.5 text-[#38BDF8] shrink-0" />
          <span>Анимация лога:</span>
        </div>

        <div className="relative z-10 flex flex-wrap items-center gap-1.5">
          {LOG_ANIMATION_OPTIONS.map((opt) => {
            const active = logAnimation === opt.id;
            return (
              <button
                key={opt.id}
                type="button"
                data-liquid="btn"
                title={opt.hint}
                onClick={() => {
                  updatePrefs({ logAnimation: opt.id });
                  setReplayTick((t) => t + 1);
                }}
                className={`gc-liquid relative px-2.5 py-1 rounded-full text-[11px] font-medium border transition-colors cursor-pointer ${
                  active
                    ? "text-[#E0F2FE] border-transparent"
                    : "bg-black/35 text-[#94A3B8] border-white/[0.08] hover:text-white"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="journal-log-anim-pill"
                    transition={GC_SPRING_SNAPPY}
                    className="absolute inset-0 z-[3] rounded-full bg-[#38BDF8]/18 border border-[#38BDF8]/40"
                  />
                )}
                <span className="relative z-10">{opt.label}</span>
              </button>
            );
          })}

          <button
            type="button"
            data-liquid="btn"
            title="Повторить анимацию строк"
            onClick={() => setReplayTick((t) => t + 1)}
            className="gc-liquid px-2.5 py-1 rounded-full text-[11px] text-[#CBD5E1] bg-white/[0.06] hover:bg-white/[0.12] border border-white/[0.10] transition-colors flex items-center gap-1 cursor-pointer"
          >
            <RotateCcw className="relative z-10 w-3 h-3 text-[#7DD3FC]" />
            <span className="relative z-10">Повтор</span>
          </button>
        </div>
      </div>

      <div
        data-liquid="section"
        className="gc-glass gc-liquid rounded-[18px] overflow-hidden"
      >
        {filtered.length === 0 ? (
          <div className="relative z-10 p-8 text-center text-xs font-mono text-[#71717A]">
            Нет событий по выбранным фильтрам. Обычный скопированный текст в лог не сохраняется (только длина).
          </div>
        ) : (
          <div className="relative z-10 divide-y divide-dashed divide-white/[0.08] max-h-[500px] overflow-y-auto">
            {filtered.map((evt, idx) => {
              const animClass = resolveLogAnimationClass(logAnimation, evt.id);
              const isLiveNew = replayTick === 0 && evt.id > initialMaxId;
              const delayMs = isLiveNew ? 0 : Math.min(idx, 12) * 32;
              return (
                <div
                  key={`${evt.id}-${replayTick}`}
                  style={logRowStyleVars(evt.category, delayMs)}
                  className={`gc-log-row px-4 py-3 text-xs hover:bg-white/[0.03] transition-colors ${animClass}`}
                >
                  <div className="gc-log-content flex flex-col sm:flex-row sm:items-center justify-between gap-2 w-full">
                    <div className="flex items-center gap-2.5 min-w-0">
                      <span className="font-mono text-[11px] text-[#71717A] shrink-0 tabular-nums">
                        {evt.timestamp}
                      </span>
                      <span
                        className={`px-2 py-0.5 rounded-full border text-[10px] font-mono shrink-0 ${categoryPillClass(evt.category)}`}
                      >
                        {evt.eventType}
                      </span>
                      <span className="text-[#94A3B8] font-mono text-[11px] shrink-0">
                        {evt.appName}
                      </span>
                      <span className="text-[#F1F5F9] truncate font-mono text-[11px]">
                        {evt.safeData}
                      </span>
                    </div>
                    {evt.details && (
                      <span className="text-[11px] text-[#94A3B8] shrink-0">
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
    </div>
  );
}
