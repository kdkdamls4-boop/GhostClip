import { ArrowDownToLine, Minus, Square, X } from "lucide-react";
import { motion } from "motion/react";
import { api, windowControls } from "../lib/tauri";

interface TitleBarProps {
  version: string;
  storageMode?: "installed" | "portable";
}

export function TitleBar({ version, storageMode }: TitleBarProps) {
  return (
    <header className="relative z-30 h-9 shrink-0 bg-[#050608]/95 border-b border-white/[0.07] flex items-center justify-between px-3.5 select-none">
      <div
        data-tauri-drag-region
        className="flex items-center gap-2.5 h-full flex-1 cursor-default"
      >
        <div className="w-5 h-5 rounded-full bg-white/[0.06] border border-white/[0.16] shadow-[inset_0_1px_0_rgba(255,255,255,0.1)] flex items-center justify-center">
          <span className="w-1.5 h-1.5 rounded-full bg-[#38BDF8] shadow-[0_0_8px_#38BDF8]" />
        </div>
        <span className="font-[var(--font-mono)] text-[11px] font-semibold tracking-[0.08em] text-[#FFFFFF]">
          GHOSTCLIP
        </span>
        <span className="text-[11px] font-mono text-[#71717A]">v{version}</span>
        {storageMode === "portable" && (
          <span className="px-2 py-0.5 text-[10px] font-mono font-medium rounded-full bg-white/[0.07] text-[#F59E0B] border border-[#F59E0B]/30">
            Portable
          </span>
        )}
      </div>

      <div className="flex items-center gap-1">
        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          title="Свернуть в системный трей"
          onClick={() => void api.minimizeToTray()}
          className="h-6.5 px-2.5 rounded-full text-[11px] font-medium text-[#94A3B8] hover:text-[#FFFFFF] hover:bg-white/[0.08] transition-colors flex items-center gap-1.5 cursor-pointer"
        >
          <ArrowDownToLine className="w-3 h-3" />
          <span>В трей</span>
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          title="Свернуть"
          aria-label="Свернуть окно"
          onClick={() => void windowControls.minimize()}
          className="w-7 h-6.5 rounded-full flex items-center justify-center text-[#94A3B8] hover:text-[#FFFFFF] hover:bg-white/[0.08] transition-colors cursor-pointer"
        >
          <Minus className="w-3.5 h-3.5" />
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          title="Развернуть / Восстановить"
          aria-label="Развернуть окно"
          onClick={() => void windowControls.toggleMaximize()}
          className="w-7 h-6.5 rounded-full flex items-center justify-center text-[#94A3B8] hover:text-[#FFFFFF] hover:bg-white/[0.08] transition-colors cursor-pointer"
        >
          <Square className="w-3 h-3" />
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.92 }}
          title="Закрыть в системный трей"
          aria-label="Закрыть в системный трей"
          onClick={() => void api.minimizeToTray()}
          className="w-7 h-6.5 rounded-full flex items-center justify-center text-[#94A3B8] hover:text-[#FF8A8A] hover:bg-[#FF2E2E]/20 transition-colors cursor-pointer"
        >
          <X className="w-3.5 h-3.5" />
        </motion.button>
      </div>
    </header>
  );
}
