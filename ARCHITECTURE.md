# kinkan — архитектура (v0.1.0-beta)

kinkan — нативный SSH/SFTP-клиент на Rust (аналог Termius) со встроенным MCP,
через который ИИ-агенты (Claude Desktop, Claude Code) управляют серверами
инструментами, а не через сырой терминал. Рабочее имя, переименовывается в одном
месте: `[workspace.package]` + имена крейтов.

## 1. Принципы

1. **Контракты заморожены.** Все крейты общаются только через `kinkan-api`
   (трейты, типы, события, IPC). Пакет реализует трейт, но не меняет его.
   Изменение `kinkan-api` идёт через интегратора (см. CLAUDE.md, «Запрос на изменение интерфейса»).
2. **Ядро не знает про UI.** Ни один крейт ниже `kinkan-ui-*`/`kinkan-app` не зависит от gpui.
   UI можно заменить, не трогая ядро.
3. **Только апстримные библиотеки, без своих форков.** Единственная git-зависимость:
   `wezterm-term`/`termwiz` (на crates.io их нет), пиннится по ревизии и не правится.
4. **Секреты не выходят из vault и ssh.** `Secret` нельзя сериализовать, логировать,
   класть в события, IPC или ответы агентам.
5. **Агент никогда не обходит человека.** Политика хоста + классы инструментов +
   подтверждение в окне приложения + хэш-цепочка аудита.

## 2. Стек (проверено: `cargo check --workspace` проходит на Linux, Rust 1.100.1)

| Слой | Библиотека | Версия |
|---|---|---|
| UI | gpui + gpui-component | `=0.3.0` / `1.0` |
| SSH | russh (aws-lc-rs) | `0.66.2` |
| SFTP | russh-sftp | `4.0` |
| Терминал | wezterm-term + termwiz (git, pinned rev) | `e832d45` |
| Локальный шелл | portable-pty | `0.9` |
| Хранилище | rusqlite (bundled SQLite) | `0.44` |
| Крипта | argon2 (Argon2id), chacha20poly1305 (XChaCha20-Poly1305), zeroize | `0.6` / `0.11` |
| Ключ устройства | keyring | `4` |
| Импорт | ssh2-config | `0.10` |
| MCP | rmcp (официальный Rust SDK), stdio | `3.16` |
| Схемы | schemars | `1` |
| Async | tokio | `1` |

Синхронизация между устройствами (iroh) — **не в 0.1**, задел в разделе 9.

## 3. Крейты и зависимости

```
                      kinkan-api  (контракты, без логики)
        ┌──────────┬──────┼───────┬─────────┬─────────┬─────────┐
   kinkan-ssh  kinkan-sftp  kinkan-forward  kinkan-vault  kinkan-config  kinkan-term
        └──────────┴──────┬───────┴─────────┘                       │
                     kinkan-agent                                   │
                          │                                         │
   kinkan-testkit ── kinkan-core (composition root: Core из реальных или fake-бэкендов)
                          │
        ┌─────────────────┼──────────────────┐
  kinkan-ui-term   kinkan-ui-panels      kinkan-mcp (lib: IPC server/client; bin: stdio MCP-мост)
        └─────────────────┴──────────┬───────┘
                                 kinkan-app (bin `kinkan`, а также `kinkan --headless-agent`)
```

Правила зависимостей:
- Бэкенды (`ssh`, `sftp`, `forward`, `vault`, `config`, `term`) зависят **только** от `kinkan-api`
  и внешних библиотек. `sftp`/`forward` получают каналы через трейт `SessionManager`, а не через тип из `kinkan-ssh`.
- `kinkan-agent` зависит от `kinkan-api` (работает через трейты из `Core`).
- `kinkan-ui-term` зависит от `kinkan-api::term`, **не** от `kinkan-term` (тестируется на fake-модели).
- `kinkan-core` — единственное место, где называются конкретные типы бэкендов.

