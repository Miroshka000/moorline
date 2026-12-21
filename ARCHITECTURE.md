# Moorline — архитектура (v0.1.0-beta, контракты v2)

Moorline — нативный SSH/SFTP-клиент на Rust (аналог Termius) со встроенным MCP,
через который ИИ-агенты (Claude Desktop, Claude Code) управляют серверами
инструментами, а не через сырой терминал. Лицензия GPL-3.0-only (`LICENSE`).

## 1. Принципы

1. **Контракты заморожены.** Все крейты общаются только через `moorline-api`
   (трейты, типы, события, IPC, `Core`). Пакет реализует трейт, но не меняет его.
   Изменение `moorline-api` идёт через интегратора (см. CLAUDE.md, «Запрос на изменение интерфейса»).
2. **Ядро не знает про UI.** Ни один крейт ниже `moorline-ui-*`/`moorline-app` не зависит от gpui.
   UI-крейты зависят только от `moorline-api`: бэкенды им не видны даже через Cargo.
3. **Только апстримные библиотеки, без своих форков.** Единственная git-зависимость:
   `wezterm-term`/`termwiz` (на crates.io их нет), пиннится по ревизии и не правится.
4. **Секреты не выходят из vault и ssh.** `Secret` нельзя сериализовать, логировать,
   класть в события, IPC или ответы агентам. Геттеры секретов (`SecretSource`) получает только
   конструктор `moorline-ssh`; в `Core` их нет.
5. **Права агента выбирает человек.** Режим на хост (как в Claude Code), правила allow/ask/deny,
   подтверждение в окне приложения, MAC-цепочка аудита. Агент не может сменить режим или правила.
6. **Ввод агента не попадает в шелл как есть.** Unit, контейнер, образ, путь, `since` и имена переменных
   приходят проверенными типами (`SystemdUnit`, `DockerName`, `ImageRef`, `RemotePath`, `Since`, `EnvName`):
   запрос с синтаксисом шелла не проходит даже десериализацию. Каждое слово команды — через `quote_posix`
   из `moorline_api::shell` (одинаково читается sh, bash, zsh, fish и csh); скрипты login-шелл не читает вовсе:
   они уходят в `/bin/sh` в base64. Файлы и логи читаются через SFTP.

## 2. Стек (проверено: `cargo check --workspace` проходит на Linux и Windows, Rust 1.100.1; на Windows `aws-lc-sys` нужен NASM или `AWS_LC_SYS_PREBUILT_NASM=1`)

| Слой | Библиотека | Версия |
|---|---|---|
| UI | gpui + gpui-component | `=0.3.0` / `1.0` |
| Локализация | rust-i18n (тот же, что у gpui-component) | `4` |
| SSH | russh (aws-lc-rs) | `0.66.2` |
| SFTP | russh-sftp | `4.0` |
| Терминал | wezterm-term + termwiz (git, pinned rev) | `e832d45` |
| Локальный шелл | portable-pty | `0.9` |
| Хранилище | rusqlite (bundled SQLite) | `0.44` |
| Крипта | argon2 (Argon2id), chacha20poly1305 (XChaCha20-Poly1305), hmac + hkdf (аудит), zeroize | `0.6` / `0.11` / `0.13` |
| Ключ устройства | keyring | `4` |
| Импорт | ssh2-config | `0.10` |
| MCP | rmcp (официальный Rust SDK), stdio | `3.16` |
| Схемы | schemars | `1` |
| Async | tokio | `1` |

Синхронизация между устройствами (iroh) — **не в 0.1**, задел в разделе 9.

## 3. Крейты и зависимости

```
                     moorline-api  (контракты: трейты, типы, Core, политика агента, shell)
   ┌──────────┬──────────┬──────────┬──────────┬──────────┬──────────┬──────────┐
  ssh       sftp      forward     vault     config      term      agent     testkit
   └──────────┴──────────┴────┬─────┴──────────┴──────────┴──────────┘    (fakes, fake_core,
                       moorline-core  (open(): Core из реальных бэкендов)  conformance)
                              │
  moorline-ui-term, moorline-ui-panels ── только moorline-api (+ testkit в dev)
  moorline-mcp (lib: IPC server/client; bin: stdio MCP-мост) ── moorline-api
                              │
  moorline-app (bin `moorline`, `--headless-agent`) ── core + ui-* + mcp (+ testkit под feature `fake`)
```

