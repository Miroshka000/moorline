# Moorline — план разработки 0.1.0-beta

Рассчитан на Claude Code на твоём ПК: **до 10 агентов одновременно, до 50 запусков всего**.
Работа идёт четырьмя раундами. Внутри раунда пакеты не пересекаются по файлам, поэтому
агенты не мешают друг другу. Все интерфейсы (контракты v2) уже лежат в `crates/moorline-api`,
компилируются и покрыты тестами; логика, общая для всех (решение по правам агента, глоб правил,
квотирование для шелла, каталог MCP-инструментов), тоже там.

| Раунд | Агентов | Что | Можно начинать, когда |
|---|---|---|---|
| R0 Фундамент | 1 | fakes, `fake_core`, conformance-тесты, тестовый sshd, CI | сразу |
| R1 Пакеты | 10 (собирать одновременно — 4–5) | все крейты по отдельности | R0 слит в `main` |
| R2 Интеграция | 5 параллельно | связать всё, e2e, упаковка, безопасность | R1 слит в `main` |
| R3 Полировка | до 10 параллельно | баги и доводка по областям + релиз | R2 слит в `main` |
| **Итого** | **≈27** | остальные ≈23 запуска — резерв на повторы пакетов, которые не прошли критерии | |

## Как запускать

```bash
# на каждый пакет раунда: своя ветка и свой worktree
git worktree add ../moorline-P1 -b pkg/P1
cd ../moorline-P1 && claude
# первое сообщение агенту:
#   Ты агент пакета P1 проекта moorline. Прочитай CLAUDE.md, ARCHITECTURE.md и раздел P1 в PLAN.md.
#   Доведи пакет до критериев готовности. Работай только в своих путях.
#   В конце напиши docs/reports/P1.md и закоммить в ветку pkg/P1.
```

Слияние после раунда (делаешь сам или отдаёшь первому агенту следующего раунда):
```bash
git checkout main
for b in pkg/P4 pkg/P5 pkg/P1 pkg/P2 pkg/P3 pkg/P6 pkg/P7 pkg/P8 pkg/P10 pkg/P9; do git merge --no-ff $b || break; done
# конфликт бывает только в Cargo.lock: оставить версию main, cargo допишет новое сам
#   git checkout --ours Cargo.lock && cargo check --workspace && git add Cargo.lock && git commit --no-edit
# lock не удалять и generate-lockfile не делать: это заново резолвит всё дерево
# и ломает проверенную связку gpui / gpui-component / russh
cargo check --workspace && cargo test --workspace
```

Ресурсы и окружение:
- Сборка gpui съедает несколько ГБ RAM и все ядра. Одновременно собирайте 4–5 пакетов,
  `CARGO_BUILD_JOBS` ограничивает ядра одной сборки.
- `target/` держите на SSD: если репозиторий на HDD, задайте каждому worktree свой
  `CARGO_TARGET_DIR` на SSD. `sccache` (`RUSTC_WRAPPER=sccache`) делит кэш зависимостей.
- Не-UI пакеты проверяют соседей без gpui:
  `cargo check --workspace --exclude moorline-app --exclude moorline-ui-term --exclude moorline-ui-panels`.
- Windows: `aws-lc-sys` (крипто russh) собирается только с NASM — поставьте NASM или задайте
  `AWS_LC_SYS_PREBUILT_NASM=1` (готовые объекты из самого крейта). Для e2e нужен Docker
  (на Windows — Docker Desktop).

## Конструкторы бэкендов

Каждый бэкенд экспортирует структуру зависимостей и конструктор; I1 собирает их в
`moorline_core::open`. Зависимости — trait-объекты `Arc<dyn …>` из `moorline-api`, шина —
одна `broadcast::Sender<CoreEvent>` (ёмкость `EVENT_BUS_CAPACITY`).

