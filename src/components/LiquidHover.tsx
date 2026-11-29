import { useEffect } from "react";
import { isTestEnvironment } from "../lib/motion";
import { useUiPrefsStore } from "../store/useUiPrefsStore";

type LiquidKind = "card" | "btn" | "orb" | "section" | "hero";

interface LiquidProfile {
  radius: number;
  lp: string;
  sc: number;
  tx: number;
  ty: number;
  rx: number;
  ry: number;
  skx: number;
  sky: number;
}

interface CachedLiquidNode {
  el: HTMLElement;
  kind: LiquidKind;
  baseLeft: number;
  baseRight: number;
  baseTop: number;
  baseBottom: number;
  baseW: number;
  baseH: number;
}

interface LiquidMatch {
  node: CachedLiquidNode;
  dist: number;
  inside: boolean;
  x: number;
  y: number;
  nx: number;
  ny: number;
  profile: LiquidProfile;
  effectiveRadius: number;
}

interface AppliedVarCache {
  lx: number;
  ly: number;
  lo: string;
  nl?: string;
  nr?: string;
}

const MAX_INTERACTIVE = 5;
const MAX_CONTAINERS = 1;
const MIN_FRAME_MS = 24;

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function profileForKind(
  kind: LiquidKind,
  nx: number,
  ny: number,
): LiquidProfile {
  switch (kind) {
    case "btn":
      return {
        radius: 120,
        lp: "560px",
        sc: 1.07,
        tx: nx * 5.5,
        ty: ny * 4,
        rx: -ny * 7.5,
        ry: nx * 8.5,
        skx: -nx * ny * 1.15,
        sky: nx * ny * 0.65,
      };
    case "orb":
      return {
        radius: 170,
        lp: "640px",
        sc: 1.06,
        tx: nx * 6.5,
        ty: ny * 6.5,
        rx: -ny * 7,
        ry: nx * 7,
        skx: -nx * ny * 0.7,
        sky: nx * ny * 0.7,
      };
    case "hero":
      return {
        radius: 210,
        lp: "960px",
        sc: 1.012,
        tx: nx * 2.8,
        ty: ny * 2.0,
        rx: -ny * 2.0,
        ry: nx * 2.4,
        skx: -nx * ny * 0.35,
        sky: nx * ny * 0.2,
      };
    case "section":
      return {
        radius: 180,
        lp: "980px",
        sc: 1.01,
        tx: nx * 2.4,
        ty: ny * 1.8,
        rx: -ny * 1.8,
        ry: nx * 2.1,
        skx: -nx * ny * 0.3,
        sky: nx * ny * 0.18,
      };
    case "card":
    default:
      return {
        radius: 150,
        lp: "720px",
        sc: 1.034,
        tx: nx * 5.2,
        ty: ny * 3.6,
        rx: -ny * 5.5,
        ry: nx * 6,
        skx: -nx * ny * 0.85,
        sky: nx * ny * 0.48,
      };
  }
}

function resetLiquidElement(
  el: HTMLElement,
  appliedOffsets: WeakMap<HTMLElement, { tx: number; ty: number }>,
  appliedState: WeakMap<HTMLElement, "active" | "near">,
  appliedVars: WeakMap<HTMLElement, AppliedVarCache>,
): void {
  el.style.transform = "";
  el.style.removeProperty("--lx");
  el.style.removeProperty("--ly");
  el.style.removeProperty("--lo");
  el.style.removeProperty("--near-left");
  el.style.removeProperty("--near-right");
  if (appliedState.has(el)) {
    el.removeAttribute("data-liquid-active");
    el.removeAttribute("data-liquid-near");
    appliedState.delete(el);
  }
  appliedOffsets.delete(el);
  appliedVars.delete(el);
}

/**
 * Делегированный контроллер жидкого стекла с кэшем геометрии:
 * не вызывает layout/reflow при движении мыши, ограничивает одновременные слои
 * и анимирует только GPU compositor transform / opacity.
 */
