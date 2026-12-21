# Баги перед полировкой (R3)

Дата: 2026-12-21. Объект: `main` на `84bf4b6`, Windows 11 (x86_64). macOS и Linux здесь не проверялись.

Как проверено:
- `cargo build --release --workspace` — собралось (6 мин 45 с).
- `cargo test --workspace` — 1040 прошло, 0 упало (116 ignored).
- `MOORLINE_TESTENV_PROJECT=moorline cargo test --workspace -- --ignored` против testenv — 116 из 116 прошло.
- `cargo test -p moorline-term --release --test throughput -- --ignored`: прошёл, но только по лучшему
  из трёх прогонов (2,34 с / 2,27 с / 1,90 с при бюджете 2 с), см. TERM-1.
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — чисто; `cargo fmt --all --check` — чисто.
  Cargo предупреждает о неиспользуемых workspace-зависимостях (CI-7).
- `docs/qa/manual.md`, автоматизируемая часть, на release-бинарях с пустыми папками пользователя:
  `moorline-mcp --help/--version/--bogus`; `moorline --headless-agent`; мост MCP через тестовый
  stdio-клиент (initialize, tools/list — 25 инструментов, tools/call); передача сокета из headless в
  окно (раздел 4.3); автозапуск headless мостом по `app_path` (4.2); окно запускается и закрывается
  по WM_CLOSE с кодом 0. Снимков экрана нет. Папку `%APPDATA%\moorline`, созданную проверкой, я убрал.
- Код по областям и каждое замечание независимых проверок R0–R2 сверены с текущим `main`.
- Не запускалось: `cargo deny` (не установлен), ручной сценарий в окне, живой Claude Code, сборка DMG/MSI.

## Итог R3 (после слияния пакетов R3)

Отметки у каждой записи ниже. Подробности — `docs/qa/fixed/*.md`.

- Исправлено: 51 запись (SSH 17, SFTP 5, APP 4, PAN 3 с PAN-1 на адаптере, MCP 13, VLT 1, CI 8).
- Частично или адаптером: SSH-20, SFTP-3, TERM-1, TERM-2, APP-8, MCP-3, MCP-4, MCP-17, CI-9.
- Открыто: SSH-5 (ограничение), SSH-18 (решение), TERM-3, APP-5, PAN-2 (скриншоты — пользователю),
  APP-6, APP-7 (moorline-core), MCP-5 (API).

Найдено и исправлено в R3 сверх списка:
- **SFTP-7.** Рекурсивное удаление шло по поддельному имени `../x` из листинга (`fs/tree.rs`).
- **TERM-4.** Новый шелл наследовал режимы убитого полноэкранного приложения (alt screen, мышь, kitty).
- **TERM-5.** Невидимые символы (U+2028/9, теги, заполнители) проходили в вопросы и заголовки.
- **APP-9.** «Заблокировать vault» не работал при запомненном ключе: экран unlock сам читал keyring.
- **APP-10.** После переполнения шины окно могло показывать рабочую область при запертом vault.
- **PAN-5.** Панель логов после обрыва сессии не читала до закрытия.
- **PAN-6.** SFTP: `~` и относительные пути после обрыва сессии давали «Соединение прервано».
- **PAN-7.** Docker: неверное имя образа стирало введённый текст.
- **MCP-18.** Мост ждал до 150 с держателя endpoint, который молчит на `Hello`.
- **VLT-2.** Неудачное сохранение `settings.toml` оставляло временный файл.
- **VLT-3.** Второй неразбираемый `settings.toml` затирал первую сохранённую копию.
- **CI-10.** Упавший тест мог оставить netem на общем testenv (`env::Netem` снимает в `Drop`).

Найдено в R3 и не исправлено:
- **PAN-8.** `logs/log_source.rs::tail_lines` теряет первую строку при `offset > 0`, даже если
  чтение начато с начала строки (файлы больше 256 КБ).
- **PAN-9.** mkdir/rename/delete в SFTP-панели на оборванной сессии падают один раз (повтора нет).
- **VLT-4.** Если неразбираемый `settings.toml` не удалось отложить, следующее сохранение его затрёт.
- **CI-11.** Наборы `conformance::approver`/`interaction` не прогоняются на `ApprovalBroker`,
  `InteractionBroker` (moorline-app) и `Refusing*` (moorline-core).
- **SSH-21.** Тестовые менеджеры сессий в `moorline-forward` и `moorline-sftp` по `reuse: true`
  ещё отдают выделенные сессии (`FakeSessionManager` в testkit уже поправлен).

Формат записи: **ID. Заголовок** (источник), затем шаги, ожидание, факт и файл. «Проверка Px» —
замечание независимой проверки пакета, которое подтвердилось на `main`. «По коду» — найдено чтением
кода, без запуска.

---

## ssh-forward

**SSH-1. Окно подписи через проброшенный агент может показать чужой destination** (проверка P1, security) — **исправлено в R3**
- Шаги: процесс на хосте с пробросом агента присылает `session-bind@openssh.com` доверенного хоста
  (его можно получить своим KEX с этим хостом), затем `SIGN_REQUEST` для другой сессии.
- Ожидание: destination показывается, только если `session_id` (и host key для hostbound) в
  данных подписи совпадает с последним проверенным bind, иначе — `None`.
- Факт: `request.data` не разбирается, destination берётся из последнего bind. Повторный
  невалидный bind оставляет прежний destination. По коду.
- Файл: `crates/moorline-ssh/src/agent_forward/server.rs` (`answer`, `sign`, `verified_destination`).

