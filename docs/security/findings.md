# Находки I5 (раунд R2)

Дата: 2026-12-21. Объект: `main` после R1 (9fc9a07). Как искали — `audit-r2.md`, фаззеры — `fuzzing.md`.

| ID | Серьёзность | Что | Где чинить | Статус |
|---|---|---|---|---|
| I5-01 | **Критическая** | Вывод сервера читает, показывает и удаляет файлы этой машины (kitty graphics `t=f`/`t=t`/`t=s`), `o=z` раздувает память | `moorline-term` | закрыта при слиянии R2: применён `patches/I5-01-02-terminal.patch` |
| I5-02 | Низкая | Текст вставки с вложенным `ESC[201~` закрывает bracketed paste раньше времени | `moorline-term` | закрыта тем же патчем |
| I5-03 | Средняя | `exec` агента достаёт до проброшенного в шелл пользователя ssh-агента; «на N минут» подписывает и за агента | `moorline-ssh`, `moorline-agent` | закрыта в R3 (SSH-10): exec снимает `SSH_AUTH_SOCK`, «на N минут» разовое там, где агентам можно `exec`; окно подписи ещё предлагает этот вариант (R3-ssh §2) |
| I5-04 | Низкая | `%h`/`%r` в `ProxyCommand` подставляются в локальный шелл без проверки | `moorline-ssh`, ввод хостов | закрыта в R3 (SSH-9): `connect/proxy_line.rs` |
| I5-05 | Низкая | Аудит `fs_write` хранит SHA-256 всего записанного текста, `audit_tail` отдаёт его любому клиенту | `moorline-agent` | закрыта в R3 (MCP-14): в аудите путь и размер |
| I5-06 | Справочная | `Debug` у `ipc::Hello`/`ClientFrame` печатает токен моста | `moorline-api` | закрыта при слиянии R2: ручной `Debug` в `moorline-api` |
| I5-07 | Низкая | Папка сокета без `XDG_RUNTIME_DIR` (`<tmp>/moorline-<uid>`) не считается папкой Moorline | `moorline-agent` | закрыта (код I3, `should_panic` снят в R3, MCP-15) |
| I5-08 | Низкая | Папка Moorline, которой ещё нет при старте, узнаётся только в заданном написании: через ссылку или имя 8.3 её настоящий путь не закрыт. Приложение создаёт свои папки до этого, а токен и vault закрыты ещё и по имени | `moorline-agent` | закрыта: `canonical_or_lexical` разрешает существующую часть пути. Нашёл первый запуск CI на Windows |

Каждая открытая находка закреплена тестом, который проверяет безопасное поведение и помечен
`#[should_panic(expected = "open finding I5-NN")]`: пока дыра есть, тест проходит; после исправления он
падает с «did not panic», и атрибут надо снять. Так CI остаётся зелёным, а исправление нельзя «забыть
проверить».

| Находка | Закрепляющие тесты | Где идут |
|---|---|---|
| I5-01 | `crates/moorline-term/tests/security_terminal.rs`: `kitty_graphics_tell_nothing_about_local_files`, `kitty_graphics_never_show_a_local_file`, `kitty_graphics_never_delete_a_local_file` | все ОС (удаление — не на macOS) |
| I5-02 | там же, `raw_paste_text_cannot_end_bracketed_paste_early` | все ОС |
| I5-03 | `crates/moorline-ssh/tests/security_agent_forwarding.rs`: `exec_channels_never_carry_the_forwarded_agent`, `a_timed_grant_does_not_sign_for_other_programs_without_a_question` | testenv, `--ignored` |
| I5-04 | `crates/moorline-ssh/tests/security_proxy_command.rs`: `a_host_address_never_runs_in_the_proxy_command_shell` | все ОС, без testenv |
| I5-05 | `crates/moorline-agent/tests/security_audit_hashes.rs`: `audit_tail_shows_no_hash_of_written_text` | все ОС |
| I5-06 | `crates/moorline-mcp/tests/security_ipc.rs`: `a_hello_frame_prints_without_its_token` | все ОС |
| I5-07 | `crates/moorline-agent/tests/security_socket_dir.rs`: `the_fallback_socket_folder_is_moorlines` | только Linux (на macOS сокет в папке данных, на Windows — pipe) |
| I5-08 | `crates/moorline-agent/src/local/tests/mod.rs`: `a_moorline_folder_created_after_start_is_known_by_its_real_path` | все ОС |

