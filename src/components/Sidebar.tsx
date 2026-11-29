import {
  AppWindow,
  FlaskConical,
  Power,
  ScrollText,
  Settings,
  Shield,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { GC_SPRING_SNAPPY } from "../lib/motion";
import { api } from "../lib/tauri";
import type { NavTabId, ProtectionDto, SubstitutionAlert } from "../lib/types";

interface SidebarProps {
  activeTab: NavTabId;
  onSelectTab: (tab: NavTabId) => void;
  protection: ProtectionDto;
  activeAlert: SubstitutionAlert | null;
  eventsCount: number;
}

const NAV_ITEMS: Array<{
  id: NavTabId;
  label: string;
  icon: typeof Shield;
}> = [
  { id: "shield", label: "Щит", icon: Shield },
  { id: "journal", label: "Журнал", icon: ScrollText },
  { id: "policies", label: "Политики", icon: AppWindow },
  { id: "settings", label: "Настройки", icon: Settings },
  { id: "sandbox", label: "Песочница", icon: FlaskConical },
];

export function Sidebar({
  activeTab,
  onSelectTab,
  protection,
  activeAlert,
  eventsCount,
}: SidebarProps) {
  let statusMode: "alert" | "snooze" | "timer" | "active" = "active";
  let dotClass = "bg-[#38BDF8] shadow-[0_0_8px_#38BDF8]";
  let statusText = "Защита активна";
  let statusTextClass = "text-[#CBD5E1]";

  if (activeAlert !== null) {
    statusMode = "alert";
    dotClass = "bg-[#FF2E2E] shadow-[0_0_10px_#FF2E2E] gc-status-pulse";
    statusText = "Перехват";
    statusTextClass = "text-[#FF8A8A]";
  } else if (protection.snoozed) {
    statusMode = "snooze";
    const mins = Math.floor(protection.snoozeRemainingSec / 60);
    const secs = protection.snoozeRemainingSec % 60;
    dotClass = "bg-[#71717A]";
    statusText = `Пауза ${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
    statusTextClass = "text-[#A1A1AA] tabular-nums";
  } else if (protection.timerArmed) {
    statusMode = "timer";
    dotClass = "bg-[#F59E0B] shadow-[0_0_8px_#F59E0B] gc-status-pulse";
    statusText = `Таймер ${protection.timerRemainingSec}с`;
    statusTextClass = "text-[#FCD34D] tabular-nums";
  }

  return (
    <div
      data-liquid="section"
      className="gc-glass-pill gc-liquid w-full max-w-[980px] px-3 py-2 flex flex-wrap items-center justify-between gap-2"
    >
      {/* Левая индикация статуса Nothing OS */}
      <div
        data-liquid="btn"
        className="gc-liquid relative z-10 min-w-[136px] px-2.5 py-1 rounded-full bg-white/[0.03] border border-white/[0.06] overflow-hidden cursor-default"
      >
        <div className="relative z-10">
          <AnimatePresence mode="wait">
            <motion.div
              key={statusMode}
              initial={{ opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -4 }}
              transition={{ duration: 0.16 }}
              className="flex items-center gap-2 text-[11px] font-mono"
            >
              <span className={`w-2 h-2 rounded-full shrink-0 ${dotClass}`} />
              <span className={`truncate ${statusTextClass}`}>{statusText}</span>
            </motion.div>
          </AnimatePresence>
        </div>
      </div>

      {/* Центральная плавающая навигация */}
      <nav
        className="relative z-10 flex flex-wrap items-center gap-1"
        aria-label="Разделы приложения"
      >
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              data-liquid="btn"
              onClick={() => onSelectTab(item.id)}
              className={`gc-liquid relative flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-medium transition-colors cursor-pointer ${
                active
                  ? "text-[#FFFFFF]"
                  : "text-[#94A3B8] hover:text-[#F1F5F9]"
              }`}
            >
              {active && (
                <motion.div
                  layoutId="sidebar-active-pill"
                  transition={{ type: "spring", stiffness: 460, damping: 34 }}
                  className="absolute inset-0 z-[3] rounded-full bg-white/[0.13] border border-white/[0.18] shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
                />
              )}
              <Icon className="relative z-10 w-3.5 h-3.5" strokeWidth={1.9} />
              <span className="relative z-10">{item.label}</span>
              {item.id === "journal" && eventsCount > 0 && (
                <AnimatePresence initial={false} mode="popLayout">
                  <motion.span
                    key={eventsCount}
                    initial={{ scale: 1.24, opacity: 0.7 }}
                    animate={{ scale: 1, opacity: 1 }}
                    transition={GC_SPRING_SNAPPY}
                    className="relative z-10 ml-0.5 text-[10px] font-mono tabular-nums px-1.5 py-0.5 rounded-full bg-black/55 border border-white/[0.14] text-[#E2E8F0]"
                  >
                    {eventsCount}
                  </motion.span>
                </AnimatePresence>
              )}
            </button>
          );
        })}
      </nav>

      {/* Правая кнопка завершения работы */}
      <button
        type="button"
        data-liquid="btn"
        title="Завершить работу GhostClip"
        onClick={() => void api.quitApp()}
        className="gc-liquid relative z-10 flex items-center gap-1.5 px-3 py-1.5 rounded-full text-[11px] font-medium text-[#94A3B8] hover:text-[#FF8A8A] hover:bg-[#FF2E2E]/14 border border-transparent hover:border-[#FF2E2E]/35 transition-colors cursor-pointer"
      >
        <Power className="relative z-10 w-3.5 h-3.5" />
        <span className="relative z-10 hidden sm:inline">Завершить работу</span>
      </button>
    </div>
  );
}
