# agent-mcp: что исправлено в R3 (R3-agent)

Ветка `pkg/R3-agent`. Пути: `crates/moorline-agent/`, `crates/moorline-mcp/`, `packaging/mcpb/`,
`packaging/skill/`. Запросы к API и соседям — `docs/interface-requests/R3-agent.md`.

## Баги из `docs/qa/bugs.md`

| ID | Статус | Что сделано | Тест (падает без фикса) |
|---|---|---|---|
| MCP-1 | исправлено | Перед запуском headless мост снимает `HANDLE_FLAG_INHERIT` со своих stdin/stdout/stderr (`bridge/launcher.rs`, `stop_lending_stdio`): `CreateProcess` больше не отдаёт приложению pipe MCP-клиента | `tests/launch.rs::the_started_app_does_not_hold_the_bridge_stdio` (без фикса stderr не доходит до EOF 10 с) |
| MCP-2 | исправлено на стороне агента | Грант «Всегда» пишется через `HostStore::update_agent_settings` одной транзакцией (`call/ask.rs`). Сторона приложения (`Prefs::update_agent`) — не мой путь, см. запрос §4 | `service/tests/concurrent_grants.rs::an_always_grant_keeps_a_rule_the_user_saved_meanwhile` |
| MCP-3 | адаптер | IPC-сервер убирает повтор `invalid input:` после `dispatch` (`ipc/server/calls.rs`, `said_once`); правка в API — запрос §1 | `ipc::server::calls::tests::a_refused_argument_says_invalid_input_once` |
| MCP-4 | адаптер | Для `vault_locked` мост пишет «заперто или ещё не создано, откройте Moorline» (`bridge/present.rs`), навык — то же. Точное различие — запрос §2 | `bridge::present::tests::a_locked_vault_may_also_be_one_not_created_yet` |
| MCP-5 | не исправлено | Нужен API (I3 §1, повтор в запросе §3); адаптер I3 работает | — |
| MCP-6 | исправлено | Окно, которому держатель pipe не ответил на `Hello`, получает `Conflict` через ~10 с вместо 150 с (`ipc/server/takeover.rs`). `Timeout` больше не считается «повторяемым» (`ipc/refusals.rs`), и мост тоже не ждёт такого держателя | `ipc::server::tests::a_window_does_not_wait_for_a_holder_that_never_answers` (без фикса > 40 с), `bridge::app_link::tests::a_holder_that_never_answers_hello_is_not_waited_out` |
| MCP-7 | исправлено | Терпение моста и окна считается от общей `ipc::HANDOVER_DRAIN` (120 с) + 30 с; по истечении — понятное `connection` «still switching», не `Timeout{10}` | `bridge::app_link::tests::the_bridge_outwaits_the_drain_of_a_handover` |
| MCP-8 | исправлено (тесты) | Сценарные приложения на настоящем транспорте: повтор `Hello`, отклонённого при передаче; повтор вызова у преемника; ожидание ушедшего приложения вместо второго headless | `bridge/app_link/tests.rs` (4 теста) |
| MCP-9 | исправлено | `tests/launch.rs` понимает `--list` (формат libtest/nextest), фильтры, `--exact`, `--skip`, `--ignored` | `cargo test -p moorline-mcp --test launch -- --list` |
| MCP-10 | исправлено (тест) | Сценарное приложение отдаёт урезанный каталог с другим описанием; мост должен показать именно его | `tests/bridge.rs::the_listed_tools_are_the_ones_the_app_sent` |
| MCP-11 | исправлено | Тест ждёт два вопроса у approver вместо `sleep(200ms)`, у третьего вызова таймаут | `ipc::server::tests::calls_and_connections_are_bounded` |
| MCP-12 | исправлено | SKILL.md: опасные действия спрашивают в «No questions», если пользователь это не выключил; `exec` на read-only хосте — `policy_denied` | `tests/packaging.rs` (формат навыка) |
| MCP-13 | исправлено | `Hello` идёт мимо `LinesCodec` из буфера точного размера, который затирается (`FrameWriter::send_secret`). Остаток: внутренний буфер записи tokio/mio для named pipe и буфер чтения на стороне сервера не затираются | `ipc::frames::tests::a_secret_frame_goes_out_in_order_and_whole` (функциональный: остатки в памяти тестом не увидеть без unsafe) |
| MCP-14 | исправлено (I5-05) | В аудит `fs_write` пишутся путь и размер, без SHA-256; `should_panic` снят | `tests/security_audit_hashes.rs` |
| MCP-15 | исправлено раньше (I3), пин снят (I5-07) | Код уже считал `<tmp>/moorline-<uid>` папкой Moorline; снят `should_panic`, тест прошёл на Linux (контейнер `rust:1.100.1`) | `tests/security_socket_dir.rs` (Linux) |
| MCP-16 | исправлено | `packaging/mcpb/build.sh` берёт `--target` или `$TARGET` (его задаёт release.yml) и переиспользует уже собранный бинарь | `sh packaging/mcpb/build.sh --target x86_64-pc-windows-msvc` собрал `moorline-0.1.0-beta.1-windows-x86_64.mcpb` |
| MCP-17 | частично | `ipc_client.rs` 334 → 247 строк (провод вынесен в `ipc/client/wire.rs`); `placeholder` и `json_lines` уже короткие. `unit_status`, `journal`, `piece_is_dangerous`, `image_words` — 41–42 строки с сигнатурой, `agent_service.rs` 246: оставил | — |

## Найдено и исправлено сверх списка

- Мост ждал до 150 с (раньше 30 с) держателя endpoint, который принимает соединение, но молчит:
  `Timeout` в `Hello` повторялся. Теперь сразу `connection` «does not answer: restart Moorline».

## Не сделано / решать другим

- MCP-5 и точное различие MCP-4 — нужен API (`docs/interface-requests/R3-agent.md`).
- MCP-2 на стороне `moorline-app` (`Prefs::update_agent`) — область app-shell.
- `docs/security/findings.md`: обновить статусы I5-05 и I5-07 (не мой путь).

## Как проверено

Windows 11, все cargo-команды с `AWS_LC_SYS_PREBUILT_NASM=1`, общий target на SSD:
- `cargo fmt --all -- --check` — чисто; `cargo clippy -p moorline-mcp -p moorline-agent --all-targets -- -D warnings` — чисто.
- `cargo test -p moorline-mcp -p moorline-agent` — всё зелёное (mcp lib 43, agent lib 116, интеграционные).
- `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-mcp -p moorline-agent -- --ignored` на общем testenv —
  все 15 e2e прошли (цепочка Claude Code → мост → агент, handover, подтверждения, инструменты, передача, образ, инъекции).
- `cargo check --workspace --exclude moorline-app --exclude moorline-ui-term --exclude moorline-ui-panels` — собирается.
- Linux: контейнер `rust:1.100.1` (`r3-agent-linux`, удалён после), `cargo test -p moorline-mcp -p moorline-agent` — зелёное,
  в том числе Linux-only `security_socket_dir`.
- Каждый новый тест на баг сначала прогнан без фикса и падал (MCP-1, 2, 3, 6, 14 — проверено; MCP-7/8/10/11 — тесты новые,
  без фикса падают по построению).

Не проверено: macOS; живой Claude Desktop/Claude Code; `cargo deny` (не установлен). Скриншотов в области нет.