**SSH-2. Простой сессии считается от первого отпускания аренды** (проверка P1) — **исправлено в R3**
- Шаги: connect с reuse, отпустить аренду, за `idle` взять и отпустить её снова.
- Ожидание: сессия закрывается через `limit` после последнего отпускания.
- Факт: `idle()` спит `limit` от первого отпускания, и сессия закрывается раньше срока.
  Следующий connect переподключается и может снова спросить пароль. По коду.
- Файл: `crates/moorline-ssh/src/manager/supervisor.rs:46` (`idle`), `manager/lease.rs`.

**SSH-3. Вход через системный агент без таймаута** (проверка P1) — **исправлено в R3 (зависшая подпись агента без автотеста)**
- Шаги: системный агент (Pageant, ssh-agent) не отвечает на `request_identities` или на подпись,
  либо сервер замолкает на шаге publickey.
- Ожидание: connect завершается ошибкой по таймауту.
- Факт: `request_identities()` вызывается без `LIST_TIMEOUT`. Вход целиком обёрнут в
  `clock.human()`, бюджет при этом не тикает, и connect висит бесконечно. По коду.
- Файл: `crates/moorline-ssh/src/auth/agent.rs:24, 63-80`, `connect/clock.rs:29`.

**SSH-4. connect(reuse: true) может отдать выделенную сессию передач** (проверка P1) — **исправлено в R3; conformance testkit поправлен интегратором**
- Шаги: P2 открывает соединение с `reuse: false`, затем терминал подключается с `reuse: true`.
- Ожидание: терминал получает общую сессию, а не TCP-поток передачи (ARCHITECTURE).
- Факт: `reusable()` выбирает любую Connected-сессию хоста. По коду.
- Файл: `crates/moorline-ssh/src/manager/inner.rs:80`.

**SSH-5. Таймаут exec и kill работают только через SSH `signal`** (проверка P1) — **открыто: ограничение записано в `exec/process.rs`**
- Шаги: exec с `timeout_secs` на OpenSSH < 7.9, Dropbear или аккаунте с forced command.
- Ожидание: процесс на сервере остановлен.
- Факт: без поддержки `signal` остаётся только close, и `sleep 600` продолжает жить. Запасного пути
  через PGID нет, ограничение нигде не записано. По коду.
- Файл: `crates/moorline-ssh/src/exec/process.rs:20`.

**SSH-6. Proxy у jump-хоста и у хопов после первого молча игнорируется** (проверка P1) — **исправлено в R3**
- Шаги: у jump-хоста заданы и `jump_hosts`, и `proxy`, либо proxy есть у второго хопа цепочки.
- Ожидание: `Invalid` с понятным текстом (как для целевого хоста).
- Факт: проверка есть только для цели в `expand()`, в `visit()` её нет. Proxy применяется
  только перед первым хопом. По коду.
- Файл: `crates/moorline-ssh/src/connect/chain.rs:11-50`, `connect/establish.rs:121`.

**SSH-7. Вопросы о подписи не сериализуются по хосту** (проверка P1) — **исправлено в R3**
- Шаги: две сессии к одному хосту с пробросом агента одновременно просят подпись.
- Ожидание: не больше одного вопроса на хост за раз (так написано в отчёте P1).
- Факт: мьютекс `asking` живёт в `ForwardedAgent`, а он создаётся на каждое соединение. По коду.
- Файл: `crates/moorline-ssh/src/agent_forward/server.rs:41,128`, `connect/establish.rs:217`.

**SSH-8. Брошенный RemoteForwardListener держит маршрут и сессию** (проверка P1) — **исправлено в R3**
- Шаги: получить listener от `request_remote_forward` и бросить его без `cancel_remote_forward`.
- Ожидание: маршрут снимается, сервер перестаёт слушать порт, сессия может уйти по простою.
- Факт: `Route` с `Hold` остаётся в `RemoteForwards` до конца соединения. По коду.
- Файл: `crates/moorline-ssh/src/client/forwards.rs:25-47`.

**SSH-9. `%h`/`%r` в ProxyCommand уходят в локальный шелл без проверки** (проверка P1, I5-04, открыта) — **исправлено в R3 (I5-04 закрыта)**
- Шаги: хост с адресом `127.0.0.1&echo i5>file` (Windows) или `$(touch x)` (Unix) и
  ProxyCommand с `%h`.
- Ожидание: адрес с метасимволами отвергается (как в OpenSSH 9.6, CVE-2023-51385).
- Факт: команда выполняется на этой машине. Закреплено тестом с `should_panic("open finding I5-04")`.
- Файл: `crates/moorline-ssh/src/connect/proxy_command.rs` (`expand`), `tests/security_proxy_command.rs`.

**SSH-10. exec в соседнем канале получает проброшенный в шелл ssh-агент** (I5-03, открыта) — **исправлено в R3 в moorline-ssh (I5-03); окно подписи ещё предлагает «на N минут», R3-ssh §2**
- Шаги: открыть шелл с пробросом агента, агент Moorline делает `exec` на том же хосте.
- Ожидание: exec-каналы агента не видят агент пользователя; грант «на N минут» не подписывает за
  другие программы.
- Факт: закреплено двумя тестами с `should_panic("open finding I5-03")`, решения пока нет.
- Файл: `crates/moorline-ssh/tests/security_agent_forwarding.rs`, `docs/security/findings.md`.