| Крейт | Что внутри | Реализует |
|---|---|---|
| `kinkan-api` | ids, model, error, event, secret, ssh, sftp, forward, store, interact, term, agent, ipc | — |
| `kinkan-ssh` | подключение, auth (agent → ключи → пароль → keyboard-interactive), jump-цепочки, SOCKS/HTTP/ProxyCommand, keepalive, reconnect, known_hosts-проверка, shell/exec/direct-tcpip/subsystem/tcpip-forward | `SessionManager` |
| `kinkan-sftp` | SFTP поверх `open_subsystem("sftp")`, атомарная запись, движок передач | `RemoteFsFactory`, `RemoteFs`, `TransferEngine` |
| `kinkan-forward` | слушатели L/R, SOCKS5 (CONNECT), счётчики | `ForwardManager` |
| `kinkan-vault` | SQLite-схема + миграции, шифрование, keyring, аудит | `Vault`, `HostStore`, `CredentialStore`, `KnownHosts`, `AuditLog` |
| `kinkan-config` | импорт `~/.ssh/config`, `settings.toml` | `SshConfigImporter` |
| `kinkan-term` | обёртка wezterm-term → `TerminalModel`, кодирование ввода, поиск, профили TUI | `TerminalModel`, `TuiProfiles` |
| `kinkan-agent` | инструменты, политика, подтверждения, фоновые jobs, парсеры docker/systemd, редакция секретов | `AgentService` |
| `kinkan-mcp` | lib: IPC-сервер (в приложении) и клиент; bin `kinkan-mcp`: rmcp stdio-сервер | — |
| `kinkan-core` | `Core`, `CoreConfig`, `Core::fake()`, `Core::open()` | — |
| `kinkan-testkit` | fake-реализации всех трейтов, docker-compose sshd, хелперы | все трейты (fake) |
| `kinkan-ui-term` | gpui-вью терминала | — |
| `kinkan-ui-panels` | gpui-панели | — |
| `kinkan-app` | окно, раскладка, тема, палитра, unlock, настройки, лента подтверждений, headless-режим | `Interaction`, `Approver` |

## 4. Потоки данных

**Подключение и терминал**
```
UI: клик по хосту → Core.sessions.connect(host) ──► kinkan-ssh
   kinkan-ssh: HostStore.host() → CredentialStore.secret()/private_key()
               → KnownHosts.lookup() → при новом/изменённом ключе Interaction.confirm_host_key()
   → SessionId; CoreEvent::SessionState в broadcast
UI: open_shell(SessionId, PtyRequest) → ShellHandle{input, output, exit}
   поток output (Bytes) → TerminalModel.advance() в отдельной tokio-задаче
   → take_damage()/take_events() → cx.notify() не чаще кадра
   ввод: gpui Keystroke → kinkan_api::term::Key → encode_key() → ShellInput::Data
```

**Передача файлов** (`Endpoint::Local|Remote` × `Endpoint::Local|Remote`)
```
TransferEngine.start(spec) → для Remote: sessions.connect(host, reuse) → fs(session)
  чтение: окно параллельных read_range по 256 КиБ (до 64 запросов / 16 МиБ в полёте)
  запись: упорядоченный writer, на диск или в RemoteFs
  remote→remote: поток через память этой машины, без временных файлов
  докачка: ConflictPolicy::Resume по размеру и mtime; verify = SHA-256 после копии
  прогресс: CoreEvent::Transfer, не чаще 4 раз в секунду на передачу
```

**Агент** (Claude Desktop → сервер)
```
Claude Desktop ─stdio/MCP─► kinkan-mcp (rmcp, tools = ToolName по порядку)
   └─ local socket / named pipe, NDJSON, Hello{token} ─► kinkan-app (IpcServer)
        └─ AgentService (kinkan-agent)
             1. resolve HostRef (id или точный label); Hidden → NotFound
             2. classify(tool,args) → ToolClass; needs_approval(policy, class)
             3. если нужно: Approver.request() → лента подтверждений в UI
             4. выполнить через Core (sessions/fs/transfers/forwards)
             5. обрезать/редактировать вывод, записать AuditEntry (хэш-цепочка)
   Если приложение не запущено: мост запускает `kinkan --headless-agent`,
   там Approver = всегда Deny, vault разблокируется только из keyring.
```