| Пакет | Конструктор | Что получает |
|---|---|---|
| P1 | `SshSessionManager::new(SshDeps)` | `HostStore`, `SecretSource`, `KnownHosts`, `Interaction`, шина |
| P2 | `SftpFsFactory::new(SftpDeps)`, `SftpTransferEngine::new(TransferDeps)` | `SessionManager`, шина; движку ещё `RemoteFsFactory`, `HostStore` |
| P3 | `SshForwardManager::new(ForwardDeps)` | `SessionManager`, `HostStore`, шина |
| P4 | `moorline_vault::open(VaultConfig) -> VaultParts`, `SettingsFile::open(config_dir, шина)`, `OpenSshConfigImporter::new()` | `data_dir`, шина; `VaultParts` = vault, hosts, identities, secrets, known_hosts, audit |
| P5 | `WeztermTerminals::new()`, `TuiProfileSet::load(user_dir)`, `PtyShells::new()` | — |
| P6 | `AgentServiceImpl::new(AgentDeps)` | `HostStore`, `SessionManager`, `RemoteFsFactory`, `TransferEngine`, `ForwardManager`, `AuditLog`, `Approver`, шина, `config_dir`/`data_dir` |

---

## R0 — Фундамент (1 агент)

### P0 foundation
**Владеет:** `crates/moorline-testkit/`, `testenv/`, `.github/workflows/`, `deny.toml`, `rust-toolchain.toml`, корневой `Cargo.toml` (раздел `[workspace.dependencies]`).
**Делает:**
- В `moorline-testkit` fake-реализацию **каждого** трейта из `moorline-api` в памяти: хосты и сессии из фикстур,
  `exec` по таблице «команда → ответ», `RemoteFs` на in-memory дереве, `TransferEngine` с имитацией прогресса,
  `FakeTerminalFactory` (фиксированный экран с цветами, ссылкой, картинкой), локальный шелл-эхо, `SettingsStore` в памяти,
  `ScriptedApprover` (видит `withdraw`), `AutoInteraction` (включая `confirm_agent_signature`).
- `moorline_testkit::fake_core() -> moorline_api::core::Core`.
- **Conformance-тесты** `moorline_testkit::conformance::{host_store, identity_store, known_hosts, audit_log, remote_fs,
  transfer_engine, forward_manager, session_manager}`: async-функции над `&dyn Trait`, задающие поведение
  (NotFound, VaultLocked, Conflict, пагинация, порядок). P0 гоняет их на fakes, P1–P6 — на своих реализациях.
- Заранее в `[workspace.dependencies]`: sha2, hex, base64, hmac, hkdf, tokio-util, tempfile, proptest, insta,
  interprocess, windows-sys, nix (rust-i18n и static_assertions уже там), чтобы пакеты не разъехались по версиям.