**SSH-11. `timeout_secs` у exec не покрывает открытие канала и старт** (проверка P1) — **исправлено в R3**
- Шаги: exec с `timeout_secs: 5` на сервере, который не отвечает на `channel_open`/`exec`.
- Ожидание: `Timeout` через 5 с.
- Факт: `start()` и проба ОС выполняются до `tokio::time::timeout`. По коду.
- Файл: `crates/moorline-ssh/src/exec/run.rs:27-53`.

**SSH-12. e2e moorline-ssh считают, что testenv — это локальный IPv4** (проверка P1) — **исправлено в R3**
- Шаги: запустить e2e с `MOORLINE_TESTENV_HOST=host.docker.internal`.
- Ожидание: тесты не зависят от адреса стенда.
- Факт: relayed-хост сохраняет `env.host`, хотя relay слушает 127.0.0.1. Фейковый SOCKS5 требует
  ATYP=IPv4 (`assert_eq!(head[3], 1)`). По коду.
- Файл: `crates/moorline-ssh/tests/e2e/session.rs:127`, `tests/e2e/proxy.rs:34`.

**SSH-13. TCP keepalive ничем не проверен** (проверка P1) — **исправлено в R3**
- Факт: тест в `connect/tcp.rs` проверяет только `TCP_NODELAY`, а `SockRef::keepalive()` не
  проверяется.
- Файл: `crates/moorline-ssh/src/connect/tcp.rs:62`.

**SSH-14. Тесты «закрытие проброса рвёт соединения» проходят и без разрыва** (проверка P3, I1) — **исправлено в R3**
- Шаги: мутация, при которой на stop не вызывается `connections.detach_all()`.
- Ожидание: e2e `closing_a_*_forward_cuts_its_connections` падают.
- Факт: тестовый адаптер закрывает сессию через `IDLE_DISCONNECT = 2 с`, и разрыв делает SSH, а не
  P3. e2e в `moorline-core` (`tests/wiring/testenv/forwards.rs`) проверяют только, что порт
  освободился. По коду.
- Файл: `crates/moorline-forward/tests/e2e/support/ssh.rs:28`, `tests/e2e/lifecycle.rs`.

**SSH-15. Unit-тест на cancel удалённого проброса не проверяет cancel** (проверка P3) — **исправлено в R3**
- Факт: тест зелёный и без `runner.cancel()`, потому что fake падает из-за закрытого receiver.
  Вызовы `cancel_remote_forward` не записываются. По коду.
- Файл: `crates/moorline-forward/src/tests/remote.rs:26`.

**SSH-16. `-L` с bind `""`, `*`, `localhost` слушает только IPv4** (проверка P3) — **исправлено в R3**
- Шаги: проброс `-L` с bind `localhost`, клиент, который резолвит localhost в `::1`.
- Ожидание: как `ssh -L` (так написано в doc-комментарии): IPv4 и IPv6.
- Факт: `0.0.0.0` или `127.0.0.1`, а клиент по `::1` получает отказ. По коду.
- Файл: `crates/moorline-forward/src/spec/plan.rs:79`.

**SSH-17. Сохранённый auto_start-проброс с невалидным spec или истёкшим сроком пропадает молча** (проверка P3) — **исправлено в R3**
- Шаги: сохранить проброс с `auto_start` и `expires_at` в прошлом (или испорченным spec), затем
  подключиться к хосту.
- Ожидание: проброс в `list()` со статусом `Failed` и причиной (так обещает комментарий в
  `autostart.rs`).
- Факт: `effective_expiry` и `Plan::new` падают через `?` до `registry.insert`. Остаётся только
  debug-лог, в списке пробросов записи нет. По коду.
- Файл: `crates/moorline-forward/src/manager/inner.rs:51-58`, `manager/autostart.rs:32-36`.

**SSH-18. У проброшенных соединений нет idle-таймаута** (проверка P3, нужно решение) — **открыто: нужно решение, R3-ssh §3**
- Факт: CLAUDE.md требует keepalive и idle-таймаут на долгих соединениях. Keepalive есть,
  idle-таймаута нет намеренно (`relay/mod.rs:3`). Нужен настраиваемый таймаут или записанное
  решение интегратора.
- Файл: `crates/moorline-forward/src/relay/mod.rs`, `relay/socket.rs`.

**SSH-19. thiserror объявлен, но не используется; своих ошибок нет** (проверка P1) — **исправлено в R3**
- Факт: `thiserror.workspace = true` в Cargo.toml, но ни одного `derive(Error)` нет: внутри крейта
  везде `KError`. Это расходится с CLAUDE.md.
- Файл: `crates/moorline-ssh/Cargo.toml:17`.

**SSH-20. Размеры файлов и функций выше ориентиров CLAUDE.md** (проверка P1, P3, мелочь) — **частично**
- Факт: `client/handler.rs` 233 строки, `connect/establish.rs` 219; функции `keyring::vault_keys` 49,
  `shell::start` 48, `connecting::connect` 44, `keyboard_interactive` 42, `agent_key` 41,
  `forward remote::run_remote` 41. Тестовые `tests/e2e/support/ssh.rs` (327) и
  `tests/e2e/support/mod.rs` в moorline-forward тоже длинные.

## sftp

**SFTP-1. Повторы после зависания идут в тот же зависший канал** (проверка P2) — **исправлено в R3**
- Шаги: сервер перестаёт отвечать посреди передачи.
- Ожидание: до 3 повторов на свежих соединениях.
- Факт: `Stalled` превращается в `Timeout` (повторяемая ошибка), но `Activity` не закрывается, и
  `channel_at` снова отдаёт тот же канал (`is_alive()` = поток не закончился). Перед повтором
  `sink.close()` и `source.close()` ждут до 60 с каждое. Файл падает через минуты, новое
  соединение ни разу не пробуется. По коду.