Правила зависимостей:
- Бэкенды (`ssh`, `sftp`, `forward`, `vault`, `config`, `term`, `agent`) зависят **только** от
  `moorline-api` и внешних библиотек. Конструктор каждого бэкенда принимает свою структуру `XDeps`
  из trait-объектов (сигнатуры в PLAN.md). `sftp`/`forward` получают каналы через `SessionManager`.
- Шина событий одна: `broadcast::Sender<CoreEvent>` ёмкостью `EVENT_BUS_CAPACITY` создаёт
  `moorline-core` и передаёт в конструкторы. Подписчик, получивший `Lagged`, пересинхронизируется
  через `list()`/`sessions()`.
- UI-крейты зависят только от `moorline-api` (там лежит `Core`); testkit — dev-зависимость для примеров.
- `moorline-core` — единственное место, где называются конкретные типы бэкендов; от него зависит
  только `moorline-app`.
- Внутри крейта: папка на фичу, один основной тип или трейт на файл, `mod.rs` реэкспортирует
  (пути вида `moorline_api::agent::evaluate` плоские). Образец — `moorline-api`.

| Крейт | Что внутри | Реализует |
|---|---|---|
| `moorline-api` | ids, model, error, event, secret, shell, ssh, sftp, forward, store, settings, interact, term, agent (policy, rules, approval, tools, catalog), ipc, core | — |
| `moorline-ssh` | подключение, auth (agent → ключи → пароль → keyboard-interactive), jump-цепочки, SOCKS/HTTP/ProxyCommand, keepalive, reconnect, known_hosts по `HostId`, shell/exec/direct-tcpip/subsystem/tcpip-forward, свой обработчик agent forwarding | `SessionManager` |
| `moorline-sftp` | SFTP поверх `open_subsystem("sftp")`, атомарная запись, движок передач | `RemoteFsFactory`, `RemoteFs`, `TransferEngine` |
| `moorline-forward` | слушатели L/R, SOCKS5 (CONNECT), счётчики, автостарт, TTL агентских пробросов | `ForwardManager` |
| `moorline-vault` | SQLite-схема + миграции, шифрование записей, keyring, аудит с MAC, настройки агента | `Vault`, `HostStore`, `IdentityStore`, `SecretSource`, `KnownHosts`, `AuditLog` |
| `moorline-config` | импорт `~/.ssh/config`, `settings.toml` | `SshConfigImporter`, `SettingsStore` |
| `moorline-term` | wezterm-term → `TerminalModel`, кодирование ввода, поиск, профили TUI, локальный шелл | `TerminalFactory`, `TuiProfiles`, `LocalShellSpawner` |
| `moorline-agent` | инструменты, классификация вызовов, `evaluate`, подтверждения и гранты, фоновые jobs, парсеры docker/systemd, редакция секретов, канонизация локальных путей | `AgentService` |
| `moorline-mcp` | lib: IPC-сервер (в приложении) и клиент; bin `moorline-mcp`: rmcp stdio-сервер | — |
| `moorline-core` | `open(CoreConfig) -> Core` из реальных бэкендов | — |
| `moorline-testkit` | fake-реализации всех трейтов, `fake_core()`, conformance-тесты, docker-compose sshd, хелперы | все трейты (fake) |
| `moorline-ui-term` | gpui-вью терминала | — |
| `moorline-ui-panels` | gpui-панели | — |
| `moorline-app` | окно, раскладка, тема, палитра, unlock, настройки, режимы агента, лента подтверждений, headless-режим | `Interaction`, `Approver` |

## 4. Потоки данных

**Подключение и терминал**
```
UI: клик по хосту → core.sessions.connect(host, opts) ──► moorline-ssh
   moorline-ssh: HostStore.host() → SecretSource.secret()/private_key()
               → KnownHosts.lookup(host_id) → при новом/изменённом ключе Interaction.confirm_host_key()
   → SessionLease (refcount; после последнего drop — отключение по простою); CoreEvent::SessionState
   реконнект: SessionId тот же, каналы умирают, потребители переоткрывают их по SessionState::Connected
UI: open_shell(lease.id, PtyRequest) → ShellHandle{input, output, exit}
   core.terminals.create(size, scrollback) → Box<dyn TerminalModel> за Mutex
   поток output (Bytes) → advance() кусками ≤ 64 КиБ в отдельной tokio-задаче
   → take_damage()/take_events() → cx.notify() не чаще кадра
   ввод: gpui Keystroke → moorline_api::term::Key → encode_key() → ShellInput::Data
```

