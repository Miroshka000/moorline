# ssh-forward: что исправлено в R3 (пакет R3-ssh)

Ветка `pkg/R3-ssh`, крейты `moorline-ssh` и `moorline-forward`. `docs/qa/bugs.md` не правил.

## Итог по записям

| ID | Статус | Что сделано | Тест (падает без фикса) |
|---|---|---|---|
| SSH-1 | исправлено | `agent_forward/binding.rs`: destination показывается, только если подписываемые данные — user-auth той же сессии (`session_id`, для hostbound ещё и host key), что в последнем проверенном `session-bind`. Невалидный bind сбрасывает прежний. | `binding::tests::the_destination_shows_only_for_the_bound_session`, `a_binding_that_does_not_verify_is_bad`; e2e `agent::an_allowed_signature_logs_in_to_the_next_host` (destination = host key target-b на живом OpenSSH) |
| SSH-2 | исправлено | `idle()` перезапускает отсчёт на каждое отпускание аренды. | `manager::supervisor::tests::the_idle_time_counts_from_the_last_release` |
| SSH-3 | исправлено | `request_identities` под `LIST_TIMEOUT` (агент считается отсутствующим); вход через агента под `SIGN_TIMEOUT` → `Timeout`. | `auth::agent::tests::an_agent_that_never_lists_its_keys_counts_as_none` (подпись — без теста, см. ниже) |
| SSH-4 | исправлено | Сессия с `reuse: false` помечается выделенной и по `reuse: true` не отдаётся. | e2e `leases::a_reusing_connect_never_gets_a_dedicated_session` |
| SSH-5 | записано ограничение | Запасного пути нет; ограничение и причина записаны в `exec/process.rs`. | — |
| SSH-6 | исправлено | `Invalid`, если у любого хоста цепочки и jump_hosts, и proxy, или proxy у хопа не первым. | `connect::chain::tests::a_proxy_works_only_on_the_first_hop` |
| SSH-7 | исправлено | Очередь вопросов о подписи — в `AgentGrants` менеджера, по хосту, общая для всех соединений. | `agent_forward::server::tests::connections_to_one_host_ask_one_question_at_a_time` |
| SSH-8 | исправлено | На каждый удалённый проброс — задача: когда listener брошен, маршрут (и аренда в нём) снимается и серверу уходит `cancel-tcpip-forward`. Держит `Weak<Connection>`, при обрыве соединения выходит сама. | e2e `leases::a_dropped_remote_forward_listener_gives_its_port_back`; `client::forwards::tests::only_routes_whose_listener_is_gone_are_abandoned` |
| SSH-9 (I5-04) | исправлено | `%h`/`%r` подставляются, только если адрес/пользователь из букв, цифр и `.-_:[]` / `.-_@` и не начинается с `-`; иначе `Invalid` до запуска шелла. Выделено в `connect/proxy_line.rs`. | `connect::proxy_line::tests::shell_syntax_in_the_address_or_user_is_invalid`; `tests/security_proxy_command.rs` теперь без `should_panic` |
| SSH-10 (I5-03) | исправлено в пределах moorline-ssh | 1) Скрипт exec на POSIX начинается с `unset SSH_AUTH_SOCK`. 2) На хостах, где агентам можно выполнять команды, «на N минут» не запоминается — каждая подпись спрашивает. | `tests/security_agent_forwarding.rs`: оба теста без `should_panic`; `server::tests::timed_grants_skip_the_question_only_where_agents_cannot_run_commands` |
| SSH-11 | исправлено | `timeout_secs` считается от вызова: проба ОС, открытие канала и ответ на `exec` внутри. | e2e (без testenv) `local_server::an_exec_timeout_covers_a_server_that_never_starts_the_command` |
| SSH-12 | исправлено | relayed-хост ходит на `127.0.0.1`; тестовый SOCKS5 принимает IPv4, имя и IPv6. | сами тесты |
| SSH-13 | исправлено | Тест проверяет `SO_KEEPALIVE`, на Linux/macOS — и время. | `connect::tcp::tests::connects_with_keepalive_and_reports_refusals` |
| SSH-14 | исправлено | e2e закрытия держат аренду общей сессии и проверяют, что сессия жива после разрыва. | проверено мутацией: `detach_all()` на stop → оба теста локального/SOCKS падают |
| SSH-15 | исправлено | `RecordingSessions` записывает cancel, тест его проверяет. | проверено мутацией: без cancel тест падает |
| SSH-16 | исправлено | `localhost` → `127.0.0.1` и `::1` на одном порту; `""`/`*` → двухстековый `[::]` (запасной `0.0.0.0`). `spec/listen.rs`, `local/listener.rs`. | `local::listener::tests::localhost_and_every_interface_take_ipv4_and_ipv6` |
| SSH-17 | исправлено | Сохранённый проброс с истёкшим сроком или плохим spec попадает в `list()` как `Failed` с причиной; `open()` с плохим spec по-прежнему ничего не публикует. | `tests::autostart::saved_forwards_refused_before_starting_are_listed_as_failed`, `an_open_with_an_invalid_spec_lists_nothing` |
| SSH-18 | нужно решение | Оставлено без idle-таймаута; вариант с полем в `ForwardSpec` — `docs/interface-requests/R3-ssh.md` §3. | — |
| SSH-19 | исправлено | Неиспользуемый `thiserror` убран из `moorline-ssh` (своих ошибок крейту не нужно: всё уходит как `KError`). `Cargo.lock` изменился. | — |
| SSH-20 | частично | Мои новые/изменённые файлы ≤ ~200 строк (`proxy_line.rs`, `binding.rs` выделены). `client/handler.rs` (232) и `connect/establish.rs` (218), длинные функции из списка и e2e-поддержка forward не трогались. | — |