- `testenv/docker-compose.yml`: два OpenSSH-сервера (`target-a`, `target-b`) и `bastion` для jump; в `target-a` есть Docker CLI (docker-in-docker) и systemd-заглушка; ключи и пароль тестового пользователя в `testenv/keys/`; на `target-b` есть ещё пользователи с login shell fish и tcsh; на серверах можно включить задержку сети `tc netem` (capability `NET_ADMIN`) для замеров скорости передач. Хелпер `moorline_testkit::env::TestEnv` с адресами.
- `deny.toml` с allowlist лицензий из CLAUDE.md.
- CI `.github/workflows/ci.yml`: Linux/macOS/Windows (на Windows — NASM или `AWS_LC_SYS_PREBUILT_NASM=1`) → `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `cargo deny check licenses`; e2e-джоба только на Linux с `docker compose`; отдельная nightly-джоба для фаззеров (I5).
**Готово, когда:** `cargo test -p moorline-testkit` зелёный (fakes проходят свои conformance-тесты); `fake_core()` создаётся в тесте и `hosts.hosts()` возвращает фикстуры; `docker compose up` поднимает три сервера, по `ssh -p` на них можно зайти тестовым ключом.

---

## R1 — Пакеты (10 агентов параллельно)

Каждый пакет пишет код и unit-тесты против `moorline-testkit`, прогоняет conformance-тесты своих трейтов,
а e2e — против `testenv`, где это есть.

### P1 ssh — `crates/moorline-ssh/`
Реализует `SessionManager` на russh (`SshSessionManager::new(SshDeps)`).
- Auth по порядку: идентичность хоста → ssh-agent (Unix socket / Windows OpenSSH pipe и Pageant) → ключи по умолчанию → пароль → keyboard-interactive (через `Interaction`).
- Сертификаты OpenSSH, rsa-sha2-256/512, проверка ключа хоста через `KnownHosts` (по `HostId`) + `Interaction`.
- Jump-цепочки (рекурсивно, цикл или глубина больше `MAX_JUMP_DEPTH` → `Invalid`), прокси SOCKS5/HTTP CONNECT (пароль — identity из `ProxySpec`)/ProxyCommand.
- `SessionLease` (refcount, отключение после простоя), реконнект под тем же `SessionId` с `SessionState::Reconnecting`.
- Keepalive: TCP keepalive и SSH keepalive (`keepalive_secs`); тихий обрыв определяется по idle-таймауту ≈2.5× интервала; backoff переподключения с jitter на всех попытках, включая максимальную.
- `open_shell`, `exec`/`exec_stream` (cwd и env только через `moorline_api::shell`; таймаут и `RemoteProcess::kill` убивают группу процессов; коды выхода `i32`), `open_direct_tcpip`, `open_subsystem`, `request_remote_forward`.
- Скрипт-обёртку (cwd, env, sudo, группа процессов) login-шелл не разбирает: строка exec вида `/bin/sh -c 'eval "$(echo <base64> | base64 -d)"'` (на macOS `base64 -D`), её одинаково читают sh, bash, zsh, fish и tcsh. Windows-хост (баннер `OpenSSH_for_Windows`): команды, которые надо собирать, → `KError::Unsupported`; `exec` без cwd/env/sudo уходит как есть.
- Agent forwarding только для shell-каналов: свой обработчик `auth-agent@openssh.com` (ключи из `SecretSource`, проксирование в системный агент/Pageant) с `Interaction::confirm_agent_signature` по правилам `AgentSettings`.
**Готово:** e2e против testenv: вход по ключу, паролю и через `bastion`; exec возвращает stdout/stderr/код; shell принимает resize; смена ключа сервера вызывает `confirm_host_key` с `changed_from`; секреты не попадают в `Debug`/логи (тест); `exec` с таймаутом 1 с на `sleep 600` не оставляет `sleep` на сервере; обрыв соединения → `Reconnecting` → `Connected` с тем же `SessionId`; подпись через проброшенный агент спрашивает `confirm_agent_signature`, при `Deny` вход на второй хост не удаётся; корпус инъекций (`test_corpus` из `moorline-api`) в cwd, env и аргументах доходит до команды без изменений у пользователей с bash, fish и tcsh; conformance `session_manager` зелёный.

### P2 sftp — `crates/moorline-sftp/`
Реализует `RemoteFsFactory`, `RemoteFs`, `TransferEngine` на russh-sftp поверх `SessionManager::open_subsystem`.
- Атомарная запись (tmp + rename), `expect_sha256` (несовпадение → `KError::Conflict`), рекурсивные mkdir/remove (симлинки не разворачиваются), переоткрытие канала после реконнекта.
- Движок: очередь, local↔remote и remote↔remote без временных файлов, докачка из `<имя>.moorline-part`, verify, pause/resume/cancel, события прогресса не чаще 4/с с `active_files`.
- Внутри копируемого дерева симлинки не разыменовываются: копируются ссылкой, где обе стороны умеют, иначе пропускаются с пометкой в прогрессе. `preserve` переносит права без setuid/setgid.
- Параллельность как в FileZilla, на трёх уровнях (док `TransferEngine`): до `Settings::parallel_files()` файлов сразу; свои SSH-соединения на хост (`connections_per_host()`, `ConnectOptions { reuse: false }`), файлы больше `SEGMENTED_FILE_BYTES` режутся на сегменты по ним; внутри файла — конвейер `TRANSFER_REQUESTS_IN_FLIGHT × TRANSFER_CHUNK_BYTES`; память ограничена.
**Готово:** e2e: файл 200 МБ туда и обратно совпадает по SHA-256; обрыв на середине + `Resume` докачивает; копия `target-a → target-b` директорией; память процесса при передаче < 64 МБ сверх базовой на каждое соединение; рекурсивное удаление каталога с симлинком наружу не трогает цель, копия такого каталога не копирует цель; при задержке 50 мс (`netem`) 1000 файлов по 100 КиБ копируются минимум в 3 раза быстрее, чем при `parallel_files = 1`, а файл 1 ГиБ по двум соединениям — быстрее, чем по одному (цифры в отчёте); conformance `remote_fs`, `transfer_engine` зелёные.

### P3 forward — `crates/moorline-forward/`
Реализует `ForwardManager`: Local, Remote, Dynamic (SOCKS5 CONNECT: IPv4/IPv6/домен), счётчики соединений и байтов,
автостарт сохранённых пробросов по `SessionState::Connected` (это делает только P3), повторный `-R` после реконнекта,
закрытие по `expires_at`, `created_by` для пробросов агента.
**Готово:** e2e: `-L` к nginx в testenv отдаёт страницу; `-R` пробрасывает локальный эхо-сервер; `curl --socks5-hostname` через `-D` работает; закрытие проброса рвёт активные соединения; проброс с `expires_at` закрывается сам; conformance `forward_manager` зелёный.

### P4 vault + config — `crates/moorline-vault/`, `crates/moorline-config/`
Реализует `Vault`, `HostStore` (включая `agent_settings`), `IdentityStore`, `SecretSource`, `KnownHosts`, `AuditLog`, `SshConfigImporter`, `SettingsStore`.
- Схема и миграции из ARCHITECTURE §9; **каждая запись** шифруется DEK'ом (AAD таблица‖id‖версия), параметры Argon2 в `meta`; keyring «запомнить на устройстве», смена мастер-пароля.
- Аудит: `append(NewAuditEntry)` в `BEGIN IMMEDIATE`, HMAC-SHA256 на ключе `HKDF(DEK, "moorline-audit")`, голова в `meta`, `verify()` → `AuditVerification`.
- Генерация ed25519 ключей, импорт ключей (OpenSSH/PEM/PPK).
- Импорт `~/.ssh/config`: Host, HostName, User, Port, IdentityFile, ProxyJump (inline-хопы → отдельные хосты в превью), ProxyCommand, LocalForward/RemoteForward/DynamicForward, Include, Match → предупреждение.
- `settings.toml`: только вид, шрифты, язык (`Settings`); права агента — в vault.
**Готово:** без мастер-пароля данные не читаются (тест на сырой файл: нет паролей, ключей, адресов, логинов, заметок, сниппетов, env и команд); lock/unlock/смена пароля; `verify()` ловит изменённую запись (`BrokenAt`) и удалённый хвост (`Truncated`); два соединения пишут аудит одновременно, цепочка цела; импорт типового config с jump и пробросами даёт правильные `Host`; conformance `host_store`, `identity_store`, `known_hosts`, `audit_log` зелёные.

### P5 term — `crates/moorline-term/`
Реализует `TerminalFactory` (wezterm-term), `TuiProfiles` и `LocalShellSpawner` (portable-pty, `session = None`).
- Всё из ARCHITECTURE §8 со стороны модели; нормализация в `StyledRun` (склейка одинакового стиля), damage-трекинг, события.
- Кодирование клавиш (обычный режим, DECCKM, kitty keyboard), мыши (X10/SGR/…), вставки, фокуса.
- Профили TUI: парсер TOML, нотация клавиш (`C-o`, `M-x`, `Esc :wq Enter`), встроенные профили nano, vim/nvim, htop/btop, less/man, mc, tmux.
**Готово:** тесты на эталонных потоках (vttest-фрагменты, вывод `ls --color`, `htop`, кадр с Sixel и Kitty-картинкой); поиск по regex находит в scrollback; профиль nano активируется по команде и кнопка «Save» даёт `\x0f`; `advance` 50 МБ кусками по `ADVANCE_CHUNK_BYTES` < 2 с в release; локальный шелл запускается и отдаёт вывод.

### P6 agent — `crates/moorline-agent/`
Реализует `AgentService` (`AgentServiceImpl::new(AgentDeps)`, от `moorline-core` агент не зависит).
- Каждый вызов → `PolicyCall` с `RemoteSubject` по таблице из `agent::policy::call`; классы структурных действий берутся из их методов `class()` (`FsOp`, `ContainerAction`, `ImageAction`, `ComposeAction`, `ServiceAction`, `ForwardKind`), сам P6 классифицирует только текст `exec`: встроенный read-only allowlist (с проверкой аргументов) и опасные шаблоны — в `src/policy/`. Решение — только `moorline_api::agent::evaluate`.
- Локальные пути: канонизация (симлинки, junction, регистр на Windows, `/` как разделитель); UNC/`\\.\`/ADS → `LocalPathKind::Special`; всё внутри настоящих папок Moorline (`dirs::config_dir()`/`data_dir()` + `APP_DIR_NAME`, runtime-папка сокета) и сам исполняемый файл → `LocalPathKind::Moorline`. Списки чувствительных путей проверяет сам `evaluate`.
- Удалённые пути для политики — после SFTP `realpath` (для нового файла — родителя плюс имя), чтобы симлинки и `..` не уводили мимо правил. Переименование папки (`lstat` источника) — класс Exec.
- Копирование папки (`transfer` с `recursive`): до вопроса обойти дерево и передать в `CallPart` всё содержимое (`entries`; локальные — канонизированные, со своим `LocalPathKind`).
- Причины из `Decision::Ask { reasons }` — в `ApprovalRequest::reasons`; `detail` — точная команда или путь.
- Подтверждения: `Approver::request` не дольше `approval_timeout_secs`, затем `withdraw` и `KError::ApprovalTimeout`; `Cancel` из IPC снимает запрос; «На 10 мин» → `Grant::into_rule(Some(client), Some(срок))` из `Decision::Ask { grants }` в памяти, «Всегда» → `into_rule(None, None)` в `AgentSettings`.
- Ввод в команды — только через `moorline_api::shell` (проверенные типы приходят уже в запросах); файлы и логи — через SFTP; grep/tail у себя; бюджеты и значения по умолчанию из `tools::limits`; `fs_read` отдаёт `next_cursor` с байтовым смещением.
- `HostRef`: id → уникальный label → `Ambiguous`; Hidden → NotFound; инструменты без `host` скрывают скрытые хосты; `forward_close` — только свои пробросы; пробросы агента с TTL.
- Jobs: фоновые exec после `background_after_secs`, курсоры `stdout_from`/`stderr_from`, `job_cancel` → `RemoteProcess::kill`.
- Docker/systemd/journal: команды с `--format '{{json .}}'`/`systemctl show`, парсинг в типы `moorline-api::agent`; `docker_image_transfer` как поток `docker save` → `docker load` через `exec_stream`.
- Обрезка и редакция вывода, `NewAuditEntry` на каждый вызов (включая отказы, таймауты и отмены).
**Готово:** корпус инъекций (`'`, `;`, `$()`, переводы строк, ведущий `-`) ни в одном инструменте не выполняет лишнего (e2e: файл-маркер не появляется); классификация покрыта тестом по таблице; локальные пути: UNC, junction, ADS, регистр; таймаут подтверждения снимает запрос из ленты; грант действует только для того же субъекта и клиента; `.env` и `.ssh` внутри загружаемой папки спрашивают и в режиме «Авто»; deny на `fs_read` закрывает тот же файл для `transfer` и `logs`; запись в `/etc/cron.d` в «Авто-изменения» спрашивает; e2e на testenv: `docker_ps`, `docker_logs`, перенос образа `target-a → target-b`, `service_status`; отказ пишется в аудит; редакция ловит тестовые секреты.