- Файл: `crates/moorline-sftp/src/transfer/pool.rs:147`, `channel/sftp_channel.rs:136-155`,
  `transfer/file_task.rs:79-146`.

**SFTP-2. Пауза держит слоты `parallel_files` и может занять новый** (проверка P2) — **исправлено в R3**
- Шаги: поставить на паузу передачу с 4 и более начатыми файлами (по умолчанию `parallel_files`
  = 4), запустить другую передачу.
- Ожидание: другая передача идёт.
- Факт: начатые файлы держат слоты, и очередь стоит. Если поставить передачу на паузу, пока она
  ждёт слот, она всё равно его займёт: `proceed()` проверяется только до `acquire()`. По коду.
- Файл: `crates/moorline-sftp/src/transfer/runner.rs:126-138`, `transfer/file_task.rs:31`.

**SFTP-3. Пропущенные файлы есть в API, но их нигде не видно** (проверка P2, продолжение P2 §1) — **частично: очередь SFTP показывает пропуски; `transfer_status` агента — нет**
- Шаги: передать папку с симлинком наружу или с именем не в UTF-8.
- Ожидание: очередь SFTP и `transfer_status` агента показывают, что пропущено (PLAN: «пропускаются
  с пометкой в прогрессе»; P2 §1: «показать в очереди и в transfer_status — R3»).
- Факт: `TransferProgress::skipped` заполняется, но ни `moorline-ui-panels`, ни `moorline-agent` его
  не читают. В ui-panels `skipped` встречается только в тестовой заготовке `queue_model.rs:99`.
- Файл: `crates/moorline-ui-panels/src/sftp/queue*.rs`, `crates/moorline-agent/src/transfer/`.

**SFTP-4. Не покрыты тестами исправления find-bugs и имена не в UTF-8** (проверка P2) — **исправлено в R3**
- Факт: нет теста на обрезку ответа чтения длиннее запроса (`channel/remote_file.rs:53`). Тест на
  подложенный симлинк вместо локального part есть только под `#[cfg(unix)]` и на Windows не идёт
  (`transfer/local/positioned.rs:101`). Нет сценария «отмена загрузки по нескольким соединениям,
  потом Resume». `tests/fs_memory.rs:141` кладёт валидный UTF-8 `caf\u{e9}`, поэтому сырые имена
  (`fs/tree.rs::remove_tree`, `plan.rs::addressable`) не проверены.
- Файл: `crates/moorline-sftp/tests/fs_memory.rs:141`, `tests/support/memory/`.

**SFTP-5. Слабые проверки в тесте ссылки наружу** (проверка P2, мелочь) — **исправлено в R3**
- Факт: `listed.len() == 1` не заметит разыменованную ссылку, а `!exists()` вернёт false и для
  висящей ссылки. Результат держат только проверки `kind`, `files_total` и `skipped`.
- Файл: `crates/moorline-sftp/tests/e2e_transfers.rs:200-227`.

**SFTP-6. Размеры выше ориентиров** (проверка P2, мелочь) — **исправлено в R3**
- Факт: `transfer/side.rs` 210 строк; `plan.rs::walk` 52, `sftp_fs.rs::list` 44,
  `runner.rs::transfer` 42.

## terminal

**TERM-1. Пропускная способность на грани бюджета** (проверка P5) — **частично: замер честный (CPU-время, медиана 5), ускорения нет; дальше mimalloc**
- Шаги: `cargo test -p moorline-term --release --test throughput -- --ignored --nocapture`.
- Ожидание: 50 МБ меньше чем за 2 с.
- Факт: 2,34 с / 2,27 с / 1,90 с. Тест зелёный только потому, что берёт лучший из трёх прогонов;
  два из трёх вне бюджета. В CI этот тест не запускается (CI-5).
- Файл: `crates/moorline-term/tests/throughput.rs`, `src/terminal/feed.rs`.

**TERM-2. Ответы на OSC 10/11/4 идут из палитры wezterm, а не из темы** (P5 §2, P8 §6, отложено) — **частично: адаптер OSC 10/11/12; OSC 4 ждёт `set_palette`, R3-term §1**
- Шаги: светлая тема, программа спрашивает цвет фона (vim `background`, `bat`, delta).
- Ожидание: ответ с цветами текущей темы.
- Факт: в ответе тёмная палитра wezterm, и программа выбирает схему для тёмного фона. По коду и
  статусу запроса.
- Файл: `docs/interface-requests/P5.md` §2, `crates/moorline-term/src/terminal/config.rs`.

**TERM-3. Нет скриншотов ui-term** (проверка P8) — **открыто: скриншоты за пользователем**
- Факт: каталога `docs/reports/P8/` нет. CLAUDE.md требует снимки светлой и тёмной темы, DoD P8 — тоже.

## app-shell

**APP-1. Второе окно не забирает мост, и при открытом окне запускается headless** (новое, Windows, проверено) — **исправлено в R3**
- Шаги: запустить `moorline` (окно A), затем ещё раз (окно B). Закрыть A. Агент вызывает
  инструмент через `moorline-mcp`.
- Ожидание: мост обслуживает оставшееся окно B (вопросы — в его ленте). Как вариант — второе окно
  вообще не открывается (одна копия приложения).
- Факт: B пишет `this window runs without the agent bridge` и больше не пробует. После закрытия A
  мост запускает `moorline --headless-agent` (новый процесс при живом B). Вопросы отклоняются как
  «некому подтвердить», хотя окно открыто. Два процесса при этом пишут в один `vault.sqlite`.
