# Vaelis — состояние проекта и подготовка к выпуску

Vaelis выделен в самостоятельный репозиторий с основной веткой `main`. Здесь собраны сведения о реализации, проверках и оставшейся подготовке к первому выпуску.

---

## 1. Структура репозитория

- `rust-core/` содержит ядро и MCP-сервер, `rust-ui/` — нативный настольный клиент.
- Инструкции по сборке находятся в [README.md](../README.md), упаковка Windows — в [packaging/rust-windows/](../packaging/rust-windows/README.md).

---

## 2. Утверждённые продуктовые решения владельца

- **Vaelis** выпускается под лицензией [GPL-3.0-only](../LICENSE). Бинарники проекта — `vaelis-core`, `vaelis-ui` и `vaelis-mcp`.
- Миграция старых баз и профилей ThroneNext/Nekoray доступна как опциональный односторонний импорт.
- В настройках оформления доступны пять встроенных студийных иконок. По умолчанию используется Möbius Vortex. Также доступны Obsidian Veil, Hidden Alcove, Titanium Shutter, Obsidian Weave и загрузка собственной иконки. [Витрина иконок](design/logo-concepts/vaelis-logo-showcase.png)
- Завершённые этапы выделения и задачи выпуска перечислены в [ROADMAP-STANDALONE.md](ROADMAP-STANDALONE.md).

---

## 3. Что полностью реализовано и проверено

### Ядро и MCP (`rust-core/`, 12 крейтов)
- 11 крейтов ядра: `vaelis-vault`, `vaelis-model`, `vaelis-routing`, `vaelis-config`, `vaelis-subscription`, `vaelis-net`, `vaelis-storage`, `vaelis-sys`, `vaelis-engine`, `vaelis-ipc` (71 команда v1), `vaelis-core` (`vaelis-core.exe` ~7.75 MiB).
- **12-й крейт — нативный stdio MCP-сервер `vaelis-mcp`** (`vaelis-mcp.exe`, `#![forbid(unsafe_code)]`, 0 новых внешних зависимостей):
  - MCP-клиент запускает сервер по требованию. Сервер ожидает запросов через stdio и использует JSON-RPC 2.0 (`2025-03-26` / `2024-11-05`).
  - **26 инструментов** (диагностика `status_get`/`diagnostics_snapshot`/`logs_tail`/`route_explain`/`traffic_stats`/`profile_test`/`config_validate`, управление группами/профилями/маршрутами/исключениями/настройками/бэкапами/подключением, управление темами и оформлением UI с автопроверкой контраста WCAG 2.1), **6 MCP Resources**, **3 MCP Prompts**, 3 режима доступа (`--mode read-only` / `themes` / `full`), многоуровневое редактирование секретов (пароли/ключи/UUID/OTP никогда не отдаются агенту).
  - Документация: [docs/mcp/README.md](mcp/README.md).
