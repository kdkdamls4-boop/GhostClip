import type { CSSProperties } from "react";
import { create } from "zustand";
import type { EventCategory } from "../lib/types";

export type LogAnimationMode =
  | "wipe_ltr"
  | "slide_left"
  | "decode_blur"
  | "cascade_up"
  | "mix"
  | "none";

export type CursorPresetId = "standard" | "max" | "strict" | "eco";

export interface UiPreferences {
  auroraAnimated: boolean;
  glassBlurEnabled: boolean;
  liquidEnabled: boolean;
  proximityEnabled: boolean;
  proximityRadius: number;
  liquidIntensity: number;
  refractionEnabled: boolean;
  cursorGlowEnabled: boolean;
  cursorGlowSize: number;
  cursorGlowOpacity: number;
  shieldPreHoverEnabled: boolean;
  logAnimation: LogAnimationMode;
}

export const DEFAULT_UI_PREFS: UiPreferences = {
  auroraAnimated: false,
  glassBlurEnabled: false,
  liquidEnabled: true,
  proximityEnabled: true,
  proximityRadius: 160,
  liquidIntensity: 100,
  refractionEnabled: true,
  cursorGlowEnabled: true,
  cursorGlowSize: 360,
  cursorGlowOpacity: 90,
  shieldPreHoverEnabled: true,
  logAnimation: "wipe_ltr",
};

export const LOG_ANIMATION_OPTIONS: Array<{
  id: LogAnimationMode;
  label: string;
  hint: string;
}> = [
  {
    id: "wipe_ltr",
    label: "Слева направо",
    hint: "Плавное раскрытие текста слева направо со световым лучом",
  },
  {
    id: "slide_left",
    label: "Выезд слева",
    hint: "Быстрый въезд строки с левой акцентной полосой",
  },
  {
    id: "decode_blur",
    label: "Проявление",
    hint: "Фокусировка текста из матового стекла",
  },
  {
    id: "cascade_up",
    label: "Каскад",
    hint: "Мягкий подъём строк снизу вверх по очереди",
  },
  {
    id: "mix",
    label: "Микс",
    hint: "Чередует разные эффекты появления для каждой новой строки",
  },
  {
    id: "none",
    label: "Выкл",
    hint: "Мгновенный вывод строк без анимации",
  },
];

const STORAGE_KEY = "ghostclip_ui_prefs_v2";

const VALID_LOG_MODES = new Set<LogAnimationMode>([
  "wipe_ltr",
  "slide_left",
  "decode_blur",
  "cascade_up",
  "mix",
  "none",
]);

const MIX_MODES = [
  "wipe_ltr",
  "slide_left",
  "decode_blur",
  "cascade_up",
] as const;

function clampInt(value: unknown, min: number, max: number, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.round(Math.min(max, Math.max(min, value)));
}

function sanitizePrefs(raw: Partial<UiPreferences>): UiPreferences {
  const mode =
    typeof raw.logAnimation === "string" &&
    VALID_LOG_MODES.has(raw.logAnimation as LogAnimationMode)
      ? (raw.logAnimation as LogAnimationMode)
      : DEFAULT_UI_PREFS.logAnimation;

  return {
    auroraAnimated:
      typeof raw.auroraAnimated === "boolean"
        ? raw.auroraAnimated
        : DEFAULT_UI_PREFS.auroraAnimated,
    glassBlurEnabled:
      typeof raw.glassBlurEnabled === "boolean"
        ? raw.glassBlurEnabled
        : DEFAULT_UI_PREFS.glassBlurEnabled,
    liquidEnabled:
      typeof raw.liquidEnabled === "boolean"
        ? raw.liquidEnabled
        : DEFAULT_UI_PREFS.liquidEnabled,
    proximityEnabled:
      typeof raw.proximityEnabled === "boolean"
        ? raw.proximityEnabled
        : DEFAULT_UI_PREFS.proximityEnabled,
    proximityRadius: clampInt(
      raw.proximityRadius,
      40,
      320,
      DEFAULT_UI_PREFS.proximityRadius,
    ),
    liquidIntensity: clampInt(
      raw.liquidIntensity,
      20,
      180,
      DEFAULT_UI_PREFS.liquidIntensity,
    ),
    refractionEnabled:
      typeof raw.refractionEnabled === "boolean"
        ? raw.refractionEnabled
        : DEFAULT_UI_PREFS.refractionEnabled,
    cursorGlowEnabled:
      typeof raw.cursorGlowEnabled === "boolean"
        ? raw.cursorGlowEnabled
        : DEFAULT_UI_PREFS.cursorGlowEnabled,
    cursorGlowSize: clampInt(
      raw.cursorGlowSize,
      240,
      800,
      DEFAULT_UI_PREFS.cursorGlowSize,
    ),
    cursorGlowOpacity: clampInt(
      raw.cursorGlowOpacity,
      20,
      180,
      DEFAULT_UI_PREFS.cursorGlowOpacity,
    ),
    shieldPreHoverEnabled:
      typeof raw.shieldPreHoverEnabled === "boolean"
        ? raw.shieldPreHoverEnabled
        : DEFAULT_UI_PREFS.shieldPreHoverEnabled,
    logAnimation: mode,
  };
}