- Файл: `crates/moorline-app/src/bridge/agent_bridge.rs:52-60` (`serve_gui`).

**APP-2. `moorline --help` и `--version` открывают окно** (новое, проверено) — **исправлено в R3**
- Шаги: `moorline --version`.
- Ожидание: версия в stdout и выход (как у `moorline-mcp --version`).
- Факт: неизвестные аргументы молча откладываются, и открывается окно.
- Файл: `crates/moorline-app/src/launch/launch_mode.rs:24`.

**APP-3. Headless дважды читает ключ из keyring** (новое, по коду) — **исправлено в R3**
- Факт: `moorline_core::open` уже делает `unlock_from_keyring`, а `run_headless` вызывает его ещё
  раз. На macOS Keychain может спросить дважды. В логе первая неудача повторяется как вторая.
- Файл: `crates/moorline-app/src/launch/headless.rs:23`, `crates/moorline-core/src/vault.rs:27`.

**APP-4. Проблемы TUI-профилей нигде не показываются** (продолжение I1 §1) — **исправлено в R3**
- Шаги: положить в `<config>/tui-profiles/` файл с ошибкой.
- Ожидание: экран настроек называет пропущенный файл (I1 §1: «показать на экране настроек — R3»).
- Факт: `TuiProfiles::problems()` есть, но в `moorline-app` его никто не вызывает.
- Файл: `crates/moorline-app/src/settings_ui/`.

**APP-5. Нет скриншотов окна** (проверка P9, I2) — **открыто: скриншоты за пользователем**
- Факт: нет `docs/reports/P9/` и `docs/reports/I2/` (`light.png`, `dark.png`, `collapsed.png`), хотя
  этого требуют `manual.md` §5 и CLAUDE.md.

**APP-6. `open_with` делает файловый I/O на воркере tokio** (проверка I1, мелочь) — **открыто**
- Факт: `AgentServiceImpl::new` → `MoorlinePaths::detect` вызывает `canonicalize` около 11 раз без
  `spawn_blocking`. Происходит один раз при старте.
- Файл: `crates/moorline-core/src/open.rs:44,101`.

**APP-7. Тестовые пробелы moorline-core** (проверка I1) — **открыто**
- Факт: нет теста на экранирование имени клиента в логе `RefusingApprover` (`\n`, ESC). Нет
  теста «`settings.toml` — это каталог → `open` возвращает Err». Нет интеграционного теста, что
  относительные `config_dir`/`data_dir` агент защищает как `LocalPathKind::Moorline`.
- Файл: `crates/moorline-core/src/headless/refusing_approver.rs:15`, `tests/wiring/offline/open.rs`.

**APP-8. Размеры выше ориентиров** (проверка P9, I2, мелочь) — **частично**
- Факт: `unlock/unlock_view.rs` 263, `settings_ui/audit_view.rs` 221, `workspace/pane_events.rs` 214,
  `workspace/workspace_tab.rs` 209; функции `sensitive_paths::render` 57, `audit_view::render_entry` 53,
  `host_key_dialog` 53, `look_group` 50, `vault_view::render` 49, `signature_dialog` 49, `rule_row` 46,
  `card_buttons` 46, `feed_view::render` 45, `host_sections` 43, `audit_view::render` 43,
  `approval_card::header` 41.

## panels

**PAN-1. Проброс, запущенный из панели, живёт под другим id, чем сохранённый** (новое, по коду) — **исправлено в R3 адаптером; `open_saved` — R3-panels §1**
- Шаги: в «Пробросах» создать проброс с «Сохранить» и автозапуском для хоста без сессии и
  нажать «Запустить» (или «Запустить» у сохранённой строки).
- Ожидание: работает один проброс с id из vault.
- Факт: форма сохраняет запись под `form.id`, а `ForwardManager::open(spec)` выдаёт новый
  `ForwardId`. Соединение `open` выводит хост в online, и `autostart` запускает сохранённый id ещё
  раз. Для `-L`/`-D` с портом он падает «порт занят»: строка сохранённого показывает Failed, а
  настоящий проброс висит отдельной несохранённой строкой. С портом 0 или для `-R` получается два
  проброса. В API нет `open` с заданным id.
- Файл: `crates/moorline-ui-panels/src/forwards/form_view.rs:105-112`, `forwards/view.rs:117`,
  `crates/moorline-forward/src/manager/autostart.rs`, `crates/moorline-api/src/forward.rs:92`.

**PAN-2. Нет скриншотов панелей; страницы галереи, кроме SFTP, не открывались** (проверка P10) — **открыто: скриншоты за пользователем**
- Факт: каталога `docs/reports/P10/` нет.

**PAN-3. Нет doc-комментариев у публичных элементов** (CLAUDE.md, мелочь) — **исправлено в R3**
- Факт: у 37 из 209 публичных элементов нет doc-комментария (`common/notice.rs`,
  `common/choice.rs:15`, `forwards/form.rs:16,18` и др.).

**PAN-4. Размеры выше ориентиров** (проверка P10, мелочь) — **исправлено в R3**
- Факт: `sftp/panel.rs` 210, `host_editor/render.rs` 208, `host_editor/save.rs::save` 45.

## agent-mcp

**MCP-1. Мост на Windows отдаёт свои stdio-хэндлы запущенному headless** (новое, Windows, проверено) — **исправлено в R3**
- Шаги: окно не открыто, есть `app_path`. MCP-клиент запускает `moorline-mcp` с pipe на
  stdin/stdout/stderr, вызывает инструмент (мост запускает `moorline --headless-agent`),
  закрывает stdin.
