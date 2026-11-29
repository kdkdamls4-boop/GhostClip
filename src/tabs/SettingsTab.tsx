import { FolderOpen, Plus, RotateCcw, Sparkles, Trash2 } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { ToggleSwitch } from "../components/ToggleSwitch";
import { GC_EASE_OUT_EXPO, GC_SPRING_SNAPPY } from "../lib/motion";
import { api } from "../lib/tauri";
import type {
  CustomRule,
  HotkeyStatusDto,
  OptionKey,
  ShieldSettings,
  StorageInfoDto,
} from "../lib/types";
import {
  LOG_ANIMATION_OPTIONS,
  logRowStyleVars,
  resolveLogAnimationClass,
  useUiPrefsStore,
  type CursorPresetId,
} from "../store/useUiPrefsStore";

interface SettingsTabProps {
  version: string;
  config: ShieldSettings;
  storage: StorageInfoDto | null;
  hotkey: HotkeyStatusDto;
  autostart: boolean;
  onSetTimerSeconds: (seconds: number) => Promise<void>;
  onToggleOption: (key: OptionKey) => void;
  onSetAutostart: (enabled: boolean) => Promise<void>;
  onSetPanicHotkey: (accelerator: string) => Promise<HotkeyStatusDto>;
  onUpsertRule: (rule: CustomRule) => Promise<void>;
  onRemoveRule: (id: string) => Promise<void>;
}

const TIMER_PRESETS = [
  { label: "15с", value: 15 },
  { label: "30с", value: 30 },
  { label: "45с", value: 45 },
  { label: "60с", value: 60 },
  { label: "5м", value: 300 },
];

const CURSOR_PRESETS: Array<{ id: CursorPresetId; label: string }> = [
  { id: "standard", label: "Стандарт" },
  { id: "max", label: "Максимум" },
  { id: "strict", label: "Строгий" },
  { id: "eco", label: "Эко" },
];

function rangeFillStyle(value: number, min: number, max: number, disabled: boolean) {
  const pct = ((value - min) / (max - min)) * 100;
  const fill = disabled ? "rgba(255,255,255,0.28)" : "#38BDF8";
  return {
    background: `linear-gradient(to right, ${fill} 0%, ${fill} ${pct}%, rgba(255,255,255,0.14) ${pct}%, rgba(255,255,255,0.14) 100%)`,
  };
}