function loadInitialPrefs(): UiPreferences {
  try {
    if (typeof window === "undefined" || !window.localStorage) {
      return DEFAULT_UI_PREFS;
    }
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) {
      return DEFAULT_UI_PREFS;
    }
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object") {
      return DEFAULT_UI_PREFS;
    }
    return sanitizePrefs(parsed as Partial<UiPreferences>);
  } catch {
    return DEFAULT_UI_PREFS;
  }
}

function persistPrefs(prefs: UiPreferences): void {
  try {
    if (typeof window !== "undefined" && window.localStorage) {
      window.localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
    }
  } catch {
    // Игнорируем ограничения квоты/песочницы WebView.
  }
}

function pickPrefsSnapshot(state: UiPreferences): UiPreferences {
  return {
    auroraAnimated: state.auroraAnimated,
    glassBlurEnabled: state.glassBlurEnabled,
    liquidEnabled: state.liquidEnabled,
    proximityEnabled: state.proximityEnabled,
    proximityRadius: state.proximityRadius,
    liquidIntensity: state.liquidIntensity,
    refractionEnabled: state.refractionEnabled,
    cursorGlowEnabled: state.cursorGlowEnabled,
    cursorGlowSize: state.cursorGlowSize,
    cursorGlowOpacity: state.cursorGlowOpacity,
    shieldPreHoverEnabled: state.shieldPreHoverEnabled,
    logAnimation: state.logAnimation,
  };
}

export function resolveLogAnimationClass(
  mode: LogAnimationMode,
  eventId: number,
): string {
  if (mode === "none") {
    return "";
  }
  const effective =
    mode === "mix" ? MIX_MODES[Math.abs(eventId) % MIX_MODES.length] : mode;
  switch (effective) {
    case "wipe_ltr":
      return "gc-log-anim-wipe-ltr";
    case "slide_left":
      return "gc-log-anim-slide-left";
    case "decode_blur":
      return "gc-log-anim-decode-blur";
    case "cascade_up":
      return "gc-log-anim-cascade-up";
  }
}

export function logRowStyleVars(
  category: EventCategory,
  delayMs: number,
): CSSProperties {
  let accent = "rgba(148, 163, 184, 0.72)";
  let flash = "rgba(148, 163, 184, 0.10)";
  switch (category) {
    case "clipper":
      accent = "rgba(255, 46, 46, 0.85)";
      flash = "rgba(255, 46, 46, 0.16)";
      break;
    case "secret":
      accent = "rgba(245, 158, 11, 0.85)";
      flash = "rgba(245, 158, 11, 0.14)";
      break;
    case "clean":
      accent = "rgba(56, 189, 248, 0.85)";
      flash = "rgba(56, 189, 248, 0.14)";
      break;
    case "system":
      break;
  }
  return {
    "--log-delay": `${delayMs}ms`,
    "--log-accent": accent,
    "--log-flash": flash,
  } as CSSProperties;
}

interface UiPrefsStore extends UiPreferences {
  updatePrefs: (patch: Partial<UiPreferences>) => void;
  applyPreset: (preset: CursorPresetId) => void;
  resetDefaults: () => void;
}

const PRESET_PATCHES: Record<CursorPresetId, Partial<UiPreferences>> = {
  standard: {
    auroraAnimated: false,
    glassBlurEnabled: false,
    liquidEnabled: true,
    proximityEnabled: true,
    proximityRadius: 160,
    liquidIntensity: 100,
    refractionEnabled: true,
    cursorGlowEnabled: true,
    cursorGlowSize: 360,
    cursorGlowOpacity: 90,
    shieldPreHoverEnabled: true,
  },
  max: {
    auroraAnimated: true,
    glassBlurEnabled: true,
    liquidEnabled: true,
    proximityEnabled: true,
    proximityRadius: 240,
    liquidIntensity: 130,
    refractionEnabled: true,
    cursorGlowEnabled: true,
    cursorGlowSize: 560,
    cursorGlowOpacity: 120,
    shieldPreHoverEnabled: true,
  },
  strict: {
    auroraAnimated: false,
    glassBlurEnabled: false,
    liquidEnabled: true,
    proximityEnabled: false,
    proximityRadius: 100,
    liquidIntensity: 70,
    refractionEnabled: true,
    cursorGlowEnabled: true,
    cursorGlowSize: 320,
    cursorGlowOpacity: 70,
    shieldPreHoverEnabled: false,
  },
  eco: {
    auroraAnimated: false,
    glassBlurEnabled: false,
    liquidEnabled: false,
    proximityEnabled: false,
    proximityRadius: 100,
    liquidIntensity: 60,
    refractionEnabled: false,
    cursorGlowEnabled: false,
    cursorGlowSize: 280,
    cursorGlowOpacity: 60,
    shieldPreHoverEnabled: false,
    logAnimation: "none",
  },
};

export const useUiPrefsStore = create<UiPrefsStore>((set, get) => ({
  ...loadInitialPrefs(),

  updatePrefs: (patch) => {
    const next = sanitizePrefs({
      ...pickPrefsSnapshot(get()),
      ...patch,
    });
    persistPrefs(next);
    set(next);
  },

  applyPreset: (preset) => {
    const current = get();
    const next = sanitizePrefs({
      ...pickPrefsSnapshot(current),
      ...PRESET_PATCHES[preset],
    });
    persistPrefs(next);
    set(next);
  },

  resetDefaults: () => {
    persistPrefs(DEFAULT_UI_PREFS);
    set(DEFAULT_UI_PREFS);
  },
}));