export function LiquidHover() {
  const liquidEnabled = useUiPrefsStore((s) => s.liquidEnabled);
  const refractionEnabled = useUiPrefsStore((s) => s.refractionEnabled);

  useEffect(() => {
    if (isTestEnvironment()) {
      return;
    }
    document.documentElement.classList.toggle(
      "gc-refract-off",
      !refractionEnabled || !liquidEnabled,
    );
    return () => {
      document.documentElement.classList.remove("gc-refract-off");
    };
  }, [liquidEnabled, refractionEnabled]);

  useEffect(() => {
    if (isTestEnvironment() || !liquidEnabled) {
      return;
    }

    let cachedNodes: CachedLiquidNode[] = [];
    let dirtyGeom = true;
    let settleTimer: number | undefined;
    let activeElements = new Set<HTMLElement>();
    const appliedOffsets = new WeakMap<HTMLElement, { tx: number; ty: number }>();
    const appliedState = new WeakMap<HTMLElement, "active" | "near">();
    const appliedVars = new WeakMap<HTMLElement, AppliedVarCache>();
    let hasPointer = false;
    let lastX = 0;
    let lastY = 0;
    let processedX = Number.NaN;
    let processedY = Number.NaN;
    let lastFrameTs = 0;
    let forceUpdate = true;
    let rafId = 0;
    let tailTimer: number | undefined;
    let isRangeDragging = false;
    let pressedEl: HTMLElement | null = null;

    const resetAll = () => {
      for (const el of activeElements) {
        resetLiquidElement(el, appliedOffsets, appliedState, appliedVars);
      }
      activeElements.clear();
      processedX = Number.NaN;
      processedY = Number.NaN;
    };

    const rebuildCache = () => {
      const next: CachedLiquidNode[] = [];
      const candidates = document.querySelectorAll<HTMLElement>("[data-liquid]");
      for (const el of candidates) {
        if (!el.isConnected || el.matches(":disabled")) {
          continue;
        }
        const baseW = el.offsetWidth;
        const baseH = el.offsetHeight;
        if (baseW <= 0 || baseH <= 0) {
          continue;
        }
        const rect = el.getBoundingClientRect();
        const prev = appliedOffsets.get(el);
        const cx = (rect.left + rect.right) / 2 - (prev?.tx ?? 0);
        const cy = (rect.top + rect.bottom) / 2 - (prev?.ty ?? 0);
        const baseLeft = cx - baseW / 2;
        const baseTop = cy - baseH / 2;
        next.push({
          el,
          kind: (el.dataset.liquid as LiquidKind) || "card",
          baseLeft,
          baseRight: baseLeft + baseW,
          baseTop,
          baseBottom: baseTop + baseH,
          baseW,
          baseH,
        });
      }
      cachedNodes = next;
      dirtyGeom = false;
    };

    const scheduleFrame = () => {
      if (rafId === 0) {
        rafId = window.requestAnimationFrame(updateFrame);
      }
    };

    const updateFrame = () => {
      rafId = 0;
      const prefs = useUiPrefsStore.getState();

      if (!hasPointer || !prefs.liquidEnabled) {
        resetAll();
        return;
      }

      if (dirtyGeom) {
        rebuildCache();
      }

      if (
        !forceUpdate &&
        Number.isFinite(processedX) &&
        Math.hypot(lastX - processedX, lastY - processedY) < 1.5
      ) {
        return;
      }

      const now = performance.now();
      const remaining = MIN_FRAME_MS - (now - lastFrameTs);
      if (!forceUpdate && remaining > 0) {
        if (tailTimer === undefined) {
          tailTimer = window.setTimeout(() => {
            tailTimer = undefined;
            if (hasPointer) {
              scheduleFrame();
            }
          }, Math.ceil(remaining));
        }
        return;
      }

      if (tailTimer !== undefined) {
        window.clearTimeout(tailTimer);
        tailTimer = undefined;
      }
      lastFrameTs = now;
      forceUpdate = false;
      processedX = lastX;
      processedY = lastY;

      const radiusScale = prefs.proximityRadius / 160;
      const intensity = prefs.liquidIntensity / 100;

      const containerMatches: LiquidMatch[] = [];
      const interactiveMatches: LiquidMatch[] = [];

      // Чистая арифметика по кэшу — 0 layout reads при движении мыши.
      for (const node of cachedNodes) {
        if (!node.el.isConnected) {
          dirtyGeom = true;
          continue;
        }
        if (
          isRangeDragging &&
          (node.kind === "hero" || node.kind === "section")
        ) {
          continue;
        }

        const dx = Math.max(node.baseLeft - lastX, 0, lastX - node.baseRight);
        const dy = Math.max(node.baseTop - lastY, 0, lastY - node.baseBottom);
        const dist = Math.hypot(dx, dy);
        const inside = dist === 0;

        if (!inside && !prefs.proximityEnabled) {
          continue;
        }

        const x = lastX - node.baseLeft;
        const y = lastY - node.baseTop;
        const nx = clamp((x / node.baseW) * 2 - 1, -1, 1);
        const ny = clamp((y / node.baseH) * 2 - 1, -1, 1);
        const profile = profileForKind(node.kind, nx, ny);
        const effectiveRadius = profile.radius * radiusScale;

        if (!inside && dist >= effectiveRadius) {
          continue;
        }

        if (node.el.closest(".pointer-events-none") !== null) {
          continue;
        }

        const match: LiquidMatch = {
          node,
          dist,
          inside,
          x,
          y,
          nx,
          ny,
          profile,
          effectiveRadius,
        };

        if (node.kind === "hero" || node.kind === "section") {
          containerMatches.push(match);
        } else {
          interactiveMatches.push(match);
        }
      }

      containerMatches.sort(
        (a, b) => (a.inside ? -1 : a.dist) - (b.inside ? -1 : b.dist),
      );
      interactiveMatches.sort(
        (a, b) => (a.inside ? -1 : a.dist) - (b.inside ? -1 : b.dist),
      );

      const selected = [
        ...containerMatches.slice(0, MAX_CONTAINERS),
        ...interactiveMatches.slice(0, MAX_INTERACTIVE),
      ];

      const nextSet = new Set<HTMLElement>();
      for (const item of selected) {
        const { node, inside, x, y, profile: p, effectiveRadius, dist } = item;
        const { el, kind, baseW } = node;

        const t = inside ? 1 : 1 - dist / effectiveRadius;
        const strength = inside ? 1 : t * t * (3 - 2 * t);
        const effect = strength * intensity;

        const baseSc = 1 + (p.sc - 1) * effect;
        const sc = el === pressedEl ? baseSc * 0.965 : baseSc;
        const tx = p.tx * effect;
        const ty = p.ty * effect;
        const rx = p.rx * effect;
        const ry = p.ry * effect;
        const skx = p.skx * effect;
        const sky = p.sky * effect;

        el.style.transform = `perspective(${p.lp}) translate3d(${tx.toFixed(1)}px, ${ty.toFixed(1)}px, 0) rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg) skewX(${skx.toFixed(2)}deg) skewY(${sky.toFixed(2)}deg) scale(${sc.toFixed(4)})`;
        appliedOffsets.set(el, { tx, ty });

        const prevVars = appliedVars.get(el);
        const nextVars: AppliedVarCache = prevVars
          ? { ...prevVars }
          : { lx: Number.NaN, ly: Number.NaN, lo: "" };

        if (prefs.refractionEnabled) {
          const lx = Math.round(x / 2) * 2;
          const ly = Math.round(y / 2) * 2;
          const rawLo = inside ? 1 : Math.min(1, Math.pow(t, 1.15) * 0.92);
          const lo = (Math.round(rawLo * 50) / 50).toFixed(2);
          if (nextVars.lx !== lx) {
            el.style.setProperty("--lx", `${lx}px`);
            nextVars.lx = lx;
          }
          if (nextVars.ly !== ly) {
            el.style.setProperty("--ly", `${ly}px`);
            nextVars.ly = ly;
          }
          if (nextVars.lo !== lo) {
            el.style.setProperty("--lo", lo);
            nextVars.lo = lo;
          }
        } else if (nextVars.lo !== "0") {
          el.style.setProperty("--lo", "0");
          nextVars.lo = "0";
        }

        if (kind === "card") {
          const nl = (clamp(1 - (x / baseW) * 2.1, 0, 1) * effect).toFixed(2);
          const nr = (clamp((x / baseW - 0.52) * 2.1, 0, 1) * effect).toFixed(2);
          if (nextVars.nl !== nl) {
            el.style.setProperty("--near-left", nl);
            nextVars.nl = nl;
          }
          if (nextVars.nr !== nr) {
            el.style.setProperty("--near-right", nr);
            nextVars.nr = nr;
          }
        }
        appliedVars.set(el, nextVars);

        const nextState: "active" | "near" = inside ? "active" : "near";
        if (appliedState.get(el) !== nextState) {
          if (inside) {
            el.setAttribute("data-liquid-active", "true");
            el.removeAttribute("data-liquid-near");
          } else {
            el.setAttribute("data-liquid-near", "true");
            el.removeAttribute("data-liquid-active");
          }
          appliedState.set(el, nextState);
        }

        nextSet.add(el);
      }

      for (const prev of activeElements) {
        if (!nextSet.has(prev)) {
          resetLiquidElement(prev, appliedOffsets, appliedState, appliedVars);
        }
      }

      activeElements = nextSet;
    };

    const markGeomDirty = (scheduleSettle = false) => {
      dirtyGeom = true;
      forceUpdate = true;
      if (scheduleSettle) {
        if (settleTimer !== undefined) {
          window.clearTimeout(settleTimer);
        }
        settleTimer = window.setTimeout(() => {
          dirtyGeom = true;
          forceUpdate = true;
          if (hasPointer) {
            scheduleFrame();
          }
        }, 240);
      }
      if (hasPointer) {
        scheduleFrame();
      }
    };

    const handlePointerMove = (e: PointerEvent) => {
      hasPointer = true;
      lastX = e.clientX;
      lastY = e.clientY;
      scheduleFrame();
    };

    const handleScroll = () => {
      markGeomDirty(false);
    };

    const handleResize = () => {
      markGeomDirty(false);
    };

    const handlePointerDown = (e: PointerEvent) => {
      if (e.target instanceof HTMLInputElement && e.target.type === "range") {
        isRangeDragging = true;
        for (const el of Array.from(activeElements)) {
          const kind = el.dataset.liquid;
          if (kind === "hero" || kind === "section") {
            resetLiquidElement(el, appliedOffsets, appliedState, appliedVars);
            activeElements.delete(el);
          }
        }
      }
      const targetLiquid =
        e.target instanceof Element
          ? e.target.closest<HTMLElement>("[data-liquid]")
          : null;
      if (targetLiquid && !targetLiquid.matches(":disabled")) {
        pressedEl = targetLiquid;
        forceUpdate = true;
        if (hasPointer) {
          scheduleFrame();
        }
      }
    };

    const handlePointerRelease = () => {
      isRangeDragging = false;
      pressedEl = null;
      forceUpdate = true;
      if (hasPointer) {
        scheduleFrame();
      }
    };

    const handleClear = () => {
      isRangeDragging = false;
      pressedEl = null;
      hasPointer = false;
      forceUpdate = true;
      if (tailTimer !== undefined) {
        window.clearTimeout(tailTimer);
        tailTimer = undefined;
      }
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
        rafId = 0;
      }
      resetAll();
    };

    const observer = new MutationObserver(() => {
      markGeomDirty(true);
    });
    if (document.body) {
      observer.observe(document.body, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ["data-liquid", "disabled"],
      });
    }

    const unsubscribePrefs = useUiPrefsStore.subscribe(() => {
      forceUpdate = true;
      if (hasPointer) {
        scheduleFrame();
      }
    });

    window.addEventListener("pointermove", handlePointerMove, { passive: true });
    window.addEventListener("scroll", handleScroll, {
      passive: true,
      capture: true,
    });
    window.addEventListener("resize", handleResize, { passive: true });
    window.addEventListener("pointerdown", handlePointerDown, { passive: true });
    window.addEventListener("pointerup", handlePointerRelease, { passive: true });
    window.addEventListener("pointercancel", handlePointerRelease, {
      passive: true,
    });
    document.addEventListener("mouseleave", handleClear);
    window.addEventListener("blur", handleClear);

    return () => {
      if (rafId !== 0) {
        window.cancelAnimationFrame(rafId);
      }
      if (settleTimer !== undefined) {
        window.clearTimeout(settleTimer);
      }
      if (tailTimer !== undefined) {
        window.clearTimeout(tailTimer);
      }
      observer.disconnect();
      unsubscribePrefs();
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("scroll", handleScroll, true);
      window.removeEventListener("resize", handleResize);
      window.removeEventListener("pointerdown", handlePointerDown);
      window.removeEventListener("pointerup", handlePointerRelease);
      window.removeEventListener("pointercancel", handlePointerRelease);
      document.removeEventListener("mouseleave", handleClear);
      window.removeEventListener("blur", handleClear);
      resetAll();
    };
  }, [liquidEnabled]);

  return null;
}
