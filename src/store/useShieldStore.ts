import { create } from "zustand";
import { api, subscribeShieldEvents } from "../lib/tauri";
import type {
  AppPolicy,
  AuditUiEvent,
  CustomRule,
  HotkeyStatusDto,
  NavTabId,
  OptionKey,
  ProtectionDto,
  ShieldSettings,
  StorageInfoDto,
  SubstitutionAlert,
} from "../lib/types";

interface ShieldStore {
  initialized: boolean;
  loading: boolean;
  activeTab: NavTabId;
  journalFilterProcess: string;
  version: string;
  config: ShieldSettings | null;
  storage: StorageInfoDto | null;
  protection: ProtectionDto;
  activeAlert: SubstitutionAlert | null;
  events: AuditUiEvent[];
  hotkey: HotkeyStatusDto;
  autostart: boolean;
  errorBanner: string | null;

  setActiveTab: (tab: NavTabId) => void;
  openJournalForProcess: (exe: string) => void;
  setJournalFilterProcess: (exe: string) => void;
  clearError: () => void;
  clearUiEvents: () => void;

  hydrate: () => Promise<void>;
  initSubscriptions: () => Promise<() => void>;
  toggleOption: (key: OptionKey) => Promise<void>;
  setTimerSeconds: (seconds: number) => Promise<void>;
  clearClipboard: () => Promise<void>;
  panic: () => Promise<void>;
  snooze: (minutes: number) => Promise<void>;
  resumeProtection: () => Promise<void>;
  restoreClipperOriginal: () => Promise<void>;
  dismissClipperAlert: () => Promise<void>;
  upsertAppPolicy: (policy: AppPolicy) => Promise<void>;
  removeAppPolicy: (exe: string) => Promise<void>;
  upsertCustomRule: (rule: CustomRule) => Promise<void>;
  removeCustomRule: (id: string) => Promise<void>;
  setPanicHotkey: (accelerator: string) => Promise<HotkeyStatusDto>;
  setAutostart: (enabled: boolean) => Promise<void>;
}

const DEFAULT_PROTECTION: ProtectionDto = {
  snoozed: false,
  snoozeUntilMs: null,
  snoozeRemainingSec: 0,
  timerArmed: false,
  timerRemainingSec: 0,
  timerTotalSec: 0,
};

const DEFAULT_HOTKEY: HotkeyStatusDto = {
  accelerator: "Ctrl+Shift+X",
  registered: true,
  error: null,
};

let liveAlertSeq = 0;
let liveProtectionSeq = 0;
let liveConfigSeq = 0;
let clearEventsSeq = 0;

function mergeEventsById(
  liveEvents: AuditUiEvent[],
  snapEvents: AuditUiEvent[],
): AuditUiEvent[] {
  const byId = new Map<number, AuditUiEvent>();
  for (const evt of snapEvents) {
    byId.set(evt.id, evt);
  }
  for (const evt of liveEvents) {
    byId.set(evt.id, evt);
  }
  return Array.from(byId.values())
    .sort((a, b) => b.id - a.id)
    .slice(0, 500);
}

