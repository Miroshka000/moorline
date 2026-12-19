# Moorline — план разработки 0.1.0-beta

Рассчитан на Claude Code на твоём ПК: **до 10 агентов одновременно, до 50 запусков всего**.
Работа идёт четырьмя раундами. Внутри раунда пакеты не пересекаются по файлам, поэтому
агенты не мешают друг другу. Все интерфейсы уже лежат в `crates/moorline-api` и компилируются.

| Раунд | Агентов | Что | Можно начинать, когда |
|---|---|---|---|
| R0 Фундамент | 1 | fake-реализации, тестовый sshd, CI | сразу |
| R1 Пакеты | 10 параллельно | все крейты по отдельности | R0 слит в `main` |
| R2 Интеграция | 5 параллельно | связать всё, e2e, упаковка, безопасность | R1 слит в `main` |
| R3 Полировка | до 10 параллельно | баги и доводка по областям + релиз | R2 слит в `main` |
| **Итого** | **≈27** | остальные ≈23 запуска — резерв на повторы пакетов, которые не прошли критерии | |

## Как запускать

```bash
# один раз
git init && git add -A && git commit -m "moorline: architecture and contracts"
docker compose -f testenv/docker-compose.yml up -d   # появится после R0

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
# конфликт бывает только в Cargo.lock: удали его, `cargo generate-lockfile`, закоммить
cargo check --workspace && cargo test --workspace
```

Диск: у каждого worktree свой `target/` (UI-крейты с gpui тянут несколько ГБ). На 10 параллельных
нужно ~40–60 ГБ; можно поставить `sccache` и `RUSTC_WRAPPER=sccache`, чтобы делить кэш.
Для e2e-тестов нужен Docker (на Windows — Docker Desktop).

---

## R0 — Фундамент (1 агент)

### P0 foundation
**Владеет:** `crates/moorline-testkit/`, `crates/moorline-core/` (только `fake`), `testenv/`, `.github/workflows/`, `deny.toml`, `rust-toolchain.toml`, корневой `Cargo.toml` (раздел `[workspace.dependencies]`).
**Делает:**
- В `moorline-testkit` fake-реализацию **каждого** трейта из `moorline-api` в памяти: хосты и сессии из фикстур,
  `exec` по таблице «команда → ответ», `RemoteFs` на in-memory дереве, `TransferEngine` с имитацией прогресса,
  `FakeTerminalModel` (рисует фиксированный экран с цветами, ссылкой, картинкой), `ScriptedApprover`, `AutoInteraction`.
