# Vaelis — завершённые этапы и план выпуска

Vaelis уже выделен в самостоятельный репозиторий с основной веткой `main` и лицензией [GPL-3.0-only](../LICENSE). В нём находятся ядро `vaelis-core`, настольный клиент `vaelis-ui`, сервер `vaelis-mcp`, документация и упаковка для Windows.

## 1. Интеграция, безопасность, фичи и техническая база (ЗАВЕРШЕНО)
- [x] Подключить в `rust-ui/Cargo.toml` общий крейт `../rust-core/crates/vaelis-ipc` и удалить временный каталог `rust-ui/vendor/`.
- [x] Закрыть 100% функциональный паритет ядра с legacy (`DNS`/`FakeIP`, TUN IPv6, share-ссылки, Clash YAML, подписки, Chrome Capture, `delete_group`, мигратор C++ БД, планировщик, cross-group AutoSelector).
- [x] Провести формальные Security Audit ядра (`SEC-01..13`), клиента (`UI-SEC-01..11`) и взаимные перекрёстные adversarial-ревью — закрыть все **16/16 `XCORE-*`** и **11/11 `XUI-*`**.
- [x] Провести живые автоматизированные тесты с реальными `sing-box.exe`, `xray.exe` и `libcronet.dll` (`live_engines.rs` 7/7, `e2e_07` UI↔Core↔`sing-box`, `live_core`, длинные пути Windows `>= 260`, Job Object cleanup, замеры RAM/CPU).
- [x] Реализовать 14 кураторских тем (включая чисто-чёрный монохром `Обсидиан` и светлый `Алебастр`), кастомизацию UI, редактор пользовательских тем, live hot-reload (0 ms CPU в трее) и идиоматичную адаптацию RU/EN.
- [x] Реализовать нативный stdio MCP-сервер `vaelis-mcp.exe` (26 инструментов, 6 ресурсов, 3 промпта, 3 режима доступа, redaction секретов, сквозной тест `e2e_08` `vaelis-mcp ↔ rust-ui ↔ vaelis-core`).
- [x] Подготовить Windows-пакетирование и CI для `main` с проверкой portable ZIP.

## 2. Самостоятельный репозиторий Vaelis
- [x] Выделить Vaelis из прежнего дерева и синхронизировать имена крейтов, бинарников и пакетов.
- [x] Добавить пять встроенных студийных иконок и загрузку своей. Möbius Vortex используется по умолчанию, а `vaelis-mcp` поддерживает выбор через `app_icon`. [Витрина иконок](design/logo-concepts/vaelis-logo-showcase.png)

## 3. Финальная ручная обкатка и выпуск v0.1.0
- [ ] Провести 1 живой ручной прогон с реальным внешним VPN-сервером на Windows (System Proxy, TUN + UAC, System DNS, переключение тем и запрос через `vaelis-mcp`).
- [ ] Собрать релизный portable zip + Windows-установщик Inno Setup (`Vaelis-0.1.0-windows-x64-setup.exe`) в GitHub Actions или локально с `ISCC.exe` и опубликовать первый релиз **Vaelis**.