## 5. MCP-интерфейс для агентов

- Транспорт к Claude: **stdio** (так Claude Desktop запускает локальные серверы; MCPB-бандл `.mcpb`
  ставится двойным кликом). Этот же бинарь подключается к Claude Code: `claude mcp add kinkan -- kinkan-mcp`.
- Спецификация MCP 2026-07-28: сервер без состояния, долгие операции через наши `JobId`/`TransferId`
  (опрос `job_status`/`transfer_status`), а не через server-push. Не использовать устаревшие Roots/Sampling/Logging.
- 25 инструментов, порядок фиксирован (`ToolName`), описания короткие, ответы — компактный JSON:

| Группа | Инструменты | Класс |
|---|---|---|
| Хосты | `hosts_list`, `host_status` | Read |
| Команды | `exec`, `job_status`, `job_cancel` | exec: Write (Dangerous, если sudo или совпало с опасными шаблонами) |
| Файлы | `fs_list`, `fs_read`, `fs_write`, `fs_op`, `transfer`, `transfer_status` | read/list: Read; write/op/transfer: Write; `remove recursive`: Dangerous |
| Docker | `docker_ps`, `docker_logs`, `docker_container`, `docker_images`, `docker_image`, `docker_compose`, `docker_image_transfer` | ps/logs/images: Read; остальное Write; rm/prune/`compose down`: Dangerous |
| Система | `service_status`, `service_action`, `logs` | action: Write (stop/disable: Dangerous) |
| Порты | `forward_open`, `forward_list`, `forward_close` | open/close: Write |
| Аудит | `audit_tail` | Read |

- Опасные шаблоны exec (минимум): `rm -rf`, `mkfs`, `dd of=`, `shutdown|reboot|poweroff`, `:(){`,
  `chmod -R 777 /`, `> /dev/sd`, `iptables -F`, `userdel`, `DROP DATABASE`. Список в `kinkan-agent/src/policy/danger.rs`, расширяемый в настройках.
- Ограничения ответа: stdout/stderr по 64 КиБ, `fs_read` до 1 МиБ, списки до 500 элементов с `next_cursor`.
- Редакция: значения, похожие на приватные ключи, токены (`AKIA…`, `ghp_…`, `-----BEGIN … PRIVATE KEY-----`, `password=`), заменяются на `«redacted»` в ответах и аудите.
- В комплекте: `packaging/mcpb/manifest.json` (сервер-бинарь `kinkan-mcp` для macOS/Windows) и
  `packaging/skill/SKILL.md` — как агенту работать: сначала `host_status`/`logs`, потом действие; большие выводы по курсору; не повторять Dangerous без нового запроса пользователя.

## 6. Безопасность

| Угроза | Мера |
|---|---|
| Агент читает ключи | Агенту доступны только `HostRef`; `Secret` не сериализуется (нет `Serialize`), тест на это в testkit |
| Агент делает опасное | `AgentPolicy` по хосту (по умолчанию `ReadOnly`), `ToolClass`, подтверждение в окне приложения, временные разрешения `AllowFor` |
| Подмена подтверждения моделью | Подтверждение только в UI приложения, не через MCP elicitation; модель не может нажать кнопку |
| Чужой процесс в сокете | Сокет 0600 / pipe с ACL текущего пользователя + токен в Hello |
| Подмена хоста | known_hosts в vault, изменение ключа = блокирующее предупреждение |
| Подделка аудита | SHA-256 цепочка, `AuditLog::verify()`, просмотр в настройках |
| Кража базы | DEK случайный, обёрнут KEK=Argon2id(master, m=64 МиБ, t=3, p=1); каждое секретное поле XChaCha20-Poly1305 с отдельным nonce; опция «запомнить на устройстве» кладёт DEK в OS keyring |
| OSC 52 / ссылки из терминала | Запись в буфер только после вопроса; OSC 8 открывается по Ctrl/Cmd+клик |