**Передача файлов** (`Endpoint::Local|Remote` × `Endpoint::Local|Remote`)
```
TransferEngine.start(spec) → для Remote: свои SSH-соединения на хост (connect с reuse: false,
  Settings::connections_per_host(), по умолчанию 2) → fs(session) (переоткрывает умерший канал)
  параллельность как в FileZilla, только глубже:
    файлы — до Settings::parallel_files() одновременно (по умолчанию 4, до 10);
    соединения — у каждого свой TCP-поток и свой sftp-server, терминал на общей сессии не тормозит;
    файл больше SEGMENTED_FILE_BYTES (64 МиБ) режется на сегменты по этим соединениям;
    внутри файла — конвейер TRANSFER_REQUESTS_IN_FLIGHT × TRANSFER_CHUNK_BYTES (64 × 256 КиБ = 16 МиБ в полёте)
  запись: упорядоченный writer, на диск или на сервер; недокачанное лежит как <имя>.moorline-part
  remote→remote: поток через память этой машины, без временных файлов
  докачка: ConflictPolicy::Resume по размеру и mtime; verify = SHA-256 после копии
  прогресс: CoreEvent::Transfer (active_files — файлы в работе), не чаще 4 раз в секунду на передачу
```

**Агент** (Claude Desktop → сервер)
```
Claude Desktop ─stdio/MCP─► moorline-mcp (rmcp; список инструментов берёт у приложения: ListTools)
   └─ local socket / named pipe, NDJSON, Hello{token} ─► moorline-app (IpcServer)
        └─ AgentService (moorline-agent)
             0. agent::dispatch(service, tool, params): разбор запроса (проверенные типы) и вызов метода
             1. resolve HostRef: id → уникальный label → иначе KError::Ambiguous; Hidden → NotFound
             2. classify(tool, args) → PolicyCall { parts: Remote{host, class, subject, entries} | Local{path, kind, entries} };
                классы структурных действий — их методы class() из moorline-api, P6 классифицирует только текст exec;
                удалённые пути — после realpath на сервере, у копируемой папки — всё содержимое (entries)
             3. evaluate(agent_settings, call) → Allow | Ask{grants, reasons} | Deny
             4. Ask: Approver.request() ≤ approval_timeout_secs, потом withdraw(); Cancel от моста снимает сразу;
                AllowFor/AllowAlways → Grant::into_rule (точное правило с областью того хоста, что спросил)
             5. выполнить через Core; ввод в команды только через moorline_api::shell
             6. обрезать до бюджета, редактировать вывод, NewAuditEntry → AuditLog (HMAC-цепочка)
   Если приложение не запущено: мост читает <config>/moorline/app_path и запускает `moorline --headless-agent`;
   там Approver и Interaction всегда отказывают, vault разблокируется только из keyring.
   GUI при старте шлёт headless-процессу Handover: тот доделывает вызовы, отпускает сокет и выходит.
```

## 5. MCP-интерфейс для агентов

- Транспорт к Claude: **stdio** (так Claude Desktop запускает локальные серверы; MCPB-бандл `.mcpb`
  ставится двойным кликом). Этот же бинарь подключается к Claude Code: `claude mcp add moorline -- moorline-mcp`.
- Спецификация MCP 2026-07-28: сервер без состояния, долгие операции через наши `JobId`/`TransferId`
  (опрос `job_status`/`transfer_status`), а не через server-push. Не использовать устаревшие Roots/Sampling/Logging.
- Имена, описания, JSON-схемы, трейт `AgentService` и маршрутизация `agent::dispatch` порождаются одной таблицей
  (`moorline-api/src/agent/surface/table.rs`). Каталог `agent::tool_catalog()` мост получает у приложения кадром
  `ListTools`, поэтому версии моста и приложения не расходятся в схемах.
- 25 инструментов, порядок фиксирован (`ToolName`), описания короткие, ответы — компактный JSON.

**Режимы** (на хост, выбирает пользователь; по умолчанию для новых хостов — из настроек, изначально «Только чтение»):

| Режим | В UI | Что можно агенту |
|---|---|---|
| `Hidden` | Скрыт | ничего, хост для агента не существует (`NotFound`) |
| `ReadOnly` | Только чтение | только Read |
| `Ask` | Спрашивать | Read; всё остальное — с подтверждением |
| `AutoEdits` | Авто-изменения | Read и Write без вопроса; Exec и Dangerous — с подтверждением. Запись туда, откуда запускается код или где решается вход (`REMOTE_CODE_PATHS`: sudoers, cron, systemd, `~/.ssh`, профили шеллов, каталоги PATH, git-хуки), считается Exec |
| `Bypass` | Без вопросов | всё без вопроса, кроме ask/deny-правил; Dangerous спрашивает, пока включена галка «Опасное спрашивать и в Без вопросов» |