export function SettingsTab({
  version,
  config,
  storage,
  hotkey,
  autostart,
  onSetTimerSeconds,
  onToggleOption,
  onSetAutostart,
  onSetPanicHotkey,
  onUpsertRule,
  onRemoveRule,
}: SettingsTabProps) {
  const [timerDraft, setTimerDraft] = useState<string | null>(null);
  const [timerError, setTimerError] = useState<string | null>(null);

  const [ruleName, setRuleName] = useState("");
  const [rulePattern, setRulePattern] = useState("");
  const [regexError, setRegexError] = useState<string | null>(null);
  const [previewTick, setPreviewTick] = useState(1);

  const {
    auroraAnimated,
    glassBlurEnabled,
    liquidEnabled,
    proximityEnabled,
    proximityRadius,
    liquidIntensity,
    refractionEnabled,
    cursorGlowEnabled,
    cursorGlowSize,
    cursorGlowOpacity,
    shieldPreHoverEnabled,
    logAnimation,
    updatePrefs,
    applyPreset,
    resetDefaults,
  } = useUiPrefsStore();

  const timerInput = timerDraft ?? String(config.timerSeconds);

  const applyTimer = async (seconds: number) => {
    setTimerError(null);
    if (!Number.isInteger(seconds) || seconds < 5 || seconds > 3600) {
      setTimerError("Укажите целое число секунд от 5 до 3600");
      return;
    }
    try {
      await onSetTimerSeconds(seconds);
      setTimerDraft(null);
    } catch (err) {
      setTimerError(String(err));
    }
  };

  const handleAddRule = async () => {
    setRegexError(null);
    const name = ruleName.trim();
    const pattern = rulePattern;
    if (!name) {
      setRegexError("Введите название правила");
      return;
    }

    const validation = await api.validateRegex(pattern);
    if (!validation.valid) {
      setRegexError(validation.error ?? "Некорректное регулярное выражение");
      return;
    }

    await onUpsertRule({
      id: `custom-${Date.now()}`,
      name,
      pattern,
      enabled: true,
    });
    setRuleName("");
    setRulePattern("");
  };

  const proximitySliderDisabled = !liquidEnabled || !proximityEnabled;
  const intensitySliderDisabled = !liquidEnabled;
  const glowSliderDisabled = !cursorGlowEnabled;
  const previewAnimClass = resolveLogAnimationClass(logAnimation, previewTick);

  return (
    <div className="space-y-4">
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        {/* Таймер автоочистки */}
        <section
          data-liquid="section"
          className="gc-glass gc-liquid rounded-[18px] p-4 space-y-3"
        >
          <div className="relative z-10">
            <h2 className="text-sm font-semibold text-[#FFFFFF]">
              Таймер автоочистки секретов
            </h2>
            <p className="text-xs text-[#94A3B8]">
              Время до автоматической зачистки буфера после копирования секрета (5–3600 с).
            </p>
          </div>

          <div className="relative z-10 flex flex-wrap gap-2">
            {TIMER_PRESETS.map((preset) => {
              const active = config.timerSeconds === preset.value;
              return (
                <button
                  key={preset.value}
                  type="button"
                  data-liquid="btn"
                  onClick={() => void applyTimer(preset.value)}
                  className={`gc-liquid relative px-3.5 py-1.5 rounded-full text-xs font-medium border transition-colors cursor-pointer ${
                    active
                      ? "text-[#7DD3FC] border-transparent"
                      : "bg-black/40 text-[#94A3B8] border-white/[0.10] hover:border-white/[0.22]"
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="timer-preset-pill"
                      transition={GC_SPRING_SNAPPY}
                      className="absolute inset-0 z-[3] rounded-full bg-[#38BDF8]/15 border border-[#38BDF8]/40"
                    />
                  )}
                  <span className="relative z-10">{preset.label}</span>
                </button>
              );
            })}
          </div>

          <div className="relative z-10 flex items-center gap-2">
            <input
              type="number"
              aria-label="Время таймера в секундах"
              min={5}
              max={3600}
              value={timerInput}
              onChange={(e) => setTimerDraft(e.target.value)}
              className="w-28 px-3 py-1.5 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] tabular-nums focus:outline-none focus:border-white/30"
            />
            <button
              type="button"
              data-liquid="btn"
              onClick={() => void applyTimer(Number(timerInput))}
              className="gc-liquid px-4 py-1.5 rounded-full text-xs font-semibold bg-[#FFFFFF] hover:bg-[#E2E8F0] text-[#050608] transition-colors cursor-pointer"
            >
              <span className="relative z-10">Применить</span>
            </button>
          </div>
          {timerError && (
            <p className="relative z-10 text-xs text-[#FF8A8A]">{timerError}</p>
          )}
        </section>

        {/* Горячая клавиша, автозапуск и поведение окна */}
        <section
          data-liquid="section"
          className="gc-glass gc-liquid rounded-[18px] p-4 space-y-4"
        >
          <div className="relative z-10 space-y-2">
            <h2 className="text-sm font-semibold text-[#FFFFFF]">
              Горячая клавиша полной зачистки
            </h2>
            <HotkeyRecorder status={hotkey} onCommit={onSetPanicHotkey} />
          </div>

          <div className="relative z-10 space-y-2">
            <ToggleSwitch
              nested
              checked={autostart}
              onChange={() => void onSetAutostart(!autostart)}
              label="Запускать вместе с Windows"
              description="Тихий старт в системный трей без открытия окна"
            />
            {storage?.mode === "portable" && (
              <p className="text-[11px] text-[#FCD34D]/90 px-1">
                Автозапуск привязан к текущему пути .exe — после переноса папки включите его заново.
              </p>
            )}

            <ToggleSwitch
              nested
              checked={config.openWindowOnClipperAlert}
              onChange={() => onToggleOption("open_window_on_clipper_alert")}
              label="Открывать окно при перехвате подмены"
              description="Покажет предупреждение и кнопки восстановления, даже если окно свёрнуто в трей"
            />
          </div>
        </section>
      </div>

      {/* Детальная настройка курсора, жидкого стекла и анимаций */}
      <section
        data-liquid="section"
        className="gc-glass gc-liquid rounded-[18px] p-4 space-y-4"
      >
        <div className="relative z-10 flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 className="text-sm font-semibold text-[#FFFFFF]">
              Курсор, жидкое стекло и анимации
            </h2>
            <p className="text-xs text-[#94A3B8]">
              Тонкая настройка реакции на подлёте, радиуса, силы искажения, свечения курсора и анимаций в логах — всё применяется сразу.
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {CURSOR_PRESETS.map((preset) => (
              <button
                key={preset.id}
                type="button"
                data-liquid="btn"
                onClick={() => applyPreset(preset.id)}
                className="gc-liquid px-3 py-1 rounded-full text-[11px] font-medium bg-white/[0.06] hover:bg-white/[0.13] text-[#E2E8F0] border border-white/[0.10] transition-colors cursor-pointer"
              >
                <span className="relative z-10">{preset.label}</span>
              </button>
            ))}

            <button
              type="button"
              data-liquid="btn"
              onClick={resetDefaults}
              className="gc-liquid px-3 py-1 rounded-full text-[11px] font-medium bg-black/45 hover:bg-white/[0.10] text-[#94A3B8] hover:text-white border border-white/[0.10] transition-colors flex items-center gap-1 cursor-pointer"
            >
              <RotateCcw className="relative z-10 w-3 h-3" />
              <span className="relative z-10">Сбросить</span>
            </button>
          </div>
        </div>

        <div className="relative z-10 grid grid-cols-1 lg:grid-cols-2 gap-4">
          {/* Левая колонка: детальные переключатели */}
          <div className="space-y-2">
            <ToggleSwitch
              nested
              checked={auroraAnimated}
              onChange={() => updatePrefs({ auroraAnimated: !auroraAnimated })}
              label="Живой фон (Aurora и точки)"
              description="Плавное движение фонового свечения и сетки точек (повышает нагрузку на GPU)"
            />
            <ToggleSwitch
              nested
              checked={glassBlurEnabled}
              onChange={() => updatePrefs({ glassBlurEnabled: !glassBlurEnabled })}
              label="Размытие матового стекла (Blur)"
              description="Размытие фона под главными панелями (выключите для экономии GPU и RAM)"
            />
            <ToggleSwitch
              nested
              checked={liquidEnabled}
              onChange={() => updatePrefs({ liquidEnabled: !liquidEnabled })}
              label="Эффект жидкого стекла"
              description="Включает 3D-наклон, магнит к курсору и увеличение блоков"
            />
            <ToggleSwitch
              nested
              checked={proximityEnabled}
              disabled={!liquidEnabled}
              onChange={() => updatePrefs({ proximityEnabled: !proximityEnabled })}
              label="Реакция на подлёте (за пределами блоков)"
              description="Начинает анимацию ещё до входа курсора внутрь рамки"
            />
            <ToggleSwitch
              nested
              checked={refractionEnabled}
              disabled={!liquidEnabled}
              onChange={() => updatePrefs({ refractionEnabled: !refractionEnabled })}
              label="Оптическое искажение и блик граней"
              description="Мягкое преломление стекла и подсветка краёв около курсора"
            />
            <ToggleSwitch
              nested
              checked={cursorGlowEnabled}
              onChange={() => updatePrefs({ cursorGlowEnabled: !cursorGlowEnabled })}
              label="Свет от курсора на фоне"
              description="Глобальное мягкое свечение фона под указателем мыши"
            />
            <ToggleSwitch
              nested
              checked={shieldPreHoverEnabled}
              onChange={() =>
                updatePrefs({ shieldPreHoverEnabled: !shieldPreHoverEnabled })
              }
              label="Раскрытие веток щита на подлёте"
              description="Выдвигает «Паузу» и «Полную зачистку» при приближении к орбу"
            />
          </div>

          {/* Правая колонка: радиусы, интенсивность и превью анимации логов */}
          <div className="space-y-3">
            <div className="rounded-2xl border border-white/[0.09] bg-black/35 p-3.5 space-y-3">
              {/* Радиус подлёта */}
              <div
                className={`space-y-1.5 transition-opacity ${
                  proximitySliderDisabled ? "opacity-45" : "opacity-100"
                }`}
              >
                <div className="flex items-center justify-between text-xs">
                  <span className="text-[#E2E8F0]">Радиус подлёта</span>
                  <span className="font-mono text-[11px] tabular-nums text-[#7DD3FC]">
                    {proximityRadius} px
                  </span>
                </div>
                <input
                  type="range"
                  aria-label="Радиус подлёта курсора"
                  min={40}
                  max={320}
                  step={10}
                  disabled={proximitySliderDisabled}
                  value={proximityRadius}
                  onChange={(e) =>
                    updatePrefs({ proximityRadius: Number(e.target.value) })
                  }
                  className={`gc-range w-full block ${
                    proximitySliderDisabled ? "cursor-not-allowed" : ""
                  }`}
                  style={rangeFillStyle(
                    proximityRadius,
                    40,
                    320,
                    proximitySliderDisabled,
                  )}
                />
              </div>

              {/* Сила увеличения и 3D-искажения */}
              <div
                className={`space-y-1.5 transition-opacity ${
                  intensitySliderDisabled ? "opacity-45" : "opacity-100"
                }`}
              >
                <div className="flex items-center justify-between text-xs">
                  <span className="text-[#E2E8F0]">
                    Сила увеличения и 3D-искажения
                  </span>
                  <span className="font-mono text-[11px] tabular-nums text-[#7DD3FC]">
                    {liquidIntensity}%
                  </span>
                </div>
                <input
                  type="range"
                  aria-label="Сила увеличения и искажения"
                  min={20}
                  max={180}
                  step={5}
                  disabled={intensitySliderDisabled}
                  value={liquidIntensity}
                  onChange={(e) =>
                    updatePrefs({ liquidIntensity: Number(e.target.value) })
                  }
                  className={`gc-range w-full block ${
                    intensitySliderDisabled ? "cursor-not-allowed" : ""
                  }`}
                  style={rangeFillStyle(
                    liquidIntensity,
                    20,
                    180,
                    intensitySliderDisabled,
                  )}
                />
              </div>

              {/* Радиус света курсора */}
              <div
                className={`space-y-1.5 transition-opacity ${
                  glowSliderDisabled ? "opacity-45" : "opacity-100"
                }`}
              >
                <div className="flex items-center justify-between text-xs">
                  <span className="text-[#E2E8F0]">Радиус света курсора</span>
                  <span className="font-mono text-[11px] tabular-nums text-[#7DD3FC]">
                    {cursorGlowSize} px
                  </span>
                </div>
                <input
                  type="range"
                  aria-label="Радиус света курсора"
                  min={240}
                  max={800}
                  step={20}
                  disabled={glowSliderDisabled}
                  value={cursorGlowSize}
                  onChange={(e) =>
                    updatePrefs({ cursorGlowSize: Number(e.target.value) })
                  }
                  className={`gc-range w-full block ${
                    glowSliderDisabled ? "cursor-not-allowed" : ""
                  }`}
                  style={rangeFillStyle(
                    cursorGlowSize,
                    240,
                    800,
                    glowSliderDisabled,
                  )}
                />
              </div>

              {/* Яркость света курсора */}
              <div
                className={`space-y-1.5 transition-opacity ${
                  glowSliderDisabled ? "opacity-45" : "opacity-100"
                }`}
              >
                <div className="flex items-center justify-between text-xs">
                  <span className="text-[#E2E8F0]">Яркость света курсора</span>
                  <span className="font-mono text-[11px] tabular-nums text-[#7DD3FC]">
                    {cursorGlowOpacity}%
                  </span>
                </div>
                <input
                  type="range"
                  aria-label="Яркость света курсора"
                  min={20}
                  max={180}
                  step={10}
                  disabled={glowSliderDisabled}
                  value={cursorGlowOpacity}
                  onChange={(e) =>
                    updatePrefs({ cursorGlowOpacity: Number(e.target.value) })
                  }
                  className={`gc-range w-full block ${
                    glowSliderDisabled ? "cursor-not-allowed" : ""
                  }`}
                  style={rangeFillStyle(
                    cursorGlowOpacity,
                    20,
                    180,
                    glowSliderDisabled,
                  )}
                />
              </div>
            </div>

            {/* Выбор анимации строк логов + живое превью */}
            <div className="rounded-2xl border border-white/[0.09] bg-black/35 p-3.5 space-y-2.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[#FFFFFF]">
                  <Sparkles className="w-3.5 h-3.5 text-[#38BDF8]" />
                  <span>Анимация строк в логах</span>
                </div>
                <button
                  type="button"
                  data-liquid="btn"
                  onClick={() => setPreviewTick((t) => t + 1)}
                  className="gc-liquid px-2.5 py-0.5 rounded-full text-[10.5px] text-[#7DD3FC] bg-[#38BDF8]/10 hover:bg-[#38BDF8]/20 border border-[#38BDF8]/25 transition-colors cursor-pointer"
                >
                  <span className="relative z-10">Повторить</span>
                </button>
              </div>

              <div className="flex flex-wrap gap-1.5">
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
                        setPreviewTick((t) => t + 1);
                      }}
                      className={`gc-liquid relative px-2.5 py-1 rounded-full text-[11px] font-medium border transition-colors cursor-pointer ${
                        active
                          ? "text-[#E0F2FE] border-transparent"
                          : "bg-white/[0.04] text-[#94A3B8] border-white/[0.08] hover:text-white"
                      }`}
                    >
                      {active && (
                        <motion.span
                          layoutId="settings-log-anim-pill"
                          transition={GC_SPRING_SNAPPY}
                          className="absolute inset-0 z-[3] rounded-full bg-[#38BDF8]/18 border border-[#38BDF8]/40"
                        />
                      )}
                      <span className="relative z-10">{opt.label}</span>
                    </button>
                  );
                })}
              </div>

              <div className="rounded-xl border border-dashed border-white/[0.10] bg-black/45 overflow-hidden">
                <div
                  key={previewTick}
                  style={logRowStyleVars("clean", 0)}
                  className={`gc-log-row px-3 py-2 text-[11px] ${previewAnimClass}`}
                >
                  <div className="gc-log-content flex items-center justify-between gap-2 w-full">
                    <div className="flex items-center gap-2 min-w-0">
                      <span className="font-mono text-[#71717A] tabular-nums shrink-0">
                        21:00:00
                      </span>
                      <span className="px-1.5 py-0.5 rounded-full border border-[#38BDF8]/30 bg-[#38BDF8]/14 text-[#7DD3FC] font-mono text-[9.5px] shrink-0">
                        URL_CLEANED
                      </span>
                      <span className="text-[#94A3B8] font-mono shrink-0">
                        chrome.exe
                      </span>
                    </div>
                    <span className="text-[#CBD5E1] truncate">
                      Очищен URL (utm_source)
                    </span>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* Пользовательские правила поиска */}
      <section
        data-liquid="section"
        className="gc-glass gc-liquid rounded-[18px] p-4 space-y-3"
      >
        <div className="relative z-10">
          <div className="flex items-center gap-2 flex-wrap">
            <h2 className="text-sm font-semibold text-[#FFFFFF]">
              Пользовательские правила поиска
            </h2>
            <span className="text-[11px] font-mono text-[#71717A]">
              до 50 правил, ≤ 512 симв.
            </span>
          </div>
          <p className="text-xs text-[#94A3B8]">
            Собственные шаблоны регулярных выражений для поиска корпоративных ключей и токенов — проверка работает быстро и без подвисаний.
          </p>
        </div>

        <div className="relative z-10 grid grid-cols-1 md:grid-cols-[200px_1fr_auto] gap-2">
          <input
            type="text"
            value={ruleName}
            onChange={(e) => setRuleName(e.target.value)}
            placeholder="Имя (напр. CORP_KEY)"
            className="px-3 py-2 rounded-xl bg-black/45 border border-white/[0.12] text-xs text-[#F1F5F9] placeholder:text-[#71717A] focus:outline-none focus:border-white/30"
          />
          <input
            type="text"
            value={rulePattern}
            onChange={(e) => setRulePattern(e.target.value)}
            placeholder="Regex (напр. \bCORP-[A-Z0-9]{12}\b)"
            className="px-3 py-2 rounded-xl bg-black/45 border border-white/[0.12] font-mono text-xs text-[#F1F5F9] placeholder:text-[#71717A] focus:outline-none focus:border-white/30"
          />
          <button
            type="button"
            data-liquid="btn"
            onClick={() => void handleAddRule()}
            className="gc-liquid px-4 py-2 rounded-full text-xs font-semibold bg-[#FFFFFF] hover:bg-[#E2E8F0] text-[#050608] transition-colors flex items-center justify-center gap-1.5 cursor-pointer"
          >
            <Plus className="relative z-10 w-3.5 h-3.5" />
            <span className="relative z-10">Добавить</span>
          </button>
        </div>
        {regexError && (
          <p className="relative z-10 text-xs text-[#FF8A8A]">{regexError}</p>
        )}

        {config.customRules.length > 0 && (
          <div className="relative z-10 divide-y divide-dashed divide-white/[0.08] border border-white/[0.10] rounded-xl bg-black/40 overflow-hidden">
            <AnimatePresence initial={false}>
              {config.customRules.map((rule) => (
                <motion.div
                  key={rule.id}
                  initial={{ opacity: 0, height: 0 }}
                  animate={{ opacity: 1, height: "auto" }}
                  exit={{ opacity: 0, height: 0 }}
                  transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
                  className="px-3 py-2.5 flex items-center justify-between gap-3 text-xs overflow-hidden"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <input
                      type="checkbox"
                      checked={rule.enabled}
                      onChange={(e) =>
                        void onUpsertRule({ ...rule, enabled: e.target.checked })
                      }
                      className="rounded accent-[#38BDF8]"
                    />
                    <span className="font-semibold text-[#FFFFFF] shrink-0">
                      {rule.name}
                    </span>
                    <code className="text-[#94A3B8] truncate font-mono text-[11px]">
                      {rule.pattern}
                    </code>
                  </div>
                  <button
                    type="button"
                    data-liquid="btn"
                    aria-label={`Удалить правило ${rule.name}`}
                    onClick={() => void onRemoveRule(rule.id)}
                    className="gc-liquid p-1.5 rounded-full text-[#94A3B8] hover:text-[#FF8A8A] hover:bg-[#FF2E2E]/15 transition-colors cursor-pointer"
                  >
                    <Trash2 className="relative z-10 w-3.5 h-3.5" />
                  </button>
                </motion.div>
              ))}
            </AnimatePresence>
          </div>
        )}
      </section>

      {/* Карточка хранилища */}
      {storage && (
        <section
          data-liquid="section"
          className="gc-glass gc-liquid rounded-[18px] p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3"
        >
          <div className="relative z-10 space-y-1 min-w-0">
            <div className="flex items-center gap-2">
              <span className="text-xs font-semibold text-[#FFFFFF]">
                Режим хранения:{" "}
                {storage.mode === "portable"
                  ? "Portable (рядом с программой)"
                  : "Стандартный"}
              </span>
              <span className="text-[11px] font-mono text-[#71717A]">
                v{version}
              </span>
            </div>
            <p className="text-[11px] font-mono text-[#94A3B8] truncate">
              {storage.dataDir}
            </p>
          </div>
          <button
            type="button"
            data-liquid="btn"
            onClick={() => void api.openDataFolder()}
            className="gc-liquid relative z-10 px-4 py-2 rounded-full text-xs font-medium bg-white/[0.07] hover:bg-white/[0.13] text-[#F1F5F9] border border-white/[0.12] transition-colors flex items-center gap-2 shrink-0 cursor-pointer"
          >
            <FolderOpen className="relative z-10 w-3.5 h-3.5 text-[#94A3B8]" />
            <span className="relative z-10">Открыть папку данных</span>
          </button>
        </section>
      )}
    </div>
  );
}
