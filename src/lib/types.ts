export type StorageMode = "installed" | "portable";

export type TriState = "inherit" | "enabled" | "disabled";

export type TimerPolicy =
  | { mode: "inherit" }
  | { mode: "disabled" }
  | { mode: "custom"; seconds: number };

export interface AppPolicy {
  exe: string;
  ignore: boolean;
  cleanUrls: TriState;
  antiClipper: TriState;
  secretTimer: TimerPolicy;
}

export interface CustomRule {
  id: string;
  name: string;
  pattern: string;
  enabled: boolean;
}

export type OptionKey =
  | "clean_urls"
  | "clean_zero_width"
  | "detect_secrets"
  | "auto_shred_timer"
  | "shred_win_v"
  | "anti_clipper"
  | "wipe_on_lock_sleep"
  | "audit_logging"
  | "open_window_on_clipper_alert";

export interface ShieldSettings {
  schemaVersion: number;
  cleanUrls: boolean;
  cleanZeroWidth: boolean;
  detectSecrets: boolean;
  autoShredTimer: boolean;
  shredWinV: boolean;
  antiClipper: boolean;
  wipeOnLockSleep: boolean;
  auditLogging: boolean;
  openWindowOnClipperAlert: boolean;
  timerSeconds: number;
  panicHotkey: string;
  appPolicies: AppPolicy[];
  customRules: CustomRule[];
}

export type WalletKind =
  | "btcLegacy"
  | "btcSegwit"
  | "eth"
  | "tron"
  | "solana"
  | "creditCard";

export interface SubstitutionAlert {
  kind: WalletKind;
  kindLabel: string;
  originalMasked: string;
  spoofedMasked: string;
  ownerSummary: string;
  ownerExe: string | null;
  ownerPid: number | null;
  ownerPath: string | null;
  reasons: string[];
  canRestore: boolean;
  persistentDetected: boolean;
  timestamp: string;
}

export type EventCategory = "clipper" | "secret" | "clean" | "system";

export interface AuditUiEvent {
  id: number;
  timestamp: string;
  eventType: string;
  category: EventCategory;
  appName: string;
  safeData: string;
  details: string;
}

export interface StorageInfoDto {
  mode: StorageMode;
  dataDir: string;
  settingsPath: string;
  logPath: string;
}

export interface ProtectionDto {
  snoozed: boolean;
  snoozeUntilMs: number | null;
  snoozeRemainingSec: number;
  timerArmed: boolean;
  timerRemainingSec: number;
  timerTotalSec: number;
}

export interface HotkeyStatusDto {
  accelerator: string;
  registered: boolean;
  error: string | null;
}

export interface FullStateSnapshot {
  version: string;
  config: ShieldSettings;
  storage: StorageInfoDto;
  protection: ProtectionDto;
  activeAlert: SubstitutionAlert | null;
  recentEvents: AuditUiEvent[];
  hotkey: HotkeyStatusDto;
  autostart: boolean;
}

export interface TimerTickEvent {
  snoozed: boolean;
  snoozeRemainingSec: number;
  timerArmed: boolean;
  timerRemainingSec: number;
  timerTotalSec: number;
}

export interface StateChangedEvent {
  config: ShieldSettings;
  protection: ProtectionDto;
  activeAlert: SubstitutionAlert | null;
  hotkey: HotkeyStatusDto;
  autostart: boolean;
}

export interface RunningProcessInfo {
  exe: string;
  pid: number;
}

export interface RegexValidationResult {
  valid: boolean;
  error: string | null;
}

export type SandboxScenario =
  | "dirty_url"
  | "zero_width"
  | "synthetic_secret"
  | "card_and_seed"
  | "bip39_seed";

export interface SandboxRunResult {
  title: string;
  details: string;
  cleanedOrDetected: string;
}

export type NavTabId = "shield" | "journal" | "policies" | "settings" | "sandbox";
