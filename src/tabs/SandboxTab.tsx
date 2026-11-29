import {
  CreditCard,
  FileKey2,
  FlaskConical,
  KeyRound,
  Link2,
  ShieldAlert,
  Sparkles,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { GC_EASE_OUT_EXPO } from "../lib/motion";
import { api } from "../lib/tauri";
import type { SandboxRunResult, SandboxScenario } from "../lib/types";

export function SandboxTab() {
  const [lastResult, setLastResult] = useState<SandboxRunResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [flashedKey, setFlashedKey] = useState<string | null>(null);
  const flashTimerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    return () => {
      if (flashTimerRef.current !== undefined) {
        window.clearTimeout(flashTimerRef.current);
      }
    };
  }, []);

  const flashCard = (key: string) => {
    setFlashedKey(key);
    if (flashTimerRef.current !== undefined) {
      window.clearTimeout(flashTimerRef.current);
    }
    flashTimerRef.current = window.setTimeout(() => {
      setFlashedKey((curr) => (curr === key ? null : curr));
    }, 450);
  };

  const runScenario = async (scenario: SandboxScenario) => {
    setError(null);
    flashCard(scenario);
    try {
      const res = await api.sandboxRun(scenario);
      setLastResult(res);
    } catch (err) {
      setError(String(err));
    }
  };

  const runClipperSim = async () => {
    setError(null);
    flashCard("clipper");
    try {
      await api.sandboxSimulateClipper();
      setLastResult({
        title: "Проверка защиты от подмены запущена",
        details:
          "Записан тестовый адрес кошелька и через мгновение выполнена фоновая подмена для проверки перехвата.",
        cleanedOrDetected:
          "Ожидайте уведомление о перехвате и запись CLIPPER_BLOCKED в журнале.",
      });
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <div className="space-y-4">
      <div
        data-liquid="section"
        className="gc-glass gc-liquid rounded-[18px] p-4 space-y-1.5"
      >
        <div className="relative z-10 flex items-center gap-2">
          <FlaskConical className="w-4 h-4 text-[#38BDF8]" />
          <h2 className="text-sm font-semibold text-[#FFFFFF]">
            Безопасная песочница проверки
          </h2>
        </div>
        <p className="relative z-10 text-xs text-[#94A3B8]">
          Все тестовые данные создаются временно в памяти по нажатию и не попадают в историю буфера Windows.
        </p>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
        <button
          type="button"
          data-liquid="card"
          onClick={() => void runScenario("dirty_url")}
          className={`gc-surface-card gc-liquid text-left rounded-[18px] p-4 space-y-1.5 transition-colors cursor-pointer ${
            flashedKey === "dirty_url"
              ? "border-[#38BDF8]/70"
              : "hover:border-white/[0.20]"
          }`}
        >
          <div className="relative z-10 flex items-center gap-2 text-xs font-semibold text-[#FFFFFF]">
            <Link2 className="w-4 h-4 text-[#38BDF8]" />
            <span>Ссылка с трекингом (UTM / fbclid / si)</span>
          </div>
          <p className="relative z-10 text-xs text-[#94A3B8]">
            Проверяет автоматическое удаление рекламных меток с сохранением полезных параметров адреса.
          </p>
        </button>

        <button
          type="button"
          data-liquid="card"
          onClick={() => void runScenario("zero_width")}
          className={`gc-surface-card gc-liquid text-left rounded-[18px] p-4 space-y-1.5 transition-colors cursor-pointer ${
            flashedKey === "zero_width"
              ? "border-[#38BDF8]/70"
              : "hover:border-white/[0.20]"
          }`}
        >
          <div className="relative z-10 flex items-center gap-2 text-xs font-semibold text-[#FFFFFF]">
            <Sparkles className="w-4 h-4 text-[#38BDF8]" />
            <span>Невидимые символы в тексте</span>
          </div>
          <p className="relative z-10 text-xs text-[#94A3B8]">
            Записывает строку со скрытыми маркерами для проверки автоматической очистки текста.
          </p>
        </button>

        <button
          type="button"
          data-liquid="card"
          onClick={() => void runScenario("synthetic_secret")}
          className={`gc-surface-card gc-liquid text-left rounded-[18px] p-4 space-y-1.5 transition-colors cursor-pointer ${
            flashedKey === "synthetic_secret"
              ? "border-[#F59E0B]/70"
              : "hover:border-white/[0.20]"
          }`}
        >
          <div className="relative z-10 flex items-center gap-2 text-xs font-semibold text-[#FFFFFF]">
            <KeyRound className="w-4 h-4 text-[#F59E0B]" />
            <span>Тестовый ключ окружения (.env)</span>
          </div>
          <p className="relative z-10 text-xs text-[#94A3B8]">
            Проверяет распознавание секретов, маскировку в журнале и запуск таймера автоочистки.
          </p>
        </button>

        <button
          type="button"
          data-liquid="card"
          onClick={() => void runScenario("card_and_seed")}
          className={`gc-surface-card gc-liquid text-left rounded-[18px] p-4 space-y-1.5 transition-colors cursor-pointer ${
            flashedKey === "card_and_seed"
              ? "border-[#F59E0B]/70"
              : "hover:border-white/[0.20]"
          }`}
        >
          <div className="relative z-10 flex items-center gap-2 text-xs font-semibold text-[#FFFFFF]">
            <CreditCard className="w-4 h-4 text-[#F59E0B]" />
            <span>Тестовый номер банковской карты</span>
          </div>
          <p className="relative z-10 text-xs text-[#94A3B8]">
            Формирует синтетический номер карты с корректной контрольной суммой для проверки детектора.
          </p>
        </button>

        <button
          type="button"
          data-liquid="card"
          onClick={() => void runScenario("bip39_seed")}
          className={`gc-surface-card gc-liquid text-left rounded-[18px] p-4 space-y-1.5 transition-colors md:col-span-2 cursor-pointer ${
            flashedKey === "bip39_seed"
              ? "border-[#F59E0B]/70"
              : "hover:border-white/[0.20]"
          }`}
        >
          <div className="relative z-10 flex items-center gap-2 text-xs font-semibold text-[#FFFFFF]">
            <FileKey2 className="w-4 h-4 text-[#F59E0B]" />
            <span>Тестовая сид-фраза кошелька (12 слов)</span>
          </div>
          <p className="relative z-10 text-xs text-[#94A3B8]">
            Создаёт синтетическую мнемоническую фразу из 12 слов и проверяет срабатывание таймера защиты.
          </p>
        </button>
      </div>

      <div
        data-liquid="card"
        className={`gc-liquid w-full rounded-[18px] border bg-[#190D11]/92 p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-4 shadow-[inset_0_1px_0_rgba(255,255,255,0.08)] transition-colors ${
          flashedKey === "clipper"
            ? "border-[#FF2E2E]/75"
            : "border-[#FF2E2E]/40"
        }`}
      >
        <div className="relative z-10 space-y-1">
          <div className="flex items-center gap-2 text-sm font-semibold text-[#FFE4E6]">
            <ShieldAlert className="w-4 h-4 text-[#FF2E2E]" />
            <span>Проверка защиты от подмены (Anti-Clipper)</span>
          </div>
          <p className="text-xs text-[#CBD5E1]">
            Записывает тестовый адрес кошелька и через мгновение имитирует скрытую фоновую подмену для проверки перехвата.
          </p>
        </div>
        <button
          type="button"
          data-liquid="btn"
          onClick={() => void runClipperSim()}
          className="gc-liquid relative z-10 px-4 py-2 rounded-full text-xs font-semibold bg-[#FF2E2E]/18 hover:bg-[#FF2E2E]/28 text-[#FFE4E6] border border-[#FF2E2E]/50 transition-colors shrink-0 cursor-pointer"
        >
          <span className="relative z-10">Запустить тест</span>
        </button>
      </div>

      <AnimatePresence mode="wait">
        {error && (
          <motion.div
            key={`err-${error}`}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
            className="rounded-2xl border border-[#FF2E2E]/40 bg-[#190D11]/85 backdrop-blur-md p-3 text-xs text-[#FFE4E6]"
          >
            {error}
          </motion.div>
        )}
      </AnimatePresence>

      <AnimatePresence mode="wait">
        {lastResult && (
          <motion.div
            key={`${lastResult.title}-${lastResult.details}`}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.18, ease: GC_EASE_OUT_EXPO }}
            className="gc-glass rounded-[18px] border-[#38BDF8]/35 p-4 space-y-1"
          >
            <div className="text-xs font-semibold text-[#7DD3FC]">
              {lastResult.title}
            </div>
            <div className="text-xs text-[#E2E8F0]">{lastResult.details}</div>
            <div className="text-xs font-mono text-[#94A3B8]">
              {lastResult.cleanedOrDetected}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
