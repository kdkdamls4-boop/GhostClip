import { AppWindow, Plus, RefreshCw, ShieldOff, Trash2 } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { GC_EASE_OUT_EXPO } from "../lib/motion";
import { api } from "../lib/tauri";
import type {
  AppPolicy,
  RunningProcessInfo,
  ShieldSettings,
  TimerPolicy,
  TriState,
} from "../lib/types";

interface PoliciesTabProps {
  config: ShieldSettings;
  onUpsertPolicy: (policy: AppPolicy) => Promise<void>;
  onRemovePolicy: (exe: string) => Promise<void>;
}

function doesPolicyOverrideGlobal(
  policy: AppPolicy,
  config: ShieldSettings,
): boolean {
  if (policy.ignore) return true;
  if (policy.cleanUrls === "enabled" && !config.cleanUrls) return true;
  if (policy.cleanUrls === "disabled" && config.cleanUrls) return true;
  if (policy.antiClipper === "enabled" && !config.antiClipper) return true;
  if (policy.antiClipper === "disabled" && config.antiClipper) return true;
  if (policy.secretTimer.mode === "disabled" && config.autoShredTimer)
    return true;
  if (
    policy.secretTimer.mode === "custom" &&
    (!config.autoShredTimer || policy.secretTimer.seconds !== config.timerSeconds)
  ) {
    return true;
  }
  return false;
}

function TriStateSelect({
  value,
  onChange,
  label,
}: {
  value: TriState;
  onChange: (next: TriState) => void;
  label: string;
}) {
  return (
    <select
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value as TriState)}
      className="px-2.5 py-1 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] focus:outline-none focus:border-white/30"
    >
      <option value="inherit">По умолчанию</option>
      <option value="enabled">Вкл</option>
      <option value="disabled">Выкл</option>
    </select>
  );
}