- Ожидание: мост выходит, и клиент получает EOF на stdout и stderr.
- Факт: мост выходит с кодом 0, но EOF не приходит, пока жив headless: он унаследовал
  наследуемые хэндлы pipe моста (`Command::spawn` на Windows наследует все наследуемые хэндлы, хотя
  stdio задан `null`). Тестовый клиент, который читает stderr до EOF, висит. Когда приложение уже
  запущено, EOF приходит сразу (проба `eof_probe.py`).
- Файл: `crates/moorline-mcp/src/bridge/launcher.rs` (`spawn_detached`, `detach`).

**MCP-2. Грант «Всегда» может потерять правила пользователя** (новое, по коду) — **исправлено в R3 (агент — R3-agent, приложение — интегратор)**
- Шаги: пользователь меняет правила в настройках, и в это же время агенту отвечают «Всегда».
- Ожидание: сохраняются оба изменения (`HostStore::update_agent_settings` для этого и внесён, P9 §1).
- Факт: `keep_grants` читает `agent_settings()`, дописывает правило и пишет целиком через
  `set_agent_settings`. Приложение делает то же отдельными вызовами (`Prefs::update_agent` →
  `save_agent_settings`), и их общая блокировка `turn` агенту не видна. Последняя запись затирает
  предыдущую, в том числе deny-правило пользователя.
- Файл: `crates/moorline-agent/src/call/ask.rs:164-171`, `crates/moorline-app/src/prefs/preferences.rs:101-125`,
  `crates/moorline-app/src/agent_modes/permission_changes.rs:37`.

**MCP-3. Текст ошибки удваивает префикс** (новое, проверено) — **адаптер в moorline-mcp; правка API — R3-agent §1**
- Шаги: `tools/call fs_read {"host":"x","path":"../../etc"}`.
- Ожидание: `invalid input: fs_read: path must be absolute`.
- Факт: `invalid input: fs_read: invalid input: path must be absolute`: Display у `KError` уходит в
  serde-ошибку, а потом заворачивается ещё раз.
- Файл: `crates/moorline-api/src/agent/surface/table.rs:70`.

**MCP-4. Не созданный vault агент видит как «vault is locked»** (новое, проверено, мелочь) — **адаптер в тексте моста; `VaultUninitialized` — R3-agent §2**
- Шаги: первый запуск, хранилище ещё не создано, агент вызывает `hosts_list`.
- Ожидание: подсказка «откройте Moorline и создайте хранилище».
- Факт: `{"kind":"vault_locked","message":"vault is locked"}`, и модель просит разблокировать то,
  чего нет.
- Файл: `crates/moorline-mcp/src/bridge/present.rs`, ошибки vault/agent.

**MCP-5. Отказ headless приходит как `user_denied`** (проверка I3) — **открыто: нужен API (I3 §1, R3-agent §3)**
- Факт: текст объясняет, что подтвердить некому, но `kind` остаётся `user_denied`, а в аудит
  пишется `DeniedByUser`. Нужен API из `docs/interface-requests/I3.md` п.1.
- Файл: `crates/moorline-mcp/src/bridge/present.rs:110`.

**MCP-6. GUI против постороннего держателя pipe ждёт 150 с и получает Timeout** (проверка P7, Windows, по коду) — **исправлено в R3**
- Шаги: имя pipe держит чужой процесс, который не отвечает на Hello. Запустить окно.
- Ожидание: `Conflict` быстро, окно работает без моста.
- Факт: `Timeout` в handshake считается `hello_retryable`, и `bind_taking_over` крутится до
  `TAKEOVER_TIMEOUT` (150 с). Тест есть только на случай headless, причём «чужой» сервер живёт в
  том же процессе.
- Файл: `crates/moorline-mcp/src/ipc/server/takeover.rs:20-75`, `ipc/refusals.rs:24`.

**MCP-7. Терпение моста (30 с) короче дренажа передачи (120 с)** (проверка P7, по коду) — **исправлено в R3**
- Факт: если передача сокета дренирует дольше ~30 с, вызов падает с `Timeout{secs:10}`
  (`ANSWER_TIMEOUT`), и это сообщение вводит в заблуждение.
- Файл: `crates/moorline-mcp/src/bridge/app_link.rs:21`, `ipc/server/config.rs:37`, `ipc/client/ipc_client.rs:24`.

**MCP-8. Повтор после handover и `RECONNECT_GRACE` не покрыты тестами** (проверка P7) — **исправлено в R3**
- Факт: в `bridge/app_link.rs` нет тестов на повтор вызова, отклонённого с «handing over», на
  `hello_retryable` и на ожидание вместо второго headless.
- Файл: `crates/moorline-mcp/src/bridge/app_link.rs:86-170`.

**MCP-9. `tests/launch.rs` (`harness = false`) игнорирует флаги libtest** (проверка P7) — **исправлено в R3**
- Шаги: `cargo test -p moorline-mcp --test launch -- --list`.
- Ожидание: список тестов.
- Факт: тест запускается. Фильтры и `--ignored` тоже не работают, nextest и IDE путаются.
- Файл: `crates/moorline-mcp/tests/launch.rs:30-41`, `Cargo.toml:18-21`.

**MCP-10. Тест tools/list не отличает каталог приложения от встроенного** (проверка P7) — **исправлено в R3**
- Факт: оба равны `tool_catalog()`, и тихий откат на встроенный каталог тест не заметит.
- Файл: `crates/moorline-mcp/tests/bridge.rs:26-97`.

