<p align="center">
  <img src="rust-ui/assets/vaelis.png" alt="Vaelis" width="120">
</p>

# Vaelis

Vaelis — нативный настольный VPN-клиент на Rust с открытым исходным кодом. Он поддерживает движки **sing-box** и **Xray** и позволяет управлять подключениями, маршрутами и исключениями из одного окна.

## Возможности

- Полностью локализованный интерфейс на русском и английском языках.
- 14 встроенных тем с контрастом уровня WCAG 2.1 AA, включая высококонтрастные темы уровня AAA и «Обсидиан» с чисто-чёрным OLED-фоном. Собственные темы можно проверить на контраст и применить на лету.
- Пять студийных иконок приложения на выбор и возможность загрузить собственную.
- Нативный stdio-сервер `vaelis-mcp` для диагностики, управления соединением и настройки внешнего вида. MCP не требует фоновой службы и не выполняет работу между запросами. Доступ можно ограничить чтением или правками внешнего вида.

## Интерфейс

<p align="center">
  <img src="docs/design/preview/obsidian-mono.png" alt="Тема «Обсидиан» в Vaelis" width="49%">
  <img src="docs/design/preview/app-icon.png" alt="Выбор иконки приложения Vaelis" width="49%">
</p>

## Сборка и тестирование

Используйте актуальный стабильный Rust и Cargo. Запускайте команды из корня репозитория. Системные зависимости для Linux перечислены в [Rust CI](.github/workflows/rust-ci.yml).

```sh
cargo build --manifest-path rust-core/Cargo.toml --release --locked --bin vaelis-core --bin vaelis-mcp
cargo build --manifest-path rust-ui/Cargo.toml --release --locked
cargo test --manifest-path rust-core/Cargo.toml --locked --workspace
cargo test --manifest-path rust-ui/Cargo.toml --locked
```

### Portable ZIP для Windows x64

После сборки Rust-бинарников подготовьте каталог с `sing-box.exe` и `xray.exe` для Windows x64. Укажите его в `-EnginesDir` и запустите упаковку в PowerShell.

```powershell
.\packaging\rust-windows\build-portable.ps1 `
  -UiExe .\rust-ui\target\release\vaelis-ui.exe `
  -CoreExe .\rust-core\target\release\vaelis-core.exe `
  -McpExe .\rust-core\target\release\vaelis-mcp.exe `
  -EnginesDir 'C:\path\to\engines' `
  -OutputDir .\dist
```

Для smoke-проверки упаковки без движков уберите `-EnginesDir` и добавьте `-AllowMissingEngines`.

## Документация

- [Настройка MCP и справочник инструментов](docs/mcp/README.md)
- [Документация по безопасности](docs/security/)
- [Portable ZIP и установщик для Windows](packaging/rust-windows/README.md)

## Лицензия

[GPL-3.0-only](LICENSE).