export function PoliciesTab({
  config,
  onUpsertPolicy,
  onRemovePolicy,
}: PoliciesTabProps) {
  const [exeInput, setExeInput] = useState("");
  const [processes, setProcesses] = useState<RunningProcessInfo[]>([]);
  const [loadingProcs, setLoadingProcs] = useState(false);

  const refreshProcesses = async () => {
    setLoadingProcs(true);
    try {
      const list = await api.listRunningProcesses();
      setProcesses(list);
    } catch {
      setProcesses([]);
    } finally {
      setLoadingProcs(false);
    }
  };

  useEffect(() => {
    let cancelled = false;
    api
      .listRunningProcesses()
      .then((list) => {
        if (!cancelled) setProcesses(list);
      })
      .catch(() => {
        if (!cancelled) setProcesses([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const addWithTemplate = async (
    template: "password_manager" | "messenger" | "ignore" | "default",
  ) => {
    const exe = exeInput.trim();
    if (!exe) return;

    const base: AppPolicy = {
      exe,
      ignore: template === "ignore",
      cleanUrls:
        template === "password_manager"
          ? "disabled"
          : template === "messenger"
            ? "enabled"
            : "inherit",
      antiClipper: "inherit",
      secretTimer: { mode: "inherit" },
    };

    await onUpsertPolicy(base);
    setExeInput("");
  };

  return (
    <div className="space-y-4">
      <section
        data-liquid="section"
        className="gc-glass gc-liquid rounded-[18px] p-4 space-y-3"
      >
        <div className="relative z-10 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-semibold text-[#FFFFFF]">
              Добавить правило для программы
            </h2>
            <p className="text-xs text-[#94A3B8]">
              Значение «По умолчанию» следует общим настройкам; отличия отмечаются бейджем.
            </p>
          </div>
          <button
            type="button"
            data-liquid="btn"
            onClick={() => void refreshProcesses()}
            className="gc-liquid px-3 py-1.5 rounded-full text-xs text-[#F1F5F9] bg-white/[0.07] hover:bg-white/[0.13] border border-white/[0.12] flex items-center gap-1.5 cursor-pointer"
          >
            <RefreshCw
              className={`relative z-10 w-3.5 h-3.5 text-[#94A3B8] ${loadingProcs ? "animate-spin" : ""}`}
            />
            <span className="relative z-10">Обновить процессы</span>
          </button>
        </div>

        <div className="relative z-10 grid grid-cols-1 md:grid-cols-2 gap-2.5">
          <input
            type="text"
            value={exeInput}
            onChange={(e) => setExeInput(e.target.value)}
            placeholder="Введите имя процесса (например: obsidian.exe)"
            className="px-3 py-2 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] placeholder:text-[#71717A] focus:outline-none focus:border-white/30"
          />
          <select
            aria-label="Выбрать из запущенных процессов"
            value=""
            onChange={(e) => {
              if (e.target.value) setExeInput(e.target.value);
            }}
            className="px-3 py-2 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] focus:outline-none focus:border-white/30"
          >
            <option value="">
              Выбрать запущенный процесс ({processes.length})...
            </option>
            {processes.map((proc) => (
              <option key={`${proc.exe}-${proc.pid}`} value={proc.exe}>
                {proc.exe} (PID {proc.pid})
              </option>
            ))}
          </select>
        </div>

        <div className="relative z-10 flex flex-wrap items-center gap-2">
          <button
            type="button"
            data-liquid="btn"
            disabled={!exeInput.trim()}
            onClick={() => void addWithTemplate("default")}
            className="gc-liquid px-4 py-1.5 rounded-full text-xs font-semibold bg-[#FFFFFF] hover:bg-[#E2E8F0] disabled:opacity-35 text-[#050608] transition-colors flex items-center gap-1.5 cursor-pointer"
          >
            <Plus className="relative z-10 w-3.5 h-3.5" />
            <span className="relative z-10">Добавить</span>
          </button>

          <button
            type="button"
            data-liquid="btn"
            disabled={!exeInput.trim()}
            onClick={() => void addWithTemplate("password_manager")}
            className="gc-liquid px-3.5 py-1.5 rounded-full text-xs font-medium bg-white/[0.07] hover:bg-white/[0.13] disabled:opacity-35 text-[#F1F5F9] border border-white/[0.12] cursor-pointer"
          >
            <span className="relative z-10">Шаблон: Менеджер паролей</span>
          </button>

          <button
            type="button"
            data-liquid="btn"
            disabled={!exeInput.trim()}
            onClick={() => void addWithTemplate("messenger")}
            className="gc-liquid px-3.5 py-1.5 rounded-full text-xs font-medium bg-white/[0.07] hover:bg-white/[0.13] disabled:opacity-35 text-[#F1F5F9] border border-white/[0.12] cursor-pointer"
          >
            <span className="relative z-10">Шаблон: Мессенджер</span>
          </button>

          <button
            type="button"
            data-liquid="btn"
            disabled={!exeInput.trim()}
            onClick={() => void addWithTemplate("ignore")}
            className="gc-liquid px-3.5 py-1.5 rounded-full text-xs font-medium bg-white/[0.07] hover:bg-white/[0.13] disabled:opacity-35 text-[#F1F5F9] border border-white/[0.12] cursor-pointer"
          >
            <span className="relative z-10">Шаблон: Игнорировать</span>
          </button>
        </div>
      </section>

      <div className="space-y-2.5">
        <AnimatePresence initial={false}>
          {config.appPolicies.map((policy) => {
            const overridden = doesPolicyOverrideGlobal(policy, config);
            const timerMode = policy.secretTimer.mode;

            return (
              <motion.div
                key={policy.exe}
                initial={{ opacity: 0, y: -6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
              >
                <div
                  data-liquid="card"
                  className="gc-surface-card gc-liquid rounded-[18px] p-3.5 flex flex-col xl:flex-row xl:items-center justify-between gap-3"
                >
                  <div className="relative z-10 flex items-center gap-3 min-w-0">
                    <div className="w-8 h-8 rounded-xl bg-black/45 border border-white/[0.10] flex items-center justify-center shrink-0">
                      {policy.ignore ? (
                        <ShieldOff className="w-4 h-4 text-[#71717A]" />
                      ) : (
                        <AppWindow className="w-4 h-4 text-[#38BDF8]" />
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="text-xs font-mono font-semibold text-[#FFFFFF]">
                          {policy.exe}
                        </span>
                        <AnimatePresence>
                          {overridden && (
                            <motion.span
                              initial={{ opacity: 0, scale: 0.9 }}
                              animate={{ opacity: 1, scale: 1 }}
                              exit={{ opacity: 0, scale: 0.9 }}
                              transition={{
                                duration: 0.15,
                                ease: GC_EASE_OUT_EXPO,
                              }}
                              className="px-2.5 py-0.5 text-[10px] font-medium rounded-full bg-[#F59E0B]/15 text-[#FCD34D] border border-[#F59E0B]/35"
                            >
                              Особое правило
                            </motion.span>
                          )}
                        </AnimatePresence>
                      </div>
                    </div>
                  </div>

                  <div className="relative z-10 flex flex-wrap items-center gap-3 text-xs">
                    <label className="flex items-center gap-1.5 text-[#E2E8F0] cursor-pointer">
                      <input
                        type="checkbox"
                        checked={policy.ignore}
                        onChange={(e) =>
                          void onUpsertPolicy({
                            ...policy,
                            ignore: e.target.checked,
                          })
                        }
                        className="rounded accent-[#38BDF8]"
                      />
                      <span>Игнорировать</span>
                    </label>

                    <div className="flex items-center gap-1.5">
                      <span className="text-[#94A3B8]">URL:</span>
                      <TriStateSelect
                        label={`Чистка URL для ${policy.exe}`}
                        value={policy.cleanUrls}
                        onChange={(next) =>
                          void onUpsertPolicy({ ...policy, cleanUrls: next })
                        }
                      />
                    </div>

                    <div className="flex items-center gap-1.5">
                      <span className="text-[#94A3B8]">Anti-Clipper:</span>
                      <TriStateSelect
                        label={`Anti-Clipper для ${policy.exe}`}
                        value={policy.antiClipper}
                        onChange={(next) =>
                          void onUpsertPolicy({ ...policy, antiClipper: next })
                        }
                      />
                    </div>

                    <div className="flex items-center gap-1.5">
                      <span className="text-[#94A3B8]">Таймер:</span>
                      <select
                        aria-label={`Таймер для ${policy.exe}`}
                        value={timerMode}
                        onChange={(e) => {
                          const nextMode = e.target.value;
                          let secretTimer: TimerPolicy = { mode: "inherit" };
                          if (nextMode === "disabled") {
                            secretTimer = { mode: "disabled" };
                          } else if (nextMode === "custom") {
                            secretTimer = {
                              mode: "custom",
                              seconds: config.timerSeconds,
                            };
                          }
                          void onUpsertPolicy({ ...policy, secretTimer });
                        }}
                        className="px-2.5 py-1 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] focus:outline-none focus:border-white/30"
                      >
                        <option value="inherit">По умолчанию</option>
                        <option value="disabled">Отключён</option>
                        <option value="custom">Свой (сек)</option>
                      </select>
                      <AnimatePresence>
                        {policy.secretTimer.mode === "custom" && (
                          <motion.input
                            key={`custom-${policy.exe}`}
                            initial={{ opacity: 0, scale: 0.92 }}
                            animate={{ opacity: 1, scale: 1 }}
                            exit={{ opacity: 0, scale: 0.92 }}
                            transition={{
                              duration: 0.14,
                              ease: GC_EASE_OUT_EXPO,
                            }}
                            type="number"
                            min={5}
                            max={3600}
                            value={policy.secretTimer.seconds}
                            onChange={(e) => {
                              const sec = Math.max(
                                5,
                                Math.min(3600, Number(e.target.value) || 45),
                              );
                              void onUpsertPolicy({
                                ...policy,
                                secretTimer: { mode: "custom", seconds: sec },
                              });
                            }}
                            className="w-16 px-2.5 py-1 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] tabular-nums focus:outline-none focus:border-white/30"
                          />
                        )}
                      </AnimatePresence>
                    </div>

                    <button
                      type="button"
                      data-liquid="btn"
                      title="Удалить правило"
                      aria-label={`Удалить ${policy.exe}`}
                      onClick={() => void onRemovePolicy(policy.exe)}
                      className="gc-liquid p-1.5 rounded-full text-[#94A3B8] hover:text-[#FF8A8A] hover:bg-[#FF2E2E]/15 transition-colors cursor-pointer"
                    >
                      <Trash2 className="relative z-10 w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              </motion.div>
            );
          })}
        </AnimatePresence>
      </div>
    </div>
  );
}