## 7. UI-концепция

- **Раскладка:** слева узкая колонка хостов (группы, теги, поиск, сворачивается в иконки);
  в центре вкладки и сплиты (до 4×4, перетаскивание); справа контекстная панель текущего хоста:
  SFTP, порты, Docker, логи, сниппеты (переключатель сверху, панель скрывается).
- **Клавиатура везде:** Ctrl/Cmd+K палитра (хосты, команды, сниппеты, действия), Ctrl/Cmd+T быстрое подключение,
  Ctrl/Cmd+D сплит, Alt+стрелки фокус, Ctrl/Cmd+Shift+F поиск в терминале.
- **Модальные окна** только для unlock vault, подтверждения ключа хоста и подтверждений агента.
  Настройки и редактор хоста открываются вкладкой.
- **Низ:** одна строка статуса: сессии, передачи (с прогрессом), и лента действий агента
  с кнопками «Разрешить», «Разрешить на 10 мин», «Отклонить».
- **Вид:** системный шрифт интерфейса, моноширинный в терминале (по умолчанию JetBrains Mono, лигатуры вкл.),
  один акцентный цвет (меняется), светлая и тёмная темы, настраиваемая плотность. Без градиентов,
  стекла, теней-карточек и эмодзи в интерфейсе. Пустые состояния с одной понятной кнопкой.

## 8. Терминал

- `kinkan-term` (модель): wezterm-term за трейтом `TerminalModel`. Поддержка: true color, 256 цветов,
  все виды подчёркиваний, OSC 8, OSC 7 (cwd → SFTP-панель следует), OSC 52 (через вопрос), OSC 133 (зоны команд),
  OSC 9/777 уведомления, Sixel/Kitty/iTerm2-картинки, bracketed paste, все режимы мыши, focus events,
  kitty keyboard protocol, альтернативный экран, regex-поиск, выделение (символ/слово/строка/блок), scrollback 100k строк.
- `kinkan-ui-term` (вью): рисует `visible_lines()` пачками `StyledRun` (лигатуры через шейпинг рана),
  кэш строк по damage, картинки текстурами по `image_id`, курсор с миганием, IME, drag&drop файла → SFTP-загрузка в cwd.
- **Оверлей для TUI:** при альтернативном экране `TuiProfiles::active_profile(command, title)` выбирает профиль,
  вью показывает плавающую панель кнопок; кнопка → `encode_button()` → байты в шелл.
  Встроенные профили (`crates/kinkan-term/profiles/*.toml`): nano, vim/nvim, htop/btop, less/man, mc, tmux.
  Пользовательские профили в `<config>/kinkan/profiles/` перекрывают встроенные.

## 9. Хранилище и данные

- Файлы: `<data_dir>/kinkan/vault.sqlite`, `<config_dir>/kinkan/settings.toml`, `<config_dir>/kinkan/agent.token`, `profiles/`.
- SQLite-таблицы (миграции с `PRAGMA user_version`): `meta`, `hosts`, `groups`, `identities`, `secrets`, `snippets`,
  `forwards`, `known_hosts`, `audit`. Открытые поля — JSON в колонке `data`; секреты только в `secrets` (шифротекст).
- Задел под синхронизацию (0.2, iroh): у каждой записи `id` (UUID), `updated_at`, `deleted` (tombstone) —
  слияние last-write-wins по записи; таблица `audit` не синхронизируется.

## 10. Что не входит в 0.1

Синхронизация между устройствами, mosh, X11-forwarding, RDP/VNC, serial, мобильные клиенты, плагины,
своя terminfo, MCP Apps-панель в Claude Desktop, автообновление.
