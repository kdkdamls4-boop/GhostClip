import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import type { FullStateSnapshot } from "../lib/types";
import { useShieldStore } from "../store/useShieldStore";
import { useUiPrefsStore } from "../store/useUiPrefsStore";

const invokeMock = vi.fn();
const listenMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    minimize: vi.fn(),
    toggleMaximize: vi.fn(),
    isMaximized: vi.fn().mockResolvedValue(false),
  }),
}));

function makeSnapshot(overrides: Partial<FullStateSnapshot> = {}): FullStateSnapshot {
  return {
    version: "1.0.0",
    config: {
      schemaVersion: 1,
      cleanUrls: true,
      cleanZeroWidth: true,
      detectSecrets: true,
      autoShredTimer: true,
      shredWinV: true,
      antiClipper: true,
      wipeOnLockSleep: true,
      auditLogging: true,
      openWindowOnClipperAlert: true,
      timerSeconds: 45,
      panicHotkey: "Ctrl+Shift+X",
      appPolicies: [
        {
          exe: "keepassxc.exe",
          ignore: false,
          cleanUrls: "disabled",
          antiClipper: "inherit",
          secretTimer: { mode: "inherit" },
        },
        {
          exe: "telegram.exe",
          ignore: false,
          cleanUrls: "inherit",
          antiClipper: "inherit",
          secretTimer: { mode: "inherit" },
        },
      ],
      customRules: [],
    },
    storage: {
      mode: "portable",
      dataDir: "C:\\Portable\\GhostClip",
      settingsPath: "C:\\Portable\\GhostClip\\ghostclip_settings.json",
      logPath: "C:\\Portable\\GhostClip\\clipboard_access.log",
    },
    protection: {
      snoozed: false,
      snoozeUntilMs: null,
      snoozeRemainingSec: 0,
      timerArmed: false,
      timerRemainingSec: 0,
      timerTotalSec: 0,
    },
    activeAlert: null,
    recentEvents: [
      {
        id: 1,
        timestamp: "2026-11-28 21:00:00",
        eventType: "URL_CLEANED",
        category: "clean",
        appName: "chrome.exe",
        safeData: "[текст, 34 симв.]",
        details: "Очищен URL (utm_source)",
      },
    ],
    hotkey: {
      accelerator: "Ctrl+Shift+X",
      registered: true,
      error: null,
    },
    autostart: false,
    ...overrides,
  };
}