### P7 mcp — `crates/moorline-mcp/`, `packaging/mcpb/`, `packaging/skill/`
- lib: `IpcServer` (принимает `Arc<dyn AgentService>`, вызовы маршрутизирует `moorline_api::agent::dispatch`, сокет/pipe, токен в постоянное время, параллельные запросы, `Cancel`, `ListTools` из `tool_catalog()`, `Handover`) и `IpcClient`. Windows: pipe по SID, `FILE_FLAG_FIRST_PIPE_INSTANCE`, DACL владельца, клиент проверяет SID сервера.
- bin `moorline-mcp`: rmcp stdio-сервер; список инструментов берёт у приложения (`ListTools`); `notifications/cancelled` → `Cancel`; если приложения нет — запускает бинарь из `app_path` с `--headless-agent` и ждёт сокет.
- `packaging/mcpb/manifest.json` и скрипт сборки `.mcpb`; `packaging/skill/SKILL.md`; инструкции для Claude Desktop (JSON-конфиг) и Claude Code (`claude mcp add`).
**Готово:** тест: `IpcServer` с fake-`AgentService` ↔ `moorline-mcp` ↔ клиент rmcp: `tools/list` совпадает с `tool_catalog()` (25 инструментов в фиксированном порядке), вызов `hosts_list` проходит; неверный токен отклоняется; `Cancel` снимает висящее подтверждение (`ScriptedApprover` видит `withdraw`); `Handover` освобождает сокет; сокет создаётся с правами 0600 (Unix); второй сервер на том же имени pipe не стартует (Windows).