---

## I5-01. Kitty graphics: файлы этой машины по имени из вывода сервера — критическая

**Где.** `crates/moorline-term/src/terminal/config.rs` (`enable_kitty_graphics() → true`),
`feed.rs` (всё разобранное уходит в wezterm). В wezterm-term e832d45: `term/src/terminalstate/kitty.rs`
(`load_data` для `Query` и `TransmitData`), `wezterm-escape-parser/src/apc.rs`
(`KittyImageData::{File, TemporaryFile, SharedMem}`, `looks_like_temp_path`). Фича `kitty-shm`
включается через `termwiz/use_image`, её тянет сам wezterm-term.

**Суть.** Протокол kitty позволяет взять картинку из файла (`t=f`), из временного файла с удалением
после чтения (`t=t`) или из shared memory (`t=s`) по имени из escape-последовательности. В Moorline эту
последовательность печатает сервер (или любой файл, лог, `curl`, `git log`, показанный в терминале), а
файловая система — компьютер пользователя.

**Проверено тестами на Windows 11 и Linux** (`crates/moorline-term/tests/security_terminal.rs`):
1. `ESC _G a=q,i=1,t=f;<base64 пути> ESC \` — ответ серверу `ESC _G i=1;OK ESC \`, если файл есть, и
   `ERROR:<текст ошибки ОС>`, если нет: оракул существования файлов (и язык системы).
2. `a=T,t=f,f=32,s=2,v=2` — локальный файл рисуется на экране как картинка.
3. `a=q,t=t;<base64 "/tmp/../<путь>">` — wezterm читает и **удаляет** файл: проверка
   `starts_with("/tmp/")` не раскрывает `..`. На Unix так удаляется что угодно, куда может писать
   пользователь (vault, `~/.ssh`, документы); на Windows — путь на текущем диске приложения.
4. По коду (не запускалось): `t=s` читает и удаляет POSIX shm / открывает named file mapping других
   процессов; `o=z` распаковывается `decompress_to_vec_zlib` до проверки размера — сотни КиБ в потоке
   дают гигабайты в памяти и падение приложения.

**Сценарий.** Пользователь делает `cat` присланного файла или `tail` лога, куда атакующий записал
строку; либо сервер скомпрометирован. Сервер узнаёт, какие файлы есть у пользователя, и удаляет
`/tmp/../home/<user>/.local/share/moorline/vault.sqlite` или ключи. Эксплуатация: лёгкая, одна строка.

**Исправление (готово и проверено).** `docs/security/patches/I5-01-02-terminal.patch`: новый
`crates/moorline-term/src/terminal/kitty_guard.rs` выбрасывает до wezterm kitty-запросы, данные которых
не в потоке (`t=f/t=t/t=s`) или сжаты (`o=z`). Картинки, переданные в потоке, работают, как раньше.
На копии репозитория с патчем: `cargo test -p moorline-term` — 58 unit + 4 + 24 (эталонные потоки,
включая kitty) + 3 + 7, все зелёные; `cargo clippy -p moorline-term --all-targets -- -D warnings`
чисто. Патч заодно снимает `#[should_panic]` с тестов I5-01/I5-02 и защиту `LOCAL_MEDIUMS` в
фаззере. Применить: `git apply docs/security/patches/I5-01-02-terminal.patch`. Альтернатива —
`enable_kitty_graphics() → false` (картинки kitty пропадут, Sixel и iTerm2 останутся).

**Владелец:** `moorline-term` (P5; в R2 у крейта нет пакета — применяет интегратор, иначе R3 «терминал»).

## I5-02. Вставка закрывает bracketed paste раньше времени — низкая

**Где.** `crates/moorline-term/src/terminal/input.rs` (`encode_paste` → wezterm `send_paste`, который
убирает `ESC[200~`/`ESC[201~` одним проходом `replace`).

