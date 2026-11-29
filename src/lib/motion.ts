import type { PointerEvent } from "react";

export const GC_SPRING_SNAPPY = {
  type: "spring" as const,
  stiffness: 520,
  damping: 32,
};

export const GC_SPRING_GENTLE = {
  type: "spring" as const,
  stiffness: 150,
  damping: 18,
};

export const GC_EASE_OUT_EXPO: [number, number, number, number] = [
  0.22, 1, 0.36, 1,
];

/** Записывает координаты курсора в CSS-переменные без ре-рендеров React. */
export function handleSpotlightMove(e: PointerEvent<HTMLElement>): void {
  const rect = e.currentTarget.getBoundingClientRect();
  const x = Math.round(e.clientX - rect.left);
  const y = Math.round(e.clientY - rect.top);
  e.currentTarget.style.setProperty("--mx", `${x}px`);
  e.currentTarget.style.setProperty("--my", `${y}px`);
}

/** Определяет тестовую среду Vitest/jsdom для мгновенного отображения текста в тестах. */
export function isTestEnvironment(): boolean {
  const mode = (import.meta as { env?: { MODE?: string } }).env?.MODE;
  if (mode === "test") {
    return true;
  }
  return typeof navigator !== "undefined" && /jsdom/i.test(navigator.userAgent);
}

/** Всегда false: анимации приложения не блокируются системным флагом Windows ClientAreaAnimation=0. */
export function prefersReducedMotion(): boolean {
  return false;
}