**MCP-11. Гонка в `calls_and_connections_are_bounded`** (проверка P7) — **исправлено в R3**
- Факт: ждёт два висящих вызова через `sleep(200ms)`. Под нагрузкой третий вызов может быть
  принят и повиснуть, потому что у `client.call` нет таймаута.
- Файл: `crates/moorline-mcp/src/ipc/server/tests.rs:101`.

**MCP-12. SKILL.md обещает больше, чем делает политика** (проверка P7) — **исправлено в R3**
- Факт: «Destructive actions … always ask the user, even in the most permissive mode» неверно при
  `dangerous_asks_in_bypass = false` (`evaluate.rs:118`). «free-form exec asks … except no-questions
  mode» не учитывает read-only хосты, где вместо вопроса приходит `policy_denied`.
- Файл: `packaging/skill/SKILL.md:20-23, 74-76`.

**MCP-13. Токен моста остаётся в памяти незатёртым в сериализованных кадрах** (проверка P7, низкий) — **исправлено в R3 (буферы tokio/mio не затираются)**
- Факт: `FrameWriter::send` сериализует Hello в обычную `String`, и буфер `LinesCodec` тоже
  ничего не затирает. Затирается только поле `Hello.token`.
- Файл: `crates/moorline-mcp/src/ipc/frames.rs:76-83`.

**MCP-14. `fs_write` хранит в аудите SHA-256 текста, `audit_tail` отдаёт его любому клиенту** (I5-05, открыта) — **исправлено в R3 (I5-05 закрыта)**
- Факт: закреплено `should_panic("open finding I5-05")`.
- Файл: `crates/moorline-agent/src/files/write.rs:22`, `tests/security_audit_hashes.rs`.

**MCP-15. Запасная папка сокета не считается папкой Moorline** (I5-07, открыта, Linux) — **исправлено в R3 (I5-07 закрыта)**
- Факт: закреплено `should_panic("open finding I5-07")`.
- Файл: `crates/moorline-agent/tests/security_socket_dir.rs`.

**MCP-16. `packaging/mcpb/build.sh` собирает moorline-mcp второй раз** (проверка I4) — **исправлено в R3**
- Факт: `cargo build --release -p moorline-mcp` без `--target`, а release.yml перед этим уже собрал
  его с `--target`. На Windows и macOS-arm64 это лишняя release-сборка.
- Файл: `packaging/mcpb/build.sh:33`.

**MCP-17. Размеры выше ориентиров** (проверка P6, P7, мелочь) — **частично**
- Факт: `moorline-mcp/src/ipc/client/ipc_client.rs` 335 строк, `moorline-agent/src/service/agent_service.rs`
  247; функции `redact/values.rs::placeholder` 92, `docker/parse.rs::json_lines` 73,
  `units::unit_status` 42, `logs::journal` 41, `danger::piece_is_dangerous` 41, `image_words` 41.

## vault-config

**VLT-1. Keyring при старте читается без таймаута** (проверка I1) — **исправлено в R3**
- Шаги: Secret Service или Keychain висит на промпте при запуске окна или headless.
- Ожидание: через таймаут vault остаётся Locked, окно показывает экран разблокировки.
- Факт: `open_vault` → `unlock_from_keyring()` без таймаута, и `open` вместе с показом окна ждут
  бесконечно. Теста с зависшим `DeviceKeyStore` нет. По коду.
- Файл: `crates/moorline-core/src/vault.rs:27-45`.

## testkit-ci

**CI-1. conformance::transfer_engine не проверяет «не больше 4 событий в секунду»** (проверка P0) — **исправлено в R3**
- Факт: `event_rate` сначала вызывает `expect(Done)`, а он читает и выбрасывает все события до
  Done, потом `drain()` считает только хвост. `Lagged` тоже молча отбрасывается. Движок с тысячами
  лишних событий проходит набор.
- Файл: `crates/moorline-testkit/src/conformance/transfer_engine.rs:143-160`, `conformance/probe.rs`.

**CI-2. Проверки паузы и отмены нестрогие и опираются на неописанное правило** (проверка P0) — **исправлено в R3**
- Факт: `pause()`, `resume()` и `cancel()` обязаны возвращать `Ok` и для завершённой передачи, но
  это нигде не описано. Если 8 МиБ успели скопироваться до паузы, проверка паузы молча ничего не
  проверяет.
- Файл: `crates/moorline-testkit/src/conformance/transfer_checks.rs:211-253`.

**CI-3. conformance::identity_store сохраняет заведомо невалидный ключ; locked не проверяет add_identity** (проверка P0) — **исправлено в R3**
- Факт: приватный ключ `-----BEGIN OPENSSH PRIVATE KEY-----\nconformance\n…`, публичный
  `ssh-ed25519 AAAA conformance`, а в `locked()` нет `add_identity`.
- Файл: `crates/moorline-testkit/src/conformance/identity_store.rs:16-72, 176-191`.

**CI-4. Debug у VaultGate печатает мастер-пароль** (проверка P0, security) — **исправлено в R3**
- Шаги: `format!("{:?}", fake.vault.gate())`.
- Ожидание: пароль скрыт.
- Факт: `#[derive(Debug)]` у `GateState { master: Option<String> }` выводит `master: Some("…")`.
- Файл: `crates/moorline-testkit/src/vault/gate.rs:8-16`.

**CI-5. CI не запускает e2e UI-крейтов и замер пропускной способности** (новое) — **исправлено в R3 (CI не запускался; throughput — ночная джоба)**
- Факт: e2e-джоба исключает `moorline-app`, `moorline-ui-term` и `moorline-ui-panels`, поэтому
  `real_servers`, `real_shell_keys` и мост в окне (замена ручного раздела 1 `manual.md`) в CI не
  идут. `throughput.rs` компилируется только в release, а release-тестов в CI нет.
