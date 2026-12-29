# Дистрибутив Vaelis для Windows x64

Этот каталог содержит скрипты сборки portable-архива (`.zip`) и установщика Inno Setup 6 (`.exe`) для Vaelis.

## Состав

- [package-config.json](package-config.json) — название, версия, издатель, имена бинарников, каталоги данных и GUID установщика Vaelis.
- [build-portable.ps1](build-portable.ps1) — собирает `<ArchivePrefix>-<Version>-windows-x64-portable.zip` и `.sha256` с проверкой отсутствия симлинков/reparse point и пользовательских данных. Внутри создаётся `SHA256SUMS.txt`.
- [installer.iss](installer.iss) — скрипт Inno Setup 6:
  - установка **per-user по умолчанию без прав администратора** с диалогом выбора per-machine;
  - ярлыки в меню Пуск и (опционально) на рабочем столе с явными `--core` и `--engine-dir`;
  - опциональный автозапуск (ветка `HKA\Software\Microsoft\Windows\CurrentVersion\Run`);
  - корректная остановка `vaelis-ui.exe`, `vaelis-core.exe`, `vaelis-mcp.exe`, `sing-box.exe`, `xray.exe` (строго внутри `{app}`) при обновлении и удалении;
  - чистое удаление с вопросом (по умолчанию «Нет»), удалять ли данные пользователя в `%LOCALAPPDATA%\<uiDataDirName>` и `%LOCALAPPDATA%\<coreDataDirName>`;
  - локализация RU/EN.
- [build-installer.ps1](build-installer.ps1) — автоматически ищет `ISCC.exe` (в `PATH`, `Program Files (x86)`, `Program Files`, `%LOCALAPPDATA%\Programs`), переиспользует проверенную сборку `build-portable.ps1`, компилирует `installer.iss` и пишет `.sha256`.

## Расширение браузера

[extension-assets.ps1](extension-assets.ps1) берёт версию расширения из его [manifest.json](../../tools/chrome-route-capture/manifest.json) независимо от версии приложения. Скрипт копирует только файлы из явного списка, проверяет манифест, значки, локали RU/EN и контрольные суммы. Ссылки, точки повторной обработки и лишние файлы в подготовленной папке приводят к ошибке сборки.

Portable и установщик включают `tools/chrome-route-capture` рядом с `vaelis-ui.exe`. Расширение попадает в `SHA256SUMS.txt` до упаковки. Перед запуском ISCC скрипт повторно проверяет распакованную папку. Установка расширения в профиль браузера остаётся ручной. См. [инструкцию для Chrome](../../tools/chrome-route-capture/README.md).

В CI тот же список используется для архива Linux и отдельного `Vaelis-<Version>-chrome-route-capture.zip` с файлом `.sha256`. В отдельном ZIP файл `manifest.json` лежит в корне. Для проверки исходников и копирования в новую пустую папку из корня репозитория выполните

```powershell
node tools/chrome-route-capture/test_capture.mjs
node tools/chrome-route-capture/test_popup.mjs
. ./packaging/rust-windows/extension-assets.ps1
$stage = Join-Path $env:TEMP ("vaelis-extension-" + [guid]::NewGuid())
Copy-ExtensionAssets -Destination $stage
Assert-ExtensionAssets -Root $stage -Verbose
```

## Требования

1. Windows x64 и PowerShell 5.1+.
2. Rust 1.91+ GNU/MSVC для сборки `vaelis-ui.exe`, `vaelis-core.exe` и `vaelis-mcp.exe` в `--release`.
3. Каталог с `sing-box.exe` и `xray.exe` для Windows x64. Если сборка sing-box использует Cronet, добавьте `libcronet.dll` и `cronet-LICENSE`.
4. Для `.exe`-установщика — **Inno Setup 6** (`winget install JRSoftware.InnoSetup` или `https://jrsoftware.org/isdl.php`).

## Сборка

Запускайте команды из корня репозитория.

### 1. Бинарники

```powershell
# UI
cargo build --manifest-path rust-ui\Cargo.toml --release --locked
# Core + MCP
cargo build --manifest-path rust-core\Cargo.toml --bin vaelis-core --bin vaelis-mcp --release --locked
```

Передайте каталог с готовыми движками через `-EnginesDir`. Для сборки движков из исходников скрипт `rust-core/scripts/build-engines.ps1` принимает `-ModuleDirectory` с путём к внешнему Go-модулю, содержащему нужные версии движков в `go.mod` и `go.sum`.

### 2. Portable-архив

```powershell
.\packaging\rust-windows\build-portable.ps1 `
  -UiExe .\rust-ui\target\release\vaelis-ui.exe `
  -CoreExe .\rust-core\target\release\vaelis-core.exe `
  -McpExe .\rust-core\target\release\vaelis-mcp.exe `
  -EnginesDir 'C:\path\to\engines' `
  -OutputDir $env:TEMP\dist
```

Для тестового архива без движков уберите `-EnginesDir` и добавьте `-AllowMissingEngines`. Состав движков будет указан в `engines/README.txt`.

### 3. Установщик Inno Setup 6

```powershell
.\packaging\rust-windows\build-installer.ps1 `
  -UiExe .\rust-ui\target\release\vaelis-ui.exe `
  -CoreExe .\rust-core\target\release\vaelis-core.exe `
  -McpExe .\rust-core\target\release\vaelis-mcp.exe `
  -EnginesDir 'C:\path\to\engines' `
  -OutputDir $env:TEMP\dist
```

При необходимости укажите путь вручную: `-IsccPath 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'`.

## Чеклист проверки выпуска

- Сверить версию выпуска с `version` и `versionInfo` в [package-config.json](package-config.json).
- Проверить совпадение контрольной суммы `.zip.sha256` и всех строк внутри `SHA256SUMS.txt`.
- Распаковать portable-архив в новую папку с пробелами в пути и запустить по `README-PORTABLE.txt`.
- Проверить папку `tools/chrome-route-capture` в portable и после установки. Загрузить её в Chrome и проверить, что нет ошибок ресурсов и CSP. Сверить файлы с отдельным ZIP и убедиться, что тесты `test_*.mjs` исключены.
- Установить `.exe` от обычного пользователя (без UAC): проверить ярлыки, автозапуск, обновление поверх работающего приложения и удаление (с выбором «Нет» и «Да» для данных `%LOCALAPPDATA%`).
- Убедиться, что внутри архива/установщика нет `*.db`, `*.json` настроек, `*.key`, `*.log` и `storage.key`.
