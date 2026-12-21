<p align="center">
  <img src="docs/assets/banner.ru.png" alt="Moorline: SSH и SFTP для вас и ваших ИИ-агентов" width="100%">
</p>

<p align="center">
  <a href="https://github.com/Miroshka000/moorline/actions/workflows/ci.yml"><img src="https://github.com/Miroshka000/moorline/actions/workflows/ci.yml/badge.svg" alt="Состояние CI"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0B63EC" alt="Windows 10 и 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-0B63EC" alt="Лицензия GPL-3.0"></a>
</p>

<p align="center"><a href="README.md">English</a> · Русский</p>

⛵ **Moorline** — нативный SSH- и SFTP-клиент на Rust. Для вас это терминал, файловый менеджер и сейф
для ключей. Для вашего ИИ-агента это набор MCP-инструментов: агент читает логи, правит конфиги и
перезапускает сервисы на сохранённых хостах в тех пределах, которые вы задали каждому. Ваших паролей
и ключей он не видит.

> [!NOTE]
> Это первая бета, 0.1.0-beta.1. Пока собирается только установщик для Windows, и он ещё не
> подписан. Известные ограничения — в [списке изменений](CHANGELOG.md).

## Что умеет

- 🖥️ **Терминал.** Вкладки и сплиты, локальный шелл, поиск по истории вывода с регулярными
  выражениями, картинки (Sixel и kitty), лигатуры и ряд кнопок для vim, nano, htop, less, mc и tmux.
- 📁 **Файлы.** Две панели, в каждой этот компьютер или любой хост. Перетаскивайте между любыми
  двумя, в том числе с сервера на сервер. Передачи идут параллельно, их можно поставить на паузу, а
  после обрыва они продолжаются с того же места.
- 🔀 **Пробросы портов.** Локальные, удалённые и SOCKS5. Сохранённые могут запускаться сами при
  подключении к хосту.
- 🧭 **Любой маршрут.** Цепочки jump-хостов, прокси SOCKS5 и HTTP, ProxyCommand, ssh-agent и Pageant.
  Хосты можно импортировать из `~/.ssh/config`.
- 🐳 **Панели сервера.** Контейнеры, образы и логи Docker, журналы systemd и сниппеты с переменными
  рядом с терминалом.
- 🔐 **Хранилище.** Хосты, ключи и пароли зашифрованы на вашем диске (XChaCha20-Poly1305 и Argon2id).
  Без аккаунта и без облака.
- 🤖 **ИИ-агенты.** 25 инструментов для любого агента с поддержкой MCP: Claude, Cursor, Codex, VS Code и
  других. С правами, подтверждениями и журналом аудита.

## Что можно агенту, решаете вы

У каждого хоста свой режим, его можно поменять в любой момент:

| Режим | Что агент может на этом хосте |
|---|---|
| **Скрыт** | Ничего: для агента этого хоста не существует |
| **Только чтение** (по умолчанию) | Смотреть файлы, логи, сервисы и контейнеры |
| **Спрашивать** | Смотреть свободно; всё остальное ждёт вашего клика |
| **Авто-изменения** | Править файлы, перезапускать сервисы и контейнеры; команды и опасные действия ждут вас |
| **Без вопросов** | Всё, кроме опасных действий и того, что запрещают или требуют спросить ваши правила |

Когда агенту нужно разрешение, в окне появляется карточка с точной командой. Её можно разрешить один
раз, на 10 минут или навсегда, а можно отклонить.

В любом режиме:

- Агент не получает ни паролей, ни закрытых ключей. Он называет хост, а входит на него Moorline.
- Файлы самого Moorline для агента закрыты. Чувствительные файлы на вашем компьютере, например
  `~/.ssh` и `.env`, всегда требуют вопроса.
- Всё, что похоже на ключ, токен или пароль, вырезается из того, что читает агент.
- Каждый вызов записывается в журнал аудита, и Moorline видит, если журнал подделали.

```mermaid
flowchart LR
    agent["Ваш ИИ-агент<br>(любой MCP-клиент)"] -->|MCP| bridge["moorline-mcp"]
    bridge --> app["Moorline<br>хранилище, права, журнал"]
    you(["Вы"]) -->|разрешить или отклонить| app
    app -->|SSH, SFTP| servers[("Ваши серверы")]
```

## Установка

1. Скачайте `moorline-<версия>-windows-x86_64.msi` из [Releases](../../releases). Беты отмечены как
   пре-релизы.
2. Запустите. Установщик не подписан, поэтому Windows предупредит о неизвестном издателе: нажмите
   «Подробнее», затем «Выполнить в любом случае».
