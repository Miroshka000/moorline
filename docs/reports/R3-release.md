# Отчёт R3-release

Объект: `main` после `aa5bd36`, Windows 11 x86_64.

## 1. Критерии PLAN.md (R3-release)

| Критерий | Статус |
|---|---|
| Версия `0.1.0-beta.1` | да: `[workspace.package]` в корневом `Cargo.toml`, все 14 крейтов берут её через `version.workspace = true`, `Cargo.lock` и `packaging/mcpb/manifest.json` совпадают; бинари отвечают `0.1.0-beta.1` на `--version`. Фазз-крейты (`crates/*/fuzz`, вне воркспейса, `0.0.0`) не трогал: они не публикуются |
| CHANGELOG | да: `CHANGELOG.md` по отчётам `docs/reports/*.md`, `docs/qa/bugs.md`, `docs/security/findings.md` и истории git |
| README: установка, Claude Desktop и Claude Code | да: установка уже была (I4); раздел «Подключение к Claude» дополнен JSON-конфигом, командами `claude mcp add` для трёх ОС, навыком и проверкой |
| Теги и релиз не ставить | да: тегов, пуша и релиза нет |

## 2. Что не сделано и почему

- `cargo deny check licenses` не запускался: `cargo-deny` на машине не установлен, ставить инструменты
  не стал. Лицензии проверяет джоба CI.
- Открытые баги беты (в `CHANGELOG.md` — «Известные ограничения», подробно — `docs/qa/bugs.md`):
  SSH-5, SSH-18 (нужно решение), SFTP-3 (агент), MCP-5 (нужен API), PAN-8, PAN-9, VLT-4, CI-11, SSH-21,
  APP-6, APP-7; частично TERM-1, TERM-2, MCP-3, MCP-4 и размеры файлов (SSH-20, APP-8, MCP-17, CI-9).
- Скриншоты (TERM-3, APP-5, PAN-2) — за пользователем, см. п. 5.

## 3. Как проверено

С `AWS_LC_SYS_PREBUILT_NASM=1`, `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=line-tables-only`:

- `cargo fmt --all -- --check` — чисто.
- `cargo clippy --workspace --all-targets -- -D warnings` — чисто.
- `cargo test --workspace` — 1125 прошло, 0 упало, 118 ignored.
- `cargo check --workspace` — чисто.
- `cargo build --release` — собралось (`moorline.exe`, `moorline-mcp.exe`).
- `MOORLINE_TESTENV_PROJECT=moorline cargo test --workspace -- --ignored` на testenv — 118 из 118 прошло (`live_claude_code_through_the_bridge` без `CLAUDE_BIN` пропускает сам сценарий).

Не проверено здесь: macOS, Linux, установщики (msi, dmg, deb, AppImage), окно вручную, живой Claude.

## 4. Новые зависимости и запросы интерфейсов

Нет.

## 5. Что проверить руками перед тегом

1. **GUI и скриншоты обеих тем.** `cargo run -p moorline-app --release`, сценарий `docs/qa/manual.md`
   (создать хранилище → хост → терминал → SFTP-передача → проброс → лента подтверждений). Снимки
   окна, терминала и панелей в светлой и тёмной теме — в `docs/reports/P8/`, `P9/`, `P10/`
   (закрывает TERM-3, APP-5, PAN-2).
2. **macOS.** Сборка с Metal Toolchain, запуск `.dmg` (arm64 и x86_64), первый запуск через
   «Всё равно открыть», сочетания Cmd, запрос доступа к локальной сети, `.mcpb` для arm64.
3. **CI на GitHub после пуша.** `ci.yml` зелёный на Linux, macOS и Windows (включая NASM, `cargo deny`,
   e2e на testenv); `release.yml` собирает все установщики и `.mcpb`, артефакты скачиваются.
   Потом тег `v0.1.0-beta.1` и пре-релиз из черновика.
4. **Claude Code.** `claude mcp add --scope user moorline -- "<путь>\moorline-mcp.exe"`,
   `claude mcp list` → Connected; сценарий «Ручная проверка с `claude mcp add`» из `docs/reports/I3.md` §3 (там же автотест `live_claude_code`): статус хоста,
   журнал сервиса, перенос файла с подтверждением в окне, перенос образа, таймаут подтверждения,
   headless при закрытом окне и передача сокета окну.
5. **Claude Desktop.** Установить `moorline-0.1.0-beta.1-windows-x86_64.mcpb` (и macOS-вариант),
   повторить п. 4; вариант с JSON-конфигом из README.
6. **Подпись через проброшенный агент.** Хост с включённым пробросом агента, в шелле
   `ssh` на второй хост: окно подписи появляется, «Отклонить» не пускает, «Разрешить» пускает;
   у `exec` агента `SSH_AUTH_SOCK` нет.
