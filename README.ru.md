# Moorline

[English](README.md) · Русский

Нативный SSH/SFTP-клиент на Rust (gpui) со встроенным MCP: ИИ-агенты (Claude Desktop, Claude Code)
работают с серверами через инструменты, а не через сырой терминал. Терминалы, передача файлов между
любыми двумя машинами, пробросы портов, Docker и systemd, зашифрованное хранилище хостов и ключей.
Что можно агенту, решаете вы: режим на каждый хост и подтверждения в окне приложения.

Версия 0.1.0-beta.1 — первая бета: сборки не подписаны, известные ограничения — в [CHANGELOG.md](CHANGELOG.md).

## Установка

Готовые сборки лежат в [Releases](../../releases) (бета — среди пре-релизов). Сборка каждого коммита
в `main` — в артефактах запусков [Release](../../actions/workflows/release.yml): откройте запуск,
внизу страницы список файлов, каждый скачивается как есть (хранятся 30 дней).

| Система | Файл |
|---|---|
| Windows 10/11, x64 | `moorline-<версия>-windows-x86_64.msi` |
| macOS 11+, Apple Silicon | `moorline-<версия>-macos-arm64.dmg` |
| macOS 11+, Intel | `moorline-<версия>-macos-x86_64.dmg` |
| Debian 12+, Ubuntu 22.04+ | `moorline-<версия>-linux-x86_64.deb` |
| другие Linux x86_64 с glibc 2.35+ | `moorline-<версия>-linux-x86_64.AppImage` |

В релизе есть `SHA256SUMS`: `sha256sum -c SHA256SUMS --ignore-missing` (Linux),
`shasum -a 256 -c SHA256SUMS --ignore-missing` (macOS), `Get-FileHash <файл>` (PowerShell).

### Windows

1. Запустите `.msi`. Установщик не подписан, поэтому SmartScreen скажет «Windows защитила ваш
   компьютер»: «Подробнее» → «Выполнить в любом случае».
2. Moorline ставится в `C:\Program Files\Moorline\`, ярлыки появляются в меню «Пуск» и на рабочем столе.

Новая версия ставится поверх старой. Удаление — «Параметры → Приложения».

### macOS

1. Откройте `.dmg` и перетащите Moorline в «Программы».
2. Приложение подписано ad hoc и не нотаризовано, поэтому первый запуск macOS остановит: нажмите
   «Готово», затем «Системные настройки → Конфиденциальность и безопасность» → «Всё равно открыть»
   напротив Moorline. Это нужно один раз. То же из терминала:
   `xattr -dr com.apple.quarantine /Applications/Moorline.app`.
3. При первом подключении к серверу в локальной сети macOS спросит доступ к локальной сети — разрешите.

### Linux

- Debian, Ubuntu: `sudo apt install ./moorline-<версия>-linux-x86_64.deb` — apt сам поставит
  зависимости. Moorline появится в меню приложений; из терминала — `moorline`.
- AppImage: `chmod +x moorline-<версия>-linux-x86_64.AppImage`, затем запустите файл. Если он
  жалуется на FUSE, поставьте `libfuse2` (в Ubuntu 24.04 — `libfuse2t64`) или запустите
  с ключом `--appimage-extract-and-run`.

Нужен драйвер Vulkan или OpenGL (Mesa есть почти в любом дистрибутиве), X11 или Wayland.

## Подключение к Claude

Мост `moorline-mcp` устанавливается вместе с приложением:

| Установка | Путь к мосту |
|---|---|
| Windows | `C:\Program Files\Moorline\moorline-mcp.exe` |
| macOS | `/Applications/Moorline.app/Contents/MacOS/moorline-mcp` |
| Linux, deb | `/usr/bin/moorline-mcp` |
| Linux, AppImage | `./moorline-<версия>-linux-x86_64.AppImage --appimage-extract` распакует его в `squashfs-root/usr/bin/moorline-mcp` |

Сначала один раз откройте Moorline и создайте хранилище: приложение запишет путь к себе (`app_path`)
и токен моста. Если окно закрыто, мост сам запустит Moorline без окна; тогда хранилище открывается,
только если при разблокировке была отмечена галка «Запомнить на этом устройстве», а всё, что требует
подтверждения, отклоняется — откройте окно, и вопросы появятся в нём.

### Claude Desktop (macOS, Windows)

Расширение: скачайте из релиза `moorline-<версия>-<os>-<arch>.mcpb` и откройте его двойным щелчком
или через «Настройки → Расширения → Установить расширение». Для Mac на Intel расширения нет.

Вручную: «Настройки → Разработчик → Изменить конфиг» откроет `claude_desktop_config.json`
(`%APPDATA%\Claude\` на Windows, `~/Library/Application Support/Claude/` на macOS). Добавьте мост
и перезапустите Claude Desktop:

```json
{
  "mcpServers": {
    "moorline": {
      "command": "C:\\Program Files\\Moorline\\moorline-mcp.exe"
    }
  }
}
```

На macOS — `"command": "/Applications/Moorline.app/Contents/MacOS/moorline-mcp"`.

### Claude Code

```bash
# Windows (PowerShell)
claude mcp add --scope user moorline -- "C:\Program Files\Moorline\moorline-mcp.exe"
# macOS
claude mcp add --scope user moorline -- /Applications/Moorline.app/Contents/MacOS/moorline-mcp
# Linux, deb
claude mcp add --scope user moorline -- /usr/bin/moorline-mcp

