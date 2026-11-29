import { Keyboard } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState } from "react";
import { GC_SPRING_SNAPPY } from "../lib/motion";
import type { HotkeyStatusDto } from "../lib/types";

interface HotkeyRecorderProps {
  status: HotkeyStatusDto;
  onCommit: (accelerator: string) => Promise<HotkeyStatusDto>;
}

function keyFromKeyboardEvent(event: KeyboardEvent): string | null {
  const { code } = event;
  if (
    code.startsWith("Control") ||
    code.startsWith("Shift") ||
    code.startsWith("Alt") ||
    code.startsWith("Meta")
  ) {
    return null;
  }

  if (/^Key[A-Z]$/.test(code)) {
    return code.slice(3);
  }
  if (/^Digit[0-9]$/.test(code)) {
    return code.slice(5);
  }
  if (/^F([1-9]|1[0-2])$/.test(code)) {
    return code;
  }
  const map: Record<string, string> = {
    Space: "Space",
    Backspace: "Backspace",
    Delete: "Delete",
    Insert: "Insert",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
  };
  return map[code] ?? null;
}

export function HotkeyRecorder({ status, onCommit }: HotkeyRecorderProps) {
  const [recording, setRecording] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [savedSeq, setSavedSeq] = useState(0);

  useEffect(() => {
    if (!recording) return;

    const handleKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();

      if (event.code === "Escape") {
        setRecording(false);
        setLocalError(null);
        return;
      }

      const mainKey = keyFromKeyboardEvent(event);
      if (!mainKey) {
        return;
      }

      const modifiers: string[] = [];
      if (event.ctrlKey) modifiers.push("Ctrl");
      if (event.altKey) modifiers.push("Alt");
      if (event.shiftKey) modifiers.push("Shift");

      if (modifiers.length === 0) {
        setLocalError("Добавьте хотя бы один модификатор (Ctrl, Alt или Shift)");
        return;
      }

      const accelerator = [...modifiers, mainKey].join("+");
      setRecording(false);
      setSaving(true);
      setLocalError(null);

      void onCommit(accelerator)
        .then(() => {
          setSavedSeq((prev) => prev + 1);
        })
        .catch((err) => {
          setLocalError(String(err));
        })
        .finally(() => {
          setSaving(false);
        });
    };

    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [recording, onCommit]);

  const errorMessage = localError ?? status.error;
  const keyParts = status.accelerator
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);

  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-center gap-3">
        <motion.button
          type="button"
          whileTap={{ scale: 0.98 }}
          aria-label={
            recording
              ? "Нажмите сочетание клавиш, Esc для отмены"
              : `Горячая клавиша полной зачистки: ${status.accelerator}`
          }
          onClick={() => {
            setLocalError(null);
            setRecording((prev) => !prev);
          }}
          disabled={saving}
          className={`px-3.5 py-2 rounded-full border text-xs transition-colors flex items-center gap-2 cursor-pointer ${
            recording
              ? "gc-recording-pulse bg-[#1B1408] border-[#F59E0B]/60 text-[#FCD34D]"
              : "bg-black/45 border-white/[0.12] hover:border-white/[0.26] text-[#F1F5F9]"
          }`}
        >
          <Keyboard className="w-3.5 h-3.5 text-[#94A3B8]" />
          {recording ? (
            <span className="font-mono">
              Нажмите сочетание (Esc — отмена)...
            </span>
          ) : (
            <span className="flex items-center gap-1">
              {keyParts.map((keyPart) => (
                <motion.kbd
                  key={`${keyPart}-${savedSeq}`}
                  initial={savedSeq > 0 ? { scale: 0.84, y: -2 } : false}
                  animate={{ scale: 1, y: 0 }}
                  transition={GC_SPRING_SNAPPY}
                  className="gc-kbd"
                >
                  {keyPart}
                </motion.kbd>
              ))}
            </span>
          )}
        </motion.button>

        <span
          className={`text-xs font-mono ${
            status.registered ? "text-[#38BDF8]" : "text-[#F59E0B]"
          }`}
        >
          {saving
            ? "Применение..."
            : status.registered
              ? "Активно в системе"
              : "Не зарегистрирован"}
        </span>
      </div>

      {errorMessage && (
        <p className="text-xs text-[#FF8A8A]">{errorMessage}</p>
      )}
    </div>
  );
}
