import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AppPolicy,
  AuditUiEvent,
  CustomRule,
  FullStateSnapshot,
  HotkeyStatusDto,
  OptionKey,
  RegexValidationResult,
  RunningProcessInfo,
  SandboxRunResult,
  SandboxScenario,
  StateChangedEvent,
  SubstitutionAlert,
  TimerTickEvent,
} from "./types";

export const api = {
  getFullState: () => invoke<FullStateSnapshot>("get_full_state"),
  toggleOption: (key: OptionKey) => invoke<boolean>("toggle_option", { key }),
  setTimerSeconds: (seconds: number) =>
    invoke<number>("set_timer_seconds", { seconds }),
  clearClipboard: () => invoke<void>("clear_clipboard"),
  panic: () => invoke<void>("panic"),
  snooze: (minutes: number) => invoke<void>("snooze", { minutes }),
  resumeProtection: () => invoke<void>("resume_protection"),
  restoreClipperOriginal: () => invoke<void>("restore_clipper_original"),
  dismissClipperAlert: () => invoke<void>("dismiss_clipper_alert"),
  listRunningProcesses: () =>
    invoke<RunningProcessInfo[]>("list_running_processes"),
  upsertAppPolicy: (policy: AppPolicy) =>
    invoke<void>("upsert_app_policy", { policy }),
  removeAppPolicy: (exe: string) =>
    invoke<boolean>("remove_app_policy", { exe }),
  validateRegex: (pattern: string) =>
    invoke<RegexValidationResult>("validate_regex", { pattern }),
  upsertCustomRule: (rule: CustomRule) =>
    invoke<void>("upsert_custom_rule", { rule }),
  removeCustomRule: (id: string) =>
    invoke<boolean>("remove_custom_rule", { id }),
  setPanicHotkey: (accelerator: string) =>
    invoke<HotkeyStatusDto>("set_panic_hotkey", { accelerator }),
  setAutostart: (enabled: boolean) =>
    invoke<boolean>("set_autostart", { enabled }),
  openDataFolder: () => invoke<void>("open_data_folder"),
  openLogFile: () => invoke<void>("open_log_file"),
  minimizeToTray: () => invoke<void>("minimize_to_tray"),
  quitApp: () => invoke<void>("quit_app"),
  sandboxRun: (scenario: SandboxScenario) =>
    invoke<SandboxRunResult>("sandbox_run", { scenario }),
  sandboxSimulateClipper: () => invoke<void>("sandbox_simulate_clipper"),
};

export const windowControls = {
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  isMaximized: () => getCurrentWindow().isMaximized(),
};

export async function subscribeShieldEvents(handlers: {
  onStateChanged: (payload: StateChangedEvent) => void;
  onEventAdded: (payload: AuditUiEvent) => void;
  onTimerTick: (payload: TimerTickEvent) => void;
  onClipperAlert: (payload: SubstitutionAlert) => void;
}): Promise<UnlistenFn> {
  const unlisteners = await Promise.all([
    listen<StateChangedEvent>("state-changed", (e) =>
      handlers.onStateChanged(e.payload),
    ),
    listen<AuditUiEvent>("event-added", (e) => handlers.onEventAdded(e.payload)),
    listen<TimerTickEvent>("timer-tick", (e) => handlers.onTimerTick(e.payload)),
    listen<SubstitutionAlert>("clipper-alert", (e) =>
      handlers.onClipperAlert(e.payload),
    ),
  ]);

  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}
