# app-shell: исправлено в R3 (пакет R3-app)

Ветка `pkg/R3-app`, только `crates/moorline-app/`. Каждый фикс закрыт тестом, который без фикса падает
(для APP-4, NEW-1, NEW-2 падение проверено откатом фикса; для APP-1, APP-2, APP-3 старый код
по построению не проходит проверку теста: окно B завершало мост, окно открывалось, keyring читался).

## Из `docs/qa/bugs.md`

| ID | Статус | Что сделано | Тест |
|---|---|---|---|
| APP-1 | исправлено | Окна по очереди обслуживают мост. Обслуживающее окно держит блокировку файла `<config>/bridge.lock` (`fs4`, ОС снимает её при выходе процесса). Второе окно не сдаётся, а ждёт блокировку (проверка раз в ~0,5 с с джиттером, без подключений к мосту первого окна) и забирает эндпоинт сразу после закрытия первого, раньше, чем мост успеет поднять headless. Если headless всё же успел, окно забирает у него эндпоинт обычной передачей. Ошибка bind больше не окончательная: повтор с backoff 2→60 с и джиттером. Закрытие окна прерывает ожидание (`BridgeControl::shutdown`), а сервер, привязанный во время закрытия, сразу останавливается. | `bridge::agent_bridge::tests::the_second_window_serves_agents_once_the_first_closes`, `a_waiting_window_that_closes_stops_waiting` |
| APP-2 | исправлено | `--version`/`-V` печатает `moorline <версия>`, `--help`/`-h` печатает справку; оба выходят до логов, папок, ядра и окна. Неизвестные аргументы по-прежнему только логируются. | `launch_mode::tests::version_and_help_never_open_the_window`; `tests/cli_flags.rs` (фича `fake`, запускает бинарь) |
| APP-3 | исправлено | `run_headless` больше не читает keyring: `moorline_core::open` уже сделал это, headless только сообщает состояние vault. Fake-сборка повторяет поведение ядра (в `open_core` разблокирует из keyring сама), поэтому headless-фейк ведёт себя так же. | `launch::headless::tests::the_headless_host_does_not_read_the_keyring_again` |
| APP-4 | исправлено | Настройки → Оформление: группа «Панели терминала» с файлами из `TuiProfiles::problems()` (по строке на файл, цвет `danger`), видна только при проблемах. Строки en/ru. | `scenario_tests::window_life::the_settings_name_a_skipped_tui_profile_file` |
| APP-5 | не сделано | Скриншоты не снимались: правило запуска запрещает снимки экрана. Нужны `light.png`, `dark.png`, `collapsed.png` (manual.md §5) — оставлено пользователю. | — |
| APP-6 | не в моих путях | Код в `moorline-core`. Замечание: окно и headless вызывают `open` через `runtime.block_on` на главном потоке, так что воркер tokio не блокируется. | — |
| APP-7 | не в моих путях | Тесты `moorline-core` (`RefusingApprover`, `settings.toml`-каталог, относительные пути). | — |
| APP-8 | частично | `unlock_view.rs` стал короче (263 → ~240 строк) после NEW-2. Остальные файлы и функции из списка не дробил: косметика без багов, риск задеть сценарные тесты. | — |

## Найдено и исправлено сверх списка

**NEW-1. «Заблокировать vault» не работает, если ключ запомнен на устройстве** (проверено тестом)
- Шаги: разблокировать с «Запомнить на этом устройстве», затем Lock vault.
- Было: экран разблокировки при создании сам вызывал `unlock_from_keyring` и сразу открывал vault
  снова; блокировка ничего не давала. Заодно при старте окна keyring читался второй раз
  (ядро уже пробовало) — та же двойная просьба Keychain, что в APP-3, но в окне.
- Стало: `UnlockView` keyring не читает. При старте его читает только `moorline_core::open`.
- Тест: `scenario_tests::window_life::locking_a_remembered_vault_asks_for_the_password`.

**NEW-2. После переполнения шины окно может показывать не тот экран** (проверено тестом)
- Было: на `HubEvent::Resync` (шина отбросила события) оболочка перечитывала только настройки.
  Если среди потерянных был `VaultLocked`, рабочая область оставалась открытой при запертом vault
  (и наоборот, `VaultUnlocked`).
- Стало: на `Resync` оболочка сверяется с `vault.status()` (тот же `follow_vault`, что при старте).
- Тест: `scenario_tests::window_life::a_lock_lost_in_a_bus_overflow_still_hides_the_workspace`.

## Новые зависимости

- `fs4 = 0.13` (MIT OR Apache-2.0, MSRV 1.75) в `crates/moorline-app/Cargo.toml`, фича `sync`:
  кросс-платформенная блокировка файла. `std::fs::File::try_lock` стабилен только с 1.89, а
  `rust-version` воркспейса 1.88. В `Cargo.lock` добавились `fs4 0.13.1` и ещё одна версия `windows-sys` (0.59); `rustix` уже был.

Запросов на изменение `moorline-api` нет.

## Как проверено

- `cargo fmt --all`; `cargo clippy -p moorline-app --all-targets -- -D warnings` и то же с
  `--features fake` — чисто.
- `cargo test -p moorline-app` — 105 прошло; `cargo test -p moorline-app --features fake` — 106 + 2
  (`cli_flags`) + 1 (`headless_cli`) прошло.
- `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-app -- --ignored` против testenv — 5 из 5
  прошло (`bridge_live` без `CLAUDE_BIN` только пропускает сценарий).
- `cargo check --workspace`, `cargo fmt --all --check` — чисто. `cargo deny` не запускал (не установлен).
- Не проверено: ручной сценарий с двумя окнами на живом мосту (`moorline-mcp` + Claude), macOS
  (Keychain) и Linux, скриншоты.

## Спорное

- APP-1 решён очередью окон, а не «одной копией приложения»: активировать уже открытое окно
  второй процесс не может без нового сообщения в протоколе моста (`moorline-mcp`, не мой путь).
  Два окна по-прежнему работают с одним `vault.sqlite` (SQLite это выдерживает), но мост
  обслуживает ровно одно, и headless при живом окне не нужен.