## Спорное (решил сам)

- **SSH-4 против conformance testkit.** Набор `session_manager` в `moorline-testkit` требует, чтобы
  `reuse: true` вернул сессию, открытую с `reuse: false`. Это прямо противоречит SSH-4 и ARCHITECTURE
  (выделенные соединения передач). Оставил фикс; e2e `session::the_session_manager_conformance_suite_passes`
  падает до правки testkit — запрос `docs/interface-requests/R3-ssh.md` §1.
- **SSH-10, гранты.** На хостах с `AgentMode::{Ask, AutoEdits, Bypass}` «на N минут» теперь разовое.
  e2e `agent::allow_for_minutes_covers_the_next_signatures` переведён на `ReadOnly`-хост. UI окна
  подписи должен скрывать вариант при `agent_can_exec` — запрос §2. `docs/security/findings.md`
  (I5-03, I5-04) не мой путь — статус там обновит интегратор.
- **SSH-16.** Как `ssh -L`: если `::1` на том же порту занят или IPv6 нет, проброс слушает только IPv4
  (debug-лог), а не падает.
- **SSH-3.** Таймаут подписи через агента валит connect с `Timeout` (а не переходит к следующему
  методу): после брошенного на полпути publickey-запроса состояние входа неизвестно.

## Не сделано

- SSH-3: нет автотеста на зависшую подпись системного агента (нужен фейковый агент на named pipe/Unix
  socket в e2e). Список ключей покрыт unit-тестом.
- SSH-5: запасной путь остановки без `signal` (см. выше).
- SSH-18, SSH-20 (крупные файлы вне моих правок).

## Как проверено

- `cargo fmt --all`, `cargo clippy -p moorline-ssh -p moorline-forward --all-targets -- -D warnings` — чисто.
- `cargo test -p moorline-ssh -p moorline-forward` — всё зелёное.
- testenv (`MOORLINE_TESTENV_PROJECT=moorline`, `--ignored`): moorline-forward e2e 13/13;
  moorline-ssh e2e 34/35 (падает только conformance, см. выше), `security_agent_forwarding` 5/5,
  `security_proxy_command` 1/1.
- `cargo check --workspace --all-targets` — чисто.
- Соседи на testenv: `moorline-core --test wiring --include-ignored` — 26/27 (падает тот же
  conformance `the_session_manager_suite_passes`); `moorline-sftp --include-ignored` — всё зелёное.
  В первом прогоне wiring ещё два теста передач упали с `disconnected`, в двух повторах и по
  отдельности проходят — похоже на нагрузку общего testenv другими агентами, но причину не доказал.
- Скриншотов нет (UI не менялся). netem не включал.
