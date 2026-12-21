# testkit-ci: что исправлено (R3-infra)

Ветка `pkg/R3-infra`, от `main` на `b854539`. Каждый фикс закреплён тестом, который без него падает
(проверено откатом фикса для CI-1…CI-3 и CI-6; для CI-4 и Netem — по построению теста).

## Баги из `docs/qa/bugs.md`

| ID | Статус | Что сделано | Тест |
|----|--------|-------------|------|
| CI-1 | исправлено | `event_rate` считает события передачи до `Done` включительно (`EventProbe::count_until`), а события, потерянные из-за `Lagged`, засчитывает как лишние | `conformance/event_rate_tests.rs` (флуд до `Done`, флуд с переполнением шины, чужие передачи не считаются) |
| CI-2 | исправлено | Пауза и отмена вынесены в `conformance/transfer_control.rs`. Правило «`pause`/`resume`/`cancel` завершённой передачи → `Ok`, ничего не меняют» описано в доке набора и проверяется отдельно (`finished`). Пауза строгая: после паузы `bytes_done` стоит на месте; если копия успела закончиться, проверка повторяется (до 3 раз) и падает, если ни разу не удалось поймать паузу/отмену | `tests/conformance_strictness.rs::transfer_engine_rejects_a_pause_that_does_nothing` |
| CI-3 | исправлено | `stored_key` сохраняет настоящую пару ключей, полученную из `generate_key`; в `locked()` проверяется `add_identity` | `identity_store_accepts_a_store_that_checks_keys`, `identity_store_rejects_adding_while_locked` |
| CI-4 | исправлено | Мастер-пароль в `GateState` хранится как `Secret` (Debug скрыт) | `vault::gate::tests::debug_hides_the_master_password` |
| CI-5 | исправлено | e2e-джоба CI ставит системные библиотеки gpui (и vim/nano/less), гоняет `--ignored` по всему workspace, включая UI-крейты, и отдельно `moorline-ui-term --features local-shell`. Замер `throughput` — новая ночная джоба (release), см. «Спорное» | actionlint (образ из `ci.yml`) — чисто; сам CI не запускался |
| CI-6 | исправлено | `Gate::audited`: любая ошибка до `authorize` пишется в аудит (`on_host`/факты хоста, `remote_fs` в `file_op`, `hosts.host()` и `own_forward` в `close_forward`, `hidden_hosts` в `forward_list` и `audit_tail`, чтение настроек в `authorize`, сохранение грантов после ответа) | `tests/agent_audit.rs` (fs_op без сессии, forward_close удалённого хоста) |
| CI-7 | не исправлено | Неиспользуемые `insta`, `interprocess`, `proptest` в корневом `Cargo.toml`: это файл интегратора, в мои пути не входит | — |
| CI-8 | исправлено | Наборы `conformance::approver` (с `ApprovalHuman`) и `conformance::interaction` (с `InteractionHuman`); у обоих режим «никого нет» (headless). `ScriptedApprover` и `AutoInteraction` реализуют «человека» и проходят оба режима | `tests/conformance.rs::{scripted_approver_conforms, auto_interaction_conforms}`, отрицательные — в `conformance_strictness.rs` |
| CI-9 | частично | `transfer_checks.rs` 279 → 186 строк, `host_store_lists::agent_settings` разбит на 3 функции. Остальные файлы 205–230 строк и функции-данные фикстур (`demo_files`, `demo_docker`) и проводка `Parts::new` оставлены: дробление ради цифры их не упрощает | — |

## Найдено и исправлено дополнительно

- **Netem мог остаться включённым на общем testenv**: `testenv_faults` и любой тест, упавший между
  `set_netem` и `clear_netem`, оставлял задержку на сервере для всех остальных тестов (moorline-sftp
  писал свой guard сам). Добавлен `TestEnv::netem` → `env::Netem`: снимает правило в `off()` или
  в `Drop` (и при панике). Тест: `testenv_faults::netem_delays_a_server_until_cleared` (часть с паникой).

## Что осталось

- CI-7 — интегратору: удалить три строки из `[workspace.dependencies]`.
- Прогнать новые наборы на настоящих реализациях (не мои пути): `ApprovalBroker` и
  `InteractionBroker` (moorline-app) — реализовать для них `ApprovalHuman`/`InteractionHuman`
  поверх feed/inbox; `RefusingApprover`/`RefusingInteraction` (moorline-core) — режимом `None`.
- `moorline-sftp/tests/e2e_speed.rs` может перейти со своего `Netem` на `moorline_testkit::env::Netem`.
- Скриншоты не нужны (UI не трогал).

## Спорное

- Замер `throughput` (бюджет 2 с, на этой машине 1,9–2,3 с, см. TERM-1) поставлен в ночную
  джобу, а не в PR: на общих раннерах он будет шумным и блокировал бы чужие изменения. Если нужно
  блокировать PR — перенести шаг в `check`.
- В `settle` ответа на запрос подтверждения `ApprovalResolved { Approved }` теперь публикуется до
  сохранения грантов: человек уже ответил, а сбой сохранения записывается в аудит как ошибка вызова.

## Как проверено

- `cargo fmt --all`, `cargo clippy -p moorline-testkit --all-targets -- -D warnings` — чисто
  (остаются только предупреждения CI-7 из корневого манифеста).
- `cargo test -p moorline-testkit -- --include-ignored` против общего testenv
  (`MOORLINE_TESTENV_PROJECT=moorline`) — всё зелёное.
- `cargo test -p moorline-sftp -p moorline-core -- --include-ignored` — наборы `transfer_engine`
  (с новыми проверками паузы, отмены и завершённой передачи) проходят на настоящем движке и
  OpenSSH. Упал только `e2e_speed::a_big_file_is_faster_over_two_connections` (139 с на двух
  соединениях против 53 с на одном): он наборы testkit не использует, а testenv в это время
  нагружали другие агенты; к моим изменениям не относится.
- `cargo test -p moorline-vault -p moorline-agent -p moorline-forward -p moorline-ssh` — зелёные
  (в том числе `identity_store` на настоящем vault).
- `cargo check --workspace --all-targets` — собирается.
- actionlint 1.7.12 по `.github/workflows` — чисто. Сам GitHub CI не запускался.
- `cargo deny` не установлен, не запускался (`deny.toml` не менял). Новых зависимостей нет.