- Файл: `.github/workflows/ci.yml:112-116`.

**CI-6. FakeAgentService пишет в аудит не каждый вызов** (проверка P0) — **исправлено в R3**
- Факт: ошибки до `authorize` уходят через `?` без записи: `remote_fs()` и `stat` в `file_op`,
  `hosts.host()?` в `close_forward`, `hidden_hosts()?` в `own_forward`, `list_forwards` и
  `audit_entries`, `groups()?` в `on_host`.
- Файл: `crates/moorline-testkit/src/agent/files.rs`, `agent/forwards.rs:71-142`, `agent/host_call.rs`.

**CI-7. Неиспользуемые workspace-зависимости** (проверка P0) — **исправлено в R3 интегратором**
- Факт: `cargo` предупреждает про `insta`, `interprocess` и `proptest` в `[workspace.dependencies]`.
- Файл: `Cargo.toml:55,59,60`.

**CI-8. В testkit нет conformance-наборов для Approver и Interaction** (проверка P9, I2, I3) — **исправлено в R3 (на настоящих брокерах не прогнаны)**
- Файл: `crates/moorline-testkit/src/conformance/`.

**CI-9. Размеры выше ориентиров в testkit** (проверка P0, мелочь) — **частично**
- Факт: `conformance/transfer_checks.rs` 279, `conformance/transfer_engine.rs` 231,
  `sftp/transfer/run.rs` 222, `sftp/transfer/side.rs` 215, `agent/docker.rs` 212,
  `ssh/session_manager.rs` 208; функции `host_store_lists::agent_settings` 59, `demo_files` 55,
  `Parts::new` 54, `demo_docker` 52 и ещё 9 функций длиной 41–47 строк.

---

## Уже исправлено

- **P0**: разрушающие e2e (`pkill sshd-session`, netem) вынесены в отдельный бинарь
  `testenv_faults.rs`, и параллельный прогон зелёный; строка про `smoke.sh` из docker-compose убрана.
- **P2**: пропуски в `TransferProgress::{skipped, skipped_total}` (7b93c2c), адаптер `skipped()` удалён;
  `TransferDeps` принят интегратором (P2 §3).
- **P4**: полная очистка аудита ловится (тесты в `audit_tamper.rs`); удалённые `agent_settings`
  дают `Corrupt`; зашифрованный традиционный PEM расшифровывается (`legacy_pem.rs`), а
  неподдерживаемый шифр получает своё сообщение; ProxyCommand и ProxyJump выбираются по порядку
  (`directive_order.rs`); `ImportPreview` несёт пробросы и ключи (6fb1746); док `Match` поправлен;
  размеры в норме.
- **P5**: throughput не компилируется в debug; htop и vttest записаны настоящими; матчер понимает
  `nice`, `time -p`, `ionice`; тесты на пределы OSC 7, OSC 52 и картинок; Esc-кнопки vim — через
  замену во вью P8.
- **P6**: ADS и `\\?\` к файлам Moorline получают Deny; курсоры и границы страниц редактируются
  с контекстом строки; не-UTF-8 страницы проверяются перед base64; добавлены правила YAML,
  `redis://:pw@`, `MYSQL_PWD`, `X-Api-Key` и тесты на 9 форматов токенов; stdin длиннее
  показываемого отклоняется; грант без cwd/stdin не выдаётся по части-вызову; свой тип ошибок
  есть; dead code под `cfg(windows)` для Linux исправлен.
- **P8**: поиск идёт в фоне; OSC 52 не заменяет открытый вопрос; отказ с клавиатуры
  (`ctrl-shift-backspace`, `cmd-backspace`); у примера есть `--shell`; локальный терминал шлёт
  `FilesDropped`; меню «⋯» покрыто тестом.
- **P9**: лента подтверждений взводит задержку при любом изменении состава и закреплена тестом
  (`feed_guards.rs`); встроены P8, P10 и мост (`IpcServer`, handover); свёртка группы прячет
  подгруппы; меню режима одно (`agent_modes/mode_menu.rs`); мёртвое API и thiserror убраны;
  doc-комментарии у всех публичных элементов; тесты больше не проходят молча.
- **P10**: ошибка mkdir, rename и delete остаётся видна после перезагрузки; у формы проброса один
  id (но см. PAN-1); `missing` у Docker сбрасывается; ошибка списка хостов SFTP показывается;
  добавлены тесты на локальную панель, перетаскивание и очередь.
- **I2**: приложение собирается через `moorline_core::open`, `backends.rs` удалён; `build_section`
  для SFTP достижим; новый пароль хоста заменяет старую идентичность; клавиши шелла проверены на
  настоящем bash; ключи вью берутся из их init.
- **I3**: мост обслуживается окном и headless (проверено вживую в этой проверке); e2e handover
  засекает bind окна относительно команды в полёте.
- **I4**: clippy на Linux (I3), имя с `\` в moorline-sftp на Linux (38e617c), NASM в CI на Windows,
  package.sh разбит на функции.
- **I5**: I5-01, I5-02 и I5-06 закрыты; у I5-04…07 есть закрепляющие тесты; фаззеры разбиты по
  типам; перехват логов общий; корпус обязан доходить до команд.
- Замечания-отчёты без дефекта в коде (расхождения отчётов с фактом, «не проверено» у агентов) в
  баги не вносились.
