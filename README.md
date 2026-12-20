# Moorline

Нативный SSH/SFTP-клиент на Rust (gpui) со встроенным MCP для ИИ-агентов. Сейчас в репозитории
архитектура, план и замороженные контракты v2; код пишут агенты по `PLAN.md`.

- `ARCHITECTURE.md` — как устроено
- `PLAN.md` — пакеты работ и раунды (до 10 агентов параллельно, до 50 запусков)
- `CLAUDE.md` — правила для агентов
- `crates/moorline-api` — интерфейсы между крейтами и общая логика: права агента (`agent::evaluate`),
  проверенные типы и квотирование для шелла (`shell`), одна таблица MCP-инструментов (`agent::tool_catalog`,
  `agent::dispatch`). Компилируются, покрыты тестами.

Лицензия: GPL-3.0-only (файл `LICENSE`).

Проверка: `cargo check --workspace` и `cargo test -p moorline-api` (Rust ставится сам по `rust-toolchain.toml`).
- Linux: для gpui нужны пакеты libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig1-dev libfreetype6-dev libxcb1-dev libx11-xcb-dev libdbus-1-dev libasound2-dev.
- Windows: `aws-lc-sys` (криптография russh) собирается только с NASM — поставьте NASM (`winget install NASM.NASM`)
  или задайте `AWS_LC_SYS_PREBUILT_NASM=1`, тогда крейт возьмёт готовые объекты из своего пакета.