**Суть.** `ESC[20` + `ESC[201~` + `1~`: после удаления внутренней метки остаётся `ESC[201~`, и
следующие строки вставки выполняются как набранные — без вопроса о многострочной вставке (P8
спрашивает только без bracketed paste). Тест `raw_paste_text_cannot_end_bracketed_paste_early`.

**Достижимость.** Вставка из буфера обмена в P8 уже выбрасывает управляющие символы (`PasteText`) —
там не воспроизводится. Достижимо из `TerminalPane::paste` в `moorline-app` (вставка сниппета —
сейчас это текст самого пользователя, в 0.2 — синхронизированный с другого устройства) и из любого
будущего вызова `encode_paste`.

**Исправление** — тот же патч: модель сама выбрасывает управляющие символы, кроме таба и переводов
строки. Для I2: вставку сниппетов вести через `PasteText` вью.

## I5-03. Агент достаёт до проброшенного ssh-агента пользователя — средняя

**Где.** `moorline-ssh`: одно соединение на хост для шеллов пользователя и вызовов агента;
`client/handler.rs` принимает каналы агента для всего соединения, раз шелл попросил проброс;
`agent_forward/grants.rs` хранит «на N минут» по паре (хост, ключ). Документ `SessionManager`
(`moorline-api/src/ssh/manager.rs`) и ARCHITECTURE §6 обещают: «exec/subsystem-каналы forwarding не
запрашивают».

**Суть (проверено на testenv, `crates/moorline-ssh/tests/security_agent_forwarding.rs`).**
1. sshd OpenSSH держит один сокет агента на соединение: как только шелл попросил проброс, каждая
   следующая сессия этого соединения, в том числе `exec` агента, получает `SSH_AUTH_SOCK`, хотя
   Moorline для `exec` проброс не запрашивает.
2. Любой процесс того же пользователя на сервере и так найдёт сокет в `/tmp/ssh-*/`.
3. Барьер один — вопрос на каждую подпись (`confirm_agent_signature`, окно предупреждает
   «Агентам можно выполнять команды на этом хосте»). Но ответ «на N минут» записывается на
   (хост, ключ) и дальше без вопроса подписывает и то, что запустил агент.

**Сценарий.** Пользователь держит терминал на `target-a` с пробросом, ходит с него на `target-b` и
отвечает «на 10 минут». В это время агент (prompt injection; режим «Авто-изменения»/«Без вопросов»
или одна одобренная безобидная команда) запускает `ssh` на любой хост, куда пускает ключ
пользователя, — подпись проходит молча.

**Что предлагаю (решает пользователь/архитектор, затрагивает P1 и I3):**
- вызовы агента — на отдельном SSH-соединении хоста (`ConnectOptions { reuse: false }` или свой пул),
  тогда `SSH_AUTH_SOCK` в их сессиях не появляется (сокет в `/tmp` остаётся — это свойство проброса);
- на хостах, где агентам можно выполнять команды (`agent_can_exec`), не предлагать «на N минут» или
  явно писать, что грант действует и для агентов;
- поправить формулировку в доке `SessionManager` и в ARCHITECTURE §6.

## I5-04. `ProxyCommand`: `%h` и `%r` без проверки — низкая

**Где.** `crates/moorline-ssh/src/connect/proxy_command.rs` (`expand` подставляет `host.address` и
`host.username` как есть, затем `/bin/sh -c 'exec …'` или `cmd /D /S /C`).

