# 👻 GhostClip Shield v1.0 (Rust + Tauri v2)

[![CI](https://github.com/kdkdamls4-boop/GhostClip/actions/workflows/ci.yml/badge.svg)](https://github.com/kdkdamls4-boop/GhostClip/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/kdkdamls4-boop/GhostClip)](https://github.com/kdkdamls4-boop/GhostClip/releases/latest)
![Rust](https://img.shields.io/badge/Rust-stable-orange?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-v2-24C8D8?logo=tauri&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?logo=windows&logoColor=white)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

> **Персональный защитник буфера обмена для Windows 10/11 (`v1.0.0`):** полностью событийное Win32/WinRT-ядро на Rust (`WM_CLIPBOARDUPDATE`, 0% polling), современный интерфейс на React + TypeScript + Motion с выгрузкой WebView2 при сворачивании в трей (~5–10 МБ в фоне), перехват крипто-клипперов **Anti-Clipper**, O(n) детектор секретов и двойная поставка (NSIS + Portable).

![Превью интерфейса GhostClip Shield](assets/preview.svg)

---

## ⬇️ Скачать готовый релиз

👉 **[Скачать последний релиз (`GhostClip_*_x64-setup.exe`, `GhostClip-Portable-x64.zip`, `GhostClip.exe`)](https://github.com/kdkdamls4-boop/GhostClip/releases/latest)**

После скачивания проверьте SHA-256 по `SHA256SUMS.txt` в PowerShell:

```powershell
Get-FileHash .\GhostClip.exe -Algorithm SHA256
```

> **Примечание о Windows SmartScreen и системных требованиях:**  
> Для GUI требуется Microsoft Edge WebView2 Runtime (предустановлен в Windows 11 и актуальной Windows 10). Проект не имеет платной EV-подписи кода — подробности проверки хэшей и модели угроз см. в [SECURITY.md](SECURITY.md).

### Варианты поставки и хранения данных

- **Установленный режим (NSIS `currentUser`):** установка без прав администратора (UAC). Настройки `ghostclip_settings.json` и журнал `clipboard_access.log` хранятся в `%LOCALAPPDATA%\GhostClip`.
- **Portable-режим (`GhostClip-Portable-x64.zip`):** при наличии файла-маркера `portable.flag` рядом с `GhostClip.exe` конфигурация, лог и `webview_data/` хранятся исключительно в каталоге рядом с `.exe`.
- **Тихий запуск в трей:** флаг `--minimized` (используется автозапуском с Windows) запускает только Rust-ядро и иконку трея без создания окна WebView2.

---

## ✨ Ключевые возможности `v1.0.0`

| Модуль | Что реализовано | Расположение |
|---|---|---|
| ⚡ **Событийный Win32/WinRT-монитор** | Скрытое top-level окно с `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`), `WTSRegisterSessionNotification` (`Win+L`), `WM_POWERBROADCAST` (сон) и выделенный STA-воркер WinRT `Clipboard::ClearHistory()` без `powershell.exe` | `src-tauri/src/platform/` |
| 🛡️ **Anti-Clipper (без ложных срабатываний)** | Защита BTC (Base58Check, Bech32/Bech32m), ETH/EVM, TRON (`0x41`), SOL и карт (IIN + Луна). Реагирует при `OpenClipboard(NULL)`, чужом фоновом владельце или подмене `< 1200 мс` в том же окне; однократный возврат оригинала из `Zeroizing<String>` и защита от петли `1500 мс` | `src-tauri/src/core/anti_clipper.rs`, `wallets.rs` |
| 🔍 **Детектор секретов O(n)** | 19+ встроенных паттернов (`regex` без возвратов), Discord-токены/вебхуки, `.env`-секреты с отсечкой плейсхолдеров, сид-фразы BIP-39 (12/15/18/21/24), карты по IIN + Луну, высокоэнтропийные пароли и до 50 пользовательских regex-правил | `src-tauri/src/core/detector/` |
| 🧹 **Санитаризация URL и Zero-Width** | Удаление ~30 трекинг-параметров (`utm_*`, `hsa_*`, `fbclid`, `gclid`, `yclid`, `si` и др.) и 12 скрытых символов с сохранением форматированного текста (`HTML Format` / RTF) | `src-tauri/src/core/cleaner.rs` |
| 🧩 **Политики приложений** | Индивидуальные правила по `.exe` (`Наследовать / Вкл / Выкл` для URL и Anti-Clipper, свой таймер секрета или полное игнорирование), стартовые шаблоны для менеджеров паролей и выбор запущенных процессов | `src-tauri/src/core/policies.rs` |
| ⏸️ **Snooze и глобальный хоткей** | Пауза авто-реакций (`5` / `15` мин) с сохранением ручной паники, уже взведённого таймера и зачистки при `Win+L`/сне; интерактивный рекордер глобального хоткея с автооткатом при конфликте | `src-tauri/src/core/protection.rs`, `app/hotkey.rs` |
| 🖥️ **Окно WebView2 + выгрузка в трее** | 5 вкладок («Щит», «Журнал», «Политики», «Настройки», «Песочница»), кастомный TitleBar, уничтожение окна через `window.destroy()` при уходе в трей (`~5–10 МБ` RAM в фоне) и синхронизация через `get_full_state` | `src/` |

---

## 🛠️ Сборка и тестирование из исходников

Требования: **Rust stable**, **Node.js 22+**, **Visual Studio 2022 Build Tools (MSVC C++)** и **WebView2 Runtime**.

```powershell
# 1. Установка зависимостей и сборка фронтенда (нужно до cargo-команд из-за tauri::generate_context!)
npm ci
npm run build

# 2. Проверки фронтенда
npm run lint
npx tsc --noEmit
npm run test

# 3. Проверки и тесты Rust (юнит + Win32 интеграционные тесты)
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# 4. Запуск в режиме разработки или релизная сборка (GhostClip.exe + NSIS)
npm run tauri dev
npm run tauri build
```

> **Примечание о legacy-версии на Python:** консольная Python-реализация `v0.3.0` сохранена в git-тегах `v0.3.0` и `v0.3.0-python`.

---

## 📄 Архитектура и документы

- Спецификация `v1.0`: [`docs/specs/2026-11-28-ghostclip-rust-tauri-design.md`](docs/specs/2026-11-28-ghostclip-rust-tauri-design.md)
- Политика безопасности: [`SECURITY.md`](SECURITY.md)
- История изменений: [`CHANGELOG.md`](CHANGELOG.md)
- Лицензия: [`LICENSE`](LICENSE) (MIT)
