# План реализации GhostClip Shield v1.0.0 (Rust + Tauri v2 + React/TS)

**Спецификация:** `docs/specs/2026-11-28-ghostclip-rust-tauri-design.md`  
**Цель:** Переписать GhostClip Shield на Rust + Tauri v2 (React, TypeScript, Tailwind CSS v4, Motion, Lucide, Zustand) с событийным Win32/WinRT мониторингом, выгрузкой WebView2 в трее, Anti-Clipper, политиками приложений, расширенным O(n) детектором секретов, Snooze, настраиваемым хоткеем и двойной поставкой (Portable + NSIS).

## Этап 1: Синхронизация Git, копия спеки и фиксация плана
- `git pull --rebase origin main`, тег `v0.3.0-python` на `f322cd0`, проверка `v0.3.0` и сохранности `DEFENSE_QA.md`.
- Копия спецификации в `docs/specs/2026-11-28-ghostclip-rust-tauri-design.md`.

## Этап 2: Каркас Tauri v2 + React + TS + Vite + Tailwind v4
- `package.json`, `vite.config.ts`, `vitest.config.ts`, `tsconfig.json`, `tsconfig.node.json`, `eslint.config.js`, `index.html`, базовый `src/`.
- `src-tauri/Cargo.toml`, `build.rs`, `tauri.conf.json`, `capabilities/default.json`, генерация иконок из `assets/ghostclip.ico`.

## Этап 3: Чистое Rust-ядро (`src-tauri/src/core/`) и юнит-тесты
- `paths.rs`, `atomic_file.rs`, `settings.rs`, `policies.rs`, `cleaner.rs`, `detector/*`, `wallets.rs`, `anti_clipper.rs`, `audit.rs`, `protection.rs`, `events.rs`, `engine.rs`.

## Этап 4: Win32/WinRT-платформа и Tauri-оболочка (`platform/`, `app/`)
- `platform/clipboard.rs`, `process.rs`, `winrt_worker.rs`, `monitor.rs`.
- `app/window.rs`, `tray.rs`, `hotkey.rs`, `scheduler.rs`, `sandbox.rs`, `state.rs`, `commands.rs`, `lib.rs`, `main.rs`.
- Win32 интеграционные тесты (`src-tauri/tests/win32_clipboard_integration.rs`).

## Этап 5: Фронтенд React + TypeScript + Tailwind v4 + Motion + Vitest
- Дизайн-система, типы, store, TitleBar, Sidebar, ClipperAlertBanner, 5 вкладок, Vitest-тесты.

## Этап 6: Удаление legacy Python, обновление документации/CI и финальный QA
- Удаление устаревших Python-файлов (без `DEFENSE_QA.md` и `.venv/`), обновление `.gitignore`, `README.md`, `SECURITY.md`, `CHANGELOG.md`, `assets/preview.svg`, `ci.yml`, `release.yml`.
- Полная проверка линтов, тестов, `tauri build` (NSIS + Portable) и замера памяти в трее.