- **Функциональный паритет с legacy:** закрыты DNS/FakeIP + `geosite-*`, TUN IPv6, share-ссылки (VLESS Reality `spx`, WS `?ed=`, gRPC `mode`/`authority`, Hysteria2 `pinSHA256`, Clash YAML `smux`/скорости), заголовки подписок, Chrome Tab-Capture на Windows, `delete_group` контракт, мигратор legacy C++ БД (`migration.rs`), планировщик автообновлений и cross-group AutoSelector.
- **Безопасность ядра:** 11 из 12 крейтов с `#![forbid(unsafe_code)]`, в `vaelis-sys` — `unsafe_op_in_unsafe_fn = "deny"` и `undocumented_unsafe_blocks = "deny"`. Закрыты все **SEC-01..13** и все **XCORE-01..16** (включая длинные пути Windows `\\?\` + SQLite `win32-longpath`, handle-based DACL файлов и каталогов, `CREATE_SUSPENDED` + Job Object + `ResumeThread`, `GetBestInterfaceEx` IPv4/IPv6, chunked IPC read, zero-alloc `json_size`).
  - Отчёты: [docs/security/core-security-audit.md](security/core-security-audit.md), [docs/security/cross-review-core.md](security/cross-review-core.md), [docs/architecture/core-architecture.md](architecture/core-architecture.md).
- **Тесты ядра:**
  - На Windows с Rust 1.100.1 GNU прошли `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` и `cargo test --locked --workspace` (140 тестов, 20 помечены `ignored`).
  - Проверка IPC сверила обе JSON Schema, 71 команду и 7 примеров кадров.
  - С реальными `sing-box.exe`, `xray.exe` и `libcronet.dll` прошли все 7 тестов `live_engines.rs`. Проверены прокси и трафик, Xray-мост, маршруты и исключения, локальные SRS, цепочка из двух прокси, URL-пробы и AutoSelector, очистка Job Object и длинный путь к данным. После прогона процессов движков и ядра не осталось.
  - Замеры ресурсов ([docs/testing/live-engine-verification.md](testing/live-engine-verification.md)): `vaelis-core.exe` — `11.9–17.0 MiB` WS (`2.04 MiB` Private), `0.0%` CPU.
  - Пройдена кросс-проверка Linux `x86_64-unknown-linux-gnu` (`check` + `clippy -D warnings`).

### UI, темы, кастомизация и RU/EN (`rust-ui/`)
- **Единая зависимость `vaelis-ipc`:** переключена на `../rust-core/crates/vaelis-ipc`, копия `rust-ui/vendor/` полностью удалена. `#![forbid(unsafe_code)]`, **0 `unwrap()`/`expect()`/`panic!()`** вне тестов.
- **14 встроенных тем (WCAG 2.1 AA/AAA) + полная кастомизация + live hot-reload:**
  - `apple-light`, `apple-dark`, `midnight-oled`, `graphite`, `nord-frost`, `warm-paper`, `catppuccin-mocha`, `emerald-night`, `rose-pine`, `solarized-light`, `high-contrast-light`, `high-contrast-dark`, а также чисто монохромные **`obsidian-mono` («Обсидиан» — чистый чёрный OLED без цветных акцентов)** и **`alabaster-mono` («Алебастр»)**.
  - Кастомизация в `Настройки → Оформление`: сетка 5×3 с мини-превью тем, произвольный акцент `#RRGGBB`, плотность (`compact`/`standard`/`comfortable`), масштаб шрифта (`85–130%`), скругления (`sharp`/`apple`/`soft`), узкий сайдбар, вкл/выкл графика скорости, встроенный редактор кастомных тем (`themes/<id>.json`) с живым WCAG-индикатором и JSON импортом/экспортом.
  - **Live Hot-Reload (`ThemeWatcher`):** мгновенно применяет темы, созданные агентом через `vaelis-mcp`, когда окно видимо (в трее — **0 опросов, 0 ms CPU**).
  - **Секция `Настройки → MCP`:** 3-режимный выбор (`Только чтение` / `Диагностика и темы` / `Полный доступ`) и 1-кликовое копирование JSON-конфига.
  - Свежие превью: [obsidian-mono.png](design/preview/obsidian-mono.png), [appearance.png](design/preview/appearance.png), [mcp.png](design/preview/mcp.png), [midnight-oled.png](design/preview/midnight-oled.png), [nord-frost.png](design/preview/nord-frost.png), [warm-paper.png](design/preview/warm-paper.png).
- **Идиоматичный RU/EN:** естественный русский интерфейс с сохранением устоявшихся технических терминов (`VLESS`, `Reality`, `WireGuard`, `DNS`, `TUN`, `SNI`, `TLS`, `SRS`, `OTP`, `MCP` и т.д.).
- **Безопасность UI:** закрыты все **UI-SEC-01..11** и все **XUI-01..11** (`libc::O_NOFOLLOW`, ANSI/Bidi/zero-width spoofing, UTS #46 bypass, image bombs, ReDoS, per-group `MAX_PROFILES`, паритет `mock.rs`).
  - Отчёты: [docs/security/ui-security-audit.md](security/ui-security-audit.md), [docs/security/cross-review-ui-and-packaging.md](security/cross-review-ui-and-packaging.md).
- **Тесты и ресурсы UI:**
  - `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, **78 unit + 8 `adversarial_ui` = 86/86 PASS**, `live_core` **1/1 PASS**, `e2e_flows` **8/8 PASS** (включая `e2e_07` с живым `sing-box.exe` и `e2e_08` с живым `vaelis-mcp.exe` ↔ `rust-ui` ↔ `vaelis-core.exe`).
  - Производительность: фильтрация 10k логов ускорена в **27×** (`0.24 ms`), простой в трее — **0 ms CPU (`0%`)**, `~72–82 MiB` Working Set, `Tray restore passed`.

### Дистрибутив и CI
- **Windows-пакетирование:** [packaging/rust-windows/README.md](../packaging/rust-windows/README.md) — `build-portable.ps1` (проверен вживую с `vaelis-ui.exe` + `vaelis-core.exe` + `vaelis-mcp.exe` + `sing-box.exe`/`xray.exe`/`libcronet.dll` + `rules/*.srs` + `SHA256SUMS.txt`) и безопасный Inno Setup 6 `installer.iss` (path-scoped остановка процессов + обязательный `vaelis-core.exe recover`).
- CI для `main` проверяет Windows и Ubuntu (форматирование, Clippy, тесты, схемы IPC, `live_core`, `e2e_flows`). На Windows также выполняется smoke-проверка portable ZIP. [Rust CI](../.github/workflows/rust-ci.yml)

---

## 4. Подготовка к выпуску

1. Выполнить ручную проверку подключения на Windows с внешним VPN-сервером. Проверить системный прокси, TUN с UAC, системный DNS, переключение тем и вызов MCP.
2. Собрать релизный portable ZIP и установщик Windows с Inno Setup 6, затем опубликовать первый выпуск Vaelis.
