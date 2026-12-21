# R3-vault: область vault-config

Ветка `pkg/R3-vault`. Пути: `crates/moorline-vault/`, `crates/moorline-config/`, `crates/moorline-core/`.
Worktree был отрезан от старого `7f2839d`, перед работой перемотан на `main` (`b854539`, список багов R3).

## Исправлено

**VLT-1. Keyring при старте читается без таймаута** — да.
- Каждый вызов `DeviceKeyStore` (load при `unlock_from_keyring`, save/forget при `unlock` и `initialize`)
  идёт через `KeyringCalls` (`moorline-vault/src/device_keys/keyring_call.rs`): свой поток и
  таймаут `VaultConfig::device_key_timeout`, по умолчанию `DEVICE_KEY_TIMEOUT` = 10 с.
- По таймауту `unlock_from_keyring` отвечает `KError::Io("OS keyring: no answer in … ms")`, vault
  остаётся `Locked`, `moorline_core::open` идёт дальше, окно показывает экран разблокировки.
  `unlock` по мастер-паролю не ждёт зависший save/forget дольше таймаута (предупреждение в логе).
- Поток обычный, не `spawn_blocking`: зависший вызов в пуле tokio держал бы завершение рантайма,
  и приложение не могло бы выйти.
- Ответ, пришедший после таймаута, выбрасывается: vault не разблокируется «за спиной».
- Пока брошенный вызов висит, новые вызовы этого vault сразу получают ошибку, без новых потоков
  (окно unlock спрашивает keyring при каждом показе).
- Тесты, падающие без фикса: `moorline-vault/tests/hanging_keyring.rs` (2 теста: без фикса оба
  падают по внешнему таймауту 20 с), `moorline-core/tests/wiring/offline/open.rs::
  a_keyring_that_does_not_answer_leaves_the_vault_locked_after_its_timeout` (без фикса зависает;
  с фиксом 0,1 с на паузе времени tokio), unit-тесты `keyring_call.rs`.

**VLT-2 (новое). Неудачное сохранение settings.toml оставляло временный файл** — да.
- `write` создаёт `settings.toml.<pid>.tmp`; если запись или rename падали (файл занят редактором
  или антивирусом на Windows), временный файл оставался навсегда. Теперь удаляется.
- Тест: `settings_file.rs::a_failed_save_leaves_no_temp_file` (без фикса падает).

**VLT-3 (новое). Второй неразбираемый settings.toml затирал первую сохранённую копию** — да.
- `set_aside` всегда переименовывал в `settings.toml.broken`, а rename заменяет существующий файл:
  прошлая копия текста пользователя пропадала. Теперь `.broken`, `.broken.1`, … (до 100).
- Тест: `settings_file.rs::every_broken_file_is_kept`.

## Не сделано и спорное

- Если `settings.toml` не TOML и отложить его не удалось (rename упал), следующее сохранение
  перезапишет текст пользователя (поведение P4, только лог). Не менял: нужен флаг «только чтение»
  в `SettingsFile` и решение, что показывать в UI.
- Сохранение настроек отбрасывает неизвестные ключи (из будущих версий). Не баг для 0.1.0-beta.
- Таймаут keyring 10 с — компромисс: на Linux Secret Service может честно спрашивать пароль
  связки ключей. Если пользователь ответит позже, окно unlock спросит keyring ещё раз
  (вызов из `moorline-app`, не моя зона).
- `CoreOptions` таймаут не получил: `moorline-app` собирает его литералом, новое поле сломало бы
  чужой крейт. Ядро всегда берёт `DEVICE_KEY_TIMEOUT`.
- Запросов к `moorline-api` нет.

## Как проверено

Windows 11, общий target на SSD, `AWS_LC_SYS_PREBUILT_NASM=1`:
- `cargo fmt --all -- --check` — чисто.
- `cargo clippy -p moorline-vault -p moorline-config -p moorline-core --all-targets -- -D warnings` — чисто.
- `cargo test -p moorline-vault -p moorline-config -p moorline-core` — всё зелёное.
- Каждый новый тест прогнан на коде без фикса — падает (или зависает, core-тест).
- e2e: `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-vault -p moorline-config -p moorline-core -- --ignored`
  — все ignored-тесты трёх крейтов (24) прошли против общего testenv;
  `cargo check --workspace --all-targets` — собралось.
- Не проверено: настоящий зависший Keychain/Secret Service (проверено подменой `DeviceKeyStore`),
  macOS и Linux, `cargo deny`. Скриншотов нет: у области нет UI.

Новые зависимости: `tokio` с фичей `test-util` в dev-dependencies `moorline-core` (для
`start_paused`).
