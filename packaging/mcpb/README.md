# Moorline для Claude Desktop и Claude Code

`moorline-mcp` — MCP-сервер на stdio. Он ничего не хранит: список инструментов и сами вызовы
берёт у приложения Moorline через локальный сокет (Unix) или named pipe (Windows). Ключи и пароли
остаются в приложении, подтверждения показывает окно Moorline.

Перед подключением один раз запустите приложение Moorline: оно записывает в `<config>/moorline/`
путь к себе (`app_path`) и токен моста (`agent.token`). `<config>` — это `~/.config` (Linux),
`~/Library/Application Support` (macOS), `%APPDATA%` (Windows).

Если приложение не запущено, мост на первом вызове инструмента сам стартует
`moorline --headless-agent` (без окна). В этом режиме всё, что требует подтверждения, отклоняется,
незнакомый ключ хоста не принимается, а хранилище открывается, только если при разблокировке была
отмечена галка «Запомнить на этом устройстве» (иначе вызовы отвечают `vault_locked`). Откройте окно
Moorline — оно дождётся вызовов, которые фоновый процесс уже выполняет, заберёт у него сокет, и
подтверждения появятся в окне. Мост переключится на окно сам.

## Claude Desktop

**Расширение `.mcpb`.** Откройте `moorline-<версия>-<os>-<arch>.mcpb` двойным щелчком или через
«Настройки → Расширения → Установить расширение». Бандл собирается скриптом ниже.

**Вручную, через JSON-конфиг.** Файл `claude_desktop_config.json` («Настройки → Разработчик →
Изменить конфиг»): `~/Library/Application Support/Claude/` на macOS,
`%APPDATA%\Claude\` на Windows. Укажите полный путь к `moorline-mcp` из установленного Moorline:

```json
{
  "mcpServers": {
    "moorline": {
      "command": "C:\\Program Files\\Moorline\\moorline-mcp.exe"
    }
  }
}
```

На macOS, например, `"command": "/Applications/Moorline.app/Contents/MacOS/moorline-mcp"`.
После правки перезапустите Claude Desktop.

## Claude Code

```bash
claude mcp add --scope user moorline -- /полный/путь/к/moorline-mcp
claude mcp list        # moorline: ✓ Connected
```

Если `moorline-mcp` лежит в `PATH`, достаточно `claude mcp add --scope user moorline -- moorline-mcp`.

## Навык (skill)

`packaging/skill/SKILL.md` объясняет модели, как работать с инструментами: сначала статус и логи,
потом действие; большие выводы — по курсору; отклонённое не повторять без новой просьбы.

- Claude Code: скопируйте папку `packaging/skill` в `~/.claude/skills/moorline/`.
- Claude Desktop: заархивируйте папку `skill` в zip и загрузите в «Настройки → Возможности → Навыки».

## Параметры моста

| Параметр | Что делает |
|---|---|
| `--config-dir DIR` | где лежат `agent.token` и `app_path` (по умолчанию `<config>/moorline`) |
| `--endpoint NAME` | путь сокета или имя pipe приложения (по умолчанию — текущего пользователя) |
| `--no-launch` | не запускать `moorline --headless-agent`, если приложение не отвечает |
| `--version`, `--help` | версия и справка |

Лог пишется в stderr (его показывает Claude Desktop в логах MCP); уровень — переменной
`MOORLINE_MCP_LOG`, например `MOORLINE_MCP_LOG=debug`. Токен и аргументы инструментов в лог не попадают.

## Сборка `.mcpb`

```bash
sh packaging/mcpb/build.sh   # macOS или Windows (Git Bash); на Windows нужен NASM или AWS_LC_SYS_PREBUILT_NASM=1
```

Скрипт собирает `moorline-mcp` в release, кладёт его в `server/` рядом с `manifest.json`,
(с `--target TRIPLE` или заданной `TARGET` — для этой цели, так что в релизе берётся уже
собранный бинарь), оставляет в манифесте только текущую платформу и упаковывает бандл в
`<target>/mcpb/moorline-<версия>-<os>-<arch>.mcpb`. Если в `PATH` есть официальный `mcpb`
(`npm install -g @anthropic-ai/mcpb`), упаковка идёт через `mcpb pack` с проверкой манифеста,
иначе — системным zip. Список инструментов в `manifest.json` (его видно в карточке расширения)
и версия сверяются с каталогом приложения тестом `crates/moorline-mcp/tests/packaging.rs`.
