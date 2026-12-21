# R3-ssh: запросы на изменение интерфейсов

## 1. Conformance `session_manager` противоречит SSH-4 (testkit)

`crates/moorline-testkit/src/conformance/session_manager.rs`, `connect_and_reuse`: первая сессия
открывается с `reuse: false`, затем `connect(reuse: true)` обязан вернуть её же
(`reuse returns the live session`). После SSH-4 `moorline-ssh` отдаёт по `reuse: true` только сессии,
открытые с `reuse: true`: выделенные соединения передач (`ConnectOptions { reuse: false }`, ARCHITECTURE,
doc `TransferEngine`) никому больше не достаются.

Что нужно: в наборе открывать первую сессию с `opts(true)`, затем `opts(true)` → та же сессия,
`opts(false)` → новая; и добавить проверку «`opts(false)`, затем `opts(true)` → не та же». Пока не
поправлено, `moorline-ssh` e2e `session::the_session_manager_conformance_suite_passes` падает на этой
строке (остальное в наборе проходит до неё). Фейки (`FakeSessionManager`, тестовые менеджеры в
moorline-forward и moorline-sftp) стоит привести к тому же правилу.

Заодно в doc-комментарий `ConnectOptions::reuse` (`moorline-api/src/ssh/session.rs`): «Reuse an existing
healthy *shared* session (one opened with `reuse: true`)».

## 2. Окно подписи: «на N минут» на хостах, где агентам можно выполнять команды (I5-03)

`moorline-ssh` больше не запоминает ответ `AllowFor` для хостов, где `AgentMode::can_run_commands()`:
такой ответ действует один раз, следующая подпись снова спрашивает (иначе грант подписывал бы и за
`exec` агента). `AgentSignQuestion::agent_can_exec` уже передаётся; UI (окно подписи) должен при
`agent_can_exec == true` не предлагать «Разрешить на N минут» или подписывать, что это разовое
разрешение. Контракт `moorline-api` менять не обязательно; если интегратор хочет явности —
добавить в `AgentSignQuestion` поле `timed_grants_allowed: bool`.

## 3. SSH-18: idle-таймаут проброшенных соединений — нужно решение

Сейчас у соединений внутри проброса есть TCP keepalive (60 с + 10 с), но нет idle-таймаута, и это
намеренно (`moorline-forward/src/relay/mod.rs`): проброс несёт любой протокол, тихие соединения
к БД/шеллу живут часами. Мёртвого пира находит keepalive, сервер — SSH keepalive сессии.

Если таймаут всё же нужен, предлагаю поле `ForwardSpec::idle_timeout_secs: Option<u32>`
(`None` — без таймаута, по умолчанию). Без изменения API добавлять жёсткий таймаут не стал: он
ломает долгие тихие соединения, которые и есть основной сценарий `-L` к БД.
