import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { useEffect } from "react";
import { ClipperAlertBanner } from "./components/ClipperAlertBanner";
import { CursorAura } from "./components/CursorAura";
import { LiquidHover } from "./components/LiquidHover";
import { Sidebar } from "./components/Sidebar";
import { TitleBar } from "./components/TitleBar";
import { GC_EASE_OUT_EXPO } from "./lib/motion";
import { useShieldStore } from "./store/useShieldStore";
import { useUiPrefsStore } from "./store/useUiPrefsStore";
import { JournalTab } from "./tabs/JournalTab";
import { PoliciesTab } from "./tabs/PoliciesTab";
import { SandboxTab } from "./tabs/SandboxTab";
import { SettingsTab } from "./tabs/SettingsTab";
import { ShieldTab } from "./tabs/ShieldTab";

export default function App() {
  const {
    initialized,
    activeTab,
    journalFilterProcess,
    version,
    config,
    storage,
    protection,
    activeAlert,
    events,
    hotkey,
    autostart,
    errorBanner,
    setActiveTab,
    openJournalForProcess,
    setJournalFilterProcess,
    clearError,
    clearUiEvents,
    hydrate,
    initSubscriptions,
    toggleOption,
    setTimerSeconds,
    clearClipboard,
    panic,
    snooze,
    resumeProtection,
    restoreClipperOriginal,
    dismissClipperAlert,
    upsertAppPolicy,
    removeAppPolicy,
    upsertCustomRule,
    removeCustomRule,
    setPanicHotkey,
    setAutostart,
  } = useShieldStore();

  const auroraAnimated = useUiPrefsStore((s) => s.auroraAnimated);
  const glassBlurEnabled = useUiPrefsStore((s) => s.glassBlurEnabled);

  useEffect(() => {
    let cancelled = false;
    void hydrate();
    let cleanup: (() => void) | undefined;
    void initSubscriptions().then((unlisten) => {
      if (cancelled) {
        unlisten();
      } else {
        cleanup = unlisten;
      }
    });
    return () => {
      cancelled = true;
      if (cleanup) cleanup();
    };
  }, [hydrate, initSubscriptions]);

  useEffect(() => {
    const syncVisibility = () => {
      const paused = document.hidden || !document.hasFocus();
      document.documentElement.classList.toggle("gc-window-hidden", paused);
    };
    syncVisibility();
    document.addEventListener("visibilitychange", syncVisibility);
    window.addEventListener("blur", syncVisibility);
    window.addEventListener("focus", syncVisibility);
    return () => {
      document.removeEventListener("visibilitychange", syncVisibility);
      window.removeEventListener("blur", syncVisibility);
      window.removeEventListener("focus", syncVisibility);
      document.documentElement.classList.remove("gc-window-hidden");
    };
  }, []);

  return (
    <MotionConfig reducedMotion="never">
      <div
        className={`relative h-screen w-screen flex flex-col bg-[#050608] text-[#F1F5F9] overflow-hidden ${
          activeAlert !== null ? "gc-aurora-alert" : ""
        } ${auroraAnimated ? "gc-aurora-live" : ""} ${
          glassBlurEnabled ? "" : "gc-blur-off"
        }`}
      >
        {/* Живой переливающийся Aurora Mesh фон в духе Android-приложений Google + дрейф точек */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 overflow-hidden"
        >
          <div className="gc-aurora-blob gc-aurora-1" />
          <div className="gc-aurora-blob gc-aurora-2" />
          <div className="gc-aurora-blob gc-aurora-3" />
          <div className="gc-aurora-blob gc-aurora-4" />
          <div className="gc-dot-drift" />
        </div>

        <CursorAura alertMode={activeAlert !== null} />
        <LiquidHover />

        <TitleBar version={version} storageMode={storage?.mode} />

        {/* Верхняя плавающая стеклянная пилюля навигации */}
        <div className="relative z-20 px-5 pt-3 pb-1 flex justify-center shrink-0">
          <Sidebar
            activeTab={activeTab}
            onSelectTab={setActiveTab}
            protection={protection}
            activeAlert={activeAlert}
            eventsCount={events.length}
          />
        </div>

        <main className="relative z-10 flex-1 overflow-y-auto px-5 py-4">
          <div className="max-w-[980px] mx-auto">
            <AnimatePresence>
              {errorBanner && (
                <motion.div
                  key="error-banner"
                  initial={{ opacity: 0, y: -8 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -8 }}
                  transition={{ duration: 0.16, ease: GC_EASE_OUT_EXPO }}
                  className="mb-4 rounded-2xl border border-[#F59E0B]/40 bg-[#1B140A]/85 backdrop-blur-md px-4 py-2.5 flex items-center justify-between gap-3 text-xs text-[#FCD34D]"
                >
                  <span>{errorBanner}</span>
                  <button
                    type="button"
                    onClick={clearError}
                    className="text-[#FCD34D] hover:text-white hover:underline cursor-pointer shrink-0"
                  >
                    Скрыть
                  </button>
                </motion.div>
              )}
            </AnimatePresence>

            <ClipperAlertBanner
              alert={activeAlert}
              onRestore={() => void restoreClipperOriginal()}
              onDismiss={() => void dismissClipperAlert()}
              onInspectJournal={openJournalForProcess}
            />

            {!initialized || !config ? (
              <div className="h-64 flex flex-col items-center justify-center gap-3 text-xs text-[#94A3B8]">
                <span>Загрузка состояния GhostClip Shield...</span>
                {errorBanner && (
                  <button
                    type="button"
                    onClick={() => void hydrate()}
                    className="px-4 py-1.5 rounded-full text-xs font-semibold bg-white hover:bg-[#E2E8F0] text-[#050608] transition-colors cursor-pointer"
                  >
                    Повторить загрузку
                  </button>
                )}
              </div>
            ) : (
              <AnimatePresence mode="wait">
                <motion.div
                  key={activeTab}
                  initial={{ opacity: 0, y: 8 }}
                  animate={{
                    opacity: 1,
                    y: 0,
                    transition: { duration: 0.18, ease: GC_EASE_OUT_EXPO },
                  }}
                  exit={{
                    opacity: 0,
                    y: -4,
                    transition: { duration: 0.1 },
                  }}
                >
                  {activeTab === "shield" && (
                    <ShieldTab
                      config={config}
                      protection={protection}
                      activeAlert={activeAlert}
                      hotkey={hotkey}
                      events={events}
                      onToggleOption={(key) => void toggleOption(key)}
                      onClearClipboard={clearClipboard}
                      onPanic={panic}
                      onSnooze={(minutes) => void snooze(minutes)}
                      onResume={() => void resumeProtection()}
                      onOpenJournal={() => setActiveTab("journal")}
                    />
                  )}

                  {activeTab === "journal" && (
                    <JournalTab
                      events={events}
                      processFilter={journalFilterProcess}
                      onProcessFilterChange={setJournalFilterProcess}
                      onClearScreen={clearUiEvents}
                    />
                  )}

                  {activeTab === "policies" && (
                    <PoliciesTab
                      config={config}
                      onUpsertPolicy={upsertAppPolicy}
                      onRemovePolicy={removeAppPolicy}
                    />
                  )}

                  {activeTab === "settings" && (
                    <SettingsTab
                      version={version}
                      config={config}
                      storage={storage}
                      hotkey={hotkey}
                      autostart={autostart}
                      onSetTimerSeconds={setTimerSeconds}
                      onToggleOption={(key) => void toggleOption(key)}
                      onSetAutostart={setAutostart}
                      onSetPanicHotkey={setPanicHotkey}
                      onUpsertRule={upsertCustomRule}
                      onRemoveRule={removeCustomRule}
                    />
                  )}

                  {activeTab === "sandbox" && <SandboxTab />}
                </motion.div>
              </AnimatePresence>
            )}
          </div>
        </main>
      </div>
    </MotionConfig>
  );
}