### P8 ui-term — `crates/moorline-ui-term/`
gpui-вью для любого `TerminalModel` (разрабатывается на `FakeTerminalFactory` из testkit + пример `examples/local_shell.rs` с моделью и локальным шеллом из `moorline-term`, подключённого как dev-dependency).
- Рендер ранов с лигатурами, палитры тем, курсор, картинки, выделение мышью, поиск с подсветкой, Ctrl/Cmd+клик по ссылкам (только http(s), с показом URL), уведомления с ограничением частоты, IME, вставка с предупреждением о многострочной, оверлей кнопок TUI, перетаскивание файлов (событие наружу).
- Модель за `Mutex`, `advance` кусками по `ADVANCE_CHUNK_BYTES`; тексты через rust-i18n (свои `locales/`).
**Готово:** пример запускает локальный шелл, `vim`, `htop`, `nano` с оверлеем; прокрутка 100k строк без подвисаний; скриншоты в `docs/reports/P8/`.

### P9 app-shell — `crates/moorline-app/`
Окно и всё, что вокруг панелей и терминала; в R1 работает на `fake_core()` (feature `fake`).
- Тема (светлая/тёмная, акцент, плотность), шрифты, раскладка из ARCHITECTURE §7, вкладки и сплиты (Ctrl+Tab / Ctrl+Shift+Tab, Ctrl/Cmd+1…9; на вкладке цвет хоста и состояние сессии), сайдбар хостов, палитра Ctrl/Cmd+K, экран unlock/создания vault, вкладка настроек, строка статуса, `--headless-agent` без окна, язык (`rust_i18n::set_locale`).
- Режимы агента: индикатор на вкладке хоста и в строке статуса, смена кликом, из меню и по Ctrl/Cmd+Shift+A; «Без вопросов» — только через подтверждение. «Настройки → Агенты»: режим по умолчанию, `LocalAccessMode`, редактор правил (`PermissionRule::parse`), чувствительные пути, галка «Опасное спрашивать и в Без вопросов», таймаут, токен, журнал аудита.
- «Настройки → Передачи»: файлов одновременно и соединений на хост (`Settings::transfer_parallel_files`, `transfer_connections_per_host`).
- Лента подтверждений (`Approver` на gpui, с `withdraw`): «Разрешить», «На 10 мин», «Всегда для этого», «Отклонить» (две средние — только если `ApprovalRequest::grantable`); под командой причины (`reasons`); `detail` целиком (прокрутка, без обрезки), управляющие, bidi- и zero-width-символы экранированы; системное уведомление, когда окно свёрнуто. Диалоги `Interaction`, включая подпись через проброшенный агент.
- При старте пишет `app_path` и, если сокет держит headless-процесс, шлёт ему `Handover`.
- Встраивает `moorline-ui-term` и `moorline-ui-panels` через их публичные конструкторы (договорённость ниже).
**Готово:** на `fake_core()` проходит сценарий: создать vault → увидеть хосты → открыть терминал (fake) → сплит → палитра → сменить режим хоста, включить «Без вопросов» с подтверждением → добавить правило → подтвердить запрос агента из `ScriptedApprover` (с `grantable` и без; команда с `\u{202e}` и переводом строки видна экранированной); скриншоты обеих тем в `docs/reports/P9/`.