3. Откройте Moorline и создайте хранилище. Мастер-пароль шифрует всё, что в нём лежит, и
   восстановить его нельзя.
4. Добавьте хост или импортируйте свой `~/.ssh/config`.

Новая версия ставится поверх старой. Чтобы проверить скачанный файл, сравните `Get-FileHash <файл>` с
`SHA256SUMS` из релиза.

Каждый коммит в `main` тоже собирается: откройте запуск
[Release](../../actions/workflows/release.yml) и возьмите установщик внизу страницы (хранится
30 дней, нужен аккаунт GitHub).

Сборки для macOS и Linux на паузе, но [собрать Moorline](#сборка-из-исходников) там можно самому.

## Подключение агента

Сначала хотя бы один раз откройте Moorline: он запишет путь к себе и токен доступа для моста
`moorline-mcp`, который ставится вместе с ним. Мост — обычный MCP-сервер на stdio, поэтому подойдёт
любой MCP-клиент.

**Claude Code**

```powershell
claude mcp add --scope user moorline -- "C:\Program Files\Moorline\moorline-mcp.exe"
```

**Claude Desktop**

Откройте двойным щелчком `moorline-<версия>-windows-x86_64.mcpb` из релиза.

**Cursor, Codex, VS Code и другие MCP-клиенты**

Добавьте локальный (stdio) сервер, который запускает `C:\Program Files\Moorline\moorline-mcp.exe` без
аргументов. Многие клиенты принимают его в виде JSON:

```json
{
  "mcpServers": {
    "moorline": {
      "command": "C:\\Program Files\\Moorline\\moorline-mcp.exe"
    }
  }
}
```

Теперь попробуйте:

- «Покажи мои хосты в Moorline».
- «nginx на web-1 отдаёт 502. Найди причину».
- «Перезапусти контейнер api на staging и проверь его лог».

<details>
<summary>Когда окно Moorline закрыто</summary>

Мост сам запустит Moorline в фоне. Хранилище тогда откроется, только если при разблокировке вы
отметили «Запомнить на этом устройстве», а всё, что требует разрешения, отклоняется. Откройте окно, и
вопросы появятся в нём.

</details>

<details>
<summary>Инструкция, которая учит модель работать с Moorline</summary>

Она лежит в [packaging/skill/SKILL.md](packaging/skill/SKILL.md) (на английском). Для Claude Code
скопируйте папку `packaging/skill` в `~/.claude/skills/moorline/`, другим агентам добавьте этот текст в
инструкции. Параметры моста и его логи описаны в
[packaging/mcpb/README.md](packaging/mcpb/README.md).

</details>

## Сборка из исходников

Rust нужной версии rustup поставит сам (`rust-toolchain.toml`). На Windows ещё нужны Visual Studio
Build Tools (C++) и NASM (`winget install NASM.NASM`). Без NASM задайте `AWS_LC_SYS_PREBUILT_NASM=1`.

```bash
cargo run -p moorline-app --features fake               # демо на выдуманных серверах, ничего не сохраняет
cargo build --release -p moorline-app -p moorline-mcp   # target/release/moorline и moorline-mcp
```

<details>
<summary>Linux и macOS</summary>

- Debian, Ubuntu: `sudo apt install pkg-config libxkbcommon-x11-dev libwayland-dev libvulkan-dev
  libfontconfig1-dev libfreetype6-dev libxcb1-dev libx11-xcb-dev libdbus-1-dev libasound2-dev`
- macOS: Xcode. В Xcode 26 компилятор Metal скачивается отдельно:
  `xcodebuild -downloadComponent MetalToolchain`

</details>

Перед pull request прогоните то же, что CI:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Документация

| Документ | Что внутри |
|---|---|
| [CHANGELOG.md](CHANGELOG.md) | Что изменилось и известные ограничения |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Как устроен Moorline: крейты, права, безопасность, хранилище |
| [docs/security/findings.md](docs/security/findings.md) | Находки по безопасности и как каждая закрыта |
| [packaging/README.md](packaging/README.md) | Как собираются установщики |
| [testenv/README.md](testenv/README.md) | Тестовые серверы в Docker для e2e (на английском) |

Дальше, в 0.2: синхронизация между вашими устройствами по локальной сети, клиент для Android и
инструменты агента, чтобы добавлять хосты и ключи.

Нашли ошибку? [Создайте issue](../../issues).

## Лицензия

[GPL-3.0-only](LICENSE). Лицензии крейтов, из которых собраны программы, лежат в
`THIRD-PARTY-LICENSES.txt` рядом с установленным приложением. Исходный код любой сборки — коммит, из
которого она сделана; у релиза это его тег.
