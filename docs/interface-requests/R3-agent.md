# Запросы R3-agent к `moorline-api` (и соседям)

## 1. Двойной префикс `invalid input` при разборе запроса (MCP-3)

**Что:** `agent::surface::decode_request` заворачивает ошибку serde в `KError::Invalid("{tool}: {e}")`.
Если значение отверг проверенный тип (`RemotePath`, `SystemdUnit`, …), текст serde — это уже
`Display` у `KError::Invalid`, и модель видит `invalid input: fs_read: invalid input: path must be absolute`.

**Предложение:** в `decode_request` снимать префикс `invalid input: ` с текста serde (или чтобы
`Deserialize` проверенных типов отдавал голую причину).

**Временный адаптер:** `crates/moorline-mcp/src/ipc/server/calls.rs`, `said_once`: IPC-сервер
убирает повтор после `dispatch`. Когда API исправят, адаптер станет no-op, его можно удалить.

## 2. Не созданное хранилище неотличимо от запертого (MCP-4)

**Что:** у агента нет `Vault::status()`, а `HostStore` на не созданном хранилище отвечает
`KError::VaultLocked`. Модель просит «разблокировать» то, чего нет.

**Предложение:** `KError::VaultUninitialized` (`#[error("vault is not created yet")]`), который
`HostStore` отдаёт при `VaultStatus::Uninitialized`; либо `vault: Arc<dyn Vault>` в `AgentDeps`.

**Временный адаптер:** мост для `vault_locked` пишет в `message`, что хранилище заперто **или ещё не
создано**, и просит пользователя открыть Moorline (`crates/moorline-mcp/src/bridge/present.rs`,
`VAULT_NOT_OPEN`); навык (`packaging/skill/SKILL.md`) говорит то же. `kind` остаётся `vault_locked`.

## 3. Отказ headless-приложения (MCP-5) — повтор I3 §1

Без изменений с I3: нужен отдельный исход «спросить некого» (`ApprovalDecision::Unavailable` →
`KError::ApprovalUnavailable`, `AuditOutcome::ApprovalUnavailable`). Временный адаптер прежний
(`present.rs`, `NOBODY_TO_APPROVE`).

## 4. Для app-shell (не API): атомарная запись правил в приложении (MCP-2)

Агент теперь сохраняет грант «Всегда» через `HostStore::update_agent_settings` (одна транзакция,
`crates/moorline-agent/src/call/ask.rs`). Приложение по-прежнему читает и пишет настройки целиком
(`moorline-app/src/prefs/preferences.rs:101-125` → `save_agent_settings`): если его запись придёт
между чтением и записью в самом приложении, проиграет уже грант агента. Нужно перевести
`Prefs::update_agent` на `update_agent_settings`.

## 5. Для I5 / интегратора: статусы находок

- I5-05 закрыта: `fs_write` пишет в аудит только путь и размер (`crates/moorline-agent/src/files/write.rs`),
  `should_panic` снят с `tests/security_audit_hashes.rs`.
- I5-07 закрыта ещё в I3 (`moorline_dirs.rs`, `socket_dir_without_runtime_dir`); `should_panic` снят с
  `tests/security_socket_dir.rs`. Таблицу в `docs/security/findings.md` надо обновить.