**Суть.** Адрес или имя пользователя с `;`, `$()`, `` ` ``, `|`, `&` выполняются на этой машине, если у
хоста `ProxyCommand` с `%h`/`%r`. **Проверено тестом на Windows 11 и Linux**
(`crates/moorline-ssh/tests/security_proxy_command.rs`): хост с адресом `127.0.0.1$(touch <файл>)`
(Windows: `127.0.0.1&echo i5>"<файл>"`) и `ProxyCommand` `echo %h` при подключении создаёт файл. Редактор хоста отвергает только пробелы; импорт `~/.ssh/config`
берёт `HostName`/`User` как есть. OpenSSH 9.6 (CVE-2023-51385) для того же случая отвергает такие
имена из командной строки. Агенты хосты не создают, поэтому только низкая.

**Исправление:** отвергать (`Invalid`) адрес и пользователя с метасимволами шелла и управляющими
символами на границе (редактор хоста, импорт) и в `expand` как второй рубеж.

## I5-05. SHA-256 записанного текста в аудите — низкая

**Где.** `crates/moorline-agent/src/files/write.rs`: `args = "{path} ({len} bytes, sha256 {hash})"`.

**Суть.** `fs_read` нарочно не отдаёт `sha256`, если что-то отредактировано (короткий пароль
подбирается по хешу офлайн). `fs_write` кладёт хеш всего текста в аудит, а `audit_tail` показывает
записи всех MCP-клиентов, не только вызвавшего. Тест `security_audit_hashes.rs`: один клиент пишет
`.env`, другой видит в `audit_tail` SHA-256 его текста.

**Исправление:** не писать хеш, если в тексте есть то, что редакция заменила бы (или не писать
никогда); либо отдавать в `audit_tail` только записи вызвавшего клиента.

## I5-06. `Debug` у кадров IPC печатает токен — справочная

`moorline-api/src/ipc/frames.rs`: `#[derive(Debug)]` у `Hello { token: String }` и `ClientFrame`.
Сейчас ни одно место кадр с токеном не логирует (все `tracing`-вызовы `moorline-mcp` просмотрены,
токен после сравнения затирается; тест `security_ipc.rs` ловит токен в логах на уровне TRACE). Но
первый же `debug!(?frame)` его выдаст. Тест `a_hello_frame_prints_without_its_token` в
`security_ipc.rs`. Запрос: `docs/interface-requests/I5.md` §1.

## I5-07. Папка сокета без `XDG_RUNTIME_DIR` — низкая

`MoorlinePaths::detect` (`crates/moorline-agent/src/local/moorline_dirs.rs`) берёт
`dirs::runtime_dir()`, которого без `XDG_RUNTIME_DIR` нет, а сокет тогда лежит в
`<tmp>/moorline-<uid>/agent.sock` (P7). Агент может скачать файл в эту папку и заменить сокет —
мост перестанет находить приложение (отказ в обслуживании, не утечка). Уже отмечено в запросе P7 §4
как задача I3: добавить запасную папку в `MoorlinePaths`. Тест `security_socket_dir.rs` (Linux):
загрузка в `<tmp>/moorline-<uid>/agent.sock` не отклоняется политикой без вопроса, как в другие папки Moorline. Тест требует,
чтобы запасная папка была папкой Moorline всегда, а не только без `XDG_RUNTIME_DIR`: так он не зависит
от окружения CI.

## Проверено и закрыто тестами (находок нет)

- Токен моста не попадает в логи (TRACE, обе стороны), тексты ошибок и кадры; неверный токен не
  повторяется в `HelloErr`; имя клиента доходит до аудита без управляющих, bidi и zero-width.
- Ответы терминала не повторяют текст сервера (заголовок, иконка, буфер, пути, переменные, DECRQSS,
  XTGETTCAP) и не содержат переводов строки; отчёт заголовка, чтение OSC 52 и DECRQCRA выключены.
- Каждая команда, которую строит агент, — слова `quote_posix` для всех 25 инструментов и всего корпуса
  `moorline_api::test_corpus` в каждом строковом поле; скрытый хост недостижим; на хостах только для
  чтения ничего не меняется; отказанный вызов ничего не запускает (фаззер `tool_requests`).
- Пробросы: адрес, который политика пропускает без вопроса (7 написаний loopback для `-L` и `-D`),
  и правда слушает только loopback (проверка настоящими сокетами); 17 других написаний и любой `-R`
  спрашивают; TTL агентских пробросов ограничен; закрыть можно только свой проброс.
- Файлы Moorline (токен, папка конфигурации) недоступны агенту в 14 написаниях на Windows (регистр,
  разделители, хвостовые точки и пробелы, `..`, `\\?\`, `\\.\`, `//?/`, `\??\`; 8.3 — если том их
  создаёт) и через симлинк на Unix; вопрос не задаётся.
- Секреты из `.env`, токены, ключи, пароли не возвращаются агенту и не попадают в аудит, шину событий и
  логи; vault не пишет мастер-пароль, passphrase, пароли и тела ключей в логи, события, ошибки и `Debug`.
