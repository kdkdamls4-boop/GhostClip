import { useEffect, useRef } from "react";
import { isTestEnvironment } from "../lib/motion";
import { useUiPrefsStore } from "../store/useUiPrefsStore";

interface CursorAuraProps {
  alertMode?: boolean;
}

/**
 * Создаёт мягкий глобальный свет от курсора над фоном без ре-рендеров React.
 * Цикл requestAnimationFrame запускается только на перемещение мыши, в покое — 0% CPU.
 */
export function CursorAura({ alertMode = false }: CursorAuraProps) {
  const glowRef = useRef<HTMLDivElement | null>(null);
  const lastPosRef = useRef({ x: -500, y: -500, visible: false });
  const lastAppliedRef = useRef({ x: -500, y: -500, visible: false });
  const lastFrameTimeRef = useRef(0);
  const cursorGlowEnabled = useUiPrefsStore((s) => s.cursorGlowEnabled);
  const cursorGlowSize = useUiPrefsStore((s) => s.cursorGlowSize);
  const cursorGlowOpacity = useUiPrefsStore((s) => s.cursorGlowOpacity);
  const sizeRef = useRef(cursorGlowSize);

  useEffect(() => {
    sizeRef.current = cursorGlowSize;
    const glowEl = glowRef.current;
    if (!glowEl || !cursorGlowEnabled) {
      return;
    }
    const { x, y, visible } = lastPosRef.current;
    if (visible) {
      const half = cursorGlowSize / 2;
      glowEl.style.opacity = "1";
      glowEl.style.transform = `translate3d(${x - half}px, ${y - half}px, 0)`;
      lastAppliedRef.current = { x, y, visible: true };
    }
  }, [cursorGlowSize, cursorGlowEnabled]);

  useEffect(() => {
    if (isTestEnvironment() || !cursorGlowEnabled) {
      return;
    }

    const glowEl = glowRef.current;
    if (!glowEl) {
      return;
    }

    let rafId = 0;
    let tailTimer: number | undefined;

    const scheduleTick = () => {
      if (rafId === 0) {
        rafId = window.requestAnimationFrame(tick);
      }
    };

    const applyVisuals = () => {
      const { x, y, visible } = lastPosRef.current;
      const prev = lastAppliedRef.current;
      const now = performance.now();
      if (visible === prev.visible) {
        if (!visible || Math.hypot(x - prev.x, y - prev.y) < 2.5) {
          return;
        }
        const remaining = 24 - (now - lastFrameTimeRef.current);
        if (remaining > 0) {
          if (tailTimer === undefined) {
            tailTimer = window.setTimeout(() => {
              tailTimer = undefined;
              if (lastPosRef.current.visible) {
                scheduleTick();
              }
            }, Math.ceil(remaining));
          }
          return;
        }
      }
      if (tailTimer !== undefined) {
        window.clearTimeout(tailTimer);
        tailTimer = undefined;
      }
      lastFrameTimeRef.current = now;
      lastAppliedRef.current = { x, y, visible };
      const half = sizeRef.current / 2;
      glowEl.style.opacity = visible ? "1" : "0";
      glowEl.style.transform = `translate3d(${x - half}px, ${y - half}px, 0)`;
    };

    const tick = () => {
      rafId = 0;
      applyVisuals();
    };

    const handlePointerMove = (e: PointerEvent) => {
      lastPosRef.current = { x: e.clientX, y: e.clientY, visible: true };
      scheduleTick();
    };

    const handlePointerLeave = () => {
      lastPosRef.current.visible = false;
      if (tailTimer !== undefined) {
        window.clearTimeout(tailTimer);
        tailTimer = undefined;
      }
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
      applyVisuals();
    };

    window.addEventListener("pointermove", handlePointerMove, { passive: true });
    document.addEventListener("mouseleave", handlePointerLeave);
    window.addEventListener("blur", handlePointerLeave);

    return () => {
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
      }
      if (tailTimer !== undefined) {
        window.clearTimeout(tailTimer);
      }
      window.removeEventListener("pointermove", handlePointerMove);
      document.removeEventListener("mouseleave", handlePointerLeave);
      window.removeEventListener("blur", handlePointerLeave);
    };
  }, [cursorGlowEnabled]);

  if (isTestEnvironment() || !cursorGlowEnabled) {
    return null;
  }

  const mult = cursorGlowOpacity / 100;
  const coreAlpha = Math.min(0.32, 0.11 * mult).toFixed(3);
  const midAlpha = Math.min(0.16, 0.045 * mult).toFixed(3);
  const alertMidAlpha = Math.min(0.16, 0.04 * mult).toFixed(3);

  return (
    <div
      ref={glowRef}
      aria-hidden="true"
      className="pointer-events-none fixed left-0 top-0 z-[25] opacity-0"
      style={{
        width: `${cursorGlowSize}px`,
        height: `${cursorGlowSize}px`,
        willChange: "transform",
        transition: "transform 60ms linear, opacity 260ms ease",
        background: alertMode
          ? `radial-gradient(circle, rgba(255, 46, 46, ${coreAlpha}) 0%, rgba(255, 46, 46, ${alertMidAlpha}) 38%, transparent 68%)`
          : `radial-gradient(circle, rgba(56, 189, 248, ${coreAlpha}) 0%, rgba(99, 102, 241, ${midAlpha}) 38%, transparent 68%)`,
      }}
    />
  );
}