describe("GhostClip Shield UI", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    window.localStorage.clear();
    useUiPrefsStore.getState().resetDefaults();
    listenMock.mockResolvedValue(() => {});
    useShieldStore.setState({
      initialized: false,
      loading: false,
      activeTab: "shield",
      journalFilterProcess: "",
      config: null,
      storage: null,
      activeAlert: null,
      events: [],
      errorBanner: null,
    });
  });

  it("renders all 5 tabs, toggles modules and displays Portable hint", async () => {
    const snap = makeSnapshot();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_full_state") return Promise.resolve(snap);
      if (cmd === "list_running_processes")
        return Promise.resolve([{ exe: "chrome.exe", pid: 4242 }]);
      if (cmd === "toggle_option") return Promise.resolve(false);
      return Promise.resolve(null);
    });

    render(<App />);

    expect(
      await screen.findByText(/Гигиена и конфиденциальность/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/Активная защита системы/i)).toBeInTheDocument();
    expect(screen.getByText("Portable")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Полная зачистка/i }),
    ).toBeInTheDocument();

    // Переключение тумблера очистки ссылок.
    const urlSwitch = screen.getByRole("switch", {
      name: /Очистка ссылок/i,
    });
    fireEvent.click(urlSwitch);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("toggle_option", {
        key: "clean_urls",
      });
    });

    // Журнал.
    fireEvent.click(screen.getByRole("button", { name: /^Журнал/i }));
    expect(await screen.findByText("chrome.exe")).toBeInTheDocument();

    // Политики приложений — бейдж особого правила у keepassxc.exe.
    fireEvent.click(screen.getByRole("button", { name: /^Политики$/i }));
    expect(await screen.findByText("keepassxc.exe")).toBeInTheDocument();
    expect(screen.getByText("Особое правило")).toBeInTheDocument();

    // Настройки — подсказка для Portable-автозапуска.
    fireEvent.click(screen.getByRole("button", { name: /^Настройки$/i }));
    expect(
      await screen.findByText(/Автозапуск привязан к текущему пути \.exe/i),
    ).toBeInTheDocument();

    // Песочница.
    fireEvent.click(screen.getByRole("button", { name: /^Песочница$/i }));
    expect(
      await screen.findByText(/Проверка защиты от подмены/i),
    ).toBeInTheDocument();
  });

  it("displays Anti-Clipper alert banner and invokes restore action", async () => {
    const snap = makeSnapshot({
      activeAlert: {
        kind: "eth",
        kindLabel: "Ethereum / EVM",
        originalMasked: "0xaa•••aa",
        spoofedMasked: "0xbb•••bb",
        ownerSummary: "Неизвестный процесс (OpenClipboard(NULL))",
        ownerExe: null,
        ownerPid: null,
        ownerPath: null,
        reasons: ["OpenClipboard(NULL): скрытый владелец буфера"],
        canRestore: true,
        persistentDetected: false,
        timestamp: "21:05:00",
      },
    });
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_full_state") return Promise.resolve(snap);
      return Promise.resolve(null);
    });

    render(<App />);
    expect(
      await screen.findByText(/Неизвестный процесс \(OpenClipboard\(NULL\)\)/i),
    ).toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: /Вернуть оригинал/i }),
    );
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("restore_clipper_original");
    });
  });

  it("validates custom regex and records new panic hotkey", async () => {
    const snap = makeSnapshot();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_full_state") return Promise.resolve(snap);
      if (cmd === "validate_regex")
        return Promise.resolve({ valid: false, error: "Ошибка синтаксиса regex" });
      if (cmd === "set_panic_hotkey")
        return Promise.resolve({
          accelerator: "Ctrl+Alt+P",
          registered: true,
          error: null,
        });
      return Promise.resolve(null);
    });

    render(<App />);
    await screen.findByText(/Гигиена и конфиденциальность/i);

    fireEvent.click(screen.getByRole("button", { name: /^Настройки$/i }));

    fireEvent.change(
      await screen.findByPlaceholderText(/Имя \(напр\. CORP_KEY\)/i),
      {
        target: { value: "BAD_RULE" },
      },
    );
    fireEvent.change(screen.getByPlaceholderText(/Regex/i), {
      target: { value: "[unclosed" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Добавить$/i }));
    expect(await screen.findByText("Ошибка синтаксиса regex")).toBeInTheDocument();

    // Рекордер хоткея.
    const recorderBtn = screen.getByRole("button", { name: /Ctrl\+Shift\+X/i });
    fireEvent.click(recorderBtn);
    fireEvent.keyDown(window, {
      code: "KeyP",
      ctrlKey: true,
      altKey: true,
      shiftKey: false,
    });
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("set_panic_hotkey", {
        accelerator: "Ctrl+Alt+P",
      });
    });
  });

  it("supports interactive shield hover, clipboard clear, snooze slider and panic branch", async () => {
    const snap = makeSnapshot();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_full_state") return Promise.resolve(snap);
      return Promise.resolve(null);
    });

    render(<App />);

    const shieldBtn = await screen.findByRole("button", {
      name: /Очистить буфер/i,
    });
    fireEvent.pointerEnter(shieldBtn);
    expect(await within(shieldBtn).findByText(/Очистить/i)).toBeInTheDocument();
    expect(within(shieldBtn).getByText(/буфер/i)).toBeInTheDocument();

    fireEvent.click(shieldBtn);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("clear_clipboard");
    });

    const slider = screen.getByLabelText(/Время паузы в минутах/i);
    fireEvent.change(slider, { target: { value: "25" } });
    fireEvent.click(screen.getByRole("button", { name: /Пауза/i }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("snooze", { minutes: 25 });
    });

    const urlSwitch = screen.getByRole("switch", {
      name: /Очистка ссылок/i,
    });
    expect(urlSwitch).toHaveAttribute("data-liquid", "card");

    const heroEl = document.querySelector("[data-liquid='hero']");
    expect(heroEl).not.toBeNull();
    expect(heroEl).toHaveClass("gc-liquid");

    const sidebarEl = document.querySelector("[data-liquid='section']");
    expect(sidebarEl).not.toBeNull();
    expect(sidebarEl).toHaveClass("gc-liquid");

    const panicBtn = screen.getByRole("button", { name: /Полная зачистка/i });
    expect(panicBtn).toHaveAttribute("data-liquid", "btn");
    fireEvent.click(panicBtn);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("panic");
    });
  });

  it("allows switching log animations and configuring cursor proximity settings", async () => {
    const snap = makeSnapshot();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_full_state") return Promise.resolve(snap);
      return Promise.resolve(null);
    });

    render(<App />);
    await screen.findByText(/Гигиена и конфиденциальность/i);

    // Вкладка Журнал: переключение анимации строк.
    fireEvent.click(screen.getByRole("button", { name: /^Журнал/i }));
    expect(
      await screen.findByRole("button", { name: "Слева направо" }),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Выезд слева" }));
    expect(useUiPrefsStore.getState().logAnimation).toBe("slide_left");
    const rowText = await screen.findByText("URL_CLEANED");
    expect(rowText.closest(".gc-log-row")).toHaveClass(
      "gc-log-anim-slide-left",
    );

    // Вкладка Настройки: детальные параметры курсора, фона и стекла.
    fireEvent.click(screen.getByRole("button", { name: /^Настройки$/i }));
    expect(useUiPrefsStore.getState().auroraAnimated).toBe(false);
    expect(useUiPrefsStore.getState().glassBlurEnabled).toBe(false);

    const auroraSwitch = await screen.findByRole("switch", {
      name: /Живой фон/i,
    });
    fireEvent.click(auroraSwitch);
    expect(useUiPrefsStore.getState().auroraAnimated).toBe(true);

    const blurSwitch = screen.getByRole("switch", {
      name: /Размытие матового стекла/i,
    });
    fireEvent.click(blurSwitch);
    expect(useUiPrefsStore.getState().glassBlurEnabled).toBe(true);

    const proximitySwitch = screen.getByRole("switch", {
      name: /Реакция на подлёте/i,
    });
    fireEvent.click(proximitySwitch);
    expect(useUiPrefsStore.getState().proximityEnabled).toBe(false);

    fireEvent.click(proximitySwitch);
    expect(useUiPrefsStore.getState().proximityEnabled).toBe(true);

    const radiusSlider = screen.getByLabelText(/Радиус подлёта курсора/i);
    fireEvent.change(radiusSlider, { target: { value: "240" } });
    expect(useUiPrefsStore.getState().proximityRadius).toBe(240);

    fireEvent.click(screen.getByRole("button", { name: "Строгий" }));
    expect(useUiPrefsStore.getState().proximityEnabled).toBe(false);
    expect(useUiPrefsStore.getState().liquidIntensity).toBe(70);

    fireEvent.click(screen.getByRole("button", { name: "Эко" }));
    expect(useUiPrefsStore.getState().auroraAnimated).toBe(false);
    expect(useUiPrefsStore.getState().glassBlurEnabled).toBe(false);
    expect(useUiPrefsStore.getState().liquidEnabled).toBe(false);
    expect(useUiPrefsStore.getState().cursorGlowEnabled).toBe(false);
    expect(useUiPrefsStore.getState().logAnimation).toBe("none");

    fireEvent.click(screen.getByRole("button", { name: "Сбросить" }));
    expect(useUiPrefsStore.getState().auroraAnimated).toBe(false);
    expect(useUiPrefsStore.getState().glassBlurEnabled).toBe(false);
    expect(useUiPrefsStore.getState().proximityEnabled).toBe(true);
    expect(useUiPrefsStore.getState().proximityRadius).toBe(160);
  });

  it("preserves live clipper alerts and events arriving while hydrate is pending", async () => {
    const handlers: Record<string, (e: { payload: unknown }) => void> = {};
    listenMock.mockImplementation(
      async (name: string, cb: (e: { payload: unknown }) => void) => {
        handlers[name] = cb;
        return () => {};
      },
    );

    let resolveGetFullState!: (value: FullStateSnapshot) => void;
    const staleSnap = makeSnapshot({
      activeAlert: null,
      recentEvents: [
        {
          id: 1,
          timestamp: "2026-11-28 21:00:00",
          eventType: "URL_CLEANED",
          category: "clean",
          appName: "chrome.exe",
          safeData: "[текст, 34 симв.]",
          details: "Старое событие",
        },
      ],
    });

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_full_state") {
        return new Promise<FullStateSnapshot>((resolve) => {
          resolveGetFullState = resolve;
        });
      }
      return Promise.resolve(null);
    });

    await useShieldStore.getState().initSubscriptions();
    const hydratePromise = useShieldStore.getState().hydrate();

    // Во время ожидания ответа get_full_state приходят живые события.
    handlers["clipper-alert"]?.({
      payload: {
        kind: "eth",
        kindLabel: "Ethereum / EVM",
        originalMasked: "0xaa•••aa",
        spoofedMasked: "0xcc•••cc",
        ownerSummary: "evil.exe (PID 999)",
        ownerExe: "evil.exe",
        ownerPid: 999,
        ownerPath: "C:\\Temp\\evil.exe",
        reasons: ["Фоновый владелец"],
        canRestore: true,
        persistentDetected: false,
        timestamp: "21:10:00",
      },
    });
    handlers["event-added"]?.({
      payload: {
        id: 2,
        timestamp: "2026-11-28 21:10:00",
        eventType: "CLIPPER_BLOCKED",
        category: "clipper",
        appName: "evil.exe",
        safeData: "0xaa•••aa -> 0xcc•••cc [Ethereum / EVM]",
        details: "Живое событие перехвата",
      },
    });

    resolveGetFullState(staleSnap);
    await hydratePromise;

    const state = useShieldStore.getState();
    expect(state.activeAlert?.spoofedMasked).toBe("0xcc•••cc");
    expect(state.events.map((e) => e.id)).toEqual([2, 1]);
  });

  it("shows panic completion only when backend wipe succeeds and surfaces Win+V failures", async () => {
    const snap = makeSnapshot();
    let shouldFail = true;
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_full_state") return Promise.resolve(snap);
      if (cmd === "panic") {
        return shouldFail
          ? Promise.reject(new Error("Ошибка очистки истории Win+V"))
          : Promise.resolve(null);
      }
      return Promise.resolve(null);
    });

    render(<App />);
    const panicBtn = await screen.findByRole("button", {
      name: /Полная зачистка/i,
    });

    fireEvent.click(panicBtn);
    expect(
      await screen.findByText(/Ошибка очистки истории Win\+V/i),
    ).toBeInTheDocument();
    expect(screen.queryByText("Зачищено")).not.toBeInTheDocument();

    shouldFail = false;
    fireEvent.click(panicBtn);
    expect(await within(panicBtn).findByText("Зачищено")).toBeInTheDocument();
  });
});