- `Core::fake()` в `moorline-core`, собирающий `Core` из этих fake.
- `testenv/docker-compose.yml`: два OpenSSH-сервера (`target-a`, `target-b`) и `bastion` для jump; в `target-a` есть Docker CLI (docker-in-docker) и systemd-заглушка; ключи и пароль тестового пользователя в `testenv/keys/`. Хелпер `moorline_testkit::env::TestEnv` с адресами.
- `deny.toml` для cargo-deny со списком разрешённых лицензий из CLAUDE.md.
- CI `.github/workflows/ci.yml`: Linux/macOS/Windows → `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `cargo deny check licenses`; e2e-джоба только на Linux с `docker compose`.
**Готово, когда:** `cargo test -p moorline-testkit` зелёный; `Core::fake()` создаётся в тесте и `hosts.hosts()` возвращает фикстуры; `docker compose up` поднимает три сервера, по `ssh -p` на них можно зайти тестовым ключом.

---

## R1 — Пакеты (10 агентов параллельно)

Каждый пакет пишет код и unit-тесты против `moorline-testkit`, а e2e против `testenv`, где это есть.

### P1 ssh — `crates/moorline-ssh/`
Реализует `SessionManager` на russh.
- Auth по порядку: идентичность хоста → ssh-agent (Unix socket / Windows OpenSSH pipe и Pageant) → ключи по умолчанию → пароль → keyboard-interactive (через `Interaction`).
- Сертификаты OpenSSH, rsa-sha2-256/512, проверка ключа хоста через `KnownHosts` + `Interaction`.
- Jump-цепочки любой длины (direct-tcpip через предыдущий хоп), прокси SOCKS5/HTTP CONNECT/ProxyCommand.
- Переиспользование сессии, keepalive, автопереподключение с `SessionState::Reconnecting`.
- `open_shell`, `exec` (таймаут, обрезка, коды выхода, сигналы), `exec_stream`, `open_direct_tcpip`, `open_subsystem`, `request_remote_forward`, agent forwarding.
**Готово:** e2e против testenv: вход по ключу, паролю и через `bastion`; exec возвращает stdout/stderr/код; shell принимает resize; смена ключа сервера вызывает `confirm_host_key` с `changed_from`; секреты не попадают в `Debug`/логи (тест).

### P2 sftp — `crates/moorline-sftp/`
Реализует `RemoteFsFactory`, `RemoteFs`, `TransferEngine` на russh-sftp поверх `SessionManager::open_subsystem`.
- Атомарная запись (tmp + rename), `expect_sha256`, рекурсивные mkdir/remove.
- Движок: очередь, параллельные чанки с ограничением памяти, local↔remote и remote↔remote без временных файлов, докачка, verify, pause/resume/cancel, события прогресса не чаще 4/с.
**Готово:** e2e: файл 200 МБ туда и обратно совпадает по SHA-256; обрыв на середине + `Resume` докачивает; копия `target-a → target-b` директорией; память процесса при передаче < 64 МБ сверх базовой.

### P3 forward — `crates/moorline-forward/`
Реализует `ForwardManager`: Local, Remote, Dynamic (SOCKS5 CONNECT: IPv4/IPv6/домен), счётчики соединений и байтов, автостарт сохранённых пробросов при подключении хоста.
**Готово:** e2e: `-L` к nginx в testenv отдаёт страницу; `-R` пробрасывает локальный эхо-сервер; `curl --socks5-hostname` через `-D` работает; закрытие проброса рвёт активные соединения.

### P4 vault + config — `crates/moorline-vault/`, `crates/moorline-config/`
Реализует `Vault`, `HostStore`, `CredentialStore`, `KnownHosts`, `AuditLog`, `SshConfigImporter`.
- Схема и миграции из ARCHITECTURE §9, шифрование из §6, keyring «запомнить на устройстве», смена мастер-пароля.
- Генерация ed25519 ключей, импорт ключей (OpenSSH/PEM/PPK), хэш-цепочка аудита.
- Импорт `~/.ssh/config`: Host, HostName, User, Port, IdentityFile, ProxyJump, ProxyCommand, LocalForward/RemoteForward/DynamicForward, Include, Match → предупреждение.
- `settings.toml` (шрифт, тема, плотность, политика по умолчанию для агентов).
**Готово:** без мастер-пароля данные не читаются (тест на сырой файл: нет открытых паролей и ключей); lock/unlock/смена пароля; `verify()` ловит изменённую запись аудита; импорт типового config с jump и пробросами даёт правильные `Host`.

### P5 term — `crates/moorline-term/`
Реализует `TerminalModel` на wezterm-term и `TuiProfiles`.
- Всё из ARCHITECTURE §8 со стороны модели; нормализация в `StyledRun` (склейка одинакового стиля), damage-трекинг, события.
- Кодирование клавиш (обычный режим, DECCKM, kitty keyboard), мыши (X10/SGR/…), вставки, фокуса.
- Профили TUI: парсер TOML, нотация клавиш (`C-o`, `M-x`, `Esc :wq Enter`), встроенные профили nano, vim/nvim, htop/btop, less/man, mc, tmux.
**Готово:** тесты на эталонных потоках (vttest-фрагменты, вывод `ls --color`, `htop`, кадр с Sixel и Kitty-картинкой); поиск по regex находит в scrollback; профиль nano активируется по команде и кнопка «Save» даёт `\x0f`; `advance` 50 МБ вывода < 2 с в release.

### P6 agent — `crates/moorline-agent/`
Реализует `AgentService`. Конструктор `AgentServiceImpl::new(deps: AgentDeps)`, где `AgentDeps` — структура в самом `moorline-agent` из `Arc<dyn HostStore/SessionManager/RemoteFsFactory/TransferEngine/ForwardManager/AuditLog/Approver>` и `broadcast::Sender<CoreEvent>` (от `moorline-core` агент не зависит, иначе цикл).
- Разрешение `HostRef`, политика (`needs_approval` + опасные шаблоны exec), `Approver`, временные разрешения.
- Jobs: фоновые exec после `background_after_secs`, хвосты вывода, отмена.
- Docker/systemd/journal: команды с `--format '{{json .}}'`/`systemctl show`, парсинг в типы `moorline-api::agent`; `docker_image_transfer` как поток `docker save` → `docker load` через `exec_stream`.
- Обрезка и редакция вывода, запись `AuditEntry` на каждый вызов (включая отказы).
**Готово:** таблица политики покрыта тестом на все сочетания; e2e на testenv: `docker_ps`, `docker_logs`, перенос образа `target-a → target-b`, `service_status`; отказ `ReadOnly` пишется в аудит; редакция ловит тестовые секреты.

### P7 mcp — `crates/moorline-mcp/`, `packaging/mcpb/`, `packaging/skill/`
- lib: `IpcServer` (принимает `Arc<dyn AgentService>`, сокет/pipe, токен, параллельные запросы) и `IpcClient`.
- bin `moorline-mcp`: rmcp stdio-сервер; инструменты строго по `ToolName`, схемы из `JsonSchema` запросов, описания по 1–2 строки; при отсутствии приложения запускает `moorline --headless-agent` и ждёт сокет.
- `packaging/mcpb/manifest.json` и скрипт сборки `.mcpb`; `packaging/skill/SKILL.md`; инструкции для Claude Desktop (JSON-конфиг) и Claude Code (`claude mcp add`).
**Готово:** тест: `IpcServer` с fake-`AgentService` ↔ `moorline-mcp` ↔ клиент rmcp: `tools/list` выдаёт 25 инструментов в фиксированном порядке, вызов `hosts_list` проходит; неверный токен отклоняется; сокет создаётся с правами 0600 (Unix).

### P8 ui-term — `crates/moorline-ui-term/`
gpui-вью для любого `TerminalModel` (разрабатывается на `FakeTerminalModel` из testkit + пример `examples/local_shell.rs` с portable-pty и моделью из `moorline-term`, подключённой как dev-dependency).
- Рендер ранов с лигатурами, палитры тем, курсор, картинки, выделение мышью, поиск с подсветкой, Ctrl/Cmd+клик по ссылкам, IME, вставка с предупреждением о многострочной, оверлей кнопок TUI, перетаскивание файлов (событие наружу).
**Готово:** пример запускает локальный шелл, `vim`, `htop`, `nano` с оверлеем; прокрутка 100k строк без подвисаний; скриншоты в `docs/reports/P8/`.

### P9 app-shell — `crates/moorline-app/`
Окно и всё, что вокруг панелей и терминала; работает на `Core::fake()`.
- Тема (светлая/тёмная, акцент, плотность), шрифты, раскладка из ARCHITECTURE §7, вкладки и сплиты, сайдбар хостов, палитра Ctrl/Cmd+K, экран unlock/создания vault, вкладка настроек (включая «Агенты»: политика по умолчанию, токен, журнал аудита), строка статуса, лента подтверждений агента (`Approver` на gpui), диалоги `Interaction`, режим `--headless-agent` без окна.
- Встраивает `moorline-ui-term` и `moorline-ui-panels` через их публичные конструкторы (договорённость ниже).
**Готово:** на `Core::fake()` проходит сценарий: создать vault → увидеть хосты → открыть терминал (fake) → сплит → палитра → подтвердить запрос агента из `ScriptedApprover`; скриншоты обеих тем в `docs/reports/P9/`.

### P10 ui-panels — `crates/moorline-ui-panels/`
Панели на `Core::fake()`: редактор хоста (включая jump, прокси, политику агента), SFTP (две панели, локальная/удалённая, drag&drop, очередь передач), пробросы, Docker (контейнеры, образы, логи), сниппеты с переменными, мастер импорта `~/.ssh/config` с предпросмотром, менеджер ключей (генерация, импорт, копирование публичного ключа).
**Готово:** каждая панель открывается в примере `examples/gallery.rs` на fake-данных и выполняет основные действия; скриншоты в `docs/reports/P10/`.

**Договорённость UI-крейтов (чтобы P8, P9, P10 не ждали друг друга):** каждый вью — `pub struct X` с
`pub fn new(core: moorline_core::Core, /* нужные id */, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> Self`
и `impl gpui::Render`. Наружу события через `gpui::EventEmitter<XEvent>`. P9 только создаёт их через `cx.new(|cx| X::new(...))`.
Общие цвета и размеры берутся из темы gpui-component, своих токенов UI-крейты не заводят (их задаёт P9 в теме).

---

## R2 — Интеграция (5 агентов параллельно)

Перед стартом все ветки R1 слиты в `main`.

| Пакет | Владеет | Делает | Готово, когда |
|---|---|---|---|
| **I1 core-wiring** | `crates/moorline-core/` | `Core::open(CoreConfig)` с реальными бэкендами, автостарт пробросов, разблокировка из keyring | `moorline-core` e2e на testenv: unlock → connect → exec → sftp → forward |
| **I2 app-integration** | `crates/moorline-app/`, `crates/moorline-ui-*` | Перевести UI с fake на `Core::open`, сценарии из R1 на настоящих серверах, производительность терминала | сценарий «добавить хост → терминал → SFTP-передача → проброс» вручную по чек-листу `docs/qa/manual.md` |
| **I3 agent-e2e** | `crates/moorline-agent/`, `crates/moorline-mcp/`, `packaging/` | Связка Claude Desktop/Claude Code → мост → приложение и headless, `.mcpb` | Claude Code с `claude mcp add` выполняет на testenv: статус хоста, логи, перенос файла, перенос образа; подтверждение появляется в приложении |
| **I4 release-eng** | `.github/`, `packaging/` (кроме mcpb), `README.md` | Сборки и артефакты на 3 ОС (cargo-packager: dmg, msi, AppImage/deb), README с установкой | Зелёный CI на трёх ОС, артефакты скачиваются из Actions |
| **I5 security** | `docs/security/`, тесты в любых крейтах (только `tests/`) | Аудит утечек секретов (логи, события, IPC, аудит), фаззинг IPC-кадров и `advance()`, проверка политики | Отчёт без открытых критичных находок, фаззеры в CI на 5 минут |

## R3 — Полировка и релиз (до 10 агентов)

Раунд состоит из баг-баша по областям (SSH и пробросы, SFTP, терминал, UI-оболочка, панели, агент/MCP,
vault, Windows, macOS) и одного финального агента **R3-release**: версия `0.1.0-beta.1`, CHANGELOG,
теги не ставит (это делаешь ты). Каждый агент области берёт issues из `docs/qa/bugs.md` по своей области,
чинит в своих путях и обновляет чек-лист.

## Резерв (≈23 запуска)

Если пакет не прошёл критерии, его перезапускают с тем же разделом плана и отчётом прошлого агента.
Изменения `moorline-api` между раундами делает один агент-интегратор (запрос в `docs/interface-requests/`).