claude mcp list        # moorline: ✓ Connected
```

Навык для модели (как работать с инструментами): скопируйте `packaging/skill` в
`~/.claude/skills/moorline/`. Параметры моста, логи и навык для Claude Desktop — в
[packaging/mcpb/README.md](packaging/mcpb/README.md).

Проверка: попросите Claude «покажи мои хосты в moorline». Действие, которое требует подтверждения,
появится карточкой в ленте окна Moorline; режим агента для хоста меняется на его вкладке или
по Ctrl/Cmd+Shift+A.

## Сборка из исходников

Rust нужной версии rustup ставит сам по `rust-toolchain.toml`. Ещё нужно:

- Linux: `pkg-config libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig1-dev
  libfreetype6-dev libxcb1-dev libx11-xcb-dev libdbus-1-dev libasound2-dev` (Debian, Ubuntu).
- macOS: Xcode; в Xcode 26 компилятор шейдеров Metal ставится отдельно:
  `xcodebuild -downloadComponent MetalToolchain`.
- Windows: Visual Studio Build Tools (C++) и NASM (`winget install NASM.NASM`) — его требует
  `aws-lc-sys`, криптография russh. Без NASM задайте `AWS_LC_SYS_PREBUILT_NASM=1`: крейт возьмёт
  готовые объекты из своего пакета.

```bash
cargo build --release -p moorline-app -p moorline-mcp   # target/release/moorline и moorline-mcp
cargo run -p moorline-app --features fake               # демо на тестовых данных, ничего не сохраняет
```

Установщики (msi, dmg, deb, AppImage) собирает `packaging/package.sh` — см. [packaging/README.md](packaging/README.md).

## Разработка

- `ARCHITECTURE.md` — как устроено; `PLAN.md` — пакеты и раунды; `CLAUDE.md` — правила для агентов.
- `crates/moorline-api` — контракты между крейтами и общая логика: права агента (`agent::evaluate`),
  проверенные типы и квотирование для шелла (`shell`), таблица MCP-инструментов (`agent::tool_catalog`).
- Проверки, как в CI: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`; e2e против тестовых серверов в Docker — [testenv/README.md](testenv/README.md).
- CI: `.github/workflows/ci.yml` (Linux, macOS, Windows, лицензии, e2e, линтеры, ночной фаззинг),
  `.github/workflows/release.yml` (установщики и черновик релиза).

## Лицензия

GPL-3.0-only (файл `LICENSE`, в установленном приложении — `LICENSE.txt`). Лицензии сторонних
крейтов, из которых собраны бинари, лежат рядом в `THIRD-PARTY-LICENSES.txt`. Исходный код любой
сборки — коммит, из которого она собрана; у релиза это его тег.
