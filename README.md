<div align="center">

<img src="rust-ui/assets/vaelis.png" alt="Vaelis" width="128" height="128" />

# Vaelis

**Нативный открытый десктопный VPN-клиент на Rust на базе sing-box и Xray**
*Fast, quiet, zero-bloat desktop proxy & VPN client built from scratch in Rust*

[![Rust CI](https://github.com/guieDSM/Vaelis/actions/workflows/rust-ci.yml/badge.svg)](https://github.com/guieDSM/Vaelis/actions/workflows/rust-ci.yml)
[![Release](https://img.shields.io/github/v/release/guieDSM/Vaelis?include_prereleases&label=release&color=111827)](https://github.com/guieDSM/Vaelis/releases/latest)
[![License: GPL-3.0-only](https://img.shields.io/badge/license-GPL--3.0--only-0a796d.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-black.svg)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Windows%20x64%20%7C%20Linux%20x64-1f2937.svg)](https://github.com/guieDSM/Vaelis/releases)

[Скачать](#-скачать-и-установить) · [Возможности](#-ключевые-возможности) · [Интерфейс](#-интерфейс) · [MCP для AI-агентов](#-mcp-сервер-для-ai-агентов-vaelis-mcp) · [Сборка](#-сборка-из-исходников) · [Безопасность](#-безопасность)

</div>

---

## Скачать и установить

Перейдите на страницу **[последнего релиза Vaelis](https://github.com/guieDSM/Vaelis/releases/latest)**:

- **Windows x64 (установщик — рекомендуется):** `Vaelis-<version>-windows-x64-setup.exe`
  - Автоматически останавливает предыдущую копию, корректно восстанавливает сетевые параметры (`vaelis-core recover`), сохраняет профили в `%LOCALAPPDATA%\Vaelis` и создаёт ярлыки в меню «Пуск».
- **Windows x64 (портативный ZIP):** `Vaelis-<version>-windows-x64-portable.zip`
  - Распакуйте в любую папку и просто **откройте `vaelis-ui.exe` двойным кликом** — клиент сам найдёт соседние `vaelis-core.exe` и `engines/` (для полностью автономной папки данных рядом добавьте `--data-dir "%CD%\data"`).
- **Linux x64:** `Vaelis-<version>-linux-x64.tar.gz` (`vaelis-ui`, `vaelis-core`, `vaelis-mcp`).

> Все релизные артефакты сопровождаются файлами `.sha256` и общим `SHA256SUMS.txt`. Встроенный механизм обновлений в `Настройки → Общие` проверяет новые релизы на GitHub и перед установкой сверяет SHA-256 скачанного файла.

---

## Ключевые возможности

- **Архитектура на Rust с минимальным потреблением ресурсов:**
  - Чёткое разделение процессов: интерфейс (`vaelis-ui`), изолированный однопользовательский демон ядра (`vaelis-core`, ~12–17 МиБ WS, `0%` CPU в простое) и внешние движки **`sing-box`** + **`Xray`**.
  - При сворачивании в системный трей интерфейс полностью засыпает (`0 ms` CPU, ноль фоновых таймеров).
  - Надёжный контроль процессов через Windows Job Object (`KILL_ON_JOB_CLOSE`) и автоматическое восстановление системного прокси/DNS после аварийного завершения.
- **Удобный выбор серверов без визуального шума:**
  - Постоянный список подписок слева (`Все`, `Избранное`, `Недавние`, подписки с остатком трафика и сроком действия, `Локальные`), компактный переключатель сверху на узких окнах (`< 720 pt`).
  - Строго исходный порядок серверов от провайдера (ручная сортировка по стране, имени, задержке или трафику — по желанию).
  - Чистые строки: полноцветный флаг или иконка категории, читаемое название, компактные теги (`Оптимальная`, `Обход`, `Игровой`, `4K`, `AI`, `ULTRA`, `VIP`, `×2`), пинг, избранное и явная кнопка **«Подключить»**.
  - Протокол, адрес/порт, трафик, безопасное исходное имя, UTC-свежесть проверки, тип серии (`TCP`/`URL`), маскированный выходной IP и скорости открываются в инспекторе по клику — без случайного отключения VPN.
  - Встроенный офлайн-атлас полноцветных флагов (`21` страна/регион + нейтральная ячейка) и иконки категорий `Phosphor Regular` без `tofu`-глифов на Windows; флаги остаются полноцветными даже в монохромных темах (в High Contrast рядом всегда код и название).
  - «Лучший сейчас» по свежей однородной серии текущего сеанса, контекстный `Ctrl+K` («Подключить» vs «Только выбрать», возврат фокуса по `Esc`) и меню трея с избранными/недавними (до 5+5 пунктов) и «Сменить сервер…».
- **14 встроенных тем (WCAG 2.1 AA / AAA) + полная кастомизация:**
  - Включая чисто-чёрный OLED-монохром **«Обсидиан»** (`obsidian-mono`) без цветных акцентов, светлый монохром **«Алебастр»** (`alabaster-mono`), **«Тёплую бумагу»**, высококонтрастные темы AAA, 14/14 паритет палитр UI↔MCP, проверенный контраст состояний `hover`/`pressed`/`selected`/`track`/`knob`, синхронизацию нативной рамки Windows (`ViewportCommand::SetTheme`), произвольный акцент `#RRGGBB`, плотность, масштаб шрифта (`85–130%`), скругления, `reduce_motion`, узкий сайдбар, встроенный редактор тем (`themes/<id>.json`) с откатом предпросмотра и мгновенный hot-reload.
- **5 студийных иконок приложения + загрузка своей:**
  - По умолчанию используется **Möbius Vortex**, а в `Настройки → Оформление` можно в один клик переключиться на **Obsidian Veil**, **Hidden Alcove**, **Titanium Shutter**, **Obsidian Weave** или загрузить свой PNG/JPG.
  - В трее при активном подключении отображается аккуратный изумрудный индикатор статуса поверх любой выбранной иконки.
- **Нативный on-demand MCP-сервер (`vaelis-mcp`):**
  - Полноценный **JSON-RPC 2.0 over stdio** сервер без фоновой службы (`0 RAM` / `0% CPU` вне вызовов агента): 26 инструментов, 6 ресурсов, 3 промпта, 3 режима доступа (`read-only` / `themes` / `full`), Unicode-поиск, сквозная пагинация, защита от активного `profile_test` в ограниченных режимах и многоуровневое скрытие секретов.
- **Гибкая маршрутизация, диагностика и исключения:**
  - Структурированные и raw-маршруты, правила `geosite`/`geoip`/`.srs` с точными статусами, глобальный adblock, локальная предварительная оценка `Explain`, 1-кликовые исключения с предупреждением `точный хост → родительский домен`, строгая валидация URL для 5 типов проверок (автоудаление недоступных нод при диагностике отключено), цепочки прокси, AutoSelector и комплектное расширение [Chrome Route Capture](tools/chrome-route-capture/README.md).
- **Проверенные автообновления:**
  - Автоматическая проверка стабильных (и опционально beta) релизов `guieDSM/Vaelis`, уведомление в окне (без пробуждений в трее), проверка SHA-256 и обновление на месте.
- **Полная локализация RU / EN:**
  - Естественный русский и английский интерфейс с сохранением устоявшихся технических терминов (`VLESS`, `Reality`, `WireGuard`, `DNS`, `TUN`, `SNI`, `TLS`, `SRS`, `OTP`, `MCP`).

---

## Интерфейс

<p align="center">
  <img src="docs/design/preview/obsidian-mono.png" alt="Vaelis — тема «Обсидиан» (OLED монохром)" width="49%" />
  <img src="docs/design/preview/app-icon.png" alt="Vaelis — выбор иконки приложения в настройках" width="49%" />
</p>
<p align="center">
  <img src="docs/design/preview/appearance.png" alt="Vaelis — 14 встроенных тем оформления" width="49%" />
  <img src="docs/design/preview/mcp.png" alt="Vaelis — настройка встроенного MCP-сервера" width="49%" />
</p>

---

## MCP-сервер для AI-агентов (`vaelis-mcp`)

Любой MCP-совместимый агент (**BB**, **Claude Code**, **Codex**, **Antigravity**, **Cursor**, **OpenCode**) может диагностировать маршруты/DNS/логи, объяснять правила и создавать/применять кастомные темы прямо в открытом окне Vaelis.

Скопируйте готовый конфиг из **`Настройки → MCP`** или добавьте вручную:

```json
{
  "mcpServers": {
    "vaelis": {
      "command": "C:\\Program Files\\Vaelis\\vaelis-mcp.exe",
      "args": ["--mode", "themes"]
    }
  }
}
```

Режимы доступа:
- `--mode read-only` — только диагностика, логи, статистика и разбор маршрутов;
- `--mode themes` *(рекомендуется по умолчанию)* — диагностика + создание и живое применение тем, иконок и настроек оформления;
- `--mode full` — полный доступ (включая маршруты, исключения, резервные копии и управление подключением).

Подробный справочник 26 инструментов и ресурсов: [docs/mcp/README.md](docs/mcp/README.md).

---

## Поддерживаемые протоколы и форматы

- **Протоколы:** VLESS (включая Reality, XHTTP, gRPC, WS, HTTPUpgrade), VMess, Trojan, Shadowsocks, Hysteria, Hysteria2, TUIC, WireGuard, AmneziaWG, AnyTLS, ShadowTLS, SSH, SOCKS4/5, HTTP(S), Mieru, NaïveProxy, Juicity, TrustTunnel, Xray-профили, цепочки прокси (`Chain`), `AutoSelector`, Custom Outbound / Custom Config.
- **Подписки и импорт:** share-ссылки, Base64, Clash/Mihomo YAML, sing-box JSON, WireGuard `.conf`, QR-коды и HAR-захваты (с односторонней совместимостью импорта старых форматов маршрутов и миграции баз).

---

## Сборка из исходников

Требуется актуальный стабильный Rust/Cargo (системные библиотеки для Linux перечислены в [.github/workflows/rust-ci.yml](.github/workflows/rust-ci.yml)):

```sh
# Сборка ядра и MCP-сервера
cargo build --manifest-path rust-core/Cargo.toml --release --locked --bin vaelis-core --bin vaelis-mcp

# Сборка десктопного клиента (на Windows автоматически вшивается rust-ui/assets/vaelis.ico)
cargo build --manifest-path rust-ui/Cargo.toml --release --locked

# Полный прогон юнит- и adversarial-тестов
cargo test --manifest-path rust-core/Cargo.toml --locked --workspace
cargo test --manifest-path rust-ui/Cargo.toml --locked
```

### Воспроизводимая сборка движков (`sing-box` + `Xray`) и упаковка Windows

```powershell
# 1. Собрать проверенные sing-box.exe, xray.exe и libcronet.dll (требуется Go 1.26)
.\rust-core\scripts\build-engines.ps1

# 2. Собрать Portable ZIP + SHA256SUMS.txt
.\packaging\rust-windows\build-portable.ps1 `
  -UiExe .\rust-ui\target\release\vaelis-ui.exe `
  -CoreExe .\rust-core\target\release\vaelis-core.exe `
  -McpExe .\rust-core\target\release\vaelis-mcp.exe `
  -EnginesDir .\rust-core\target\engines `
  -OutputDir .\dist

# 3. Собрать установщик Inno Setup 6 (если установлен ISCC.exe)
.\packaging\rust-windows\build-installer.ps1 `
  -UiExe .\rust-ui\target\release\vaelis-ui.exe `
  -CoreExe .\rust-core\target\release\vaelis-core.exe `
  -McpExe .\rust-core\target\release\vaelis-mcp.exe `
  -EnginesDir .\rust-core\target\engines `
  -OutputDir .\dist
```

---

## Безопасность

- `#![forbid(unsafe_code)]` во всём UI и в 11 из 12 крейтов ядра; `0` вызовов `.unwrap()` / `.expect()` / `panic!` в production-коде UI.
- Шифрование секретов (`ChaCha20-Poly1305`) + защита ключа через Windows DPAPI / строгие права `0600` на Unix.
- Защита от атак через симлинки, NTFS reparse points, image-bomb, ReDoS и Bidi/ANSI/IPv4/IPv6-спуфинг логов; полная поддержка длинных путей Windows (`\\?\`).
- Полные отчёты аудитов и архитектура: [docs/security/](docs/security/) · [docs/architecture/core-architecture.md](docs/architecture/core-architecture.md) · [SECURITY.md](SECURITY.md).

---

## Лицензия

Распространяется под свободной лицензией **[GNU General Public License v3.0 only (`GPL-3.0-only`)](LICENSE)**.
