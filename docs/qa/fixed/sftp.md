# R3-sftp: исправлено и осталось

Пакет R3-sftp, ветка `pkg/R3-sftp`. Менялся только `crates/moorline-sftp/`. Интерфейсы
`moorline-api` не менялись, запросов нет.

## Баги из `docs/qa/bugs.md`

| ID | Итог | Что сделано | Тест (падает без фикса) |
|----|------|-------------|--------------------------|
| SFTP-1 | исправлено | Зависание (60 с тишины) теперь списывает канал: `Activity::abandon` закрывает его, ждущие и новые запросы на нём сразу получают `Closed`, поэтому `sink.close()`/`source.close()` не ждут ещё по 60 с. `HostPool::channel_at` для такого канала не переоткрывает подсистему на том же соединении, а открывает новое; зависшее закрывается в фоне через `SessionManager::disconnect`. Переоткрытие на той же сессии после обрыва ограничено `CONNECT_TIMEOUT`. Часы `Activity` переведены на `tokio::time::Instant`. | `channel::sftp_channel::tests::a_stall_gives_the_channel_up_so_nothing_waits_on_it_again`; `transfers_interrupted::a_hung_connection_is_left_for_a_new_one`: замороженный поток, виртуальное время, `tokio` с `test-util` в dev-зависимостях. Без фикса передача падает с «timed out after 60s». |
| SFTP-2 | исправлено | Слот файла держит `SlotHold` внутри файлового `ControlRx` (`with_slot`): на паузе `proceed()` отдаёт слот, после возобновления берёт его снова, прежде чем продолжить. Раннер берёт слот через `ControlRx::acquire`: если передачу поставили на паузу, пока она ждала, освободившийся слот она не забирает. | `control::tests::a_paused_file_gives_its_slot_back_until_resumed`, `control::tests::a_transfer_paused_while_waiting_takes_no_slot`, `transfers_interrupted::a_paused_transfer_lets_others_run` (при `parallel_files = 1` вторая передача завершается, пока первая на паузе; без фикса висит в `Queued`). |
| SFTP-3 | не в моей области | Движок заполняет `TransferProgress::skipped`/`skipped_total`; показать их должны `moorline-ui-panels` (очередь SFTP) и `moorline-agent` (`transfer_status`). Это пути других пакетов: нужен агент панелей или агента. | — |
| SFTP-4 | исправлено (тесты) | Тестовый сервер умеет отвечать на чтение длиннее запроса (`send_oversized_reads`) и хранит сырые имена не в UTF-8 (`MemoryServer::name_from_bytes`, байты переводятся в символы U+F700+byte и обратно). Тест на подложенную ссылку под part работает на Windows через жёсткую ссылку; вариант с символической ссылкой на Windows пропускается, если у учётной записи нет права создавать ссылки (ошибка 1314). Так было и при этой проверке. | `fs_memory::a_read_reply_longer_than_asked_is_cut_to_the_request` (без `truncate` падает), `fs_memory::names_that_are_not_utf8_are_removed_too` (настоящие байты `caf\xe9` и `\xff`), `transfers_memory::names_that_are_not_utf8_are_skipped_not_mangled`, `transfers_memory::local_names_that_are_not_unicode_are_skipped` (только Windows, одиночный суррогат в имени), `local::positioned::tests::a_planted_hard_link_is_not_written_through`, `transfers_interrupted::an_upload_over_several_connections_cancelled_then_resumed` (3 соединения, отмена, part обнулён, Resume докачивает только хвост). |
| SFTP-5 | исправлено | В e2e со ссылкой наружу проверяется, что через ссылку на target-b нет `secret.txt`, что в корне только `copy`, что локально по пути ссылки нет ничего (`symlink_metadata`, а не `exists()`), и полный список скачанных файлов. | `e2e_transfers::a_link_pointing_out_of_a_copied_tree_is_not_followed` |
| SFTP-6 | исправлено | `transfer/pool.rs` стал папкой `pool/` (`HostPool` в `host_pool.rs`); `remote_meta` перешёл в `Meta::from_remote` (`side.rs`: 209 → 192 строки); `plan::walk` разбит на `list_level`, `read_links` и `Found::sort`; у `runner::transfer` вынесен `make_folders`; у `SftpFs::list` вынесен `link_targets`. Длинные тесты прерванных копий перенесены в `tests/transfers_interrupted.rs`. | Рефакторинг, поведение покрыто прежними тестами. |

## Найдено и исправлено сверх списка

- **Рекурсивное удаление шло по поддельному имени `../x`.** `SftpFs::list` отбрасывал такие
  имена, а `fs/tree.rs::remove_tree` брал сырой листинг и удалял `dir/../x`, то есть за пределами
  папки. Теперь имена проверяются по сырым байтам (`path::is_plain_raw_name`), а такие записи
  пропускаются с предупреждением в логе. Тест: `fs_memory::a_recursive_remove_ignores_names_pointing_outside`
  (без фикса удаляется `/srv/escaped.txt`).
- Побочный эффект SFTP-1: если общий канал `SftpFs` панели завис, фабрика открывает новый канал
  при следующем `fs()`. Раньше `is_alive()` возвращал true, пока поток не закрылся.
- Папки e2e на серверах называются `/tmp/r3-sftp-*` (было `/tmp/p2-*`). После прогонов на
  bastion, target-a и target-b таких папок не осталось.

## Проверка

- `cargo fmt --all --check`: чисто.
- `cargo clippy -p moorline-sftp --all-targets -- -D warnings`: чисто.
- `cargo test -p moorline-sftp`: 30 unit-тестов, 11 в `fs_memory`, 6 в `transfers_interrupted`,
  12 в `transfers_memory`, все проходят.
- `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-sftp --test e2e_fs --test e2e_transfers --test e2e_resume --test e2e_memory -- --ignored`:
  10 из 10 на общем testenv.
- `e2e_speed::small_files_copy_three_times_faster_in_parallel` (debug, netem на bastion только на
  время замера): проходит. 1 файл за раз — 374 с, 4 за раз — 51 с (7,4x). Замер «10 за раз — 1,5 с»
  недостоверен: на общем bastion netem, видимо, снял другой агент, и в конце qdisc был пустой.
  `a_big_file_is_faster_over_two_connections` (1 ГиБ) не запускался: в debug это долго, а netem
  на общем стенде мешает соседям.
- `cargo check --workspace --exclude moorline-app --exclude moorline-ui-term --exclude moorline-ui-panels`: проходит.
- Тест на символическую ссылку под part на Windows пропущен: нет права SeCreateSymbolicLink.
  Жёсткая ссылка проверена.
- Не запускалось: `cargo deny` (не установлен), release-замеры скорости.

## Зависимости

- В `[dev-dependencies]` `moorline-sftp` добавлено `tokio = { workspace = true, features = ["test-util"] }`:
  нужен приостановленный таймер для теста зависания. Новых крейтов нет.

## Спорное

- Зависание списывает весь канал, а не только запрос. Это правильно: 60 с тишины на всём канале
  значат, что мертво соединение, а не один запрос. Но другие файлы на том же соединении тоже
  уйдут на повтор (до 3 раз, на новом соединении).
- После паузы файл ждёт свободный слот, прежде чем продолжить. Если за время паузы слоты заняли
  другие передачи, возобновлённая стоит в `Running` без активности, пока слот не освободится.
