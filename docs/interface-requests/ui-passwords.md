# Показ сохранённых паролей: комментарии в `moorline-api`

Код и типы менять не нужно, устарели только пояснения. Пользователь попросил видеть сохранённые пароли
на странице «Ключи», поэтому `moorline_core::open_for_window` отдаёт окну `SecretSource` отдельно от
`Core` (`ARCHITECTURE.md`, §1, п. 4).

| Файл | Сейчас | Нужно |
|---|---|---|
| `store/identity_store.rs`, `SecretSource` | «Handed only to the `moorline-ssh` constructor and never part of `Core`, so no UI or agent code can reach it» | Handed to the `moorline-ssh` constructor and, apart from the `Core`, to the window that shows a saved password to the user; never part of `Core`, so no agent code can reach it |
| `core.rs`, `Core` | «deliberately absent: only `moorline-ssh` receives them» | deliberately absent: only `moorline-ssh` and the window's keys page receive them |
| `secret.rs` | «Only `moorline-vault` creates them and only `moorline-ssh` consumes them» | добавить: and the keys page shows one to the user on request |

**Статус:** внесено при слиянии нового интерфейса.