export const useShieldStore = create<ShieldStore>((set, get) => ({
  initialized: false,
  loading: false,
  activeTab: "shield",
  journalFilterProcess: "",
  version: "1.0.0",
  config: null,
  storage: null,
  protection: DEFAULT_PROTECTION,
  activeAlert: null,
  events: [],
  hotkey: DEFAULT_HOTKEY,
  autostart: false,
  errorBanner: null,

  setActiveTab: (tab) => set({ activeTab: tab }),
  openJournalForProcess: (exe) =>
    set({ activeTab: "journal", journalFilterProcess: exe }),
  setJournalFilterProcess: (exe) => set({ journalFilterProcess: exe }),
  clearError: () => set({ errorBanner: null }),
  clearUiEvents: () => {
    clearEventsSeq += 1;
    set({ events: [] });
  },

  hydrate: async () => {
    set({ loading: true });
    let lastErr: unknown = null;
    for (let attempt = 0; attempt < 2; attempt++) {
      const alertSeqBefore = liveAlertSeq;
      const protectionSeqBefore = liveProtectionSeq;
      const configSeqBefore = liveConfigSeq;
      const clearSeqBefore = clearEventsSeq;
      try {
        const snap = await api.getFullState();
        set((state) => ({
          initialized: true,
          loading: false,
          version: snap.version,
          config:
            configSeqBefore !== liveConfigSeq && state.config
              ? state.config
              : snap.config,
          storage: snap.storage,
          protection:
            protectionSeqBefore !== liveProtectionSeq
              ? state.protection
              : snap.protection,
          activeAlert:
            alertSeqBefore !== liveAlertSeq
              ? state.activeAlert
              : snap.activeAlert,
          events:
            clearSeqBefore !== clearEventsSeq
              ? state.events
              : mergeEventsById(state.events, snap.recentEvents),
          hotkey:
            configSeqBefore !== liveConfigSeq ? state.hotkey : snap.hotkey,
          autostart:
            configSeqBefore !== liveConfigSeq ? state.autostart : snap.autostart,
          errorBanner: null,
        }));
        return;
      } catch (err) {
        lastErr = err;
        if (attempt === 0) {
          await new Promise((resolve) => setTimeout(resolve, 250));
        }
      }
    }
    set({
      initialized: false,
      loading: false,
      errorBanner: `Не удалось загрузить состояние ядра: ${String(lastErr)}`,
    });
  },

  initSubscriptions: async () => {
    return subscribeShieldEvents({
      onStateChanged: (payload) => {
        liveAlertSeq += 1;
        liveProtectionSeq += 1;
        liveConfigSeq += 1;
        set({
          config: payload.config,
          protection: payload.protection,
          activeAlert: payload.activeAlert,
          hotkey: payload.hotkey,
          autostart: payload.autostart,
        });
      },
      onEventAdded: (evt) =>
        set((state) => {
          if (state.events.some((item) => item.id === evt.id)) {
            return state;
          }
          return {
            events: [evt, ...state.events].slice(0, 500),
          };
        }),
      onTimerTick: (tick) => {
        liveProtectionSeq += 1;
        set((state) => ({
          protection: {
            ...state.protection,
            snoozed: tick.snoozed,
            snoozeRemainingSec: tick.snoozeRemainingSec,
            timerArmed: tick.timerArmed,
            timerRemainingSec: tick.timerRemainingSec,
            timerTotalSec: tick.timerTotalSec,
          },
        }));
      },
      onClipperAlert: (alert) => {
        liveAlertSeq += 1;
        set({ activeAlert: alert });
      },
    });
  },

  toggleOption: async (key) => {
    try {
      await api.toggleOption(key);
    } catch (err) {
      set({ errorBanner: String(err) });
    }
  },

  setTimerSeconds: async (seconds) => {
    try {
      await api.setTimerSeconds(seconds);
      set({ errorBanner: null });
    } catch (err) {
      set({ errorBanner: String(err) });
      throw err;
    }
  },

  clearClipboard: async () => {
    try {
      await api.clearClipboard();
      set({ errorBanner: null });
    } catch (err) {
      set({ errorBanner: String(err) });
      throw err;
    }
  },

  panic: async () => {
    try {
      await api.panic();
      liveAlertSeq += 1;
      set({ activeAlert: null, errorBanner: null });
    } catch (err) {
      set({ errorBanner: String(err) });
      throw err;
    }
  },

  snooze: async (minutes) => {
    await api.snooze(minutes);
  },

  resumeProtection: async () => {
    await api.resumeProtection();
  },

  restoreClipperOriginal: async () => {
    try {
      await api.restoreClipperOriginal();
      liveAlertSeq += 1;
      set({ activeAlert: null, errorBanner: null });
    } catch (err) {
      set({ errorBanner: String(err) });
    }
  },

  dismissClipperAlert: async () => {
    await api.dismissClipperAlert();
    liveAlertSeq += 1;
    set({ activeAlert: null });
  },

  upsertAppPolicy: async (policy) => {
    try {
      await api.upsertAppPolicy(policy);
      await get().hydrate();
    } catch (err) {
      set({ errorBanner: String(err) });
      throw err;
    }
  },

  removeAppPolicy: async (exe) => {
    await api.removeAppPolicy(exe);
    await get().hydrate();
  },

  upsertCustomRule: async (rule) => {
    try {
      await api.upsertCustomRule(rule);
      await get().hydrate();
    } catch (err) {
      set({ errorBanner: String(err) });
      throw err;
    }
  },

  removeCustomRule: async (id) => {
    await api.removeCustomRule(id);
    await get().hydrate();
  },

  setPanicHotkey: async (accelerator) => {
    const status = await api.setPanicHotkey(accelerator);
    set({ hotkey: status });
    return status;
  },

  setAutostart: async (enabled) => {
    try {
      const next = await api.setAutostart(enabled);
      set({ autostart: next, errorBanner: null });
    } catch (err) {
      set({ errorBanner: String(err) });
    }
  },
}));
