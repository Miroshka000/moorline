# Moorline

Нативный SSH/SFTP-клиент на Rust (gpui) со встроенным MCP для ИИ-агентов. Сейчас в репозитории
только архитектура, план и замороженные контракты; код пишут агенты по `PLAN.md`.

- `ARCHITECTURE.md` — как устроено
- `PLAN.md` — пакеты работ и раунды (до 10 агентов параллельно, до 50 запусков)
- `CLAUDE.md` — правила для агентов
- `crates/moorline-api` — интерфейсы между крейтами (компилируются)

Лицензия: GPL-3.0-only (файл `LICENSE`).

Проверка: `cargo check --workspace` (Rust ставится сам по `rust-toolchain.toml`).
На Linux для gpui нужны пакеты: libxkbcommon-x11-dev libwayland-dev libvulkan-dev libfontconfig1-dev libfreetype6-dev libxcb1-dev libx11-xcb-dev libdbus-1-dev libasound2-dev.