### P10 ui-panels — `crates/moorline-ui-panels/`
Панели на `fake_core()`: редактор хоста (включая jump, прокси с паролем-identity, режим агента и agent forwarding), SFTP (две панели, каждая — эта машина или любой хост; drag&drop между любыми двумя, в том числе сервер → сервер через `TransferEngine`; очередь передач), пробросы, Docker (контейнеры, образы, логи), сниппеты с переменными, мастер импорта `~/.ssh/config` с предпросмотром, менеджер ключей (генерация, импорт, копирование публичного ключа). Тексты через rust-i18n (свои `locales/`).
**Готово:** каждая панель открывается в примере `examples/gallery.rs` на fake-данных и выполняет основные действия, включая перетаскивание файла между двумя fake-хостами; скриншоты в `docs/reports/P10/`.

**Договорённость UI-крейтов (чтобы P8, P9, P10 не ждали друг друга):** каждый вью — `pub struct X` с
`pub fn new(core: moorline_api::core::Core, /* нужные id */, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> Self`
и `impl gpui::Render`. Наружу события через `gpui::EventEmitter<XEvent>`. P9 только создаёт их через `cx.new(|cx| X::new(...))`.
Общие цвета и размеры берутся из темы gpui-component, своих токенов UI-крейты не заводят (их задаёт P9 в теме).