**Классы вызовов** (назначает `moorline-agent`):

| Группа | Инструменты | Класс |
|---|---|---|
| Хосты | `hosts_list`, `host_status` | Read |
| Команды | `exec` | Read — команда из встроенного read-only allowlist; Dangerous — `sudo` или опасный шаблон; иначе Exec |
| | `job_status`, `job_cancel` | Read (только свои job'ы) |
| Файлы | `fs_list`, `fs_read`, `transfer_status` | Read |
| | `fs_write`, `fs_op` (mkdir, rename, chmod, нерекурсивный remove) | Write; рекурсивный remove и setuid/setgid — Dangerous; переименование папки — Exec |
| | `transfer` | источник — Read, приёмник — Write; локальная сторона — по `LocalAccessMode`; у папки проверяется всё содержимое |
| Docker | `docker_ps`, `docker_logs`, `docker_images` | Read |
| | `docker_container_action` | start/restart/pause/unpause — Write; stop/remove — Dangerous |
| | `docker_image_action` | pull/tag — Write; build — Exec; push/remove/prune — Dangerous |
| | `docker_compose` | ps/logs/config — Read; up/pull/restart — Write; down — Dangerous |
| | `docker_image_transfer` | источник — Read, приёмник — Write |
| Система | `service_status`, `logs` | Read |
| | `service_action` | start/restart/reload/enable — Write; stop/disable — Dangerous |
| Порты | `forward_open` | Local/Dynamic на loopback — Write; bind не на loopback и любой `-R` — Dangerous |
| | `forward_list` | Read; `forward_close` — Write, только пробросы этого агента |
| Аудит | `audit_tail` | Read (без записей о скрытых хостах) |

**Правила** — как в Claude Code: `tool` или `tool(pattern)`, действие allow/ask/deny, область
(все, локальные файлы, хост, группа, тег), клиент и срок. Порядок проверки — в доке
`moorline_api::agent::policy`, сравнение — в доке `agent::rules`:
- deny и ask смотрят широко: в путях `\` — разделитель, `.` и `..` убраны (`..` в корне остаётся в корне,
  как у ОС: `/../etc/shadow` — это `/etc/shadow`), регистр не важен; deny и ask на `fs_read`/`fs_write`
  действуют на все файловые инструменты (`fs_list`, `fs_op`, обе стороны `transfer`, `logs` файла);
- allow смотрят узко: только свой инструмент; паттерн с `*` срабатывает только на простой команде
  (без `SHELL_METACHARACTERS` и переводов строк) и на пути без `\`;
- «На 10 мин» и «Всегда для этого» сохраняют точное allow-правило из вопроса (`Decision::Ask { grants }`):
  команда с синтаксисом шелла сравнивается побайтно (в heredoc `<<-` таб и пробел меняют смысл).
- Клиент в правиле — имя, которое MCP-клиент назвал сам: оно сужает грант, но не аутентифицирует.

- Встроенный read-only allowlist (`df -h`, `free -m`, `uptime`, `systemctl status <unit>`, `ss -tlnp`,
  `ps aux`, `journalctl -u <unit> -n <N>`…, с проверкой аргументов) и опасные шаблоны
  (`rm -rf`, `mkfs`, `dd of=`, `shutdown|reboot|poweroff`, `:(){`, `chmod -R 777 /`, `> /dev/sd`,
  `iptables -F`, `userdel`, `DROP DATABASE`) лежат в `moorline-agent/src/policy/`. Это классификация,
  а не граница: границу задают режимы.
- `sudo: true` — только `sudo -n` (без пароля), класс Dangerous.
- **Локальные файлы** (стороны `transfer` на этой машине): `LocalAccessMode` «Спрашивать» (по умолчанию)
  или «Авто». Чувствительные пути спрашивают всегда: `~/.ssh`, `~/.aws`, `~/.kube`, `~/.gnupg`,
  `~/.docker/config.json`, `~/.claude`, конфиг Claude Desktop, rc-файлы шеллов и профиль PowerShell,
  папки автозагрузки, git-хуки, `.env` (`BUILTIN_SENSITIVE_PATHS` плюс `sensitive_paths` пользователя);
  UNC- и device-пути и ADS — `LocalPathKind::Special`. Папки Moorline (конфиг, данные, runtime) и его
  исполняемый файл — `LocalPathKind::Moorline`, агенту недоступны никогда; `vault.sqlite` и `agent.token`
  дополнительно ловит `MOORLINE_SECRET_PATHS`. Списки проверяет `evaluate`, `moorline-agent` только
  канонизирует путь и определяет вид.
- **Копирование папок:** `moorline-agent` заранее обходит дерево и передаёт всё содержимое (`entries`).
  Содержимое может только ужесточить решение: deny/ask-правила, файлы Moorline, чувствительные и код-пути
  проверяются для каждого файла, режим и гранты — по самой папке. Симлинки внутри дерева не разыменовываются.
- Вопрос объясняет себя: `Decision::Ask { reasons }` — опасное действие, ask-правило, чувствительный путь
  (в том числе внутри папки), код-путь.
- Бюджет ответа: 16 КиБ по умолчанию, не больше 48 КиБ (≈12k токенов; лимит MCP-вывода Claude Code
  по умолчанию 25k). `fs_read` читает по строкам (`offset_line`, `max_lines`, по умолчанию 400) и продолжает
  по `next_cursor` без перечитывания файла с начала, `exec` отдаёт голову и хвост вывода, `job_status` — с
  курсорами `stdout_from`/`stderr_from`, списки — до 100 элементов (максимум 500) с `next_cursor`. Все значения
  по умолчанию и лимиты — в `agent::tools::limits`; модель видит их в JSON-схеме числами.
- Редакция: значения, похожие на приватные ключи, токены (`AKIA…`, `ghp_…`, `-----BEGIN … PRIVATE KEY-----`,
  `password=`), заменяются на `«redacted»` в ответах и аудите.
- В комплекте: `packaging/mcpb/manifest.json` (сервер-бинарь `moorline-mcp` для macOS/Windows) и
  `packaging/skill/SKILL.md` — как агенту работать: сначала `host_status`/`logs`, потом действие; большие
  выводы по курсору; не повторять отклонённое без нового запроса пользователя.

## 6. Безопасность

| Угроза | Мера |
|---|---|
| Агент читает ключи | Агенту доступны только `HostRef`; `Secret` не реализует `Serialize`/`Display` (compile-time тест); `SecretSource` только у ssh |
| Prompt injection из логов и файлов, которые читает агент | Режимы по хостам (по умолчанию «Только чтение»); свободный `exec` спрашивает везде, кроме «Без вопросов»; Dangerous спрашивает и там (по умолчанию); deny/ask-правила |
| Shell-инъекция через поля инструментов | Проверенные типы и `quote_posix` из `moorline_api::shell` (внутри кавычек нет `'` и `\`, поэтому fish и csh читают так же, как sh); скрипты — в `/bin/sh` через base64; на Windows-хостах команды не собираются; файлы и логи через SFTP; grep/tail на нашей стороне |
| Обход правила другим инструментом или путём | deny/ask на `fs_read`/`fs_write` покрывают все файловые инструменты; пути сравниваются после realpath на сервере и лексической нормализации, без регистра и с `\` как разделителем |
| Запись, которая равна запуску кода (cron, sudoers, `authorized_keys`, systemd, профили) | `REMOTE_CODE_PATHS`: в «Авто-изменения» такая запись спрашивает, как команда; setuid/setgid — Dangerous; переименование папки — Exec |
| Ключи или `.env` внутри копируемой папки, автозагрузка из скачанной папки | Проверка всего содержимого дерева (`entries`), симлинки внутри не разыменовываются |
| Подмена команды в окне подтверждения | Окно показывает команду целиком, управляющие, bidi- и zero-width-символы — экранированными; точный грант на команду с синтаксисом шелла — побайтный |
| Агент читает или пишет файлы ПК | `LocalAccessMode`, чувствительные пути — всегда вопрос, файлы Moorline (vault, токен, `app_path`, профили) — запрет, канонизация путей (симлинки, junction, регистр, UNC, ADS) |
| Чужие ключи через agent forwarding | Moorline сам обслуживает проброшенный агент: каждая подпись подтверждается в окне (можно «на N минут»); exec/subsystem-каналы forwarding не запрашивают |
| Пробросы как дыра в сеть | Агентские пробросы: loopback — Write, иначе и любой `-R` — Dangerous; TTL; закрыть можно только свои |
| Подмена подтверждения моделью | Подтверждение только в UI приложения, не через MCP elicitation; модель не может нажать кнопку |
| Подтверждение после таймаута клиента | Ожидание не дольше `approval_timeout_secs` (45 с), потом запрос снимается; `Cancel` от моста снимает сразу |
| Чужой процесс в сокете | Сокет 0600 в `$XDG_RUNTIME_DIR`; pipe `moorline-agent-<SID>` с DACL владельца и `FILE_FLAG_FIRST_PIPE_INSTANCE`; мост проверяет SID владельца сервера до отправки токена; токен в `Hello` сравнивается за постоянное время |
| Подмена хоста | known_hosts в vault по `HostId` (без коллизий за разными бастионами), изменение ключа = блокирующее предупреждение |
| Подделка аудита | HMAC-SHA256 на ключе из DEK, голова цепочки в зашифрованном `meta` (ловит обрезку хвоста), `AuditLog::verify()` |
| Кража базы | DEK случайный, обёрнут KEK=Argon2id(master, m=64 МиБ, t=3, p=1; параметры в `meta`); **каждая запись**, не только секреты, — XChaCha20-Poly1305 с отдельным nonce и AAD таблица‖id; «запомнить на устройстве» кладёт DEK в OS keyring |
| OSC 52 / ссылки / уведомления из терминала | Запись в буфер только после вопроса; OSC 8 — только http(s), по Ctrl/Cmd+клик и с показом URL; OSC 9/777 с ограничением частоты |

## 7. UI-концепция

- **Раскладка:** слева колонка как в Termius. Сверху разделы с иконками: SFTP, Ключи, Пробросы,
  Сниппеты, Известные хосты, Журнал; внизу колонки — Настройки. Клик открывает раздел вкладкой
  рабочей области (одна вкладка на раздел: если она открыта, клик переключает на неё), раздел
  активной вкладки подсвечен. Под разделами — «Хосты» с «+» (новый хост, импорт `~/.ssh/config`),
  поиск с фильтром тегов и дерево групп: цвет хоста, точка состояния сессии, режим агента, меню
  хоста (подключиться, SFTP, изменить, режим агента). Колонка сворачивается в иконки: разделы —
  иконками, хосты — цветными инициалами с точкой сессии.
  Разделы: SFTP — две панели на всю вкладку (слева этот компьютер, справа хост последнего
  терминала, обе стороны меняются); Ключи; Пробросы и Сниппеты по всем хостам (сниппет уходит в
  последний терминал); Известные хосты — адрес, хост, тип ключа, отпечаток, «Удалить» с вопросом;
  Журнал — журнал аудита с проверкой цепочки. Редактор хоста и импорт тоже открываются вкладками.
  В центре вкладки и сплиты (до 4×4, перетаскивание вкладок). Справа у вкладок терминала —
  панель текущего хоста: SFTP (стопкой: хост сверху, этот компьютер снизу; хост следует за
  папкой шелла по OSC 7), порты, Docker, логи (журнал юнита или хвост файла), сниппеты;
  переключатель сверху, панель скрывается и, пока скрыта, не строится. Внизу — лента
  подтверждений агента и строка статуса.
- **Клавиатура везде.** В фокусе терминала сочетания, нужные шеллу, уходят в шелл: на Windows и
  Linux это Ctrl+буква (Ctrl+K, Ctrl+T, Ctrl+D…), Alt+буква, Alt+стрелки, Tab и Shift+Tab.
  У каждой команды приложения есть сочетание, которое работает и в терминале: на Windows и
  Linux — Ctrl+Shift или Alt+Shift, на macOS — Cmd; ни одно не занято вью терминала и панелями.
  Вне терминала палитра и быстрое подключение отвечают и на Ctrl+K / Ctrl+T.

  | Команда | Windows, Linux | macOS |
  |---|---|---|
  | Палитра (хосты, команды, разделы, сниппеты) | Ctrl+Shift+K (вне терминала и Ctrl+K) | Cmd+K |
  | Быстрое подключение | Ctrl+Shift+T (вне терминала и Ctrl+T) | Cmd+T |
  | Локальный терминал | Alt+Shift+T | Cmd+Shift+T |
  | Сплит вправо / вниз | Ctrl+Shift+D / Alt+Shift+D | Cmd+D / Cmd+Shift+D |
  | Закрыть панель (с последней — вкладку) | Ctrl+Shift+W | Cmd+Shift+W; вкладку — Cmd+W |
  | Следующая / предыдущая вкладка | Ctrl+Tab / Ctrl+Shift+Tab | Ctrl+Tab / Ctrl+Shift+Tab |
  | Вкладка по номеру (9 — последняя) | Ctrl+1…9 | Cmd+1…9 |
  | Фокус соседней панели сплита | Alt+Shift+стрелки | Cmd+Alt+стрелки |
  | Следующий режим агента для хоста | Ctrl+Shift+A | Cmd+Shift+A |
  | Настройки | Ctrl+, | Cmd+, |
  | Свернуть или развернуть левую колонку | Ctrl+Shift+E | Cmd+Shift+E |
  | Правая панель хоста | Ctrl+Shift+R | Cmd+Shift+R |
  | К запросам агента | Ctrl+Shift+Y | Cmd+Shift+Y |
  | Заблокировать хранилище | Ctrl+Shift+L | Cmd+Shift+L |
  | Разделы: SFTP, Ключи, Пробросы, Сниппеты, Известные хосты, Журнал | Alt+Shift+F, K, P, S, H, J | Cmd+Alt+F, K, P, S, H, J |
  | Новый хост / импорт `~/.ssh/config` | Alt+Shift+N / Alt+Shift+I | Cmd+Alt+N / Cmd+Alt+I |

  Терминал (`moorline-ui-term`): копировать и вставить Ctrl+Shift+C / Ctrl+Shift+V
  (и Ctrl+Insert / Shift+Insert; Ctrl+C копирует, если есть выделение), поиск Ctrl+Shift+F,
  прокрутка Shift+PgUp/PgDn/Home/End и Ctrl+Shift+↑/↓, ответ на вопрос терминала
  Ctrl+Shift+Enter / Ctrl+Shift+Backspace; на macOS — Cmd+C, Cmd+V, Cmd+A, Cmd+Shift+F, Cmd+↑/↓,
  Cmd+Enter, Cmd+Backspace. Панели (`moorline-ui-panels`): Ctrl/Cmd+N новое, Ctrl/Cmd+S сохранить,
  Ctrl/Cmd+R обновить, Esc отмена, стрелки, Enter и Delete в списках, в SFTP ещё F2, F5, F7, F8,
  Backspace, Ctrl/Cmd+A и Ctrl+H (Cmd+Shift+. на macOS).
- **Много серверов сразу:** вкладка показывает цвет хоста и состояние сессии (подключено, переподключается,
  отключено); все вкладки одного хоста делят одно SSH-соединение. Передачи идут в фоне очередью.
- **SFTP:** две панели, каждая — эта машина или любой хост. Перетаскивание между любыми двумя, в том числе
  сервер → сервер (поток через память этой машины, без временных файлов); перетаскивание файла на терминал
  загружает его в текущую папку шелла.
- **Режим агента** виден на вкладке хоста и в строке статуса, меняется кликом и из меню хоста.
  Включить «Без вопросов» можно только через подтверждение.
  «Настройки → Агенты»: режим по умолчанию, доступ к локальным файлам, правила, чувствительные пути,
  галка «Опасное спрашивать и в Без вопросов», таймаут подтверждения, токен, журнал аудита.
- **Модальные окна** только для unlock vault, подтверждения ключа хоста, подтверждений агента и подписи
  через проброшенный агент. Настройки и редактор хоста открываются вкладкой.
- **Низ:** одна строка статуса: сессии, передачи (с прогрессом) и лента действий агента
  с кнопками «Разрешить», «На 10 мин», «Всегда для этого», «Отклонить» (две средние — только если
  `Decision::grantable()`). Под командой — причины вопроса (`reasons`). Если окно свёрнуто, запрос
  дублируется системным уведомлением.
- **Передачи:** очередь внизу показывает активные файлы и общую скорость; «Настройки → Передачи»:
  файлов одновременно (4, до 10) и соединений на хост (2, до 8).
- **Вид:** системный шрифт интерфейса, моноширинный в терминале (по умолчанию JetBrains Mono, лигатуры вкл.),
  один акцентный цвет (меняется), светлая и тёмная темы, настраиваемая плотность. Без градиентов,
  стекла, теней-карточек и эмодзи в интерфейсе. Пустые состояния с одной понятной кнопкой.
- **Тексты** через rust-i18n: каждый UI-крейт держит свои `locales/` (en, ru), язык переключает app.

## 8. Терминал

- `moorline-term` (модель): wezterm-term за трейтом `TerminalModel`, экземпляры создаёт `TerminalFactory`.
  Поддержка: true color, 256 цветов, все виды подчёркиваний, OSC 8, OSC 7 (cwd → SFTP-панель следует),
  OSC 52 (через вопрос), OSC 133 (зоны команд), OSC 9/777 уведомления, Sixel/Kitty/iTerm2-картинки,
  bracketed paste, все режимы мыши, focus events, kitty keyboard protocol, альтернативный экран,
  regex-поиск, выделение (символ/слово/строка/блок), scrollback 100k строк.
- **Потоки:** модель `Send`, но не `Sync`: она лежит за `Mutex`, задача вывода вызывает `advance()`
  кусками не больше 64 КиБ и отпускает замок между кусками, вью читает под тем же замком только при damage.
- **Локальный шелл:** `LocalShellSpawner` (portable-pty) отдаёт тот же `ShellHandle`, что и SSH, с `session = None`.
- `moorline-ui-term` (вью): рисует `visible_lines()` пачками `StyledRun` (лигатуры через шейпинг рана),
  кэш строк по damage, картинки текстурами по `image_id`, курсор с миганием, IME, drag&drop файла → SFTP-загрузка в cwd.
  Ссылки OSC 8 открываются только для http(s) после показа URL; уведомления — не чаще раза в несколько секунд.
- **Оверлей для TUI:** при альтернативном экране `TuiProfiles::active_profile(command, title)` выбирает профиль,
  вью показывает плавающую панель кнопок; кнопка → `encode_button()` → байты в шелл.
  Встроенные профили (`crates/moorline-term/profiles/*.toml`): nano, vim/nvim, htop/btop, less/man, mc, tmux.
  Пользовательские профили в `<config>/moorline/profiles/` перекрывают встроенные.

## 9. Хранилище и данные

- Файлы: `<data_dir>/moorline/vault.sqlite`, `<config_dir>/moorline/settings.toml` (только вид и шрифты),
  `<config_dir>/moorline/agent.token`, `<config_dir>/moorline/app_path` (путь к бинарю `moorline`, пишет
  приложение при каждом старте), `profiles/`.
- SQLite-таблицы (миграции с `PRAGMA user_version`): `meta`, `hosts`, `groups`, `identities`, `secrets`,
  `snippets`, `forwards`, `known_hosts`, `agent_settings`, `audit`. Открыты только `id`, `updated_at`,
  `deleted`; `data` каждой записи — шифротекст XChaCha20-Poly1305 (AAD = таблица‖id‖версия схемы),
  ключевой материал — отдельно в `secrets`. Параметры Argon2 и голова аудита лежат в `meta`.
- Права агента (`AgentSettings`: режим по умолчанию, правила, чувствительные пути) хранятся в vault,
  а не в `settings.toml`: без unlock их не прочитать и не изменить.
- Аудит: `mac = HMAC-SHA256(HKDF(DEK, "moorline-audit"), prev_mac ‖ запись)`; запись идёт под
  `BEGIN IMMEDIATE`, потому что писать могут и GUI, и headless.
- Задел под синхронизацию (0.2, iroh): у каждой записи `id` (UUID), `updated_at`, `deleted` (tombstone) —
  слияние last-write-wins по записи; таблица `audit` не синхронизируется. `ProxyCommand` и
  `startup_command`, пришедшие с другого устройства, выполняются только после подтверждения на этом.

## 10. Что не входит в 0.1

Синхронизация между устройствами, mosh, X11-forwarding, RDP/VNC, serial, мобильные клиенты, плагины,
своя terminfo, MCP Apps-панель в Claude Desktop, автообновление.

### План 0.2

Решения пользователя от 21.12.2026. Порядок пунктов 1 и 2 ещё не выбран.

1. **Синхронизация между устройствами.**
   - Устройства в одной локальной сети находят друг друга и синхронизируются напрямую, через iroh.
     Сопряжение по QR-коду.
   - Relay и постоянного узла на VPS пока нет. iroh умеет relay, его можно добавить без переделки.
   - Слияние записей vault — «последняя запись побеждает» по `id`, `updated_at` и `deleted`:
     эти поля у записей уже есть.
2. **Клиент для Android.**
   - У gpui нет Android, поэтому интерфейс — отдельное приложение поверх общего ядра на Rust:
     `api`, `ssh`, `sftp`, `vault`, модель терминала.
   - Эти крейты не должны тянуть зависимости, которые есть только на десктопе.
3. **Инструменты агента для хостов и ключей.**
   - `host_add` и `host_edit` всегда открывают окно подтверждения. Пароль пользователь вводит сам
     в этом окне.
   - `host_remove` и `key_remove` — класс Dangerous, вопрос задаётся всегда.
   - `key_generate` создаёт ключ в vault и возвращает агенту только публичную часть.
   - Пароли и приватные ключи никогда не проходят через агента и чат (принцип 4): текст чата
     попадает в контекст модели и в логи клиента.