---

## R2 — Интеграция (5 агентов параллельно)

Перед стартом все ветки R1 слиты в `main`.

| Пакет | Владеет | Делает | Готово, когда |
|---|---|---|---|
| **I1 core-wiring** | `crates/moorline-core/` | `moorline_core::open(CoreConfig)`: шина `EVENT_BUS_CAPACITY`, `XDeps` всех бэкендов, разблокировка из keyring | `moorline-core` e2e на testenv: unlock → connect → exec → sftp → forward |
| **I2 app-integration** | `crates/moorline-app/`, `crates/moorline-ui-*` | Перевести UI с fake на `moorline_core::open`, сценарии из R1 на настоящих серверах, производительность терминала | сценарий «добавить хост → терминал → SFTP-передача → проброс» вручную по чек-листу `docs/qa/manual.md` |
| **I3 agent-e2e** | `crates/moorline-agent/`, `crates/moorline-mcp/`, `packaging/` | Связка Claude Desktop/Claude Code → мост → приложение и headless, `.mcpb`, `Cancel`, `ListTools`, `Handover`, таймаут подтверждения | Claude Code с `claude mcp add` выполняет на testenv: статус хоста, логи, перенос файла, перенос образа; подтверждение появляется в приложении и снимается по таймауту |
| **I4 release-eng** | `.github/`, `packaging/` (кроме mcpb), `README.md` | Сборки и артефакты на 3 ОС (cargo-packager: dmg, msi, AppImage/deb), NASM в Windows-сборке, README с установкой | Зелёный CI на трёх ОС, артефакты скачиваются из Actions |
| **I5 security** | `docs/security/`, тесты в любых крейтах (только `tests/`) | Аудит утечек секретов (логи, события, IPC, аудит); корпус инъекций по всем инструментам; пробросы, локальные пути, agent forwarding; фаззинг IPC-кадров и `advance()` | Отчёт без открытых критичных находок, фаззеры в nightly-джобе CI на 5 минут |

## R3 — Полировка и релиз (до 10 агентов)

Раунд состоит из баг-баша по областям (SSH и пробросы, SFTP, терминал, UI-оболочка, панели, агент/MCP,
vault, Windows, macOS) и одного финального агента **R3-release**: версия `0.1.0-beta.1`, CHANGELOG,
теги не ставит (это делаешь ты). Каждый агент области берёт issues из `docs/qa/bugs.md` по своей области,
чинит в своих путях и обновляет чек-лист.

## Резерв (≈23 запуска)

Если пакет не прошёл критерии, его перезапускают с тем же разделом плана и отчётом прошлого агента.
Изменения `moorline-api` между раундами делает один агент-интегратор (запрос в `docs/interface-requests/`).
